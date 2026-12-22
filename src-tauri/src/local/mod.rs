pub mod download;
pub mod engine;
pub mod gguf;
pub mod hardware;
pub mod jobs;
pub mod library;
pub mod store;

use std::sync::{Arc, OnceLock};

use reqwest::Client;
use tokio_util::sync::CancellationToken;

use crate::db::providers::ProviderRow;
use crate::domain::{ModelInfo, ProviderKind};
use crate::error::{AppError, AppResult};
use crate::providers::{ChatRequest, EventTx, ProviderConfig, openai_chat};
use crate::state::AppState;

pub const PROVIDER_ID: &str = "local";

static STATE: OnceLock<Arc<AppState>> = OnceLock::new();

pub fn init(state: &Arc<AppState>) {
    let _ = STATE.set(state.clone());
    let state = state.clone();
    std::thread::spawn(move || engine::clear_leftover(&state));
}

fn state() -> AppResult<&'static Arc<AppState>> {
    STATE
        .get()
        .ok_or_else(|| AppError::internal("the model engine isn't set up yet"))
}

pub fn ensure_provider(state: &AppState) -> AppResult<()> {
    if state.db.get_provider(PROVIDER_ID).is_err() {
        state.db.upsert_provider(&ProviderRow {
            id: PROVIDER_ID.into(),
            kind: ProviderKind::Local,
            name: "On this computer".into(),
            base_url: ProviderKind::Local.default_base_url().into(),
            headers: Vec::new(),
            enabled: true,
        })?;
    }
    Ok(())
}

pub async fn stream(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    tx: EventTx,
) -> AppResult<()> {
    let state = state()?;
    library::find(&state.db, &req.model)?.check()?;
    let _busy = engine::Busy::start();
    let (url, key) = engine::ready(state).await?;
    let mut cfg = cfg.clone();
    cfg.base_url = format!("{url}/v1");
    cfg.api_key = Some(key);
    openai_chat::stream(http, &cfg, req, tx)
        .await
        .map_err(engine::explain)
}

pub fn list_models() -> AppResult<Vec<ModelInfo>> {
    Ok(library::models(state()?))
}

pub async fn warm(
    state: &Arc<AppState>,
    model: &str,
    say: impl Fn(Option<String>),
) -> AppResult<()> {
    let known = library::find(&state.db, model)?;
    known.check()?;
    if engine::is_loaded(state, model).await {
        return Ok(());
    }
    say(Some(format!("Loading {} into memory.", known.label)));
    let mut done = engine::load(state, model).await;
    if done
        .as_ref()
        .is_err_and(|e| e.message.starts_with(engine::TOO_OLD))
    {
        say(Some(format!("Updating the engine for {}.", known.label)));
        let before = engine::version(state);
        engine::install(state, true, &CancellationToken::new(), &mut |_, _| {}).await?;
        if engine::version(state) != before {
            done = engine::load(state, model).await;
        }
    }
    say(None);
    done
}
