use std::path::PathBuf;

use tauri::AppHandle;

use crate::events::{AgentEvent, emit};
use crate::state::AppState;
use crate::tools::snapshot::{Change, Shot, only_looks};
use crate::util::now_ms;

const NAMED: usize = 20;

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
) -> Vec<PathBuf> {
    let [chat, message, call] = ids;
    let mut saved = Vec::new();
    for shot in shots {
        let changes = state.snapshots.changes(shot).await;
        if changes.is_empty() {
            continue;
        }
        match state
            .db
            .add_command_checkpoints(chat, message, call, &changes, shot.at)
        {
            Ok(list) => saved.extend(list),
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
}
