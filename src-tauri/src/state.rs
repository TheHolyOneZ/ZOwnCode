use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crate::agent::approvals::Approvals;
use crate::agent::inbox::Inbox;
use crate::agent::registry::RunRegistry;
use crate::db::Db;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::providers::ProviderConfig;
use crate::secrets::Secrets;

pub struct AppState {
    pub db: Db,
    pub secrets: Arc<Secrets>,
    pub http: reqwest::Client,
    pub runs: RunRegistry,
    pub approvals: Approvals,
    pub inbox: Inbox,
    pub mcp: crate::mcp::Manager,
    pub agents: crate::acp::conn::Manager,
    pub snapshots: crate::tools::snapshot::Snapshots,
    pub terminals: crate::terminals::Terminals,
    pub lsp: crate::lsp::Manager,
    pub worktrees: crate::worktrees::Worktrees,
    pub data_dir: PathBuf,
    siblings: Mutex<HashMap<String, Vec<String>>>,
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> AppResult<Self> {
        std::fs::create_dir_all(&data_dir)?;
        let db = Db::open(&data_dir.join("zowncode.db"))?;
        let http = reqwest::Client::builder()
            .user_agent(concat!("ZOwnCode/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|e| crate::error::AppError::internal(e.to_string()))?;
        let secrets = Arc::new(Secrets::new(data_dir.clone()));
        Ok(Self {
            mcp: crate::mcp::Manager::new(secrets.clone()),
            secrets,
            db,
            http,
            runs: RunRegistry::default(),
            approvals: Approvals::default(),
            inbox: Inbox::default(),
            agents: crate::acp::conn::Manager::default(),
            terminals: crate::terminals::Terminals::default(),
            lsp: crate::lsp::Manager::default(),
            worktrees: crate::worktrees::Worktrees::default(),
            snapshots: crate::tools::snapshot::Snapshots::new(data_dir.join("snapshots")),
            data_dir,
            siblings: Mutex::default(),
        })
    }

    pub fn sibling_chats(&self, chat_id: &str, make: impl FnOnce() -> Vec<String>) -> Vec<String> {
        self.siblings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(chat_id.to_string())
            .or_insert_with(make)
            .clone()
    }

    pub fn provider_config(&self, provider_id: &str) -> AppResult<ProviderConfig> {
        let row = self.db.get_provider(provider_id).map_err(|e| {
            if e.kind == ErrorKind::NotFound {
                AppError::not_found("This model isn't connected anymore. Choose another one.")
            } else {
                e
            }
        })?;
        Ok(ProviderConfig {
            api_key: self.secrets.get(&row.id).filter(|k| !k.is_empty()),
            id: row.id,
            kind: row.kind,
            base_url: row.base_url,
            headers: row.headers,
        })
    }
}
