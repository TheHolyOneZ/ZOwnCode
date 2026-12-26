use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use rusqlite::Connection;

use super::{Db, held, messages};
use crate::domain::Message;
use crate::error::AppResult;

const PAUSE: Duration = Duration::from_millis(700);
const LONGEST: Duration = Duration::from_secs(5);
const SHARE: u32 = 25;

#[derive(Default)]
struct Waiting {
    versions: u64,
    list: HashMap<String, (u64, Arc<Message>)>,
}

#[derive(Default)]
struct Shared {
    waiting: Mutex<Waiting>,
    more: Condvar,
}

#[derive(Default)]
pub(super) struct Saver {
    shared: Arc<Shared>,
    running: bool,
}

fn write_all(conn: &Mutex<Connection>, shared: &Shared) {
    let list: Vec<(u64, Arc<Message>)> = held(&shared.waiting).list.values().cloned().collect();
    for (version, m) in list {
        let row = messages::Row::of(&m);
        let conn = held(conn);
        if !held(&shared.waiting).list.contains_key(&m.id) {
            continue;
        }
        if let Err(e) = row.and_then(|r| r.write(&conn)) {
            log::error!("could not save a message: {}", e.message);
        }
        let mut waiting = held(&shared.waiting);
        if waiting
            .list
            .get(&m.id)
            .is_some_and(|(now, _)| *now == version)
        {
            waiting.list.remove(&m.id);
        }
    }
}

impl Saver {
    pub fn start(conn: &Arc<Mutex<Connection>>) -> Self {
        let shared = Arc::new(Shared::default());
        let (conn, mine): (Weak<_>, _) = (Arc::downgrade(conn), shared.clone());
        std::thread::spawn(move || {
            loop {
                {
                    let mut waiting = held(&mine.waiting);
                    while waiting.list.is_empty() {
                        let (next, _) = mine
                            .more
                            .wait_timeout(waiting, Duration::from_secs(30))
                            .unwrap_or_else(|p| p.into_inner());
                        waiting = next;
                        if conn.strong_count() == 0 {
                            return;
                        }
                    }
                }
                let Some(conn) = conn.upgrade() else { return };
                let began = Instant::now();
                write_all(&conn, &mine);
                let took = began.elapsed();
                drop(conn);
                std::thread::sleep((took * SHARE).clamp(PAUSE, LONGEST));
            }
        });
        Self {
            shared,
            running: true,
        }
    }
}

impl Db {
    pub fn keep_message(&self, m: &Message) -> AppResult<()> {
        if !self.saver.running {
            return self.upsert_message(m);
        }
        let m = Arc::new(m.clone());
        let mut waiting = held(&self.saver.shared.waiting);
        waiting.versions += 1;
        let version = waiting.versions;
        waiting.list.insert(m.id.clone(), (version, m));
        drop(waiting);
        self.saver.shared.more.notify_one();
        Ok(())
    }

    pub fn settle_messages(&self) {
        if !held(&self.saver.shared.waiting).list.is_empty() {
            write_all(&self.conn, &self.saver.shared);
        }
    }

    pub(super) fn forget_waiting(&self, id: &str) {
        held(&self.saver.shared.waiting).list.remove(id);
    }
}
