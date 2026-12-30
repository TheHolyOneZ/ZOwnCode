use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::St;
use crate::agent::approvals::Decision;
use crate::agent::chat_roots;
use crate::db::checkpoints::Original;
use crate::domain::{DiffKind, DiffLine, Project};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::state::AppState;
use crate::tools::{diff, guard::Roots, search};
use crate::worktrees::{self, Worktree};

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub path: String,
    pub display: String,
    pub added: u32,
    pub removed: u32,
    pub status: ChangeStatus,
}

#[derive(Debug, Serialize, TS, Clone, Copy, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum ChangeStatus {
    Modified,
    Created,
    Deleted,
}

fn projects_of(state: &AppState, chat_id: &str) -> AppResult<Vec<Project>> {
    Ok(state.db.projects_for(&state.db.get_chat(chat_id)?))
}

fn copies_of(state: &AppState, chat_id: &str) -> AppResult<Vec<Worktree>> {
    Ok(state
        .db
        .chat_worktrees(chat_id)?
        .into_iter()
        .filter(|w| Path::new(&w.root).is_dir())
        .collect())
}

async fn aside<T: Send + 'static>(
    state: &St<'_>,
    work: impl FnOnce(&AppState) -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || work(&state))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

fn binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|b| *b == 0)
}

fn text(bytes: &[u8]) -> String {
    if binary(bytes) {
        return format!("Binary file, {} bytes", bytes.len());
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[tauri::command]
pub async fn list_changes(state: St<'_>, chat_id: String) -> AppResult<Vec<ChangedFile>> {
    let copies = copies_of(&state, &chat_id)?;
    let mut out = Vec::new();
    for w in &copies {
        out.extend(worktrees::changes(&state, w).await?);
    }
    out.extend(aside(&state, move |s| recorded(s, &chat_id, &copies)).await?);
    Ok(out)
}

fn belongs(roots: &Roots, path: &Path) -> bool {
    roots.write.is_empty() || roots.write.iter().any(|r| path.starts_with(r))
}

fn recorded(state: &AppState, chat_id: &str, copies: &[Worktree]) -> AppResult<Vec<ChangedFile>> {
    let roots = chat_roots(&projects_of(state, chat_id)?);
    let mut out = Vec::new();
    for o in state.db.chat_originals(chat_id)? {
        let path = PathBuf::from(&o.path);
        if worktrees::owner(copies, &path).is_some() || !belongs(&roots, &path) {
            continue;
        }
        let current = std::fs::read(&path).ok();
        let (status, old, new) = match (&o.before, &current) {
            (None, Some(c)) => (ChangeStatus::Created, String::new(), text(c)),
            (Some(b), Some(c)) => (ChangeStatus::Modified, text(b), text(c)),
            (Some(b), None) => (ChangeStatus::Deleted, text(b), String::new()),
            (None, None) => continue,
        };
        if status == ChangeStatus::Modified && o.before == current {
            continue;
        }
        let raw = current
            .as_deref()
            .or(o.before.as_deref())
            .is_some_and(binary);
        let d = if raw {
            diff::DiffSummary::default()
        } else {
            diff::diff(&old, &new)
        };
        out.push(ChangedFile {
            display: roots.display(&path),
            path: o.path,
            added: d.added,
            removed: d.removed,
            status,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn file_diff(state: St<'_>, chat_id: String, path: String) -> AppResult<Vec<DiffLine>> {
    let copies = copies_of(&state, &chat_id)?;
    let before = match worktrees::owner(&copies, Path::new(&path)) {
        Some(w) => worktrees::before(w, Path::new(&path)).await?,
        None => {
            state
                .db
                .original(&chat_id, &path)?
                .ok_or_else(|| AppError::not_found("No changes recorded for this file."))?
                .before
        }
    };
    aside(&state, move |_| {
        let old = before.as_deref().map(text).unwrap_or_default();
        let new = std::fs::read(&path).map(|b| text(&b)).unwrap_or_default();
        Ok(diff::diff(&old, &new).lines)
    })
    .await
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ChangeHits {
    pub path: String,
    pub lines: Vec<DiffLine>,
    pub more: u32,
}

const HITS_PER_FILE: usize = 4;

fn hits(lines: Vec<DiffLine>, query: &str) -> Option<(Vec<DiffLine>, u32)> {
    let query = query.to_lowercase();
    let mut found: Vec<DiffLine> = lines
        .into_iter()
        .filter(|l| matches!(l.kind, DiffKind::Add | DiffKind::Del))
        .filter(|l| l.text.to_lowercase().contains(&query))
        .collect();
    if found.is_empty() {
        return None;
    }
    let more = found.len().saturating_sub(HITS_PER_FILE) as u32;
    found.truncate(HITS_PER_FILE);
    Some((found, more))
}

#[tauri::command]
pub async fn search_changes(
    state: St<'_>,
    chat_id: String,
    query: String,
) -> AppResult<Vec<ChangeHits>> {
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let copies = copies_of(&state, &chat_id)?;
    let mut sides: Vec<(String, Option<Vec<u8>>)> = Vec::new();
    for w in &copies {
        for f in worktrees::changes(&state, w).await? {
            let before = worktrees::before(w, Path::new(&f.path)).await?;
            sides.push((f.path, before));
        }
    }
    aside(&state, move |s| {
        let roots = chat_roots(&projects_of(s, &chat_id)?);
        let own = s.db.chat_originals(&chat_id)?.into_iter();
        sides.extend(
            own.filter(|o| worktrees::owner(&copies, Path::new(&o.path)).is_none())
                .filter(|o| belongs(&roots, Path::new(&o.path)))
                .map(|o| (o.path, o.before)),
        );
        Ok(sides
            .into_iter()
            .filter_map(|(path, before)| {
                let now = std::fs::read(&path).ok();
                if before == now || before.as_deref().or(now.as_deref()).is_none_or(binary) {
                    return None;
                }
                let old = before.as_deref().map(text).unwrap_or_default();
                let new = now.as_deref().map(text).unwrap_or_default();
                let (lines, more) = hits(diff::diff(&old, &new).lines, &query)?;
                Some(ChangeHits { path, lines, more })
            })
            .collect())
    })
    .await
}

fn revert_one(state: &AppState, chat_id: &str, path: &str) -> AppResult<()> {
    let o = state
        .db
        .original(chat_id, path)?
        .ok_or_else(|| AppError::not_found("No changes recorded for this file."))?;
    put_back(&o)?;
    state.db.clear_checkpoints(chat_id, Some(path))
}

pub(super) fn put_back(o: &Original) -> AppResult<()> {
    let p = Path::new(&o.path);
    match &o.before {
        Some(bytes) => {
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let missing = !p.exists();
            std::fs::write(p, bytes)?;
            #[cfg(unix)]
            if missing && o.exec {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))?;
            }
            #[cfg(not(unix))]
            let _ = (missing, o.exec);
        }
        None => {
            if p.exists() {
                std::fs::remove_file(p)?;
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn revert_file(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    path: String,
) -> AppResult<()> {
    state.lsp.stop_unwatched();
    let copies = copies_of(&state, &chat_id)?;
    let file = PathBuf::from(&path);
    if let Some(w) = worktrees::owner(&copies, &file) {
        worktrees::revert(&state, w, std::slice::from_ref(&file)).await?;
        state.db.clear_checkpoints(&chat_id, Some(&path))?;
    } else {
        revert_one(&state, &chat_id, &path)?;
    }
    emit(&app, AgentEvent::FilesChanged { chat_id });
    Ok(())
}

#[tauri::command]
pub async fn undo_change(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    path: String,
    at: usize,
    old: Vec<String>,
    new: Vec<String>,
) -> AppResult<()> {
    state.lsp.stop_unwatched();
    let copies = copies_of(&state, &chat_id)?;
    if worktrees::owner(&copies, Path::new(&path)).is_none()
        && state.db.original(&chat_id, &path)?.is_none()
    {
        return Err(AppError::not_found("No changes recorded for this file."));
    }
    let moved = || AppError::invalid("This file has changed since then. Look at it again first.");
    let now = std::fs::read(&path).map_err(|_| moved())?;
    let now = String::from_utf8(now).map_err(|_| moved())?;
    let back = diff::take_back(&now, at, &old, &new).ok_or_else(moved)?;
    std::fs::write(&path, back)?;
    emit(&app, AgentEvent::FilesChanged { chat_id });
    Ok(())
}

#[tauri::command]
pub async fn revert_all(app: AppHandle, state: St<'_>, chat_id: String) -> AppResult<u32> {
    state.lsp.stop_unwatched();
    let copies = copies_of(&state, &chat_id)?;
    let mut n = 0;
    for w in &copies {
        let files: Vec<PathBuf> = worktrees::changes(&state, w)
            .await?
            .into_iter()
            .map(|f| PathBuf::from(f.path))
            .collect();
        worktrees::revert(&state, w, &files).await?;
        n += files.len() as u32;
    }
    for o in state.db.chat_originals(&chat_id)? {
        if worktrees::owner(&copies, Path::new(&o.path)).is_some() {
            state.db.clear_checkpoints(&chat_id, Some(&o.path))?;
        } else {
            revert_one(&state, &chat_id, &o.path)?;
            n += 1;
        }
    }
    emit(&app, AgentEvent::FilesChanged { chat_id });
    Ok(n)
}

#[tauri::command]
pub fn resolve_approval(state: St<'_>, call_id: String, decision: Decision) -> AppResult<()> {
    if state.approvals.resolve(&call_id, decision) {
        Ok(())
    } else {
        Err(AppError::not_found(
            "That request is no longer waiting for approval.",
        ))
    }
}

#[tauri::command]
pub async fn search_files(
    state: St<'_>,
    project_ids: Vec<String>,
    query: String,
    chat_id: Option<String>,
) -> AppResult<Vec<String>> {
    let roots = chat_roots(&state.db.projects_at(&project_ids, chat_id.as_deref()));
    tauri::async_runtime::spawn_blocking(move || search::find_files(&roots, &query, 12))
        .await
        .map_err(|e| AppError::internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_lines_are_searched() {
        let d = diff::diff(
            "keep Needle\nold needle\nx\n",
            "keep Needle\nnew NEEDLE\ny\n",
        );
        let (lines, more) = hits(d.lines, "needle").unwrap();
        assert_eq!((lines.len(), more), (2, 0));
        assert!(hits(diff::diff("a needle\n", "a needle\nb\n").lines, "needle").is_none());
        let many = "needle\n".repeat(9);
        assert_eq!(hits(diff::diff("", &many).lines, "needle").unwrap().1, 5);
    }
}
