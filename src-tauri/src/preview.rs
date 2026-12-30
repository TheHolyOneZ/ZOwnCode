use std::collections::HashMap;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use regex::Regex;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};

pub const LIVE_JS: &str = include_str!("preview.js");
pub const OWN: &str = "/__zown/";
const LOOK_EVERY: Duration = Duration::from_millis(300);
const BEAT: Duration = Duration::from_secs(12);
const HEAD_LIMIT: usize = 32 * 1024;
const HEAD_TIME: Duration = Duration::from_secs(10);
const MAX_PAGE: u64 = 16 * 1024 * 1024;

type Stamp = Option<(u64, SystemTime)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Style,
    Page,
}

impl Change {
    fn of(path: &Path) -> Self {
        if kind_of(path) == "text/css; charset=utf-8" {
            Self::Style
        } else {
            Self::Page
        }
    }
}

struct Site {
    root: PathBuf,
    port: u16,
    users: AtomicUsize,
    listeners: AtomicUsize,
    served: Mutex<HashMap<PathBuf, Stamp>>,
    drafts: Mutex<HashMap<PathBuf, String>>,
    changed: broadcast::Sender<Change>,
    stop: CancellationToken,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn stamp(p: &Path) -> Stamp {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

#[derive(Default)]
pub struct Previews {
    sites: Mutex<HashMap<u16, Arc<Site>>>,
}

pub static PREVIEWS: LazyLock<Previews> = LazyLock::new(Previews::default);

pub struct Opened {
    pub port: u16,
    pub root: PathBuf,
    pub page: String,
}

impl Previews {
    pub async fn open(&self, file: &Path, folder: Option<&Path>) -> AppResult<Opened> {
        let gone = || AppError::not_found("This file isn't there anymore.");
        let file = dunce::canonicalize(file).map_err(|_| gone())?;
        let parent = file.parent().ok_or_else(gone)?;
        let root = folder
            .and_then(|f| dunce::canonicalize(f).ok())
            .filter(|f| file.starts_with(f) && !too_wide(f))
            .unwrap_or_else(|| parent.to_path_buf());
        let page = address(&root, &file);
        let known = held(&self.sites).values().find(|s| s.root == root).cloned();
        if let Some(site) = known {
            site.users.fetch_add(1, Ordering::Relaxed);
            return Ok(Opened {
                port: site.port,
                root,
                page,
            });
        }
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let site = Arc::new(Site {
            root: root.clone(),
            port,
            users: AtomicUsize::new(1),
            listeners: AtomicUsize::new(0),
            served: Mutex::default(),
            drafts: Mutex::default(),
            changed: broadcast::Sender::new(16),
            stop: CancellationToken::new(),
        });
        held(&self.sites).insert(port, site.clone());
        tauri::async_runtime::spawn(watch(site.clone()));
        tauri::async_runtime::spawn(serve(site, listener));
        Ok(Opened { port, root, page })
    }

    pub fn owns(&self, port: u16) -> bool {
        held(&self.sites).contains_key(&port)
    }

    pub fn close(&self, port: u16) {
        let mut sites = held(&self.sites);
        let Some(site) = sites.get(&port) else { return };
        if site.users.fetch_sub(1, Ordering::Relaxed) <= 1 {
            site.stop.cancel();
            sites.remove(&port);
        }
    }

    pub fn typed(&self, path: &Path, text: Option<String>) {
        let Ok(path) = dunce::canonicalize(path) else {
            return;
        };
        let sites: Vec<Arc<Site>> = held(&self.sites).values().cloned().collect();
        for site in sites.into_iter().filter(|s| path.starts_with(&s.root)) {
            site.typed(&path, text.clone());
        }
    }
}

impl Site {
    fn typed(&self, path: &Path, text: Option<String>) {
        let before = {
            let mut drafts = held(&self.drafts);
            match &text {
                Some(t) => drafts.insert(path.to_path_buf(), t.clone()),
                None => drafts.remove(path),
            }
        };
        let same = match &text {
            Some(t) => before.as_ref() == Some(t),
            None => before.is_none_or(|b| std::fs::read_to_string(path).is_ok_and(|now| now == b)),
        };
        let mut served = held(&self.served);
        let Some(seen) = served.get_mut(path) else {
            return;
        };
        if same {
            *seen = stamp(path);
        } else {
            let _ = self.changed.send(Change::of(path));
        }
    }

    fn inside(&self, path: PathBuf) -> Option<PathBuf> {
        let real = dunce::canonicalize(path).ok()?;
        real.starts_with(&self.root).then_some(real)
    }

    fn find(&self, path: &str, from: Option<&str>) -> Option<Found> {
        let parts = parts_of(path)?;
        let near = from.and_then(parts_of).unwrap_or_default();
        let mut starts = vec![PathBuf::new()];
        for n in (1..near.len()).rev() {
            starts.push(near[..n].iter().collect());
        }
        for start in &starts {
            let at = self
                .root
                .join(start)
                .join(parts.iter().collect::<PathBuf>());
            if at.is_dir() {
                for index in ["index.html", "index.htm"] {
                    if let Some(p) = self.inside(at.join(index)) {
                        return Some(if path.ends_with('/') {
                            Found::File(p)
                        } else {
                            Found::Folder
                        });
                    }
                }
            } else if at.is_file() {
                return self.inside(at).map(Found::File);
            } else if at.extension().is_none() && !path.ends_with('/') {
                let page = at.with_extension("html");
                if page.is_file() {
                    return self.inside(page).map(Found::File);
                }
            }
        }
        None
    }
}

enum Found {
    File(PathBuf),
    Folder,
}

pub fn too_wide(folder: &Path) -> bool {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .and_then(|h| dunce::canonicalize(h).ok());
    folder.parent().is_none() || home.is_some_and(|h| h.starts_with(folder))
}

fn address(root: &Path, file: &Path) -> String {
    let rest = file.strip_prefix(root).unwrap_or(file);
    let parts: Vec<String> = rest
        .components()
        .map(|c| encoded(&c.as_os_str().to_string_lossy()))
        .collect();
    format!("/{}", parts.join("/"))
}

fn encoded(part: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in part.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn parts_of(path: &str) -> Option<Vec<String>> {
    let mut parts: Vec<String> = Vec::new();
    for part in path.split('/') {
        let part = decoded(part)?;
        match part.as_str() {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p if p.starts_with('.') || p.contains(['/', '\\', ':', '\0']) => return None,
            _ => parts.push(part),
        }
    }
    Some(parts)
}

fn kind_of(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json",
        "xml" => "application/xml",
        "txt" | "md" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "glb" => "model/gltf-binary",
        "gltf" => "model/gltf+json",
        _ => "application/octet-stream",
    }
}

pub fn place_for_script(page: &str, whole: bool) -> Option<usize> {
    static HEAD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)<head(?:\s[^>]*)?>").expect("a valid pattern"));
    static HTML: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)<html(?:\s[^>]*)?>").expect("a valid pattern"));
    static DOCTYPE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^\s*<!doctype[^>]*>").expect("a valid pattern"));
    let marks: &[&LazyLock<Regex>] = if whole {
        &[&HEAD, &HTML, &DOCTYPE]
    } else {
        &[&HEAD]
    };
    marks.iter().find_map(|r| r.find(page)).map(|m| m.end())
}

fn with_live(page: &str) -> String {
    let at = place_for_script(page, true).unwrap_or(0);
    format!(
        "{}<script src=\"{OWN}live.js\"></script>{}",
        &page[..at],
        &page[at..]
    )
}

pub fn needs_a_build(page: &str) -> bool {
    static SOURCE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)<script[^>]+src\s*=\s*["'][^"']+\.(?:tsx?|jsx|vue|svelte)["']"#)
            .expect("a valid pattern")
    });
    SOURCE.is_match(page)
}

async fn watch(site: Arc<Site>) {
    loop {
        tokio::select! {
            () = site.stop.cancelled() => return,
            () = tokio::time::sleep(LOOK_EVERY) => {}
        }
        if site.listeners.load(Ordering::Relaxed) == 0 {
            continue;
        }
        let known = held(&site.served).clone();
        let drafts: Vec<PathBuf> = held(&site.drafts).keys().cloned().collect();
        let found = tokio::task::spawn_blocking(move || {
            known
                .into_iter()
                .filter(|(p, _)| !drafts.contains(p))
                .filter_map(|(p, was)| {
                    let now = stamp(&p);
                    (now != was).then_some((p, now))
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        if found.is_empty() {
            continue;
        }
        let only_styles = found.iter().all(|(p, _)| Change::of(p) == Change::Style);
        held(&site.served).extend(found);
        tokio::time::sleep(Duration::from_millis(40)).await;
        let _ = site.changed.send(if only_styles {
            Change::Style
        } else {
            Change::Page
        });
    }
}

async fn serve(site: Arc<Site>, listener: TcpListener) {
    loop {
        let stream = tokio::select! {
            () = site.stop.cancelled() => return,
            got = listener.accept() => match got {
                Ok((stream, _)) => stream,
                Err(e) => {
                    log::warn!("preview: {e}");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            },
        };
        let site = site.clone();
        tauri::async_runtime::spawn(async move {
            let stop = site.stop.clone();
            tokio::select! {
                () = stop.cancelled() => {}
                done = answer(&site, stream) => {
                    if let Err(e) = done {
                        log::debug!("preview: {e}");
                    }
                }
            }
        });
    }
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
}

async fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut raw = Vec::new();
    let mut buf = [0_u8; 4096];
    let end = loop {
        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        let n = stream.read(&mut buf).await?;
        if n == 0 || raw.len() + n > HEAD_LIMIT {
            return Ok(None);
        }
        raw.extend_from_slice(&buf[..n]);
    };
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (
        first.next().unwrap_or_default(),
        first.next().unwrap_or_default(),
    );
    let path = target.split(['?', '#']).next().unwrap_or_default();
    Ok(Some(Request {
        method: method.to_string(),
        path: path.to_string(),
        headers: lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
            .collect(),
    }))
}

impl Request {
    fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", String::as_str)
    }

    fn allowed(&self, port: u16) -> bool {
        let host = self.header("host");
        let ours = host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}");
        let opens_a_page = matches!(self.header("sec-fetch-dest"), "iframe" | "document");
        let from_elsewhere = matches!(self.header("sec-fetch-site"), "cross-site" | "same-site");
        ours && (!from_elsewhere || opens_a_page)
    }

    fn page(&self) -> Option<&str> {
        let rest = self.header("referer").split_once("://")?.1;
        let path = &rest[rest.find('/')?..];
        path.split(['?', '#']).next()
    }

    fn range(&self, size: u64) -> Option<(u64, u64)> {
        let (from, to) = self
            .header("range")
            .strip_prefix("bytes=")?
            .split_once('-')?;
        let last = size.checked_sub(1)?;
        let (from, to) = match (from.parse::<u64>(), to.parse::<u64>()) {
            (Ok(a), Ok(b)) => (a, b.min(last)),
            (Ok(a), Err(_)) => (a, last),
            (Err(_), Ok(n)) => (size.saturating_sub(n), last),
            _ => return None,
        };
        (from <= to).then_some((from, to))
    }
}

fn head(status: &str, kind: &str, length: u64, more: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\
         Referrer-Policy: same-origin\r\nAccept-Ranges: bytes\r\n{more}Connection: close\r\n\r\n"
    )
}

async fn reply(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    body: &[u8],
    with_body: bool,
) -> std::io::Result<()> {
    stream
        .write_all(head(status, kind, body.len() as u64, "").as_bytes())
        .await?;
    if with_body {
        stream.write_all(body).await?;
    }
    stream.shutdown().await
}

async fn answer(site: &Site, mut stream: TcpStream) -> std::io::Result<()> {
    let Ok(Some(req)) = tokio::time::timeout(HEAD_TIME, read_request(&mut stream))
        .await
        .unwrap_or(Ok(None))
    else {
        return Ok(());
    };
    let plain = "text/plain; charset=utf-8";
    let full = req.method == "GET";
    if !full && req.method != "HEAD" {
        let text = b"The preview only serves files.";
        return reply(&mut stream, "405 Method Not Allowed", plain, text, true).await;
    }
    if !req.allowed(site.port) {
        return reply(
            &mut stream,
            "403 Forbidden",
            plain,
            b"Not for other sites.",
            full,
        )
        .await;
    }
    match req.path.strip_prefix(OWN) {
        Some("live.js") => {
            let kind = "text/javascript; charset=utf-8";
            return reply(&mut stream, "200 OK", kind, LIVE_JS.as_bytes(), full).await;
        }
        Some("live") => return follow(site, stream).await,
        Some(_) => return reply(&mut stream, "404 Not Found", plain, b"", full).await,
        None => {}
    }
    let found = site.find(&req.path, req.page());
    let path = match found {
        Some(Found::File(path)) => path,
        Some(Found::Folder) => {
            let more = format!("Location: {}/\r\n", req.path);
            let head = head("302 Found", plain, 0, &more);
            stream.write_all(head.as_bytes()).await?;
            return stream.shutdown().await;
        }
        None => {
            if let Some(parts) = parts_of(&req.path) {
                let missing = site.root.join(parts.iter().collect::<PathBuf>());
                held(&site.served).entry(missing).or_insert(None);
            }
            let page = with_live(&not_found(&req.path));
            let kind = "text/html; charset=utf-8";
            return reply(&mut stream, "404 Not Found", kind, page.as_bytes(), full).await;
        }
    };
    let kind = kind_of(&path);
    held(&site.served).insert(path.clone(), stamp(&path));
    let draft = held(&site.drafts).get(&path).cloned();
    let size = tokio::fs::metadata(&path).await?.len();
    if draft.is_some() || (kind.starts_with("text/html") && size <= MAX_PAGE) {
        let text = match draft {
            Some(text) => text,
            None => String::from_utf8_lossy(&tokio::fs::read(&path).await?).into_owned(),
        };
        let text = if kind.starts_with("text/html") {
            with_live(&text)
        } else {
            text
        };
        return reply(&mut stream, "200 OK", kind, text.as_bytes(), full).await;
    }
    let mut file = tokio::fs::File::open(&path).await?;
    let (status, from, length, more) = match req.range(size) {
        Some((a, b)) => (
            "206 Partial Content",
            a,
            b - a + 1,
            format!("Content-Range: bytes {a}-{b}/{size}\r\n"),
        ),
        None => ("200 OK", 0, size, String::new()),
    };
    stream
        .write_all(head(status, kind, length, &more).as_bytes())
        .await?;
    if full {
        file.seek(SeekFrom::Start(from)).await?;
        tokio::io::copy(&mut file.take(length), &mut stream).await?;
    }
    stream.shutdown().await
}

fn not_found(path: &str) -> String {
    let name = decoded(path).unwrap_or_else(|| path.to_string());
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        "<!doctype html><title>Not found</title>\
         <body style=\"background:#fff;color:#333;font:15px system-ui;display:grid;place-content:center;height:90vh;text-align:center\">\
         <p>There is no <code>{name}</code> in this folder.</p>"
    )
}

struct Listening<'a>(&'a AtomicUsize);

impl Drop for Listening<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

async fn follow(site: &Site, mut stream: TcpStream) -> std::io::Result<()> {
    let mut changes = site.changed.subscribe();
    site.listeners.fetch_add(1, Ordering::Relaxed);
    let _listening = Listening(&site.listeners);
    stream
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
              Cross-Origin-Resource-Policy: same-origin\r\nConnection: close\r\n\r\nretry: 600\n\n",
        )
        .await?;
    loop {
        let text = match tokio::time::timeout(BEAT, changes.recv()).await {
            Ok(Ok(Change::Style)) => "event: style\ndata: 1\n\n",
            Ok(Ok(Change::Page) | Err(broadcast::error::RecvError::Lagged(_))) => {
                "event: page\ndata: 1\n\n"
            }
            Ok(Err(broadcast::error::RecvError::Closed)) => return Ok(()),
            Err(_) => ": still here\n\n",
        };
        stream.write_all(text.as_bytes()).await?;
        stream.flush().await?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("zown-page-{}", crate::util::new_id()));
            std::fs::create_dir_all(&p).unwrap();
            Self(dunce::canonicalize(&p).unwrap())
        }
        fn put(&self, name: &str, text: &str) -> PathBuf {
            let p = self.0.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
            p
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn get(port: u16, path: &str, headers: &[(&str, &str)]) -> (u16, String, String) {
        let mut req = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
            .get(format!("http://127.0.0.1:{port}{path}"));
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let r = req.send().await.unwrap();
        let kind = r.headers()["content-type"].to_str().unwrap().to_string();
        (r.status().as_u16(), kind, r.text().await.unwrap())
    }

    #[tokio::test]
    async fn serves_a_page_with_everything_it_loads() {
        let d = Dir::new();
        let page = d.put(
            "site/index.html",
            "<!doctype html><html><head><title>x</title>",
        );
        d.put("site/css/look.css", "body{}");
        d.put("site/app.js", "let a");
        d.put("site/my page.html", "hi");
        let previews = Previews::default();
        let o = previews.open(&page, Some(&d.0)).await.unwrap();
        assert_eq!(
            (o.root.as_path(), o.page.as_str()),
            (d.0.as_path(), "/site/index.html")
        );
        let (code, kind, text) = get(o.port, &o.page, &[]).await;
        assert_eq!((code, kind.as_str()), (200, "text/html; charset=utf-8"));
        assert!(text.starts_with("<!doctype html><html><head><script src=\"/__zown/live.js\">"));
        let (_, kind, _) = get(o.port, "/site/css/look.css?v=2", &[]).await;
        assert_eq!(kind, "text/css; charset=utf-8");
        let from = format!("http://127.0.0.1:{}/site/index.html", o.port);
        let (code, _, text) = get(o.port, "/app.js", &[("referer", &from)]).await;
        assert_eq!((code, text.as_str()), (200, "let a"));
        assert_eq!(get(o.port, "/app.js", &[]).await.0, 404);
        assert_eq!(get(o.port, "/site", &[]).await.0, 302);
        assert_eq!(get(o.port, "/site/my%20page", &[]).await.0, 200);
        let (code, _, part) = get(o.port, "/site/app.js", &[("range", "bytes=1-2")]).await;
        assert_eq!((code, part.as_str()), (206, "et"));
        previews.close(o.port);
    }

    #[tokio::test]
    async fn keeps_to_its_folder_and_to_this_app() {
        let d = Dir::new();
        d.put("secret.txt", "no");
        let page = d.put("www/index.html", "hi");
        d.put("www/.env", "KEY=1");
        d.put("www/.git/config", "x");
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.0.join("secret.txt"), d.0.join("www/way-out.txt")).unwrap();
        let previews = Previews::default();
        let o = previews.open(&page, None).await.unwrap();
        for path in [
            "/.env",
            "/%2eenv",
            "/.git/config",
            "/../secret.txt",
            "/%2e%2e/secret.txt",
            "/..%2fsecret.txt",
            "/way-out.txt",
        ] {
            assert_eq!(get(o.port, path, &[]).await.0, 404, "{path}");
        }
        assert_eq!(get(o.port, "/", &[("host", "evil.example")]).await.0, 403);
        let other = [
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-dest", "script"),
        ];
        assert_eq!(get(o.port, "/", &other).await.0, 403);
        let frame = [
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-dest", "iframe"),
        ];
        assert_eq!(get(o.port, "/", &frame).await.0, 200);
        previews.close(o.port);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(TcpStream::connect(("127.0.0.1", o.port)).await.is_err());
    }

    #[tokio::test]
    async fn tells_the_page_about_saved_and_typed_changes() {
        let d = Dir::new();
        let page = d.put("index.html", "one");
        let css = d.put("a.css", "a{}");
        let previews = Previews::default();
        let o = previews.open(&page, None).await.unwrap();
        get(o.port, "/", &[]).await;
        get(o.port, "/a.css", &[]).await;
        let mut live = reqwest::get(format!("http://127.0.0.1:{}/__zown/live", o.port))
            .await
            .unwrap();
        live.chunk().await.unwrap();
        let mut next = async || {
            let got = tokio::time::timeout(Duration::from_secs(3), live.chunk()).await;
            String::from_utf8(got.unwrap().unwrap().unwrap().to_vec()).unwrap()
        };
        std::fs::write(&css, "a{color:red}").unwrap();
        assert!(next().await.starts_with("event: style"));
        previews.typed(&page, Some("two".into()));
        assert!(next().await.starts_with("event: page"));
        assert!(get(o.port, "/", &[]).await.2.ends_with("two"));
        std::fs::write(&page, "two").unwrap();
        previews.typed(&page, None);
        std::fs::write(&css, "a{color:blue}").unwrap();
        assert!(next().await.starts_with("event: style"));
        previews.close(o.port);
    }

    #[test]
    fn never_serves_a_whole_home_folder() {
        assert!(too_wide(Path::new("/")));
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap();
        assert!(too_wide(&dunce::canonicalize(home).unwrap()));
    }

    #[test]
    fn notices_pages_that_need_a_build() {
        assert!(needs_a_build(
            r#"<script type="module" src="/src/main.tsx"></script>"#
        ));
        assert!(!needs_a_build(r#"<script src="app.js"></script>"#));
    }

    #[test]
    fn adds_its_script_without_changing_how_the_page_is_read() {
        let tag = "<script src=\"/__zown/live.js\"></script>";
        assert_eq!(
            with_live("<!DOCTYPE html>\n<p>hi"),
            format!("<!DOCTYPE html>{tag}\n<p>hi")
        );
        assert_eq!(with_live("<header>x"), format!("{tag}<header>x"));
    }
}
