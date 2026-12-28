use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Once, PoisonError};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::price::Tokens;

const DEEP: usize = 8;
const ASLEEP_MS: i64 = 60 * 60 * 1000;
const KEPT_AS: &str = concat!(env!("CARGO_PKG_VERSION"), "/2");
const WORTH_KEEPING: u64 = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Claude,
    Codex,
    Gemini,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub key: u64,
    pub at: i64,
    pub model: Arc<str>,
    pub tokens: Tokens,
    pub searches: u32,
    pub fast: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub at: i64,
    pub ms: u64,
    pub folder: String,
}

#[derive(Debug, Default)]
pub struct Log {
    pub entries: Vec<Entry>,
    pub turns: Vec<Turn>,
    pub session: Option<i64>,
}

fn hash(parts: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    parts.hash(&mut h);
    h.finish().max(1)
}

fn when(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|t| t.timestamp_millis())
}

#[derive(Deserialize)]
struct ClaudeLine {
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    request: Option<String>,
    message: Option<ClaudeMessage>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    model: Option<String>,
    usage: Option<ClaudeUsage>,
}

#[derive(Deserialize)]
struct ClaudeUsage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_creation: Option<ClaudeWrites>,
    server_tool_use: Option<ClaudeSearches>,
    speed: Option<String>,
}

#[derive(Deserialize)]
struct ClaudeWrites {
    ephemeral_1h_input_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct ClaudeSearches {
    web_search_requests: Option<u32>,
}

#[derive(Default)]
struct Names(HashMap<String, Arc<str>>);

impl Names {
    fn get(&mut self, name: &str) -> Arc<str> {
        if let Some(n) = self.0.get(name) {
            return n.clone();
        }
        let n: Arc<str> = name.into();
        self.0.insert(name.to_string(), n.clone());
        n
    }
}

#[derive(Deserialize)]
struct ClaudeTurn {
    subtype: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "durationMs")]
    ms: Option<u64>,
    cwd: Option<String>,
    entrypoint: Option<String>,
}

fn claude_turn(line: &str) -> Option<Turn> {
    let t: ClaudeTurn = serde_json::from_str(line).ok()?;
    let ours = t.entrypoint.is_some_and(|e| e.starts_with("sdk"));
    if ours || t.subtype.as_deref() != Some("turn_duration") {
        return None;
    }
    let ms = t.ms.filter(|ms| *ms > 0)?;
    Some(Turn {
        at: when(t.timestamp.as_deref()?)? - ms as i64,
        ms,
        folder: t.cwd.unwrap_or_default(),
    })
}

fn awake(turn: Turn, silent: &[(i64, i64)]) -> Vec<Turn> {
    let end = turn.at + turn.ms as i64;
    let mut out = Vec::new();
    let mut at = turn.at;
    let gaps = silent.iter().filter(|(a, b)| *a >= turn.at && *b <= end);
    for (stop, go) in gaps.copied().chain([(end, end)]) {
        if stop > at {
            out.push(Turn {
                at,
                ms: (stop - at) as u64,
                folder: turn.folder.clone(),
            });
        }
        at = go;
    }
    out
}

fn claude(lines: impl Iterator<Item = String>) -> (Vec<Entry>, Vec<Turn>) {
    let mut names = Names::default();
    let mut out: Vec<Entry> = Vec::new();
    let mut turns: Vec<Turn> = Vec::new();
    let mut silent: Vec<(i64, i64)> = Vec::new();
    let mut last = i64::MAX;
    let mut seen: HashMap<u64, usize> = HashMap::new();
    for l in lines {
        if l.contains("\"subtype\":\"turn_duration\"") {
            turns.extend(claude_turn(&l).into_iter().flat_map(|t| awake(t, &silent)));
            continue;
        }
        if !l.contains("\"usage\"") || !l.contains("\"assistant\"") {
            continue;
        }
        let Ok(line) = serde_json::from_str::<ClaudeLine>(&l) else {
            continue;
        };
        let (Some(m), Some(at)) = (line.message, line.timestamp.as_deref().and_then(when)) else {
            continue;
        };
        if at.saturating_sub(last) > ASLEEP_MS {
            silent.push((last, at));
        }
        last = at;
        let (Some(u), Some(model)) = (m.usage, m.model) else {
            continue;
        };
        if line.kind != "assistant" || model == "<synthetic>" {
            continue;
        }
        let key = match (&m.id, &line.request) {
            (None, None) => hash((at, u.output_tokens)),
            both => hash(both),
        };
        let writes = u.cache_creation_input_tokens.unwrap_or(0);
        let long = u
            .cache_creation
            .and_then(|c| c.ephemeral_1h_input_tokens)
            .unwrap_or(0)
            .min(writes);
        let entry = Entry {
            key,
            at,
            model: names.get(&model),
            tokens: Tokens {
                input: u.input_tokens.unwrap_or(0),
                output: u.output_tokens.unwrap_or(0),
                cache_read: u.cache_read_input_tokens.unwrap_or(0),
                cache_write: writes - long,
                cache_write_long: long,
            },
            searches: u
                .server_tool_use
                .and_then(|s| s.web_search_requests)
                .unwrap_or(0),
            fast: u.speed.as_deref() == Some("fast"),
        };
        match seen.get(&key) {
            Some(i) if out[*i].tokens.output > entry.tokens.output => {}
            Some(i) => out[*i] = entry,
            None => {
                seen.insert(key, out.len());
                out.push(entry);
            }
        }
    }
    (out, turns)
}

#[derive(Deserialize)]
struct CodexLine {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    payload: Option<CodexPayload>,
}

#[derive(Deserialize)]
struct CodexPayload {
    #[serde(rename = "type")]
    kind: Option<String>,
    model: Option<String>,
    info: Option<CodexInfo>,
    cwd: Option<String>,
    source: Option<serde_json::Value>,
    originator: Option<String>,
    duration_ms: Option<u64>,
}

#[derive(Deserialize)]
struct CodexInfo {
    total_token_usage: Option<CodexUsage>,
    last_token_usage: Option<CodexUsage>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Default)]
struct CodexUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    cached_input_tokens: u64,
    #[serde(default)]
    cache_write_input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
}

fn codex(lines: impl Iterator<Item = String>) -> (Vec<Entry>, Vec<Turn>) {
    let mut names = Names::default();
    let mut out = Vec::new();
    let mut turns = Vec::new();
    let mut folder = String::new();
    let mut ours = false;
    let mut model = names.get("");
    let mut last: Option<CodexUsage> = None;
    for l in lines {
        let known = [
            "token_count",
            "turn_context",
            "task_complete",
            "session_meta",
        ];
        if !known.iter().any(|k| l.contains(&format!("\"{k}\""))) {
            continue;
        }
        let Ok(line) = serde_json::from_str::<CodexLine>(&l) else {
            continue;
        };
        let Some(p) = line.payload else { continue };
        if line.kind == "session_meta" {
            ours = p.source.is_some_and(|s| s == "exec")
                || p.originator
                    .is_some_and(|o| o.to_lowercase().contains("zowncode"));
            folder = p.cwd.unwrap_or_default();
            continue;
        }
        if p.kind.as_deref() == Some("task_complete") {
            let at = line.timestamp.as_deref().and_then(when);
            if let (Some(at), Some(ms), false) = (at, p.duration_ms.filter(|ms| *ms > 0), ours) {
                turns.push(Turn {
                    at: at - ms as i64,
                    ms,
                    folder: folder.clone(),
                });
            }
            continue;
        }
        if line.kind == "turn_context" {
            if let Some(m) = p.model {
                model = names.get(&m);
            }
            continue;
        }
        if p.kind.as_deref() != Some("token_count") {
            continue;
        }
        let (Some(info), Some(at)) = (p.info, line.timestamp.as_deref().and_then(when)) else {
            continue;
        };
        let (Some(total), Some(u)) = (info.total_token_usage, info.last_token_usage) else {
            continue;
        };
        if last == Some(total) {
            continue;
        }
        last = Some(total);
        let read = u.cached_input_tokens.min(u.input_tokens);
        let write = u.cache_write_input_tokens.min(u.input_tokens - read);
        out.push(Entry {
            key: hash((at, total.input_tokens, total.output_tokens)),
            at,
            model: model.clone(),
            tokens: Tokens {
                input: u.input_tokens - read - write,
                output: u.output_tokens,
                cache_read: read,
                cache_write: write,
                cache_write_long: 0,
            },
            searches: 0,
            fast: false,
        });
    }
    (out, turns)
}

#[derive(Deserialize)]
struct GeminiMessage {
    id: Option<String>,
    timestamp: Option<String>,
    model: Option<String>,
    tokens: Option<GeminiTokens>,
}

#[derive(Deserialize)]
struct GeminiTokens {
    #[serde(default)]
    input: u64,
    #[serde(default)]
    output: u64,
    #[serde(default)]
    cached: u64,
    thoughts: Option<u64>,
    tool: Option<u64>,
}

#[derive(Deserialize)]
struct GeminiWhole {
    messages: Option<Vec<serde_json::Value>>,
    #[serde(rename = "$set")]
    set: Option<Box<GeminiWhole>>,
}

fn gemini(text: &str) -> Vec<Entry> {
    let mut names = Names::default();
    let mut out: Vec<Entry> = Vec::new();
    let mut seen: HashMap<u64, usize> = HashMap::new();
    let mut take = |v: serde_json::Value| {
        let Ok(m) = serde_json::from_value::<GeminiMessage>(v) else {
            return;
        };
        let (Some(t), Some(at)) = (m.tokens, m.timestamp.as_deref().and_then(when)) else {
            return;
        };
        let key = hash((&m.id, at));
        let read = t.cached.min(t.input);
        let entry = Entry {
            key,
            at,
            model: names.get(m.model.as_deref().unwrap_or("")),
            tokens: Tokens {
                input: t.input - read + t.tool.unwrap_or(0),
                output: t.output + t.thoughts.unwrap_or(0),
                cache_read: read,
                cache_write: 0,
                cache_write_long: 0,
            },
            searches: 0,
            fast: false,
        };
        match seen.get(&key) {
            Some(i) => out[*i] = entry,
            None => {
                seen.insert(key, out.len());
                out.push(entry);
            }
        }
    };
    let whole = serde_json::from_str::<GeminiWhole>(text)
        .ok()
        .and_then(|w| w.messages);
    if let Some(list) = whole {
        list.into_iter().for_each(&mut take);
        return out;
    }
    for l in text.lines().filter(|l| l.contains("\"tokens\"")) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else {
            continue;
        };
        if v.get("tokens").is_some() {
            take(v);
        } else if let Ok(w) = serde_json::from_value::<GeminiWhole>(v) {
            let set = w.set.and_then(|s| s.messages);
            w.messages
                .into_iter()
                .chain(set)
                .flatten()
                .for_each(&mut take);
        }
    }
    out
}

fn lines_of(path: &Path) -> impl Iterator<Item = String> {
    std::fs::File::open(path).ok().into_iter().flat_map(|f| {
        BufReader::with_capacity(1 << 18, f)
            .split(b'\n')
            .map_while(Result::ok)
            .filter_map(|b| String::from_utf8(b).ok())
    })
}

fn read(tool: Tool, path: &Path) -> Log {
    let (entries, turns) = match tool {
        Tool::Claude => claude(lines_of(path)),
        Tool::Codex => codex(lines_of(path)),
        Tool::Gemini => (
            gemini(&std::fs::read_to_string(path).unwrap_or_default()),
            Vec::new(),
        ),
    };
    let part = path
        .components()
        .any(|c| c.as_os_str() == "subagents" || c.as_os_str() == "workflows");
    let session = entries
        .iter()
        .map(|e| e.at)
        .min()
        .filter(|_| !(part && tool == Tool::Claude));
    Log {
        entries,
        turns,
        session,
    }
}

type Mark = (u64, SystemTime);
type Known = HashMap<PathBuf, (Mark, Arc<Log>)>;

static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
static GROWN: AtomicU64 = AtomicU64::new(0);

type KeptEntry = (u64, i64, usize, [u64; 5], u32, bool);

#[derive(Serialize, Deserialize)]
struct KeptLog {
    path: PathBuf,
    size: u64,
    changed: Duration,
    session: Option<i64>,
    entries: Vec<KeptEntry>,
    turns: Vec<Turn>,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    made: String,
    models: Vec<String>,
    logs: Vec<KeptLog>,
}

fn pack(known: &Known) -> Kept {
    let mut models: Vec<String> = Vec::new();
    let mut place: HashMap<Arc<str>, usize> = HashMap::new();
    let mut logs = Vec::with_capacity(known.len());
    for (path, ((size, at), log)) in known {
        let Ok(changed) = at.duration_since(SystemTime::UNIX_EPOCH) else {
            continue;
        };
        if path.to_str().is_none() {
            continue;
        }
        let entries = log.entries.iter().map(|e| {
            let model = *place.entry(e.model.clone()).or_insert_with(|| {
                models.push(e.model.to_string());
                models.len() - 1
            });
            let t = &e.tokens;
            let tokens = [
                t.input,
                t.output,
                t.cache_read,
                t.cache_write,
                t.cache_write_long,
            ];
            (e.key, e.at, model, tokens, e.searches, e.fast)
        });
        logs.push(KeptLog {
            path: path.clone(),
            size: *size,
            changed,
            session: log.session,
            entries: entries.collect(),
            turns: log.turns.clone(),
        });
    }
    Kept {
        made: KEPT_AS.into(),
        models,
        logs,
    }
}

fn unpack(kept: Kept) -> Known {
    if kept.made != KEPT_AS {
        return Known::default();
    }
    let models: Vec<Arc<str>> = kept.models.iter().map(|m| m.as_str().into()).collect();
    let entry = |(key, at, model, t, searches, fast): KeptEntry| {
        Some(Entry {
            key,
            at,
            model: models.get(model)?.clone(),
            tokens: Tokens {
                input: t[0],
                output: t[1],
                cache_read: t[2],
                cache_write: t[3],
                cache_write_long: t[4],
            },
            searches,
            fast,
        })
    };
    kept.logs
        .into_iter()
        .filter_map(|l| {
            let mark = (l.size, SystemTime::UNIX_EPOCH.checked_add(l.changed)?);
            let entries = l.entries.into_iter().map(entry).collect::<Option<_>>()?;
            let log = Log {
                entries,
                turns: l.turns,
                session: l.session,
            };
            Some((l.path, (mark, Arc::new(log))))
        })
        .collect()
}

pub fn recall(file: &Path) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let kept = std::fs::read(file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Kept>(&b).ok());
        if let Some(kept) = kept {
            let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
            for (path, log) in unpack(kept) {
                known.entry(path).or_insert(log);
            }
        }
    });
}

pub fn keep(file: &Path) {
    if GROWN.load(Ordering::Relaxed) < WORTH_KEEPING {
        return;
    }
    GROWN.store(0, Ordering::Relaxed);
    let file = file.to_path_buf();
    std::thread::spawn(move || {
        let kept = {
            let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
            known.retain(|p, _| p.exists());
            pack(&known)
        };
        let saved = serde_json::to_vec(&kept)
            .map_err(std::io::Error::from)
            .and_then(|b| crate::util::write_atomic(&file, &b));
        if let Err(e) = saved {
            log::warn!("usage counts not kept: {e}");
        }
    });
}

fn files_in(dir: &Path, fits: &dyn Fn(&Path) -> bool) -> Vec<(PathBuf, Mark)> {
    let mut out = Vec::new();
    let mut next = vec![(dir.to_path_buf(), 0)];
    while let Some((d, level)) = next.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() && level < DEEP => next.push((path, level + 1)),
                Ok(t) if t.is_file() && fits(&path) => {
                    if let Ok(m) = e.metadata()
                        && let Ok(at) = m.modified()
                    {
                        out.push((path, (m.len(), at)));
                    }
                }
                _ => {}
            }
        }
    }
    out
}

fn ends(p: &Path, kinds: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| kinds.contains(&e))
}

pub fn files(tool: Tool, dir: &Path) -> Vec<(PathBuf, Mark)> {
    let lines = |p: &Path| ends(p, &["jsonl"]);
    let mut out = match tool {
        Tool::Claude => files_in(&dir.join("projects"), &lines),
        Tool::Codex => {
            let mut all = files_in(&dir.join("sessions"), &lines);
            all.extend(files_in(&dir.join("archived_sessions"), &lines));
            all
        }
        Tool::Gemini => files_in(&dir.join("tmp"), &|p| {
            ends(p, &["json", "jsonl"]) && p.components().any(|c| c.as_os_str() == "chats")
        }),
    };
    out.sort();
    out
}

pub fn read_all(wanted: Vec<(Tool, PathBuf, Mark)>) -> Vec<Arc<Log>> {
    let known = |p: &Path, m: Mark| {
        KNOWN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(p)
            .filter(|(old, _)| *old == m)
            .map(|(_, l)| l.clone())
    };
    let mut out: Vec<Option<Arc<Log>>> = wanted.iter().map(|(_, p, m)| known(p, *m)).collect();
    let mut todo: Vec<usize> = (0..wanted.len()).filter(|i| out[*i].is_none()).collect();
    todo.sort_by_key(|i| std::cmp::Reverse(wanted[*i].2.0));
    let grown: u64 = {
        let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let before = |p: &Path| known.get(p).map_or(0, |((size, _), _)| *size);
        todo.iter()
            .map(|i| wanted[*i].2.0.saturating_sub(before(&wanted[*i].1)))
            .sum()
    };
    GROWN.fetch_add(grown, Ordering::Relaxed);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 6));
    let done: Mutex<Vec<(usize, Arc<Log>)>> = Mutex::default();
    std::thread::scope(|s| {
        for _ in 0..threads.min(todo.len()) {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(i) = todo.get(n) else { return };
                    let (tool, path, _) = &wanted[*i];
                    let log = Arc::new(read(*tool, path));
                    done.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((*i, log));
                }
            });
        }
    });
    let mut kept = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    for (i, log) in done.into_inner().unwrap_or_else(PoisonError::into_inner) {
        let (_, path, mark) = &wanted[i];
        kept.insert(path.clone(), (*mark, log.clone()));
        out[i] = Some(log);
    }
    out.into_iter().flatten().collect()
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Totals {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DayTokens {
    pub date: String,
    pub tokens_by_model: HashMap<String, u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cache {
    pub last_computed_date: String,
    pub counted_before: Option<String>,
    pub daily_model_tokens: Vec<DayTokens>,
    pub model_usage: HashMap<String, Totals>,
    pub total_sessions: u32,
}

impl Cache {
    pub fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(dir.join("stats-cache.json")).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn until(&self) -> Option<i64> {
        use chrono::{Days, NaiveDate, NaiveTime, TimeZone};
        self.counted_before.as_deref().and_then(when).or_else(|| {
            let day: NaiveDate = self.last_computed_date.parse().ok()?;
            let next = day.checked_add_days(Days::new(1))?.and_time(NaiveTime::MIN);
            Some(
                chrono::Local
                    .from_local_datetime(&next)
                    .earliest()?
                    .timestamp_millis(),
            )
        })
    }
}

pub fn day_start(date: &str) -> Option<i64> {
    use chrono::{NaiveDate, NaiveTime, TimeZone};
    let day: NaiveDate = date.parse().ok()?;
    let at = day.and_time(NaiveTime::from_hms_opt(12, 0, 0)?);
    Some(
        chrono::Local
            .from_local_datetime(&at)
            .earliest()?
            .timestamp_millis(),
    )
}

pub fn day_of(at: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(at)
        .earliest()
        .map(|t| t.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}
