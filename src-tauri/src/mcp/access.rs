use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderName, HeaderValue};
use rmcp::transport::auth::{
    AuthError, AuthorizationManager, AuthorizationRequest, AuthorizationSession, CredentialStore,
    OAuthClientConfig, StoredCredentials,
};
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;
use url::Url;

use super::McpServer;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::secrets::Secrets;

const OWN_APP_PORT: u16 = 41739;
const SIGN_IN_LIMIT: Duration = Duration::from_secs(300);
const HOPS: usize = 5;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct McpAccess {
    pub headers: Vec<String>,
    pub signed_in: bool,
}

fn headers_key(id: &str) -> String {
    format!("mcp:{id}:headers")
}

fn tokens_key(id: &str) -> String {
    format!("mcp:{id}:sign-in")
}

fn app_secret_key(id: &str) -> String {
    format!("mcp:{id}:app")
}

pub fn status(secrets: &Secrets, id: &str) -> McpAccess {
    McpAccess {
        headers: Access::load(secrets, id).0.into_keys().collect(),
        signed_in: secrets.get(&tokens_key(id)).is_some(),
    }
}

pub fn forget(secrets: &Secrets, id: &str) -> AppResult<()> {
    secrets.delete(&headers_key(id))?;
    secrets.delete(&app_secret_key(id))?;
    sign_out(secrets, id)
}

pub fn sign_out(secrets: &Secrets, id: &str) -> AppResult<()> {
    secrets.delete(&tokens_key(id))
}

pub fn save_app_secret(secrets: &Secrets, id: &str, secret: &str) -> AppResult<()> {
    match secret.trim() {
        "" => secrets.delete(&app_secret_key(id)),
        s => secrets.set(&app_secret_key(id), s),
    }
}

pub fn save_headers(
    secrets: &Secrets,
    id: &str,
    wanted: &HashMap<String, String>,
) -> AppResult<()> {
    let mut kept = BTreeMap::new();
    for (name, value) in wanted {
        let (name, value) = (name.trim(), value.trim());
        if name.is_empty() || value.is_empty() {
            continue;
        }
        HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| AppError::invalid(format!("{name} can't be used as a header name.")))?;
        HeaderValue::from_str(value).map_err(|_| {
            AppError::invalid(format!(
                "The value of {name} has characters that can't be sent."
            ))
        })?;
        kept.insert(name.to_string(), value.to_string());
    }
    if kept.is_empty() {
        return secrets.delete(&headers_key(id));
    }
    secrets.set(&headers_key(id), &serde_json::to_string(&kept)?)
}

pub struct Access(BTreeMap<String, String>);

impl Access {
    pub fn load(secrets: &Secrets, id: &str) -> Self {
        Self(
            secrets
                .get(&headers_key(id))
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
        )
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.keys().any(|k| k.eq_ignore_ascii_case(name))
    }

    pub fn all(&self) -> impl Iterator<Item = (&String, &String)> {
        self.0.iter()
    }

    pub fn bearer(&self) -> Option<&str> {
        let (_, value) = self
            .0
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))?;
        let (scheme, token) = value.split_once(' ')?;
        scheme
            .eq_ignore_ascii_case("bearer")
            .then(|| token.trim())
            .filter(|t| !t.is_empty())
    }

    pub fn plain_headers(&self) -> AppResult<HashMap<HeaderName, HeaderValue>> {
        let skip = self.bearer().is_some();
        self.0
            .iter()
            .filter(|(k, _)| !(skip && k.eq_ignore_ascii_case("authorization")))
            .map(|(k, v)| {
                let bad = |_| AppError::invalid(format!("The header {k} can't be sent."));
                let name = HeaderName::from_bytes(k.as_bytes()).map_err(|e| bad(e.to_string()))?;
                let mut value = HeaderValue::from_str(v).map_err(|e| bad(e.to_string()))?;
                value.set_sensitive(true);
                Ok((name, value))
            })
            .collect()
    }
}

pub fn address(raw: &str) -> AppResult<Url> {
    let url = Url::parse(raw.trim())
        .map_err(|_| AppError::invalid(format!("{raw} isn't a valid address.")))?;
    match url.scheme() {
        "https" => Ok(url),
        "http" if crate::tools::web::is_private(&url) => Ok(url),
        "http" => Err(AppError::invalid(
            "Use an https:// address. Plain http is only allowed for servers on your own network.",
        )),
        _ => Err(AppError::invalid("The address has to start with https://.")),
    }
}

pub fn http() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(concat!("ZOwnCode/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::custom(|next| {
            let same = next
                .previous()
                .first()
                .is_some_and(|first| first.origin() == next.url().origin());
            let kept_whole = matches!(next.status().as_u16(), 307 | 308);
            if same && kept_whole && next.previous().len() <= HOPS {
                next.follow()
            } else {
                next.error("the server sent us to another address")
            }
        }))
        .build()
        .map_err(|e| AppError::internal(e.to_string()))
}

struct Vault {
    secrets: Arc<Secrets>,
    key: String,
}

#[async_trait::async_trait]
impl CredentialStore for Vault {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        Ok(self
            .secrets
            .get(&self.key)
            .and_then(|s| serde_json::from_str(&s).ok()))
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let text = serde_json::to_string(&credentials)
            .map_err(|e| AuthError::CredentialStoreError(e.to_string()))?;
        self.secrets
            .set(&self.key, &text)
            .map_err(|e| AuthError::CredentialStoreError(e.message))
    }

    async fn clear(&self) -> Result<(), AuthError> {
        self.secrets
            .delete(&self.key)
            .map_err(|e| AuthError::CredentialStoreError(e.message))
    }
}

async fn blank(
    server: &McpServer,
    url: &Url,
    secrets: &Arc<Secrets>,
) -> AppResult<AuthorizationManager> {
    let mut manager = AuthorizationManager::new(url.as_str())
        .await
        .map_err(|e| failed(&server.name, &e))?;
    manager.set_credential_store(Vault {
        secrets: secrets.clone(),
        key: tokens_key(&server.id),
    });
    Ok(manager)
}

pub async fn manager(
    server: &McpServer,
    url: &Url,
    secrets: &Arc<Secrets>,
) -> AppResult<AuthorizationManager> {
    let mut manager = blank(server, url, secrets).await?;
    let restored = manager
        .initialize_from_store()
        .await
        .map_err(|e| failed(&server.name, &e))?;
    if restored
        && let Some(id) = &server.client_id
        && let Some(secret) = secrets.get(&app_secret_key(&server.id))
    {
        manager
            .configure_client(OAuthClientConfig::new(id, url.as_str()).with_client_secret(secret))
            .map_err(|e| failed(&server.name, &e))?;
    }
    Ok(manager)
}

fn failed(name: &str, e: &AuthError) -> AppError {
    match e {
        AuthError::AuthorizationRequired | AuthError::TokenRefreshRejected(_) => {
            AppError::new(ErrorKind::Auth, format!("{name} needs you to sign in."))
        }
        AuthError::RegistrationFailed(_) => AppError::invalid(format!(
            "{name} doesn't let apps register themselves. Create an app with this service and enter its client ID, or use an access key."
        )),
        AuthError::NoAuthorizationSupport => AppError::invalid(format!(
            "{name} doesn't offer a sign-in. Use an access key instead."
        )),
        AuthError::PkceUnsupported => AppError::invalid(format!(
            "The sign-in of {name} is missing a protection (PKCE) that ZOwnCode requires. Use an access key instead."
        )),
        other => {
            let mut last: &dyn std::error::Error = other;
            while let Some(next) = last.source() {
                last = next;
            }
            let why: String = last.to_string().chars().take(300).collect();
            AppError::network(format!("The sign-in to {name} didn't work: {why}"))
        }
    }
}

pub fn redirect_address() -> String {
    format!("http://127.0.0.1:{OWN_APP_PORT}/callback")
}

pub async fn sign_in(
    server: &McpServer,
    secrets: &Arc<Secrets>,
    open: impl FnOnce(&str) -> AppResult<()>,
    cancel: &CancellationToken,
) -> AppResult<()> {
    let url = address(server.url.as_deref().unwrap_or_default())?;
    let port = if server.client_id.is_some() {
        OWN_APP_PORT
    } else {
        0
    };
    let door = TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| {
        AppError::internal(format!(
            "Couldn't wait for the sign-in on this computer: {e}"
        ))
    })?;
    let redirect = format!("http://127.0.0.1:{}/callback", door.local_addr()?.port());
    let mut request = AuthorizationRequest::new(&redirect)
        .with_client_name("ZOwnCode")
        .with_application_type("native")
        .with_initial_scope_selection();
    if let Some(id) = &server.client_id {
        request = request.with_preregistered_client(id);
        if let Some(secret) = secrets.get(&app_secret_key(&server.id)) {
            request = request.with_client_secret(secret);
        }
    }
    let prepare = async {
        let mut manager = blank(server, &url, secrets).await?;
        let found = manager
            .resolve_metadata()
            .await
            .map_err(|e| failed(&server.name, &e))?;
        manager.set_metadata(found.metadata);
        AuthorizationSession::new(manager, request)
            .await
            .map_err(|(_, e)| failed(&server.name, &e))
    };
    let stopped = || AppError::new(ErrorKind::Cancelled, "Stopped");
    let session = tokio::select! {
        r = tokio::time::timeout(Duration::from_secs(40), prepare) => r.map_err(|_| {
            AppError::network(format!("{} didn't answer in time.", server.name))
        })??,
        _ = cancel.cancelled() => return Err(stopped()),
    };
    let page = Url::parse(session.get_authorization_url())
        .map_err(|_| AppError::provider("The server's sign-in page has no valid address."))?;
    address(page.as_str())
        .map_err(|_| AppError::denied("The server's sign-in page isn't protected with https."))?;
    let state = page
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default();
    open(page.as_str())?;
    let answer = tokio::select! {
        r = tokio::time::timeout(SIGN_IN_LIMIT, wait(&door, &state)) => r.map_err(|_| {
            AppError::network("The sign-in took too long. Try again.")
        })??,
        _ = cancel.cancelled() => return Err(stopped()),
    };
    drop(door);
    session
        .handle_callback_url(&answer)
        .await
        .map_err(|e| failed(&server.name, &e))?;
    Ok(())
}

async fn wait(door: &TcpListener, state: &str) -> AppResult<String> {
    loop {
        let (stream, _) = door.accept().await?;
        let Ok(Some(path)) = tokio::time::timeout(Duration::from_secs(5), first_line(stream)).await
        else {
            continue;
        };
        let (mut stream, path) = path;
        let Ok(url) = Url::parse(&format!("http://127.0.0.1{path}")) else {
            continue;
        };
        let get = |name: &str| {
            url.query_pairs()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.into_owned())
        };
        if url.path() != "/callback" || get("state").as_deref() != Some(state) || state.is_empty() {
            answer(&mut stream, "404 Not Found", "Nothing here.").await;
            continue;
        }
        if let Some(error) = get("error") {
            answer(
                &mut stream,
                "200 OK",
                "The sign-in was not completed. You can close this tab.",
            )
            .await;
            return Err(if error == "access_denied" {
                AppError::denied("The sign-in was declined in the browser.")
            } else {
                let why = get("error_description").unwrap_or(error);
                let why: String = why.chars().take(200).collect();
                AppError::provider(format!("The sign-in failed: {why}"))
            });
        }
        answer(
            &mut stream,
            "200 OK",
            "You are signed in. You can close this tab and go back to ZOwnCode.",
        )
        .await;
        return Ok(url.to_string());
    }
}

async fn first_line(mut stream: TcpStream) -> Option<(TcpStream, String)> {
    let mut seen = Vec::new();
    let mut chunk = [0u8; 2048];
    while !seen.windows(4).any(|w| w == b"\r\n\r\n") && seen.len() < 32_768 {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        seen.extend_from_slice(&chunk[..n]);
    }
    let text = String::from_utf8_lossy(&seen);
    let mut words = text.lines().next()?.split_whitespace();
    (words.next()? == "GET").then_some(())?;
    let path = words.next()?.to_string();
    path.starts_with('/').then_some((stream, path))
}

async fn answer(stream: &mut TcpStream, status: &str, text: &str) {
    let page = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"color-scheme\" content=\"dark light\">\
         <title>ZOwnCode</title><body style=\"margin:0;min-height:100vh;display:grid;place-items:center;\
         font:16px/1.5 system-ui,sans-serif\"><p>{text}</p></body></html>"
    );
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        page.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(page.as_bytes()).await;
    let _ = stream.shutdown().await;
}
