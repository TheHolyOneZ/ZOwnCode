mod logs;
mod price;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use ts_rs::TS;

use crate::db::providers::ProviderRow;
use crate::db::stats::SLOT_MS;
use crate::domain::{ModelInfo, ModelPrice, Project, ProviderKind, Usage};
use crate::error::AppResult;
use crate::providers::{catalog, claude_code as cc, logins};
use crate::state::AppState;
use logs::{Cache, Entry, Tool};
use price::{Costs, Tokens};

#[derive(Debug, Clone, Copy, Serialize, TS, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UsageTool {
    Claude,
    Codex,
    Gemini,
    App,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UsageSource {
    pub id: String,
    pub name: String,
    pub tool: UsageTool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    pub sessions: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UsageSlot {
    #[ts(type = "number")]
    pub at: i64,
    pub source: String,
    pub model: String,
    pub label: String,
    pub replies: u32,
    pub usage: Usage,
    pub cost: Costs,
    pub priced: bool,
    pub paid: bool,
    pub whole_day: bool,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UsageReport {
    pub slots: Vec<UsageSlot>,
    pub sources: Vec<UsageSource>,
    pub chats: Vec<ChatUse>,
    pub work: Vec<WorkSpan>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChatUse {
    #[ts(type = "number")]
    pub at: i64,
    pub chat_id: String,
    pub replies: u32,
    pub usage: Usage,
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkSpan {
    #[ts(type = "number")]
    pub at: i64,
    #[ts(type = "number")]
    pub ms: u64,
    pub source: String,
    pub project: String,
}

struct Place {
    tool: Tool,
    dir: PathBuf,
    id: String,
    name: String,
    provider: Option<String>,
}

fn tool_of(kind: ProviderKind) -> Option<Tool> {
    match kind {
        ProviderKind::ClaudeCode => Some(Tool::Claude),
        ProviderKind::Codex => Some(Tool::Codex),
        _ => None,
    }
}

fn usual_dir(tool: Tool) -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let home = cc::home()?;
    Some(match tool {
        Tool::Claude => home.join(".claude"),
        Tool::Codex => home.join(".codex"),
        Tool::Gemini => from("GEMINI_CLI_HOME").unwrap_or(home).join(".gemini"),
    })
}

fn profile_of(row: &ProviderRow) -> Option<PathBuf> {
    let (_, dir) = row.headers.iter().find(|(k, _)| k == "profile")?;
    (!dir.is_empty()).then(|| PathBuf::from(dir))
}

fn places(state: &AppState, rows: &[ProviderRow]) -> Vec<Place> {
    let real = |d: PathBuf| dunce::canonicalize(d).ok();
    let own: Vec<(Tool, PathBuf, &ProviderRow)> = rows
        .iter()
        .filter_map(|r| {
            let tool = tool_of(r.kind)?;
            let dir = profile_of(r).or_else(|| usual_dir(tool))?;
            Some((tool, real(dir)?, r))
        })
        .collect();
    let mut found: Vec<(Tool, PathBuf, Option<String>)> =
        own.iter().map(|(t, d, _)| (*t, d.clone(), None)).collect();
    for tool in [Tool::Claude, Tool::Codex, Tool::Gemini] {
        let name = match tool {
            Tool::Claude => logins::default_name(logins::Tool::Claude),
            Tool::Codex => logins::default_name(logins::Tool::Codex),
            Tool::Gemini => None,
        };
        found.extend(usual_dir(tool).and_then(real).map(|d| (tool, d, name)));
    }
    found.extend(logins::find().into_iter().filter_map(|l| {
        let tool = match l.tool {
            logins::Tool::Claude => Tool::Claude,
            logins::Tool::Codex => Tool::Codex,
        };
        Some((tool, real(l.dir)?, l.name))
    }));
    let kept = std::fs::read_dir(state.data_dir.join("accounts"));
    found.extend(kept.into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let tool = if name.starts_with("codex") {
            Tool::Codex
        } else {
            Tool::Claude
        };
        Some((tool, real(e.path())?, None))
    }));

    let mut seen: HashSet<PathBuf> = HashSet::new();
    found
        .iter()
        .filter(|(_, dir, _)| seen.insert(dir.clone()))
        .map(|(tool, dir, _)| {
            let provider = own
                .iter()
                .find(|(t, d, _)| t == tool && d == dir)
                .map(|x| x.2);
            let short = logins::short_path(dir);
            let known = found
                .iter()
                .filter(|(_, d, _)| d == dir)
                .find_map(|(_, _, n)| n.clone());
            let plain = match tool {
                Tool::Claude => "Claude Code",
                Tool::Codex => "Codex",
                Tool::Gemini => "Gemini CLI",
            };
            Place {
                tool: *tool,
                id: provider.map_or_else(|| short.clone(), |p| p.id.clone()),
                name: provider
                    .map(|p| p.name.clone())
                    .or(known)
                    .unwrap_or_else(|| plain.to_string()),
                provider: provider.map(|p| p.id.clone()),
                dir: dir.clone(),
            }
        })
        .collect()
}

#[derive(Default)]
struct Sums(HashMap<(i64, String, String, bool), UsageSlot>);

struct Add<'a> {
    at: i64,
    source: &'a str,
    model: &'a str,
    label: String,
    replies: u32,
    usage: Usage,
    cost: Option<Costs>,
    paid: bool,
    whole_day: bool,
}

impl Sums {
    fn put(&mut self, a: Add<'_>) {
        let at = if a.whole_day {
            a.at
        } else {
            a.at / SLOT_MS * SLOT_MS
        };
        let key = (at, a.source.to_string(), a.model.to_string(), a.whole_day);
        let s = self.0.entry(key).or_insert_with(|| UsageSlot {
            at,
            source: a.source.to_string(),
            model: a.model.to_string(),
            label: a.label,
            replies: 0,
            usage: Usage::default(),
            cost: Costs::default(),
            priced: a.cost.is_some(),
            paid: a.paid,
            whole_day: a.whole_day,
        });
        s.replies += a.replies;
        s.usage.input_tokens += a.usage.input_tokens;
        s.usage.output_tokens += a.usage.output_tokens;
        s.usage.cache_read_tokens += a.usage.cache_read_tokens;
        s.usage.cache_write_tokens += a.usage.cache_write_tokens;
        s.cost.add(&a.cost.unwrap_or_default());
    }
}

fn usage_of(t: &Tokens) -> Usage {
    Usage {
        input_tokens: t.input,
        output_tokens: t.output,
        cache_read_tokens: t.cache_read,
        cache_write_tokens: t.writes(),
        ..Default::default()
    }
}

fn label_of(model: &str) -> String {
    price::name(model).unwrap_or_else(|| {
        if model.is_empty() {
            "Unknown model".into()
        } else {
            catalog::pretty_label(model)
        }
    })
}

struct Filled {
    day: i64,
    model: String,
    tokens: Tokens,
}

fn part(whole: u64, share: u64, of: u64) -> u64 {
    (u128::from(whole) * u128::from(share) / u128::from(of.max(1))) as u64
}

fn filled(cache: &Cache, entries: &[Entry]) -> Vec<Filled> {
    let Some(until) = cache.until() else {
        return Vec::new();
    };
    let mut by_model: HashMap<&str, Tokens> = HashMap::new();
    let mut by_day: HashMap<(String, &str), u64> = HashMap::new();
    for e in entries.iter().filter(|e| e.at < until) {
        by_model.entry(&e.model).or_default().add(&e.tokens);
        *by_day.entry((logs::day_of(e.at), &e.model)).or_default() += e.tokens.all();
    }
    let long: u64 = entries.iter().map(|e| e.tokens.cache_write_long).sum();
    let writes: u64 = entries.iter().map(|e| e.tokens.writes()).sum();
    let mut out = Vec::new();
    for (model, total) in &cache.model_usage {
        let have = by_model.get(model.as_str()).copied().unwrap_or_default();
        let gone_writes = total
            .cache_creation_input_tokens
            .saturating_sub(have.writes());
        let gone_long = if writes == 0 {
            gone_writes
        } else {
            part(gone_writes, long, writes)
        };
        let gone = Tokens {
            input: total.input_tokens.saturating_sub(have.input),
            output: total.output_tokens.saturating_sub(have.output),
            cache_read: total
                .cache_read_input_tokens
                .saturating_sub(have.cache_read),
            cache_write: gone_writes - gone_long,
            cache_write_long: gone_long,
        };
        if gone.all() == 0 {
            continue;
        }
        let mut days: Vec<(i64, u64)> = cache
            .daily_model_tokens
            .iter()
            .filter_map(|d| {
                let told = *d.tokens_by_model.get(model)?;
                let seen = by_day.get(&(d.date.clone(), model.as_str())).copied();
                let less = told.saturating_sub(seen.unwrap_or(0));
                (less > 0).then_some((logs::day_start(&d.date)?, less))
            })
            .collect();
        if days.is_empty() {
            days.extend(
                cache
                    .daily_model_tokens
                    .first()
                    .and_then(|d| logs::day_start(&d.date))
                    .map(|d| (d, 1)),
            );
        }
        let all: u64 = days.iter().map(|d| d.1).sum();
        let mut left = gone;
        let count = days.len();
        for (i, (day, share)) in days.into_iter().enumerate() {
            let take = |whole: u64, left: &mut u64| {
                let n = if i + 1 == count {
                    *left
                } else {
                    part(whole, share, all).min(*left)
                };
                *left -= n;
                n
            };
            out.push(Filled {
                day,
                model: model.clone(),
                tokens: Tokens {
                    input: take(gone.input, &mut left.input),
                    output: take(gone.output, &mut left.output),
                    cache_read: take(gone.cache_read, &mut left.cache_read),
                    cache_write: take(gone.cache_write, &mut left.cache_write),
                    cache_write_long: take(gone.cache_write_long, &mut left.cache_write_long),
                },
            });
        }
    }
    out
}

fn once(logs: &[Arc<logs::Log>]) -> Vec<Entry> {
    let mut at: HashMap<u64, usize> = HashMap::new();
    let mut out: Vec<Entry> = Vec::new();
    for e in logs.iter().flat_map(|l| &l.entries) {
        match at.get(&e.key) {
            Some(i) if out[*i].tokens.output >= e.tokens.output => {}
            Some(i) => out[*i] = e.clone(),
            None => {
                at.insert(e.key, out.len());
                out.push(e.clone());
            }
        }
    }
    out
}

fn follows_a_tool(state: &AppState, row: &ProviderRow) -> Option<Tool> {
    if row.kind != ProviderKind::Acp {
        return None;
    }
    let config = crate::acp::load(state, &row.id).ok()?;
    let name = config.registry_id.unwrap_or(config.program).to_lowercase();
    [
        ("gemini", Tool::Gemini),
        ("claude", Tool::Claude),
        ("codex", Tool::Codex),
    ]
    .into_iter()
    .find_map(|(n, t)| name.contains(n).then_some(t))
}

pub fn list_price(kind: ProviderKind, model: &str) -> Option<ModelPrice> {
    if !catalog::is_plan(kind) {
        return None;
    }
    let mut price = price::rates(cc::real_id(model))?.usual;
    if kind == ProviderKind::ClaudeCode {
        price.cache_write = Some(price::long_write(&price));
    }
    Some(price)
}

pub fn report(state: &AppState, since: i64) -> AppResult<UsageReport> {
    let rows = state.db.list_providers()?;
    let models: Vec<ModelInfo> = state.db.list_models()?;
    let mut sums = Sums::default();
    let mut sources: Vec<UsageSource> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut logged: HashSet<String> = HashSet::new();
    let mut tools: HashSet<Tool> = HashSet::new();
    let mut chats: Vec<ChatUse> = Vec::new();
    let mut work: Vec<WorkSpan> = Vec::new();
    let mut turns: HashSet<(i64, u64)> = HashSet::new();
    let projects = state.db.list_projects()?;
    let home = cc::home();
    let kept = state.data_dir.join("usage.json");
    logs::recall(&kept);
    let ours = dunce::canonicalize(state.data_dir.join("accounts")).ok();

    for p in places(state, &rows) {
        let files = logs::files(p.tool, &p.dir);
        let cache = (p.tool == Tool::Claude)
            .then(|| Cache::load(&p.dir))
            .flatten();
        if files.is_empty() && cache.is_none() {
            continue;
        }
        let wanted = files.into_iter().map(|(f, m)| (p.tool, f, m)).collect();
        let read = logs::read_all(wanted);
        let entries = once(&read);
        let old = cache
            .as_ref()
            .map(|c| filled(c, &entries))
            .unwrap_or_default();
        if entries.is_empty() && old.is_empty() {
            continue;
        }
        tools.insert(p.tool);
        logged.extend(p.provider.clone());
        for f in old.iter().filter(|f| f.day >= since) {
            sums.put(Add {
                at: f.day,
                source: &p.id,
                model: &f.model,
                label: label_of(&f.model),
                replies: 0,
                usage: usage_of(&f.tokens),
                cost: price::rates(&f.model).map(|r| price::plain(&r.usual, &f.tokens)),
                paid: false,
                whole_day: true,
            });
        }
        for e in &entries {
            if !seen.insert(e.key) || e.at < since {
                continue;
            }
            sums.put(Add {
                at: e.at,
                source: &p.id,
                model: &e.model,
                label: label_of(&e.model),
                replies: 1,
                usage: usage_of(&e.tokens),
                cost: price::rates(&e.model).map(|r| price::cost(r, &e.tokens, e.searches, e.fast)),
                paid: false,
                whole_day: false,
            });
        }
        for t in read.iter().flat_map(|l| &l.turns) {
            if t.at + t.ms as i64 >= since && turns.insert((t.at, t.ms)) {
                work.push(WorkSpan {
                    at: t.at,
                    ms: t.ms,
                    source: p.id.clone(),
                    project: project_of(&t.folder, &projects, home.as_deref()),
                });
            }
        }
        let starts = read.iter().filter_map(|l| l.session);
        let sessions = match cache.as_ref().and_then(|c| Some((c, c.until()?))) {
            Some((c, until)) if since == 0 => {
                c.total_sessions + starts.filter(|s| *s >= until).count() as u32
            }
            _ => starts.filter(|s| *s >= since).count() as u32,
        };
        sources.push(UsageSource {
            id: p.id,
            name: p.name,
            tool: match p.tool {
                Tool::Claude => UsageTool::Claude,
                Tool::Codex => UsageTool::Codex,
                Tool::Gemini => UsageTool::Gemini,
            },
            provider_id: p.provider,
            place: (!ours.as_ref().is_some_and(|o| p.dir.starts_with(o)))
                .then(|| logins::short_path(&p.dir)),
            sessions,
        });
    }

    logs::keep(&kept);

    for s in state.db.usage_slots(since)? {
        let row = rows.iter().find(|r| r.id == s.provider_id);
        let kind = row.map(|r| r.kind);
        let info = models
            .iter()
            .find(|m| m.provider_id == s.provider_id && m.model_id == s.model_id);
        let plan = kind.is_some_and(catalog::is_plan) || row.is_none() && info.is_none();
        let model = if plan {
            cc::real_id(&s.model_id)
        } else {
            &s.model_id
        };
        let own = info.and_then(|m| m.price);
        let price = own.or_else(|| {
            let here = matches!(kind, Some(ProviderKind::Ollama | ProviderKind::Local));
            (!here)
                .then(|| price::rates(model).map(|r| r.usual))
                .flatten()
        });
        let hour = kind == Some(ProviderKind::ClaudeCode);
        let tokens = Tokens {
            input: s.usage.input_tokens,
            output: s.usage.output_tokens,
            cache_read: s.usage.cache_read_tokens,
            cache_write: if hour { 0 } else { s.usage.cache_write_tokens },
            cache_write_long: if hour { s.usage.cache_write_tokens } else { 0 },
        };
        let cost = price.map(|p| price::plain(&p, &tokens));
        chats.push(ChatUse {
            at: s.at,
            chat_id: s.chat_id,
            replies: s.replies,
            usage: s.usage.clone(),
            cost: cost.map_or(0.0, |c| c.all()),
        });
        let through = row.and_then(|r| follows_a_tool(state, r));
        if s.logged && logged.contains(&s.provider_id)
            || through.is_some_and(|t| tools.contains(&t))
        {
            continue;
        }
        sums.put(Add {
            at: s.at,
            source: &s.provider_id,
            model,
            label: match info {
                Some(m) if !plan => m.label.clone(),
                _ => label_of(model),
            },
            replies: s.replies,
            usage: s.usage,
            cost,
            paid: own.is_some() && kind.is_some_and(costs_money),
            whole_day: false,
        });
        if !sources.iter().any(|x| x.id == s.provider_id) {
            sources.push(UsageSource {
                id: s.provider_id.clone(),
                name: row.map_or_else(|| "Removed account".into(), |r| r.name.clone()),
                tool: UsageTool::App,
                provider_id: row.map(|r| r.id.clone()),
                place: None,
                sessions: 0,
            });
        }
    }
    work.extend(state.db.work_turns(since)?.into_iter().map(|t| WorkSpan {
        at: t.at,
        ms: t.ms,
        source: t.provider_id,
        project: t.project.unwrap_or_default(),
    }));
    work.sort_by_key(|w| w.at);
    let mut slots: Vec<UsageSlot> = sums.0.into_values().collect();
    slots.sort_by(|a, b| (a.at, &a.source, &a.model).cmp(&(b.at, &b.source, &b.model)));
    sources.retain(|s| s.sessions > 0 || slots.iter().any(|x| x.source == s.id));
    Ok(UsageReport {
        slots,
        sources,
        chats,
        work,
    })
}

fn project_of(folder: &str, projects: &[Project], home: Option<&Path>) -> String {
    let path = Path::new(folder);
    if let Some(p) = projects
        .iter()
        .filter(|p| path.starts_with(&p.path))
        .max_by_key(|p| p.path.len())
    {
        return p.name.clone();
    }
    match path.file_name() {
        Some(name) if home != Some(path) => name.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

fn costs_money(kind: ProviderKind) -> bool {
    matches!(
        kind,
        ProviderKind::Anthropic
            | ProviderKind::Openai
            | ProviderKind::Gemini
            | ProviderKind::OpenaiCompat
    )
}
