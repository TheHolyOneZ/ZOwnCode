use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use regex::{Captures, Regex};

use super::snapshot::{Change, only_looks};

const MOST_NAMED: usize = 60;
const MOST_FOUND: usize = 40;
const MOST_IN_FOLDER: usize = 400;
const DEEP: usize = 3;
const WORTH_READING: u64 = 512 * 1024;
const GRAIN: Duration = Duration::from_secs(2);

const SYSTEM: [&str; 12] = [
    "/dev",
    "/proc",
    "/sys",
    "/bin",
    "/sbin",
    "/usr",
    "/lib",
    "/lib64",
    "/run/user",
    "/run/lock",
    "/boot",
    "/var/log",
];
const PRIVATE: [&str; 3] = [".ssh", ".gnupg", ".aws"];
const NOISE: [&str; 11] = [
    "log", "out", "output", "err", "pid", "lock", "sock", "tmp", "swp", "pyc", "part",
];
const HEAVY: [&str; 6] = [
    "node_modules",
    "target",
    ".git",
    "__pycache__",
    ".venv",
    ".cache",
];

static SET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)(?:^|[\s;&(])([A-Za-z_]\w*)=("[^"\n]*"|'[^'\n]*'|[^\s;&|<>()"']+)"#)
        .expect("a valid pattern")
});
static USE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\$(?:\{([A-Za-z_]\w*)\}|([A-Za-z_]\w*))").expect("a valid pattern")
});
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(>>?)|"([^"\n]*)"|'([^'\n]*)'|((?:\\ |[^\s"'`<>|;&(),\[\]{}])+)|([;|&\n])"#)
        .expect("a valid pattern")
});

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

fn tidy(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

fn filled(text: &str) -> String {
    let mut known: HashMap<String, String> = HashMap::new();
    if let Some(h) = home() {
        known.insert("HOME".into(), h.to_string_lossy().into_owned());
    }
    let put = |text: &str, known: &HashMap<String, String>| -> String {
        USE.replace_all(text, |c: &Captures<'_>| {
            let name = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
            known.get(name).cloned().unwrap_or_else(|| c[0].to_string())
        })
        .into_owned()
    };
    for c in SET.captures_iter(text) {
        let value = put(c[2].trim_matches(['"', '\'']), &known);
        known.insert(c[1].to_string(), value);
    }
    put(text, &known)
}

fn like_a_file(word: &str) -> bool {
    Path::new(word)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn full(word: &str, cwd: &Path) -> PathBuf {
    let word = word.replace("\\ ", " ");
    let path = match (word.strip_prefix("~/"), home()) {
        (Some(rest), Some(h)) => h.join(rest),
        _ => PathBuf::from(&word),
    };
    tidy(&cwd.join(path))
}

struct Named {
    paths: Vec<PathBuf>,
    folders: Vec<PathBuf>,
}

fn named(command: &str, start: &Path) -> Named {
    let text = filled(command);
    let mut cwd = start.to_path_buf();
    let mut out = Named {
        paths: Vec::new(),
        folders: Vec::new(),
    };
    let (mut before, mut into) = (String::new(), false);
    for c in WORD.captures_iter(&text) {
        if c.get(1).is_some() {
            into = true;
            continue;
        }
        if c.get(5).is_some() {
            before.clear();
            into = false;
            continue;
        }
        let quoted = c.get(2).or_else(|| c.get(3));
        let word = quoted.or_else(|| c.get(4)).map_or("", |m| m.as_str());
        let word = match word.split_once('=') {
            Some((_, rest)) if rest.starts_with(['/', '~']) => rest,
            _ => word,
        };
        let word = word.trim_end_matches(['.', ':', ',']);
        let last = std::mem::replace(&mut before, word.to_string());
        let target = std::mem::take(&mut into);
        if word.is_empty()
            || word.len() > 500
            || word.contains(['*', '?', '$', '\\']) && !word.contains("\\ ")
        {
            continue;
        }
        if last == "cd" && quoted.is_none_or(|q| !q.as_str().is_empty()) {
            cwd = full(word, &cwd);
            out.folders.push(cwd.clone());
            continue;
        }
        let absolute = word.starts_with("~/") || Path::new(word).is_absolute() && word.len() > 1;
        let relative = target || cwd != start && like_a_file(word) && !word.starts_with('-');
        if absolute || relative {
            out.paths.push(full(word, &cwd));
        }
    }
    for list in [&mut out.paths, &mut out.folders] {
        let mut seen = HashSet::new();
        list.retain(|p| seen.insert(p.clone()));
    }
    out
}

fn noisy(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| NOISE.contains(&e.to_ascii_lowercase().as_str()))
}

fn heavy(p: &Path) -> bool {
    p.components()
        .any(|c| c.as_os_str().to_str().is_some_and(|c| HEAVY.contains(&c)))
}

fn read(p: &Path) -> Option<Vec<u8>> {
    let m = std::fs::metadata(p).ok()?;
    (m.is_file() && m.len() <= WORTH_READING)
        .then(|| std::fs::read(p).ok())
        .flatten()
}

fn files_in(dir: &Path, deep: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut next = vec![(dir.to_path_buf(), 1)];
    while let Some((d, level)) = next.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            if out.len() >= MOST_IN_FOLDER {
                return out;
            }
            match e.file_type() {
                Ok(t) if t.is_file() => out.push(e.path()),
                Ok(t) if t.is_dir() && level < deep && !heavy(&e.path()) => {
                    next.push((e.path(), level + 1));
                }
                _ => {}
            }
        }
    }
    out
}

struct Was {
    path: PathBuf,
    there: bool,
    bytes: Option<Vec<u8>>,
}

#[derive(Default)]
pub struct Watched {
    files: Vec<Was>,
    folders: Vec<(PathBuf, Option<HashSet<PathBuf>>)>,
    since: Option<SystemTime>,
}

fn look(command: &str, cwd: &Path, roots: &[PathBuf]) -> Watched {
    let home = home();
    let temp = std::env::temp_dir();
    let ours = |p: &Path| {
        roots.iter().any(|r| p.starts_with(r))
            || SYSTEM.iter().any(|s| p.starts_with(s))
            || home
                .as_ref()
                .is_some_and(|h| PRIVATE.iter().any(|x| p.starts_with(h.join(x))))
    };
    let shared = |p: &Path| {
        p.components().count() < 3
            || Some(p) == home.as_deref()
            || p == temp
            || roots.iter().any(|r| r.starts_with(p))
    };
    let named = named(command, cwd);
    let mut out = Watched {
        since: Some(SystemTime::now()),
        ..Default::default()
    };
    let mut folders = named.folders;
    for path in named
        .paths
        .into_iter()
        .filter(|p| !ours(p) && !heavy(p))
        .take(MOST_NAMED)
    {
        if path.is_dir() || !path.exists() && !like_a_file(&path.to_string_lossy()) {
            folders.push(path.clone());
        }
        if !path.is_dir() && !noisy(&path) {
            out.files.push(Was {
                there: path.exists(),
                bytes: read(&path),
                path,
            });
        }
    }
    let mut seen = HashSet::new();
    for dir in folders {
        if ours(&dir) || heavy(&dir) || shared(&dir) || !seen.insert(dir.clone()) {
            continue;
        }
        let had = dir
            .is_dir()
            .then(|| files_in(&dir, 1).into_iter().collect());
        out.folders.push((dir, had));
    }
    out
}

impl Watched {
    fn changes(self) -> Vec<Change> {
        let since = self.since.and_then(|t| t.checked_sub(GRAIN));
        let mut out: Vec<Change> = Vec::new();
        let mut known: HashSet<PathBuf> = self.files.iter().map(|f| f.path.clone()).collect();
        for f in self.files {
            if f.there && f.bytes.is_none() {
                continue;
            }
            let after = read(&f.path);
            if after == f.bytes || after.is_none() && f.path.is_file() {
                continue;
            }
            out.push(Change {
                path: f.path,
                before: f.bytes,
                after,
                exec: false,
            });
        }
        for (dir, had) in self.folders {
            let deep = if had.is_some() { 1 } else { DEEP };
            for path in files_in(&dir, deep) {
                if out.len() >= MOST_FOUND {
                    return out;
                }
                let old = had.as_ref().is_some_and(|h| h.contains(&path));
                if old || noisy(&path) || !known.insert(path.clone()) {
                    continue;
                }
                let fresh = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| since.is_none_or(|s| t >= s));
                let Some(bytes) = read(&path).filter(|_| fresh) else {
                    continue;
                };
                if bytes.iter().take(8000).any(|b| *b == 0) {
                    continue;
                }
                out.push(Change {
                    path,
                    before: None,
                    after: Some(bytes),
                    exec: false,
                });
            }
        }
        out
    }
}

pub async fn before(command: &str, cwd: &Path, roots: &[PathBuf]) -> Watched {
    if only_looks(command) {
        return Watched::default();
    }
    let (command, cwd, roots) = (command.to_string(), cwd.to_path_buf(), roots.to_vec());
    tokio::task::spawn_blocking(move || look(&command, &cwd, &roots))
        .await
        .unwrap_or_default()
}

pub async fn after(watched: Watched) -> Vec<Change> {
    if watched.since.is_none() {
        return Vec::new();
    }
    tokio::task::spawn_blocking(move || watched.changes())
        .await
        .unwrap_or_default()
}
