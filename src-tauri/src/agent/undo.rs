use std::path::{Path, PathBuf};

use tauri::AppHandle;

use crate::domain::{FileChange, FileDiff, ToolMeta};
use crate::events::{AgentEvent, emit};
use crate::state::AppState;
use crate::tools::diff;
use crate::tools::snapshot::{Change, Shot, only_looks};
use crate::util::now_ms;

const NAMED: usize = 20;
const SHOWN_FILES: usize = 12;
const SHOWN_LINES: usize = 160;
const SHOWN_IN_ALL: usize = 480;
const WORTH_READING: usize = 512 * 1024;

const MADE_BY_TOOLS: [&str; 9] = [
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "Cargo.lock",
    "poetry.lock",
    "uv.lock",
    "composer.lock",
    "Gemfile.lock",
];

fn dull(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    MADE_BY_TOOLS.contains(&name.as_ref())
        || name.ends_with(".map")
        || name.contains(".min.")
        || path
            .components()
            .any(|c| matches!(c.as_os_str().to_str(), Some("dist" | "build" | "out")))
}

fn readable(bytes: Option<&Vec<u8>>) -> bool {
    bytes.is_none_or(|b| b.len() <= WORTH_READING && !b.iter().take(8000).any(|c| *c == 0))
}

pub fn diffs(changes: &[Change], shown: impl Fn(&Path) -> String) -> Vec<FileDiff> {
    let mut order: Vec<&Change> = changes.iter().collect();
    order.sort_by_key(|c| dull(&c.path));
    let mut left = SHOWN_IN_ALL;
    order
        .into_iter()
        .take(SHOWN_FILES)
        .map(|c| {
            let change = match (&c.before, &c.after) {
                (None, _) => FileChange::Created,
                (_, None) => FileChange::Deleted,
                _ => FileChange::Modified,
            };
            let text = |b: &Option<Vec<u8>>| {
                String::from_utf8_lossy(b.as_deref().unwrap_or_default()).into_owned()
            };
            let mut d = if readable(c.before.as_ref()) && readable(c.after.as_ref()) {
                diff::diff(&text(&c.before), &text(&c.after))
            } else {
                diff::DiffSummary::default()
            };
            let most = if dull(&c.path) || change == FileChange::Deleted {
                0
            } else {
                SHOWN_LINES.min(left)
            };
            d.lines.truncate(most);
            left -= d.lines.len();
            FileDiff {
                path: shown(&c.path),
                change,
                added: d.added,
                removed: d.removed,
                lines: d.lines,
                outside: None,
            }
        })
        .collect()
}

pub fn outside_diffs(changes: &[Change]) -> Vec<FileDiff> {
    let mut list = diffs(changes, |p| p.to_string_lossy().into_owned());
    for d in &mut list {
        d.outside = Some(true);
    }
    list
}

pub fn put_in(meta: &mut Option<ToolMeta>, count: usize, list: Vec<FileDiff>) {
    if let Some(ToolMeta::Command { changed, files, .. }) = meta
        && count > 0
    {
        *changed = Some(changed.unwrap_or_default() + count as u32);
        files.get_or_insert_default().extend(list);
    }
}

pub async fn before(state: &AppState, roots: &[PathBuf], command: &str) -> Vec<Shot> {
    if only_looks(command) {
        return Vec::new();
    }
    state.snapshots.take_all(roots).await
}

pub async fn after(
    state: &AppState,
    app: &AppHandle,
    ids: [&str; 3],
    shots: &[Shot],
) -> Vec<Change> {
    let [chat, message, call] = ids;
    let mut saved: Vec<Change> = Vec::new();
    for shot in shots {
        let changes = state.snapshots.changes(shot).await;
        if changes.is_empty() {
            continue;
        }
        match state
            .db
            .add_command_checkpoints(chat, message, call, &changes, shot.at)
        {
            Ok(list) => saved.extend(changes.into_iter().filter(|c| list.contains(&c.path))),
            Err(e) => log::error!("no undo points for a command: {}", e.message),
        }
    }
    if !saved.is_empty() {
        emit(
            app,
            AgentEvent::FilesChanged {
                chat_id: chat.to_string(),
            },
        );
    }
    saved
}

pub async fn follow(
    state: &AppState,
    app: &AppHandle,
    ids: [&str; 2],
    trail: &mut [Shot],
    calls: &[(String, PathBuf)],
) -> Vec<Change> {
    let [chat, message] = ids;
    let mut all = Vec::new();
    let mut saved = false;
    for shot in trail.iter_mut() {
        let Some((mut next, mut changes)) = state.snapshots.step(shot).await else {
            continue;
        };
        let Some((first, _)) = calls.first() else {
            continue;
        };
        for (call, path) in calls {
            let (own, rest): (Vec<_>, Vec<_>) = changes.into_iter().partition(|c| c.path == *path);
            saved |= keep(state, [chat, message, call], &own, shot.at);
            all.extend(own);
            changes = rest;
        }
        saved |= keep(state, [chat, message, first], &changes, shot.at);
        all.extend(changes);
        next.at = now_ms() + 1;
        *shot = next;
    }
    if saved {
        emit(
            app,
            AgentEvent::FilesChanged {
                chat_id: chat.to_string(),
            },
        );
    }
    all
}

fn keep(state: &AppState, ids: [&str; 3], changes: &[Change], since: i64) -> bool {
    let [chat, message, call] = ids;
    if changes.is_empty() {
        return false;
    }
    match state
        .db
        .add_command_checkpoints(chat, message, call, changes, since)
    {
        Ok(list) => !list.is_empty(),
        Err(e) => {
            log::error!("no undo points for a command: {}", e.message);
            false
        }
    }
}

pub fn note(names: &[String]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let more = names.len().saturating_sub(NAMED);
    let mut text = format!(
        "\n[files changed by this command: {}",
        names[..names.len().min(NAMED)].join(", ")
    );
    if more > 0 {
        text.push_str(&format!(" and {more} more"));
    }
    text.push(']');
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_only_the_first_files() {
        let names: Vec<String> = (0..25).map(|i| format!("f{i}")).collect();
        assert!(super::note(&names).ends_with("f19 and 5 more]"));
        assert_eq!(
            super::note(&names[..1]),
            "\n[files changed by this command: f0]"
        );
        assert_eq!(super::note(&[]), "");
    }

    fn change(path: &str, before: Option<&str>, after: Option<&str>) -> super::Change {
        let bytes = |t: Option<&str>| t.map(|t| t.as_bytes().to_vec());
        super::Change {
            path: path.into(),
            before: bytes(before),
            after: bytes(after),
            exec: false,
        }
    }

    #[test]
    fn a_command_shows_the_code_it_changed() {
        use crate::domain::FileChange;
        let long = "line\n".repeat(900);
        let list = [
            change("/p/pnpm-lock.yaml", Some("a\n"), Some("b\nc\n")),
            change("/p/src/a.ts", Some("one\ntwo\n"), Some("one\n2\n")),
            change("/p/new.txt", None, Some(&long)),
            change("/p/gone.ts", Some("x\n"), None),
            change("/p/logo.png", Some("\0a"), Some("\0b")),
        ];
        let shown = super::diffs(&list, |p| {
            p.strip_prefix("/p").unwrap().to_string_lossy().into_owned()
        });
        let of = |name: &str| shown.iter().find(|f| f.path == name).unwrap();
        assert_eq!(shown[0].path, "src/a.ts");
        assert_eq!(shown.last().unwrap().path, "pnpm-lock.yaml");
        assert_eq!((of("src/a.ts").added, of("src/a.ts").removed), (1, 1));
        assert_eq!(of("src/a.ts").lines.len(), 4);
        assert_eq!(of("new.txt").added, 900);
        assert_eq!(of("new.txt").lines.len(), super::SHOWN_LINES);
        assert_eq!(of("new.txt").change, FileChange::Created);
        assert_eq!(of("gone.ts").change, FileChange::Deleted);
        assert!(of("gone.ts").lines.is_empty());
        assert!(of("logo.png").lines.is_empty());
        assert_eq!(of("pnpm-lock.yaml").added, 2);
        assert!(of("pnpm-lock.yaml").lines.is_empty());
    }
}
