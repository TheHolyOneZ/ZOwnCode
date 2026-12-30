use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

use super::{Desktop, held, open};
use crate::agent::approvals::Decision;
use crate::domain::{FileDiff, ToolCall, ToolMeta};
use crate::state::AppState;
use crate::util::reveal;
use crate::workflows::WorkflowStatus;

const WHOLE_CHARS: usize = 160;
const WHOLE_LINES: usize = 4;
const BODY_CHARS: usize = 300;
const CAN_DECIDE: bool = !cfg!(target_os = "macos");

#[derive(Default)]
pub struct Shown(Mutex<HashMap<String, CancellationToken>>);

impl Shown {
    fn open(&self, key: &str) -> Option<CancellationToken> {
        let mut all = held(&self.0);
        if all.contains_key(key) {
            return None;
        }
        let token = CancellationToken::new();
        all.insert(key.to_string(), token.clone());
        Some(token)
    }

    pub fn close(&self, key: &str) {
        if let Some(token) = held(&self.0).remove(key) {
            token.cancel();
        }
    }

    pub fn close_all(&self) {
        for (_, token) in held(&self.0).drain() {
            token.cancel();
        }
    }
}

#[derive(Debug, Clone)]
struct Note {
    key: String,
    chat_id: String,
    call_id: Option<String>,
    title: String,
    body: String,
    buttons: Vec<(&'static str, &'static str)>,
    stays: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Ask {
    pub question: String,
    pub detail: String,
    whole: bool,
    answer: bool,
}

pub fn chat_key(chat_id: &str) -> String {
    format!("chat:{chat_id}")
}

fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

fn fits(text: &str) -> bool {
    text.chars().count() <= WHOLE_CHARS && text.lines().count() <= WHOLE_LINES
}

fn changed(files: &[FileDiff]) -> String {
    let names: Vec<&str> = files.iter().take(3).map(|f| f.path.as_str()).collect();
    match files.len().saturating_sub(names.len()) {
        0 => names.join(", "),
        more => format!("{} and {more} more", names.join(", ")),
    }
}

pub(super) fn ask(call: &ToolCall) -> Ask {
    let plain = |question: &str, detail: String| {
        let detail = reveal(&detail).into_owned();
        Ask {
            question: question.into(),
            whole: !detail.trim().is_empty() && fits(&detail),
            detail,
            answer: false,
        }
    };
    let look = |question: &str, detail: String| Ask {
        whole: false,
        ..plain(question, detail)
    };
    match &call.meta {
        Some(ToolMeta::Command { command, cwd, .. }) => {
            let ask = plain("Run this command?", command.clone());
            Ask {
                detail: format!("{}\nin {}", ask.detail, reveal(&super::tilde(cwd))),
                ..ask
            }
        }
        Some(ToolMeta::Fetch { url, .. }) => plain("Open this web page?", url.clone()),
        Some(ToolMeta::Search { query, .. }) => plain("Search the web?", query.clone()),
        Some(ToolMeta::Mcp { server, tool }) => {
            let input = call.input.to_string();
            plain(&format!("Use {tool} from {server}?"), input)
        }
        Some(ToolMeta::Step { title, details, .. }) => plain(
            "Allow this step?",
            match details {
                Some(d) => format!("{title}\n{d}"),
                None => title.clone(),
            },
        ),
        Some(ToolMeta::Diff {
            path,
            added,
            removed,
            ..
        }) => look("Change this file?", format!("{path} (+{added} −{removed})")),
        Some(ToolMeta::Patch { files }) => look("Change these files?", changed(files)),
        Some(ToolMeta::Question { question, .. }) => Ask {
            answer: true,
            ..look("Has a question", question.clone())
        },
        Some(ToolMeta::Questions { list }) => Ask {
            answer: true,
            ..look(
                "Has a question",
                list.first().map(|q| q.question.clone()).unwrap_or_default(),
            )
        },
        Some(ToolMeta::Plan { .. }) => look(
            "Has a plan for you",
            plain_text(call.input["plan"].as_str().unwrap_or_default()),
        ),
        _ => look("Needs your OK", call.name.replace('_', " ")),
    }
}

pub(super) fn title_of(state: &AppState, chat_id: &str) -> String {
    state
        .db
        .get_chat(chat_id)
        .map(|c| c.title)
        .ok()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "ZOwnCode".into())
}

pub fn wants_you(app: &AppHandle, chat_id: &str, call: &ToolCall) {
    let desktop = app.state::<Desktop>();
    if !desktop.settings().notify_waiting || super::in_front(app) {
        return;
    }
    let ask = ask(call);
    let buttons = if ask.answer {
        vec![("open", "Answer")]
    } else if ask.whole && CAN_DECIDE {
        vec![("allow", "Allow"), ("deny", "Deny")]
    } else {
        vec![("open", "Review")]
    };
    let state = app.state::<Arc<AppState>>();
    let body = if ask.whole {
        ask.detail
    } else {
        short(&ask.detail, BODY_CHARS)
    };
    show(
        app,
        Note {
            key: call.id.clone(),
            chat_id: chat_id.to_string(),
            call_id: Some(call.id.clone()),
            title: format!("{}: {}", title_of(&state, chat_id), ask.question),
            body,
            buttons,
            stays: true,
        },
    );
}

fn plain_text(markdown: &str) -> String {
    let mut out = String::new();
    let mut code = false;
    for line in markdown.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            code = !code;
            continue;
        }
        if code || line.is_empty() || line.starts_with('|') {
            continue;
        }
        let line = line.trim_start_matches(['#', '>', '*', '-', ' ']);
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&line.replace("**", "").replace('`', ""));
        if out.chars().count() > BODY_CHARS {
            break;
        }
    }
    out
}

pub fn finished(app: &AppHandle, chat_id: &str, error: Option<&str>) {
    if !app.state::<Desktop>().settings().notify_done || super::in_front(app) {
        return;
    }
    let (app, chat_id) = (app.clone(), chat_id.to_string());
    let error = error.map(str::to_owned);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(700)).await;
        let state = app.state::<Arc<AppState>>().inner().clone();
        if state.runs.busy(&chat_id) || super::in_front(&app) {
            return;
        }
        let (title, body) = ending(&state, &chat_id, error);
        show(
            &app,
            Note {
                key: chat_key(&chat_id),
                call_id: None,
                title,
                body: short(&body, BODY_CHARS / 2),
                buttons: Vec::new(),
                stays: false,
                chat_id,
            },
        );
    });
}

pub(super) fn ending(state: &AppState, chat_id: &str, error: Option<String>) -> (String, String) {
    let workflow = state.db.workflow_run(chat_id).ok().flatten();
    let said = state.db.last_reply(chat_id).ok().flatten();
    let (what, body) = match (error, workflow.map(|w| (w.status, w.note))) {
        (Some(e), _) => ("Stopped with an error", e),
        (_, Some((WorkflowStatus::Waiting, _))) => {
            ("Waiting for you to go on", said.unwrap_or_default())
        }
        (_, Some((WorkflowStatus::Failed, note))) => {
            ("Stopped at a failed step", note.unwrap_or_default())
        }
        _ => ("Finished", said.unwrap_or_default()),
    };
    (
        format!("{}: {what}", title_of(state, chat_id)),
        plain_text(&body),
    )
}

pub fn say(app: &AppHandle, title: &str, body: &str) {
    show(
        app,
        Note {
            key: format!("say:{title}"),
            chat_id: String::new(),
            call_id: None,
            title: title.into(),
            body: body.into(),
            buttons: Vec::new(),
            stays: false,
        },
    );
}

fn act(app: &AppHandle, note: &Note, action: &str, token: Option<&str>) {
    app.state::<Desktop>().shown.close(&note.key);
    let decision = match action {
        "allow" => Some(Decision::Approve),
        "deny" => Some(Decision::Deny { note: None }),
        _ => None,
    };
    if let (Some(decision), Some(id)) = (decision, &note.call_id)
        && app.state::<Arc<AppState>>().approvals.resolve(id, decision)
    {
        return;
    }
    if !note.chat_id.is_empty() {
        open::send(
            app,
            open::GoTo::Chat {
                chat_id: note.chat_id.clone(),
            },
        );
    }
    super::show(app, token);
}

fn show(app: &AppHandle, note: Note) {
    let Some(closed) = app.state::<Desktop>().shown.open(&note.key) else {
        return;
    };
    let app = app.clone();
    #[cfg(target_os = "linux")]
    tauri::async_runtime::spawn(async move {
        if let Err(e) = linux::show(&app, &note, &closed).await {
            log::warn!("could not show a notification: {e}");
        }
        app.state::<Desktop>().shown.close(&note.key);
    });
    #[cfg(not(target_os = "linux"))]
    std::thread::spawn(move || {
        let mut n = notify_rust::Notification::new();
        n.summary(&note.title).body(&note.body);
        #[cfg(windows)]
        if super::installed() {
            n.app_id(&app.config().identifier);
        }
        #[cfg(target_os = "macos")]
        let _ = notify_rust::set_application(if super::installed() {
            &app.config().identifier
        } else {
            "com.apple.Terminal"
        });
        if note.stays {
            n.timeout(notify_rust::Timeout::Never);
        }
        for (id, label) in &note.buttons {
            n.action(id, label);
        }
        match n.show() {
            Ok(handle) => {
                let _ = handle.wait_for_response(|r: &notify_rust::NotificationResponse| {
                    if closed.is_cancelled() {
                        return;
                    }
                    match r {
                        notify_rust::NotificationResponse::Default => {
                            act(&app, &note, "default", None);
                        }
                        notify_rust::NotificationResponse::Action(id) => {
                            act(&app, &note, id, None);
                        }
                        _ => {}
                    }
                });
            }
            Err(e) => log::warn!("could not show a notification: {e}"),
        }
        app.state::<Desktop>().shown.close(&note.key);
    });
}

#[cfg(target_os = "linux")]
mod linux {
    use futures_util::StreamExt;
    use zbus::Variant;

    use super::*;

    const NAME: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";

    fn escape(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    pub async fn show(
        app: &AppHandle,
        note: &Note,
        closed: &CancellationToken,
    ) -> zbus::Result<()> {
        let conn = super::super::bus::session().await?;
        let can: Vec<String> = conn
            .call_method(Some(NAME), PATH, Some(NAME), "GetCapabilities", &())
            .await?
            .body()
            .deserialize()?;
        let can = |what: &str| can.iter().any(|c| c == what);
        let mut signals = super::super::bus::signals(&conn, NAME, PATH, None).await?;

        let mut actions = Vec::new();
        if can("actions") {
            actions.extend(["default", "Open"]);
            for (id, label) in &note.buttons {
                actions.extend([*id, *label]);
            }
        }
        let body = if can("body-markup") {
            escape(&note.body)
        } else {
            note.body.clone()
        };
        let hints: HashMap<&str, Variant<'_>> = HashMap::from([
            ("desktop-entry", Variant::from("ZOwnCode")),
            ("urgency", Variant::from(1_u8)),
            (
                "category",
                Variant::from(if note.stays {
                    "im.received"
                } else {
                    "transfer.complete"
                }),
            ),
        ]);
        let timeout = if note.stays { 0_i32 } else { -1 };
        let id: u32 = conn
            .call_method(
                Some(NAME),
                PATH,
                Some(NAME),
                "Notify",
                &(
                    "ZOwnCode",
                    0_u32,
                    super::super::icon_path(app).unwrap_or_else(|| "zowncode".into()),
                    note.title.as_str(),
                    body.as_str(),
                    actions,
                    hints,
                    timeout,
                ),
            )
            .await?
            .body()
            .deserialize()?;

        let mut token = None;
        loop {
            let signal = tokio::select! {
                s = signals.next() => match s {
                    Some(s) => s?,
                    None => return Ok(()),
                },
                _ = closed.cancelled() => {
                    conn.call_method(Some(NAME), PATH, Some(NAME), "CloseNotification", &(id,))
                        .await?;
                    return Ok(());
                }
            };
            let header = signal.header();
            let member = header.member().map(|m| m.as_str()).unwrap_or_default();
            match member {
                "ActivationToken" => {
                    if let Ok((which, t)) = signal.body().deserialize::<(u32, String)>()
                        && which == id
                    {
                        token = Some(t);
                    }
                }
                "ActionInvoked" => {
                    if let Ok((which, action)) = signal.body().deserialize::<(u32, String)>()
                        && which == id
                    {
                        act(app, note, &action, token.as_deref());
                        return Ok(());
                    }
                }
                "NotificationClosed" => {
                    if let Ok((which, _)) = signal.body().deserialize::<(u32, u32)>()
                        && which == id
                    {
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ToolStatus;
    use serde_json::json;

    fn call(meta: Option<ToolMeta>) -> ToolCall {
        ToolCall {
            id: "c".into(),
            name: "run_command".into(),
            input: json!({"path": "a"}),
            status: ToolStatus::PendingApproval,
            output: None,
            error: None,
            duration_ms: None,
            meta,
            checks: None,
            opaque: None,
            cut: None,
        }
    }

    fn command(text: &str) -> ToolCall {
        call(Some(ToolMeta::Command {
            command: text.into(),
            cwd: "/srv/app".into(),
            exit_code: None,
            changed: None,
            terminal: None,
            files: None,
        }))
    }

    #[test]
    fn only_what_is_shown_in_full_can_be_allowed_from_a_notification() {
        let a = ask(&command("git push origin main"));
        assert!(a.whole);
        assert_eq!(a.detail, "git push origin main\nin /srv/app");
        assert!(!ask(&command(&"x ".repeat(200))).whole);
        assert!(!ask(&command("a\nb\nc\nd\ne")).whole);
        assert!(!ask(&command(" ")).whole);
        assert!(!ask(&call(None)).whole);
        let edit = call(Some(ToolMeta::Diff {
            path: "src/a.ts".into(),
            added: 3,
            removed: 1,
            lines: Vec::new(),
            created: None,
            outside: None,
        }));
        assert_eq!(ask(&edit).detail, "src/a.ts (+3 −1)");
        assert!(!ask(&edit).whole);
        let question = ask(&call(Some(ToolMeta::Question {
            question: "Which one?".into(),
            options: Vec::new(),
            multiple: false,
            answer: None,
        })));
        assert!(question.answer && !question.whole);
    }

    #[test]
    fn hidden_characters_are_made_visible() {
        let a = ask(&command("echo \u{202e}hidden"));
        assert!(a.detail.contains("\\u{202e}"), "{}", a.detail);
    }

    #[test]
    fn a_reply_reads_as_plain_text() {
        let text =
            plain_text("## Done\n\nAll **five** tests pass in `a.js`.\n```js\nx\n```\n- one more");
        assert_eq!(text, "Done All five tests pass in a.js. one more");
        assert_eq!(short("abcdef", 3), "abc…");
    }

    #[test]
    fn one_notification_per_question() {
        let shown = Shown::default();
        let first = shown.open("a").unwrap();
        assert!(shown.open("a").is_none());
        shown.close("a");
        assert!(first.is_cancelled());
        let second = shown.open("a").unwrap();
        shown.close_all();
        assert!(second.is_cancelled());
    }
}
