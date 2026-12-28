use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use ts_rs::TS;

use super::St;
use crate::db::providers::ProviderRow;
use crate::domain::{ModelInfo, ModelPrice, PlanUsage, ProviderKind};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::providers::claude_code::{self, Account, AccountStatus, PROFILE_KEY, usage_key};
use crate::providers::{self, codex, logins};
use crate::state::AppState;
use crate::usage::{self, UsageReport};
use crate::util::now_ms;

const EMAIL_KEY: &str = "email";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PlanKind {
    ClaudeCode,
    Codex,
}

impl PlanKind {
    const ALL: [PlanKind; 2] = [PlanKind::ClaudeCode, PlanKind::Codex];

    fn primary(self) -> &'static str {
        match self {
            Self::ClaudeCode => claude_code::PROVIDER_ID,
            Self::Codex => codex::PROVIDER_ID,
        }
    }

    fn provider(self) -> ProviderKind {
        match self {
            Self::ClaudeCode => ProviderKind::ClaudeCode,
            Self::Codex => ProviderKind::Codex,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude plan",
            Self::Codex => "ChatGPT plan",
        }
    }

    fn login(self) -> logins::Tool {
        match self {
            Self::ClaudeCode => logins::Tool::Claude,
            Self::Codex => logins::Tool::Codex,
        }
    }

    fn tool(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    fn of_provider(kind: ProviderKind) -> Option<Self> {
        match kind {
            ProviderKind::ClaudeCode => Some(Self::ClaudeCode),
            ProviderKind::Codex => Some(Self::Codex),
            _ => None,
        }
    }

    fn of_login(tool: logins::Tool) -> Self {
        match tool {
            logins::Tool::Claude => Self::ClaudeCode,
            logins::Tool::Codex => Self::Codex,
        }
    }

    fn new_id(self) -> String {
        let suffix: String = crate::util::new_id()
            .replace('-', "")
            .chars()
            .rev()
            .take(8)
            .collect();
        format!("{}-{suffix}", self.primary())
    }

    fn of_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| id == k.primary() || id.starts_with(&format!("{}-", k.primary())))
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlanAccount {
    pub id: String,
    pub kind: PlanKind,
    pub name: String,
    pub primary: bool,
    pub shared: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    pub mismatch: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub status: AccountStatus,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FoundLogin {
    pub kind: PlanKind,
    pub path: String,
    pub folder: String,
    pub name: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revives: Option<String>,
}

fn header(row: &ProviderRow, key: &str) -> Option<String> {
    row.headers
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .filter(|v| !v.is_empty())
}

fn set_header(row: &mut ProviderRow, key: &str, value: Option<String>) {
    row.headers.retain(|(k, _)| k != key);
    if let Some(v) = value {
        row.headers.push((key.to_string(), v));
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn email_in(text: &str) -> Option<String> {
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap()
    });
    RE.find(text).map(|m| m.as_str().to_string())
}

fn carry_name(name: &str, old: Option<&str>, new: Option<&str>) -> Option<String> {
    let (old, new) = (old?, new?);
    name.contains(old).then(|| name.replace(old, new))
}

fn kind_of(state: &AppState, id: &str) -> AppResult<PlanKind> {
    state
        .db
        .get_provider(id)
        .ok()
        .and_then(|p| PlanKind::of_provider(p.kind))
        .or_else(|| PlanKind::of_id(id))
        .ok_or_else(|| AppError::not_found("That account doesn't exist anymore."))
}

fn profile_dir(state: &AppState, id: &str) -> PathBuf {
    state.data_dir.join("accounts").join(id)
}

fn ours(state: &AppState, dir: &Path) -> bool {
    dir.starts_with(state.data_dir.join("accounts"))
}

fn own_profile(state: &AppState, row: &ProviderRow) -> bool {
    header(row, PROFILE_KEY).is_some_and(|d| ours(state, Path::new(&d)))
}

fn make_private_dir(dir: &Path) -> AppResult<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn account_of(state: &AppState, kind: PlanKind, id: &str) -> Account {
    match state.provider_config(id) {
        Ok(cfg) => Account::of(&cfg),
        Err(_) => Account {
            command: kind.provider().default_base_url().into(),
            profile: (id != kind.primary()).then(|| profile_dir(state, id)),
        },
    }
}

fn rows_of(state: &AppState, kind: PlanKind) -> Vec<ProviderRow> {
    state
        .db
        .list_providers()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.kind == kind.provider())
        .collect()
}

fn email_taken(state: &AppState, kind: PlanKind, skip: &str, email: &str) -> bool {
    rows_of(state, kind)
        .iter()
        .any(|p| p.id != skip && header(p, EMAIL_KEY).is_some_and(|e| same(&e, email)))
}

pub(crate) fn saved_usage(state: &AppState, id: &str) -> Option<PlanUsage> {
    let mut u = state
        .db
        .get_setting::<PlanUsage>(&usage_key(id))
        .ok()
        .flatten()?;
    if u.windows.is_empty() {
        return None;
    }
    u.expire(now_ms() / 1000);
    Some(u)
}

async fn fetch_usage(kind: PlanKind, account: &Account) -> Option<PlanUsage> {
    match kind {
        PlanKind::ClaudeCode => claude_code::usage(account).await,
        PlanKind::Codex => codex::usage(account).await,
    }
}

async fn status_of(kind: PlanKind, account: &Account) -> AccountStatus {
    match kind {
        PlanKind::ClaudeCode => {
            let (mut st, usage) =
                tokio::join!(claude_code::status(account), claude_code::usage(account));
            st.usage = usage;
            st
        }
        PlanKind::Codex => codex::status(account).await,
    }
}

type Seen = HashMap<String, (Instant, Option<String>)>;

static WHO: LazyLock<Mutex<Seen>> = LazyLock::new(Mutex::default);

fn forget_identity(id: &str) {
    WHO.lock().unwrap_or_else(|p| p.into_inner()).remove(id);
}

async fn signed_in_as(kind: PlanKind, id: &str, account: &Account) -> Option<String> {
    let cached = WHO
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(id)
        .cloned();
    if let Some((at, who)) = cached
        && at.elapsed() < Duration::from_secs(45)
    {
        return who;
    }
    let who = match kind {
        PlanKind::ClaudeCode => claude_code::whoami(account).await,
        PlanKind::Codex => codex::whoami(account).await,
    };
    WHO.lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(id.to_string(), (Instant::now(), who.clone()));
    who
}

async fn drifted(state: &AppState, kind: PlanKind, row: &ProviderRow) -> Option<(String, String)> {
    let bound = header(row, EMAIL_KEY)?;
    if own_profile(state, row) {
        return None;
    }
    let account = account_of(state, kind, &row.id);
    let now = signed_in_as(kind, &row.id, &account).await?;
    (!same(&now, &bound)).then_some((bound, now))
}

pub async fn ensure_identity(state: &AppState, provider_id: &str) -> AppResult<()> {
    let Ok(row) = state.db.get_provider(provider_id) else {
        return Ok(());
    };
    let Some(kind) = PlanKind::of_provider(row.kind) else {
        return Ok(());
    };
    match drifted(state, kind, &row).await {
        Some((bound, now)) => Err(AppError::provider(format!(
            "{} {} is now signed in as {now}, but this account is {bound}. Open Settings, then Providers, and sign it in again, or pick another account.",
            kind.tool(),
            match header(&row, PROFILE_KEY) {
                Some(dir) => format!("in {}", logins::short_path(Path::new(&dir))),
                None => "on this computer".to_string(),
            }
        ))),
        None => Ok(()),
    }
}

async fn probe(state: &AppState, kind: PlanKind, id: &str) -> PlanAccount {
    let account = account_of(state, kind, id);
    let shared = !account.profile.as_deref().is_some_and(|d| ours(state, d));
    let folder = account
        .profile
        .as_deref()
        .filter(|_| shared)
        .map(logins::short_path);
    let mut status = status_of(kind, &account).await;
    let mut row = state.db.get_provider(id).ok();
    status.connected = row.as_ref().is_some_and(|p| p.enabled);
    let mut bound = row.as_ref().and_then(|r| header(r, EMAIL_KEY));
    if bound.is_none()
        && status.signed_in
        && let Some(r) = row.as_mut()
    {
        let named = if shared { email_in(&r.name) } else { None };
        bound = named.or_else(|| status.email.clone());
        if bound.is_some() {
            set_header(r, EMAIL_KEY, bound.clone());
            let _ = state.db.upsert_provider(r);
        }
    }
    let mismatch = status.connected
        && status.signed_in
        && matches!((&bound, &status.email), (Some(b), Some(e)) if !same(b, e));
    if mismatch {
        status.usage = None;
        status.plan = None;
        let _ = state.db.delete_setting(&usage_key(id));
        let _ = state.db.delete_setting(&crate::media::plan_key(id));
    } else if !status.signed_in {
        status.usage = None;
    } else {
        match &status.usage {
            Some(fresh) => {
                let _ = state.db.set_setting(&usage_key(id), fresh);
            }
            None => status.usage = saved_usage(state, id),
        }
        if let Some(plan) = &status.plan {
            let _ = state.db.set_setting(&crate::media::plan_key(id), plan);
        }
    }
    PlanAccount {
        id: id.to_string(),
        kind,
        name: row
            .map(|p| p.name)
            .or_else(|| logins::default_name(kind.login()))
            .unwrap_or_else(|| kind.label().to_string()),
        primary: id == kind.primary(),
        shared,
        email: bound,
        mismatch,
        folder,
        status,
    }
}

pub fn ensure_models(state: &AppState) -> AppResult<()> {
    let all = state.db.list_models()?;
    for row in rows_of(state, PlanKind::ClaudeCode) {
        if row.enabled && !all.iter().any(|m| m.provider_id == row.id) {
            let mut models: Vec<ModelInfo> = claude_code::models();
            for m in &mut models {
                m.provider_id = row.id.clone();
            }
            state.db.replace_models(&row.id, &models)?;
        }
    }
    Ok(())
}

pub async fn refresh_usage(state: Arc<AppState>, app: AppHandle, provider_id: String) {
    let Ok(row) = state.db.get_provider(&provider_id) else {
        return;
    };
    let Some(kind) = PlanKind::of_provider(row.kind) else {
        return;
    };
    if drifted(&state, kind, &row).await.is_some() {
        return;
    }
    let account = account_of(&state, kind, &provider_id);
    if let Some(usage) = fetch_usage(kind, &account).await {
        let _ = state.db.set_setting(&usage_key(&provider_id), &usage);
        emit(&app, AgentEvent::PlanUsage { provider_id, usage });
    }
}

fn default_name(state: &AppState, kind: PlanKind, status: &AccountStatus, skip: &str) -> String {
    if let Some(email) = &status.email {
        return email.clone();
    }
    let taken = rows_of(state, kind)
        .into_iter()
        .filter(|p| p.id != skip)
        .count();
    if taken == 0 {
        kind.label().to_string()
    } else {
        format!("{} {}", kind.label(), taken + 1)
    }
}

async fn attach(
    state: &AppState,
    kind: PlanKind,
    id: &str,
    account: &Account,
    status: &AccountStatus,
    name: Option<String>,
) -> AppResult<()> {
    let existing = state.db.get_provider(id).ok();
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(dir) = &account.profile {
        headers.push((PROFILE_KEY.into(), dir.to_string_lossy().into_owned()));
    }
    if let Some(email) = &status.email {
        headers.push((EMAIL_KEY.into(), email.clone()));
    }
    let row = ProviderRow {
        id: id.to_string(),
        kind: kind.provider(),
        name: name
            .or_else(|| existing.map(|p| p.name))
            .unwrap_or_else(|| default_name(state, kind, status, id)),
        base_url: account.command.clone(),
        headers: headers.clone(),
        enabled: true,
    };
    let cfg = providers::ProviderConfig {
        id: row.id.clone(),
        kind: row.kind,
        base_url: row.base_url.clone(),
        api_key: None,
        headers,
    };
    let models = match providers::list_models(&state.http, &cfg).await {
        Err(_) if kind == PlanKind::ClaudeCode => claude_code::models(),
        other => other?,
    };
    state.db.upsert_provider(&row)?;
    forget_identity(id);
    state.db.replace_models(id, &models)
}

async fn sign_in(kind: PlanKind, account: &Account, email: Option<&str>) -> AppResult<()> {
    match kind {
        PlanKind::ClaudeCode => {
            claude_code::login_as(account, email).await?;
            claude_code::shutdown();
        }
        PlanKind::Codex => {
            codex::login(account).await?;
            codex::shutdown();
        }
    }
    Ok(())
}

async fn sign_out(state: &AppState, kind: PlanKind, account: &Account) {
    if !account.profile.as_deref().is_some_and(|d| ours(state, d)) {
        return;
    }
    match kind {
        PlanKind::ClaudeCode => claude_code::logout(account).await,
        PlanKind::Codex => codex::logout(account).await,
    }
}

fn listed_by_key(id: &str) -> String {
    format!("models_listed_by:{id}")
}

async fn relist(state: &AppState, accounts: &[PlanAccount]) -> bool {
    let mut changed = false;
    for a in accounts {
        let Some(version) = &a.status.version else {
            continue;
        };
        if !a.status.connected || !a.status.signed_in || a.mismatch {
            continue;
        }
        let key = listed_by_key(&a.id);
        let by = state.db.get_setting::<String>(&key).ok().flatten();
        if by.as_ref() == Some(version) {
            continue;
        }
        match super::providers::reload_models(state, &a.id, false).await {
            Ok(()) => {
                changed = true;
                let _ = state.db.set_setting(&key, version);
            }
            Err(e) => log::info!("model list of {} not refreshed: {}", a.id, e.message),
        }
    }
    changed
}

#[tauri::command]
pub async fn plan_accounts(app: AppHandle, state: St<'_>) -> AppResult<Vec<PlanAccount>> {
    let accounts = all_accounts(&state).await;
    let (state, seen) = (state.inner().clone(), accounts.clone());
    tauri::async_runtime::spawn(async move {
        if relist(&state, &seen).await {
            emit(&app, AgentEvent::ModelsChanged {});
        }
    });
    Ok(accounts)
}

#[tauri::command]
pub async fn plan_update_tool(app: AppHandle, state: St<'_>) -> AppResult<Vec<PlanAccount>> {
    let account = account_of(&state, PlanKind::ClaudeCode, claude_code::PROVIDER_ID);
    claude_code::update(&account).await?;
    let accounts = all_accounts(&state).await;
    if relist(&state, &accounts).await {
        emit(&app, AgentEvent::ModelsChanged {});
    }
    Ok(accounts)
}

async fn all_accounts(state: &AppState) -> Vec<PlanAccount> {
    let mut ids: Vec<(PlanKind, String)> = Vec::new();
    for kind in PlanKind::ALL {
        ids.push((kind, kind.primary().to_string()));
        for row in rows_of(state, kind) {
            if row.id != kind.primary() {
                ids.push((kind, row.id));
            }
        }
    }
    futures_util::future::join_all(ids.iter().map(|(kind, id)| probe(state, *kind, id))).await
}

#[tauri::command]
pub async fn plan_account(state: St<'_>, id: String) -> AppResult<PlanAccount> {
    let kind = kind_of(&state, &id)?;
    Ok(probe(&state, kind, &id).await)
}

#[tauri::command]
pub async fn plan_usage(state: St<'_>, id: String) -> AppResult<Option<PlanUsage>> {
    let kind = kind_of(&state, &id)?;
    if let Ok(row) = state.db.get_provider(&id)
        && drifted(&state, kind, &row).await.is_some()
    {
        return Ok(None);
    }
    let account = account_of(&state, kind, &id);
    Ok(match fetch_usage(kind, &account).await {
        Some(usage) => {
            let _ = state.db.set_setting(&usage_key(&id), &usage);
            Some(usage)
        }
        None => saved_usage(&state, &id),
    })
}

#[tauri::command]
pub async fn plan_connect(state: St<'_>, id: String) -> AppResult<PlanAccount> {
    let kind = kind_of(&state, &id)?;
    let account = probe(&state, kind, &id).await;
    if !account.status.installed {
        return Err(AppError::invalid(format!(
            "{} isn't installed on this computer. Install it first, then connect.",
            kind.tool()
        )));
    }
    if !account.status.signed_in {
        return Err(AppError::invalid(format!(
            "{} isn't signed in yet. Sign in first.",
            kind.tool()
        )));
    }
    if let Some(email) = &account.status.email
        && email_taken(&state, kind, &id, email)
    {
        return Err(AppError::invalid(format!(
            "{email} is already added here as another account."
        )));
    }
    let name = state
        .db
        .get_provider(&id)
        .is_err()
        .then(|| logins::default_name(kind.login()))
        .flatten();
    let used = account_of(&state, kind, &id);
    attach(&state, kind, &id, &used, &account.status, name).await?;
    Ok(probe(&state, kind, &id).await)
}

fn known_folders(state: &AppState) -> Vec<PathBuf> {
    PlanKind::ALL
        .into_iter()
        .flat_map(|k| rows_of(state, k))
        .filter_map(|r| header(&r, PROFILE_KEY))
        .map(PathBuf::from)
        .collect()
}

async fn same_person(state: &AppState, kind: PlanKind, email: &str) -> Option<(ProviderRow, bool)> {
    let row = rows_of(state, kind)
        .into_iter()
        .find(|r| header(r, EMAIL_KEY).is_some_and(|e| same(&e, email)))?;
    let account = account_of(state, kind, &row.id);
    let works = signed_in_as(kind, &row.id, &account)
        .await
        .is_some_and(|now| same(&now, email));
    Some((row, works))
}

#[tauri::command]
pub async fn plan_found(state: St<'_>) -> AppResult<Vec<FoundLogin>> {
    let used = known_folders(&state);
    let command = |kind: PlanKind| kind.provider().default_base_url().to_string();
    let found = tauri::async_runtime::spawn_blocking(logins::find)
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;
    let st: &AppState = &state;
    let looked =
        futures_util::future::join_all(found.into_iter().filter(|l| !used.contains(&l.dir)).map(
            |l| async move {
                let kind = PlanKind::of_login(l.tool);
                let account = Account {
                    command: command(kind),
                    profile: Some(l.dir.clone()),
                };
                let status = match kind {
                    PlanKind::ClaudeCode => claude_code::status(&account).await,
                    PlanKind::Codex => codex::status(&account).await,
                };
                if !status.signed_in {
                    return None;
                }
                let twin = match &status.email {
                    Some(e) => same_person(st, kind, e).await,
                    None => None,
                };
                if twin.as_ref().is_some_and(|(_, works)| *works) {
                    return None;
                }
                let folder = logins::short_path(&l.dir);
                Some(FoundLogin {
                    kind,
                    path: l.dir.to_string_lossy().into_owned(),
                    name: l.name.unwrap_or_else(|| {
                        folder
                            .rsplit('/')
                            .next()
                            .unwrap_or(&folder)
                            .trim_start_matches('.')
                            .to_string()
                    }),
                    folder,
                    email: status.email,
                    plan: status.plan,
                    revives: twin.map(|(row, _)| row.name),
                })
            },
        ))
        .await;
    Ok(looked.into_iter().flatten().collect())
}

#[tauri::command]
pub async fn plan_adopt(
    state: St<'_>,
    kind: PlanKind,
    path: String,
    name: Option<String>,
) -> AppResult<PlanAccount> {
    let dir = dunce::canonicalize(&path)
        .map_err(|_| AppError::not_found("That folder doesn't exist anymore."))?;
    if known_folders(&state).contains(&dir) {
        return Err(AppError::invalid("That login is already in use here."));
    }
    let account = Account {
        command: kind.provider().default_base_url().into(),
        profile: Some(dir),
    };
    let status = status_of(kind, &account).await;
    if !status.installed {
        return Err(AppError::invalid(format!(
            "{} isn't installed on this computer.",
            kind.tool()
        )));
    }
    if !status.signed_in {
        return Err(AppError::invalid(format!(
            "{} isn't signed in with that folder.",
            kind.tool()
        )));
    }
    let twin = match &status.email {
        Some(e) => same_person(&state, kind, e).await,
        None => None,
    };
    let id = match twin {
        Some((row, true)) => {
            return Err(AppError::invalid(format!(
                "This login is the same account as “{}”, which already works here.",
                row.name
            )));
        }
        Some((row, false)) => {
            let old = account_of(&state, kind, &row.id);
            sign_out(&state, kind, &old).await;
            if own_profile(&state, &row) {
                let _ = std::fs::remove_dir_all(profile_dir(&state, &row.id));
            }
            row.id
        }
        None => kind.new_id(),
    };
    let name = name
        .map(|n| n.trim().chars().take(60).collect::<String>())
        .filter(|n| !n.is_empty() && state.db.get_provider(&id).is_err());
    attach(&state, kind, &id, &account, &status, name).await?;
    Ok(probe(&state, kind, &id).await)
}

#[tauri::command]
pub async fn plan_add(state: St<'_>, kind: PlanKind) -> AppResult<PlanAccount> {
    let id = kind.new_id();
    let dir = profile_dir(&state, &id);
    make_private_dir(&dir)?;
    let account = account_of(&state, kind, &id);
    let outcome = async {
        sign_in(kind, &account, None).await?;
        let found = probe(&state, kind, &id).await;
        if !found.status.signed_in {
            return Err(AppError::invalid(
                "Sign-in wasn't finished, so no account was added.",
            ));
        }
        if let Some(email) = &found.status.email
            && email_taken(&state, kind, &id, email)
        {
            return Err(AppError::invalid(format!(
                "{email} is already added. Sign in with a different account to add another."
            )));
        }
        attach(&state, kind, &id, &account, &found.status, None).await?;
        Ok(probe(&state, kind, &id).await)
    }
    .await;
    if outcome.is_err() {
        sign_out(&state, kind, &account).await;
        let _ = std::fs::remove_dir_all(&dir);
    }
    outcome
}

#[tauri::command]
pub async fn plan_login(state: St<'_>, id: String) -> AppResult<PlanAccount> {
    let kind = kind_of(&state, &id)?;
    let account = account_of(&state, kind, &id);
    let before = probe(&state, kind, &id).await;
    let hint = before.email.clone().filter(|_| !before.shared);
    sign_in(kind, &account, hint.as_deref()).await?;
    forget_identity(&id);
    let after = probe(&state, kind, &id).await;
    if after.status.signed_in && before.status.connected {
        let _ = state.db.delete_setting(&usage_key(&id));
        let name = carry_name(
            &before.name,
            before.email.as_deref(),
            after.status.email.as_deref(),
        );
        attach(&state, kind, &id, &account, &after.status, name).await?;
        return Ok(probe(&state, kind, &id).await);
    }
    Ok(after)
}

#[tauri::command]
pub async fn plan_pin(state: St<'_>, id: String) -> AppResult<PlanAccount> {
    let kind = kind_of(&state, &id)?;
    let mut row = state
        .db
        .get_provider(&id)
        .map_err(|_| AppError::not_found("That account isn't connected."))?;
    if own_profile(&state, &row) {
        return Err(AppError::invalid(
            "This account already has its own sign-in.",
        ));
    }
    let bound = header(&row, EMAIL_KEY);
    let dir = profile_dir(&state, &id);
    make_private_dir(&dir)?;
    let account = Account {
        command: row.base_url.clone(),
        profile: Some(dir.clone()),
    };
    let outcome = async {
        sign_in(kind, &account, bound.as_deref()).await?;
        let st = status_of(kind, &account).await;
        if !st.signed_in {
            return Err(AppError::invalid(
                "Sign-in wasn't finished, so nothing was changed.",
            ));
        }
        if let (Some(b), Some(e)) = (&bound, &st.email)
            && !same(b, e)
        {
            return Err(AppError::invalid(format!(
                "You signed in as {e}, but this account is {b}. Nothing was changed."
            )));
        }
        Ok(st)
    }
    .await;
    match outcome {
        Ok(st) => {
            set_header(
                &mut row,
                PROFILE_KEY,
                Some(dir.to_string_lossy().into_owned()),
            );
            set_header(&mut row, EMAIL_KEY, st.email.clone().or(bound));
            state.db.upsert_provider(&row)?;
            let _ = state.db.delete_setting(&usage_key(&id));
            forget_identity(&id);
            Ok(probe(&state, kind, &id).await)
        }
        Err(e) => {
            sign_out(&state, kind, &account).await;
            let _ = std::fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn plan_rebind(state: St<'_>, id: String) -> AppResult<PlanAccount> {
    let kind = kind_of(&state, &id)?;
    forget_identity(&id);
    let before = probe(&state, kind, &id).await;
    let Some(now) = before.status.email.clone() else {
        return Err(AppError::invalid("Nobody is signed in right now."));
    };
    if email_taken(&state, kind, &id, &now) {
        return Err(AppError::invalid(format!(
            "{now} is already added here as another account."
        )));
    }
    let mut row = state.db.get_provider(&id)?;
    if let Some(name) = carry_name(&row.name, before.email.as_deref(), Some(&now)) {
        row.name = name;
    }
    set_header(&mut row, EMAIL_KEY, Some(now));
    state.db.upsert_provider(&row)?;
    Ok(probe(&state, kind, &id).await)
}

#[tauri::command]
pub fn plan_cancel_login() {
    claude_code::cancel_login();
    codex::cancel_login();
}

#[tauri::command]
pub async fn plan_remove(state: St<'_>, id: String) -> AppResult<()> {
    let kind = kind_of(&state, &id)?;
    let account = account_of(&state, kind, &id);
    match kind {
        PlanKind::ClaudeCode => claude_code::shutdown(),
        PlanKind::Codex => codex::shutdown(),
    }
    state.db.delete_provider(&id)?;
    let _ = state.db.delete_setting(&usage_key(&id));
    forget_identity(&id);
    if account.profile.as_deref().is_some_and(|d| ours(&state, d)) {
        sign_out(&state, kind, &account).await;
        let _ = std::fs::remove_dir_all(profile_dir(&state, &id));
    }
    Ok(())
}

#[tauri::command(async)]
pub fn plan_rename(state: St<'_>, id: String, name: String) -> AppResult<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::invalid("Give the account a name."));
    }
    let mut row = state.db.get_provider(&id)?;
    row.name = name.chars().take(60).collect();
    state.db.upsert_provider(&row)
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderSpend {
    pub provider_id: String,
    pub day: u64,
    pub week: u64,
}

#[tauri::command(async)]
pub fn usage_report(state: St<'_>, since: i64) -> AppResult<UsageReport> {
    usage::report(&state, since)
}

#[tauri::command(async)]
pub fn list_prices(state: St<'_>) -> AppResult<HashMap<String, ModelPrice>> {
    let known = state.db.list_models()?.into_iter().filter_map(|m| {
        let price = usage::list_price(m.provider_kind, &m.model_id)?;
        Some((format!("{}/{}", m.provider_id, m.model_id), price))
    });
    Ok(known.collect())
}

#[tauri::command(async)]
pub fn provider_spend(state: St<'_>) -> AppResult<Vec<ProviderSpend>> {
    let now = now_ms();
    let day_ago = now - 24 * 3600 * 1000;
    let mut out: Vec<ProviderSpend> = Vec::new();
    for (provider_id, at, usage) in state.db.usage_since(now - 7 * 24 * 3600 * 1000)? {
        let tokens = usage.input_tokens
            + usage.output_tokens
            + usage.cache_read_tokens
            + usage.cache_write_tokens;
        let slot = match out.iter_mut().find(|s| s.provider_id == provider_id) {
            Some(s) => s,
            None => {
                out.push(ProviderSpend {
                    provider_id,
                    day: 0,
                    week: 0,
                });
                out.last_mut().expect("just pushed")
            }
        };
        slot.week += tokens;
        if at >= day_ago {
            slot.day += tokens;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_account() {
        assert_eq!(
            email_in("Main - a.b@example.com").as_deref(),
            Some("a.b@example.com")
        );
        assert_eq!(email_in("Work"), None);
        assert!(same(" A@x.io", "a@X.io "));
        assert_eq!(
            carry_name("Main - a@x.io", Some("a@x.io"), Some("b@x.io")).as_deref(),
            Some("Main - b@x.io")
        );
        assert_eq!(carry_name("Work", Some("a@x.io"), Some("b@x.io")), None);
    }
}
