use std::collections::BTreeMap;
use std::time::Duration;

use super::*;
use crate::acp::conn::{Ask, Conn, Incoming, Listener, Session};
use crate::acp::terminal::{Exit, Terminal};
use crate::acp::{self, options};
use crate::domain::{DiffKind, DiffLine, Part, QuestionOption};
use crate::tools::guard::Roots;
use crate::util::reveal;

const TICK: Duration = Duration::from_millis(120);
const STOP_LIMIT: Duration = Duration::from_secs(4);
const READ_LIMIT: u64 = 20 * 1024 * 1024;
const OPEN: &str = "Open";
const MAX_DETAILS: usize = 8_000;

struct Touched {
    path: PathBuf,
    before: Option<Vec<u8>>,
}

#[derive(Default)]
struct Live {
    calls: HashMap<String, Value>,
    files: HashMap<String, Vec<Touched>>,
    done: HashSet<String>,
    denied: HashSet<String>,
    asked: HashSet<String>,
    loose: Vec<Touched>,
    paths_ok: HashSet<PathBuf>,
    commands_ok: Vec<String>,
    screens: HashMap<String, (Arc<Terminal>, Option<String>)>,
    own_screens: HashMap<String, String>,
    said: Option<String>,
    note: Option<String>,
}

struct Run<'a, 'n> {
    n: &'a mut Native<'n>,
    conn: Arc<Conn>,
    session: String,
    roots: Roots,
    tag: String,
    live: Live,
    paused: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Look {
    name: &'static str,
    input: Value,
    command: Option<String>,
    guessed: bool,
    url: Option<String>,
    paths: Vec<String>,
    edits: bool,
}

fn first_text(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| match &v[*k] {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Array(a) if !a.is_empty() && a.iter().all(Value::is_string) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    })
}

fn look(call: &Value) -> Look {
    let raw = &call["rawInput"];
    let title = call["title"].as_str().unwrap_or_default().trim();
    let kind = call["kind"].as_str().unwrap_or("other");
    let mut paths: Vec<String> = Vec::new();
    let mut created = false;
    let mut add = |p: &str| {
        if !p.is_empty() && !paths.iter().any(|x| x == p) {
            paths.push(p.to_string());
        }
    };
    for c in call["content"].as_array().into_iter().flatten() {
        if c["type"] == "diff" {
            created |= c["oldText"].is_null();
            add(c["path"].as_str().unwrap_or_default());
        }
    }
    let has_diff = call["content"]
        .as_array()
        .is_some_and(|c| c.iter().any(|c| c["type"] == "diff"));
    for l in call["locations"].as_array().into_iter().flatten() {
        add(l["path"].as_str().unwrap_or_default());
    }
    const PATHS: [&str; 7] = [
        "path",
        "file_path",
        "filePath",
        "absolute_path",
        "abs_path",
        "filename",
        "dir_path",
    ];
    if let Some(p) = first_text(raw, &PATHS) {
        add(&p);
    }
    let command = first_text(raw, &["command", "cmd", "script"]);
    let pattern = first_text(raw, &["pattern", "query", "regex"]);
    let url = first_text(raw, &["url", "uri"]).filter(|u| u.starts_with("http"));
    let edits = has_diff || kind == "edit";
    let mut out = Look {
        name: "agent_tool",
        edits,
        ..Default::default()
    };
    let path = paths.first().cloned();
    if edits && path.is_some() {
        out.name = if created { "write_file" } else { "edit_file" };
        out.input = json!({ "path": path });
    } else if kind == "execute" {
        out.guessed = command.is_none();
        let shown = command.unwrap_or_else(|| title.trim_matches('`').to_string());
        out.name = "run_command";
        out.input = json!({ "command": shown });
        out.command = Some(shown);
    } else if kind == "read" && path.is_some() {
        out.name = "read_file";
        out.input = json!({ "path": path });
    } else if kind == "search" && pattern.is_some() {
        out.name = "grep";
        out.input = json!({ "pattern": pattern, "in": path });
    } else if kind == "fetch" && url.is_some() {
        out.name = "web_fetch";
        out.input = json!({ "url": url });
        out.url = url;
    } else if kind == "fetch" && pattern.is_some() {
        out.name = "web_search";
        out.input = json!({ "query": pattern });
    } else {
        let label = if title.is_empty() {
            call["name"].as_str().unwrap_or("a tool")
        } else {
            title
        };
        out.input = json!({ "title": label, "kind": kind });
    }
    out.paths = paths;
    out
}

fn say(content: &Value) -> String {
    match content["type"].as_str().unwrap_or_default() {
        "text" => content["text"].as_str().unwrap_or_default().to_string(),
        "resource_link" => {
            let uri = content["uri"].as_str().unwrap_or_default();
            let name = content["name"].as_str().unwrap_or(uri);
            format!("[{name}]({uri})")
        }
        "resource" => content["resource"]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    }
}

fn raw_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Object(_) => first_text(
            v,
            &[
                "output",
                "stdout",
                "formatted_output",
                "aggregated_output",
                "result",
                "content",
                "text",
                "message",
            ],
        )
        .unwrap_or_else(|| serde_json::to_string_pretty(v).unwrap_or_default()),
        other => other.to_string(),
    }
}

fn raw_exit(v: &Value) -> Option<i32> {
    ["exit_code", "exitCode", "exit"]
        .iter()
        .find_map(|k| v[*k].as_i64().or_else(|| v["metadata"][*k].as_i64()))
        .map(|n| n as i32)
}

fn before_edit(after: &str, diffs: &[(Option<String>, String)]) -> Option<Option<String>> {
    let mut text = after.to_string();
    for (old, new) in diffs.iter().rev() {
        if *new == text {
            match old {
                Some(old) => text = old.clone(),
                None => return Some(None),
            }
        } else if let Some(old) = old
            && !new.is_empty()
            && text.matches(new.as_str()).count() == 1
        {
            text = text.replacen(new.as_str(), old, 1);
        } else {
            return None;
        }
    }
    (text != after).then_some(Some(text))
}

fn after_edit(before: Option<&str>, diffs: &[(Option<String>, String)]) -> String {
    let mut text = before.unwrap_or_default().to_string();
    for (old, new) in diffs {
        match old {
            Some(old) if !old.is_empty() && *old != text && text.contains(old.as_str()) => {
                text = text.replacen(old.as_str(), new, 1);
            }
            _ => text = new.clone(),
        }
    }
    text
}

fn diffs_for(call: &Value, path: &str) -> Vec<(Option<String>, String)> {
    call["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["type"] == "diff" && c["path"] == path)
        .filter_map(|c| {
            Some((
                c["oldText"].as_str().map(str::to_owned),
                c["newText"].as_str()?.to_string(),
            ))
        })
        .collect()
}

fn same_command(approved: &str, wanted: &str) -> bool {
    let tidy = |s: &str| {
        unwrap_shell(s)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (a, b) = (tidy(approved), tidy(wanted));
    !a.is_empty() && a == b
}

fn guarded(path: &Path) -> bool {
    path.components().any(|c| {
        matches!(
            c.as_os_str().to_str(),
            Some(".git" | ".hg" | ".vscode" | ".idea")
        )
    }) || path.file_name().is_some_and(|n| {
        matches!(
            n.to_str(),
            Some(".mcp.json" | ".envrc" | ".npmrc" | ".bashrc" | ".zshrc" | ".profile")
        )
    })
}

fn pick<'a>(options: &'a Value, kinds: &[&str]) -> Option<&'a str> {
    kinds.iter().find_map(|k| {
        options
            .as_array()?
            .iter()
            .find(|o| o["kind"] == *k)?
            .get("optionId")?
            .as_str()
    })
}

fn wants_a_choice(call: &Value, options: &Value) -> bool {
    let list = options.as_array().map(Vec::as_slice).unwrap_or_default();
    let count = |k: &str| list.iter().filter(|o| o["kind"] == k).count();
    call["kind"] == "switch_mode"
        || count("allow_once") > 1
        || count("reject_once") > 1
        || (count("allow_once") == 0 && count("allow_always") != 1)
}

fn message_blocks(
    n: &Native<'_>,
    conn: &Conn,
    asked: &[Message],
    note: Option<String>,
) -> Vec<Value> {
    let mut text = String::new();
    let mut rest = Vec::new();
    for p in asked.iter().flat_map(|m| &m.parts) {
        match p {
            Part::Text { text: t } => {
                text.push_str(t);
                text.push('\n');
            }
            Part::Step { .. } | Part::Tool { .. } => {
                if let Some(t) = super::context::step_text(p) {
                    text.push_str(&t);
                    text.push('\n');
                }
            }
            Part::Image {
                media_type, data, ..
            } if conn.can.image => {
                rest.push(json!({ "type": "image", "mimeType": media_type, "data": data }));
            }
            Part::Image { .. } => rest.push(json!({
                "type": "text", "text": "[The user attached an image this agent can't see.]"
            })),
            Part::File { path, content } => {
                let full = n.resolve(path);
                if conn.can.embedded && full.is_file() {
                    let uri = url::Url::from_file_path(&full)
                        .map(|u| u.to_string())
                        .unwrap_or_else(|_| path.clone());
                    rest.push(json!({
                        "type": "resource",
                        "resource": { "uri": uri, "mimeType": "text/plain", "text": content }
                    }));
                } else {
                    rest.push(json!({
                        "type": "text", "text": format!("<file path=\"{path}\">\n{content}\n</file>")
                    }));
                }
            }
            _ => {}
        }
    }
    let text = text.trim().to_string();
    let mut out = Vec::new();
    if let Some(note) = note {
        out.push(json!({ "type": "text", "text": note }));
    }
    if !text.is_empty() {
        out.push(json!({ "type": "text", "text": text }));
    }
    out.extend(rest);
    out
}

pub(super) async fn run(
    n: &mut Native<'_>,
    b: &mut MessageBuilder,
    asked: &[Message],
    past: &Past,
) -> AppResult<()> {
    let provider = n.cfg.id.clone();
    if n.state.agents.live(&provider).is_none() {
        let name = n.state.db.get_provider(&provider)?.name;
        super::super::turn::notice(n.app, &n.chat.id, Some(format!("Starting {name}.")));
    }
    let opened = tokio::select! {
        r = open(n, &provider, past.resume.clone()) => r,
        _ = n.cancel.cancelled() => Err(stopped()),
    };
    super::super::turn::notice(n.app, &n.chat.id, None);
    let (conn, session, fresh) = opened?;
    let id = session.id.clone();
    if let Some(o) = session.options.iter().find(|o| options::is_model(o)) {
        b.msg.model = Some(o.value.clone());
    }
    let blocks = message_blocks(n, &conn, asked, past.note(!fresh));
    let mut write: Vec<PathBuf> = std::iter::once(&n.cwd)
        .chain(&n.extra)
        .filter_map(|p| dunce::canonicalize(p).ok())
        .collect();
    write.dedup();
    let upto = b.msg.id.clone();
    n.remember(&id, &upto);
    let mut inbox = conn.listen(&id);
    let mut run = Run {
        n,
        conn: conn.clone(),
        session: id,
        roots: Roots {
            write,
            read: Vec::new(),
        },
        tag: upto.chars().rev().take(10).collect(),
        live: Live::default(),
        paused: false,
    };
    for early in std::mem::take(&mut inbox.early) {
        if let Incoming::Update(u) = early {
            run.settings(b, &u);
        }
    }
    let mut next = Some(blocks);
    let mut result = Ok(());
    while let Some(blocks) = next.take() {
        result = run.turn(b, &mut inbox, blocks).await;
        run.finish_open_files(b);
        run.n.show_last_changes(b).await;
        let chat = run.n.chat.id.clone();
        if std::mem::take(&mut run.paused) && result.is_ok() {
            let waiting = run.n.state.inbox.take(&chat);
            let asked: Vec<Message> = waiting.iter().map(|w| w.message.clone()).collect();
            if !asked.is_empty() {
                super::super::step_in(run.n.state, run.n.app, b, waiting);
                run.n.remember(&run.session, &b.msg.id);
                next = Some(message_blocks(run.n, &conn, &asked, None));
                continue;
            }
        }
        if result.is_ok()
            && let Some(note) = run.live.note.take()
        {
            next = Some(vec![json!({ "type": "text", "text": note })]);
        }
    }
    drop(inbox);
    if let Err(e) = &result {
        if e.kind == ErrorKind::Auth {
            let _ = acp::change(run.n.state, &provider, |c| c.needs_sign_in = true);
            acp::announce(run.n.state, run.n.app, &provider, None);
        }
        if conn.is_closed() || e.kind == ErrorKind::NotFound {
            conn.drop_session(&run.n.chat.id);
        }
    }
    result
}

async fn open(
    n: &Native<'_>,
    provider: &str,
    resume: Option<String>,
) -> AppResult<(Arc<Conn>, Session, bool)> {
    let state = n.state;
    let chat = &n.chat.id;
    let (conn, config) = acp::connect(state, provider).await?;
    let (servers, tools) = acp::shared_servers(state, &config, n.chat).await?;
    let can_reopen = conn.can.resume || conn.can.load;
    let alive = conn.session(chat).filter(|s| {
        s.cwd == n.cwd
            && resume.as_deref() == Some(s.id.as_str())
            && (s.tools == tools || !can_reopen)
    });
    let kept = alive.is_some();
    let (mut session, fresh) = match (alive, resume) {
        (Some(s), _) => (s, false),
        (None, Some(old)) => {
            conn.drop_session(chat);
            let quiet = conn.listen(&old);
            let back = acp::reopen(&conn, &old, &n.cwd, &n.extra, servers.clone()).await;
            drop(quiet);
            match back {
                Ok(setup) => (
                    Session {
                        id: old,
                        cwd: n.cwd.clone(),
                        options: options::read(&setup),
                        ..Default::default()
                    },
                    false,
                ),
                Err(e) if e.kind == ErrorKind::Auth || conn.is_closed() => return Err(e),
                Err(e) => {
                    log::info!("the earlier session could not be reopened: {}", e.message);
                    (new_session(n, &conn, servers).await?, true)
                }
            }
        }
        (None, None) => {
            conn.drop_session(chat);
            (new_session(n, &conn, servers).await?, true)
        }
    };
    let mut wanted: Vec<(String, String)> = Vec::new();
    if let Some(o) = session.options.iter().find(|o| options::is_model(o))
        && n.chat.model.model_id != acp::DEFAULT_MODEL
    {
        wanted.push((o.id.clone(), n.chat.model.model_id.clone()));
    }
    wanted.extend(acp::chosen(state, provider, Some(chat)));
    for (id, value) in wanted {
        let Some(o) = session
            .options
            .iter()
            .find(|o| o.id == id && o.value != value && options::accepts(o, &value))
        else {
            continue;
        };
        let (method, params) = options::change(&session.id, o, &value);
        match conn
            .request_within(method, params, Duration::from_secs(30))
            .await
        {
            Ok(reply) => {
                session.options = options::after_change(&session.options, &reply, &id, &value);
            }
            Err(e) => log::warn!("the agent refused {id} = {value}: {}", e.message),
        }
    }
    if !kept {
        session.tools = tools;
    }
    conn.set_session(chat, session.clone());
    if !session.options.is_empty() {
        learn(state, n.app, provider, chat, &conn, &session.options);
    }
    if config.needs_sign_in {
        let _ = acp::change(state, provider, |c| c.needs_sign_in = false);
        acp::announce(state, n.app, provider, None);
    }
    Ok((conn, session, fresh))
}

async fn new_session(n: &Native<'_>, conn: &Conn, servers: Vec<Value>) -> AppResult<Session> {
    let (id, setup) = acp::begin(conn, &n.cwd, &n.extra, servers).await?;
    Ok(Session {
        id,
        cwd: n.cwd.clone(),
        options: options::read(&setup),
        ..Default::default()
    })
}

fn learn(
    state: &AppState,
    app: &AppHandle,
    provider: &str,
    chat: &str,
    conn: &Conn,
    list: &[options::AgentOption],
) {
    let changed = acp::change(state, provider, |c| c.options = list.to_vec()).unwrap_or(false);
    if changed {
        acp::announce(state, app, provider, Some(chat));
    }
    if acp::keep_models(state, provider, conn.can.image, list).unwrap_or(false) {
        emit(app, AgentEvent::ModelsChanged {});
    }
}

impl Run<'_, '_> {
    async fn turn(
        &mut self,
        b: &mut MessageBuilder,
        inbox: &mut Listener,
        blocks: Vec<Value>,
    ) -> AppResult<()> {
        let conn = self.conn.clone();
        let cancel = self.n.cancel.clone();
        let reply = conn.request(
            "session/prompt",
            json!({ "sessionId": self.session, "prompt": blocks }),
        );
        tokio::pin!(reply);
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut deadline: Option<tokio::time::Instant> = None;
        let done_before = self.live.done.len();
        let result = loop {
            let limit = deadline.unwrap_or_else(tokio::time::Instant::now);
            tokio::select! {
                biased;
                _ = cancel.cancelled(), if deadline.is_none() => {
                    conn.notify("session/cancel", json!({ "sessionId": self.session }));
                    for (t, _) in self.live.screens.values() {
                        t.kill();
                    }
                    deadline = Some(tokio::time::Instant::now() + STOP_LIMIT);
                }
                _ = tokio::time::sleep_until(limit), if deadline.is_some() => {
                    log::warn!("{} did not stop in time", conn.launch.name);
                    conn.drop_session(&self.n.chat.id);
                    return Err(stopped());
                }
                item = inbox.rx.recv() => match item {
                    Some(Incoming::Update(u)) => self.update(b, &u),
                    Some(Incoming::Ask(ask)) => self.answer(b, ask, deadline.is_some()).await,
                    None => return Err(conn.exit_error()),
                },
                r = &mut reply => break r,
                _ = tick.tick() => {
                    self.show_output(b);
                    self.n.show_ready_changes(b);
                    super::super::checkpoint(self.n.state, b);
                    if !self.paused
                        && deadline.is_none()
                        && self.live.done.len() > done_before
                        && self.idle()
                        && self.n.state.inbox.waits(&self.n.chat.id)
                    {
                        self.paused = true;
                        conn.notify("session/cancel", json!({ "sessionId": self.session }));
                    }
                }
            }
        };
        self.show_output(b);
        if deadline.is_some() {
            return Err(stopped());
        }
        let result = result?;
        self.close_calls(b);
        self.spent(b, &result["usage"]);
        match result["stopReason"].as_str().unwrap_or("end_turn") {
            "max_tokens" => {
                b.push_error("The reply hit the model's output limit and was cut off.".into());
            }
            "max_turn_requests" => b.push_error(format!(
                "{} reached its own limit of steps for one message. Send another message to go on.",
                conn.launch.name
            )),
            "refusal" => b.push_error("The model declined this request.".into()),
            _ => {}
        }
        Ok(())
    }

    fn idle(&self) -> bool {
        self.live
            .calls
            .keys()
            .all(|id| self.live.done.contains(id) || self.live.denied.contains(id))
    }

    fn close_calls(&mut self, b: &mut MessageBuilder) {
        let open: Vec<String> = self
            .live
            .calls
            .keys()
            .filter(|id| !self.live.done.contains(*id) && !self.live.denied.contains(*id))
            .filter(|id| b.tool_mut(id).is_some())
            .cloned()
            .collect();
        for id in open {
            let call = self.live.calls.get(&id).cloned().unwrap_or_default();
            self.complete(b, &id, &call, &look(&call), false);
        }
    }

    fn spent(&self, b: &mut MessageBuilder, u: &Value) {
        let count = |keys: &[&str]| keys.iter().find_map(|k| u[*k].as_u64()).unwrap_or(0);
        let read = count(&["cachedReadTokens", "cacheReadTokens"]);
        let write = count(&["cachedWriteTokens", "cacheWriteTokens"]);
        let usage = Usage {
            input_tokens: count(&["inputTokens"]),
            output_tokens: count(&["outputTokens"]) + count(&["thoughtTokens"]),
            cache_read_tokens: read,
            cache_write_tokens: write,
            context_tokens: None,
            logged: None,
        };
        if usage.input_tokens + usage.output_tokens == 0 {
            return;
        }
        let total = b.msg.usage.get_or_insert_with(Usage::default);
        total.input_tokens += usage.input_tokens;
        total.output_tokens += usage.output_tokens;
        total.cache_read_tokens += usage.cache_read_tokens;
        total.cache_write_tokens += usage.cache_write_tokens;
    }

    fn settings(&mut self, b: &mut MessageBuilder, u: &Value) -> bool {
        let (state, app) = (self.n.state, self.n.app);
        let (provider, chat) = (self.n.cfg.id.clone(), self.n.chat.id.clone());
        match u["sessionUpdate"].as_str().unwrap_or_default() {
            "available_commands_update" => {
                let list = options::commands(u);
                self.conn
                    .change_session(&chat, |s| s.commands = list.clone());
                if acp::change(state, &provider, |c| c.commands = list).unwrap_or(false) {
                    acp::announce(state, app, &provider, Some(&chat));
                }
            }
            "config_option_update" => {
                let next = self.conn.change_session(&chat, |s| {
                    s.options = options::after_change(&s.options, u, "", "");
                    s.options.clone()
                });
                if let Some(next) = next {
                    learn(state, app, &provider, &chat, &self.conn, &next);
                }
            }
            "current_mode_update" => {
                let mode = u["currentModeId"]
                    .as_str()
                    .or_else(|| u["modeId"].as_str())
                    .unwrap_or_default()
                    .to_string();
                let next = self.conn.change_session(&chat, |s| {
                    options::mode_changed(&mut s.options, &mode);
                    s.options.clone()
                });
                if let Some(o) = next
                    .iter()
                    .flatten()
                    .find(|o| o.category.as_deref() == Some("mode") && o.value == mode)
                {
                    let mut chosen: BTreeMap<String, String> =
                        acp::chosen(state, &provider, Some(&chat));
                    chosen.insert(o.id.clone(), mode);
                    let _ = state.db.set_setting(&acp::chat_key(&chat), &chosen);
                    acp::announce(state, app, &provider, Some(&chat));
                }
            }
            "usage_update" => {
                let used = u["used"].as_u64().unwrap_or(0);
                if used > 0 {
                    b.msg
                        .usage
                        .get_or_insert_with(Usage::default)
                        .context_tokens = Some(used);
                    emit(
                        app,
                        AgentEvent::Usage {
                            chat_id: chat,
                            usage: b.msg.usage.clone().unwrap_or_default(),
                            context_tokens: used,
                        },
                    );
                }
                let size = u["size"].as_i64().unwrap_or(0);
                let model = &self.n.chat.model.model_id;
                if size > 0
                    && state
                        .db
                        .set_model_context(&provider, model, size)
                        .unwrap_or(false)
                {
                    emit(app, AgentEvent::ModelsChanged {});
                }
            }
            "session_info_update" => {
                let title = u["title"].as_str().unwrap_or_default().trim();
                super::super::title::suggested(state, app, &chat, title);
            }
            "notice" => {
                let text = [&u["title"], &u["description"]]
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(". ");
                super::super::turn::notice(app, &chat, Some(text).filter(|t| !t.is_empty()));
            }
            _ => return false,
        }
        true
    }

    fn update(&mut self, b: &mut MessageBuilder, u: &Value) {
        if self.settings(b, u) {
            return;
        }
        match u["sessionUpdate"].as_str().unwrap_or_default() {
            "agent_message_chunk" => {
                let mut text = say(&u["content"]);
                if text.is_empty() {
                    return;
                }
                self.finish_loose(b);
                let id = u["messageId"].as_str().map(str::to_owned);
                if id.is_some()
                    && self.live.said.is_some()
                    && id != self.live.said
                    && let Some(Part::Text { text: before }) = b.msg.parts.last()
                    && !before.ends_with('\n')
                {
                    text.insert_str(0, "\n\n");
                }
                self.live.said = id;
                self.n.ev(b, StreamEvent::Text(text));
            }
            "agent_thought_chunk" => {
                let text = say(&u["content"]);
                if !text.is_empty() {
                    self.n.ev(b, StreamEvent::Thinking(text));
                }
            }
            "tool_call" | "tool_call_update" => {
                if let Some(id) = self.merge(u) {
                    self.show(b, &id);
                }
            }
            "plan" => {
                let todos: Vec<Value> = u["entries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|e| {
                        json!({
                            "text": e["content"].as_str().unwrap_or_default(),
                            "status": todo_status(e["status"].as_str().unwrap_or_default()),
                        })
                    })
                    .collect();
                if !todos.is_empty() {
                    let id = format!("plan_{}", b.msg.id);
                    self.n.open(b, &id, "todo_write", json!({ "todos": todos }));
                    self.n.finish(b, &id, "", false, None);
                }
            }
            _ => {}
        }
    }

    fn merge(&mut self, u: &Value) -> Option<String> {
        let id = format!("{}_{}", self.tag, u["toolCallId"].as_str()?);
        let known = self
            .live
            .calls
            .entry(id.clone())
            .or_insert_with(|| json!({}));
        for (k, v) in u.as_object()? {
            if !v.is_null() && k != "sessionUpdate" && k != "toolCallId" {
                known[k] = v.clone();
            }
        }
        Some(id)
    }

    fn show(&mut self, b: &mut MessageBuilder, id: &str) {
        if self.live.done.contains(id) || self.live.denied.contains(id) {
            return;
        }
        let call = self.live.calls.get(id).cloned().unwrap_or_default();
        let look = look(&call);
        let status = call["status"].as_str().unwrap_or("pending");
        if look.edits {
            for p in &look.paths {
                self.watch(id, p);
            }
        }
        for c in call["content"].as_array().into_iter().flatten() {
            if c["type"] == "terminal"
                && let Some(t) = c["terminalId"].as_str()
                && let Some((_, shown)) = self.live.screens.get_mut(t)
            {
                *shown = Some(id.to_string());
            }
        }
        let meta = self.meta(&look);
        match b.tool_mut(id) {
            None => self.n.open(b, id, look.name, look.input.clone()),
            Some(c) => {
                let mut input = look.input.clone();
                if let Some(p) = input["path"].as_str() {
                    input["path"] = json!(self.n.shown(p));
                }
                if c.name != look.name || c.input != input {
                    update_call(self.n.app, b, id, |c| {
                        c.name = look.name.to_string();
                        c.input = input;
                    });
                }
            }
        }
        if let Some(meta) = meta
            && b.tool_mut(id).is_some_and(|c| c.meta.is_none())
        {
            update_call(self.n.app, b, id, |c| c.meta = Some(meta));
        }
        if status == "completed" || status == "failed" {
            self.complete(b, id, &call, &look, status == "failed");
        }
    }

    fn meta(&self, look: &Look) -> Option<ToolMeta> {
        if let Some(c) = &look.command {
            return Some(self.n.command_meta(c));
        }
        look.url.as_ref().map(|u| ToolMeta::Fetch {
            url: u.clone(),
            title: None,
            status: None,
        })
    }

    fn watch(&mut self, id: &str, path: &str) {
        let full = self.n.resolve(path);
        let files = self.live.files.entry(id.to_string()).or_default();
        if files.iter().any(|t| t.path == full) || full.is_dir() {
            return;
        }
        let loose = self.live.loose.iter().position(|t| t.path == full);
        files.push(match loose {
            Some(at) => self.live.loose.remove(at),
            None => Touched {
                before: std::fs::read(&full).ok(),
                path: full,
            },
        });
    }

    fn complete(
        &mut self,
        b: &mut MessageBuilder,
        id: &str,
        call: &Value,
        look: &Look,
        failed: bool,
    ) {
        self.show_output(b);
        self.live.done.insert(id.to_string());
        let mut text = Vec::new();
        let mut exit: Option<Exit> = None;
        for c in call["content"].as_array().into_iter().flatten() {
            match c["type"].as_str().unwrap_or_default() {
                "content" => text.push(say(&c["content"])),
                "terminal" => {
                    if let Some((t, _)) = c["terminalId"]
                        .as_str()
                        .and_then(|t| self.live.screens.get(t))
                    {
                        text.push(t.output().0);
                        exit = t.exit();
                    }
                }
                _ => {}
            }
        }
        let mut text = text.join("\n").trim().to_string();
        if text.is_empty() && !look.edits {
            text = raw_text(&call["rawOutput"]);
        }
        if failed && text.is_empty() {
            text = "This step failed.".into();
        }
        let code = exit
            .and_then(|e| e.code)
            .or_else(|| raw_exit(&call["rawOutput"]));
        let files = self.live.files.remove(id).unwrap_or_default();
        let mut changed: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
        for t in files {
            let now = std::fs::read(&t.path).ok();
            if now != t.before {
                changed.push((t.path, t.before));
                continue;
            }
            let Some(now) = now.and_then(|x| String::from_utf8(x).ok()) else {
                continue;
            };
            let diffs: Vec<_> = look
                .paths
                .iter()
                .filter(|p| self.n.resolve(p) == t.path)
                .flat_map(|p| diffs_for(call, p))
                .collect();
            if !failed
                && !diffs.is_empty()
                && let Some(before) = before_edit(&now, &diffs)
            {
                changed.push((t.path, before.map(String::into_bytes)));
            }
        }
        let touched: Vec<PathBuf> = changed.iter().map(|(p, _)| p.clone()).collect();
        let mut changed = changed.into_iter();
        if let Some((path, before)) = changed.next() {
            self.n.before.insert(
                id.to_string(),
                (path.to_string_lossy().into_owned(), before),
            );
        }
        self.n.finish(b, id, &text, failed, code);
        self.note_unasked(id, call, look, &touched);
        for (i, (path, before)) in changed.enumerate() {
            self.record(b, &format!("{id}:{}", i + 1), path, before);
        }
        keep(self.n.state, b);
    }

    fn note_unasked(&self, id: &str, call: &Value, look: &Look, touched: &[PathBuf]) {
        if self.live.asked.contains(id) {
            return;
        }
        let through_us = call["content"]
            .as_array()
            .is_some_and(|c| c.iter().any(|c| c["type"] == "terminal"));
        let on_its_own = match &look.command {
            Some(c) => {
                !through_us
                    && !self.may_run(c)
                    && !self.live.commands_ok.iter().any(|ok| same_command(ok, c))
            }
            None => touched.iter().any(|p| {
                let allowed = match self.n.chat.approval_mode {
                    ApprovalMode::FullAuto => true,
                    ApprovalMode::AutoEdit => self.inside(&p.to_string_lossy()),
                    ApprovalMode::Ask => false,
                };
                !allowed && !self.live.paths_ok.contains(p)
            }),
        };
        let provider = &self.n.cfg.id;
        if on_its_own && acp::change(self.n.state, provider, |c| c.unasked = true).unwrap_or(false)
        {
            acp::announce(self.n.state, self.n.app, provider, Some(&self.n.chat.id));
        }
    }

    fn record(&mut self, b: &mut MessageBuilder, id: &str, path: PathBuf, before: Option<Vec<u8>>) {
        let name = if before.is_none() {
            "write_file"
        } else {
            "edit_file"
        };
        let shown = path.to_string_lossy().into_owned();
        self.n.open(b, id, name, json!({ "path": shown }));
        self.n.before.insert(id.to_string(), (shown, before));
        self.n.finish(b, id, "", false, None);
    }

    fn finish_loose(&mut self, b: &mut MessageBuilder) {
        for t in std::mem::take(&mut self.live.loose) {
            if std::fs::read(&t.path).ok() != t.before {
                let id = format!("write_{}", crate::util::new_id().replace('-', ""));
                self.record(b, &id, t.path, t.before);
            }
        }
    }

    fn finish_open_files(&mut self, b: &mut MessageBuilder) {
        self.finish_loose(b);
        for (id, files) in std::mem::take(&mut self.live.files) {
            for (i, t) in files.into_iter().enumerate() {
                if std::fs::read(&t.path).ok() != t.before {
                    self.record(b, &format!("{id}:late{i}"), t.path, t.before);
                }
            }
        }
    }

    fn show_output(&mut self, b: &MessageBuilder) {
        for (t, call) in self.live.screens.values() {
            let Some(call) = call else { continue };
            let text = t.take_live();
            if !text.is_empty() {
                emit(
                    self.n.app,
                    AgentEvent::ToolOutputDelta {
                        chat_id: self.n.chat.id.clone(),
                        message_id: b.msg.id.clone(),
                        call_id: call.clone(),
                        text,
                    },
                );
            }
        }
    }

    async fn answer(&mut self, b: &mut MessageBuilder, ask: Ask, stopping: bool) {
        let p = &ask.params;
        match ask.method.as_str() {
            "session/request_permission" => {
                let outcome = if stopping {
                    None
                } else {
                    self.permission(b, p).await
                };
                let outcome = match outcome {
                    Some(id) => json!({ "outcome": "selected", "optionId": id }),
                    None => json!({ "outcome": "cancelled" }),
                };
                self.conn.reply(&ask.id, json!({ "outcome": outcome }));
            }
            "elicitation/create" => {
                let reply = if stopping {
                    json!({ "action": "cancel" })
                } else {
                    self.form(b, p).await
                };
                self.conn.reply(&ask.id, reply);
            }
            "fs/read_text_file" => self.reply(&ask.id, self.read(p)),
            "fs/write_text_file" => {
                let r = self.write(b, p, stopping).await;
                self.reply(&ask.id, r);
            }
            "terminal/create" => {
                let r = self.start_command(b, p, stopping).await;
                self.reply(&ask.id, r);
            }
            "terminal/wait_for_exit" => match self.screen(p) {
                Some(t) => {
                    let conn = self.conn.clone();
                    tokio::spawn(async move {
                        let e = t.wait().await;
                        conn.reply(&ask.id, json!({ "exitCode": e.code, "signal": e.signal }));
                    });
                }
                None => self.conn.refuse(&ask.id, -32002, "Unknown terminal"),
            },
            "terminal/output" | "terminal/kill" | "terminal/release" => {
                let Some(t) = self.screen(p) else {
                    return self.conn.refuse(&ask.id, -32002, "Unknown terminal");
                };
                let reply = match ask.method.as_str() {
                    "terminal/output" => {
                        let (output, truncated) = t.output();
                        let status = t
                            .exit()
                            .map(|e| json!({ "exitCode": e.code, "signal": e.signal }));
                        json!({ "output": output, "truncated": truncated, "exitStatus": status })
                    }
                    other => {
                        t.kill();
                        if other == "terminal/release" {
                            let id = p["terminalId"].as_str().unwrap_or_default();
                            self.release(b, id);
                        }
                        json!({})
                    }
                };
                self.conn.reply(&ask.id, reply);
            }
            _ => self.conn.refuse(&ask.id, -32601, "Method not found"),
        }
    }

    fn reply(&self, id: &Value, r: AppResult<Value>) {
        match r {
            Ok(v) => self.conn.reply(id, v),
            Err(e) => {
                let code = match e.kind {
                    ErrorKind::NotFound => -32002,
                    ErrorKind::Cancelled => -32800,
                    ErrorKind::Invalid | ErrorKind::Denied => -32602,
                    _ => -32603,
                };
                self.conn.refuse(id, code, &e.message);
            }
        }
    }

    async fn ask(
        &mut self,
        b: &mut MessageBuilder,
        id: &str,
        meta: Option<ToolMeta>,
    ) -> Option<Decision> {
        let conn = self.conn.clone();
        let decision = tokio::select! {
            d = self.n.decide(b, id, meta) => d,
            _ = conn.closed() => None,
        };
        if decision.is_none() {
            self.n.state.approvals.forget(id);
            self.n.run_status(RunStatus::Running);
        }
        decision
    }

    fn inside(&self, path: &str) -> bool {
        let full = self.n.resolve(path);
        self.roots
            .resolve_write(&full.to_string_lossy())
            .is_ok_and(|p| !guarded(&p))
    }

    fn may_run(&self, command: &str) -> bool {
        if tools::dangerous(command) {
            return false;
        }
        self.n.chat.approval_mode == ApprovalMode::FullAuto || self.n.command_allowed(command)
    }

    async fn permission(&mut self, b: &mut MessageBuilder, p: &Value) -> Option<String> {
        let id = self.merge(&p["toolCall"])?;
        let call = self.live.calls.get(&id).cloned().unwrap_or_default();
        let look = look(&call);
        let options = &p["options"];
        if wants_a_choice(&call, options) {
            return self.choose(b, &call, options).await;
        }
        self.live.asked.insert(id.clone());
        self.show(b, &id);
        let yes = pick(options, &["allow_once", "allow_always"]).map(str::to_owned);
        let no = pick(options, &["reject_once", "reject_always"]).map(str::to_owned);
        let kind = call["kind"].as_str().unwrap_or("other");
        let mode = self.n.chat.approval_mode;
        let here = !look.paths.is_empty() && look.paths.iter().all(|x| self.inside(x));
        let host = look.url.as_deref().and_then(host_of);
        let auto = if let Some(c) = &look.command {
            self.may_run(c) && (!look.guessed || mode == ApprovalMode::FullAuto)
        } else if mode == ApprovalMode::FullAuto
            || host.as_deref().is_some_and(|h| self.site_allowed(h))
        {
            true
        } else if look.edits {
            mode == ApprovalMode::AutoEdit && here
        } else {
            matches!(kind, "read" | "search") && here
        };
        let decision = if auto {
            Decision::Approve
        } else {
            let preview = self
                .preview(&call, &look)
                .or_else(|| self.meta(&look))
                .unwrap_or_else(|| step(&call, &look, options));
            self.ask(b, &id, Some(preview)).await?
        };
        match decision {
            Decision::Deny { note } => {
                self.live.denied.insert(id.clone());
                self.live.files.remove(&id);
                self.live.note = note.filter(|n| !n.trim().is_empty());
                let said = match &self.live.note {
                    Some(n) => format!("You said: {n}"),
                    None => "You denied this.".into(),
                };
                update_call(self.n.app, b, &id, |c| {
                    c.status = ToolStatus::Denied;
                    c.error = Some(said);
                });
                keep(self.n.state, b);
                no
            }
            d => {
                for path in &look.paths {
                    self.live.paths_ok.insert(self.n.resolve(path));
                }
                if let Some(c) = &look.command {
                    self.live.commands_ok.push(c.clone());
                    self.n.files_watched(&id, c).await;
                }
                let always = matches!(d, Decision::AlwaysAllow);
                if always && let Some(c) = &look.command {
                    self.n.allow_command(c);
                }
                if always && let Some(h) = &host {
                    let _ = self.n.state.db.add_approval_rule(None, "web_fetch", h);
                }
                let theirs = always && host.is_none() && (look.command.is_none() || look.guessed);
                if !auto {
                    update_call(self.n.app, b, &id, |c| c.status = ToolStatus::Running);
                    keep(self.n.state, b);
                }
                theirs
                    .then(|| pick(options, &["allow_always"]).map(str::to_owned))
                    .flatten()
                    .or(yes)
            }
        }
    }

    fn site_allowed(&self, host: &str) -> bool {
        self.n
            .state
            .db
            .approval_prefixes(&self.n.chat.project_ids, "web_fetch")
            .unwrap_or_default()
            .iter()
            .any(|h| host == h || host.ends_with(&format!(".{h}")))
    }

    fn preview(&self, call: &Value, look: &Look) -> Option<ToolMeta> {
        if !look.edits {
            return None;
        }
        let previews: Vec<ToolMeta> = look
            .paths
            .iter()
            .filter_map(|path| {
                let diffs = diffs_for(call, path);
                if diffs.is_empty() {
                    return None;
                }
                let full = self.n.resolve(path);
                let now = std::fs::read(&full).ok();
                let text = now.as_deref().map(String::from_utf8_lossy);
                let next = after_edit(text.as_deref(), &diffs);
                Some(diff_meta(
                    &self.n.shown(&full.to_string_lossy()),
                    now.as_deref(),
                    next.as_bytes(),
                ))
            })
            .collect();
        joined(previews)
    }

    async fn choose(
        &mut self,
        b: &mut MessageBuilder,
        call: &Value,
        options: &Value,
    ) -> Option<String> {
        let list: Vec<(String, String)> = options
            .as_array()?
            .iter()
            .filter_map(|o| {
                Some((
                    o["name"].as_str()?.to_string(),
                    o["optionId"].as_str()?.to_string(),
                ))
            })
            .collect();
        let title = reveal(call["title"].as_str().unwrap_or("Go on?")).into_owned();
        let detail = call["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["type"] == "content")
            .map(|c| say(&c["content"]))
            .collect::<Vec<_>>()
            .join("\n");
        if !detail.trim().is_empty() {
            self.n
                .ev(b, StreamEvent::Text(format!("{}\n", detail.trim())));
        }
        let labels = list.iter().map(|(n, _)| (n.clone(), None)).collect();
        match self.question(b, &title, labels).await? {
            Some(answer) => list
                .iter()
                .find(|(n, _)| *n == answer)
                .map(|(_, id)| id.clone())
                .or_else(|| {
                    self.live.note = Some(answer);
                    pick(options, &["reject_once", "reject_always"]).map(str::to_owned)
                }),
            None => pick(options, &["reject_once", "reject_always"]).map(str::to_owned),
        }
    }

    async fn question(
        &mut self,
        b: &mut MessageBuilder,
        question: &str,
        options: Vec<(String, Option<String>)>,
    ) -> Option<Option<String>> {
        let id = format!("ask_{}", crate::util::new_id().replace('-', ""));
        self.n
            .open(b, &id, "ask_user", json!({ "question": question }));
        let meta = ToolMeta::Question {
            question: question.to_string(),
            options: options
                .into_iter()
                .map(|(label, description)| QuestionOption { label, description })
                .collect(),
            multiple: false,
            answer: None,
        };
        let decision = self.ask(b, &id, Some(meta)).await?;
        let said = match decision {
            Decision::Answer { text } if !text.trim().is_empty() => Some(text.trim().to_string()),
            _ => None,
        };
        update_call(self.n.app, b, &id, |c| {
            c.status = ToolStatus::Done;
            if let Some(ToolMeta::Question { answer, .. }) = c.meta.as_mut() {
                *answer = said.clone();
            }
        });
        keep(self.n.state, b);
        Some(said)
    }

    async fn form(&mut self, b: &mut MessageBuilder, p: &Value) -> Value {
        let message = p["message"].as_str().unwrap_or("The agent has a question.");
        let cancel = json!({ "action": "cancel" });
        let decline = json!({ "action": "decline" });
        if p["mode"] == "url" {
            let url = p["url"].as_str().unwrap_or_default();
            if !url.starts_with("https://") && !url.starts_with("http://localhost") {
                return decline;
            }
            let choices = vec![
                (OPEN.to_string(), Some(url.to_string())),
                ("Not now".into(), None),
            ];
            return match self.question(b, message, choices).await {
                Some(Some(a)) if a == OPEN => {
                    use tauri_plugin_opener::OpenerExt;
                    let _ = self.n.app.opener().open_url(url, None::<&str>);
                    json!({ "action": "accept" })
                }
                Some(_) => decline,
                None => cancel,
            };
        }
        let mut content = serde_json::Map::new();
        let fields = p["requestedSchema"]["properties"].as_object();
        let single = fields.is_some_and(|f| f.len() == 1);
        for (name, field) in fields.into_iter().flatten() {
            let label = field["title"]
                .as_str()
                .or_else(|| field["description"].as_str())
                .unwrap_or(name);
            let question = if single {
                message.to_string()
            } else {
                format!("{message}\n{label}")
            };
            let choices = choices(field);
            let labels = choices.iter().map(|(l, _)| (l.clone(), None)).collect();
            match self.question(b, &question, labels).await {
                None => return cancel,
                Some(Some(a)) => {
                    content.insert(name.clone(), value_of(field, &choices, &a));
                }
                Some(None) => {
                    let needed = p["requestedSchema"]["required"]
                        .as_array()
                        .is_some_and(|r| r.iter().any(|x| x == name));
                    match &field["default"] {
                        Value::Null if needed => return decline,
                        Value::Null => {}
                        d => {
                            content.insert(name.clone(), d.clone());
                        }
                    }
                }
            }
        }
        json!({ "action": "accept", "content": content })
    }

    fn read(&self, p: &Value) -> AppResult<Value> {
        let path = self
            .roots
            .resolve_read(p["path"].as_str().unwrap_or_default())?;
        if std::fs::metadata(&path)?.len() > READ_LIMIT {
            return Err(AppError::invalid("That file is too large to read."));
        }
        let text = String::from_utf8(std::fs::read(&path)?)
            .map_err(|_| AppError::invalid("That file isn't text."))?;
        let from = p["line"].as_u64().unwrap_or(1).max(1) as usize - 1;
        let content = match (from, p["limit"].as_u64()) {
            (0, None) => text,
            (from, limit) => text
                .split_inclusive('\n')
                .skip(from)
                .take(limit.map_or(usize::MAX, |n| n as usize))
                .collect(),
        };
        Ok(json!({ "content": content }))
    }

    async fn write(
        &mut self,
        b: &mut MessageBuilder,
        p: &Value,
        stopping: bool,
    ) -> AppResult<Value> {
        let path = self
            .roots
            .resolve_write(p["path"].as_str().unwrap_or_default())?;
        let content = p["content"].as_str().unwrap_or_default();
        if stopping {
            return Err(stopped());
        }
        let before = std::fs::read(&path).ok();
        let allowed = self.live.paths_ok.contains(&path)
            || match self.n.chat.approval_mode {
                ApprovalMode::FullAuto => true,
                ApprovalMode::AutoEdit => !guarded(&path),
                ApprovalMode::Ask => false,
            };
        let owner = self
            .live
            .files
            .iter()
            .find(|(id, files)| {
                !self.live.done.contains(*id) && files.iter().any(|t| t.path == path)
            })
            .map(|(id, _)| id.clone());
        if !allowed && before.as_deref() != Some(content.as_bytes()) {
            let shown = self.n.shown(&path.to_string_lossy());
            let id = match &owner {
                Some(id) => id.clone(),
                None => {
                    let id = format!("write_{}", crate::util::new_id().replace('-', ""));
                    let name = if before.is_none() {
                        "write_file"
                    } else {
                        "edit_file"
                    };
                    self.n.open(b, &id, name, json!({ "path": shown }));
                    id
                }
            };
            let preview = diff_meta(&shown, before.as_deref(), content.as_bytes());
            let decision = self.ask(b, &id, Some(preview)).await.ok_or_else(stopped)?;
            if let Decision::Deny { note } = decision {
                self.live.denied.insert(id.clone());
                self.live.files.remove(&id);
                let said = note
                    .filter(|n| !n.trim().is_empty())
                    .map_or("The user denied this change.".to_string(), |n| {
                        format!("The user denied this change and said: {n}")
                    });
                update_call(self.n.app, b, &id, |c| {
                    c.status = ToolStatus::Denied;
                    c.error = Some(said.clone());
                });
                return Err(AppError::denied(said));
            }
            self.live.paths_ok.insert(path.clone());
            update_call(self.n.app, b, &id, |c| c.status = ToolStatus::Running);
            if owner.is_none() {
                self.store(&path, content)?;
                self.n
                    .before
                    .insert(id.clone(), (path.to_string_lossy().into_owned(), before));
                self.n.finish(b, &id, "", false, None);
                self.live.done.insert(id);
                return Ok(json!({}));
            }
        }
        self.store(&path, content)?;
        if owner.is_none() && !self.live.loose.iter().any(|t| t.path == path) {
            self.live.loose.push(Touched { path, before });
        }
        Ok(json!({}))
    }

    fn store(&self, path: &Path, content: &str) -> AppResult<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::util::write_atomic(path, content.as_bytes())?;
        Ok(())
    }

    fn screen(&self, p: &Value) -> Option<Arc<Terminal>> {
        let id = p["terminalId"].as_str()?;
        self.live
            .screens
            .get(id)
            .map(|(t, _)| t.clone())
            .or_else(|| {
                self.conn
                    .session(&self.n.chat.id)?
                    .terminals
                    .get(id)
                    .cloned()
            })
    }

    fn release(&mut self, b: &mut MessageBuilder, id: &str) {
        self.show_output(b);
        self.conn
            .change_session(&self.n.chat.id, |s| s.terminals.remove(id));
        if let Some(call) = self.live.own_screens.remove(id)
            && let Some((t, _)) = self.live.screens.get(id)
        {
            let (text, _) = t.output();
            let code = t.exit().and_then(|e| e.code);
            self.live.done.insert(call.clone());
            self.n.finish(b, &call, &text, false, code);
        }
    }

    async fn start_command(
        &mut self,
        b: &mut MessageBuilder,
        p: &Value,
        stopping: bool,
    ) -> AppResult<Value> {
        if stopping {
            return Err(stopped());
        }
        let program = p["command"].as_str().unwrap_or_default().trim().to_string();
        if program.is_empty() {
            return Err(AppError::invalid("command is empty"));
        }
        let args: Vec<String> = p["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_owned))
            .collect();
        let whole = acp::quoted(&program, &args);
        let shown = match args.as_slice() {
            [flag, script] if flag.ends_with('c') && flag.starts_with('-') => script.clone(),
            [] => program.clone(),
            _ => whole.clone(),
        };
        let cwd = match p["cwd"].as_str().filter(|c| !c.is_empty()) {
            Some(c) => self.roots.resolve_read(c)?,
            None => self.n.cwd.clone(),
        };
        let mut owner = self
            .live
            .calls
            .iter()
            .filter(|(id, _)| !self.live.done.contains(*id) && !self.live.denied.contains(*id))
            .find(|(_, c)| look(c).command.is_some_and(|c| same_command(&c, &shown)))
            .map(|(id, _)| id.clone());
        let approved = self
            .live
            .commands_ok
            .iter()
            .any(|c| same_command(c, &shown) || same_command(c, &whole));
        if !approved && !self.may_run(&shown) {
            let id = match &owner {
                Some(id) => id.clone(),
                None => self.open_command(b, &shown),
            };
            let meta = self.n.command_meta(&shown);
            match self.ask(b, &id, Some(meta)).await.ok_or_else(stopped)? {
                Decision::Deny { note } => {
                    self.live.denied.insert(id.clone());
                    let said = note
                        .filter(|n| !n.trim().is_empty())
                        .map_or("The user denied this command.".to_string(), |n| {
                            format!("The user denied this command and said: {n}")
                        });
                    update_call(self.n.app, b, &id, |c| {
                        c.status = ToolStatus::Denied;
                        c.error = Some(said.clone());
                    });
                    return Err(AppError::denied(said));
                }
                d => {
                    if matches!(d, Decision::AlwaysAllow) {
                        self.n.allow_command(&shown);
                    }
                    update_call(self.n.app, b, &id, |c| c.status = ToolStatus::Running);
                }
            }
            if owner.is_none() {
                owner = Some(id.clone());
                self.live.own_screens.insert(String::new(), id);
            }
        }
        let env: Vec<(String, String)> = p["env"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| Some((e["name"].as_str()?.into(), e["value"].as_str()?.into())))
            .collect();
        let limit = p["outputByteLimit"].as_u64().map(|n| n as usize);
        if let Some(id) = &owner {
            self.n.files_watched(id, &shown).await;
        }
        let terminal = Arc::new(Terminal::spawn(
            &program,
            &args,
            &env,
            &cwd,
            limit,
            safebox::for_chat(self.n.state, self.n.chat).as_deref(),
        )?);
        let id = format!("term_{}", crate::util::new_id().replace('-', ""));
        if let Some(call) = self.live.own_screens.remove("") {
            self.live.own_screens.insert(id.clone(), call);
        }
        self.conn.change_session(&self.n.chat.id, |s| {
            s.terminals.insert(id.clone(), terminal.clone())
        });
        self.live.screens.insert(id.clone(), (terminal, owner));
        Ok(json!({ "terminalId": id }))
    }

    fn open_command(&mut self, b: &mut MessageBuilder, command: &str) -> String {
        let id = format!("run_{}", crate::util::new_id().replace('-', ""));
        self.n
            .open(b, &id, "run_command", json!({ "command": command }));
        id
    }
}

fn host_of(address: &str) -> Option<String> {
    url::Url::parse(address)
        .ok()?
        .host_str()
        .map(|h| h.to_lowercase())
}

fn joined(mut all: Vec<ToolMeta>) -> Option<ToolMeta> {
    if all.len() < 2 {
        return all.pop();
    }
    let count = all.len();
    let (mut up, mut down, mut out) = (0, 0, Vec::new());
    for meta in all {
        let ToolMeta::Diff {
            path,
            added,
            removed,
            lines,
            ..
        } = meta
        else {
            continue;
        };
        up += added;
        down += removed;
        out.push(DiffLine {
            kind: DiffKind::Hunk,
            text: path,
            old_no: None,
            new_no: None,
        });
        out.extend(lines);
    }
    Some(ToolMeta::Diff {
        path: format!("{count} files"),
        added: up,
        removed: down,
        lines: out,
        created: None,
        outside: None,
    })
}

fn step(call: &Value, look: &Look, options: &Value) -> ToolMeta {
    let mut details: Vec<String> = call["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["type"] == "content")
        .map(|c| say(&c["content"]))
        .filter(|t| !t.trim().is_empty())
        .collect();
    match &call["rawInput"] {
        Value::Null => details.extend(look.paths.iter().cloned()),
        Value::String(s) => details.push(s.clone()),
        raw if raw.as_object().is_some_and(|o| o.is_empty()) => {
            details.extend(look.paths.iter().cloned());
        }
        raw => details.push(serde_json::to_string_pretty(raw).unwrap_or_default()),
    }
    let mut details = details.join("\n");
    if details.len() > MAX_DETAILS {
        details.truncate(details.floor_char_boundary(MAX_DETAILS));
        details.push_str("\n…");
    }
    let title = call["title"].as_str().unwrap_or_default().trim();
    ToolMeta::Step {
        title: if title.is_empty() {
            "Use a tool".to_string()
        } else {
            reveal(title).into_owned()
        },
        details: Some(reveal(&details).into_owned()).filter(|d| !d.is_empty()),
        always: options
            .as_array()
            .into_iter()
            .flatten()
            .find(|o| o["kind"] == "allow_always")
            .map(|o| o["name"].as_str().unwrap_or("Always allow").to_string()),
    }
}

fn choices(field: &Value) -> Vec<(String, Value)> {
    if field["type"] == "boolean" {
        return vec![("Yes".into(), json!(true)), ("No".into(), json!(false))];
    }
    let source = if field["type"] == "array" {
        &field["items"]
    } else {
        field
    };
    if let Some(list) = source["oneOf"]
        .as_array()
        .or_else(|| source["anyOf"].as_array())
    {
        return list
            .iter()
            .filter(|o| !o["const"].is_null())
            .map(|o| {
                let plain = o["const"].as_str().unwrap_or_default().to_string();
                (
                    o["title"].as_str().map_or(plain, str::to_owned),
                    o["const"].clone(),
                )
            })
            .collect();
    }
    let names = source["enumNames"].as_array();
    source["enum"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, v)| {
            let plain = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let name = names
                .and_then(|n| n.get(i))
                .and_then(Value::as_str)
                .map_or(plain, str::to_owned);
            (name, v.clone())
        })
        .collect()
}

fn value_of(field: &Value, choices: &[(String, Value)], answer: &str) -> Value {
    let known = choices.iter().find(|(l, _)| l == answer).map(|(_, v)| v);
    let one = known
        .cloned()
        .unwrap_or_else(|| match field["type"].as_str().unwrap_or_default() {
            "integer" => answer.parse::<i64>().map_or(json!(answer), |n| json!(n)),
            "number" => answer.parse::<f64>().map_or(json!(answer), |n| json!(n)),
            _ => json!(answer),
        });
    if field["type"] == "array" {
        json!([one])
    } else {
        one
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_calls_become_familiar_steps() {
        let l = look(&json!({ "kind": "edit", "title": "Edit", "content": [
            { "type": "diff", "path": "/p/a.rs", "oldText": null, "newText": "x" }] }));
        assert_eq!((l.name, l.edits), ("write_file", true));
        assert_eq!(l.paths, ["/p/a.rs"]);
        let l = look(&json!({ "kind": "execute", "title": "`ls -la`" }));
        assert_eq!(l.command.as_deref(), Some("ls -la"));
        let l = look(
            &json!({ "kind": "execute", "title": "Run", "rawInput": { "command": ["bash", "-lc", "ls"] } }),
        );
        assert_eq!(l.command.as_deref(), Some("bash -lc ls"));
        let l =
            look(&json!({ "kind": "read", "title": "Read", "locations": [{ "path": "/p/b.rs" }] }));
        assert_eq!(
            (l.name, l.input["path"].as_str()),
            ("read_file", Some("/p/b.rs"))
        );
        let l = look(&json!({ "kind": "think", "title": "Weighing options" }));
        assert_eq!(
            (l.name, l.input["title"].as_str()),
            ("agent_tool", Some("Weighing options"))
        );
    }

    #[test]
    fn the_text_before_an_edit_can_be_rebuilt() {
        let d = |o: Option<&str>, n: &str| (o.map(str::to_owned), n.to_string());
        assert_eq!(
            before_edit("one TWO three", &[d(Some("two"), "TWO")]),
            Some(Some("one two three".into()))
        );
        assert_eq!(before_edit("new", &[d(None, "new")]), Some(None));
        assert_eq!(before_edit("a a", &[d(Some("b"), "a")]), None);
        assert_eq!(before_edit("same", &[d(Some("x"), "y")]), None);
        assert_eq!(after_edit(Some("one two"), &[d(Some("two"), "2")]), "one 2");
        assert_eq!(after_edit(None, &[d(None, "hi")]), "hi");
    }

    #[test]
    fn an_approval_only_covers_the_same_command() {
        assert!(same_command("npm test", "bash -lc 'npm test'"));
        assert!(!same_command("npm test", "npm test && rm -rf ."));
        assert!(!same_command("", ""));
    }

    #[test]
    fn permission_options_with_several_answers_are_a_question() {
        let simple = json!([
            { "optionId": "y", "name": "Allow", "kind": "allow_once" },
            { "optionId": "a", "name": "Always", "kind": "allow_always" },
            { "optionId": "n", "name": "No", "kind": "reject_once" }
        ]);
        assert!(!wants_a_choice(&json!({ "kind": "edit" }), &simple));
        assert!(wants_a_choice(&json!({ "kind": "switch_mode" }), &simple));
        assert_eq!(pick(&simple, &["reject_always", "reject_once"]), Some("n"));
        let plan = json!([
            { "optionId": "1", "name": "Yes, edit freely", "kind": "allow_always" },
            { "optionId": "2", "name": "Yes, ask me", "kind": "allow_always" }
        ]);
        assert!(wants_a_choice(&json!({}), &plan));
    }

    #[test]
    fn an_unknown_step_shows_what_it_will_do() {
        let call = json!({ "title": "Send mail", "rawInput": { "to": "someone" } });
        let options =
            json!([{ "optionId": "a", "name": "Trust this tool", "kind": "allow_always" }]);
        let ToolMeta::Step {
            title,
            details,
            always,
        } = step(&call, &look(&call), &options)
        else {
            panic!()
        };
        assert_eq!(title, "Send mail");
        assert!(details.unwrap().contains("someone"));
        assert_eq!(always.as_deref(), Some("Trust this tool"));
    }

    #[test]
    fn several_files_make_one_preview() {
        let one = diff_meta("a.txt", Some(b"1\n"), b"2\n");
        let two = diff_meta("b.txt", None, b"new\n");
        let Some(ToolMeta::Diff {
            path,
            added,
            removed,
            lines,
            ..
        }) = joined(vec![one, two])
        else {
            panic!()
        };
        assert_eq!((path.as_str(), added, removed), ("2 files", 2, 1));
        assert!(lines.iter().any(|l| l.text == "b.txt"));
    }

    #[test]
    fn form_answers_keep_their_type() {
        let f = json!({ "type": "string", "oneOf": [{ "const": "s", "title": "Small" }] });
        assert_eq!(value_of(&f, &choices(&f), "Small"), json!("s"));
        let f = json!({ "type": "boolean" });
        assert_eq!(value_of(&f, &choices(&f), "No"), json!(false));
        let f = json!({ "type": "integer" });
        assert_eq!(value_of(&f, &choices(&f), "7"), json!(7));
    }
}
