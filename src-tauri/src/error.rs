use serde::Serialize;

#[derive(Debug, Clone, Serialize, ts_rs::TS, thiserror::Error)]
#[ts(export)]
#[error("{kind}: {message}")]
pub struct AppError {
    pub kind: ErrorKind,
    #[serde(serialize_with = "in_plain_words")]
    pub message: String,
}

fn in_plain_words<S: serde::Serializer>(message: &str, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&explain(message))
}

pub fn explain(message: &str) -> String {
    let answer = message.split_once(' ').and_then(|(code, detail)| {
        let status = code.parse::<u16>().ok().filter(|_| code.len() == 3)?;
        (400..600).contains(&status).then_some((status, detail))
    });
    let Some((status, detail)) = answer else {
        return message.to_string();
    };
    let lead = match status {
        401 => "The API key was turned down. Check it in Settings, then Providers.",
        402 => "This account has no credit left.",
        403 => "The provider doesn't allow this with your key.",
        404 => "The provider doesn't know this model or address.",
        408 | 504 => "The provider took too long to answer.",
        413 => "The message is too large for this provider.",
        429 => "Rate limit reached. Try again shortly.",
        503 | 529 => "The provider is overloaded. Try again shortly.",
        500..600 => "The provider has a problem at the moment.",
        _ => "The provider refused the request.",
    };
    format!("{lead}\n{status} {}", detail.trim())
        .trim_end()
        .to_string()
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Serialize, ts_rs::TS, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    NotFound,
    Invalid,
    Denied,
    Auth,
    Limit,
    Provider,
    Network,
    Io,
    Db,
    Cancelled,
    Internal,
}

impl std::fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned));
        f.write_str(s.as_deref().unwrap_or("internal"))
    }
}

#[allow(dead_code)]
impl AppError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn not_found(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::NotFound, m)
    }
    pub fn invalid(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::Invalid, m)
    }
    pub fn denied(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::Denied, m)
    }
    pub fn provider(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::Provider, m)
    }
    pub fn refused(m: impl Into<String>) -> Self {
        let message = m.into();
        let kind = if crate::agent::failover::says_limit(&message) {
            ErrorKind::Limit
        } else {
            ErrorKind::Provider
        };
        Self::new(kind, message)
    }
    pub fn network(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::Network, m)
    }

    pub fn internal(m: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, m)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::new(ErrorKind::Io, e.to_string())
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        Self::internal(format!("{e:#}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::invalid(e.to_string())
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        Self::internal(e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_answers_are_explained_once() {
        let shown = explain("401 invalid x-api-key");
        assert_eq!(
            shown,
            "The API key was turned down. Check it in Settings, then Providers.\n401 invalid x-api-key"
        );
        assert_eq!(explain(&shown), shown);
        assert!(explain("500 oops").starts_with("The provider has a problem"));
        assert_eq!(explain("12 files changed"), "12 files changed");
        assert_eq!(explain("Stopped"), "Stopped");
        let sent = serde_json::to_value(AppError::provider("429 slow down")).unwrap();
        assert_eq!(
            sent["message"],
            "Rate limit reached. Try again shortly.\n429 slow down"
        );
    }
}
