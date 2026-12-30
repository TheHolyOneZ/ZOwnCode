pub mod chats;
pub mod checkpoints;
pub mod creations;
pub mod kits;
pub mod memories;
pub mod messages;
mod migrations;
pub mod news;
pub mod planned;
pub mod projects;
pub mod providers;
pub mod runs;
mod saver;
pub mod settings;
pub mod skills;
pub mod stats;
pub mod workflows;
pub mod worktrees;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use rusqlite::Connection;

use crate::error::{AppError, AppResult, ErrorKind};

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        match e {
            rusqlite::Error::QueryReturnedNoRows => AppError::not_found("record not found"),
            other => AppError::new(ErrorKind::Db, other.to_string()),
        }
    }
}

const LOG_PAGES: i64 = 1000;
const TIDY_EVERY: Duration = Duration::from_secs(4);

pub struct Db {
    conn: Arc<Mutex<Connection>>,
    reader: Option<Mutex<Connection>>,
    saver: saver::Saver,
    _tidy: Option<Tidy>,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        if let Err(e) = keep_copy(&conn, &path.with_extension("before-upgrade.db")) {
            log::warn!("could not back up the database: {}", e.message);
        }
        let conn = Self::init(conn)?;
        conn.pragma_update(None, "wal_autocheckpoint", 0)?;
        let reader = Connection::open(path)?;
        reader.pragma_update(None, "query_only", "ON")?;
        reader.busy_timeout(Duration::from_secs(5))?;
        let conn = Arc::new(Mutex::new(conn));
        let saver = saver::Saver::start(&conn);
        Ok(Self {
            conn,
            reader: Some(Mutex::new(reader)),
            saver,
            _tidy: Some(Tidy::start(path.to_path_buf())),
        })
    }

    #[cfg(test)]
    pub fn memory() -> AppResult<Self> {
        Ok(Self {
            conn: Arc::new(Mutex::new(Self::init(Connection::open_in_memory()?)?)),
            reader: None,
            saver: saver::Saver::default(),
            _tidy: None,
        })
    }

    fn init(mut conn: Connection) -> AppResult<Connection> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        migrate(&mut conn)?;
        Ok(conn)
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        held(&self.conn)
    }

    pub fn reader(&self) -> MutexGuard<'_, Connection> {
        held(self.reader.as_ref().unwrap_or(&self.conn))
    }
}

struct Tidy {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Tidy {
    fn start(path: PathBuf) -> Self {
        let (stop, stopped) = mpsc::channel();
        Self {
            stop: Some(stop),
            thread: Some(std::thread::spawn(move || tidy_up(&path, &stopped))),
        }
    }
}

impl Drop for Tidy {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn tidy_up(path: &Path, stopped: &mpsc::Receiver<()>) {
    let Ok(own) = Connection::open(path) else {
        return;
    };
    let _ = own.pragma_update(None, "wal_autocheckpoint", 0);
    let log = path.with_extension("db-wal");
    while let Err(mpsc::RecvTimeoutError::Timeout) = stopped.recv_timeout(TIDY_EVERY) {
        let long = std::fs::metadata(&log).is_ok_and(|m| m.len() > LOG_PAGES as u64 * 4096);
        if long && let Err(e) = own.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(())) {
            log::debug!("the database log stays for now: {e}");
        }
    }
}

fn keep_copy(conn: &Connection, to: &Path) -> AppResult<()> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version == 0 || version as usize >= migrations::MIGRATIONS.len() {
        return Ok(());
    }
    let new = to.with_extension("part");
    let _ = std::fs::remove_file(&new);
    let made = conn
        .execute("VACUUM INTO ?1", [new.to_string_lossy()])
        .map_err(AppError::from)
        .and_then(|_| {
            std::fs::rename(&new, to).map_err(|e| AppError::new(ErrorKind::Io, e.to_string()))
        });
    if made.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    made
}

fn migrate(conn: &mut Connection) -> AppResult<()> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, sql) in migrations::MIGRATIONS
        .iter()
        .enumerate()
        .skip(version as usize)
    {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
        log::info!("applied migration {}", i + 1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_cleanly() {
        let db = Db::memory().unwrap();
        let v: i64 = db
            .conn()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v as usize, migrations::MIGRATIONS.len());
    }

    #[test]
    fn an_upgrade_keeps_a_copy_of_the_old_database() {
        let dir = std::env::temp_dir().join(crate::util::new_id());
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("zowncode.db");
        let copy = dir.join("zowncode.before-upgrade.db");
        drop(Db::open(&path).unwrap());
        assert!(!copy.exists());

        std::fs::remove_file(&path).unwrap();
        let old = Connection::open(&path).unwrap();
        for sql in &migrations::MIGRATIONS[..6] {
            old.execute_batch(sql).unwrap();
        }
        old.execute("INSERT INTO settings(key, value) VALUES ('kept', '1')", [])
            .unwrap();
        old.pragma_update(None, "user_version", 6).unwrap();
        drop(old);
        drop(Db::open(&path).unwrap());

        let kept = Connection::open(&copy).unwrap();
        let version: i64 = kept
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        let value: String = kept
            .query_row("SELECT value FROM settings WHERE key = 'kept'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!((version, value.as_str()), (6, "1"));
        drop(kept);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn architect_chats_become_architect_mode() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &migrations::MIGRATIONS[..3] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 3).unwrap();
        for (id, architect) in [("a", 1), ("b", 0)] {
            conn.execute(
                "INSERT INTO chats(id, title, provider_id, model_id, effort, approval_mode, architect,
                                   pinned, created_at, updated_at)
                 VALUES (?1, 't', 'p', 'm', 'medium', 'auto_edit', ?2, 0, 0, 0)",
                rusqlite::params![id, architect],
            )
            .unwrap();
        }
        migrate(&mut conn).unwrap();
        let mode = |id: &str| -> String {
            conn.query_row("SELECT mode FROM chats WHERE id = ?1", [id], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(mode("a"), "architect");
        assert_eq!(mode("b"), "agent");
    }
}
