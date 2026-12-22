use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::{Client, StatusCode, header};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult, ErrorKind};

const STALL: Duration = Duration::from_secs(45);
const TRIES: u32 = 6;

#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub url: String,
    pub to: PathBuf,
    pub size: u64,
    pub sha256: Option<String>,
}

pub fn partial(to: &Path) -> PathBuf {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    to.with_file_name(name)
}

pub fn stopped() -> AppError {
    AppError::new(ErrorKind::Cancelled, "Stopped")
}

pub async fn fetch(
    http: &Client,
    want: &Wanted,
    cancel: &CancellationToken,
    progress: &mut (dyn FnMut(u64) + Send),
) -> AppResult<()> {
    let have = tokio::fs::metadata(&want.to).await.ok().map(|m| m.len());
    if have.is_some_and(|n| n == want.size && n > 0) {
        progress(want.size);
        return Ok(());
    }
    if let Some(dir) = want.to.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let part = partial(&want.to);
    let mut tries = 0;
    loop {
        let before = tokio::fs::metadata(&part).await.map_or(0, |m| m.len());
        match attempt(http, want, &part, cancel, progress).await {
            Ok(()) => break,
            Err(e) if cancel.is_cancelled() => return Err(e),
            Err(e) if e.kind != crate::error::ErrorKind::Network => return Err(e),
            Err(e) => {
                let after = tokio::fs::metadata(&part).await.map_or(0, |m| m.len());
                tries = if after > before { 0 } else { tries + 1 };
                if tries >= TRIES {
                    return Err(e);
                }
                log::info!("download interrupted, going on: {}", e.message);
                tokio::select! {
                    () = cancel.cancelled() => return Err(stopped()),
                    () = tokio::time::sleep(Duration::from_secs(1 << tries.min(4))) => {}
                }
            }
        }
    }
    tokio::fs::rename(&part, &want.to).await?;
    Ok(())
}

async fn attempt(
    http: &Client,
    want: &Wanted,
    part: &Path,
    cancel: &CancellationToken,
    progress: &mut (dyn FnMut(u64) + Send),
) -> AppResult<()> {
    let failed =
        |e: reqwest::Error| AppError::network(format!("The download stopped: {}", e.without_url()));
    let mut hash = Sha256::new();
    let mut got = tokio::fs::metadata(part).await.map_or(0, |m| m.len());
    if want.size > 0 && got > want.size {
        tokio::fs::remove_file(part).await?;
        got = 0;
    }
    let complete = want.size > 0 && got == want.size;
    let mut reply = None;
    if !complete {
        let mut ask = http.get(&want.url);
        if got > 0 {
            ask = ask.header(header::RANGE, format!("bytes={got}-"));
        }
        let r = tokio::select! {
            () = cancel.cancelled() => return Err(stopped()),
            r = ask.send() => r.map_err(failed)?,
        };
        match r.status() {
            StatusCode::PARTIAL_CONTENT => {}
            s if s.is_success() => got = 0,
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(AppError::denied(
                    "This file needs an account on the site it comes from, so it can't be downloaded here.",
                ));
            }
            StatusCode::NOT_FOUND => {
                return Err(AppError::not_found("This file isn't online anymore."));
            }
            s => {
                return Err(AppError::network(format!(
                    "The download server answered with {s}."
                )));
            }
        }
        reply = Some(r);
    }
    if got > 0 {
        let mut old = tokio::fs::File::open(part).await?;
        let mut buf = vec![0; 1 << 20];
        let mut left = got;
        while left > 0 {
            if cancel.is_cancelled() {
                return Err(stopped());
            }
            let n = old.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            left = left.saturating_sub(n as u64);
        }
    }
    if let Some(reply) = reply {
        let file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(got > 0)
            .truncate(got == 0)
            .open(part)
            .await?;
        let mut out = tokio::io::BufWriter::with_capacity(1 << 20, file);
        let mut body = reply.bytes_stream();
        progress(got);
        let read = loop {
            let next = tokio::select! {
                () = cancel.cancelled() => break Err(stopped()),
                n = tokio::time::timeout(STALL, body.next()) => n,
            };
            match next {
                Err(_) => break Err(AppError::network("The download stalled.")),
                Ok(None) => break Ok(()),
                Ok(Some(Err(e))) => break Err(failed(e)),
                Ok(Some(Ok(chunk))) => {
                    hash.update(&chunk);
                    out.write_all(&chunk).await?;
                    got += chunk.len() as u64;
                    progress(got);
                }
            }
        };
        out.flush().await?;
        read?;
    }
    if want.size > 0 && got < want.size {
        return Err(AppError::network("The download ended too early."));
    }
    if let Some(sum) = want.sha256.as_deref() {
        let have: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if !have.eq_ignore_ascii_case(sum) {
            tokio::fs::remove_file(part).await?;
            return Err(AppError::denied(
                "The file arrived damaged: its checksum doesn't match. Try again.",
            ));
        }
    }
    progress(got);
    Ok(())
}

pub struct Speed {
    since: Instant,
    from: u64,
    now: f64,
}

impl Speed {
    pub fn new() -> Self {
        Self {
            since: Instant::now(),
            from: 0,
            now: 0.0,
        }
    }

    pub fn at(&mut self, done: u64) -> u64 {
        let secs = self.since.elapsed().as_secs_f64();
        if done < self.from {
            self.from = done;
            self.since = Instant::now();
        } else if secs >= 1.0 {
            let fresh = (done - self.from) as f64 / secs;
            self.now = if self.now == 0.0 {
                fresh
            } else {
                self.now * 0.6 + fresh * 0.4
            };
            self.from = done;
            self.since = Instant::now();
        }
        self.now as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;

    async fn flaky(body: Vec<u8>) -> (String, Arc<AtomicUsize>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/m.gguf", l.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let n = count.fetch_add(1, Ordering::SeqCst);
                let mut buf = vec![0; 4096];
                let got = s.read(&mut buf).await.unwrap();
                let ask = String::from_utf8_lossy(&buf[..got]).to_ascii_lowercase();
                let from: usize = ask
                    .split("range: bytes=")
                    .nth(1)
                    .and_then(|r| r.split('-').next()?.parse().ok())
                    .unwrap_or(0);
                let rest = &body[from..];
                let status = if from > 0 {
                    "206 Partial Content"
                } else {
                    "200 OK"
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    rest.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let part = if n == 0 {
                    &rest[..rest.len() / 2]
                } else {
                    rest
                };
                let _ = s.write_all(part).await;
                let _ = s.shutdown().await;
            }
        });
        (url, asked)
    }

    fn sum(body: &[u8]) -> String {
        Sha256::digest(body)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[tokio::test]
    async fn goes_on_after_a_cut_and_checks_the_result() {
        let body: Vec<u8> = (0..200_000_u32).map(|n| (n % 251) as u8).collect();
        let (url, asked) = flaky(body.clone()).await;
        let dir = std::env::temp_dir().join(format!("zown-dl-{}", crate::util::new_id()));
        let want = Wanted {
            url,
            to: dir.join("m.gguf"),
            size: body.len() as u64,
            sha256: Some(sum(&body)),
        };
        let mut last = 0;
        fetch(&Client::new(), &want, &CancellationToken::new(), &mut |n| {
            last = n
        })
        .await
        .unwrap();
        assert_eq!(asked.load(Ordering::SeqCst), 2);
        assert_eq!(last, body.len() as u64);
        assert_eq!(std::fs::read(&want.to).unwrap(), body);

        let wrong = Wanted {
            to: dir.join("w.gguf"),
            sha256: Some("00".repeat(32)),
            ..want
        };
        let e = fetch(
            &Client::new(),
            &wrong,
            &CancellationToken::new(),
            &mut |_| {},
        )
        .await
        .unwrap_err();
        assert!(e.message.contains("checksum"), "{}", e.message);
        assert!(!wrong.to.exists() && !partial(&wrong.to).exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
