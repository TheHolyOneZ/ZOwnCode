use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;
use ts_rs::TS;

use super::{Desktop, held, notify};
use crate::agent::approvals::Decision;
use crate::domain::{DiffKind, DiffLine, QuestionOption, ToolCall, ToolMeta};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::util::{now_ms, reveal};

pub const CHANGED: &str = "phone://changed";

const KEY: &str = "phone";
const TOKEN: &str = "phone.token";
const PUBLIC: &str = "https://ntfy.sh";
const EASY: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
const MOST_CHARS: usize = 1200;
const MOST_BYTES: usize = 3400;
const BUTTON: usize = 34;
const BUTTONS: usize = 3;
const AGAIN: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_secs(120);
const RETRY: Duration = Duration::from_secs(15);
const LONGEST_RETRY: Duration = Duration::from_secs(10 * 60);
const PRUNE: Duration = Duration::from_secs(20);
const SEND: Duration = Duration::from_secs(20);
const LONGEST_BREAK: u64 = 60;
const TEST_FOR: i64 = 10 * 60_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Saved {
    on: bool,
    server: String,
    topic: String,
    reply: String,
    waiting: bool,
    done: bool,
    after: u32,
    details: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            on: false,
            server: PUBLIC.into(),
            topic: String::new(),
            reply: String::new(),
            waiting: true,
            done: true,
            after: 60,
            details: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PhoneState {
    pub on: bool,
    pub server: String,
    pub topic: String,
    pub waiting: bool,
    pub done: bool,
    pub after: u32,
    pub details: bool,
    pub has_token: bool,
    pub app_link: String,
    pub web_link: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tested: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, optional_fields)]
pub struct PhoneChange {
    pub on: Option<bool>,
    pub server: Option<String>,
    pub token: Option<String>,
    pub waiting: Option<bool>,
    pub done: Option<bool>,
    pub after: Option<u32>,
    pub details: Option<bool>,
}

struct Open {
    call_id: Option<String>,
    note: String,
    choices: Vec<(String, Decision)>,
    since: i64,
}

#[derive(Default)]
pub struct Phone {
    saved: Mutex<Saved>,
    open: Mutex<HashMap<String, Open>>,
    asked: Mutex<HashMap<String, Option<String>>>,
    here: AtomicI64,
    bell: Notify,
    problem: Mutex<Option<String>>,
    tested: Mutex<Option<String>>,
}

fn random(length: usize) -> String {
    let mut out = String::with_capacity(length);
    while out.len() < length {
        for b in uuid::Uuid::new_v4().into_bytes() {
            let at = usize::from(b);
            if at < EASY.len() * (256 / EASY.len()) && out.len() < length {
                out.push(char::from(EASY[at % EASY.len()]));
            }
        }
    }
    out
}

fn topic() -> String {
    let letters = random(20);
    let parts: Vec<&str> = (0..5).map(|i| &letters[i * 4..i * 4 + 4]).collect();
    format!("zown-{}", parts.join("-"))
}

fn near(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']);
    host == "localhost"
        || [".local", ".lan", ".home.arpa", ".internal"]
            .iter()
            .any(|end| host.ends_with(end))
        || match host.parse() {
            Ok(std::net::IpAddr::V4(ip)) => {
                ip.is_loopback()
                    || ip.is_private()
                    || (ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]))
            }
            Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
            Err(_) => false,
        }
}

fn server_of(typed: &str) -> AppResult<String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Ok(PUBLIC.into());
    }
    let wrong = || {
        AppError::invalid("That isn't the address of a server. Example: https://ntfy.example.com")
    };
    let whole = if typed.contains("://") {
        typed.to_string()
    } else {
        format!("https://{typed}")
    };
    let url = reqwest::Url::parse(&whole).map_err(|_| wrong())?;
    let host = url.host_str().ok_or_else(wrong)?;
    match url.scheme() {
        "https" => {}
        "http" if near(host) => {}
        "http" => {
            return Err(AppError::invalid(
                "This server is reached over the internet, so it needs https. Otherwise others could read along and answer for you.",
            ));
        }
        _ => return Err(wrong()),
    }
    Ok(url.origin().ascii_serialization())
}

fn app_link(server: &str, topic: &str) -> String {
    let (scheme, host) = server.split_once("://").unwrap_or(("https", server));
    let plain = if scheme == "http" {
        "&secure=false"
    } else {
        ""
    };
    format!("ntfy://{host}/{topic}?display=ZOwnCode{plain}")
}

fn fits(text: &str) -> bool {
    text.chars().count() <= MOST_CHARS && text.len() <= MOST_BYTES
}

fn cut(text: &str) -> String {
    let mut out: String = text.chars().take(MOST_CHARS).collect();
    out.truncate(out.floor_char_boundary(MOST_BYTES));
    format!("{}…", out.trim_end())
}

fn label(text: &str) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= BUTTON {
        return one;
    }
    let short: String = one.chars().take(BUTTON - 1).collect();
    format!("{}…", short.trim_end())
}

fn changes(path: &str, lines: &[DiffLine], out: &mut String) {
    out.push_str(&format!("{path}\n"));
    for l in lines {
        let mark = match l.kind {
            DiffKind::Add => "+ ",
            DiffKind::Del => "− ",
            DiffKind::Ctx => "  ",
            DiffKind::Hunk => {
                out.push_str("…\n");
                continue;
            }
        };
        out.push_str(&format!("{mark}{}\n", l.text));
    }
}

struct View {
    question: String,
    text: String,
    choices: Vec<(String, Decision)>,
}

fn options(question: &str, list: &[QuestionOption], multiple: bool) -> View {
    let mut text = question.to_string();
    for o in list {
        text.push_str(&format!("\n• {}", o.label));
        if let Some(d) = o.description.as_deref().filter(|d| !d.trim().is_empty()) {
            text.push_str(&format!(": {d}"));
        }
    }
    let text = reveal(&text).into_owned();
    let pick = !multiple && (1..=BUTTONS).contains(&list.len()) && fits(&text);
    View {
        question: "Has a question".into(),
        choices: if pick {
            list.iter()
                .map(|o| {
                    let text = o.label.clone();
                    (label(&reveal(&o.label)), Decision::Answer { text })
                })
                .collect()
        } else {
            Vec::new()
        },
        text,
    }
}

fn view(call: &ToolCall) -> View {
    let ask = notify::ask(call);
    let (text, all) = match &call.meta {
        Some(ToolMeta::Question {
            question,
            options: list,
            multiple,
            ..
        }) => return options(question, list, *multiple),
        Some(ToolMeta::Questions { list }) => {
            return match list.as_slice() {
                [one] => options(&one.question, &one.options, one.multiple),
                many => View {
                    question: format!("Has {} questions", many.len()),
                    text: reveal(
                        &many
                            .iter()
                            .map(|q| q.question.as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                    .into_owned(),
                    choices: Vec::new(),
                },
            };
        }
        Some(ToolMeta::Plan { .. }) => {
            return View {
                question: ask.question,
                text: ask.detail,
                choices: Vec::new(),
            };
        }
        Some(ToolMeta::Diff {
            path,
            lines,
            outside,
            ..
        }) => {
            let mut out = String::new();
            if outside == &Some(true) {
                out.push_str("Outside the project\n");
            }
            changes(path, lines, &mut out);
            (reveal(out.trim_end()).into_owned(), !lines.is_empty())
        }
        Some(ToolMeta::Patch { files }) => {
            let mut out = String::new();
            for f in files {
                changes(&f.path, &f.lines, &mut out);
            }
            (
                reveal(out.trim_end()).into_owned(),
                !files.is_empty() && files.iter().all(|f| !f.lines.is_empty()),
            )
        }
        Some(
            ToolMeta::Command { .. }
            | ToolMeta::Fetch { .. }
            | ToolMeta::Search { .. }
            | ToolMeta::Mcp { .. }
            | ToolMeta::Step { .. },
        ) => {
            let known = !ask.detail.trim().is_empty();
            (ask.detail, known)
        }
        _ => (ask.detail, false),
    };
    let mut choices = Vec::new();
    if all && fits(&text) {
        choices.push(("Allow".to_string(), Decision::Approve));
    }
    choices.push(("Deny".to_string(), Decision::Deny { note: None }));
    View {
        question: ask.question,
        text,
        choices,
    }
}

struct Letter {
    title: String,
    text: String,
    urgent: bool,
    note: String,
    code: Option<String>,
    labels: Vec<String>,
}

fn body(saved: &Saved, token: Option<&str>, letter: &Letter) -> Value {
    let actions: Vec<Value> = letter
        .code
        .iter()
        .flat_map(|code| {
            letter.labels.iter().enumerate().map(move |(i, label)| {
                let mut a = json!({
                    "action": "http",
                    "label": label,
                    "url": format!("{}/{}", saved.server, saved.reply),
                    "method": "POST",
                    "body": format!("{code}.{i}"),
                    "clear": true,
                });
                if let Some(token) = token {
                    a["headers"] = json!({ "Authorization": format!("Bearer {token}") });
                }
                a
            })
        })
        .collect();
    let text = if fits(&letter.text) {
        letter.text.clone()
    } else {
        cut(&letter.text)
    };
    json!({
        "topic": saved.topic,
        "title": letter.title,
        "message": text,
        "priority": if letter.urgent { 4 } else { 3 },
        "sequence_id": letter.note,
        "actions": actions,
    })
}

fn explained(status: u16) -> String {
    match status {
        401 | 403 => "The server doesn't let ZOwnCode send. Check the access token.".into(),
        429 => "The server takes no more messages for now. ntfy.sh allows about 250 a day.".into(),
        n => format!("The server answered with an error ({n})."),
    }
}

impl Phone {
    fn saved(&self) -> Saved {
        held(&self.saved).clone()
    }

    fn take_reply(&self, text: &str) -> Option<(Open, String, Decision)> {
        let (code, n) = text.trim().rsplit_once('.')?;
        let n: usize = n.parse().ok()?;
        let mut open = held(&self.open);
        let (label, decision) = open.get(code)?.choices.get(n)?.clone();
        Some((open.remove(code)?, label, decision))
    }

    fn away(&self, since: i64, after: i64) -> bool {
        let last = self.here.load(Ordering::Relaxed);
        last < since || now_ms() - last >= after
    }
}

fn token(state: &AppState) -> Option<String> {
    state.secrets.get(TOKEN).filter(|t| !t.is_empty())
}

pub fn read(app: &AppHandle) -> PhoneState {
    let desktop = app.state::<Desktop>();
    let phone = &desktop.phone;
    let s = phone.saved();
    PhoneState {
        app_link: app_link(&s.server, &s.topic),
        web_link: format!("{}/{}", s.server, s.topic),
        has_token: token(&app.state::<Arc<AppState>>()).is_some(),
        problem: held(&phone.problem).clone(),
        tested: held(&phone.tested).clone(),
        on: s.on,
        server: s.server,
        topic: s.topic,
        waiting: s.waiting,
        done: s.done,
        after: s.after,
        details: s.details,
    }
}

fn told(app: &AppHandle) {
    let _ = app.emit(CHANGED, read(app));
}

fn keep(app: &AppHandle, saved: Saved) -> AppResult<()> {
    app.state::<Arc<AppState>>().db.set_setting(KEY, &saved)?;
    let desktop = app.state::<Desktop>();
    *held(&desktop.phone.saved) = saved;
    *held(&desktop.phone.problem) = None;
    desktop.phone.bell.notify_one();
    told(app);
    Ok(())
}

pub fn change(app: &AppHandle, change: PhoneChange) -> AppResult<PhoneState> {
    let desktop = app.state::<Desktop>();
    let mut s = desktop.phone.saved();
    if let Some(typed) = &change.server {
        let server = server_of(typed)?;
        if server != s.server {
            s.server = server;
            let _ = app.state::<Arc<AppState>>().secrets.delete(TOKEN);
        }
    }
    if let Some(token) = &change.token {
        let secrets = &app.state::<Arc<AppState>>().secrets;
        match token.trim() {
            "" => secrets.delete(TOKEN)?,
            t => secrets.set(TOKEN, t)?,
        }
    }
    s.on = change.on.unwrap_or(s.on);
    s.waiting = change.waiting.unwrap_or(s.waiting);
    s.done = change.done.unwrap_or(s.done);
    s.after = change.after.unwrap_or(s.after).min(3600);
    s.details = change.details.unwrap_or(s.details);
    if s.on && s.topic.is_empty() {
        s.topic = topic();
        s.reply = format!("zown-r-{}", random(40));
    }
    if !s.on {
        held(&desktop.phone.open).clear();
    }
    keep(app, s)?;
    Ok(read(app))
}

pub fn new_code(app: &AppHandle) -> AppResult<PhoneState> {
    let desktop = app.state::<Desktop>();
    held(&desktop.phone.open).clear();
    *held(&desktop.phone.tested) = None;
    let mut s = desktop.phone.saved();
    s.topic = topic();
    s.reply = format!("zown-r-{}", random(40));
    keep(app, s)?;
    Ok(read(app))
}

pub fn here(app: &AppHandle) {
    app.state::<Desktop>()
        .phone
        .here
        .store(now_ms(), Ordering::Relaxed);
}

async fn send(app: &AppHandle, letter: &Letter) -> AppResult<()> {
    let state = app.state::<Arc<AppState>>().inner().clone();
    let saved = app.state::<Desktop>().phone.saved();
    let token = token(&state);
    let mut ask = state
        .http
        .post(format!("{}/", saved.server))
        .timeout(SEND)
        .json(&body(&saved, token.as_deref(), letter));
    if let Some(t) = &token {
        ask = ask.bearer_auth(t);
    }
    let done = match ask.send().await {
        Ok(r) if r.status().is_success() => Ok(()),
        Ok(r) => Err(explained(r.status().as_u16())),
        Err(_) => Err("The server can't be reached.".to_string()),
    };
    let problem = done.as_ref().err().cloned();
    let changed = {
        let desktop = app.state::<Desktop>();
        let mut now = held(&desktop.phone.problem);
        let changed = *now != problem;
        *now = problem;
        changed
    };
    if changed {
        told(app);
    }
    done.map_err(|e| {
        log::warn!("could not reach the phone: {e}");
        AppError::network(e)
    })
}

async fn send_question(
    app: &AppHandle,
    call_id: Option<String>,
    title: String,
    view: View,
) -> AppResult<()> {
    let code = random(28);
    let note = random(16);
    if let Some(id) = &call_id
        && let Some(slot) = held(&app.state::<Desktop>().phone.asked).get_mut(id)
    {
        *slot = Some(note.clone());
    }
    let labels: Vec<String> = view.choices.iter().map(|(l, _)| l.clone()).collect();
    if !view.choices.is_empty() {
        let desktop = app.state::<Desktop>();
        held(&desktop.phone.open).insert(
            code.clone(),
            Open {
                call_id,
                note: note.clone(),
                choices: view.choices,
                since: now_ms(),
            },
        );
        desktop.phone.bell.notify_one();
    }
    let letter = Letter {
        title,
        text: view.text,
        urgent: true,
        note,
        code: Some(code.clone()),
        labels,
    };
    let sent = send(app, &letter).await;
    if sent.is_err() {
        held(&app.state::<Desktop>().phone.open).remove(&code);
    }
    sent
}

pub async fn test(app: &AppHandle) -> AppResult<()> {
    *held(&app.state::<Desktop>().phone.tested) = None;
    told(app);
    let view = View {
        question: String::new(),
        text: "This is how a question from an agent looks. Press a button to see if the answer arrives."
            .into(),
        choices: vec![
            ("Allow".into(), Decision::Approve),
            ("Deny".into(), Decision::Deny { note: None }),
        ],
    };
    send_question(app, None, "ZOwnCode: Can you read this?".into(), view).await
}

pub fn asks(app: &AppHandle, chat_id: &str, call: &ToolCall) {
    let desktop = app.state::<Desktop>();
    let s = desktop.phone.saved();
    if !s.on || !s.waiting {
        return;
    }
    {
        let mut asked = held(&desktop.phone.asked);
        if asked.contains_key(&call.id) {
            return;
        }
        asked.insert(call.id.clone(), None);
    }
    let (app, chat_id, call) = (app.clone(), chat_id.to_string(), call.clone());
    tauri::async_runtime::spawn(async move {
        let state = app.state::<Arc<AppState>>().inner().clone();
        let since = now_ms();
        let after = i64::from(s.after) * 1000;
        let mut pause = Duration::from_secs(u64::from(s.after).max(1));
        loop {
            tokio::time::sleep(pause).await;
            if !state.approvals.waiting(&call.id) {
                held(&app.state::<Desktop>().phone.asked).remove(&call.id);
                return;
            }
            if app.state::<Desktop>().phone.away(since, after) {
                break;
            }
            pause = AGAIN;
        }
        let mut pause = RETRY;
        loop {
            if !app.state::<Desktop>().phone.saved().on || !state.approvals.waiting(&call.id) {
                return;
            }
            let mut view = view(&call);
            let title = if s.details {
                format!("{}: {}", notify::title_of(&state, &chat_id), view.question)
            } else {
                view.choices.clear();
                view.text = "Open ZOwnCode on your computer to answer.".into();
                "An agent needs you".into()
            };
            if send_question(&app, Some(call.id.clone()), title, view)
                .await
                .is_ok()
            {
                return;
            }
            tokio::time::sleep(pause).await;
            pause = (pause * 2).min(LONGEST_RETRY);
        }
    });
}

pub fn settled(app: &AppHandle, call_id: &str) {
    let desktop = app.state::<Desktop>();
    let Some(note) = held(&desktop.phone.asked).remove(call_id) else {
        return;
    };
    held(&desktop.phone.open).retain(|_, o| o.call_id.as_deref() != Some(call_id));
    desktop.phone.bell.notify_one();
    if let Some(note) = note {
        clear(app, note);
    }
}

fn clear(app: &AppHandle, note: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<Arc<AppState>>().inner().clone();
        let s = app.state::<Desktop>().phone.saved();
        let mut ask = state
            .http
            .put(format!("{}/{}/{note}/clear", s.server, s.topic))
            .timeout(SEND);
        if let Some(t) = token(&state) {
            ask = ask.bearer_auth(t);
        }
        if let Err(e) = ask.send().await {
            log::debug!("could not clear a message on the phone: {e}");
        }
    });
}

pub fn say(app: &AppHandle, title: &str, text: &str) {
    let s = app.state::<Desktop>().phone.saved();
    if !s.on || !s.done {
        return;
    }
    let letter = Letter {
        title: if s.details {
            title.to_string()
        } else {
            "ZOwnCode".into()
        },
        text: if s.details {
            reveal(text).into_owned()
        } else {
            "Something happened. Look at it on your computer.".into()
        },
        urgent: false,
        note: random(16),
        code: None,
        labels: Vec::new(),
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut pause = RETRY;
        for _ in 0..4 {
            if send(&app, &letter).await.is_ok() {
                return;
            }
            tokio::time::sleep(pause).await;
            pause *= 3;
        }
    });
}

pub fn done(app: &AppHandle, chat_id: &str, error: Option<&str>) {
    let s = app.state::<Desktop>().phone.saved();
    if !s.on || !s.done {
        return;
    }
    let (app, chat_id) = (app.clone(), chat_id.to_string());
    let error = error.map(str::to_owned);
    tauri::async_runtime::spawn(async move {
        let since = now_ms();
        tokio::time::sleep(Duration::from_secs(u64::from(s.after).max(2))).await;
        let state = app.state::<Arc<AppState>>().inner().clone();
        let back = app.state::<Desktop>().phone.here.load(Ordering::Relaxed) > since;
        if back || state.runs.busy(&chat_id) {
            return;
        }
        let (title, text) = notify::ending(&state, &chat_id, error);
        say(&app, &title, &text);
    });
}

fn heard(app: &AppHandle, text: &str) {
    let desktop = app.state::<Desktop>();
    let Some((open, label, decision)) = desktop.phone.take_reply(text) else {
        return;
    };
    match open.call_id {
        Some(id) => {
            held(&desktop.phone.asked).remove(&id);
            if app
                .state::<Arc<AppState>>()
                .approvals
                .resolve(&id, decision)
            {
                log::info!("a question was answered on the phone: {label}");
            }
        }
        None => {
            *held(&desktop.phone.tested) = Some(label);
            told(app);
        }
    }
}

fn prune(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let desktop = app.state::<Desktop>();
    let now = now_ms();
    let mut gone = Vec::new();
    held(&desktop.phone.open).retain(|_, o| {
        let alive = match &o.call_id {
            Some(id) => now - o.since < 5000 || state.approvals.waiting(id),
            None => now - o.since < TEST_FOR,
        };
        if !alive {
            gone.push(o.note.clone());
        }
        alive
    });
    for note in gone {
        clear(app, note);
    }
}

fn waits_since(app: &AppHandle) -> Option<i64> {
    held(&app.state::<Desktop>().phone.open)
        .values()
        .map(|o| o.since)
        .min()
}

async fn listen(app: &AppHandle, since: i64) -> Result<(), String> {
    let state = app.state::<Arc<AppState>>().inner().clone();
    let s = app.state::<Desktop>().phone.saved();
    let mut ask = state.http.get(format!(
        "{}/{}/json?since={}",
        s.server,
        s.reply,
        since / 1000 - 10
    ));
    if let Some(t) = token(&state) {
        ask = ask.bearer_auth(t);
    }
    let answer = tokio::time::timeout(SEND, ask.send())
        .await
        .map_err(|_| "no answer".to_string())?
        .map_err(|e| e.to_string())?;
    if !answer.status().is_success() {
        return Err(explained(answer.status().as_u16()));
    }
    let mut stream = answer.bytes_stream();
    let mut rest: Vec<u8> = Vec::new();
    let mut last = tokio::time::Instant::now();
    let desktop = app.state::<Desktop>();
    loop {
        let next = tokio::select! {
            n = stream.next() => Some(n),
            _ = desktop.phone.bell.notified() => None,
            _ = tokio::time::sleep(PRUNE) => None,
        };
        match next {
            Some(None) => return Err("the server closed the connection".into()),
            Some(Some(Err(e))) => return Err(e.to_string()),
            Some(Some(Ok(bytes))) => {
                last = tokio::time::Instant::now();
                rest.extend_from_slice(&bytes);
                while let Some(end) = rest.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = rest.drain(..=end).collect();
                    if let Some(text) = message_in(&line) {
                        heard(app, &text);
                    }
                }
                if rest.len() > 64 * 1024 {
                    return Err("the server sent something odd".into());
                }
            }
            None => prune(app),
        }
        if waits_since(app).is_none() || desktop.phone.saved().reply != s.reply {
            return Ok(());
        }
        if last.elapsed() > QUIET {
            return Err("the connection went silent".into());
        }
    }
}

fn message_in(line: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(line).ok()?;
    (v["event"] == "message")
        .then(|| v["message"].as_str().map(str::to_owned))
        .flatten()
}

pub fn start(app: &AppHandle, state: &AppState) {
    let saved: Saved = state.db.get_setting(KEY).ok().flatten().unwrap_or_default();
    *held(&app.state::<Desktop>().phone.saved) = saved;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut pause = 1;
        loop {
            let Some(since) = waits_since(&app) else {
                pause = 1;
                app.state::<Desktop>().phone.bell.notified().await;
                continue;
            };
            match listen(&app, since).await {
                Ok(()) => pause = 1,
                Err(e) => {
                    log::debug!("listening for the phone stopped: {e}");
                    tokio::time::sleep(Duration::from_secs(pause)).await;
                    pause = (pause * 2).min(LONGEST_BREAK);
                    prune(&app);
                }
            }
        }
    });
}
