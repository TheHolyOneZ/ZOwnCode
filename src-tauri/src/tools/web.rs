use std::net::IpAddr;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{Outcome, spec, str_arg};
use crate::domain::ToolMeta;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::providers::ToolSpec;

const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_TEXT: usize = 40_000;

pub fn spec_def() -> ToolSpec {
    spec(
        "web_fetch",
        "Fetch a public web page or file over http(s) and return it as readable text. Use for documentation, \
         changelogs, issues and API references. Each new domain needs the user's approval.",
        json!({"type": "object", "required": ["url"], "properties": {
            "url": {"type": "string", "description": "Full http(s) URL."}
        }}),
    )
}

#[derive(Debug, Clone)]
pub struct FetchPlan {
    pub url: String,
    pub host: String,
}

impl FetchPlan {
    pub fn meta(&self) -> ToolMeta {
        ToolMeta::Fetch {
            url: self.url.clone(),
            title: None,
            status: None,
        }
    }
}

fn private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.octets()[0] == 0
                || (v.octets()[0] == 100 && (64..128).contains(&v.octets()[1]))
        }
        IpAddr::V6(v) if v.to_ipv4_mapped().is_some() => {
            v.to_ipv4_mapped().is_some_and(|v| private_ip(v.into()))
        }
        IpAddr::V6(v) => {
            v.is_loopback()
                || v.is_unspecified()
                || (v.segments()[0] & 0xfe00) == 0xfc00
                || (v.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

pub fn is_private(url: &url::Url) -> bool {
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_end_matches('.')
        .to_lowercase();
    host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(private_ip)
}

pub fn plan(input: &Value) -> AppResult<FetchPlan> {
    let raw = str_arg(input, "url").ok_or_else(|| AppError::invalid("url is required."))?;
    let url = url::Url::parse(raw.trim())
        .map_err(|_| AppError::invalid(format!("{raw} isn't a valid URL.")))?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(AppError::invalid(
            "Only http and https URLs can be fetched.",
        ));
    }
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_end_matches('.')
        .to_lowercase();
    if is_private(&url) {
        return Err(AppError::denied(
            "Local and private network addresses can't be fetched.",
        ));
    }
    Ok(FetchPlan {
        url: url.to_string(),
        host,
    })
}

struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let found: Vec<std::net::SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|a| !private_ip(a.ip()))
                .collect();
            if found.is_empty() {
                return Err("this name leads to a private address".into());
            }
            Ok(Box::new(found.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

fn client() -> AppResult<&'static reqwest::Client> {
    static HTTP: std::sync::LazyLock<Option<reqwest::Client>> = std::sync::LazyLock::new(|| {
        let redirects = reqwest::redirect::Policy::custom(|next| {
            if next.previous().len() > 8 {
                next.error("too many redirects")
            } else if is_private(next.url()) {
                next.error("the page redirected to a private address")
            } else {
                next.follow()
            }
        });
        reqwest::Client::builder()
            .user_agent(concat!("ZOwnCode/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(15))
            .dns_resolver(std::sync::Arc::new(PublicOnly))
            .redirect(redirects)
            .build()
            .map_err(|e| log::error!("no client for web pages: {e}"))
            .ok()
    });
    HTTP.as_ref()
        .ok_or_else(|| AppError::internal("Web pages can't be fetched on this computer."))
}

pub fn why(e: &reqwest::Error) -> String {
    let mut last: &dyn std::error::Error = e;
    while let Some(next) = last.source() {
        last = next;
    }
    last.to_string()
}

pub async fn run(plan: &FetchPlan, cancel: &CancellationToken) -> AppResult<Outcome> {
    let req = client()?
        .get(&plan.url)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,text/plain,application/json;q=0.9,*/*;q=0.5",
        )
        .timeout(std::time::Duration::from_secs(25))
        .send();
    let mut res = tokio::select! {
        r = req => r.map_err(|e| AppError::network(format!("Couldn't fetch {}: {}", plan.url, why(&e))))?,
        _ = cancel.cancelled() => return Err(AppError::new(ErrorKind::Cancelled, "Stopped")),
    };
    let status = res.status().as_u16();
    let content_type = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if res.content_length().is_some_and(|n| n as usize > MAX_BYTES) {
        return Err(AppError::invalid(
            "That file is too large to fetch (over 5 MB).",
        ));
    }
    let mut bytes: Vec<u8> = Vec::new();
    while bytes.len() < MAX_BYTES {
        let part = tokio::select! {
            b = res.chunk() => b.map_err(|e| AppError::network(format!("Download failed: {}", why(&e))))?,
            _ = cancel.cancelled() => return Err(AppError::new(ErrorKind::Cancelled, "Stopped")),
        };
        let Some(part) = part else { break };
        bytes.extend_from_slice(&part);
    }
    let body = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_BYTES)]).into_owned();
    let (title, mut text) = if content_type.contains("html") || body.trim_start().starts_with('<') {
        html_to_text(&body)
    } else {
        (None, body)
    };
    if text.len() > MAX_TEXT {
        let cut = text.floor_char_boundary(MAX_TEXT);
        text.truncate(cut);
        text.push_str("\n… [page truncated]");
    }
    let header = match &title {
        Some(t) => format!("{t}\n{}\nHTTP {status}\n\n", plan.url),
        None => format!("{}\nHTTP {status}\n\n", plan.url),
    };
    Ok(Outcome {
        output: header + text.trim(),
        meta: Some(ToolMeta::Fetch {
            url: plan.url.clone(),
            title,
            status: Some(status),
        }),
    })
}

pub fn plain(text: &str) -> String {
    use std::sync::LazyLock;
    static TAG: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"</?[a-zA-Z][^>]*>").unwrap());
    decode(&TAG.replace_all(text, "")).trim().to_string()
}

pub fn html_to_text(html: &str) -> (Option<String>, String) {
    use std::sync::LazyLock;
    static TITLE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?is)<title[^>]*>(.*?)</title>").unwrap());
    fn tag_blocks(tags: &[&str]) -> Vec<regex::Regex> {
        tags.iter()
            .map(|t| regex::Regex::new(&format!(r"(?is)<{t}\b.*?</{t}\s*>")).unwrap())
            .collect()
    }
    static DROP: LazyLock<Vec<regex::Regex>> = LazyLock::new(|| {
        let mut v = tag_blocks(&[
            "script", "style", "noscript", "svg", "template", "iframe", "head",
        ]);
        v.push(regex::Regex::new(r"(?s)<!--.*?-->").unwrap());
        v
    });
    static CHROME: LazyLock<Vec<regex::Regex>> =
        LazyLock::new(|| tag_blocks(&["nav", "footer", "aside"]));
    static MAIN: LazyLock<Vec<regex::Regex>> = LazyLock::new(|| {
        ["main", "article"]
            .iter()
            .map(|t| regex::Regex::new(&format!(r"(?is)<{t}\b[^>]*>(.*)</{t}\s*>")).unwrap())
            .collect()
    });
    static HEADING: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)<h([1-6])\b[^>]*>").unwrap());
    static LI: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)<li\b[^>]*>").unwrap());
    static PRE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)</?pre\b[^>]*>").unwrap());
    static BLOCK: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)<br\s*/?>|</(p|div|section|li|h[1-6]|tr|table|ul|ol|blockquote|dd|dt)\s*>",
        )
        .unwrap()
    });
    static TAG: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?s)<[^>]+>").unwrap());
    static BLANKS: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\n[ \t]*\n(?:[ \t]*\n)+").unwrap());
    static SPACES: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"[ \t]{2,}").unwrap());

    let title = TITLE
        .captures(html)
        .map(|c| decode(c[1].trim()))
        .filter(|t| !t.is_empty());
    let mut cleaned = html.to_string();
    for re in DROP.iter() {
        cleaned = re.replace_all(&cleaned, "").into_owned();
    }
    let body = match MAIN.iter().find_map(|re| re.captures(&cleaned)) {
        Some(c) => c[1].to_string(),
        None => {
            let mut b = cleaned.clone();
            for re in CHROME.iter() {
                b = re.replace_all(&b, "").into_owned();
            }
            b
        }
    };
    let s = HEADING.replace_all(&body, |c: &regex::Captures| {
        format!("\n\n{} ", "#".repeat(c[1].parse().unwrap_or(2)))
    });
    let s = LI.replace_all(&s, "\n- ");
    let s = PRE.replace_all(&s, "\n```\n");
    let s = BLOCK.replace_all(&s, "\n");
    let s = TAG.replace_all(&s, "");
    let s = decode(&s);
    let s = SPACES.replace_all(&s, " ");
    let s = BLANKS.replace_all(&s, "\n\n");
    (title, s.trim().to_string())
}

fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(end) = tail[..tail.len().min(12)].find(';') else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let ent = &tail[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_local_addresses() {
        for bad in [
            "http://localhost:11434/api",
            "http://127.0.0.1/",
            "http://192.168.1.4",
            "http://[::1]/",
            "file:///etc/passwd",
            "http://printer.local/",
            "http://10.0.0.8:1430/state",
        ] {
            assert!(plan(&json!({"url": bad})).is_err(), "{bad}");
        }
        let p = plan(&json!({"url": "https://Docs.rs/serde/latest/serde/"})).unwrap();
        assert_eq!(p.host, "docs.rs");
    }

    #[test]
    fn html_becomes_readable_text() {
        let html = r#"<html><head><title>Serde &amp; you</title><style>x{}</style></head><body>
            <nav>menu</nav><main><h1>Intro</h1><p>Hello&nbsp;<b>world</b> &#8212; ok</p>
            <ul><li>one</li><li>two</li></ul><pre>let x = 1;</pre><script>evil()</script></main></body></html>"#;
        let (title, text) = html_to_text(html);
        assert_eq!(title.as_deref(), Some("Serde & you"));
        assert!(text.contains("# Intro"));
        assert!(text.contains("Hello world — ok"));
        assert!(text.contains("- one") && text.contains("- two"));
        assert!(text.contains("let x = 1;"));
        assert!(!text.contains("evil") && !text.contains("menu"));
    }
}
