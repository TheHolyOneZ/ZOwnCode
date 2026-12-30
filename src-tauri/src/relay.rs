use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::preview::{LIVE_JS, OWN, place_for_script};

const HEAD_LIMIT: usize = 64 * 1024;
const HEAD_TIME: Duration = Duration::from_secs(20);
const LOOKS_FOR_HEAD: usize = 64 * 1024;
const FIRST_PORT: u16 = 42_000;
const PORTS: u16 = 6_000;

struct Relay {
    host: String,
    target: u16,
    port: u16,
    users: AtomicUsize,
    stop: CancellationToken,
}

#[derive(Default)]
pub struct Relays(Mutex<HashMap<u16, Arc<Relay>>>);

pub static RELAYS: LazyLock<Relays> = LazyLock::new(Relays::default);

pub struct Visit {
    pub port: u16,
    pub origin: String,
    pub base: String,
    pub page: String,
}

impl Relay {
    fn origin(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }

    fn base(&self) -> String {
        format!("http://{}:{}", self.host, self.target)
    }
}

async fn listener_for(target: u16) -> std::io::Result<TcpListener> {
    let usual = FIRST_PORT + target % PORTS;
    match TcpListener::bind(("127.0.0.1", usual)).await {
        Ok(l) => Ok(l),
        Err(_) => TcpListener::bind(("127.0.0.1", 0)).await,
    }
}

impl Relays {
    fn all(&self) -> std::sync::MutexGuard<'_, HashMap<u16, Arc<Relay>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub async fn visit(&self, address: &str) -> AppResult<Visit> {
        let wrong = || AppError::invalid("Only pages on this computer can be shown here.");
        let url = url::Url::parse(address).map_err(|_| wrong())?;
        let host = url.host_str().unwrap_or_default().to_string();
        if url.scheme() != "http" || !matches!(host.as_str(), "localhost" | "127.0.0.1") {
            return Err(wrong());
        }
        let target = url.port_or_known_default().unwrap_or(80);
        let page = match url.query() {
            Some(q) => format!("{}?{q}", url.path()),
            None => url.path().to_string(),
        };
        let page = url
            .fragment()
            .map_or(page.clone(), |f| format!("{page}#{f}"));
        let shown = |r: &Relay| Visit {
            port: r.port,
            origin: r.origin(),
            base: r.base(),
            page: page.clone(),
        };
        if self.all().contains_key(&target) {
            return Err(AppError::invalid(
                "This address is already the preview itself.",
            ));
        }
        let known = |all: &HashMap<u16, Arc<Relay>>| {
            all.values()
                .find(|r| r.target == target && r.host == host)
                .cloned()
        };
        if let Some(relay) = known(&self.all()) {
            relay.users.fetch_add(1, Ordering::Relaxed);
            return Ok(shown(&relay));
        }
        let listener = listener_for(target).await?;
        let relay = Arc::new(Relay {
            host,
            target,
            port: listener.local_addr()?.port(),
            users: AtomicUsize::new(1),
            stop: CancellationToken::new(),
        });
        self.all().insert(relay.port, relay.clone());
        let visit = shown(&relay);
        tauri::async_runtime::spawn(serve(relay, listener));
        Ok(visit)
    }

    pub fn owns(&self, port: u16) -> bool {
        self.all().contains_key(&port)
    }

    pub fn close(&self, port: u16) {
        let mut all = self.all();
        let Some(relay) = all.get(&port) else { return };
        if relay.users.fetch_sub(1, Ordering::Relaxed) <= 1 {
            relay.stop.cancel();
            all.remove(&port);
        }
    }
}

async fn serve(relay: Arc<Relay>, listener: TcpListener) {
    loop {
        let stream = tokio::select! {
            () = relay.stop.cancelled() => return,
            got = listener.accept() => match got {
                Ok((stream, _)) => stream,
                Err(e) => {
                    log::warn!("relay: {e}");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            },
        };
        let relay = relay.clone();
        tauri::async_runtime::spawn(async move {
            let stop = relay.stop.clone();
            tokio::select! {
                () = stop.cancelled() => {}
                done = pass(&relay, stream) => {
                    if let Err(e) = done {
                        log::debug!("relay: {e}");
                    }
                }
            }
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Head {
    first: String,
    fields: Vec<(String, String)>,
}

impl Head {
    fn read(raw: &[u8]) -> Self {
        let text = String::from_utf8_lossy(raw);
        let mut lines = text.split("\r\n");
        Self {
            first: lines.next().unwrap_or_default().to_string(),
            fields: lines
                .filter_map(|l| l.split_once(':'))
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .collect(),
        }
    }

    fn get(&self, name: &str) -> &str {
        self.fields
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map_or("", |(_, v)| v.as_str())
    }

    fn drop(&mut self, name: &str) {
        self.fields.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
    }

    fn set(&mut self, name: &str, value: impl Into<String>) {
        self.drop(name);
        self.fields.push((name.to_string(), value.into()));
    }

    fn change(&mut self, name: &str, with: impl Fn(&str) -> String) {
        for (k, v) in &mut self.fields {
            if k.eq_ignore_ascii_case(name) {
                *v = with(v);
            }
        }
    }

    fn upgrades(&self) -> bool {
        !self.get("upgrade").is_empty()
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = format!("{}\r\n", self.first);
        for (k, v) in &self.fields {
            out.push_str(k);
            out.push_str(": ");
            out.push_str(v);
            out.push_str("\r\n");
        }
        out.push_str("\r\n");
        out.into_bytes()
    }
}

async fn read_head(stream: &mut TcpStream) -> std::io::Result<Option<(Head, Vec<u8>)>> {
    let mut raw = Vec::new();
    let mut buf = [0_u8; 8192];
    loop {
        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = raw.split_off(at + 4);
            return Ok(Some((Head::read(&raw[..at]), rest)));
        }
        let n = stream.read(&mut buf).await?;
        if n == 0 || raw.len() + n > HEAD_LIMIT {
            return Ok(None);
        }
        raw.extend_from_slice(&buf[..n]);
    }
}

fn allowed(relay: &Relay, head: &Head) -> bool {
    let host = head.get("host");
    let ours = [&relay.host, "127.0.0.1", "localhost"]
        .iter()
        .any(|h| host == format!("{h}:{}", relay.port));
    let origin = head.get("origin");
    let same = origin.is_empty() || origin == "null" || origin == relay.origin();
    let page = matches!(head.get("sec-fetch-dest"), "iframe" | "document");
    let elsewhere = matches!(head.get("sec-fetch-site"), "cross-site" | "same-site");
    ours && same && (!elsewhere || page)
}

async fn say(stream: &mut TcpStream, status: &str, kind: &str, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.shutdown().await
}

fn nobody_there(base: &str) -> String {
    format!(
        "<!doctype html>\
         <meta http-equiv=\"refresh\" content=\"2\"><title>Nothing there yet</title>\
         <body style=\"background:#fff;color:#333;font:15px system-ui;display:grid;place-content:center;height:90vh;text-align:center\">\
         <p>Nothing answers at <code>{base}</code> yet.<br>Start the dev server and this page loads by itself.</p>"
    )
}

async fn connect(relay: &Relay) -> std::io::Result<TcpStream> {
    match TcpStream::connect((relay.host.as_str(), relay.target)).await {
        Ok(s) => Ok(s),
        Err(_) => TcpStream::connect(("localhost", relay.target)).await,
    }
}

async fn pass(relay: &Relay, mut client: TcpStream) -> std::io::Result<()> {
    let Ok(Some((mut head, rest))) = tokio::time::timeout(HEAD_TIME, read_head(&mut client))
        .await
        .unwrap_or(Ok(None))
    else {
        return Ok(());
    };
    if !allowed(relay, &head) {
        return say(
            &mut client,
            "403 Forbidden",
            "text/plain",
            "Not for other sites.",
        )
        .await;
    }
    let path = head.first.split(' ').nth(1).unwrap_or_default().to_string();
    if let Some(own) = path.strip_prefix(OWN) {
        return if own.starts_with("live.js") {
            say(&mut client, "200 OK", "text/javascript", LIVE_JS).await
        } else {
            say(&mut client, "404 Not Found", "text/plain", "").await
        };
    }
    let Ok(mut server) = connect(relay).await else {
        let page = nobody_there(&relay.base());
        return say(&mut client, "502 Bad Gateway", "text/html", &page).await;
    };
    let (ours, theirs) = (relay.origin(), relay.base());
    let opens_page = matches!(head.get("sec-fetch-dest"), "iframe" | "document" | "frame");
    let live = head.upgrades();
    head.set("Host", format!("{}:{}", relay.host, relay.target));
    head.change("origin", |v| v.replace(&ours, &theirs));
    head.change("referer", |v| v.replace(&ours, &theirs));
    if !live {
        head.set("Connection", "close");
        if opens_page {
            head.set("Accept-Encoding", "identity");
        }
    }
    server.write_all(&head.bytes()).await?;
    server.write_all(&rest).await?;
    if live {
        tokio::io::copy_bidirectional(&mut client, &mut server).await?;
        return Ok(());
    }
    let (mut from_client, mut to_client) = client.split();
    let (mut from_server, mut to_server) = server.split();
    let sending = async {
        let _ = tokio::io::copy(&mut from_client, &mut to_server).await;
        std::future::pending::<()>().await;
    };
    tokio::select! {
        () = sending => Ok(()),
        done = give_back(relay, &mut from_server, &mut to_client, opens_page) => done,
    }
}

async fn give_back(
    relay: &Relay,
    server: &mut (impl AsyncRead + Unpin),
    client: &mut (impl tokio::io::AsyncWrite + Unpin),
    opens_page: bool,
) -> std::io::Result<()> {
    let mut raw = Vec::new();
    let mut buf = vec![0_u8; 32 * 1024];
    let at = loop {
        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        let n = server.read(&mut buf).await?;
        if n == 0 || raw.len() + n > HEAD_LIMIT * 4 {
            return Ok(());
        }
        raw.extend_from_slice(&buf[..n]);
    };
    let rest = raw.split_off(at + 4);
    let mut head = Head::read(&raw[..at]);
    let (ours, theirs) = (relay.origin(), relay.base());
    head.change("location", |v| v.replace(&theirs, &ours));
    head.change("access-control-allow-origin", |v| v.replace(&theirs, &ours));
    head.set("Connection", "close");
    let html = head
        .get("content-type")
        .to_ascii_lowercase()
        .starts_with("text/html");
    let plain = matches!(head.get("content-encoding"), "" | "identity");
    if !(opens_page && html) {
        client.write_all(&head.bytes()).await?;
        client.write_all(&rest).await?;
        tokio::io::copy(server, client).await?;
        return client.shutdown().await;
    }
    let nonce = open_up(&mut head);
    let Some(tag) = nonce.filter(|_| plain) else {
        client.write_all(&head.bytes()).await?;
        client.write_all(&rest).await?;
        tokio::io::copy(server, client).await?;
        return client.shutdown().await;
    };
    let mut pieces = head
        .get("transfer-encoding")
        .to_ascii_lowercase()
        .contains("chunked")
        .then(Pieces::default);
    head.drop("transfer-encoding");
    head.drop("content-length");
    head.drop("etag");
    client.write_all(&head.bytes()).await?;
    let mut waiting = Some(Vec::new());
    let mut next = rest;
    loop {
        let (got, over) = match &mut pieces {
            Some(p) => (p.take(&next), p.done),
            None => (std::mem::take(&mut next), false),
        };
        match &mut waiting {
            Some(held) => {
                held.extend_from_slice(&got);
                let last = over || held.len() > LOOKS_FOR_HEAD;
                let place = place_for_script(&String::from_utf8_lossy(held), last);
                if place.is_some() || last {
                    let at = place.unwrap_or(0).min(held.len());
                    client.write_all(&held[..at]).await?;
                    client.write_all(tag.as_bytes()).await?;
                    client.write_all(&held[at..]).await?;
                    waiting = None;
                }
            }
            None => client.write_all(&got).await?,
        }
        if over {
            break;
        }
        let n = server.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        next = buf[..n].to_vec();
    }
    if let Some(held) = waiting {
        let at = place_for_script(&String::from_utf8_lossy(&held), true).unwrap_or(0);
        let at = at.min(held.len());
        client.write_all(&held[..at]).await?;
        client.write_all(tag.as_bytes()).await?;
        client.write_all(&held[at..]).await?;
    }
    client.shutdown().await
}

fn open_up(head: &mut Head) -> Option<String> {
    head.drop("x-frame-options");
    let mut attribute = String::new();
    let mut fits = true;
    head.change("content-security-policy", |v| {
        v.split(';')
            .map(str::trim)
            .filter(|d| !d.is_empty() && !d.to_ascii_lowercase().starts_with("frame-ancestors"))
            .collect::<Vec<_>>()
            .join("; ")
    });
    let policy = head.get("content-security-policy").to_string();
    let scripts = |name: &str| {
        policy.split(';').map(str::trim).find(|d| {
            d.split_whitespace()
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
    };
    let rule = scripts("script-src-elem")
        .or_else(|| scripts("script-src"))
        .or_else(|| scripts("default-src"));
    if let Some(rule) = rule {
        let nonce = rule
            .split_whitespace()
            .find_map(|w| w.strip_prefix("'nonce-")?.strip_suffix('\''));
        match nonce {
            Some(n)
                if n.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+/=_-".contains(c)) =>
            {
                attribute = format!(" nonce=\"{n}\"");
            }
            _ => {
                fits = !rule.contains("'strict-dynamic'")
                    && rule
                        .split_whitespace()
                        .any(|w| matches!(w, "'self'" | "*" | "http:"));
            }
        }
    }
    fits.then(|| format!("<script src=\"{OWN}live.js\" data-still{attribute}></script>"))
}

#[derive(Default)]
struct Pieces {
    held: Vec<u8>,
    left: usize,
    done: bool,
}

impl Pieces {
    fn take(&mut self, more: &[u8]) -> Vec<u8> {
        self.held.extend_from_slice(more);
        let mut out = Vec::new();
        let mut at = 0;
        while !self.done {
            if self.left > 2 {
                let n = (self.left - 2).min(self.held.len() - at);
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&self.held[at..at + n]);
                at += n;
                self.left -= n;
                continue;
            }
            if self.left > 0 {
                let n = self.left.min(self.held.len() - at);
                at += n;
                self.left -= n;
                if self.left > 0 {
                    break;
                }
                continue;
            }
            let Some(end) = self.held[at..].windows(2).position(|w| w == b"\r\n") else {
                break;
            };
            let line = String::from_utf8_lossy(&self.held[at..at + end]).into_owned();
            let size = line.split(';').next().unwrap_or_default().trim();
            at += end + 2;
            match usize::from_str_radix(size, 16) {
                Ok(0) | Err(_) => self.done = true,
                Ok(n) => self.left = n.saturating_add(2),
            }
        }
        self.held.drain(..at);
        out
    }
}
