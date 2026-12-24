use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use tauri::{Context, Runtime};

const APP: &str = "com.zowncode.app";
const DEV: &str = "com.zowncode.dev";
const NAME: &str = "ZOwnCode Dev";
const DB: &str = "zowncode.db";

pub fn set_apart<R: Runtime>(context: &mut Context<R>) {
    let config = context.config_mut();
    if config.identifier != APP {
        return;
    }
    config.identifier = DEV.into();
    config.product_name = Some(NAME.into());
    for w in &mut config.app.windows {
        w.title = NAME.into();
    }
}

pub fn fill(data_dir: &Path) {
    if data_dir.file_name().is_none_or(|n| n != DEV) || data_dir.join(DB).exists() {
        return;
    }
    let app = data_dir.with_file_name(APP);
    if !app.join(DB).is_file() {
        return;
    }
    match take_over(&app, data_dir) {
        Ok(()) => {
            println!("{NAME} starts with a copy of the chats, projects and settings of ZOwnCode.")
        }
        Err(e) => {
            println!("{NAME} starts empty, because the data of ZOwnCode couldn't be copied: {e}")
        }
    }
}

fn take_over(from: &Path, to: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(to)?;
    let part = to.join("zowncode.part");
    let _ = std::fs::remove_file(&part);
    Connection::open_with_flags(from.join(DB), OpenFlags::SQLITE_OPEN_READ_ONLY)?
        .execute("VACUUM INTO ?1", [part.to_string_lossy()])?;
    let copy = Connection::open(&part)?;
    copy.execute_batch("DELETE FROM active_runs; DELETE FROM worktrees;")?;
    drop(copy);
    copy_folder(&from.join("skills"), &to.join("skills"));
    std::fs::rename(&part, to.join(DB))?;
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) {
    let Ok(list) = std::fs::read_dir(from) else {
        return;
    };
    let _ = std::fs::create_dir_all(to);
    for e in list.filter_map(Result::ok) {
        let (path, target) = (e.path(), to.join(e.file_name()));
        match e.file_type() {
            Ok(t) if t.is_dir() => copy_folder(&path, &target),
            Ok(t) if t.is_file() => {
                let _ = std::fs::copy(&path, &target);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_leaves_the_original_alone_and_owns_no_work_in_progress() {
        let base = std::env::temp_dir().join(format!("zown-dev-{}", crate::util::new_id()));
        let (app, dev) = (base.join(APP), base.join(DEV));
        std::fs::create_dir_all(app.join("skills/one")).unwrap();
        std::fs::write(app.join("skills/one/SKILL.md"), "hi").unwrap();
        let count = |dir: &Path, table: &str| -> i64 {
            Connection::open(dir.join(DB))
                .unwrap()
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        Connection::open(app.join(DB))
            .unwrap()
            .execute_batch(
                "CREATE TABLE chats(id); CREATE TABLE active_runs(id); CREATE TABLE worktrees(id);
                 INSERT INTO chats VALUES (1); INSERT INTO active_runs VALUES (1); INSERT INTO worktrees VALUES (1);",
            )
            .unwrap();
        fill(&dev);
        assert_eq!((count(&dev, "chats"), count(&dev, "active_runs")), (1, 0));
        assert_eq!((count(&dev, "worktrees"), count(&app, "worktrees")), (0, 1));
        assert_eq!(count(&app, "active_runs"), 1);
        assert!(dev.join("skills/one/SKILL.md").is_file());
        Connection::open(dev.join(DB))
            .unwrap()
            .execute("DELETE FROM chats", [])
            .unwrap();
        fill(&dev);
        assert_eq!(count(&dev, "chats"), 0);
        fill(&app);
        let _ = std::fs::remove_dir_all(base);
    }
}
