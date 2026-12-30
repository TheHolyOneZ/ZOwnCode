use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use ts_rs::TS;

use crate::commands::changes::{ChangeStatus, ChangedFile};
use crate::domain::{Chat, Project};
use crate::error::{AppError, AppResult};
use crate::git::{self, Call, joined, parts, problem};
use crate::state::AppState;
use crate::util::{new_id, now_ms};

const QUICK: Duration = Duration::from_secs(30);
const SLOW: Duration = Duration::from_secs(300);
const MAX_FILE: u64 = 50 * 1024 * 1024;
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;
const MAX_LISTED: usize = 2_000;
const INCLUDE: &str = ".worktreeinclude";
const BASE_REF: &str = "refs/worktree/start";
const MINE: &str = "worktree/this-chat";
const THEIRS: &str = "worktree/project";

#[derive(Debug, Clone)]
pub struct Worktree {
    pub chat_id: String,
    pub project_id: String,
    pub repo: String,
    pub root: String,
    pub path: String,
    pub branch: String,
    pub base: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct OwnCopy {
    pub chat_id: String,
    pub project_id: String,
    pub path: String,
    pub branch: String,
    pub missing: bool,
}

impl From<&Worktree> for OwnCopy {
    fn from(w: &Worktree) -> Self {
        Self {
            chat_id: w.chat_id.clone(),
            project_id: w.project_id.clone(),
            path: w.path.clone(),
            branch: w.branch.clone(),
            missing: !Path::new(&w.root).is_dir(),
        }
    }
}

#[derive(Debug, Default, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub files: u32,
    pub conflicts: Vec<String>,
    pub left_out: Vec<String>,
}

#[derive(Clone)]
struct Undo {
    project_id: String,
    base: String,
    before: String,
    after: String,
}

type Shared = Arc<tokio::sync::Mutex<()>>;

#[derive(Default)]
pub struct Worktrees {
    locks: Mutex<HashMap<String, Shared>>,
    undo: Mutex<HashMap<String, Vec<Undo>>>,
}

impl Worktrees {
    fn lock(&self, repo: &str) -> Shared {
        self.locks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(repo.to_string())
            .or_default()
            .clone()
    }

    fn remember(&self, chat_id: &str, list: Vec<Undo>) {
        self.undo
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(chat_id.to_string(), list);
    }

    fn take(&self, chat_id: &str) -> Vec<Undo> {
        self.undo
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(chat_id)
            .unwrap_or_default()
    }
}

fn place(data_dir: &Path) -> PathBuf {
    let spaced = |p: &Path| p.to_string_lossy().contains(char::is_whitespace);
    let home =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    match home {
        Some(h) if spaced(data_dir) && !spaced(&h) => h.join(".zowncode").join("worktrees"),
        _ => data_dir.join("worktrees"),
    }
}

fn slug(text: &str, words: usize) -> String {
    let clean: String = text
        .chars()
        .take(200)
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let mut out = clean
        .split_whitespace()
        .take(words)
        .collect::<Vec<_>>()
        .join("-");
    out.truncate(40);
    out.trim_end_matches('-').to_string()
}

struct Captured {
    tree: String,
    left_out: Vec<String>,
}

struct Tree {
    dir: PathBuf,
    index: Option<PathBuf>,
}

impl Tree {
    fn at(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            index: None,
        }
    }

    async fn output(
        &self,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        limit: Duration,
    ) -> AppResult<Output> {
        let flags = [
            "-c".to_string(),
            "core.hooksPath=zowncode-runs-no-hooks".into(),
            "-c".into(),
            "commit.gpgsign=false".into(),
        ];
        let me = OsStr::new("ZOwnCode");
        let mail = OsStr::new("zowncode@localhost");
        let mut env = vec![
            ("GIT_AUTHOR_NAME", me),
            ("GIT_AUTHOR_EMAIL", mail),
            ("GIT_COMMITTER_NAME", me),
            ("GIT_COMMITTER_EMAIL", mail),
        ];
        if let Some(index) = &self.index {
            env.push(("GIT_INDEX_FILE", index.as_os_str()));
        }
        let call = Call {
            dir: &self.dir,
            flags: &flags,
            env: &env,
            limit,
        };
        git::output(&call, args, stdin).await
    }

    async fn run(
        &self,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        limit: Duration,
    ) -> AppResult<Vec<u8>> {
        let out = self.output(args, stdin, limit).await?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(problem(args, &out))
        }
    }

    async fn line(&self, args: &[&str]) -> AppResult<String> {
        let out = self.run(args, None, QUICK).await?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    async fn is(&self, args: &[&str]) -> bool {
        self.output(args, None, QUICK)
            .await
            .is_ok_and(|o| o.status.success())
    }

    async fn capture(&self) -> AppResult<Captured> {
        let listed = self
            .run(
                &[
                    "ls-files",
                    "-z",
                    "--modified",
                    "--deleted",
                    "--others",
                    "--exclude-standard",
                ],
                None,
                SLOW,
            )
            .await?;
        let paths: HashSet<String> = parts(&listed).filter(|p| !p.ends_with('/')).collect();
        let mut left_out = Vec::new();
        let mut take = Vec::with_capacity(paths.len());
        let mut total = 0_u64;
        for path in paths {
            let full = self.dir.join(&path);
            match std::fs::symlink_metadata(&full) {
                Ok(m) if m.is_file() => {
                    if m.len() > MAX_FILE || std::fs::File::open(&full).is_err() {
                        left_out.push(path);
                        continue;
                    }
                    total += m.len();
                    take.push(path);
                }
                Ok(m) if m.is_dir() => {}
                _ => take.push(path),
            }
        }
        if total > MAX_TOTAL {
            return Err(AppError::invalid(format!(
                "There are {} MB of files that Git doesn't have yet in {}. Commit them or add them to .gitignore first.",
                total / 1024 / 1024,
                self.dir.display()
            )));
        }
        if !take.is_empty() {
            self.run(
                &[
                    "update-index",
                    "-z",
                    "--add",
                    "--remove",
                    "--replace",
                    "--stdin",
                ],
                Some(joined(take)),
                SLOW,
            )
            .await?;
        }
        left_out.sort();
        Ok(Captured {
            tree: self.line(&["write-tree"]).await?,
            left_out,
        })
    }

    async fn commit(&self, tree: &str, parent: &str, note: &str) -> AppResult<String> {
        self.line(&["commit-tree", tree, "-p", parent, "-m", note])
            .await
    }

    async fn tree_of(&self, commit: &str) -> AppResult<String> {
        self.line(&["rev-parse", "--verify", &format!("{commit}^{{tree}}")])
            .await
    }

    async fn touched(&self, from: &str, to: &str) -> AppResult<Vec<String>> {
        let out = self
            .run(
                &[
                    "diff-tree",
                    "-r",
                    "-z",
                    "--name-only",
                    "--no-renames",
                    from,
                    to,
                ],
                None,
                SLOW,
            )
            .await?;
        Ok(parts(&out).collect())
    }

    async fn patch(&self, from: &str, to: &str) -> AppResult<Vec<u8>> {
        self.run(
            &[
                "diff-tree",
                "-r",
                "-p",
                "--binary",
                "--full-index",
                "--no-renames",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                from,
                to,
            ],
            None,
            SLOW,
        )
        .await
    }

    async fn write(&self, from: &str, to: &str) -> AppResult<()> {
        let patch = self.patch(from, to).await?;
        if patch.is_empty() {
            return Ok(());
        }
        self.run(
            &[
                "apply",
                "--whitespace=nowarn",
                "--no-ignore-whitespace",
                "-",
            ],
            Some(patch),
            SLOW,
        )
        .await
        .map_err(|e| {
            log::warn!("could not write changes: {}", e.message);
            AppError::invalid(
                "Some of these files changed while they were being written, so nothing was touched. Try again.",
            )
        })?;
        Ok(())
    }

    async fn unsettled(&self, commit: &str) -> AppResult<Vec<String>> {
        let mark = format!("<<<<<<< {MINE}");
        let args = ["grep", "-l", "-z", "-F", "-e", &mark, commit];
        let out = self.output(&args, None, SLOW).await?;
        match out.status.code() {
            Some(0) => Ok(parts(&out.stdout)
                .map(|p| match p.split_once(':') {
                    Some((_, path)) => path.to_string(),
                    None => p,
                })
                .collect()),
            Some(1) => Ok(Vec::new()),
            _ => Err(problem(&args, &out)),
        }
    }

    async fn merge(
        &self,
        base: &str,
        mine: &str,
        theirs: &str,
    ) -> AppResult<(String, Vec<String>)> {
        for (name, commit) in [(MINE, mine), (THEIRS, theirs)] {
            self.run(
                &["update-ref", &format!("refs/{name}"), commit],
                None,
                QUICK,
            )
            .await?;
        }
        let args = [
            "merge-tree",
            "--write-tree",
            "-z",
            "--name-only",
            "--no-messages",
            MINE,
            THEIRS,
        ];
        let out = self.output(&args, None, SLOW).await?;
        if matches!(out.status.code(), Some(0 | 1)) {
            let mut said = parts(&out.stdout);
            let tree = said
                .next()
                .ok_or_else(|| AppError::internal("short reply from git"))?;
            let mut files: Vec<String> = said.collect();
            files.dedup();
            return Ok((tree, files));
        }
        log::info!("merging the old way: {}", problem(&args, &out).message);
        self.merge_strictly(base, mine, theirs).await
    }

    async fn merge_strictly(
        &self,
        base: &str,
        mine: &str,
        theirs: &str,
    ) -> AppResult<(String, Vec<String>)> {
        let index = std::env::temp_dir().join(format!("zowncode-merge-{}", new_id()));
        let aside = Tree {
            dir: self.dir.clone(),
            index: Some(index.clone()),
        };
        let result = async {
            aside.run(&["read-tree", mine], None, SLOW).await?;
            let patch = self.patch(base, theirs).await?;
            if patch.is_empty() {
                return Ok((self.tree_of(mine).await?, Vec::new()));
            }
            let args = ["apply", "--cached", "--whitespace=nowarn", "-"];
            let out = aside.output(&args, Some(patch), SLOW).await?;
            if out.status.success() {
                return Ok((aside.line(&["write-tree"]).await?, Vec::new()));
            }
            let files = refused(&String::from_utf8_lossy(&out.stderr));
            if files.is_empty() {
                return Err(problem(&args, &out));
            }
            Ok((String::new(), files))
        }
        .await;
        let _ = std::fs::remove_file(index);
        result
    }
}

fn refused(stderr: &str) -> Vec<String> {
    let mut out: Vec<String> = stderr
        .lines()
        .filter_map(|l| l.strip_prefix("error: "))
        .filter_map(|l| {
            if let Some(rest) = l.strip_prefix("patch failed: ") {
                return rest.rsplit_once(':').map(|(p, _)| p.to_string());
            }
            [
                ": already exists in index",
                ": does not exist in index",
                ": patch does not apply",
            ]
            .iter()
            .find_map(|end| l.strip_suffix(end))
            .map(str::to_string)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn seed(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::copy(from, to)?;
    let time = std::fs::metadata(from)?.modified()?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(to)?
        .set_modified(time)
}

struct Source {
    tree: Tree,
    prefix: String,
    index: PathBuf,
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.index);
    }
}

async fn source(project: &Project) -> AppResult<Source> {
    let dir = dunce::canonicalize(&project.path)
        .map_err(|_| AppError::not_found(format!("The folder of {} is missing.", project.name)))?;
    let here = Tree::at(&dir);
    let top = here
        .output(&["rev-parse", "--show-toplevel"], None, QUICK)
        .await?;
    if String::from_utf8_lossy(&top.stderr).contains("dubious ownership") {
        return Err(AppError::invalid(format!(
            "Git doesn't trust the folder of {}, because another user owns it.",
            project.name
        )));
    }
    let top = String::from_utf8_lossy(&top.stdout).trim().to_string();
    if top.is_empty() {
        return Err(AppError::invalid(format!(
            "{} isn't a Git repository, so a chat can't get its own copy of it.",
            project.name
        )));
    }
    if !here.is(&["rev-parse", "--verify", "--quiet", "HEAD"]).await {
        return Err(AppError::invalid(format!(
            "{} has no commits yet. Make a first commit, then a chat can get its own copy.",
            project.name
        )));
    }
    let prefix = here.line(&["rev-parse", "--show-prefix"]).await?;
    let used = here
        .line(&["rev-parse", "--path-format=absolute", "--git-path", "index"])
        .await?;
    let index = std::env::temp_dir().join(format!("zowncode-index-{}", new_id()));
    if Path::new(&used).is_file() {
        seed(Path::new(&used), &index)?;
    }
    Ok(Source {
        tree: Tree {
            dir: dunce::canonicalize(&top).unwrap_or_else(|_| PathBuf::from(top)),
            index: Some(index.clone()),
        },
        prefix,
        index,
    })
}

pub async fn possible(project: &Project) -> AppResult<()> {
    source(project).await.map(|_| ())
}

impl Worktree {
    fn dir(&self) -> &Path {
        Path::new(&self.root)
    }

    async fn tree(&self) -> AppResult<Tree> {
        if !self.dir().is_dir() {
            return Err(AppError::not_found(format!(
                "This chat's own copy is gone from the disk. It was at {}.",
                self.root
            )));
        }
        let plain = Tree::at(self.dir());
        let git_dir = PathBuf::from(plain.line(&["rev-parse", "--absolute-git-dir"]).await?);
        let index = git_dir.join("zowncode-index");
        if !index.is_file() {
            seed(&git_dir.join("index"), &index)?;
        }
        Ok(Tree {
            index: Some(index),
            ..plain
        })
    }

    async fn set_base(&mut self, state: &AppState, tree: &Tree, commit: &str) -> AppResult<()> {
        tree.run(&["update-ref", BASE_REF, commit], None, QUICK)
            .await?;
        self.base = commit.to_string();
        state.db.save_worktree(self)
    }
}

async fn free_branch(tree: &Tree, wanted: &str) -> String {
    let mut name = wanted.to_string();
    let mut n = 2;
    while tree
        .is(&[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ])
        .await
    {
        name = format!("{wanted}-{n}");
        n += 1;
    }
    name
}

async fn bring_ignored(from: &Tree, to: &Path) -> AppResult<()> {
    if !from.dir.join(INCLUDE).is_file() {
        return Ok(());
    }
    let listed = from
        .run(
            &[
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                &format!("--exclude-from={INCLUDE}"),
            ],
            None,
            SLOW,
        )
        .await?;
    for path in parts(&listed) {
        let target = to.join(&path);
        if target.exists() || path.ends_with('/') {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if let Err(e) = std::fs::copy(from.dir.join(&path), &target) {
            log::warn!("could not copy {path}: {e}");
        }
    }
    Ok(())
}

async fn make(
    state: &AppState,
    chat_id: &str,
    project: &Project,
    hint: &str,
    from: Option<&Worktree>,
) -> AppResult<Worktree> {
    let source = source(project).await?;
    let repo = source.tree.dir.to_string_lossy().into_owned();
    let lock = state.worktrees.lock(&repo);
    let _held = lock.lock().await;

    let (base, files, head) = match from {
        Some(w) => {
            let tree = w.tree().await?;
            let head = tree.line(&["rev-parse", "HEAD"]).await?;
            let now = tree.capture().await?;
            let files = tree.commit(&now.tree, &w.base, "Copied chat").await?;
            (w.base.clone(), files, head)
        }
        None => {
            let head = source.tree.line(&["rev-parse", "HEAD"]).await?;
            let now = source.tree.capture().await?;
            let base = source
                .tree
                .commit(&now.tree, &head, "Where this chat started")
                .await?;
            (base.clone(), base, head)
        }
    };

    let id = new_id();
    let key = &id[id.len() - 6..];
    let named = |text: String, or: &str| {
        if text.is_empty() {
            or.to_string()
        } else {
            text
        }
    };
    let home = place(&state.data_dir);
    std::fs::create_dir_all(&home)?;
    let root = dunce::canonicalize(&home)?.join(format!(
        "{}-{key}",
        named(slug(&project.name, 4), "project")
    ));
    let repo_tree = Tree::at(&source.tree.dir);
    let branch = free_branch(
        &repo_tree,
        &format!("zown/{}", named(slug(hint, 5), &format!("chat-{key}"))),
    )
    .await;
    let root_s = root.to_string_lossy().into_owned();
    repo_tree
        .run(
            &[
                "worktree",
                "add",
                "--quiet",
                "--no-checkout",
                "--no-track",
                "-b",
                &branch,
                &root_s,
                &head,
            ],
            None,
            QUICK,
        )
        .await?;

    let mut made = Worktree {
        chat_id: chat_id.to_string(),
        project_id: project.id.clone(),
        repo,
        path: root
            .join(source.prefix.trim_end_matches('/'))
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_string(),
        root: root_s,
        branch,
        base: base.clone(),
        created_at: now_ms(),
    };
    let filled = async {
        let plain = Tree::at(&root);
        plain
            .run(&["read-tree", "--reset", "-u", &files], None, SLOW)
            .await?;
        let tree = made.tree().await?;
        plain.run(&["reset", "--quiet"], None, SLOW).await?;
        std::fs::create_dir_all(&made.path)?;
        bring_ignored(&source.tree, &root).await?;
        made.set_base(state, &tree, &base).await
    }
    .await;
    if let Err(e) = filled {
        remove(&made, false).await;
        return Err(e);
    }
    Ok(made)
}

async fn remove(w: &Worktree, keep: bool) {
    let repo = Tree::at(&w.repo);
    let gone = repo
        .run(
            &["worktree", "remove", "--force", "--force", &w.root],
            None,
            SLOW,
        )
        .await;
    if gone.is_err()
        && w.dir().is_dir()
        && let Err(e) = std::fs::remove_dir_all(w.dir())
    {
        log::warn!("could not remove {}: {e}", w.root);
    }
    let _ = repo.run(&["worktree", "prune"], None, QUICK).await;
    if !keep {
        let _ = repo
            .run(&["branch", "--quiet", "-D", &w.branch], None, QUICK)
            .await;
    }
}

async fn save_unfinished(w: &Worktree) -> AppResult<Option<String>> {
    let repo = Tree::at(&w.repo);
    let own_commits = |branch: &str| {
        let branch = branch.to_string();
        let repo = &repo;
        async move {
            repo.line(&[
                "rev-list",
                "--max-count=1",
                &format!("refs/heads/{branch}"),
                "--not",
                "HEAD",
                &format!("--exclude={branch}"),
                "--branches",
                "--remotes",
            ])
            .await
            .is_ok_and(|l| !l.is_empty())
        }
    };
    if !w.dir().is_dir() {
        return Ok(own_commits(&w.branch).await.then(|| w.branch.clone()));
    }
    let tree = w.tree().await?;
    let now = tree.capture().await?;
    let head = tree.line(&["rev-parse", "HEAD"]).await?;
    let unfinished =
        now.tree != tree.tree_of(&w.base).await? && now.tree != tree.tree_of(&head).await?;
    if !unfinished {
        return Ok(own_commits(&w.branch).await.then(|| w.branch.clone()));
    }
    let commit = tree
        .commit(&now.tree, &head, "Unfinished work from a ZOwnCode chat")
        .await?;
    let onto = format!("refs/heads/{}", w.branch);
    let branch = if tree
        .is(&["merge-base", "--is-ancestor", &onto, &head])
        .await
    {
        w.branch.clone()
    } else {
        free_branch(&repo, &w.branch).await
    };
    tree.run(
        &["update-ref", &format!("refs/heads/{branch}"), &commit],
        None,
        QUICK,
    )
    .await?;
    Ok(Some(branch))
}

async fn release(state: &AppState, w: &Worktree) -> AppResult<Option<String>> {
    let lock = state.worktrees.lock(&w.repo);
    let _held = lock.lock().await;
    let kept = if Path::new(&w.repo).is_dir() {
        let kept = save_unfinished(w).await?;
        remove(w, kept.as_deref() == Some(w.branch.as_str())).await;
        kept
    } else {
        None
    };
    state.db.drop_worktree(w)?;
    Ok(kept)
}

pub async fn release_all(state: &AppState, list: Vec<Worktree>) -> Vec<String> {
    let mut kept = Vec::new();
    for w in list {
        state.worktrees.take(&w.chat_id);
        match release(state, &w).await {
            Ok(branch) => kept.extend(branch),
            Err(e) => log::warn!("{} stays on disk: {}", w.root, e.message),
        }
    }
    kept
}

pub async fn start(state: &AppState, chat: &Chat, hint: &str) -> AppResult<Vec<OwnCopy>> {
    if chat.project_ids.is_empty() {
        return Err(AppError::invalid(
            "Add a project to this chat first, then it can get its own copy.",
        ));
    }
    let held = state.db.chat_worktrees(&chat.id)?;
    let mut made = Vec::new();
    for id in &chat.project_ids {
        if held.iter().any(|w| &w.project_id == id) {
            continue;
        }
        let project = state.db.get_project(id)?;
        match make(state, &chat.id, &project, hint, None).await {
            Ok(w) => made.push(w),
            Err(e) => {
                release_all(state, made).await;
                return Err(e);
            }
        }
    }
    Ok(held.iter().chain(&made).map(OwnCopy::from).collect())
}

pub async fn follow(state: &AppState, chat: &Chat) -> AppResult<()> {
    let held = state.db.chat_worktrees(&chat.id)?;
    if held.is_empty() {
        return Ok(());
    }
    for w in &held {
        if chat.project_ids.contains(&w.project_id) && !w.dir().is_dir() {
            return Err(AppError::not_found(
                "This chat's own copy of the project is gone from the disk. Open Changes and choose \"Work in the project itself\" to go on without it.",
            ));
        }
    }
    if chat
        .project_ids
        .iter()
        .any(|id| !held.iter().any(|w| &w.project_id == id))
    {
        start(state, chat, &chat.title).await?;
    }
    Ok(())
}

pub async fn fork(state: &AppState, from: &str, to: &Chat) -> AppResult<()> {
    for w in state.db.chat_worktrees(from)? {
        let project = state.db.get_project(&w.project_id)?;
        make(state, &to.id, &project, &to.title, Some(&w)).await?;
    }
    Ok(())
}

pub fn prompt_note(state: &AppState, chat: &Chat) -> Option<String> {
    let copies = state.db.chat_worktrees(&chat.id).ok()?;
    let list: Vec<String> = copies
        .iter()
        .filter(|w| chat.project_ids.contains(&w.project_id))
        .filter_map(|w| {
            let original = state.db.get_project(&w.project_id).ok()?;
            Some(format!(
                "- {}: work in {} (branch {}). The user's own folder is {}.",
                original.name, w.path, w.branch, original.path
            ))
        })
        .collect();
    (!list.is_empty()).then(|| {
        format!(
            "<own_copy>\nThis chat works in its own copy of the project, a Git worktree, so it can't get in the way of \
             the user or of other chats:\n{}\nIt started with the user's uncommitted changes, so those show up in git \
             status too. Never edit the user's own folder. The user brings your changes over with a button when they \
             are happy, so don't merge, push or commit for that. Files that Git ignores, such as node_modules, build \
             output and .env files, are not in the copy: install dependencies when a command needs them, and ask the \
             user for anything secret.\n</own_copy>",
            list.join("\n")
        )
    })
}

pub fn owner<'a>(list: &'a [Worktree], path: &Path) -> Option<&'a Worktree> {
    list.iter().find(|w| path.starts_with(w.dir()))
}

pub async fn changes(state: &AppState, w: &Worktree) -> AppResult<Vec<ChangedFile>> {
    let lock = state.worktrees.lock(&w.repo);
    let _held = lock.lock().await;
    let tree = w.tree().await?;
    let now = tree.capture().await?;
    let out = tree
        .run(
            &[
                "diff-tree",
                "-r",
                "-z",
                "--raw",
                "--numstat",
                "--no-renames",
                "--no-ext-diff",
                "--no-textconv",
                &w.base,
                &now.tree,
            ],
            None,
            SLOW,
        )
        .await?;
    Ok(listed(&out, w))
}

fn listed(out: &[u8], w: &Worktree) -> Vec<ChangedFile> {
    let mut status: HashMap<String, ChangeStatus> = HashMap::new();
    let mut files = Vec::new();
    let mut said = parts(out);
    while let Some(entry) = said.next() {
        if entry.starts_with(':') {
            let Some(path) = said.next() else { break };
            if entry.contains("160000 ") {
                continue;
            }
            status.insert(
                path,
                match entry.chars().next_back() {
                    Some('A') => ChangeStatus::Created,
                    Some('D') => ChangeStatus::Deleted,
                    _ => ChangeStatus::Modified,
                },
            );
            continue;
        }
        let mut fields = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Some(status) = status.get(path) else {
            continue;
        };
        let full = w.dir().join(path);
        files.push(ChangedFile {
            display: full
                .strip_prefix(&w.path)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| path.to_string()),
            path: full.to_string_lossy().into_owned(),
            added: added.parse().unwrap_or(0),
            removed: removed.parse().unwrap_or(0),
            status: *status,
        });
        if files.len() >= MAX_LISTED {
            break;
        }
    }
    files
}

fn inside(w: &Worktree, path: &Path) -> AppResult<String> {
    path.strip_prefix(w.dir())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .map_err(|_| AppError::invalid("That file isn't in this chat's copy."))
}

pub async fn before(w: &Worktree, path: &Path) -> AppResult<Option<Vec<u8>>> {
    let tree = w.tree().await?;
    let spec = format!("{}:{}", w.base, inside(w, path)?);
    let out = tree
        .output(&["cat-file", "--filters", &spec], None, QUICK)
        .await?;
    Ok(out.status.success().then_some(out.stdout))
}

pub async fn revert(state: &AppState, w: &Worktree, paths: &[PathBuf]) -> AppResult<()> {
    let lock = state.worktrees.lock(&w.repo);
    let _held = lock.lock().await;
    let tree = w.tree().await?;
    let mut known = Vec::new();
    for path in paths {
        let rel = inside(w, path)?;
        if tree
            .is(&["cat-file", "-e", &format!("{}:{rel}", w.base)])
            .await
        {
            known.push(rel);
        } else if path.exists() {
            std::fs::remove_file(path)?;
        }
    }
    if known.is_empty() {
        return Ok(());
    }
    tree.run(
        &[
            "--literal-pathspecs",
            "restore",
            &format!("--source={}", w.base),
            "--worktree",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ],
        Some(joined(known)),
        SLOW,
    )
    .await?;
    Ok(())
}

struct Both {
    w: Worktree,
    source: Source,
    copy: Tree,
    mine: String,
    theirs: String,
    left_out: Vec<String>,
}

async fn both(state: &AppState, w: Worktree) -> AppResult<Both> {
    let project = state.db.get_project(&w.project_id)?;
    let source = source(&project).await?;
    let copy = w.tree().await?;
    let here = copy.capture().await?;
    let there = source.tree.capture().await?;
    let mine = copy.commit(&here.tree, &w.base, "This chat").await?;
    let theirs = copy.commit(&there.tree, &w.base, "The project").await?;
    Ok(Both {
        w,
        source,
        copy,
        mine,
        theirs,
        left_out: here.left_out,
    })
}

fn with_copies(state: &AppState, chat_id: &str) -> AppResult<Vec<Worktree>> {
    let chat = state.db.get_chat(chat_id)?;
    let list: Vec<Worktree> = state
        .db
        .chat_worktrees(chat_id)?
        .into_iter()
        .filter(|w| chat.project_ids.contains(&w.project_id))
        .collect();
    if list.is_empty() {
        return Err(AppError::invalid(
            "This chat works in the project itself, so there is nothing to bring over.",
        ));
    }
    Ok(list)
}

pub async fn bring(state: &AppState, chat_id: &str) -> AppResult<Moved> {
    let mut moved = Moved::default();
    let mut ready = Vec::new();
    let list = with_copies(state, chat_id)?;
    let locks: Vec<Shared> = repos(&list)
        .iter()
        .map(|r| state.worktrees.lock(r))
        .collect();
    let mut held = Vec::new();
    for lock in &locks {
        held.push(lock.lock().await);
    }
    for w in list {
        let b = both(state, w).await?;
        moved.left_out.extend(b.left_out.iter().cloned());
        if b.copy.tree_of(&b.mine).await? == b.copy.tree_of(&b.w.base).await? {
            continue;
        }
        let open = b.copy.unsettled(&b.mine).await?;
        if !open.is_empty() {
            return Err(AppError::invalid(format!(
                "There are still conflict markers in {}. Let the agent resolve them first.",
                open.join(", ")
            )));
        }
        let (tree, conflicts) = b.copy.merge(&b.w.base, &b.mine, &b.theirs).await?;
        moved.conflicts.extend(conflicts);
        ready.push((b, tree));
    }
    if !moved.conflicts.is_empty() {
        return Ok(moved);
    }
    let mut undo = Vec::new();
    for (mut b, tree) in ready {
        moved.files += b.copy.touched(&b.theirs, &tree).await?.len() as u32;
        let after = b
            .copy
            .commit(&tree, &b.theirs, "Brought into the project")
            .await?;
        b.source.tree.write(&b.theirs, &after).await?;
        undo.push(Undo {
            project_id: b.w.project_id.clone(),
            base: b.w.base.clone(),
            before: b.theirs.clone(),
            after,
        });
        let mine = b.mine.clone();
        b.w.set_base(state, &b.copy, &mine).await?;
        state.worktrees.remember(chat_id, undo.clone());
    }
    Ok(moved)
}

fn repos(list: &[Worktree]) -> Vec<String> {
    let mut names: Vec<String> = list.iter().map(|w| w.repo.clone()).collect();
    names.sort();
    names.dedup();
    names
}

pub async fn undo_bring(state: &AppState, chat_id: &str) -> AppResult<()> {
    let list = with_copies(state, chat_id)?;
    let steps = state.worktrees.take(chat_id);
    if steps.is_empty() {
        return Err(AppError::invalid("There is nothing to undo any more."));
    }
    for (i, step) in steps.iter().enumerate() {
        let Some(w) = list.iter().find(|w| w.project_id == step.project_id) else {
            continue;
        };
        let lock = state.worktrees.lock(&w.repo);
        let _held = lock.lock().await;
        let project = state.db.get_project(&w.project_id)?;
        let source = source(&project).await?;
        if source.tree.write(&step.after, &step.before).await.is_err() {
            state.worktrees.remember(chat_id, steps[i..].to_vec());
            return Err(AppError::invalid(format!(
                "Files in {} were changed since, so this can't be undone in one go. Nothing was touched.",
                project.name
            )));
        }
        let mut w = w.clone();
        let tree = w.tree().await?;
        w.set_base(state, &tree, &step.base).await?;
    }
    Ok(())
}

pub async fn news(state: &AppState, chat_id: &str) -> AppResult<u32> {
    let mut count = 0;
    for w in with_copies(state, chat_id)? {
        let lock = state.worktrees.lock(&w.repo);
        let _held = lock.lock().await;
        let project = state.db.get_project(&w.project_id)?;
        let source = source(&project).await?;
        let there = source.tree.capture().await?;
        let tree = w.tree().await?;
        let here = tree.capture().await?;
        let changed = tree.touched(&w.base, &there.tree).await?;
        let differ: HashSet<String> = tree
            .touched(&here.tree, &there.tree)
            .await?
            .into_iter()
            .collect();
        count += changed.iter().filter(|p| differ.contains(*p)).count() as u32;
    }
    Ok(count)
}

pub async fn refresh(state: &AppState, chat_id: &str) -> AppResult<Moved> {
    let mut moved = Moved::default();
    for w in with_copies(state, chat_id)? {
        let lock = state.worktrees.lock(&w.repo);
        let _held = lock.lock().await;
        let mut b = both(state, w).await?;
        if b.copy.tree_of(&b.theirs).await? == b.copy.tree_of(&b.w.base).await? {
            continue;
        }
        let (tree, conflicts) = b.copy.merge(&b.w.base, &b.mine, &b.theirs).await?;
        if tree.is_empty() {
            return Err(AppError::invalid(format!(
                "The project and this chat changed the same places in {}. Sorting that out here needs Git 2.38 or newer.",
                conflicts.join(", ")
            )));
        }
        moved.files += b.copy.touched(&b.mine, &tree).await?.len() as u32;
        moved.conflicts.extend(conflicts);
        b.copy.write(&b.mine, &tree).await?;
        state.worktrees.take(chat_id);
        let theirs = b.theirs.clone();
        b.w.set_base(state, &b.copy, &theirs).await?;
        catch_up(&b).await;
    }
    Ok(moved)
}

async fn catch_up(b: &Both) {
    let copy = Tree::at(b.w.dir());
    let on_branch = copy
        .line(&["symbolic-ref", "--quiet", "--short", "HEAD"])
        .await
        .is_ok_and(|n| n == b.w.branch);
    let Ok(head) = b.source.tree.line(&["rev-parse", "HEAD"]).await else {
        return;
    };
    if on_branch
        && copy
            .is(&["merge-base", "--is-ancestor", "HEAD", &head])
            .await
        && let Err(e) = copy.run(&["reset", "--quiet", &head], None, SLOW).await
    {
        log::warn!("could not move {}: {}", b.w.branch, e.message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ApprovalMode, ChatMode, Effort, ModelRef, RunStatus};

    struct Place {
        dir: PathBuf,
        state: AppState,
        chat: Chat,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Place {
        async fn new(sub: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("zown-copy-{}", new_id()));
            std::fs::create_dir_all(dir.join("repo").join(sub)).unwrap();
            let dir = dunce::canonicalize(dir).unwrap();
            let state = AppState::new(dir.join("data")).unwrap();
            let project = Project {
                id: "p".into(),
                name: "My App".into(),
                path: dunce::canonicalize(dir.join("repo").join(sub))
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                hue: 0,
                instructions: String::new(),
                icon: None,
                cover_at: None,
                pinned: false,
                last_opened: 0,
                away_at: 0,
            };
            state.db.insert_project(&project).unwrap();
            let chat = Chat {
                id: "c".into(),
                title: "Chat".into(),
                project_ids: vec!["p".into()],
                model: ModelRef {
                    provider_id: "x".into(),
                    model_id: "y".into(),
                },
                effort: Effort::Medium,
                approval_mode: ApprovalMode::Ask,
                mode: ChatMode::Agent,
                architect_config: None,
                pinned: false,
                media: false,
                updated_at: 1,
                status: RunStatus::Idle,
                summary: None,
                summary_upto: None,
            };
            state.db.insert_chat(&chat).unwrap();
            let place = Self { dir, state, chat };
            place.git(&["init", "--quiet", "-b", "main"]).await;
            place.put("a.txt", "one\ntwo\nthree\nfour\nfive\n");
            place.put("b.txt", "b\n");
            place.put(".gitignore", "node_modules/\n.env\n");
            place.commit("start").await;
            place
        }

        fn repo(&self) -> PathBuf {
            self.dir.join("repo")
        }

        fn put(&self, path: &str, text: &str) {
            put(&self.repo(), path, text);
        }

        fn get(&self, path: &str) -> Option<String> {
            get(&self.repo(), path)
        }

        async fn git(&self, args: &[&str]) -> String {
            let out = Tree::at(self.repo()).run(args, None, QUICK).await.unwrap();
            String::from_utf8(out).unwrap().trim().to_string()
        }

        async fn commit(&self, note: &str) {
            self.git(&["add", "-A"]).await;
            self.git(&["commit", "--quiet", "-m", note]).await;
        }

        async fn copy(&self, hint: &str) -> Worktree {
            start(&self.state, &self.chat, hint).await.unwrap();
            self.held()
        }

        fn held(&self) -> Worktree {
            self.state.db.chat_worktrees("c").unwrap().remove(0)
        }

        async fn changes(&self) -> Vec<(String, ChangeStatus, u32, u32)> {
            changes(&self.state, &self.held())
                .await
                .unwrap()
                .into_iter()
                .map(|c| (c.display, c.status, c.added, c.removed))
                .collect()
        }
    }

    fn put(dir: &Path, path: &str, text: &str) {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn get(dir: &Path, path: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(path)).ok()
    }

    #[test]
    fn names_are_safe_for_folders_and_branches() {
        assert_eq!(slug("Add a login form, please! Now", 4), "add-a-login-form");
        assert_eq!(slug("  ../../etc  ", 4), "etc");
        assert_eq!(slug("日本語", 4), "");
        assert!(slug(&"longword".repeat(20), 4).len() <= 40);
    }

    #[test]
    fn reads_which_files_a_patch_failed_on() {
        let said = "error: patch failed: src/a b.rs:12\nerror: src/a b.rs: patch does not apply\nerror: new.txt: already exists in index\n";
        assert_eq!(refused(said), ["new.txt", "src/a b.rs"]);
    }

    #[tokio::test]
    async fn starts_from_the_exact_state_and_leaves_the_project_alone() {
        let p = Place::new("").await;
        p.put("a.txt", "one\nTWO\nthree\nfour\nfive\n");
        p.put("fresh/new.txt", "new\n");
        p.put("node_modules/x.js", "x");
        p.put(".env", "KEY=1");
        p.put("local/seed.db", "data");
        std::fs::remove_file(p.repo().join("b.txt")).unwrap();
        let before = p.git(&["status", "--porcelain"]).await;

        let w = p.copy("Add a login form to the app").await;
        assert_eq!(w.branch, "zown/add-a-login-form-to");
        let root = Path::new(&w.root);
        assert!(root.starts_with(p.dir.join("data").join("worktrees")));
        assert_eq!(get(root, "a.txt").unwrap(), "one\nTWO\nthree\nfour\nfive\n");
        assert_eq!(get(root, "fresh/new.txt").unwrap(), "new\n");
        assert_eq!(get(root, "b.txt"), None);
        assert_eq!(get(root, "node_modules/x.js"), None);
        assert_eq!(get(root, ".env"), None);
        assert!(p.changes().await.is_empty());
        assert_eq!(p.git(&["status", "--porcelain"]).await, before);
        let there = Tree::at(root);
        let status = there
            .run(&["status", "--porcelain"], None, QUICK)
            .await
            .unwrap();
        assert_eq!(String::from_utf8(status).unwrap().trim(), before);
        assert_eq!(p.state.db.projects_for(&p.chat)[0].path, w.path);
        assert_eq!(
            p.state.db.projects_at(&["p".into()], None)[0].path,
            p.repo().to_string_lossy()
        );
        assert!(prompt_note(&p.state, &p.chat).unwrap().contains(&w.branch));
    }

    #[tokio::test]
    async fn brings_changes_next_to_newer_ones_and_undoes_it() {
        let p = Place::new("").await;
        let w = p.copy("x").await;
        let root = Path::new(&w.root);
        put(root, "a.txt", "ONE\ntwo\nthree\nfour\nfive\n");
        put(root, "deep/new.txt", "hello\n");
        std::fs::remove_file(root.join("b.txt")).unwrap();
        assert_eq!(
            p.changes().await,
            [
                ("a.txt".into(), ChangeStatus::Modified, 1, 1),
                ("b.txt".into(), ChangeStatus::Deleted, 0, 1),
                ("deep/new.txt".into(), ChangeStatus::Created, 1, 0),
            ]
        );
        p.put("a.txt", "one\ntwo\nthree\nfour\nFIVE\n");
        p.put("mine.txt", "mine\n");
        assert_eq!(news(&p.state, "c").await.unwrap(), 2);

        let moved = bring(&p.state, "c").await.unwrap();
        assert_eq!((moved.files, moved.conflicts.len()), (3, 0));
        assert_eq!(p.get("a.txt").unwrap(), "ONE\ntwo\nthree\nfour\nFIVE\n");
        assert_eq!(p.get("deep/new.txt").unwrap(), "hello\n");
        assert_eq!(p.get("mine.txt").unwrap(), "mine\n");
        assert_eq!(p.get("b.txt"), None);
        assert!(p.changes().await.is_empty());
        assert_eq!(p.git(&["diff", "--cached", "--name-only"]).await, "");
        assert_eq!(bring(&p.state, "c").await.unwrap().files, 0);

        undo_bring(&p.state, "c").await.unwrap();
        assert_eq!(p.get("a.txt").unwrap(), "one\ntwo\nthree\nfour\nFIVE\n");
        assert_eq!(p.get("b.txt").unwrap(), "b\n");
        assert_eq!(p.get("deep/new.txt"), None);
        assert_eq!(p.changes().await.len(), 3);
        assert!(undo_bring(&p.state, "c").await.is_err());
        assert_eq!(bring(&p.state, "c").await.unwrap().files, 3);

        p.put("a.txt", "changed since\n");
        assert!(undo_bring(&p.state, "c").await.is_err());
        assert_eq!(p.get("a.txt").unwrap(), "changed since\n");
        assert_eq!(p.get("deep/new.txt").unwrap(), "hello\n");
    }

    #[tokio::test]
    async fn conflicts_are_settled_in_the_copy() {
        let p = Place::new("").await;
        let w = p.copy("x").await;
        let root = Path::new(&w.root);
        put(root, "a.txt", "one\nchat\nthree\nfour\nfive\n");
        p.put("a.txt", "one\nproject\nthree\nfour\nfive\n");
        p.commit("moved on").await;

        let moved = bring(&p.state, "c").await.unwrap();
        assert_eq!(moved.conflicts, ["a.txt"]);
        assert_eq!(p.get("a.txt").unwrap(), "one\nproject\nthree\nfour\nfive\n");

        let moved = refresh(&p.state, "c").await.unwrap();
        assert_eq!(moved.conflicts, ["a.txt"]);
        let marked = get(root, "a.txt").unwrap();
        assert!(marked.contains("<<<<<<< worktree/this-chat\nchat\n"));
        assert!(marked.contains("project\n>>>>>>> worktree/project"));
        let head = Tree::at(root).line(&["rev-parse", "HEAD"]).await.unwrap();
        assert_eq!(head, p.git(&["rev-parse", "HEAD"]).await);

        let why = bring(&p.state, "c").await.unwrap_err().message;
        assert!(why.contains("conflict markers in a.txt"));
        put(root, "a.txt", "one\nboth\nthree\nfour\nfive\n");
        let moved = bring(&p.state, "c").await.unwrap();
        assert_eq!((moved.files, moved.conflicts.len()), (1, 0));
        assert_eq!(p.get("a.txt").unwrap(), "one\nboth\nthree\nfour\nfive\n");
        assert_eq!(news(&p.state, "c").await.unwrap(), 0);
    }

    #[tokio::test]
    async fn older_git_still_merges_what_fits() {
        let p = Place::new("").await;
        let w = p.copy("x").await;
        let tree = w.tree().await.unwrap();
        let commit = |text: &'static str| {
            put(Path::new(&w.root), "a.txt", text);
            let (tree, base) = (&tree, &w.base);
            async move {
                let now = tree.capture().await.unwrap();
                tree.commit(&now.tree, base, "x").await.unwrap()
            }
        };
        let mine = commit("ONE\ntwo\nthree\nfour\nfive\n").await;
        let far = commit("one\ntwo\nthree\nfour\nFIVE\n").await;
        let near = commit("eins\ntwo\nthree\nfour\nfive\n").await;
        let (new, old) = (
            tree.merge(&w.base, &mine, &far).await.unwrap(),
            tree.merge_strictly(&w.base, &mine, &far).await.unwrap(),
        );
        assert_eq!(new.0, old.0);
        assert!(old.1.is_empty());
        let (_, files) = tree.merge_strictly(&w.base, &mine, &near).await.unwrap();
        assert_eq!(files, ["a.txt"]);
    }

    #[tokio::test]
    async fn reverts_files_to_where_the_chat_started() {
        let p = Place::new("").await;
        p.put("a.txt", "mine\n");
        let w = p.copy("x").await;
        let root = PathBuf::from(&w.root);
        put(&root, "a.txt", "chat\n");
        put(&root, "new [1].txt", "chat\n");
        std::fs::remove_file(root.join("b.txt")).unwrap();
        assert_eq!(
            before(&w, &root.join("a.txt")).await.unwrap().unwrap(),
            b"mine\n"
        );
        assert_eq!(before(&w, &root.join("new [1].txt")).await.unwrap(), None);
        let all: Vec<PathBuf> = ["a.txt", "new [1].txt", "b.txt"]
            .iter()
            .map(|f| root.join(f))
            .collect();
        revert(&p.state, &w, &all).await.unwrap();
        assert!(p.changes().await.is_empty());
        assert_eq!(get(&root, "a.txt").unwrap(), "mine\n");
        assert!(
            revert(&p.state, &w, &[p.repo().join("a.txt")])
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn letting_go_keeps_unfinished_work_on_the_branch() {
        let p = Place::new("").await;
        let w = p.copy("tidy up").await;
        assert!(release_all(&p.state, vec![w.clone()]).await.is_empty());
        assert!(!Path::new(&w.root).exists());
        assert_eq!(p.git(&["branch", "--list", "zown/*"]).await, "");
        assert!(p.state.db.chat_worktrees("c").unwrap().is_empty());

        let w = p.copy("tidy up").await;
        put(Path::new(&w.root), "half.txt", "half\n");
        let kept = release_all(&p.state, vec![w.clone()]).await;
        assert_eq!(kept, ["zown/tidy-up"]);
        assert!(!Path::new(&w.root).exists());
        assert_eq!(p.git(&["show", "zown/tidy-up:half.txt"]).await, "half");
        assert_eq!(p.get("half.txt"), None);

        let w = p.copy("tidy up").await;
        assert_eq!(w.branch, "zown/tidy-up-2");
        std::fs::remove_dir_all(&w.root).unwrap();
        assert!(OwnCopy::from(&w).missing);
        assert!(follow(&p.state, &p.chat).await.is_err());
        assert!(release_all(&p.state, vec![w]).await.is_empty());
        assert!(follow(&p.state, &p.chat).await.is_ok());
        assert_eq!(p.git(&["worktree", "list"]).await.lines().count(), 1);
    }

    #[tokio::test]
    async fn a_folder_inside_a_repository_and_wanted_ignored_files_work() {
        let p = Place::new("apps/web").await;
        p.put("apps/web/page.txt", "page\n");
        p.put(".worktreeinclude", ".env\n");
        p.put(".env", "KEY=1");
        p.commit("web").await;
        let w = p.copy("x").await;
        assert_eq!(Path::new(&w.path), Path::new(&w.root).join("apps/web"));
        assert_eq!(get(Path::new(&w.root), ".env").unwrap(), "KEY=1");
        put(Path::new(&w.path), "page.txt", "new page\n");
        put(Path::new(&w.root), "b.txt", "outside\n");
        let shown: Vec<String> = p.changes().await.into_iter().map(|c| c.0).collect();
        assert_eq!(shown[0], "page.txt");
        assert!(Path::new(&shown[1]).ends_with("b.txt"));
        bring(&p.state, "c").await.unwrap();
        assert_eq!(p.get("apps/web/page.txt").unwrap(), "new page\n");
    }

    #[tokio::test]
    async fn a_forked_chat_gets_the_work_so_far() {
        let p = Place::new("").await;
        let w = p.copy("x").await;
        put(Path::new(&w.root), "half.txt", "half\n");
        let other = Chat {
            id: "d".into(),
            title: "Second try".into(),
            ..p.chat.clone()
        };
        p.state.db.insert_chat(&other).unwrap();
        fork(&p.state, "c", &other).await.unwrap();
        let second = p.state.db.chat_worktrees("d").unwrap().remove(0);
        assert_ne!(second.root, w.root);
        assert_eq!(get(Path::new(&second.root), "half.txt").unwrap(), "half\n");
        let list = changes(&p.state, &second).await.unwrap();
        assert_eq!(list.len(), 1);
    }

    #[tokio::test]
    async fn says_why_a_copy_is_not_possible() {
        let p = Place::new("").await;
        let plain = p.dir.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let mut project = p.state.db.get_project("p").unwrap();
        project.path = plain.to_string_lossy().into_owned();
        let why = possible(&project).await.unwrap_err().message;
        assert!(why.contains("isn't a Git repository"));
        Tree::at(&plain)
            .run(&["init", "--quiet"], None, QUICK)
            .await
            .unwrap();
        let why = possible(&project).await.unwrap_err().message;
        assert!(why.contains("no commits yet"));
        assert!(bring(&p.state, "c").await.is_err());
    }
}
