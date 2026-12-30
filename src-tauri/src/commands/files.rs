use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use base64::Engine;
use grep_regex::RegexMatcherBuilder;
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkMatch};
use regex::Regex;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use ts_rs::TS;

use super::St;
use crate::domain::{Message, Part, ToolMeta};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::state::AppState;
use crate::tools::{fs::walker, guard::Roots, search};

const MAX_TEXT: u64 = 8 * 1024 * 1024;
const MAX_IMAGE: u64 = 24 * 1024 * 1024;
const MAX_ENTRIES: usize = 4_000;
const MAX_HITS: usize = 1_000;
const MAX_HITS_IN_FILE: usize = 100;
const MAX_HIT_TEXT: usize = 240;
const MAX_FOLDERS: usize = 8;
const MAX_NAMED: usize = 6;

#[derive(Debug, Clone, Copy, Serialize, TS, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum FilePlaceKind {
    Project,
    Used,
    Other,
    Home,
    Computer,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct FilePlace {
    pub path: String,
    pub name: String,
    pub kind: FilePlaceKind,
    pub files: Vec<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub ignored: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub path: String,
    #[ts(optional)]
    pub parent: Option<String>,
    pub entries: Vec<FolderEntry>,
    pub left_out: u32,
}

#[derive(Debug, Clone, Copy, Serialize, TS, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Text,
    Image,
    Sound,
    Video,
    Binary,
    TooLarge,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct OpenFile {
    pub path: String,
    pub kind: FileKind,
    #[ts(optional)]
    pub text: Option<String>,
    #[ts(optional)]
    pub image: Option<String>,
    #[ts(type = "number")]
    pub size: u64,
    pub stamp: String,
    pub hash: String,
    pub crlf: bool,
    pub bom: bool,
    pub read_only: bool,
    pub garbled: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct FileSave {
    pub path: String,
    pub text: String,
    pub crlf: bool,
    pub bom: bool,
    #[ts(optional)]
    #[serde(default)]
    pub known: Option<KnownFile>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct KnownFile {
    pub stamp: String,
    pub hash: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct SavedFile {
    pub conflict: bool,
    pub stamp: String,
    pub hash: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct FileHits {
    pub path: String,
    pub name: String,
    pub hits: Vec<TextHit>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct TextHit {
    pub line: u32,
    pub text: String,
    pub from: u32,
    pub to: u32,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct TextSearch {
    pub files: Vec<FileHits>,
    pub total: u32,
    pub cut: bool,
}

pub(super) async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

fn full(path: &str) -> AppResult<PathBuf> {
    let path = path.trim();
    let p = match path.strip_prefix('~') {
        Some("") => home().unwrap_or_default(),
        Some(rest) if rest.starts_with(['/', '\\']) => home()
            .unwrap_or_default()
            .join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(path),
    };
    if p.is_absolute() {
        Ok(p)
    } else {
        Err(AppError::invalid(format!("{path} is not a full path.")))
    }
}

fn shown(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map_or_else(|| shown(p), |n| n.to_string_lossy().into_owned())
}

fn stamp(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    let at = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Some(format!("{}-{at}", m.len()))
}

fn hash(bytes: &[u8]) -> String {
    crate::db::checkpoints::hash(bytes)
}

fn media_type(p: &Path) -> Option<&'static str> {
    Some(
        match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            "ico" => "image/x-icon",
            "avif" => "image/avif",
            _ => return None,
        },
    )
}

static PATHS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(if cfg!(windows) {
        r#"(?:~|[A-Za-z]:)[\\/][^\s"'`<>|;&()$*?\[\]{},:]+"#
    } else {
        r#"(?:^|[\s"'`=(:])((?:~|/)(?:[^\s"'`<>|;&()$*?\[\]{},:\\]|\\ )+)"#
    })
    .expect("a valid pattern")
});

const NOT_WORTH_IT: [&str; 9] = [
    "/dev", "/proc", "/sys", "/bin", "/sbin", "/usr", "/lib", "/lib64", "/run",
];

fn paths_in(text: &str) -> Vec<PathBuf> {
    PATHS
        .captures_iter(text)
        .filter_map(|c| c.get(1).or_else(|| c.get(0)))
        .map(|m| m.as_str().replace("\\ ", " "))
        .map(|m| m.trim_end_matches(['.', '/', '\\']).to_string())
        .filter(|m| m.len() > 2)
        .filter_map(|m| full(&m).ok())
        .filter(|p| !NOT_WORTH_IT.iter().any(|x| p.starts_with(x)))
        .collect()
}

fn said_paths(messages: &[Message]) -> Vec<(PathBuf, bool)> {
    let mut out = Vec::new();
    for p in messages.iter().flat_map(|m| &m.parts) {
        match p {
            Part::Text { text } => out.extend(paths_in(text).into_iter().map(|p| (p, false))),
            Part::Tool { call } => {
                let made = matches!(call.meta, Some(ToolMeta::Diff { .. }));
                for key in ["path", "command"] {
                    if let Some(text) = call.input[key].as_str() {
                        out.extend(paths_in(text).into_iter().map(|p| (p, made)));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn used_folders(messages: &[Message], known: &[PathBuf]) -> Vec<FilePlace> {
    struct Seen {
        score: usize,
        files: Vec<String>,
    }
    let own = home();
    let mut folders: HashMap<PathBuf, Seen> = HashMap::new();
    let mut checked: HashMap<PathBuf, Option<bool>> = HashMap::new();
    for (at, (path, made)) in said_paths(messages).into_iter().enumerate() {
        if known.iter().any(|k| path.starts_with(k)) {
            continue;
        }
        let kind = *checked
            .entry(path.clone())
            .or_insert_with(|| std::fs::metadata(&path).ok().map(|m| m.is_dir()));
        let Some(is_dir) = kind else { continue };
        let folder = if is_dir {
            path.clone()
        } else {
            path.parent().map(Path::to_path_buf).unwrap_or_default()
        };
        if folder.parent().is_none() || own.as_deref() == Some(folder.as_path()) && is_dir {
            continue;
        }
        let seen = folders.entry(folder).or_insert(Seen {
            score: 0,
            files: Vec::new(),
        });
        seen.score = seen.score.max(at) + if made { 40 } else { 2 };
        if !is_dir {
            let name = name_of(&path);
            seen.files.retain(|f| *f != name);
            seen.files.insert(0, name);
            seen.files.truncate(MAX_NAMED);
        }
    }
    let mut list: Vec<(PathBuf, Seen)> = folders.into_iter().collect();
    list.sort_by(|a, b| b.1.score.cmp(&a.1.score).then_with(|| a.0.cmp(&b.0)));
    list.into_iter()
        .take(MAX_FOLDERS)
        .map(|(p, s)| FilePlace {
            name: name_of(&p),
            path: shown(&p),
            kind: FilePlaceKind::Used,
            files: s.files,
        })
        .collect()
}

#[tauri::command]
pub async fn file_places(
    state: St<'_>,
    chat_id: Option<String>,
    project_ids: Vec<String>,
) -> AppResult<Vec<FilePlace>> {
    let state = state.inner().clone();
    aside(move || {
        let here = state.db.projects_at(&project_ids, chat_id.as_deref());
        let place = |path: &str, name: &str, kind| FilePlace {
            path: path.to_string(),
            name: name.to_string(),
            kind,
            files: Vec::new(),
        };
        let mut out: Vec<FilePlace> = here
            .iter()
            .filter(|p| Path::new(&p.path).is_dir())
            .map(|p| place(&p.path, &p.name, FilePlaceKind::Project))
            .collect();
        let known: Vec<PathBuf> = here.iter().map(|p| PathBuf::from(&p.path)).collect();
        if let Some(chat) = &chat_id {
            out.extend(used_folders(&state.db.list_messages(chat)?, &known));
        }
        let listed: HashSet<String> = out.iter().map(|p| p.path.clone()).collect();
        out.extend(
            state
                .db
                .list_projects()?
                .iter()
                .filter(|p| !project_ids.contains(&p.id) && !listed.contains(&p.path))
                .filter(|p| Path::new(&p.path).is_dir())
                .map(|p| place(&p.path, &p.name, FilePlaceKind::Other)),
        );
        if let Some(h) = home() {
            out.push(place(&shown(&h), "Home", FilePlaceKind::Home));
        }
        #[cfg(not(windows))]
        out.push(place("/", "Computer", FilePlaceKind::Computer));
        #[cfg(windows)]
        out.extend(
            ('A'..='Z')
                .map(|c| format!("{c}:\\"))
                .filter(|d| Path::new(d).is_dir())
                .map(|d| place(&d, &d, FilePlaceKind::Computer)),
        );
        Ok(out)
    })
    .await
}

#[tauri::command]
pub async fn list_folder(path: String) -> AppResult<Folder> {
    aside(move || folder(&full(&path)?)).await
}

fn folder(dir: &Path) -> AppResult<Folder> {
    let listed = std::fs::read_dir(dir).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => {
            AppError::not_found(format!("There is no folder {}.", dir.display()))
        }
        io::ErrorKind::PermissionDenied => {
            AppError::denied(format!("You may not look into {}.", dir.display()))
        }
        _ => AppError::invalid(format!("{} can't be opened: {e}", dir.display())),
    })?;
    let kept: HashSet<PathBuf> = walker(dir, Some(1))
        .filter_map(Result::ok)
        .filter(|e| e.depth() == 1)
        .map(|e| e.into_path())
        .collect();
    let mut entries: Vec<FolderEntry> = listed
        .filter_map(Result::ok)
        .map(|e| {
            let path = e.path();
            FolderEntry {
                name: e.file_name().to_string_lossy().into_owned(),
                dir: path.is_dir(),
                ignored: !kept.contains(&path),
                path: shown(&path),
            }
        })
        .collect();
    entries.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let left_out = entries.len().saturating_sub(MAX_ENTRIES) as u32;
    entries.truncate(MAX_ENTRIES);
    Ok(Folder {
        path: shown(dir),
        parent: dir.parent().map(shown),
        entries,
        left_out,
    })
}

#[tauri::command]
pub async fn open_file(path: String) -> AppResult<OpenFile> {
    aside(move || opened(&full(&path)?)).await
}

fn opened(path: &Path) -> AppResult<OpenFile> {
    let meta = std::fs::metadata(path)
        .map_err(|_| AppError::not_found(format!("{} is not there anymore.", path.display())))?;
    if meta.is_dir() {
        return Err(AppError::invalid(format!(
            "{} is a folder.",
            path.display()
        )));
    }
    let mut out = OpenFile {
        path: shown(path),
        kind: FileKind::Binary,
        text: None,
        image: None,
        size: meta.len(),
        stamp: stamp(path).unwrap_or_default(),
        hash: String::new(),
        crlf: false,
        bom: false,
        read_only: meta.permissions().readonly(),
        garbled: false,
    };
    if !meta.is_file() {
        return Ok(out);
    }
    if let Some(video) = crate::player::plays(path) {
        out.kind = if video {
            FileKind::Video
        } else {
            FileKind::Sound
        };
        return Ok(out);
    }
    let picture = media_type(path);
    let most = if picture.is_some() {
        MAX_IMAGE
    } else {
        MAX_TEXT
    };
    if meta.len() > most {
        out.kind = FileKind::TooLarge;
        return Ok(out);
    }
    let bytes = std::fs::read(path)
        .map_err(|e| AppError::invalid(format!("{} can't be read: {e}", path.display())))?;
    out.hash = hash(&bytes);
    if let Some(kind) = picture {
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        out.kind = FileKind::Image;
        out.image = Some(format!("data:{kind};base64,{data}"));
        return Ok(out);
    }
    if bytes.iter().take(8_000).any(|b| *b == 0) {
        return Ok(out);
    }
    let body = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    out.bom = body.len() != bytes.len();
    let text = match std::str::from_utf8(body) {
        Ok(t) => t.to_string(),
        Err(_) => {
            out.garbled = true;
            out.read_only = true;
            String::from_utf8_lossy(body).into_owned()
        }
    };
    let windows = text.matches("\r\n").count();
    out.crlf = windows > 0 && windows * 2 >= text.matches('\n').count();
    out.kind = FileKind::Text;
    out.text = Some(text.replace("\r\n", "\n"));
    Ok(out)
}

#[tauri::command]
pub async fn file_stamps(paths: Vec<String>) -> AppResult<Vec<Option<String>>> {
    aside(move || Ok(paths.iter().map(|p| stamp(Path::new(p))).collect())).await
}

#[tauri::command]
pub async fn save_file(
    app: AppHandle,
    file: FileSave,
    chat_id: Option<String>,
) -> AppResult<SavedFile> {
    let saved = aside(move || save(&file)).await?;
    if let Some(chat_id) = chat_id.filter(|_| !saved.conflict) {
        emit(&app, AgentEvent::FilesChanged { chat_id });
    }
    Ok(saved)
}

fn save(file: &FileSave) -> AppResult<SavedFile> {
    let path = full(&file.path)?;
    if let Some(known) = &file.known
        && stamp(&path).as_deref() != Some(&known.stamp)
    {
        let now = std::fs::read(&path).ok().map(|b| hash(&b));
        if now.as_deref() != Some(&known.hash) {
            return Ok(SavedFile {
                conflict: true,
                stamp: stamp(&path).unwrap_or_default(),
                hash: now.unwrap_or_default(),
            });
        }
    }
    let text = if file.crlf {
        file.text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        file.text.clone()
    };
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if file.bom {
        bytes.extend_from_slice(b"\xef\xbb\xbf");
    }
    bytes.extend_from_slice(text.as_bytes());
    let place = dunce::canonicalize(&path).unwrap_or(path);
    crate::util::write_atomic(&place, &bytes).map_err(|e| {
        AppError::invalid(match e.kind() {
            io::ErrorKind::PermissionDenied => {
                format!("You may not change {}.", place.display())
            }
            _ => format!("{} couldn't be saved: {e}", place.display()),
        })
    })?;
    Ok(SavedFile {
        conflict: false,
        stamp: stamp(&place).unwrap_or_default(),
        hash: hash(&bytes),
    })
}

fn free(path: &Path) -> AppResult<()> {
    let name = name_of(path);
    if name.trim().is_empty() || name == "." || name == ".." {
        return Err(AppError::invalid(
            "That name doesn't work. Try another one.",
        ));
    }
    if path.symlink_metadata().is_ok() {
        return Err(AppError::invalid(format!(
            "There already is something called {name} here."
        )));
    }
    Ok(())
}

#[tauri::command]
pub async fn make_entry(path: String, dir: bool) -> AppResult<String> {
    aside(move || {
        let p = full(&path)?;
        free(&p)?;
        if dir {
            std::fs::create_dir_all(&p)?;
        } else {
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&p)?;
        }
        Ok(shown(&p))
    })
    .await
}

#[tauri::command]
pub async fn move_entry(from: String, to: String) -> AppResult<String> {
    aside(move || {
        let (from, to) = (full(&from)?, full(&to)?);
        let only_case = shown(&from).to_lowercase() == shown(&to).to_lowercase();
        if !only_case || cfg!(target_os = "linux") {
            free(&to)?;
        }
        std::fs::rename(&from, &to)?;
        Ok(shown(&to))
    })
    .await
}

#[tauri::command]
pub async fn trash_entry(state: St<'_>, path: String) -> AppResult<()> {
    let state = state.inner().clone();
    aside(move || {
        let p = full(&path)?;
        may_go(&state, &p)?;
        trash::delete(&p).map_err(|e| {
            AppError::invalid(format!(
                "{} couldn't be moved to the trash: {e}",
                name_of(&p)
            ))
        })
    })
    .await
}

pub(super) fn may_go(state: &AppState, p: &Path) -> AppResult<()> {
    let holds = |inner: &Path| inner.starts_with(p);
    let needed = p.parent().is_none()
        || home().is_some_and(|h| holds(&h))
        || holds(&state.data_dir)
        || state
            .db
            .list_projects()?
            .iter()
            .any(|x| holds(Path::new(&x.path)));
    if needed {
        return Err(AppError::invalid(
            "This folder holds a project or your home folder, so it stays. Use your file manager if you really mean it.",
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn copy_file(from: String, to: String) -> AppResult<()> {
    aside(move || {
        std::fs::copy(full(&from)?, full(&to)?)?;
        Ok(())
    })
    .await
}

#[tauri::command(async)]
pub fn show_file(app: AppHandle, path: String, open: bool) -> AppResult<()> {
    let p = full(&path)?;
    let opener = app.opener();
    let done = if open || p.is_dir() {
        opener.open_path(shown(&p), None::<&str>)
    } else {
        opener.reveal_item_in_dir(&p)
    };
    done.map_err(|e| AppError::internal(format!("Couldn't open it: {e}")))
}

#[tauri::command]
pub async fn find_paths(root: String, query: String) -> AppResult<Vec<String>> {
    aside(move || {
        let roots = Roots {
            write: vec![full(&root)?],
            read: Vec::new(),
        };
        Ok(search::find_files(&roots, &query, 80))
    })
    .await
}

struct Hits<'a> {
    matcher: &'a grep_regex::RegexMatcher,
    list: Vec<TextHit>,
    most: usize,
}

impl Sink for Hits<'_> {
    type Error = io::Error;

    fn matched(&mut self, _: &Searcher, m: &SinkMatch<'_>) -> Result<bool, io::Error> {
        use grep_matcher::Matcher;
        let text = String::from_utf8_lossy(m.bytes());
        let text = text.trim_end_matches(['\n', '\r']);
        let found = self.matcher.find(text.as_bytes()).ok().flatten();
        let (start, end) = found.map_or((0, 0), |f| (f.start(), f.end()));
        let start = text.floor_char_boundary(start);
        let end = text.ceil_char_boundary(end).max(start);
        let lead = text.len() - text.trim_start().len();
        let cut = if start > lead + 90 {
            text.ceil_char_boundary(start - 60)
        } else {
            lead.min(start)
        };
        let stop = text
            .floor_char_boundary((cut + MAX_HIT_TEXT).min(text.len()))
            .max(cut);
        let units = |s: &str| s.encode_utf16().count() as u32;
        self.list.push(TextHit {
            line: m.line_number().unwrap_or(0) as u32,
            text: text[cut..stop].to_string(),
            from: units(&text[cut..start.min(stop)]),
            to: units(&text[cut..end.min(stop)]),
        });
        Ok(self.list.len() < self.most)
    }
}

#[tauri::command]
pub async fn search_text(
    root: String,
    query: String,
    case: bool,
    pattern: bool,
) -> AppResult<TextSearch> {
    aside(move || find_text(&full(&root)?, &query, case, pattern)).await
}

pub(super) fn find_text(
    root: &Path,
    query: &str,
    case: bool,
    pattern: bool,
) -> AppResult<TextSearch> {
    let mut out = TextSearch {
        files: Vec::new(),
        total: 0,
        cut: false,
    };
    if query.is_empty() {
        return Ok(out);
    }
    let looked = if pattern {
        query.to_string()
    } else {
        regex::escape(query)
    };
    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(!case)
        .build(&looked)
        .map_err(|_| AppError::invalid("This pattern isn't finished or isn't valid."))?;
    let mut searcher = SearcherBuilder::new()
        .binary_detection(BinaryDetection::quit(0))
        .line_number(true)
        .build();
    let files = walker(root, None)
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter(|e| e.metadata().is_ok_and(|m| m.len() <= MAX_TEXT));
    for e in files {
        let left = MAX_HITS - out.total as usize;
        let mut sink = Hits {
            matcher: &matcher,
            list: Vec::new(),
            most: left.min(MAX_HITS_IN_FILE),
        };
        let _ = searcher.search_path(&matcher, e.path(), &mut sink);
        if sink.list.is_empty() {
            continue;
        }
        out.total += sink.list.len() as u32;
        let name = e.path().strip_prefix(root).unwrap_or(e.path());
        out.files.push(FileHits {
            path: shown(e.path()),
            name: name.to_string_lossy().replace('\\', "/"),
            hits: sink.list,
        });
        if out.total as usize >= MAX_HITS {
            out.cut = true;
            break;
        }
    }
    Ok(out)
}

fn without_line(name: &str) -> &str {
    static LINE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?::\d+){1,2}$|#L\d+(?:-L?\d+)?$").expect("a valid pattern"));
    LINE.find(name).map_or(name, |m| &name[..m.start()])
}

fn locate(name: &str, roots: &[PathBuf], touched: &[PathBuf]) -> Option<PathBuf> {
    let name = without_line(name.trim());
    if name.is_empty() || name.contains('\n') || name.len() > 600 {
        return None;
    }
    if let Ok(p) = full(name) {
        return p.is_file().then_some(p);
    }
    let rel = name.trim_start_matches("./");
    if rel.is_empty() || rel.starts_with("..") {
        return None;
    }
    roots
        .iter()
        .map(|r| r.join(rel))
        .chain(roots.iter().filter_map(|r| {
            let own = r.file_name()?.to_str()?;
            rel.strip_prefix(own)?
                .strip_prefix('/')
                .map(|rest| r.join(rest))
        }))
        .find(|p| p.is_file())
        .or_else(|| {
            touched
                .iter()
                .rev()
                .find(|p| p.ends_with(rel) && p.is_file())
                .cloned()
        })
}

#[tauri::command]
pub async fn locate_files(
    state: St<'_>,
    chat_id: Option<String>,
    project_ids: Vec<String>,
    names: Vec<String>,
) -> AppResult<Vec<Option<String>>> {
    let state = state.inner().clone();
    aside(move || {
        let roots: Vec<PathBuf> = state
            .db
            .projects_at(&project_ids, chat_id.as_deref())
            .into_iter()
            .map(|p| PathBuf::from(p.path))
            .collect();
        let mut touched: Vec<PathBuf> = Vec::new();
        if let Some(chat) = &chat_id {
            touched.extend(
                said_paths(&state.db.list_messages(chat)?)
                    .into_iter()
                    .map(|p| p.0),
            );
            touched.extend(state.db.changed_paths(chat)?);
        }
        Ok(names
            .iter()
            .map(|n| locate(n, &roots, &touched).map(|p| shown(&p)))
            .collect())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("zown-files-{}", crate::util::new_id()));
            std::fs::create_dir_all(&p).unwrap();
            Self(dunce::canonicalize(&p).unwrap())
        }

        fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let p = self.0.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, bytes).unwrap();
            p
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn change(f: &OpenFile, text: &str) -> FileSave {
        FileSave {
            path: f.path.clone(),
            text: text.into(),
            crlf: f.crlf,
            bom: f.bom,
            known: Some(KnownFile {
                stamp: f.stamp.clone(),
                hash: f.hash.clone(),
            }),
        }
    }

    #[test]
    fn saving_keeps_line_ends_and_the_byte_order_mark() {
        let d = Dir::new();
        let p = d.put("a.txt", b"\xef\xbb\xbfone\r\ntwo\r\n");
        let f = opened(&p).unwrap();
        assert_eq!(f.text.as_deref(), Some("one\ntwo\n"));
        assert!(f.crlf && f.bom);
        assert!(!save(&change(&f, "one\n2\n")).unwrap().conflict);
        assert_eq!(std::fs::read(&p).unwrap(), b"\xef\xbb\xbfone\r\n2\r\n");
    }

    #[test]
    fn a_file_changed_by_someone_else_is_not_overwritten() {
        let d = Dir::new();
        let p = d.put("a.txt", b"one\n");
        let f = opened(&p).unwrap();
        std::fs::write(&p, "from the agent\n").unwrap();
        let said = save(&change(&f, "mine\n")).unwrap();
        assert!(said.conflict);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "from the agent\n");
        let mut anyway = change(&f, "mine\n");
        anyway.known = None;
        assert!(!save(&anyway).unwrap().conflict);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "mine\n");
        std::fs::remove_file(&p).unwrap();
        assert!(save(&change(&f, "x")).unwrap().conflict);
        assert!(!p.exists());
    }

    #[test]
    fn a_file_that_was_only_touched_can_still_be_saved() {
        let d = Dir::new();
        let p = d.put("a.txt", b"one\n");
        let mut f = opened(&p).unwrap();
        f.stamp = "0-0".into();
        assert!(!save(&change(&f, "two\n")).unwrap().conflict);
    }

    #[test]
    fn files_that_are_not_text_are_told_apart() {
        let d = Dir::new();
        assert_eq!(
            opened(&d.put("a.bin", b"\0\x01")).unwrap().kind,
            FileKind::Binary
        );
        assert_eq!(
            opened(&d.put("a.png", b"\x89PNG")).unwrap().kind,
            FileKind::Image
        );
        let old = opened(&d.put("latin.txt", b"caf\xe9")).unwrap();
        assert!(old.garbled && old.read_only);
        assert!(opened(&d.0).is_err());
        assert!(opened(&d.0.join("gone")).is_err());
    }

    #[test]
    fn a_folder_lists_everything_and_marks_what_git_ignores() {
        let d = Dir::new();
        d.put(".gitignore", b"*.log\n");
        d.put("b.log", b"");
        d.put("A.txt", b"");
        d.put("sub/c.txt", b"");
        d.put("node_modules/x/y.js", b"");
        let f = folder(&d.0).unwrap();
        let list: Vec<(&str, bool, bool)> = f
            .entries
            .iter()
            .map(|e| (e.name.as_str(), e.dir, e.ignored))
            .collect();
        assert_eq!(
            list,
            [
                ("node_modules", true, true),
                ("sub", true, false),
                (".gitignore", false, false),
                ("A.txt", false, false),
                ("b.log", false, true),
            ]
        );
        assert!(folder(&d.0.join("gone")).is_err());
    }

    #[test]
    fn text_is_found_with_its_place_in_the_line() {
        let d = Dir::new();
        d.put(
            "a.rs",
            "fn main() {\n    let größe = \"Needle\";\n}\n".as_bytes(),
        );
        d.put("sub/b.rs", b"needle needle\n");
        d.put("c.bin", b"\0needle");
        let r = find_text(&d.0, "needle", false, false).unwrap();
        assert_eq!((r.files.len(), r.total, r.cut), (2, 2, false));
        let hit = &r.files.iter().find(|f| f.name == "a.rs").unwrap().hits[0];
        assert_eq!(
            (hit.line, hit.text.as_str()),
            (2, "let größe = \"Needle\";")
        );
        assert_eq!((hit.from, hit.to), (13, 19));
        assert_eq!(find_text(&d.0, "needle", true, false).unwrap().total, 1);
        assert_eq!(find_text(&d.0, "n.edle", true, true).unwrap().total, 1);
        assert_eq!(find_text(&d.0, "n.edle", true, false).unwrap().total, 0);
        assert!(find_text(&d.0, "(", true, true).is_err());
        let long = format!("{}needle{}", "é".repeat(300), "ü".repeat(300));
        d.put("long.txt", long.as_bytes());
        let far = find_text(&d.0, "needle", true, false).unwrap();
        let hit = &far
            .files
            .iter()
            .find(|f| f.name == "long.txt")
            .unwrap()
            .hits[0];
        let units: Vec<u16> = hit.text.encode_utf16().collect();
        let found = String::from_utf16(&units[hit.from as usize..hit.to as usize]).unwrap();
        assert_eq!(found, "needle");
    }

    #[test]
    fn names_in_a_reply_lead_to_files() {
        let d = Dir::new();
        let own = d.put("app/src/main.rs", b"");
        let note = d.put("elsewhere/issue.txt", b"");
        let roots = [d.0.join("app")];
        let touched = [note.clone()];
        let at = |n: &str| locate(n, &roots, &touched);
        assert_eq!(at("src/main.rs:12:3"), Some(own.clone()));
        assert_eq!(at("./src/main.rs#L4-L9"), Some(own.clone()));
        assert_eq!(at("app/src/main.rs"), Some(own.clone()));
        assert_eq!(at(&own.to_string_lossy()), Some(own));
        assert_eq!(at("issue.txt"), Some(note));
        assert_eq!(at("src"), None);
        assert_eq!(at("../elsewhere/issue.txt"), None);
        assert_eq!(at("npm run build"), None);
    }

    #[cfg(unix)]
    #[test]
    fn folders_used_outside_the_project_are_suggested() {
        let d = Dir::new();
        let project = d.0.join("app");
        d.put("app/a.txt", b"");
        d.put("notes/issue.txt", b"");
        let said = |text: String| Message {
            id: "m".into(),
            chat_id: "c".into(),
            role: crate::domain::Role::Assistant,
            parts: vec![Part::Text { text }],
            model: None,
            provider_id: None,
            usage: None,
            created_at: 0,
            duration_ms: None,
        };
        let root = d.0.to_string_lossy();
        let list = used_folders(
            &[
                said(format!("I read `{root}/app/a.txt` and /usr/bin/env.")),
                said(format!(
                    "Wrote \"{root}/notes/issue.txt\". Also {root}/gone/x.txt"
                )),
            ],
            &[project],
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "notes");
        assert_eq!(list[0].files, ["issue.txt"]);
    }
}
