use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use crate::error::{AppError, AppResult};
use crate::git::{Call, joined, parts};
use crate::util::now_ms;

const MAX_FILE: u64 = 5 * 1024 * 1024;
const MAX_ADDED_FILES: usize = 20_000;
const MAX_ADDED_BYTES: u64 = 400 * 1024 * 1024;
const MAX_CHANGES: usize = 500;
const KEEP_FOR: Duration = Duration::from_secs(3 * 24 * 60 * 60);
const FIRST: Duration = Duration::from_secs(30);
const LATER: Duration = Duration::from_secs(12);

const ATTRIBUTES: &str = "* -text -filter -ident -working-tree-encoding\n";
const EXCLUDES: &str =
    "node_modules/\ntarget/\n.next/\n.venv/\n__pycache__/\n.turbo/\n.cache/\n.*.zowncode-tmp\n";

#[derive(Default)]
struct Store {
    ready: bool,
    off: bool,
    nested: bool,
}

type Shared = Arc<tokio::sync::Mutex<Store>>;

#[derive(Debug, Clone)]
pub struct Shot {
    root: PathBuf,
    tree: String,
    head: Option<String>,
    skipped: HashSet<String>,
    pub at: i64,
    taken: SystemTime,
}

#[derive(Debug)]
pub struct Change {
    pub path: PathBuf,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
    pub exec: bool,
}

pub struct Snapshots {
    base: PathBuf,
    stores: Mutex<HashMap<PathBuf, Shared>>,
}

async fn git(
    dir: &Path,
    flags: &[String],
    args: &[&str],
    stdin: Option<Vec<u8>>,
    limit: Duration,
) -> AppResult<Vec<u8>> {
    let call = Call {
        dir,
        flags,
        env: &[],
        limit,
    };
    crate::git::run(&call, args, stdin).await
}

struct Work<'a> {
    root: &'a Path,
    flags: Vec<String>,
    limit: Duration,
}

impl Work<'_> {
    async fn own(&self, args: &[&str], stdin: Option<Vec<u8>>) -> AppResult<Vec<u8>> {
        git(self.root, &self.flags, args, stdin, self.limit).await
    }

    async fn project(&self, args: &[&str], stdin: Option<Vec<u8>>) -> AppResult<Vec<u8>> {
        git(self.root, &[], args, stdin, self.limit).await
    }

    async fn line(&self, args: &[&str]) -> Option<String> {
        let out = self.project(args, None).await.ok()?;
        let text = String::from_utf8_lossy(&out).trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    async fn forget(&self, paths: Vec<String>) -> AppResult<()> {
        if paths.is_empty() {
            return Ok(());
        }
        self.own(
            &["update-index", "-z", "--force-remove", "--stdin"],
            Some(joined(paths)),
        )
        .await?;
        Ok(())
    }

    async fn converted(&self) -> AppResult<Vec<String>> {
        let changes_text = self
            .line(&["config", "--get", "core.autocrlf"])
            .await
            .is_some_and(|v| v != "false");
        let attributes = self
            .project(
                &["ls-files", "-z", "--", ".gitattributes", "*/.gitattributes"],
                None,
            )
            .await
            .is_ok_and(|o| !o.is_empty());
        if !changes_text && !attributes {
            return Ok(Vec::new());
        }
        let mut out: Vec<String> = parts(&self.project(&["ls-files", "--eol", "-z"], None).await?)
            .filter_map(|entry| {
                let (info, path) = entry.split_once('\t')?;
                let mut fields = info.split_whitespace();
                let index = fields.next()?.strip_prefix("i/")?;
                let work = fields.next()?.strip_prefix("w/")?;
                (index != work && !work.is_empty()).then(|| path.to_string())
            })
            .collect();
        if attributes {
            let tracked = self.project(&["ls-files", "-z"], None).await?;
            let filters = self
                .project(
                    &[
                        "check-attr",
                        "-z",
                        "--stdin",
                        "filter",
                        "working-tree-encoding",
                    ],
                    Some(tracked),
                )
                .await?;
            let fields: Vec<String> = parts(&filters).collect();
            out.extend(
                fields
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .filter(|c| !matches!(c[2].as_str(), "unspecified" | "unset"))
                    .map(|c| c[0].clone()),
            );
        }
        Ok(out)
    }
}

impl Snapshots {
    pub fn new(base: PathBuf) -> Self {
        Self {
            base,
            stores: Mutex::default(),
        }
    }

    pub fn sweep(&self) {
        let Ok(dirs) = std::fs::read_dir(&self.base) else {
            return;
        };
        for dir in dirs.filter_map(Result::ok) {
            let used = std::fs::metadata(dir.path().join("index")).and_then(|m| m.modified());
            if used.is_ok_and(|t| t.elapsed().is_ok_and(|age| age < KEEP_FOR)) {
                continue;
            }
            if dir.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = std::fs::remove_dir_all(dir.path());
            }
        }
    }

    fn dir(&self, root: &Path) -> PathBuf {
        self.base.join(crate::db::checkpoints::hash(
            root.to_string_lossy().as_bytes(),
        ))
    }

    fn work<'a>(&self, root: &'a Path, limit: Duration) -> Work<'a> {
        Work {
            root,
            flags: vec![
                format!("--git-dir={}", self.dir(root).to_string_lossy()),
                format!("--work-tree={}", root.to_string_lossy()),
            ],
            limit,
        }
    }

    async fn prepare(&self, root: &Path, store: &mut Store) -> AppResult<()> {
        let dir = self.dir(root);
        let w = self.work(root, FIRST);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        git(&dir, &[], &["init", "--quiet", "--bare", "."], None, FIRST).await?;
        for (name, text) in [("attributes", ATTRIBUTES), ("exclude", EXCLUDES)] {
            std::fs::create_dir_all(dir.join("info"))?;
            std::fs::write(dir.join("info").join(name), text)?;
        }
        for (name, value) in [
            ("core.bare", "false"),
            ("core.autocrlf", "false"),
            ("core.untrackedCache", "true"),
            ("gc.auto", "0"),
        ] {
            git(&dir, &[], &["config", name, value], None, FIRST).await?;
        }
        let Some(prefix) = w
            .project(&["rev-parse", "--show-prefix"], None)
            .await
            .ok()
            .map(|o| String::from_utf8_lossy(&o).trim().to_string())
        else {
            return Ok(());
        };
        store.nested = !prefix.is_empty();
        if store.nested {
            return Ok(());
        }
        let place = |name: &'static str| {
            let w = &w;
            async move {
                w.line(&["rev-parse", "--path-format=absolute", "--git-path", name])
                    .await
                    .map(PathBuf::from)
            }
        };
        let (Some(index), Some(objects)) = (place("index").await, place("objects").await) else {
            return Ok(());
        };
        if !index.is_file() {
            return Ok(());
        }
        std::fs::write(
            dir.join("objects/info/alternates"),
            format!("{}\n", objects.to_string_lossy().replace('\\', "/")),
        )?;
        let copy = dir.join("index");
        std::fs::copy(&index, &copy)?;
        if let Ok(time) = std::fs::metadata(&index).and_then(|m| m.modified()) {
            let file = std::fs::OpenOptions::new().write(true).open(&copy)?;
            file.set_modified(time)?;
        }
        let seeded = async {
            let mut again: Vec<String> = parts(&w.own(&["ls-files", "-u", "-z"], None).await?)
                .filter_map(|e| e.split_once('\t').map(|(_, p)| p.to_string()))
                .collect();
            again.extend(w.converted().await?);
            again.sort();
            again.dedup();
            w.forget(again).await
        }
        .await;
        if let Err(e) = seeded {
            log::info!("snapshot starts empty: {}", e.message);
            std::fs::remove_file(&copy)?;
        }
        Ok(())
    }

    async fn shoot(&self, root: &Path, store: &mut Store) -> AppResult<Shot> {
        let first = !store.ready;
        if first {
            self.prepare(root, store).await?;
            store.ready = true;
        }
        let at = now_ms();
        let taken = SystemTime::now();
        let w = self.work(root, if first { FIRST } else { LATER });
        let listed = w
            .own(
                &[
                    "ls-files",
                    "-z",
                    "--modified",
                    "--deleted",
                    "--others",
                    "--exclude-standard",
                ],
                None,
            )
            .await?;
        let paths: HashSet<String> = parts(&listed).filter(|p| !p.ends_with('/')).collect();
        if paths.len() > MAX_ADDED_FILES {
            return Err(AppError::invalid(format!(
                "{} files to take in",
                paths.len()
            )));
        }
        let mut skipped = HashSet::new();
        let mut take = Vec::with_capacity(paths.len());
        let mut total = 0_u64;
        for path in paths {
            let full = root.join(&path);
            match std::fs::symlink_metadata(&full) {
                Ok(m) if m.is_file() => {
                    if m.len() > MAX_FILE || std::fs::File::open(&full).is_err() {
                        skipped.insert(path);
                        continue;
                    }
                    total += m.len();
                    take.push(path);
                }
                Ok(m) if m.is_dir() => {
                    skipped.insert(path);
                }
                _ => take.push(path),
            }
        }
        if total > MAX_ADDED_BYTES {
            return Err(AppError::invalid(format!("{total} bytes to take in")));
        }
        if !take.is_empty() {
            w.own(
                &["update-index", "-z", "--add", "--remove", "--stdin"],
                Some(joined(take)),
            )
            .await?;
        }
        let tree = String::from_utf8_lossy(&w.own(&["write-tree"], None).await?)
            .trim()
            .to_string();
        Ok(Shot {
            head: w.line(&["rev-parse", "--verify", "--quiet", "HEAD"]).await,
            root: root.to_path_buf(),
            tree,
            skipped,
            at,
            taken,
        })
    }

    fn store(&self, root: &Path) -> Shared {
        self.stores
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(root.to_path_buf())
            .or_default()
            .clone()
    }

    async fn take(&self, root: &Path) -> Option<Shot> {
        let store = self.store(root);
        let mut store = store.lock().await;
        if store.off {
            return None;
        }
        match self.shoot(root, &mut store).await {
            Ok(shot) => Some(shot),
            Err(e) => {
                log::warn!(
                    "commands in {} can't be undone: {}",
                    root.display(),
                    e.message
                );
                store.off = true;
                None
            }
        }
    }

    pub async fn take_all(&self, roots: &[PathBuf]) -> Vec<Shot> {
        futures_util::future::join_all(roots.iter().map(|r| self.take(r)))
            .await
            .into_iter()
            .flatten()
            .collect()
    }

    pub async fn changes(&self, before: &Shot) -> Vec<Change> {
        self.step(before)
            .await
            .map(|(_, changes)| changes)
            .unwrap_or_default()
    }

    pub async fn step(&self, before: &Shot) -> Option<(Shot, Vec<Change>)> {
        let after = self.take(&before.root).await?;
        if after.tree == before.tree {
            return Some((after, Vec::new()));
        }
        let changes = self.compare(before, &after).await.unwrap_or_else(|e| {
            log::warn!("could not compare snapshots: {}", e.message);
            Vec::new()
        });
        Some((after, changes))
    }

    async fn compare(&self, before: &Shot, after: &Shot) -> AppResult<Vec<Change>> {
        let w = self.work(&before.root, LATER);
        let raw = w
            .own(
                &[
                    "diff-tree",
                    "-r",
                    "-z",
                    "--raw",
                    "--no-renames",
                    "--no-abbrev",
                    &before.tree,
                    &after.tree,
                ],
                None,
            )
            .await?;
        let fields: Vec<String> = parts(&raw).collect();
        let mut list: Vec<(String, Option<String>, bool)> = fields
            .as_chunks::<2>()
            .0
            .iter()
            .filter_map(|c| {
                let mut info = c[0].trim_start_matches(':').split_whitespace();
                let (old_mode, new_mode) = (info.next()?, info.next()?);
                let (old, new) = (info.next()?, info.next()?);
                let plain = |m: &str| matches!(m, "100644" | "100755" | "000000");
                (plain(old_mode) && plain(new_mode) && old != new).then(|| {
                    (
                        c[1].clone(),
                        (old_mode != "000000").then(|| old.to_string()),
                        old_mode == "100755",
                    )
                })
            })
            .filter(|(path, ..)| !before.skipped.contains(path) && !after.skipped.contains(path))
            .collect();

        if list
            .iter()
            .any(|(p, ..)| p == ".gitignore" || p.ends_with("/.gitignore"))
        {
            list.retain(|(path, old, _)| {
                old.is_some()
                    || std::fs::metadata(before.root.join(path)).is_ok_and(|m| {
                        m.created()
                            .or_else(|_| m.modified())
                            .is_ok_and(|t| t >= before.taken)
                    })
            });
        }
        if before.head != after.head && after.head.is_some() {
            let dirty = w
                .project(
                    &["status", "--porcelain", "-z", "--no-renames", "-uall"],
                    None,
                )
                .await?;
            let prefix = w
                .line(&["rev-parse", "--show-prefix"])
                .await
                .unwrap_or_default();
            let dirty: HashSet<String> = parts(&dirty)
                .filter_map(|e| e.get(3..).map(str::to_owned))
                .collect();
            list.retain(|(path, ..)| dirty.contains(&format!("{prefix}{path}")));
        }
        if self.store(&before.root).lock().await.nested && !list.is_empty() {
            let asked = joined(list.iter().map(|(p, ..)| p.clone()));
            let ignored: HashSet<String> = match w
                .project(&["check-ignore", "-z", "--stdin"], Some(asked))
                .await
            {
                Ok(out) => parts(&out).collect(),
                Err(_) => HashSet::new(),
            };
            list.retain(|(path, ..)| !ignored.contains(path));
        }
        if list.len() > MAX_CHANGES {
            log::warn!("a command changed {} files, too many to undo", list.len());
            return Ok(Vec::new());
        }
        let wanted: Vec<String> = list.iter().filter_map(|(_, old, _)| old.clone()).collect();
        let mut blobs = self.blobs(&w, &wanted).await?.into_iter();
        let mut out = Vec::with_capacity(list.len());
        for (path, old, exec) in list {
            let previous = match old {
                Some(_) => match blobs.next() {
                    Some(Some(bytes)) => Some(bytes),
                    _ => continue,
                },
                None => None,
            };
            let path = before.root.join(path);
            out.push(Change {
                after: std::fs::read(&path).ok(),
                before: previous,
                path,
                exec,
            });
        }
        Ok(out)
    }

    async fn blobs(&self, w: &Work<'_>, ids: &[String]) -> AppResult<Vec<Option<Vec<u8>>>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let out = w
            .own(
                &["cat-file", "--batch"],
                Some(format!("{}\n", ids.join("\n")).into_bytes()),
            )
            .await?;
        let mut rest = out.as_slice();
        let mut list = Vec::with_capacity(ids.len());
        for _ in ids {
            let end = rest
                .iter()
                .position(|b| *b == b'\n')
                .ok_or_else(|| AppError::internal("short reply from git"))?;
            let head = String::from_utf8_lossy(&rest[..end]).into_owned();
            rest = &rest[end + 1..];
            let Some(size) = head
                .split(' ')
                .nth(2)
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| *n < rest.len())
            else {
                list.push(None);
                continue;
            };
            list.push(Some(rest[..size].to_vec()));
            rest = &rest[size + 1..];
        }
        Ok(list)
    }
}

pub fn only_looks(command: &str) -> bool {
    const LOOK: &[&str] = &[
        "ls", "cat", "head", "tail", "grep", "rg", "pwd", "echo", "which", "wc", "tree", "stat",
        "file", "du", "df", "env", "printenv", "whoami", "uname", "date", "type", "sleep",
    ];
    const GIT: &[&str] = &["status", "log", "show", "blame", "rev-parse", "ls-files"];
    if super::is_compound(command) {
        return false;
    }
    let mut words = command.split_whitespace();
    match words.next() {
        Some("git") => words.next().is_some_and(|w| GIT.contains(&w)),
        Some(first) => LOOK.contains(&first) && !command.contains("--pre"),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place {
        dir: PathBuf,
        shots: Snapshots,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Place {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("zown-shot-{}", crate::util::new_id()));
            std::fs::create_dir_all(dir.join("work/src")).unwrap();
            let dir = dunce::canonicalize(dir).unwrap();
            Self {
                shots: Snapshots::new(dir.join("store")),
                dir,
            }
        }

        fn root(&self) -> PathBuf {
            self.dir.join("work")
        }

        fn write(&self, path: &str, text: &str) {
            std::fs::write(self.root().join(path), text).unwrap();
        }

        async fn git(&self, args: &[&str]) {
            let mut all = vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend(args);
            git(&self.root(), &[], &all, None, FIRST).await.unwrap();
        }

        async fn shot(&self) -> Shot {
            self.shots.take_all(&[self.root()]).await.remove(0)
        }

        async fn diff(&self, before: &Shot) -> Vec<(String, Option<String>, Option<String>)> {
            let mut list: Vec<_> = self
                .shots
                .changes(before)
                .await
                .into_iter()
                .map(|c| {
                    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
                    (
                        c.path
                            .strip_prefix(self.root())
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                        c.before.map(text),
                        c.after.map(text),
                    )
                })
                .collect();
            list.sort();
            list
        }
    }

    fn entry(
        p: &str,
        a: Option<&str>,
        b: Option<&str>,
    ) -> (String, Option<String>, Option<String>) {
        (p.into(), a.map(str::to_owned), b.map(str::to_owned))
    }

    #[tokio::test]
    async fn sees_what_a_command_changed_without_git() {
        let p = Place::new();
        p.write("a.txt", "one");
        p.write("src/b.txt", "two");
        p.write(".gitignore", "out/\n");
        let before = p.shot().await;
        assert!(p.diff(&before).await.is_empty());
        p.write("a.txt", "ONE");
        std::fs::remove_file(p.root().join("src/b.txt")).unwrap();
        p.write("src/ü c.txt", "new");
        std::fs::create_dir_all(p.root().join("out")).unwrap();
        p.write("out/x", "built");
        assert_eq!(
            p.diff(&before).await,
            vec![
                entry("a.txt", Some("one"), Some("ONE")),
                entry("src/b.txt", Some("two"), None),
                entry("src/ü c.txt", None, Some("new")),
            ]
        );
        assert!(!p.root().join(".git").exists());
    }

    #[tokio::test]
    async fn keeps_uncommitted_work_and_skips_what_git_brought() {
        let p = Place::new();
        p.git(&["init", "--quiet"]).await;
        p.write("a.txt", "one");
        p.write("b.txt", "one");
        p.git(&["add", "-A"]).await;
        p.git(&["commit", "--quiet", "-m", "first"]).await;
        p.write("a.txt", "uncommitted");
        let before = p.shot().await;
        p.git(&["checkout", "--quiet", "--", "a.txt"]).await;
        assert_eq!(
            p.diff(&before).await,
            vec![entry("a.txt", Some("uncommitted"), Some("one"))]
        );

        p.git(&["checkout", "--quiet", "-b", "other"]).await;
        p.write("b.txt", "two");
        p.git(&["commit", "--quiet", "-am", "second"]).await;
        let before = p.shot().await;
        p.git(&["checkout", "--quiet", "-"]).await;
        p.write("own.txt", "mine");
        assert_eq!(
            p.diff(&before).await,
            vec![entry("own.txt", None, Some("mine"))]
        );
        let status = git(&p.root(), &[], &["status", "--porcelain"], None, FIRST)
            .await
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&status), "?? own.txt\n");
    }

    #[tokio::test]
    async fn restores_the_real_bytes_of_converted_files() {
        let p = Place::new();
        p.git(&["init", "--quiet"]).await;
        p.write(".gitattributes", "*.txt text eol=crlf\n*.bin filter=gone\n");
        p.write("a.txt", "one\r\ntwo\r\n");
        p.write("b.bin", "raw");
        p.git(&["add", "-A"]).await;
        p.git(&["commit", "--quiet", "-m", "first"]).await;
        let before = p.shot().await;
        p.write("a.txt", "x");
        p.write("b.bin", "y");
        assert_eq!(
            p.diff(&before).await,
            vec![
                entry("a.txt", Some("one\r\ntwo\r\n"), Some("x")),
                entry("b.bin", Some("raw"), Some("y")),
            ]
        );
    }

    #[tokio::test]
    async fn never_calls_an_existing_file_new() {
        let p = Place::new();
        p.write(".gitignore", ".env\n");
        p.write(".env", "secret");
        p.write("big", &"x".repeat(MAX_FILE as usize + 1));
        let before = p.shot().await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        p.write(".gitignore", "");
        p.write("big", "small now");
        p.write("new.txt", "n");
        assert_eq!(
            p.diff(&before).await,
            vec![
                entry(".gitignore", Some(".env\n"), Some("")),
                entry("new.txt", None, Some("n")),
            ]
        );
    }

    #[tokio::test]
    async fn a_folder_inside_a_repository_follows_its_ignore_rules() {
        let p = Place::new();
        p.git(&["init", "--quiet"]).await;
        p.write(".gitignore", "dist/\n");
        std::fs::create_dir_all(p.root().join("src/dist")).unwrap();
        let sub = p.root().join("src");
        let before = p.shots.take_all(std::slice::from_ref(&sub)).await.remove(0);
        p.write("src/dist/out.js", "built");
        p.write("src/a.js", "a");
        let list = p.shots.changes(&before).await;
        assert_eq!(list.len(), 1);
        assert!(list[0].path.ends_with("a.js"));
    }

    #[test]
    fn knows_commands_that_only_look() {
        for c in ["ls -la", "git status", "cat a.txt", "rg foo src"] {
            assert!(only_looks(c), "{c}");
        }
        for c in [
            "git checkout x",
            "echo a > b",
            "ls && rm a",
            "npm test",
            "rg --pre x",
        ] {
            assert!(!only_looks(c), "{c}");
        }
    }
}
