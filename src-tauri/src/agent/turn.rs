use std::sync::Arc;
use std::time::Duration;

use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use super::builder::MessageBuilder;
use super::{checkpoint, keep, save, update_call};
use crate::domain::{ProviderKind, ToolStatus, Usage};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::events::{AgentEvent, emit};
use crate::providers::{self, ChatRequest, ProviderConfig, StopReason, StreamEvent, catalog};
use crate::state::AppState;

const RETRIES: u32 = 2;
const CHECKPOINT_EVERY: Duration = Duration::from_secs(2);

pub fn notice(app: &AppHandle, chat_id: &str, text: Option<String>) {
    emit(
        app,
        AgentEvent::Notice {
            chat_id: chat_id.to_string(),
            text,
        },
    );
}

fn retryable(kind: ProviderKind, e: &AppError) -> bool {
    e.kind == ErrorKind::Network && !kind.runs_itself()
}

pub async fn stream_turn(
    state: &Arc<AppState>,
    app: &AppHandle,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    b: &mut MessageBuilder,
    cancel: &CancellationToken,
) -> AppResult<StopReason> {
    if cfg.kind == ProviderKind::Local {
        let chat_id = b.msg.chat_id.clone();
        tokio::select! {
            () = cancel.cancelled() => {
                return Err(AppError::new(ErrorKind::Cancelled, "Stopped"));
            }
            done = crate::local::warm(state, &req.model, |text| notice(app, &chat_id, text)) => done?,
        }
    }
    let mark = b.mark();
    let mut attempt = 0;
    loop {
        match attempt_turn(state, app, cfg, req, b, cancel).await {
            Err(e) if attempt < RETRIES && retryable(cfg.kind, &e) => {
                attempt += 1;
                log::warn!("turn failed, retry {attempt}: {}", e.message);
                b.rollback(&mark);
                save(state, app, b);
                notice(
                    app,
                    &b.msg.chat_id,
                    Some(format!(
                        "The connection dropped. Trying again ({attempt} of {RETRIES})."
                    )),
                );
                tokio::select! {
                    _ = cancel.cancelled() => {
                        return Err(AppError::new(ErrorKind::Cancelled, "Stopped"));
                    }
                    _ = tokio::time::sleep(Duration::from_millis(900 * u64::from(attempt))) => {}
                }
            }
            other => return other,
        }
    }
}

async fn attempt_turn(
    state: &Arc<AppState>,
    app: &AppHandle,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    b: &mut MessageBuilder,
    cancel: &CancellationToken,
) -> AppResult<StopReason> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<StreamEvent>();
    let http = state.http.clone();
    let fut = providers::stream(&http, cfg, req, tx);
    tokio::pin!(fut);
    let mut tick = tokio::time::interval(CHECKPOINT_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let mut stop = StopReason::EndTurn;
    let mut result: Option<AppResult<()>> = None;
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(AppError::new(ErrorKind::Cancelled, "Stopped")),
            res = &mut fut, if result.is_none() => { result = Some(res); }
            ev = rx.recv() => {
                let Some(ev) = ev else { break };
                if let Some(s) = on_event(state, app, &cfg.id, &req.model, b, ev) {
                    stop = s;
                }
            }
            _ = tick.tick() => checkpoint(state, b),
        }
    }
    match result {
        Some(res) => res?,
        None => fut.await?,
    }
    if let Some(ms) = b.close_thinking(None) {
        emit(
            app,
            AgentEvent::ThinkingDone {
                chat_id: b.msg.chat_id.clone(),
                message_id: b.msg.id.clone(),
                duration_ms: ms,
            },
        );
    }
    Ok(stop)
}

pub(crate) fn on_event(
    state: &AppState,
    app: &AppHandle,
    provider_id: &str,
    model_id: &str,
    b: &mut MessageBuilder,
    ev: StreamEvent,
) -> Option<StopReason> {
    let stop = apply(state, app, provider_id, model_id, b, ev);
    if state.runs.is_behind(&b.msg.chat_id) {
        emit(
            app,
            AgentEvent::MessageSaved {
                chat_id: b.msg.chat_id.clone(),
                message: b.msg.clone(),
            },
        );
    }
    stop
}

fn apply(
    state: &AppState,
    app: &AppHandle,
    provider_id: &str,
    model_id: &str,
    b: &mut MessageBuilder,
    ev: StreamEvent,
) -> Option<StopReason> {
    let chat_id = b.msg.chat_id.clone();
    let msg_id = b.msg.id.clone();
    match ev {
        StreamEvent::Text(t) => {
            if let Some(ms) = b.text(&t) {
                emit(
                    app,
                    AgentEvent::ThinkingDone {
                        chat_id: chat_id.clone(),
                        message_id: msg_id.clone(),
                        duration_ms: ms,
                    },
                );
            }
            emit(
                app,
                AgentEvent::TextDelta {
                    chat_id: chat_id.clone(),
                    message_id: msg_id.clone(),
                    text: t,
                },
            );
        }
        StreamEvent::Thinking(t) => {
            b.thinking(&t);
            emit(
                app,
                AgentEvent::ThinkingDelta {
                    chat_id: chat_id.clone(),
                    message_id: msg_id.clone(),
                    text: t,
                },
            );
        }
        StreamEvent::ThinkingEnd { opaque } => {
            if let Some(ms) = b.thinking_end(opaque) {
                emit(
                    app,
                    AgentEvent::ThinkingDone {
                        chat_id: chat_id.clone(),
                        message_id: msg_id.clone(),
                        duration_ms: ms,
                    },
                );
            }
        }
        StreamEvent::ToolStart { id, name } => {
            let call = b.tool_start(&id, &name);
            emit(
                app,
                AgentEvent::ToolStarted {
                    chat_id: chat_id.clone(),
                    message_id: msg_id.clone(),
                    call,
                },
            );
        }
        StreamEvent::ToolDelta { id, json } => {
            b.tool_delta(&id, &json);
            emit(
                app,
                AgentEvent::ToolInputDelta {
                    chat_id: chat_id.clone(),
                    message_id: msg_id.clone(),
                    call_id: id,
                    json,
                },
            );
        }
        StreamEvent::ToolEnd { id, input, opaque } => {
            if let Some(call) = b.tool_end(&id, input, opaque) {
                emit(
                    app,
                    AgentEvent::ToolUpdated {
                        chat_id: chat_id.clone(),
                        message_id: msg_id.clone(),
                        call,
                    },
                );
            }
            keep(state, b);
        }
        StreamEvent::Usage(u) => {
            let context_tokens = u.context_tokens.unwrap_or(
                u.input_tokens + u.cache_read_tokens + u.cache_write_tokens + u.output_tokens,
            );
            b.context_tokens = Some(context_tokens.saturating_sub(u.output_tokens));
            let total = b.msg.usage.get_or_insert_with(Usage::default);
            total.input_tokens += u.input_tokens;
            total.output_tokens += u.output_tokens;
            total.cache_read_tokens += u.cache_read_tokens;
            total.cache_write_tokens += u.cache_write_tokens;
            total.context_tokens = Some(context_tokens);
            emit(
                app,
                AgentEvent::Usage {
                    chat_id: chat_id.clone(),
                    usage: total.clone(),
                    context_tokens,
                },
            );
        }
        StreamEvent::ToolRejected { id, message } => {
            update_call(app, b, &id, |c| {
                c.status = ToolStatus::Error;
                c.error = Some(message);
            });
        }
        StreamEvent::Model(id) => {
            let label = catalog::pretty_label(&id);
            if state
                .db
                .set_model_label(provider_id, model_id, &label)
                .unwrap_or(false)
            {
                emit(app, AgentEvent::ModelsChanged {});
            }
        }
        StreamEvent::NoTools => {
            b.text_tools = true;
            if state
                .db
                .set_model_tools(provider_id, model_id, false)
                .unwrap_or(false)
            {
                emit(app, AgentEvent::ModelsChanged {});
            }
        }
        StreamEvent::Limits(newer) => {
            let key = providers::claude_code::usage_key(provider_id);
            let mut usage: crate::domain::PlanUsage = state
                .db
                .get_setting(&key)
                .ok()
                .flatten()
                .unwrap_or_default();
            usage.absorb(newer);
            let _ = state.db.set_setting(&key, &usage);
            emit(
                app,
                AgentEvent::PlanUsage {
                    provider_id: provider_id.to_string(),
                    usage,
                },
            );
        }
        StreamEvent::Stop(s) => return Some(s),
    }
    None
}
