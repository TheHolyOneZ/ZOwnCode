use std::time::Duration;

use serde_json::Value;

use super::{RunCtx, undo};
use crate::domain::ToolMeta;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::terminals::{Start, Terminal};
use crate::tools::shell::CommandPlan;
use crate::tools::{Outcome, TypedInput, str_arg};

const FIRST_LOOK: Duration = Duration::from_secs(8);
const LONGEST_WAIT: u64 = 300;

fn meta(t: &Terminal) -> ToolMeta {
    let info = t.info();
    ToolMeta::Command {
        command: crate::util::reveal(&info.command.unwrap_or(info.title)).into_owned(),
        cwd: info.cwd,
        exit_code: info.exit_code,
        changed: None,
        terminal: Some(info.id),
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
    let t = ctx.state.terminals.start(
        ctx.app,
        Start {
            chat: Some(ctx.chat.id.clone()),
            command: Some(plan.command.clone()),
            cwd: plan.cwd.clone(),
            by_agent: true,
            shell: None,
            cols: 120,
            rows: 32,
        },
    )?;
    if let Err(e) = wait(ctx, &t, FIRST_LOOK, None).await {
        t.stop();
        return Err(e);
    }
    let changed = undo::after(
        ctx.state,
        ctx.app,
        [&ctx.chat.id, message_id, call_id],
        &shots,
    )
    .await;
    let mut out = report(ctx, &t, "");
    let names: Vec<String> = changed.iter().map(|p| ctx.roots.display(p)).collect();
    out.output.push_str(&undo::note(&names));
    if let Some(ToolMeta::Command { changed, .. }) = &mut out.meta
        && !names.is_empty()
    {
        *changed = Some(names.len() as u32);
    }
    Ok(out)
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
