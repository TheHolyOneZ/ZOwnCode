use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use serde::Serialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::St;
use crate::agent::side;
use crate::domain::{Message, Part, ProviderKind};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::git::{self, Call};
use crate::providers;
use crate::state::AppState;
use crate::worktrees;

pub(super) const QUICK: Duration = Duration::from_secs(20);
const HOOKS: Duration = Duration::from_secs(600);
const FEW: usize = 300;
const DIFF_ROOM: usize = 24_000;

const WRITER: &str = "You write git commit messages. Reply with the message only: a subject line of at most 72 \
characters that says what changed, in the style of the repository's recent commits. If the change needs explaining, add an \
empty line and up to four short lines on what changed and why. No quotes, no code fences, no sign-off lines.";

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CommitRepo {
    pub root: String,
    pub name: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub open: Vec<String>,
    pub committed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CommitDone {
    pub id: String,
    pub files: u32,
}

pub(super) struct Repo {
    pub(super) root: PathBuf,
}

impl Repo {
    async fn of(dir: &Path) -> Option<Self> {
        let here = Self {
            root: dir.to_path_buf(),
        };
        let out = here
            .git(&["rev-parse", "--show-toplevel"], None, QUICK)
            .await
            .ok()?;
        let top = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !top.is_empty()).then(|| Self {
            root: dunce::canonicalize(&top).unwrap_or_else(|_| PathBuf::from(top)),
        })
    }

    pub(super) async fn git(
        &self,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        limit: Duration,
    ) -> AppResult<Output> {
        let flags = ["--literal-pathspecs".to_string()];
        let call = Call {
            dir: &self.root,
            flags: &flags,
            env: &[],
            limit,
        };
        git::output(&call, args, stdin).await
    }

    pub(super) async fn line(&self, args: &[&str]) -> Option<String> {
        let out = self.git(args, None, QUICK).await.ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !text.is_empty()).then_some(text)
    }

    fn inside(&self, path: &Path) -> Option<String> {
        let real = path
            .parent()
            .and_then(|p| dunce::canonicalize(p).ok())
            .and_then(|p| Some(p.join(path.file_name()?)))
            .unwrap_or_else(|| path.to_path_buf());
        let rel = real.strip_prefix(&self.root).ok()?;
        Some(rel.to_string_lossy().replace('\\', "/"))
    }

    async fn sort(&self, files: &[(String, String)]) -> AppResult<(Vec<String>, Vec<String>)> {
        let mut args = vec![
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
        ];
        if files.len() <= FEW {
            args.extend(["--ignored=matching", "--"]);
            args.extend(files.iter().map(|(_, rel)| rel.as_str()));
        }
        let out = self.git(&args, None, QUICK).await?;
        if !out.status.success() {
            return Err(git::problem(&args, &out));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let states: Vec<(&str, &str)> = text
            .split('\0')
            .filter_map(|l| Some((l.get(..2)?, l.get(3..)?)))
            .collect();
        let (mut open, mut committed) = (Vec::new(), Vec::new());
        for (path, rel) in files {
            match states.iter().find(|(_, p)| covers(p, rel)) {
                Some(("!!", _)) => {}
                Some(_) => open.push(path.clone()),
                None => committed.push(path.clone()),
            }
        }
        Ok((open, committed))
    }

    pub(super) async fn commit(&self, files: &[String], message: &str) -> AppResult<CommitDone> {
        let list = files.join("\0").into_bytes();
        let from = ["--pathspec-from-file=-", "--pathspec-file-nul"];
        let add = [&["add", "-A"][..], &from].concat();
        let out = self.git(&add, Some(list.clone()), HOOKS).await?;
        if !out.status.success() {
            return Err(git::problem(&add, &out));
        }
        let commit = [&["commit", "--only", "-m", message][..], &from].concat();
        let out = self.git(&commit, Some(list), HOOKS).await?;
        if !out.status.success() {
            return Err(refused(&out));
        }
        Ok(CommitDone {
            id: self
                .line(&["rev-parse", "--short", "HEAD"])
                .await
                .unwrap_or_default(),
            files: files.len() as u32,
        })
    }

    async fn described(&self, files: &[String]) -> String {
        let mut args = vec![
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-renames",
            "HEAD",
            "--",
        ];
        args.extend(files.iter().take(FEW).map(String::as_str));
        let mut text = match self.git(&args, None, QUICK).await {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
            _ => String::new(),
        };
        for f in files {
            if text.len() > DIFF_ROOM {
                break;
            }
            if text.contains(&format!(" b/{f}\n")) {
                continue;
            }
            let bytes = std::fs::read(self.root.join(f)).unwrap_or_default();
            if bytes.contains(&0) {
                text.push_str(&format!("\nNew file {f} (not text)\n"));
            } else {
                let body: String = String::from_utf8_lossy(&bytes)
                    .chars()
                    .take(3_000)
                    .collect();
                text.push_str(&format!("\nNew file {f}:\n{body}\n"));
            }
        }
        if text.len() > DIFF_ROOM {
            let end = text.floor_char_boundary(DIFF_ROOM);
            text.truncate(end);
            text.push_str("\n… (cut)");
        }
        text
    }
}

fn covers(listed: &str, file: &str) -> bool {
    listed == file || (listed.ends_with('/') && file.starts_with(listed))
}

fn refused(out: &Output) -> AppError {
    let said = [&out.stderr, &out.stdout]
        .map(|b| String::from_utf8_lossy(b).trim().to_string())
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if said.contains("tell me who you are") {
        return AppError::invalid(
            "Git doesn't know your name yet. Run these once in a terminal: git config --global user.name \"Your Name\" \
             and git config --global user.email \"you@example.com\"",
        );
    }
    let tail: Vec<&str> = said.lines().rev().take(12).collect();
    AppError::invalid(format!(
        "Git didn't commit:\n{}",
        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
    ))
}

pub(super) async fn repos(state: &AppState, chat_id: &str) -> AppResult<Vec<(Repo, CommitRepo)>> {
    let chat = state.db.get_chat(chat_id)?;
    let copies = state.db.chat_worktrees(chat_id)?;
    let touched: Vec<PathBuf> = state
        .db
        .chat_originals(chat_id)?
        .into_iter()
        .map(|o| PathBuf::from(o.path))
        .filter(|p| worktrees::owner(&copies, p).is_none())
        .collect();
    let mut out: Vec<(Repo, CommitRepo)> = Vec::new();
    if touched.is_empty() {
        return Ok(out);
    }
    for project in state.db.projects_for(&chat) {
        let Some(repo) = Repo::of(Path::new(&project.path)).await else {
            continue;
        };
        if out.iter().any(|(r, _)| r.root == repo.root) {
            continue;
        }
        let files: Vec<(String, String)> = touched
            .iter()
            .filter_map(|p| Some((p.to_string_lossy().into_owned(), repo.inside(p)?)))
            .collect();
        if files.is_empty() {
            continue;
        }
        let (open, committed) = repo.sort(&files).await?;
        let view = CommitRepo {
            root: repo.root.to_string_lossy().into_owned(),
            name: project.name,
            branch: repo.line(&["symbolic-ref", "--short", "-q", "HEAD"]).await,
            open,
            committed,
        };
        out.push((repo, view));
    }
    Ok(out)
}

async fn chosen(state: &AppState, chat_id: &str, root: &str) -> AppResult<(Repo, Vec<String>)> {
    let (repo, view) = repos(state, chat_id)
        .await?
        .into_iter()
        .find(|(_, v)| v.root == root)
        .ok_or_else(|| AppError::not_found("This project isn't in Git."))?;
    let files: Vec<String> = view
        .open
        .iter()
        .filter_map(|p| repo.inside(Path::new(p)))
        .collect();
    if files.is_empty() {
        return Err(AppError::invalid("Everything is committed already."));
    }
    Ok((repo, files))
}

pub(super) fn asked(m: &Message) -> String {
    m.parts
        .iter()
        .filter_map(|p| match p {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(600)
        .collect()
}

pub(super) fn tidy(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("```text")
        .trim_matches('`')
        .trim()
        .trim_matches('"')
        .to_string()
}

#[tauri::command]
pub async fn commit_state(state: St<'_>, chat_id: String) -> AppResult<Vec<CommitRepo>> {
    let state = state.inner().clone();
    Ok(repos(&state, &chat_id)
        .await?
        .into_iter()
        .map(|(_, v)| v)
        .collect())
}

#[tauri::command]
pub async fn commit_message(state: St<'_>, chat_id: String, root: String) -> AppResult<String> {
    let state = state.inner().clone();
    let (repo, files) = chosen(&state, &chat_id, &root).await?;
    let chat = state.db.get_chat(&chat_id)?;
    let model = crate::agent::failover::available(&state, &chat.model);
    let cfg = state.provider_config(&model.provider_id)?;
    if cfg.kind == ProviderKind::Acp {
        return Ok(chat.title);
    }
    let request = state
        .db
        .last_request(&chat_id)?
        .map(|m| asked(&m))
        .unwrap_or_default();
    let recent = repo
        .line(&["log", "-12", "--format=%s"])
        .await
        .unwrap_or_else(|| "(none yet)".into());
    let diff = repo.described(&files).await;
    let req = side::request(
        &state,
        &cfg,
        &model.model_id,
        WRITER,
        format!(
            "<recent_commits>\n{recent}\n</recent_commits>\n\n<request>\n{request}\n</request>\n\n<changes>\n{diff}\n</changes>"
        ),
        400,
    );
    let said = tidy(&providers::complete_text(&state.http, &cfg, &req).await?);
    if said.is_empty() {
        return Err(AppError::provider("The model sent an empty message."));
    }
    Ok(said)
}

#[tauri::command]
pub async fn commit_changes(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    root: String,
    message: String,
) -> AppResult<CommitDone> {
    let state = state.inner().clone();
    if message.trim().is_empty() {
        return Err(AppError::invalid("Write a message for the commit first."));
    }
    let (repo, files) = chosen(&state, &chat_id, &root).await?;
    let done = repo.commit(&files, message.trim()).await;
    emit(&app, AgentEvent::FilesChanged { chat_id });
    done
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub async fn repo(name: &str) -> Repo {
        let dir = std::env::temp_dir().join(format!("zown-{name}-{}", crate::util::new_id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let r = Repo {
            root: dunce::canonicalize(&dir).unwrap(),
        };
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@localhost"],
            &["config", "commit.gpgsign", "false"],
        ] {
            assert!(r.git(args, None, QUICK).await.unwrap().status.success());
        }
        r
    }

    pub fn put(r: &Repo, name: &str, text: &str) -> (String, String) {
        let path = r.root.join(name);
        std::fs::write(&path, text).unwrap();
        (path.to_string_lossy().into_owned(), name.to_string())
    }

    const ODD: &str = if cfg!(windows) {
        "src/a [b].txt"
    } else {
        "src/a [b] *.txt"
    };

    #[tokio::test]
    async fn commits_only_the_named_files() {
        let r = repo("commit").await;
        let old = put(&r, "src/old.txt", "old\n");
        let gone = put(&r, "gone.txt", "bye\n");
        let ignore = put(&r, ".gitignore", "*.log\n");
        let first: Vec<String> = [&old, &gone, &ignore].map(|f| f.1.clone()).into();
        r.commit(&first, "First").await.unwrap();

        put(&r, "src/old.txt", "new\n");
        std::fs::remove_file(r.root.join("gone.txt")).unwrap();
        let odd = put(&r, ODD, "odd name\n");
        let log = put(&r, "x.log", "noise\n");
        let mine = put(&r, "mine.txt", "not part of it\n");
        r.git(&["add", "mine.txt"], None, QUICK).await.unwrap();

        let files = [old.clone(), gone.clone(), odd.clone(), log, ignore.clone()];
        let (open, committed) = r.sort(&files).await.unwrap();
        assert_eq!(open, [old.0, gone.0, odd.0]);
        assert_eq!(committed, [ignore.0]);

        let names = [old.1, gone.1, odd.1.clone()];
        assert!(
            r.described(&names)
                .await
                .contains(&format!("New file {ODD}"))
        );
        let done = r.commit(&names, "Second\n\nWith a body").await.unwrap();
        assert_eq!(done.files, 3);
        assert!(!done.id.is_empty());
        let shown = r
            .line(&["show", "--name-only", "--format=%B", "HEAD"])
            .await
            .unwrap();
        assert!(shown.starts_with("Second\n\nWith a body"));
        assert!(shown.contains(&odd.1) && !shown.contains("mine.txt"));
        assert_eq!(
            r.line(&["diff", "--cached", "--name-only"])
                .await
                .as_deref(),
            Some("mine.txt")
        );
        assert_eq!(
            r.inside(&PathBuf::from(&mine.0)).as_deref(),
            Some("mine.txt")
        );
        let _ = std::fs::remove_dir_all(&r.root);
    }

    #[test]
    fn messages_come_out_clean() {
        assert_eq!(tidy("```\nAdd tides\n```"), "Add tides");
        assert_eq!(tidy("\"Add tides\""), "Add tides");
        assert!(covers("logs/", "logs/a/b.txt") && !covers("log", "logs/a"));
    }
}
