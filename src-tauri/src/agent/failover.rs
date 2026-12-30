use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::builder::MessageBuilder;
use super::{RunMode, persist, save, turn};
use crate::commands::plans;
use crate::db::providers::ProviderRow;
use crate::domain::{
    ApprovalMode, ArchitectConfig, Chat, ChatMode, Effort, Message, ModelInfo, ModelRef, Part,
    PlanUsage, ProviderKind, Role, SwitchWhy, UsageWindow,
};
use crate::error::{AppError, ErrorKind};
use crate::events::{AgentEvent, emit};
use crate::providers::{self, catalog};
use crate::state::AppState;
use crate::util::{new_id, now_ms};

const SETTING: &str = "limits";
const LOOK: Duration = Duration::from_secs(8);
const FRESH: i64 = 10 * 60_000;
const REST_PLAN: i64 = 15 * 60_000;
const REST_KEY: i64 = 3 * 60_000;

const GO_ON: &str = "You stopped in the middle of this. Carry on with the request above from exactly where you \
stopped. Work that is already done stays done: don't repeat it, don't start over, and don't mention the break.";

pub(super) fn carry_text(state: &AppState, chat: &Chat, now: &Message) -> &'static str {
    let moved = now.parts.iter().any(|p| matches!(p, Part::Switch { .. }));
    if !moved && spoke_last(state, now, &chat.model) {
        GO_ON
    } else {
        CARRY_ON
    }
}

pub const CARRY_ON: &str = "The model before you had to stop in the middle of this, and you take over. Carry on with \
the request above from exactly where it stopped. Work that is already done stays done: don't repeat it, don't \
start over, and don't mention the change.";

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SameService {
    #[default]
    Never,
    Listed,
    Last,
    First,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StandIn {
    pub provider_id: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct LimitRules {
    pub on: bool,
    pub order: Vec<StandIn>,
    pub same_service: SameService,
    pub full_at: u8,
    pub outages: bool,
    pub wait: bool,
    pub stay: bool,
}

impl Default for LimitRules {
    fn default() -> Self {
        Self {
            on: false,
            order: Vec::new(),
            same_service: SameService::Never,
            full_at: 100,
            outages: false,
            wait: false,
            stay: false,
        }
    }
}

impl LimitRules {
    fn mark(&self) -> f64 {
        f64::from(self.full_at.clamp(50, 100)) / 100.0
    }
}

pub fn rules(state: &AppState) -> LimitRules {
    state
        .db
        .get_setting(SETTING)
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn set_rules(state: &AppState, mut next: LimitRules) -> crate::error::AppResult<LimitRules> {
    let first = state.db.get_setting::<LimitRules>(SETTING)?.is_none();
    if first && next.on && next.order.is_empty() {
        next.order = state
            .db
            .list_providers()?
            .into_iter()
            .filter(|p| p.enabled && catalog::is_plan(p.kind))
            .map(|p| StandIn {
                provider_id: p.id,
                model_id: None,
                effort: None,
            })
            .collect();
    }
    let mut seen: Vec<StandIn> = Vec::new();
    for s in next.order {
        if !seen
            .iter()
            .any(|x| x.provider_id == s.provider_id && x.model_id == s.model_id)
        {
            seen.push(s);
        }
    }
    next.order = seen;
    next.full_at = next.full_at.clamp(50, 100);
    state.db.set_setting(SETTING, &next)?;
    Ok(next)
}

static RESTING: LazyLock<Mutex<HashMap<(String, String), i64>>> = LazyLock::new(Mutex::default);

fn resting() -> std::sync::MutexGuard<'static, HashMap<(String, String), i64>> {
    RESTING.lock().unwrap_or_else(|p| p.into_inner())
}

fn rest(model: &ModelRef, until: i64) {
    resting().insert((model.provider_id.clone(), model.model_id.clone()), until);
}

fn rests(model: &ModelRef, now: i64) -> bool {
    let mut all = resting();
    all.retain(|_, until| *until > now);
    all.contains_key(&(model.provider_id.clone(), model.model_id.clone()))
}

fn rests_until(model: &ModelRef, now: i64) -> Option<i64> {
    resting()
        .get(&(model.provider_id.clone(), model.model_id.clone()))
        .copied()
        .filter(|until| *until > now)
}

pub fn rested(provider_id: &str) {
    resting().retain(|(id, _), _| id != provider_id);
}

fn on_your_computer(kind: ProviderKind) -> bool {
    matches!(kind, ProviderKind::Ollama | ProviderKind::Local)
}

fn same_service(a: &ProviderRow, b: &ProviderRow) -> bool {
    a.kind == b.kind
        && match a.kind {
            ProviderKind::OpenaiCompat => a.base_url == b.base_url,
            ProviderKind::Ollama | ProviderKind::Local | ProviderKind::Acp => false,
            _ => true,
        }
}

fn counts(window: &str, model: &str) -> bool {
    window
        .strip_prefix("This week, ")
        .is_none_or(|only| model.to_lowercase().contains(&only.to_lowercase()))
}

fn is_full(usage: &PlanUsage, model: &str, mark: f64, now: i64) -> bool {
    let over = |at: Option<i64>| at.is_some_and(|s| s * 1000 <= now);
    if usage.status == "rejected" && usage.windows.iter().all(|w| w.used < 1.0) {
        return fullest(usage).is_none_or(|w| !over(w.resets_at));
    }
    usage
        .windows
        .iter()
        .any(|w| w.used >= mark && counts(&w.label, model) && !over(w.resets_at))
}

fn fullest(usage: &PlanUsage) -> Option<&UsageWindow> {
    usage
        .windows
        .iter()
        .max_by(|a, b| a.used.total_cmp(&b.used))
}

fn free_at(usage: &PlanUsage, model: &str, now: i64) -> Option<i64> {
    let full: Vec<&UsageWindow> = usage
        .windows
        .iter()
        .filter(|w| w.used >= 1.0 && counts(&w.label, model))
        .collect();
    let unsure = usage.status == "rejected" && usage.windows.iter().all(|w| w.used < 1.0);
    let held = if unsure {
        fullest(usage).into_iter().collect()
    } else {
        full
    };
    held.into_iter()
        .filter_map(|w| w.resets_at)
        .map(|s| s * 1000 + 60_000)
        .max()
        .filter(|at| *at > now)
}

const FAMILIES: [&str; 8] = [
    "fable", "opus", "sonnet", "haiku", "mini", "nano", "flash", "pro",
];

fn family(m: &ModelInfo) -> Option<&'static str> {
    let name = format!("{} {}", m.label, m.model_id).to_lowercase();
    FAMILIES.into_iter().find(|f| {
        name.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| w == *f)
    })
}

fn closest<'a>(from: Option<&ModelInfo>, list: &[&'a ModelInfo]) -> Option<&'a ModelInfo> {
    if let Some(from) = from {
        let twin = list
            .iter()
            .find(|m| m.model_id == from.model_id)
            .or_else(|| {
                list.iter()
                    .find(|m| m.label.eq_ignore_ascii_case(&from.label))
            });
        if let Some(m) = twin {
            return Some(m);
        }
    }
    let kin = from.and_then(family);
    let rank = |m: &ModelInfo| {
        (
            !m.caps.tools,
            m.older,
            kin.is_none() || family(m) != kin,
            !m.favorite,
        )
    };
    list.iter().copied().min_by_key(|m| rank(m))
}

fn in_order<'a>(
    rules: &'a LimitRules,
    from: &ProviderRow,
    rows: &[ProviderRow],
) -> Vec<(&'a StandIn, ProviderRow)> {
    let listed = rules.order.iter().filter_map(|s| {
        let row = rows.iter().find(|r| r.id == s.provider_id && r.enabled)?;
        Some((s, row.clone()))
    });
    if rules.same_service == SameService::Listed {
        return listed.collect();
    }
    let (same, other): (Vec<_>, Vec<_>) =
        listed.partition(|(_, r)| r.id != from.id && same_service(from, r));
    match rules.same_service {
        SameService::Never => {
            let mut used: Vec<ProviderRow> = Vec::new();
            let mut other = other;
            other.retain(|(_, r)| {
                let twin = used.iter().any(|u| u.id != r.id && same_service(u, r));
                used.push(r.clone());
                !twin
            });
            other
        }
        SameService::Last | SameService::Listed => other.into_iter().chain(same).collect(),
        SameService::First => same.into_iter().chain(other).collect(),
    }
}

#[derive(Debug, Clone)]
struct Next {
    row: ProviderRow,
    info: ModelInfo,
    effort: Option<Effort>,
}

impl Next {
    fn model(&self) -> ModelRef {
        ModelRef {
            provider_id: self.row.id.clone(),
            model_id: self.info.model_id.clone(),
        }
    }

    fn name(&self) -> String {
        named(&self.info.label, &self.row.name)
    }
}

fn named(model: &str, account: &str) -> String {
    format!("{model} on {account}")
}

pub(super) fn name_of(state: &AppState, m: &ModelRef) -> String {
    let models = state.db.list_models().unwrap_or_default();
    let label = models
        .iter()
        .find(|x| x.provider_id == m.provider_id && x.model_id == m.model_id)
        .map_or_else(
            || catalog::pretty_label(&m.model_id),
            |info| info.label.clone(),
        );
    match state.db.get_provider(&m.provider_id) {
        Ok(p) => named(&label, &p.name),
        Err(_) => label,
    }
}

fn options(state: &AppState, rules: &LimitRules, from: &ModelRef) -> Vec<Next> {
    let (Ok(source), Ok(rows), Ok(models)) = (
        state.db.get_provider(&from.provider_id),
        state.db.list_providers(),
        state.db.list_models(),
    ) else {
        return Vec::new();
    };
    if on_your_computer(source.kind) {
        return Vec::new();
    }
    let find = |m: &ModelRef| {
        models
            .iter()
            .find(|x| x.provider_id == m.provider_id && x.model_id == m.model_id)
    };
    let was = find(from);
    in_order(rules, &source, &rows)
        .into_iter()
        .filter_map(|(want, row)| {
            let own: Vec<&ModelInfo> = models.iter().filter(|m| m.provider_id == row.id).collect();
            let info = match &want.model_id {
                Some(id) => own.into_iter().find(|m| &m.model_id == id),
                None if row.id == from.provider_id => None,
                None => closest(was, &own),
            }?;
            let next = Next {
                info: info.clone(),
                effort: want.effort,
                row,
            };
            (next.model() != *from).then_some(next)
        })
        .collect()
}

fn out(state: &AppState, model: &ModelRef, label: &str, mark: f64) -> bool {
    rests(model, now_ms())
        || plans::saved_usage(state, &model.provider_id)
            .is_some_and(|u| is_full(&u, &format!("{label} {}", model.model_id), mark, now_ms()))
}

fn has_way_in(state: &AppState, row: &ProviderRow) -> bool {
    match row.kind {
        ProviderKind::Anthropic | ProviderKind::Openai | ProviderKind::Gemini => state
            .provider_config(&row.id)
            .is_ok_and(|c| c.api_key.is_some()),
        _ => true,
    }
}

fn first_free(
    state: &AppState,
    rules: &LimitRules,
    options: &[Next],
    empty: bool,
    skip: impl Fn(&Next) -> bool,
) -> Option<Next> {
    let marks = [Some(rules.mark()), empty.then_some(1.0)];
    marks.into_iter().flatten().find_map(|mark| {
        options
            .iter()
            .find(|n| {
                !skip(n)
                    && !out(state, &n.model(), &n.info.label, mark)
                    && has_way_in(state, &n.row)
            })
            .cloned()
    })
}

pub fn stand_in(state: &AppState, model: &ModelRef) -> Option<ModelRef> {
    let rules = rules(state);
    let label = name_of(state, model);
    if !rules.on || !out(state, model, &label, rules.mark()) {
        return None;
    }
    let empty = out(state, model, &label, 1.0);
    first_free(state, &rules, &options(state, &rules, model), empty, |_| {
        false
    })
    .map(|n| n.model())
}

pub fn available(state: &AppState, model: &ModelRef) -> ModelRef {
    let asks = |m: &ModelRef| {
        state
            .db
            .get_provider(&m.provider_id)
            .is_ok_and(|p| p.kind != ProviderKind::Acp)
    };
    stand_in(state, model)
        .filter(asks)
        .unwrap_or_else(|| model.clone())
}

pub fn says_limit(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "usage limit",
        "rate limit",
        "rate_limit",
        "limit reached",
        "out of extra usage",
        "insufficient_quota",
        "exceeded your current quota",
        "quota exceeded",
        "resource_exhausted",
        "resource has been exhausted",
        "credit balance is too low",
    ]
    .iter()
    .any(|s| t.contains(s))
        || t.contains("limit")
            && (t.contains("you've hit your") || t.contains("you've reached your"))
}

fn is_outage(e: &AppError) -> bool {
    let code = e.message.split(' ').next().and_then(|w| {
        w.parse::<u16>()
            .ok()
            .filter(|n| w.len() == 3 && *n >= 500 && *n < 600)
    });
    e.kind == ErrorKind::Network
        || code.is_some()
        || e.message.starts_with("Could not connect")
        || e.message.starts_with("The provider took too long")
}

fn reason(e: &AppError, rules: &LimitRules) -> Option<SwitchWhy> {
    match e.kind {
        ErrorKind::Limit => Some(SwitchWhy::Limit),
        ErrorKind::Cancelled => None,
        _ if rules.outages && is_outage(e) => Some(SwitchWhy::Down),
        _ => None,
    }
}

fn could_be_full(e: &AppError) -> bool {
    matches!(e.kind, ErrorKind::Provider | ErrorKind::Network)
}

pub fn wait_until(state: &AppState, chat: &Chat, e: &AppError) -> Option<i64> {
    let rules = rules(state);
    let planned = crate::planned::is_planned(state, &chat.id).is_some();
    if !(rules.on && rules.wait || planned) || e.kind == ErrorKind::Cancelled {
        return None;
    }
    let own = name_of(state, &chat.model);
    if e.kind != ErrorKind::Limit && !out(state, &chat.model, &own, 1.0) {
        return None;
    }
    let now = now_ms();
    let when = |m: &ModelRef, label: &str| {
        plans::saved_usage(state, &m.provider_id)
            .and_then(|u| free_at(&u, &format!("{label} {}", m.model_id), now))
            .or_else(|| rests_until(m, now))
    };
    let others = if rules.on {
        options(state, &rules, &chat.model)
    } else {
        Vec::new()
    };
    others
        .iter()
        .filter_map(|n| when(&n.model(), &n.info.label))
        .chain(when(&chat.model, &own))
        .min()
}

pub fn full_until(state: &AppState, model: &ModelRef, now: i64) -> Option<i64> {
    let label = format!("{} {}", name_of(state, model), model.model_id);
    plans::saved_usage(state, &model.provider_id)
        .and_then(|u| free_at(&u, &label, now))
        .or_else(|| rests_until(model, now))
}

fn soonest_reset(usage: &PlanUsage, now: i64) -> Option<i64> {
    usage
        .windows
        .iter()
        .filter_map(|w| w.resets_at)
        .map(|s| s * 1000 + 60_000)
        .filter(|at| *at > now)
        .min()
}

pub fn next_reset(state: &AppState, model: &ModelRef, now: i64) -> Option<i64> {
    full_until(state, model, now).or_else(|| {
        plans::saved_usage(state, &model.provider_id).and_then(|u| soonest_reset(&u, now))
    })
}

fn is_bare(b: &MessageBuilder) -> bool {
    b.msg.parts.iter().all(|p| match p {
        Part::Switch { .. } => true,
        Part::Thinking { .. } => true,
        Part::Text { text } => text.trim().is_empty(),
        _ => false,
    })
}

fn take_over(chat: &mut Chat, mode: &RunMode, failed: &ModelRef, next: &Next) {
    let to = next.model();
    let gone = |m: &ModelRef| {
        m.provider_id == failed.provider_id
            && (to.provider_id != failed.provider_id || m.model_id == failed.model_id)
    };
    let planning = chat.mode == ChatMode::Architect && matches!(mode, RunMode::Normal);
    if planning {
        let (planner, planner_effort) = match &chat.architect_config {
            Some(c) => (c.planner.clone(), c.planner_effort),
            None => (failed.clone(), Effort::High),
        };
        if gone(&planner) {
            chat.architect_config = Some(ArchitectConfig {
                planner: to.clone(),
                planner_effort: next.effort.unwrap_or(planner_effort),
            });
        }
    }
    if gone(&chat.model) || !planning {
        chat.model = to;
        chat.effort = catalog::clamp_effort(next.effort.unwrap_or(chat.effort), &next.info.efforts);
        if chat.mode == ChatMode::Native && !next.row.kind.runs_itself() {
            chat.mode = ChatMode::Agent;
        }
    }
    let only_looks = matches!(mode, RunMode::Plan | RunMode::Review(_))
        || matches!(chat.mode, ChatMode::Ask | ChatMode::Plan);
    if next.row.kind == ProviderKind::Acp && only_looks {
        chat.approval_mode = ApprovalMode::Ask;
    }
}

pub(super) struct Relay {
    rules: LimitRules,
    tried: Vec<ModelRef>,
    why: Option<SwitchWhy>,
}

impl Relay {
    pub fn new(state: &AppState, chat: &Chat) -> Option<Self> {
        let rules = rules(state);
        let order = || {
            state
                .db
                .last_request(&chat.id)
                .is_ok_and(|m| m.is_some_and(|m| crate::media::is_order(&m)))
        };
        (rules.on && !rules.order.is_empty() && !chat.media && !order()).then_some(Self {
            rules,
            tried: Vec::new(),
            why: None,
        })
    }

    pub async fn before(
        &mut self,
        state: &Arc<AppState>,
        app: &AppHandle,
        chat: &mut Chat,
        b: &mut MessageBuilder,
        mode: &mut RunMode,
        cancel: &CancellationToken,
    ) {
        let planner = chat
            .architect_config
            .as_ref()
            .filter(|_| chat.mode == ChatMode::Architect && matches!(mode, RunMode::Normal))
            .map(|c| c.planner.clone());
        let first = planner.unwrap_or_else(|| chat.model.clone());
        let label = name_of(state, &first);
        if !out(state, &first, &label, self.rules.mark()) {
            return;
        }
        look_again(
            state,
            app,
            std::slice::from_ref(&first.provider_id),
            now_ms() - FRESH / 2,
            cancel,
        )
        .await;
        if !out(state, &first, &label, self.rules.mark()) {
            return;
        }
        let why = if out(state, &first, &label, 1.0) {
            SwitchWhy::Limit
        } else {
            SwitchWhy::Reserve
        };
        self.go(state, app, chat, b, mode, first, why, cancel).await;
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn after(
        &mut self,
        state: &Arc<AppState>,
        app: &AppHandle,
        chat: &mut Chat,
        b: &mut MessageBuilder,
        mode: &mut RunMode,
        e: &AppError,
        cancel: &CancellationToken,
    ) -> bool {
        if cancel.is_cancelled() || e.kind == ErrorKind::Cancelled {
            return false;
        }
        let failed = ModelRef {
            provider_id: b
                .msg
                .provider_id
                .clone()
                .unwrap_or_else(|| chat.model.provider_id.clone()),
            model_id: b
                .msg
                .model
                .clone()
                .unwrap_or_else(|| chat.model.model_id.clone()),
        };
        log::info!("a run stopped: {}", e.message);
        let kind = state.db.get_provider(&failed.provider_id).map(|p| p.kind);
        let plan = kind.is_ok_and(catalog::is_plan);
        let mut fresh = reason(e, &self.rules);
        if plan && (fresh == Some(SwitchWhy::Limit) || could_be_full(e)) {
            look_again(
                state,
                app,
                std::slice::from_ref(&failed.provider_id),
                now_ms(),
                cancel,
            )
            .await;
        }
        let empty = out(state, &failed, &name_of(state, &failed), 1.0);
        if plan && empty && fresh.is_none() && could_be_full(e) {
            fresh = Some(SwitchWhy::Limit);
        }
        let Some(why) = fresh.or(self.why.filter(|_| is_bare(b))) else {
            return false;
        };
        if !empty {
            rest(&failed, now_ms() + if plan { REST_PLAN } else { REST_KEY });
        }
        self.go(state, app, chat, b, mode, failed, why, cancel)
            .await
    }

    fn left(&self, state: &AppState) -> Vec<Next> {
        let Some(first) = self.tried.first() else {
            return Vec::new();
        };
        let used: Vec<ProviderRow> = self
            .tried
            .iter()
            .filter_map(|m| state.db.get_provider(&m.provider_id).ok())
            .collect();
        let twin = |row: &ProviderRow| used.iter().any(|u| u.id != row.id && same_service(u, row));
        let mut all = options(state, &self.rules, first);
        all.retain(|n| {
            !self.tried.contains(&n.model())
                && (self.rules.same_service != SameService::Never || !twin(&n.row))
        });
        all
    }

    #[allow(clippy::too_many_arguments)]
    async fn go(
        &mut self,
        state: &Arc<AppState>,
        app: &AppHandle,
        chat: &mut Chat,
        b: &mut MessageBuilder,
        mode: &mut RunMode,
        failed: ModelRef,
        why: SwitchWhy,
        cancel: &CancellationToken,
    ) -> bool {
        self.tried.push(failed.clone());
        let options = self.left(state);
        if options.is_empty() {
            return false;
        }
        turn::notice(
            app,
            &chat.id,
            Some("Looking for the next one in your list.".into()),
        );
        let ids: Vec<String> = options.iter().map(|n| n.row.id.clone()).collect();
        look_again(state, app, &ids, now_ms() - FRESH, cancel).await;
        let found = loop {
            if cancel.is_cancelled() {
                break None;
            }
            let empty = why != SwitchWhy::Reserve;
            let next = first_free(state, &self.rules, &options, empty, |n| {
                self.tried.contains(&n.model())
            });
            let Some(next) = next else { break None };
            self.tried.push(next.model());
            match plans::ensure_identity(state, &next.row.id).await {
                Ok(()) => break Some(next),
                Err(e) => log::warn!("skipped {}: {}", next.row.id, e.message),
            }
        };
        turn::notice(app, &chat.id, None);
        let Some(next) = found else { return false };
        self.why = Some(why);
        hand_over(state, app, chat, b, mode, &failed, &next, why);
        if self.rules.stay
            && let Ok(mut saved) = state.db.get_chat(&chat.id)
            && saved.model == failed
        {
            saved.model = next.model();
            saved.effort = chat.effort;
            saved.mode = chat.mode;
            if state.db.update_chat(&saved).is_ok() {
                saved.status = state.runs.status(&saved.id);
                emit(app, AgentEvent::ChatUpdated { chat: saved });
            }
        }
        true
    }
}

async fn look_again(
    state: &Arc<AppState>,
    app: &AppHandle,
    ids: &[String],
    older_than: i64,
    cancel: &CancellationToken,
) {
    let mut seen = std::collections::HashSet::new();
    let stale = ids
        .iter()
        .filter(|id| seen.insert(*id))
        .filter(|id| {
            state
                .db
                .get_provider(id)
                .is_ok_and(|p| catalog::is_plan(p.kind))
        })
        .filter(|id| plans::saved_usage(state, id).is_none_or(|u| u.checked_at < older_than))
        .map(|id| plans::refresh_usage(state.clone(), app.clone(), id.clone()));
    let all = futures_util::future::join_all(stale);
    tokio::select! {
        _ = cancel.cancelled() => {}
        _ = tokio::time::timeout(LOOK, all) => {}
    }
}

fn spoke_last(state: &AppState, now: &Message, model: &ModelRef) -> bool {
    let list = state.db.list_messages(&now.chat_id).unwrap_or_default();
    list.iter()
        .rfind(|m| m.role == Role::Assistant && m.id != now.id)
        .is_some_and(|m| {
            m.provider_id.as_ref() == Some(&model.provider_id)
                && m.model.as_ref() == Some(&model.model_id)
        })
}

#[allow(clippy::too_many_arguments)]
fn hand_over(
    state: &Arc<AppState>,
    app: &AppHandle,
    chat: &mut Chat,
    b: &mut MessageBuilder,
    mode: &mut RunMode,
    failed: &ModelRef,
    next: &Next,
    why: SwitchWhy,
) {
    providers::claude_code::forget(&chat.id);
    providers::codex::end_run(&chat.id);
    b.seal();
    let to = next.model();
    let first = b.msg.parts.iter().find_map(|p| match p {
        Part::Switch { from, why, .. } => Some((from.clone(), *why)),
        _ => None,
    });
    if is_bare(b) {
        let known = first.is_none() && spoke_last(state, &b.msg, &to);
        let (from, why) = first.unwrap_or_else(|| (name_of(state, failed), why));
        b.msg.parts = match known {
            true => Vec::new(),
            false => vec![Part::Switch {
                from,
                to: next.name(),
                why,
            }],
        };
        b.msg.usage = None;
        b.msg.model = Some(to.model_id);
        b.msg.provider_id = Some(to.provider_id);
        *b = MessageBuilder::new(b.msg.clone());
    } else {
        persist(state, b);
        emit(
            app,
            AgentEvent::MessageSaved {
                chat_id: chat.id.clone(),
                message: b.msg.clone(),
            },
        );
        if let RunMode::Review(ids) = mode {
            ids.push(b.msg.id.clone());
        }
        let created_at = now_ms().max(b.msg.created_at + 1);
        *b = MessageBuilder::new(Message {
            id: new_id(),
            chat_id: chat.id.clone(),
            role: Role::Assistant,
            parts: vec![Part::Switch {
                from: name_of(state, failed),
                to: next.name(),
                why,
            }],
            model: Some(to.model_id),
            provider_id: Some(to.provider_id),
            usage: None,
            created_at,
            duration_ms: None,
        });
    }
    save(state, app, b);
    let _ = state.db.set_active_run(&b.msg);
    if matches!(mode, RunMode::Wake) {
        *mode = RunMode::Normal;
    }
    take_over(chat, mode, failed, next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ModelCaps, UsageWindow};

    fn row(id: &str, kind: ProviderKind) -> ProviderRow {
        ProviderRow {
            id: id.into(),
            kind,
            name: id.to_uppercase(),
            base_url: String::new(),
            headers: Vec::new(),
            enabled: true,
        }
    }

    fn info(provider: &str, kind: ProviderKind, id: &str, label: &str) -> ModelInfo {
        ModelInfo {
            provider_id: provider.into(),
            provider_kind: kind,
            model_id: id.into(),
            label: label.into(),
            context_window: 200_000,
            max_output: None,
            caps: ModelCaps {
                tools: true,
                thinking: true,
                vision: true,
            },
            efforts: vec![Effort::Low, Effort::Medium, Effort::High],
            price: None,
            custom: None,
            favorite: false,
            older: false,
            max_context: None,
        }
    }

    fn want(id: &str) -> StandIn {
        StandIn {
            provider_id: id.into(),
            model_id: None,
            effort: None,
        }
    }

    fn window(label: &str, used: f64, resets_at: Option<i64>) -> UsageWindow {
        UsageWindow {
            label: label.into(),
            used,
            resets_at,
            resets: None,
        }
    }

    fn plans() -> (Vec<ProviderRow>, LimitRules) {
        use ProviderKind::{ClaudeCode, Codex, Ollama};
        let mut away = row("away", Codex);
        away.enabled = false;
        let rows = vec![
            row("c1", ClaudeCode),
            row("c2", ClaudeCode),
            row("gpt", Codex),
            row("own", Ollama),
            away,
        ];
        let rules = LimitRules {
            on: true,
            order: ["c1", "c2", "away", "gpt", "own", "gone"]
                .map(want)
                .to_vec(),
            ..Default::default()
        };
        (rows, rules)
    }

    fn ids(rules: &LimitRules, from: &ProviderRow, rows: &[ProviderRow]) -> Vec<String> {
        in_order(rules, from, rows)
            .into_iter()
            .map(|(_, r)| r.id)
            .collect()
    }

    #[test]
    fn another_account_of_the_same_service_is_a_choice_of_its_own() {
        let (rows, mut rules) = plans();
        assert_eq!(rules.same_service, SameService::Never);
        assert_eq!(ids(&rules, &rows[0], &rows), ["c1", "gpt", "own"]);
        assert_eq!(ids(&rules, &rows[2], &rows), ["c1", "gpt", "own"]);
        rules.same_service = SameService::Listed;
        assert_eq!(ids(&rules, &rows[0], &rows), ["c1", "c2", "gpt", "own"]);
        assert_eq!(ids(&rules, &rows[2], &rows), ["c1", "c2", "gpt", "own"]);
        rules.same_service = SameService::First;
        assert_eq!(ids(&rules, &rows[0], &rows), ["c2", "c1", "gpt", "own"]);
        rules.same_service = SameService::Last;
        assert_eq!(ids(&rules, &rows[0], &rows), ["c1", "gpt", "own", "c2"]);
    }

    #[test]
    fn the_closest_model_is_the_same_one_then_its_family() {
        use ProviderKind::{Anthropic, ClaudeCode, Codex, Ollama};
        let from = info("c1", ClaudeCode, "sonnet", "Claude Sonnet 5.6");
        let pick = |list: &[ModelInfo]| {
            closest(Some(&from), &list.iter().collect::<Vec<_>>()).map(|m| m.model_id.clone())
        };
        let plan = [
            info("c2", ClaudeCode, "opus", "Claude Opus 5.6"),
            info("c2", ClaudeCode, "sonnet", "Claude Sonnet 5.6"),
        ];
        assert_eq!(pick(&plan).as_deref(), Some("sonnet"));
        let key = [
            info("a", Anthropic, "claude-opus-5-6", "Claude Opus 5.6"),
            info("a", Anthropic, "claude-sonnet-5-6", "Claude Sonnet 5.6"),
        ];
        assert_eq!(pick(&key).as_deref(), Some("claude-sonnet-5-6"));
        let mut old = info("a", Anthropic, "claude-sonnet-4", "Claude Sonnet 4");
        old.older = true;
        let kin = [
            info("a", Anthropic, "claude-opus-5-5", "Claude Opus 5.5"),
            old,
            info("a", Anthropic, "claude-sonnet-5-5", "Claude Sonnet 5.5"),
        ];
        assert_eq!(pick(&kin).as_deref(), Some("claude-sonnet-5-5"));
        let mut liked = info("g", Codex, "gpt-b", "GPT B");
        liked.favorite = true;
        let other = [info("g", Codex, "gpt-a", "GPT A"), liked];
        assert_eq!(pick(&other).as_deref(), Some("gpt-b"));
        let mut plain = info("o", Ollama, "tiny", "tiny");
        plain.caps.tools = false;
        let local = [plain, info("o", Ollama, "qwen", "qwen")];
        assert_eq!(pick(&local).as_deref(), Some("qwen"));
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn a_limit_for_one_model_leaves_the_others_free() {
        let usage = PlanUsage::from_windows(vec![
            window("This session", 0.4, None),
            window("This week", 0.91, Some(2_000)),
            window("This week, Opus", 1.0, Some(9_000)),
        ]);
        assert!(is_full(&usage, "Claude Opus 5.6 on Main opus", 1.0, 0));
        assert!(!is_full(&usage, "Claude Sonnet 5.6 sonnet", 1.0, 0));
        assert!(is_full(&usage, "Claude Sonnet 5.6 sonnet", 0.9, 0));
        assert!(!is_full(&usage, "opus", 1.0, 9_000_000));
        assert_eq!(free_at(&usage, "opus", 0), Some(9_060_000));
        assert_eq!(free_at(&usage, "sonnet", 0), None);
        assert_eq!(free_at(&usage, "opus", 9_060_000), None);
        let unsure = PlanUsage {
            status: "rejected".into(),
            windows: vec![window("This session", 0.7, None)],
            checked_at: 0,
        };
        assert!(is_full(&unsure, "sonnet", 1.0, 0));
        assert_eq!(free_at(&unsure, "sonnet", 0), None);
    }

    #[test]
    fn limits_are_told_apart_from_other_errors() {
        for said in [
            "You've hit your usage limit. Upgrade to Pro",
            "You've hit your limit \u{b7} resets 3pm",
            "5-hour limit reached \u{2219} resets 3pm",
            "Your credit balance is too low to access the Anthropic API.",
            "429 Rate limit reached for requests",
        ] {
            assert!(says_limit(said), "{said}");
            assert_eq!(AppError::refused(said).kind, ErrorKind::Limit);
        }
        for said in [
            "The model hit the output limit",
            "prompt is too long: 210000 tokens > 200000 maximum",
            "You've hit your stride",
        ] {
            assert!(!says_limit(said), "{said}");
        }
        let mut rules = LimitRules::default();
        let down = AppError::provider("529 Overloaded");
        assert_eq!(reason(&down, &rules), None);
        rules.outages = true;
        assert_eq!(reason(&down, &rules), Some(SwitchWhy::Down));
        assert_eq!(reason(&AppError::provider("400 bad request"), &rules), None);
        let stopped = AppError::new(ErrorKind::Cancelled, "Stopped");
        assert_eq!(reason(&stopped, &rules), None);
    }

    fn chat(mode: ChatMode) -> Chat {
        serde_json::from_value(serde_json::json!({
            "id": "c", "title": "t", "projectIds": [], "model": { "providerId": "c1", "modelId": "opus" },
            "effort": "max", "approvalMode": "full_auto", "mode": mode, "pinned": false, "media": false,
            "updatedAt": 0, "status": "idle"
        }))
        .unwrap()
    }

    fn next(kind: ProviderKind) -> Next {
        Next {
            row: row("n", kind),
            info: info("n", kind, "m", "M"),
            effort: None,
        }
    }

    #[test]
    fn the_next_model_gets_a_mode_and_effort_it_can_do() {
        let failed = ModelRef {
            provider_id: "c1".into(),
            model_id: "opus".into(),
        };
        let mut c = chat(ChatMode::Native);
        take_over(
            &mut c,
            &RunMode::Normal,
            &failed,
            &next(ProviderKind::Codex),
        );
        assert_eq!((c.mode, c.effort), (ChatMode::Native, Effort::High));
        assert_eq!(c.model.provider_id, "n");

        let mut c = chat(ChatMode::Native);
        take_over(
            &mut c,
            &RunMode::Normal,
            &failed,
            &next(ProviderKind::Ollama),
        );
        assert_eq!(c.mode, ChatMode::Agent);

        let mut c = chat(ChatMode::Ask);
        take_over(&mut c, &RunMode::Normal, &failed, &next(ProviderKind::Acp));
        assert_eq!(c.approval_mode, ApprovalMode::Ask);
    }

    #[test]
    fn nothing_switches_until_it_is_turned_on() {
        let root = std::env::temp_dir().join(format!("zown-limits-{}", new_id()));
        std::fs::create_dir_all(&root).unwrap();
        let state = AppState::new(root.join("data")).unwrap();
        for (i, kind) in [
            ("t-main", ProviderKind::ClaudeCode),
            ("t-gpt", ProviderKind::Codex),
            ("t-two", ProviderKind::ClaudeCode),
        ] {
            state.db.upsert_provider(&row(i, kind)).unwrap();
            state
                .db
                .replace_models(i, &[info(i, kind, "m", "M")])
                .unwrap();
        }
        let full = PlanUsage::from_windows(vec![window(
            "This session",
            1.0,
            Some(now_ms() / 1000 + 3600),
        )]);
        state.db.set_setting("plan.usage.t-main", &full).unwrap();
        let model = ModelRef {
            provider_id: "t-main".into(),
            model_id: "m".into(),
        };
        let limit = AppError::refused("You've hit your usage limit.");
        let mut c = chat(ChatMode::Agent);
        c.model = model.clone();

        assert_eq!(rules(&state), LimitRules::default());
        assert_eq!(stand_in(&state, &model), None);
        assert_eq!(available(&state, &model), model);
        assert_eq!(wait_until(&state, &c, &limit), None);
        assert!(Relay::new(&state, &c).is_none());

        let set = set_rules(
            &state,
            LimitRules {
                on: true,
                ..Default::default()
            },
        )
        .unwrap();
        let ids: Vec<&str> = set.order.iter().map(|s| s.provider_id.as_str()).collect();
        assert_eq!(ids.len(), 3);
        assert_eq!(stand_in(&state, &model).unwrap().provider_id, "t-gpt");
        let mut relay = Relay::new(&state, &c).unwrap();
        let left =
            |r: &Relay| -> Vec<String> { r.left(&state).into_iter().map(|n| n.row.id).collect() };
        relay.tried.push(model.clone());
        assert_eq!(left(&relay), ["t-gpt"]);
        relay.tried.push(ModelRef {
            provider_id: "t-gpt".into(),
            model_id: "m".into(),
        });
        assert!(left(&relay).is_empty());
        relay.rules.same_service = SameService::Last;
        assert_eq!(left(&relay), ["t-two"]);
        assert_eq!(wait_until(&state, &c, &limit), None);

        let waiting = LimitRules {
            wait: true,
            order: Vec::new(),
            ..set
        };
        assert!(set_rules(&state, waiting).unwrap().order.is_empty());
        assert_eq!(stand_in(&state, &model), None);
        assert!(wait_until(&state, &c, &limit).is_some_and(|at| at > now_ms()));
        drop(state);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_planner_can_be_replaced_without_the_builder() {
        let failed = ModelRef {
            provider_id: "p".into(),
            model_id: "plan".into(),
        };
        let mut c = chat(ChatMode::Architect);
        c.architect_config = Some(ArchitectConfig {
            planner: failed.clone(),
            planner_effort: Effort::High,
        });
        take_over(
            &mut c,
            &RunMode::Normal,
            &failed,
            &next(ProviderKind::Codex),
        );
        assert_eq!(c.architect_config.unwrap().planner.provider_id, "n");
        assert_eq!(c.model.provider_id, "c1");
    }
}
