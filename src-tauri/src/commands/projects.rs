use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use ts_rs::TS;

use super::St;
use super::attach::{self, Attachment};
use crate::agent::{INSTRUCTION_FILES, chat_roots};
use crate::domain::Project;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::tools::{fs, git};
use crate::util::{new_id, now_ms};

const MAX_ICON: usize = 96 * 1024;
const MAX_COVER: usize = 4 * 1024 * 1024;
const SCAN_CAP: usize = 40_000;

fn hue_for(path: &str) -> i64 {
    let h = path
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    (h % 360) as i64
}

fn new_project(folder: &Path, last_opened: i64) -> Project {
    let path = folder.to_string_lossy().into_owned();
    Project {
        id: new_id(),
        name: folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone()),
        hue: hue_for(&path),
        path,
        instructions: String::new(),
        icon: None,
        cover_at: None,
        pinned: false,
        last_opened,
        away_at: 0,
    }
}

fn folder_at(path: &str) -> AppResult<PathBuf> {
    let p = dunce::canonicalize(Path::new(path))
        .map_err(|_| AppError::not_found(format!("Folder not found: {path}")))?;
    if !p.is_dir() {
        return Err(AppError::invalid("Choose a folder, not a file."));
    }
    Ok(p)
}

pub fn project_at(state: &AppState, folder: &Path) -> AppResult<Project> {
    if crate::preview::too_wide(folder) {
        return Err(AppError::invalid(
            "That folder holds too much for a project.",
        ));
    }
    opened_at(state, &folder_at(&folder.to_string_lossy())?)
}

fn opened_at(state: &AppState, p: &Path) -> AppResult<Project> {
    if let Some(existing) = state.db.find_project_by_path(&p.to_string_lossy())? {
        state.db.touch_project(&existing.id)?;
        return state.db.get_project(&existing.id);
    }
    let project = new_project(p, now_ms());
    state.db.insert_project(&project)?;
    Ok(project)
}

#[tauri::command(async)]
pub fn add_project(state: St<'_>, path: String) -> AppResult<Project> {
    opened_at(&state, &folder_at(&path)?)
}

#[tauri::command(async)]
pub fn add_projects(state: St<'_>, paths: Vec<String>) -> AppResult<Vec<Project>> {
    let mut out = Vec::new();
    for path in &paths {
        let p = folder_at(path)?;
        let known = state.db.find_project_by_path(&p.to_string_lossy())?;
        let project = match known {
            Some(p) => p,
            None => {
                let project = new_project(&p, 0);
                state.db.insert_project(&project)?;
                project
            }
        };
        if !out.iter().any(|o: &Project| o.id == project.id) {
            out.push(project);
        }
    }
    Ok(out)
}

#[tauri::command(async)]
pub fn touch_project(state: St<'_>, id: String) -> AppResult<Project> {
    state.db.touch_project(&id)?;
    state.db.get_project(&id)
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FoundFolder {
    pub path: String,
    pub name: String,
    pub within: String,
    pub likely: bool,
    pub known: bool,
    #[ts(type = "number")]
    pub changed_at: i64,
}

const DEPTH: usize = 3;
const MOST_FOUND: usize = 600;
const MOST_LOOKED: usize = 6000;
const PASSED_BY: [&str; 13] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "vendor",
    "venv",
    "__pycache__",
    "bin",
    "obj",
    "Library",
    "Applications",
    "lost+found",
];
const COMMON: [&str; 17] = [
    "legacy", "src", "lib", "assets", "docs", "doc", "test", "tests", "tmp", "temp", "backup",
    "backups", "releases", "archive", "old", "images", "tools",
];
const SIGNS: [&str; 26] = [
    "LICENSE",
    "LICENSE.txt",
    "build.sh",
    "Dockerfile",
    "docker-compose.yml",
    "setup.py",
    ".git",
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "composer.json",
    "Gemfile",
    "CMakeLists.txt",
    "Makefile",
    "meson.build",
    "index.html",
    "CLAUDE.md",
    "AGENTS.md",
    "README.md",
    "deno.json",
    "pubspec.yaml",
];

fn looks_like_one(names: &[String]) -> bool {
    names.iter().any(|n| {
        SIGNS.contains(&n.as_str())
            || [
                ".sln",
                ".slnx",
                ".csproj",
                ".vcxproj",
                ".xcodeproj",
                ".godot",
                ".uproject",
            ]
            .iter()
            .any(|end| n.ends_with(end))
    })
}

fn changed_at(folder: &Path) -> i64 {
    let time = |p: PathBuf| {
        let at = p.metadata().ok()?.modified().ok()?;
        let ms = at.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
        i64::try_from(ms).ok()
    };
    [
        folder.to_path_buf(),
        folder.join(".git/index"),
        folder.join(".git/HEAD"),
    ]
    .into_iter()
    .filter_map(time)
    .max()
    .unwrap_or(0)
}

fn found_at(folder: &Path, root: &Path, likely: bool) -> FoundFolder {
    let within = folder.parent().unwrap_or(root);
    FoundFolder {
        path: folder.to_string_lossy().into_owned(),
        name: folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        within: within
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default(),
        likely,
        known: false,
        changed_at: changed_at(folder),
    }
}

fn look_in(folder: &Path, root: &Path, depth: usize, left: &mut usize) -> Vec<FoundFolder> {
    if *left == 0 {
        return Vec::new();
    }
    *left -= 1;
    let mut names = Vec::new();
    let mut folders = Vec::new();
    let mut files = 0;
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if !name.starts_with('.') && !PASSED_BY.contains(&name.as_str()) {
                folders.push(e.path());
            }
        } else if !name.starts_with('.') {
            files += 1;
        }
        names.push(name);
    }
    if depth > 0 && looks_like_one(&names) {
        return vec![found_at(folder, root, true)];
    }
    let mut inside: Vec<FoundFolder> = Vec::new();
    if depth < DEPTH {
        folders.sort();
        for f in &folders {
            inside.extend(look_in(f, root, depth + 1, left));
        }
    }
    if depth == 0 {
        return inside;
    }
    let here = folder.to_string_lossy();
    let next = inside
        .iter()
        .filter(|f| f.likely && Path::new(&f.path).parent() == Some(folder))
        .filter(|f| !COMMON.contains(&f.name.to_lowercase().as_str()))
        .count();
    let deeper = inside.iter().filter(|f| f.likely).count();
    if next >= 3 || (deeper >= 4 && files == 0) {
        inside.retain(|f| f.path.starts_with(here.as_ref()));
        return inside;
    }
    if names.is_empty() {
        return Vec::new();
    }
    vec![found_at(folder, root, deeper > 0)]
}

fn find_projects(folder: &Path) -> Vec<FoundFolder> {
    let mut left = MOST_LOOKED;
    let mut out = look_in(folder, folder, 0, &mut left);
    out.truncate(MOST_FOUND);
    let mut groups: HashMap<String, (usize, usize)> = HashMap::new();
    for f in &out {
        let g = groups.entry(f.within.clone()).or_default();
        g.0 += 1;
        g.1 += usize::from(f.likely);
    }
    for f in &mut out {
        let (all, sure) = groups[&f.within];
        let named = !COMMON.contains(&f.name.to_lowercase().as_str());
        f.likely = named && (f.likely || all >= 4 && sure * 2 >= all);
    }
    out.sort_by_key(|f| (f.within.clone(), f.name.to_lowercase()));
    out
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FolderLook {
    pub path: String,
    pub is_project: bool,
    pub found: Vec<FoundFolder>,
}

#[tauri::command(async)]
pub fn look_for_projects(state: St<'_>, path: String) -> AppResult<FolderLook> {
    let folder = folder_at(&path)?;
    let names: Vec<String> = std::fs::read_dir(&folder)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let known: std::collections::HashSet<String> = state
        .db
        .list_projects()?
        .into_iter()
        .map(|p| p.path)
        .collect();
    let mut found = find_projects(&folder);
    for f in &mut found {
        f.known = known.contains(&f.path);
    }
    Ok(FolderLook {
        path: folder.to_string_lossy().into_owned(),
        is_project: looks_like_one(&names),
        found,
    })
}

fn check_image(data: &str, max: usize, what: &str) -> AppResult<()> {
    let typed = ["png", "jpeg", "webp", "gif"]
        .iter()
        .any(|t| data.starts_with(&format!("data:image/{t};base64,")));
    if !typed {
        return Err(AppError::invalid(format!(
            "The {what} has to be a PNG, JPEG, WebP or GIF image."
        )));
    }
    if data.len() > max {
        return Err(AppError::invalid(format!("That {what} is too large.")));
    }
    Ok(())
}

fn clean(mut p: Project) -> AppResult<Project> {
    p.name = p.name.trim().to_string();
    if p.name.is_empty() {
        return Err(AppError::invalid("A project needs a name."));
    }
    if p.name.chars().count() > 80 {
        p.name = p.name.chars().take(80).collect();
    }
    p.hue = p.hue.rem_euclid(360);
    p.icon = match p.icon.map(|i| i.trim().to_string()) {
        None => None,
        Some(i) if i.is_empty() => None,
        Some(i) if i.starts_with("data:") => {
            check_image(&i, MAX_ICON, "icon")?;
            Some(i)
        }
        Some(i) if i.len() <= 32 && i.chars().count() <= 8 => Some(i),
        Some(_) => return Err(AppError::invalid("An icon is one emoji or an image.")),
    };
    Ok(p)
}

#[tauri::command(async)]
pub fn update_project(state: St<'_>, project: Project) -> AppResult<Project> {
    let project = clean(project)?;
    state.db.update_project(&project)?;
    state.db.get_project(&project.id)
}

#[tauri::command]
pub async fn remove_projects(
    app: AppHandle,
    state: St<'_>,
    ids: Vec<String>,
) -> AppResult<Vec<String>> {
    let mut copies = state.db.list_worktrees()?;
    copies.retain(|w| ids.contains(&w.project_id));
    for w in &copies {
        state.runs.cancel(&w.chat_id);
    }
    let kept = super::worktrees::let_go(state.inner(), &app, copies).await;
    for id in &ids {
        state.db.delete_project(id)?;
    }
    Ok(kept)
}

#[tauri::command(async)]
pub fn set_project_cover(state: St<'_>, id: String, data: Option<String>) -> AppResult<Project> {
    if let Some(d) = &data {
        check_image(d, MAX_COVER, "cover")?;
    }
    state.db.set_project_cover(&id, data.as_deref())?;
    state.db.get_project(&id)
}

#[tauri::command(async)]
pub fn get_project_cover(state: St<'_>, id: String) -> AppResult<Option<String>> {
    state.db.project_cover(&id)
}

#[tauri::command]
pub async fn pick_image(app: AppHandle, title: String) -> AppResult<Option<Attachment>> {
    let picked = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif"])
        .blocking_pick_file();
    Ok(picked
        .and_then(|f| f.into_path().ok())
        .map(|p| attach::load(&p)))
}

fn resolve(
    state: &St<'_>,
    chat_id: Option<&str>,
    project_id: &str,
    path: &str,
) -> AppResult<PathBuf> {
    let roots = chat_roots(&state.db.projects_at(&[project_id.to_string()], chat_id));
    let path = path.trim();
    roots.resolve_read(if path.is_empty() { "." } else { path })
}

#[tauri::command(async)]
pub fn reveal_path(
    app: AppHandle,
    state: St<'_>,
    project_id: String,
    path: String,
    chat_id: Option<String>,
) -> AppResult<()> {
    let abs = resolve(&state, chat_id.as_deref(), &project_id, &path)?;
    let opener = app.opener();
    let done = if abs.is_dir() {
        opener.open_path(abs.to_string_lossy(), None::<&str>)
    } else {
        opener.reveal_item_in_dir(&abs)
    };
    done.map_err(|e| AppError::internal(format!("Couldn't open the file manager: {e}")))
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOverview {
    pub exists: bool,
    #[ts(optional)]
    pub git: Option<GitSummary>,
    pub instruction_files: Vec<InstructionFile>,
    pub languages: Vec<LanguageShare>,
    pub files: u32,
    pub scan_capped: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct GitSummary {
    #[ts(optional)]
    pub branch: Option<String>,
    #[ts(optional)]
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<GitChange>,
    pub change_count: u32,
    pub commits: Vec<Commit>,
}

#[derive(Debug, Serialize, TS, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct GitChange {
    pub path: String,
    pub status: String,
    pub staged: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    #[ts(type = "number")]
    pub at: i64,
    pub author: String,
    pub subject: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct InstructionFile {
    pub name: String,
    pub content: String,
    pub truncated: bool,
    pub used: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct LanguageShare {
    pub name: String,
    #[ts(type = "number")]
    pub bytes: u64,
    pub files: u32,
}

const SHOWN_CHANGES: usize = 60;

fn parse_status(out: &str) -> (Option<String>, Option<String>, u32, u32, Vec<GitChange>) {
    let (mut branch, mut upstream, mut ahead, mut behind) = (None, None, 0, 0);
    let mut changes = Vec::new();
    for line in out.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let (names, counts) = match head.split_once(" [") {
                Some((n, c)) => (n, c.trim_end_matches(']')),
                None => (head, ""),
            };
            let names = names
                .strip_prefix("No commits yet on ")
                .or_else(|| names.strip_prefix("Initial commit on "))
                .unwrap_or(names);
            match names.split_once("...") {
                Some((b, u)) => {
                    branch = Some(b.to_string());
                    upstream = Some(u.to_string());
                }
                None if names.starts_with("HEAD (no branch)") => {}
                None => branch = Some(names.to_string()),
            }
            for part in counts.split(", ") {
                if let Some(n) = part.strip_prefix("ahead ") {
                    ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = part.strip_prefix("behind ") {
                    behind = n.parse().unwrap_or(0);
                }
            }
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let (x, y) = (line.as_bytes()[0], line.as_bytes()[1]);
        let rest = &line[3..];
        let path = rest.split_once(" -> ").map(|(_, to)| to).unwrap_or(rest);
        let path = path.trim_matches('"').to_string();
        let status = match (x, y) {
            (b'?', b'?') => "untracked",
            (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => "conflict",
            (b'R', _) | (_, b'R') => "renamed",
            (b'D', _) | (_, b'D') => "deleted",
            (b'A', _) => "added",
            _ => "modified",
        };
        changes.push(GitChange {
            path,
            status: status.into(),
            staged: x != b' ' && x != b'?',
        });
    }
    (branch, upstream, ahead, behind, changes)
}

async fn git_summary(root: &Path) -> Option<GitSummary> {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let status = git::output(root, &args(&["status", "--porcelain=v1", "--branch"]))
        .await
        .ok()?;
    let (branch, upstream, ahead, behind, mut changes) = parse_status(&status);
    let change_count = changes.len() as u32;
    changes.truncate(SHOWN_CHANGES);
    let log = git::output(
        root,
        &args(&["log", "-n12", "--format=%h%x1f%ct%x1f%an%x1f%s"]),
    )
    .await
    .unwrap_or_default();
    let commits = log
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\u{1f}');
            Some(Commit {
                hash: f.next()?.to_string(),
                at: f.next()?.parse::<i64>().ok()? * 1000,
                author: f.next()?.to_string(),
                subject: f.next().unwrap_or("").to_string(),
            })
        })
        .collect();
    Some(GitSummary {
        branch,
        upstream,
        ahead,
        behind,
        changes,
        change_count,
        commits,
    })
}

fn language(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "rs" => "Rust",
        "ts" | "tsx" | "mts" | "cts" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "py" | "pyi" => "Python",
        "go" => "Go",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "swift" => "Swift",
        "c" | "h" => "C",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => "C++",
        "cs" => "C#",
        "fs" | "fsx" => "F#",
        "rb" => "Ruby",
        "php" => "PHP",
        "html" | "htm" => "HTML",
        "css" | "scss" | "sass" | "less" => "CSS",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "astro" => "Astro",
        "sh" | "bash" | "zsh" | "fish" => "Shell",
        "ps1" | "psm1" => "PowerShell",
        "sql" => "SQL",
        "lua" => "Lua",
        "dart" => "Dart",
        "zig" => "Zig",
        "ex" | "exs" => "Elixir",
        "erl" | "hrl" => "Erlang",
        "hs" => "Haskell",
        "ml" | "mli" => "OCaml",
        "scala" | "sc" => "Scala",
        "clj" | "cljs" | "cljc" => "Clojure",
        "r" => "R",
        "jl" => "Julia",
        "nim" => "Nim",
        "gd" => "GDScript",
        "glsl" | "wgsl" | "hlsl" | "frag" | "vert" => "Shaders",
        "m" | "mm" => "Objective-C",
        "pl" | "pm" => "Perl",
        "tf" => "Terraform",
        _ => return None,
    })
}

fn scan(root: &Path) -> (Vec<LanguageShare>, u32, bool) {
    let mut by: HashMap<&'static str, (u64, u32)> = HashMap::new();
    let (mut files, mut capped) = (0u32, false);
    for entry in fs::walker(root, None).filter_map(Result::ok) {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        files += 1;
        if files as usize > SCAN_CAP {
            capped = true;
            break;
        }
        if let Some(lang) = language(entry.path()) {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let slot = by.entry(lang).or_default();
            slot.0 += size;
            slot.1 += 1;
        }
    }
    let mut langs: Vec<LanguageShare> = by
        .into_iter()
        .map(|(name, (bytes, files))| LanguageShare {
            name: name.into(),
            bytes,
            files,
        })
        .collect();
    langs.sort_by_key(|l| std::cmp::Reverse(l.bytes));
    (langs, files.min(SCAN_CAP as u32), capped)
}

fn instruction_files(root: &Path) -> Vec<InstructionFile> {
    let mut out: Vec<InstructionFile> = Vec::new();
    for name in INSTRUCTION_FILES {
        if let Ok(text) = std::fs::read_to_string(root.join(name)) {
            let truncated = text.chars().count() > 20_000;
            out.push(InstructionFile {
                name: name.into(),
                content: text.chars().take(20_000).collect(),
                truncated,
                used: out.is_empty(),
            });
        }
    }
    out
}

#[tauri::command]
pub async fn project_overview(state: St<'_>, id: String) -> AppResult<ProjectOverview> {
    let project = state.db.get_project(&id)?;
    let Ok(root) = dunce::canonicalize(&project.path) else {
        return Ok(ProjectOverview {
            exists: false,
            git: None,
            instruction_files: Vec::new(),
            languages: Vec::new(),
            files: 0,
            scan_capped: false,
        });
    };
    let scan_root = root.clone();
    let scanned = tauri::async_runtime::spawn_blocking(move || {
        (scan(&scan_root), instruction_files(&scan_root))
    });
    let git = git_summary(&root).await;
    let ((languages, files, scan_capped), instruction_files) = scanned
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;
    Ok(ProjectOverview {
        exists: true,
        git,
        instruction_files,
        languages,
        files,
        scan_capped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(icon: Option<&str>) -> Project {
        Project {
            id: "p".into(),
            name: "  Demo  ".into(),
            path: "/tmp".into(),
            hue: -30,
            instructions: String::new(),
            icon: icon.map(Into::into),
            cover_at: None,
            pinned: false,
            last_opened: 0,
            away_at: 0,
        }
    }

    #[test]
    fn cleans_names_hues_and_icons() {
        let p = clean(project(Some("🦊"))).unwrap();
        assert_eq!(p.name, "Demo");
        assert_eq!(p.hue, 330);
        assert_eq!(p.icon.as_deref(), Some("🦊"));
        assert_eq!(clean(project(Some("  "))).unwrap().icon, None);
        assert!(clean(project(Some("data:image/png;base64,AAAA"))).is_ok());
        assert!(clean(project(Some("data:text/html;base64,AAAA"))).is_err());
        assert!(clean(project(Some("a whole sentence here, not an icon"))).is_err());
        let big = format!("data:image/png;base64,{}", "A".repeat(MAX_ICON));
        assert!(clean(project(Some(&big))).is_err());
        let mut nameless = project(None);
        nameless.name = " ".into();
        assert!(clean(nameless).is_err());
    }

    #[test]
    fn parses_git_status() {
        let out = "## main...origin/main [ahead 2, behind 1]\n M src/a.rs\nA  new.txt\n?? scratch.md\nR  old.rs -> moved.rs\nUU both.txt\n D gone.txt\n";
        let (branch, upstream, ahead, behind, changes) = parse_status(out);
        assert_eq!(branch.as_deref(), Some("main"));
        assert_eq!(upstream.as_deref(), Some("origin/main"));
        assert_eq!((ahead, behind), (2, 1));
        let st: Vec<(&str, &str, bool)> = changes
            .iter()
            .map(|c| (c.path.as_str(), c.status.as_str(), c.staged))
            .collect();
        assert_eq!(
            st,
            vec![
                ("src/a.rs", "modified", false),
                ("new.txt", "added", true),
                ("scratch.md", "untracked", false),
                ("moved.rs", "renamed", true),
                ("both.txt", "conflict", true),
                ("gone.txt", "deleted", false),
            ]
        );
        let (b, u, ..) = parse_status("## No commits yet on dev\n");
        assert_eq!((b.as_deref(), u), (Some("dev"), None));
    }

    #[test]
    fn scans_languages_and_instruction_files() {
        let dir = std::env::temp_dir().join(format!("zown-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n".repeat(20)).unwrap();
        std::fs::write(dir.join("src/app.ts"), "export {}\n").unwrap();
        std::fs::write(dir.join("package.json"), "{}").unwrap();
        std::fs::write(dir.join("CLAUDE.md"), "Use pnpm.").unwrap();
        let (langs, files, capped) = scan(&dir);
        assert_eq!(files, 4);
        assert!(!capped);
        assert_eq!(langs[0].name, "Rust");
        assert_eq!(langs[1].name, "TypeScript");
        assert_eq!(langs.len(), 2, "JSON and Markdown aren't counted");
        let found = instruction_files(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "CLAUDE.md");
        assert!(found[0].used);
    }
}
