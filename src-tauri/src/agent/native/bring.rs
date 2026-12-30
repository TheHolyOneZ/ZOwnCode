use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};

use ts_rs::TS;

use super::*;
use crate::domain::{
    ChatMode, DiffKind, DiffLine, Effort, ModelRef, Part, TodoItem, TodoStatus, ToolCall,
};
use crate::util::{new_id, now_ms};

const HEAD: u64 = 512 * 1024;
const TAIL: u64 = 192 * 1024;
const TITLE: usize = 90;
const MOST_IMAGES: usize = 40;
const LOOKERS: usize = 6;
const BROUGHT: &str = "cli.brought";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CliTool {
    Claude,
    Codex,
}

impl CliTool {
    fn kind(self) -> ProviderKind {
        match self {
            Self::Claude => ProviderKind::ClaudeCode,
            Self::Codex => ProviderKind::Codex,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CliChat {
    pub tool: CliTool,
    pub id: String,
    pub path: String,
    pub title: String,
    pub folder: String,
    pub at: i64,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
}

struct Home {
    tool: CliTool,
    dir: PathBuf,
    provider: Option<String>,
}

fn homes(state: &AppState) -> Vec<Home> {
    let user = cc::home().unwrap_or_default();
    let rows = state.db.list_providers().unwrap_or_default();
    let mut out: Vec<Home> = Vec::new();
    let mut add = |tool: CliTool, dir: PathBuf, provider: Option<String>| {
        let dir = dunce::canonicalize(&dir).unwrap_or(dir);
        match out.iter_mut().find(|h| h.tool == tool && h.dir == dir) {
            Some(h) => h.provider = h.provider.take().or(provider),
            None => out.push(Home {
                tool,
                dir,
                provider,
            }),
        }
    };
    for row in rows {
        let (tool, usual) = match row.kind {
            ProviderKind::ClaudeCode => (CliTool::Claude, ".claude"),
            ProviderKind::Codex => (CliTool::Codex, ".codex"),
            _ => continue,
        };
        let dir = row
            .headers
            .iter()
            .find(|(k, v)| k == cc::PROFILE_KEY && !v.is_empty())
            .map_or_else(|| user.join(usual), |(_, v)| PathBuf::from(v));
        add(tool, dir, Some(row.id));
    }
    add(CliTool::Claude, user.join(".claude"), None);
    add(CliTool::Codex, user.join(".codex"), None);
    out
}

fn below(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.is_dir() {
            if depth > 0 {
                out.extend(below(&path, depth - 1));
            }
        } else if depth == 0 && path.extension().is_some_and(|x| x == "jsonl") {
            out.push(path);
        }
    }
    out
}

fn logs_in(home: &Home) -> Vec<PathBuf> {
    match home.tool {
        CliTool::Claude => below(&home.dir.join("projects"), 1),
        CliTool::Codex => below(&home.dir.join("sessions"), 3),
    }
}

fn ends_of(path: &Path) -> std::io::Result<(String, String)> {
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    let mut head = Vec::new();
    (&mut f).take(HEAD).read_to_end(&mut head)?;
    let mut tail = Vec::new();
    if size > HEAD {
        f.seek(SeekFrom::Start(size.saturating_sub(TAIL).max(HEAD)))?;
        f.read_to_end(&mut tail)?;
    }
    Ok((
        String::from_utf8_lossy(&head).into_owned(),
        String::from_utf8_lossy(&tail).into_owned(),
    ))
}

fn values(text: &str) -> impl Iterator<Item = Value> {
    text.lines().filter_map(|l| serde_json::from_str(l).ok())
}

fn values_with<'a>(text: &'a str, marks: &'a [&str]) -> impl Iterator<Item = Value> + 'a {
    text.lines()
        .filter(|l| marks.iter().any(|m| l.contains(m)))
        .filter_map(|l| serde_json::from_str(l).ok())
}

fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= TITLE {
        return line;
    }
    let cut: String = line.chars().take(TITLE - 1).collect();
    format!("{}…", cut.trim_end())
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let from = text.find(&format!("<{name}>"))? + name.len() + 2;
    let to = text[from..].find(&format!("</{name}>"))? + from;
    Some(text[from..to].trim())
}

fn typed(text: &str) -> Option<String> {
    let t = text.trim();
    if t.starts_with("<command-message>") {
        let name = tag(t, "command-name")?;
        let args = tag(t, "command-args").unwrap_or_default();
        return Some(format!("{name} {args}").trim().to_string());
    }
    let ours = [
        "<command-name>",
        "<local-command",
        "<task-notification>",
        "<system-reminder>",
        "<environment_context>",
        "<user_instructions>",
        "<user_shell_command>",
        "<turn_aborted>",
        "<image name=",
        "</image>",
        "<bash-",
        "[Request interrupted",
    ];
    (!t.is_empty() && !ours.iter().any(|o| t.starts_with(o))).then(|| t.to_string())
}

fn by_user(v: &Value) -> bool {
    v["type"] == "user"
        && v["isSidechain"] != true
        && v["isMeta"] != true
        && v["isCompactSummary"] != true
}

fn said_by_user(v: &Value) -> Option<String> {
    if !by_user(v) {
        return None;
    }
    match &v["message"]["content"] {
        Value::String(s) => typed(s),
        Value::Array(list) => list
            .iter()
            .filter(|b| b["type"] == "text")
            .find_map(|b| typed(b["text"].as_str()?)),
        _ => None,
    }
}

struct Found {
    id: String,
    title: String,
    folder: String,
}

fn look_claude(path: &Path) -> Option<Found> {
    let (head, tail) = ends_of(path).ok()?;
    let mut folder = String::new();
    let mut said = None;
    let mut named = [None, None];
    for v in values_with(&head, &["\"type\":\"user\""]) {
        if v["entrypoint"]
            .as_str()
            .is_some_and(|e| e.starts_with("sdk"))
        {
            return None;
        }
        if folder.is_empty()
            && let Some(cwd) = v["cwd"].as_str()
        {
            folder = cwd.to_string();
        }
        if said.is_none() {
            said = said_by_user(&v);
        }
    }
    let titles = ["\"customTitle\"", "\"aiTitle\""];
    for v in values_with(&head, &titles).chain(values_with(&tail, &titles)) {
        for (i, (kind, key)) in [("custom-title", "customTitle"), ("ai-title", "aiTitle")]
            .iter()
            .enumerate()
        {
            if v["type"] == *kind
                && let Some(t) = v[*key].as_str().filter(|t| !t.trim().is_empty())
            {
                named[i] = Some(t.to_string());
            }
        }
    }
    let said = said?;
    let [own, given] = named;
    Some(Found {
        id: path.file_stem()?.to_string_lossy().into_owned(),
        title: short(&own.or(given).unwrap_or(said)),
        folder,
    })
}

fn look_codex(path: &Path, names: &HashMap<String, String>) -> Option<Found> {
    let (head, _) = ends_of(path).ok()?;
    let mut all = values_with(&head, &["session_meta", "\"role\":\"user\""]);
    let meta = all.next().filter(|v| v["type"] == "session_meta")?;
    let meta = &meta["payload"];
    if meta["originator"] == "codex_exec" || meta["source"].is_object() {
        return None;
    }
    let id = meta["id"].as_str().or(meta["session_id"].as_str())?;
    let said = all.find_map(|v| codex_said(&v))?;
    Some(Found {
        id: id.to_string(),
        title: short(names.get(id).unwrap_or(&said)),
        folder: meta["cwd"].as_str().unwrap_or_default().to_string(),
    })
}

fn codex_said(v: &Value) -> Option<String> {
    let p = &v["payload"];
    if v["type"] != "response_item" || p["type"] != "message" || p["role"] != "user" {
        return None;
    }
    p["content"]
        .as_array()?
        .iter()
        .filter(|c| c["type"] == "input_text")
        .find_map(|c| typed(c["text"].as_str()?))
}

fn codex_names(home: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(home.join("session_index.jsonl"))
        .map(|text| {
            values(&text)
                .filter_map(|v| {
                    let name = v["thread_name"].as_str().filter(|n| !n.trim().is_empty())?;
                    Some((v["id"].as_str()?.to_string(), name.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn brought(state: &AppState) -> HashMap<String, String> {
    let all: HashMap<String, String> = state
        .db
        .get_setting(BROUGHT)
        .ok()
        .flatten()
        .unwrap_or_default();
    all.into_iter()
        .filter(|(_, chat)| state.db.get_chat(chat).is_ok())
        .collect()
}

fn changed_at(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

pub fn list(state: &AppState) -> Vec<CliChat> {
    let known = brought(state);
    let mut out = Vec::new();
    for home in homes(state) {
        let names = if home.tool == CliTool::Codex {
            codex_names(&home.dir)
        } else {
            HashMap::new()
        };
        let paths = logs_in(&home);
        let share = paths.len().div_ceil(LOOKERS).max(1);
        let look = |path: &PathBuf| -> Option<CliChat> {
            let f = match home.tool {
                CliTool::Claude => look_claude(path),
                CliTool::Codex => look_codex(path, &names),
            }?;
            Some(CliChat {
                tool: home.tool,
                chat_id: known.get(&f.id).cloned(),
                id: f.id,
                path: path.to_string_lossy().into_owned(),
                title: f.title,
                folder: f.folder,
                at: changed_at(path),
            })
        };
        std::thread::scope(|s| {
            let look = &look;
            let all: Vec<_> = paths
                .chunks(share)
                .map(|some| s.spawn(move || some.iter().filter_map(look).collect::<Vec<_>>()))
                .collect();
            for one in all {
                out.extend(one.join().unwrap_or_default());
            }
        });
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.at));
    out
}

fn when(v: &Value) -> i64 {
    v["timestamp"]
        .as_str()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map_or(0, |t| t.timestamp_millis())
}

struct Reading {
    chat_id: String,
    cwd: PathBuf,
    done: Vec<Message>,
    now: Option<Message>,
    model: Option<String>,
    images: usize,
    at: i64,
}

impl Reading {
    fn new(chat_id: &str, cwd: PathBuf) -> Self {
        Self {
            chat_id: chat_id.to_string(),
            cwd,
            done: Vec::new(),
            now: None,
            model: None,
            images: 0,
            at: 0,
        }
    }

    fn message(&mut self, role: Role, at: i64) -> Message {
        self.at = at.max(self.at + 1);
        Message {
            id: new_id(),
            chat_id: self.chat_id.clone(),
            role,
            parts: Vec::new(),
            model: None,
            provider_id: None,
            usage: None,
            created_at: self.at,
            duration_ms: None,
        }
    }

    fn close(&mut self) {
        if let Some(m) = self.now.take().filter(|m| !m.parts.is_empty()) {
            self.done.push(m);
        }
    }

    fn asked(&mut self, at: i64, parts: Vec<Part>) {
        if parts.is_empty() {
            return;
        }
        self.close();
        let mut m = self.message(Role::User, at);
        m.parts = parts;
        self.done.push(m);
    }

    fn reply(&mut self, at: i64) -> &mut Message {
        let mut m = match self.now.take() {
            Some(m) => m,
            None => {
                let mut m = self.message(Role::Assistant, at);
                m.model.clone_from(&self.model);
                m
            }
        };
        if at > m.created_at {
            m.duration_ms = Some(at - m.created_at);
        }
        self.now.insert(m)
    }

    fn say(&mut self, at: i64, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let m = self.reply(at);
        m.parts.push(Part::Text { text: text.into() });
    }

    fn think(&mut self, at: i64, text: &str, ms: Option<u64>) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.reply(at).parts.push(Part::Thinking {
            text: text.into(),
            duration_ms: ms,
            streaming: None,
            opaque: None,
        });
    }

    fn tool(&mut self, at: i64, id: &str, name: &str, input: Value, meta: Option<ToolMeta>) {
        self.reply(at).parts.push(Part::Tool {
            call: ToolCall {
                id: id.to_string(),
                name: name.to_string(),
                input,
                status: ToolStatus::Done,
                output: None,
                error: None,
                duration_ms: None,
                meta,
                checks: None,
                opaque: None,
                cut: None,
            },
        });
    }

    fn call(&mut self, id: &str) -> Option<&mut ToolCall> {
        self.now
            .iter_mut()
            .chain(self.done.iter_mut().rev().take(4))
            .flat_map(|m| m.parts.iter_mut().rev())
            .find_map(|p| match p {
                Part::Tool { call } if call.id == id => Some(call),
                _ => None,
            })
    }

    fn picture(&mut self, media_type: &str, data: &str) -> Option<Part> {
        if self.images >= MOST_IMAGES || data.is_empty() {
            return None;
        }
        self.images += 1;
        Some(Part::Image {
            media_type: media_type.to_string(),
            data: data.to_string(),
            name: None,
            cut: None,
        })
    }

    fn command(&self, command: &str) -> ToolMeta {
        ToolMeta::Command {
            command: crate::util::reveal(command).into_owned(),
            cwd: self.cwd.to_string_lossy().into_owned(),
            exit_code: Some(0),
            changed: None,
            terminal: None,
            files: None,
        }
    }

    fn finish(mut self) -> (Vec<Message>, Option<String>) {
        self.close();
        while self.done.last().is_some_and(|m| m.role == Role::User) {
            self.done.pop();
        }
        (self.done, self.model)
    }
}

fn result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(list) => list
            .iter()
            .filter_map(|b| match b["type"].as_str() {
                Some("text" | "input_text" | "output_text") => {
                    b["text"].as_str().map(str::to_owned)
                }
                Some("image") => Some("(picture)".into()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn thread_of(all: Vec<Value>) -> Vec<Value> {
    let mut at: HashMap<String, usize> = HashMap::new();
    for (i, v) in all.iter().enumerate() {
        if let Some(id) = v["uuid"].as_str() {
            at.insert(id.to_string(), i);
        }
    }
    let last = all.iter().rposition(|v| {
        matches!(v["type"].as_str(), Some("user" | "assistant")) && v["isSidechain"] != true
    });
    let mut keep = HashSet::new();
    let mut next = last;
    while let Some(i) = next {
        if !keep.insert(i) {
            break;
        }
        next = [&all[i]["parentUuid"], &all[i]["logicalParentUuid"]]
            .iter()
            .find_map(|p| at.get(p.as_str()?).copied());
    }
    let mut kept_messages: HashSet<String> = HashSet::new();
    for i in &keep {
        if let Some(id) = all[*i]["message"]["id"].as_str() {
            kept_messages.insert(id.to_string());
        }
    }
    let calls: HashSet<String> = all
        .iter()
        .filter(|v| {
            v["message"]["id"]
                .as_str()
                .is_some_and(|id| kept_messages.contains(id))
        })
        .flat_map(|v| {
            v["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|b| Some(b["id"].as_str()?.to_string()))
                .collect::<Vec<_>>()
        })
        .collect();
    all.into_iter()
        .enumerate()
        .filter(|(i, v)| {
            v["isSidechain"] != true
                && (keep.contains(i)
                    || v["message"]["id"]
                        .as_str()
                        .is_some_and(|id| kept_messages.contains(id))
                    || v["message"]["content"][0]["tool_use_id"]
                        .as_str()
                        .is_some_and(|id| calls.contains(id)))
        })
        .map(|(_, v)| v)
        .collect()
}

fn todos(input: &Value) -> Vec<TodoItem> {
    input["todos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| TodoItem {
            text: t["content"].as_str().unwrap_or_default().to_string(),
            status: match todo_status(t["status"].as_str().unwrap_or_default()) {
                "done" => TodoStatus::Done,
                "in_progress" => TodoStatus::InProgress,
                _ => TodoStatus::Pending,
            },
        })
        .collect()
}

fn claude_lines(r: &mut Reading, all: Vec<Value>) {
    for v in thread_of(all) {
        let at = when(&v);
        match v["type"].as_str() {
            Some("user") => claude_user(r, &v, at),
            Some("assistant") => claude_reply(r, &v, at),
            _ => {}
        }
    }
}

fn claude_user(r: &mut Reading, v: &Value, at: i64) {
    let content = &v["message"]["content"];
    let mut parts = Vec::new();
    for block in content.as_array().into_iter().flatten() {
        match block["type"].as_str() {
            Some("tool_result") => claude_result(r, v, block, at),
            Some("text") if by_user(v) => {
                if let Some(text) = block["text"].as_str().and_then(typed) {
                    parts.push(Part::Text { text });
                }
            }
            Some("image") if by_user(v) => {
                let s = &block["source"];
                let kind = s["media_type"].as_str().unwrap_or("image/png");
                parts.extend(r.picture(kind, s["data"].as_str().unwrap_or_default()));
            }
            _ => {}
        }
    }
    if let Some(text) = content.as_str().filter(|_| by_user(v)).and_then(typed) {
        parts.push(Part::Text { text });
    }
    r.asked(at, parts);
}

fn claude_reply(r: &mut Reading, v: &Value, at: i64) {
    let m = &v["message"];
    if let Some(model) = m["model"].as_str().filter(|m| m.starts_with("claude-")) {
        r.model = Some(model.to_string());
    }
    if m["model"] == "<synthetic>" {
        return;
    }
    for block in m["content"].as_array().into_iter().flatten() {
        match block["type"].as_str() {
            Some("text") => r.say(at, block["text"].as_str().unwrap_or_default()),
            Some("thinking") => {
                let ms = v["thinkingDurationMs"].as_u64();
                r.think(at, block["thinking"].as_str().unwrap_or_default(), ms);
            }
            Some("tool_use") => {
                let raw = block["name"].as_str().unwrap_or_default();
                let id = block["id"].as_str().unwrap_or_default();
                let input = &block["input"];
                if raw == "TodoWrite" {
                    let items = todos(input);
                    let parts = &mut r.reply(at).parts;
                    parts.retain(|p| !matches!(p, Part::Todo { .. }));
                    parts.push(Part::Todo { items });
                    continue;
                }
                let mut put = normalize(raw, input);
                if let Some(p) = put["path"].as_str().map(|p| relative(&r.cwd, p)) {
                    put["path"] = json!(p);
                }
                let meta = match claude_name(raw) {
                    "run_command" => Some(r.command(input["command"].as_str().unwrap_or_default())),
                    "ask_user" => Some(ToolMeta::Questions { list: asked(input) }),
                    "native_plan" => Some(ToolMeta::Plan {
                        status: PlanStatus::Approved,
                    }),
                    _ => raw.strip_prefix("mcp__").and_then(|rest| {
                        rest.split_once("__").map(|(server, tool)| ToolMeta::Mcp {
                            server: server.into(),
                            tool: tool.into(),
                        })
                    }),
                };
                r.tool(at, id, claude_name(raw), put, meta);
            }
            _ => {}
        }
    }
}

fn claude_result(r: &mut Reading, v: &Value, block: &Value, at: i64) {
    let id = block["tool_use_id"].as_str().unwrap_or_default();
    let failed = block["is_error"] == true;
    let text = result_text(&block["content"]);
    let more = &v["toolUseResult"];
    let cwd = r.cwd.clone();
    if r.now.is_some() {
        r.reply(at);
    }
    let Some(call) = r.call(id) else { return };
    match &mut call.meta {
        Some(ToolMeta::Command {
            exit_code: code, ..
        }) => {
            *code = exit_code(&text).or(Some(i32::from(failed)));
        }
        Some(ToolMeta::Questions { list }) => {
            for q in list {
                q.answer = more["answers"][&q.question].as_str().map(str::to_owned);
            }
        }
        _ => {}
    }
    let edited = matches!(call.name.as_str(), "write_file" | "edit_file");
    if edited
        && !failed
        && let Some(path) = more["filePath"].as_str()
    {
        let before = more["originalFile"].as_str();
        let raw = if more["content"].is_string() {
            "Write"
        } else {
            "Edit"
        };
        let change = json!({
            "content": more["content"],
            "old_string": more["oldString"],
            "new_string": more["newString"],
            "replace_all": more["replaceAll"],
        });
        let after = match (before, more["structuredPatch"].as_array()) {
            (None, Some(p)) if !p.is_empty() => {
                call.meta = Some(from_hunks(&relative(&cwd, path), p));
                None
            }
            _ => proposed(raw, before, &change),
        };
        if let Some(after) = after {
            call.meta = Some(diff_meta(
                &relative(&cwd, path),
                before.map(str::as_bytes),
                after.as_bytes(),
            ));
        }
    }
    if call.name == "read_file"
        && !failed
        && let Some(path) = call.input["path"].as_str()
    {
        call.meta = Some(ToolMeta::Read {
            path: path.to_string(),
            lines: text.lines().count() as u32,
        });
    }
    settle(call, &text, failed);
}

fn settle(call: &mut ToolCall, text: &str, failed: bool) {
    if failed && !matches!(call.meta, Some(ToolMeta::Command { .. })) {
        call.status = ToolStatus::Error;
        call.error = Some(clip(text.trim()));
    } else {
        call.output = Some(clip(text));
    }
}

fn from_hunks(path: &str, hunks: &[Value]) -> ToolMeta {
    let mut text = String::new();
    for h in hunks {
        use std::fmt::Write;
        let n = |k: &str| h[k].as_u64().unwrap_or(1);
        let _ = writeln!(
            text,
            "@@ -{},{} +{},{} @@",
            n("oldStart"),
            n("oldLines"),
            n("newStart"),
            n("newLines")
        );
        for l in h["lines"].as_array().into_iter().flatten() {
            text.push_str(l.as_str().unwrap_or_default());
            text.push('\n');
        }
    }
    let (lines, added, removed) = unified(&text);
    ToolMeta::Diff {
        path: path.to_string(),
        added,
        removed,
        lines,
        created: None,
        outside: None,
    }
}

fn unified(text: &str) -> (Vec<DiffLine>, u32, u32) {
    let mut lines = Vec::new();
    let (mut old, mut new, mut added, mut removed) = (1, 1, 0, 0);
    let mut inside = false;
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("@@ -") {
            let start = |t: &str| t.split(',').next().and_then(|n| n.parse::<u32>().ok());
            let mut nums = rest.split([' ', '+']).filter(|p| !p.is_empty());
            old = nums.next().and_then(start).unwrap_or(1);
            new = nums.next().and_then(start).unwrap_or(1);
            if inside {
                lines.push(DiffLine {
                    kind: DiffKind::Hunk,
                    text: String::new(),
                    old_no: None,
                    new_no: None,
                });
            }
            inside = true;
            continue;
        }
        if !inside || l.starts_with('\\') {
            continue;
        }
        let (kind, body) = match l.as_bytes().first() {
            Some(b'+') => (DiffKind::Add, &l[1..]),
            Some(b'-') => (DiffKind::Del, &l[1..]),
            Some(b' ') => (DiffKind::Ctx, &l[1..]),
            _ => (DiffKind::Ctx, l),
        };
        let (gone, came) = (kind != DiffKind::Add, kind != DiffKind::Del);
        lines.push(DiffLine {
            kind,
            text: body.to_string(),
            old_no: gone.then_some(old),
            new_no: came.then_some(new),
        });
        old += u32::from(gone);
        new += u32::from(came);
        added += u32::from(kind == DiffKind::Add);
        removed += u32::from(kind == DiffKind::Del);
    }
    (lines, added, removed)
}

fn codex_line(r: &mut Reading, v: &Value) {
    let at = when(v);
    let p = &v["payload"];
    if v["type"] == "turn_context"
        && let Some(m) = p["model"].as_str()
    {
        r.model = Some(m.to_string());
    }
    if v["type"] == "response_item" && p["type"] == "message" && p["role"] == "user" {
        let mut parts = Vec::new();
        for c in p["content"].as_array().into_iter().flatten() {
            if let Some(text) = c["text"].as_str().and_then(typed) {
                parts.push(Part::Text { text });
            }
            let picture = c["image_url"]
                .as_str()
                .and_then(|u| u.strip_prefix("data:"))
                .and_then(|u| u.split_once(";base64,"));
            if let Some((kind, data)) = picture {
                parts.extend(r.picture(kind, data));
            }
        }
        return r.asked(at, parts);
    }
    if v["type"] == "response_item" && p["type"] == "message" && p["role"] == "assistant" {
        return r.say(at, &result_text(&p["content"]));
    }
    if p["type"] != "item_completed" {
        return;
    }
    let item = &p["item"];
    let id = item["id"].as_str().unwrap_or_default();
    match item["type"].as_str() {
        Some("Reasoning") => {
            let text: Vec<&str> = item["summary_text"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            r.think(at, &text.join("\n\n"), None);
        }
        Some("CommandExecution") => {
            let command = match &item["command"] {
                Value::Array(a) => a
                    .last()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                other => unwrap_shell(other.as_str().unwrap_or_default()),
            };
            let code = item["exit_code"].as_i64().map(|c| c as i32);
            let mut meta = r.command(&command);
            if let ToolMeta::Command { exit_code, .. } = &mut meta {
                *exit_code = code;
            }
            r.tool(
                at,
                id,
                "run_command",
                json!({ "command": command }),
                Some(meta),
            );
            let secs = item["duration"]["secs"].as_u64().unwrap_or(0);
            let nanos = item["duration"]["nanos"].as_u64().unwrap_or(0);
            if let Some(call) = r.call(id) {
                call.duration_ms = Some(secs * 1000 + nanos / 1_000_000);
                let out = item["aggregated_output"].as_str().unwrap_or_default();
                settle(call, out, false);
            }
        }
        Some("FileChange") => {
            for (i, (path, c)) in item["changes"]
                .as_object()
                .into_iter()
                .flatten()
                .enumerate()
            {
                let shown = relative(&r.cwd, path);
                let text = c["content"].as_str().unwrap_or_default();
                let (name, meta) = match c["type"].as_str() {
                    Some("add") => ("write_file", diff_meta(&shown, None, text.as_bytes())),
                    Some("delete") => ("edit_file", diff_meta(&shown, Some(text.as_bytes()), b"")),
                    _ => {
                        let (lines, added, removed) =
                            unified(c["unified_diff"].as_str().unwrap_or_default());
                        (
                            "edit_file",
                            ToolMeta::Diff {
                                path: shown.clone(),
                                added,
                                removed,
                                lines,
                                created: None,
                                outside: None,
                            },
                        )
                    }
                };
                let id = format!("{id}:{i}");
                r.tool(at, &id, name, json!({ "path": shown }), Some(meta));
                if let Some(call) = r.call(&id) {
                    settle(
                        call,
                        item["stderr"].as_str().unwrap_or_default(),
                        item["status"] != "completed",
                    );
                }
            }
        }
        Some("Extension") if item["query"].is_string() => {
            r.tool(
                at,
                id,
                "web_search",
                json!({ "query": item["query"] }),
                None,
            );
        }
        _ => {}
    }
}

fn read(
    tool: CliTool,
    path: &Path,
    chat_id: &str,
    cwd: PathBuf,
) -> AppResult<(Vec<Message>, Option<String>)> {
    let lines = BufReader::new(std::fs::File::open(path)?)
        .split(b'\n')
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_slice::<Value>(&l).ok());
    let mut r = Reading::new(chat_id, cwd);
    match tool {
        CliTool::Claude => {
            let wanted = lines.filter(|v| v["uuid"].is_string()).collect::<Vec<_>>();
            claude_lines(&mut r, wanted);
        }
        CliTool::Codex => lines.for_each(|v| codex_line(&mut r, &v)),
    }
    Ok(r.finish())
}

fn model_for(state: &AppState, provider: &str, used: Option<&str>) -> Option<ModelRef> {
    let all: Vec<ModelInfo> = state
        .db
        .list_models()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| m.provider_id == provider)
        .collect();
    let same = |m: &&ModelInfo| {
        used.is_some_and(|u| {
            let label = m.label.to_lowercase().replace([' ', '.'], "-");
            m.model_id == u || label == u || u.starts_with(&format!("{label}-20"))
        })
    };
    all.iter().find(same).or(all.first()).map(|m| ModelRef {
        provider_id: m.provider_id.clone(),
        model_id: m.model_id.clone(),
    })
}

pub struct Wanted {
    pub path: String,
    pub effort: Effort,
    pub approval_mode: ApprovalMode,
    pub fallback: Option<ModelRef>,
}

pub fn bring(
    state: &AppState,
    want: Wanted,
    project_for: impl Fn(&Path) -> Option<Project>,
) -> AppResult<Chat> {
    let gone = || AppError::not_found("This chat isn't there anymore.");
    let path = dunce::canonicalize(&want.path).map_err(|_| gone())?;
    let home = homes(state)
        .into_iter()
        .find(|h| path.starts_with(&h.dir))
        .ok_or_else(gone)?;
    let found = match home.tool {
        CliTool::Claude => look_claude(&path),
        CliTool::Codex => look_codex(&path, &codex_names(&home.dir)),
    }
    .ok_or_else(gone)?;
    if let Some(chat) = brought(state).get(&found.id) {
        return state.db.get_chat(chat);
    }
    let folder = PathBuf::from(&found.folder);
    let project = folder.is_dir().then(|| project_for(&folder)).flatten();
    let cwd = project
        .as_ref()
        .map_or_else(|| folder.clone(), |p| PathBuf::from(&p.path));
    let chat_id = new_id();
    let (mut messages, used) = read(home.tool, &path, &chat_id, cwd)?;
    if messages.is_empty() {
        return Err(AppError::invalid("There is nothing in this chat yet."));
    }
    let own = home.provider.clone().or_else(|| {
        let rows = state.db.list_providers().unwrap_or_default();
        rows.into_iter()
            .find(|r| r.kind == home.tool.kind())
            .map(|r| r.id)
    });
    let model = own
        .as_deref()
        .and_then(|p| model_for(state, p, used.as_deref()))
        .or(want.fallback)
        .ok_or_else(|| AppError::invalid("Connect a model first, then this chat can go on."))?;
    let itself = own.as_deref() == Some(model.provider_id.as_str());
    for m in &mut messages {
        if m.role == Role::Assistant {
            m.provider_id = Some(model.provider_id.clone());
        }
    }
    let chat = Chat {
        id: chat_id,
        title: found.title,
        project_ids: project.iter().map(|p| p.id.clone()).collect(),
        model,
        effort: want.effort,
        approval_mode: want.approval_mode,
        mode: if itself {
            ChatMode::Native
        } else {
            ChatMode::Agent
        },
        architect_config: None,
        pinned: false,
        media: false,
        updated_at: now_ms(),
        status: RunStatus::Idle,
        summary: None,
        summary_upto: None,
    };
    state.db.insert_chat(&chat)?;
    for m in &messages {
        state.db.upsert_message(m)?;
    }
    if let (Some(provider), Some(p), Some(last)) = (
        home.provider,
        &project,
        messages.iter().rfind(|m| m.role == Role::Assistant),
    ) {
        let record = Record {
            provider,
            session: found.id.clone(),
            cwd: p.path.clone(),
            upto: last.id.clone(),
            fork: home.tool == CliTool::Claude,
        };
        state.db.set_setting(&key(&chat.id), &vec![record])?;
    }
    let mut all = brought(state);
    all.insert(found.id, chat.id.clone());
    state.db.set_setting(BROUGHT, &all)?;
    state.db.get_chat(&chat.id)
}
