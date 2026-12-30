use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tauri::AppHandle;

use super::{RunCtx, RunMode, undo};
use crate::domain::{ChatMode, Message, Part, Role, ToolCall, ToolMeta, ToolStatus};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::state::AppState;
use crate::terminals::{Start, Terminal};
use crate::tools::shell::CommandPlan;
use crate::tools::{Outcome, TypedInput, outside, str_arg};

const FIRST_LOOK: Duration = Duration::from_secs(8);
const LONGEST_WAIT: u64 = 300;
const SETTLE: Duration = Duration::from_millis(1200);
const WAKES_IN_A_ROW: usize = 25;
const WAKE_OUTPUT: usize = 12_000;

fn meta(t: &Terminal) -> ToolMeta {
    let info = t.info();
    ToolMeta::Command {
        command: crate::util::reveal(&info.command.unwrap_or(info.title)).into_owned(),
        cwd: info.cwd,
        exit_code: info.exit_code,
        changed: None,
        terminal: Some(info.id),
        files: None,
    }
}

async fn wait(
    ctx: &RunCtx<'_>,
    t: &Terminal,
    most: Duration,
    until: Option<&regex::Regex>,
) -> AppResult<bool> {
    tokio::select! {
        done = t.quiet(most, until) => Ok(done),
        _ = ctx.cancel.cancelled() => Err(AppError::new(ErrorKind::Cancelled, "Stopped")),
    }
}

fn report(ctx: &RunCtx<'_>, t: &Terminal, note: &str) -> Outcome {
    let text = t.unread(ctx.output_cap);
    ctx.state.terminals.told(t);
    let text = if text.trim().is_empty() {
        "(no new output)"
    } else {
        text.as_str()
    };
    Outcome {
        output: format!("{text}\n[terminal {}: {}{note}]", t.id, t.state()),
        meta: Some(meta(t)),
    }
}

pub(super) async fn start(
    ctx: &RunCtx<'_>,
    message_id: &str,
    call_id: &str,
    plan: &CommandPlan,
) -> AppResult<Outcome> {
    let shots = undo::before(ctx.state, &ctx.roots.write, &plan.command).await;
    let apart = outside::before(&plan.command, &plan.cwd, &ctx.roots.write).await;
    let t = ctx.state.terminals.start(
        ctx.app,
        Start {
            chat: Some(ctx.chat.id.clone()),
            command: Some(plan.command.clone()),
            cwd: plan.cwd.clone(),
            by_agent: true,
            shell: None,
            inside: crate::tools::safebox::for_chat(ctx.state, ctx.chat),
            cols: 120,
            rows: 32,
        },
    )?;
    if let Err(e) = wait(ctx, &t, FIRST_LOOK, None).await {
        t.stop();
        return Err(e);
    }
    if t.exit().is_none() {
        follow(ctx.state.clone(), ctx.app.clone(), &ctx.chat.id, t.clone());
    }
    let changed = undo::after(
        ctx.state,
        ctx.app,
        [&ctx.chat.id, message_id, call_id],
        &shots,
    )
    .await;
    let mut out = report(ctx, &t, "");
    let names: Vec<String> = changed.iter().map(|c| ctx.roots.display(&c.path)).collect();
    out.output.push_str(&undo::note(&names));
    let diffs = undo::diffs(&changed, |p| ctx.roots.display(p));
    undo::put_in(&mut out.meta, changed.len(), diffs);
    let apart = outside::after(apart).await;
    undo::put_in(&mut out.meta, apart.len(), undo::outside_diffs(&apart));
    Ok(out)
}

pub(super) fn watched(state: &AppState, chat: &str) -> Vec<String> {
    state
        .terminals
        .of_agent(chat)
        .iter()
        .filter(|t| t.exit().is_none() && t.has_news())
        .map(|t| t.title().to_string())
        .collect()
}

pub(super) fn hush(state: &AppState, chat: &str) {
    for t in state.terminals.of_agent(chat) {
        t.hush();
    }
}

fn follow(state: Arc<AppState>, app: AppHandle, chat: &str, t: Arc<Terminal>) {
    let chat = chat.to_string();
    tauri::async_runtime::spawn(async move {
        t.ended().await;
        loop {
            tokio::time::sleep(SETTLE).await;
            if !t.has_news() {
                break;
            }
            if !state.runs.busy(&chat) {
                wake(&state, &app, &chat);
                break;
            }
        }
        super::tell_watching(&state, &app, &chat);
    });
}

pub(super) fn is_wake(m: &Message) -> bool {
    m.role == Role::User
        && !m.parts.is_empty()
        && m.parts
            .iter()
            .all(|p| matches!(p, Part::Tool { call } if call.name == "terminal"))
}

fn report_of(state: &AppState, t: &Terminal) -> Part {
    let output = t.unread(WAKE_OUTPUT);
    state.terminals.told(t);
    Part::Tool {
        call: ToolCall {
            id: format!("wake_{}", crate::util::new_id().replace('-', "")),
            name: "terminal".into(),
            input: json!({ "action": "ended", "id": t.id, "command": t.title(), "state": t.state() }),
            status: ToolStatus::Done,
            output: Some(output),
            error: None,
            duration_ms: None,
            meta: Some(meta(t)),
            checks: None,
            opaque: None,
            cut: None,
        },
    }
}

fn wake(state: &Arc<AppState>, app: &AppHandle, chat_id: &str) {
    let Ok(chat) = state.db.get_chat(chat_id) else {
        return;
    };
    let in_workflow = state
        .db
        .workflow_run(chat_id)
        .ok()
        .flatten()
        .is_some_and(|r| r.status != crate::workflows::WorkflowStatus::Done);
    if chat.media || in_workflow || matches!(chat.mode, ChatMode::Ask | ChatMode::Plan) {
        return;
    }
    let messages = state.db.list_messages(chat_id).unwrap_or_default();
    let in_a_row = messages
        .iter()
        .rev()
        .filter(|m| m.role == Role::User)
        .take_while(|m| is_wake(m))
        .count();
    if in_a_row >= WAKES_IN_A_ROW {
        log::info!("a chat woke up {in_a_row} times in a row, so it now waits for the user");
        return;
    }
    let ended: Vec<Part> = state
        .terminals
        .of_agent(chat_id)
        .iter()
        .filter(|t| t.exit().is_some() && t.has_news())
        .map(|t| report_of(state, t))
        .collect();
    if ended.is_empty() {
        return;
    }
    let message = Message {
        id: crate::util::new_id(),
        chat_id: chat_id.to_string(),
        role: Role::User,
        parts: ended,
        model: None,
        provider_id: None,
        usage: None,
        created_at: crate::util::now_ms(),
        duration_ms: None,
    };
    if let Err(e) = super::start_run(state.clone(), app.clone(), chat, message, RunMode::Normal) {
        log::warn!("could not wake a chat: {}", e.message);
    }
}

fn own(ctx: &RunCtx<'_>, id: Option<&str>) -> AppResult<std::sync::Arc<Terminal>> {
    let mut mine = ctx.state.terminals.of_agent(&ctx.chat.id);
    let known = |list: &[std::sync::Arc<Terminal>]| {
        list.iter()
            .map(|t| t.id.clone())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match id {
        Some(id) => match mine.iter().position(|t| t.id == id) {
            Some(at) => Ok(mine.swap_remove(at)),
            None => Err(AppError::not_found(if mine.is_empty() {
                format!("There is no terminal {id}. No background commands are open in this chat.")
            } else {
                format!("There is no terminal {id}. Open ones: {}.", known(&mine))
            })),
        },
        None if mine.len() == 1 => Ok(mine.remove(0)),
        None => Err(AppError::invalid(if mine.is_empty() {
            "No background commands are open in this chat.".to_string()
        } else {
            format!("id is required. Open terminals: {}.", known(&mine))
        })),
    }
}

pub(super) async fn tool(ctx: &RunCtx<'_>, input: &Value) -> AppResult<Outcome> {
    let id = str_arg(input, "id");
    match str_arg(input, "action").unwrap_or("read") {
        "list" => {
            let lines: Vec<String> = ctx
                .state
                .terminals
                .of_agent(&ctx.chat.id)
                .iter()
                .map(|t| {
                    let info = t.info();
                    format!("{}: `{}` in {}, {}", t.id, info.title, info.cwd, t.state())
                })
                .collect();
            Ok(Outcome {
                output: if lines.is_empty() {
                    "No background commands are open in this chat.".into()
                } else {
                    lines.join("\n")
                },
                meta: None,
            })
        }
        "read" => {
            let t = own(ctx, id)?;
            let until = str_arg(input, "until")
                .map(|p| {
                    regex::RegexBuilder::new(p)
                        .size_limit(1 << 20)
                        .build()
                        .map_err(|e| {
                            AppError::invalid(format!(
                                "until isn't a valid regular expression: {e}"
                            ))
                        })
                })
                .transpose()?;
            let secs = input
                .get("wait_secs")
                .and_then(Value::as_u64)
                .unwrap_or(if until.is_some() { 60 } else { 0 })
                .min(LONGEST_WAIT);
            let mut note = "";
            if secs > 0 {
                let done = wait(ctx, &t, Duration::from_secs(secs), until.as_ref()).await?;
                if !done && until.is_some() {
                    note = ", no match in that time";
                }
            }
            Ok(report(ctx, &t, note))
        }
        "stop" => {
            let t = own(ctx, id)?;
            if t.exit().is_none() {
                t.stop();
                let _ = wait(ctx, &t, Duration::from_secs(4), Some(&NEVER)).await?;
            }
            Ok(report(ctx, &t, ""))
        }
        other => Err(AppError::invalid(format!(
            "Unknown terminal action {other}."
        ))),
    }
}

static NEVER: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"[^\s\S]").unwrap());

pub(super) async fn type_into(ctx: &RunCtx<'_>, typed: &TypedInput) -> AppResult<Outcome> {
    let t = own(ctx, Some(&typed.terminal))?;
    let _ = t.unread(0);
    t.write(format!("{}\r", typed.text.trim_end_matches(['\r', '\n'])).as_bytes())?;
    wait(ctx, &t, Duration::from_secs(10), None).await?;
    let mut out = report(ctx, &t, "");
    out.meta = Some(typed.meta());
    Ok(out)
}
