pub mod approvals;
pub mod background;
mod budget;
pub mod builder;
mod checks;
pub mod compact;
pub mod context;
pub mod exec;
pub mod failover;
pub mod helpers;
pub mod inbox;
pub mod native;
pub mod registry;
pub mod report;
mod setup;
pub mod side;
pub mod suggest;
mod testing;
pub mod title;
pub mod turn;
mod undo;
pub mod workflow;

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use futures_util::FutureExt;

use serde::Deserialize;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::domain::{
    Chat, ChatMode, Effort, MediaBase, MediaRequest, Message, ModelInfo, ModelRef, Part,
    PlanStatus, Project, ProviderKind, Role, RunStatus, SwitchWhy, ToolCall, ToolMeta, ToolStatus,
};
use crate::error::{AppError, AppResult, ErrorKind, explain};
use crate::events::{AgentEvent, emit};
use crate::providers::{self, ChatRequest, ProviderConfig, StopReason, catalog, profiles};
use crate::skills::typed;
use crate::state::AppState;
use crate::tools::{self, guard::Roots};
use crate::util::{new_id, now_ms};
use builder::MessageBuilder;
use setup::{SMALL_WINDOW, Setup};

pub const DEFAULT_TITLE: &str = "New chat";
pub const BUILD_IT: &str = "Build the plan.";
const MAX_TURNS: usize = 200;
const SERVER_WAIT: std::time::Duration = std::time::Duration::from_secs(12);
const MAX_MENTION_BYTES: usize = 60_000;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageInput {
    pub media_type: String,
    pub data: String,
    #[ts(optional)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UserInput {
    pub text: String,
    #[serde(default)]
    pub images: Vec<ImageInput>,
    #[serde(default)]
    #[ts(optional)]
    pub files: Option<Vec<FileInput>>,
    #[serde(default)]
    #[ts(optional)]
    pub create: Option<MediaRequest>,
    #[serde(default)]
    #[ts(optional)]
    pub base: Option<MediaBase>,
    #[serde(default)]
    #[ts(optional)]
    pub literal: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileInput {
    pub name: String,
    pub content: String,
}

fn output_limit(cfg: &ProviderConfig, model: &str, info: Option<&ModelInfo>) -> u32 {
    let (cap, usual) = match cfg.kind {
        ProviderKind::Anthropic | ProviderKind::ClaudeCode => (128_000, 32_000),
        ProviderKind::Openai | ProviderKind::Codex => (64_000, 32_000),
        ProviderKind::Gemini => (65_536, 32_768),
        ProviderKind::OpenaiCompat => (32_000, 16_384),
        ProviderKind::Ollama | ProviderKind::Local => (8_192, 8_192),
        ProviderKind::Acp => (32_000, 16_384),
    };
    let window = info.map_or(128_000, |m| m.context_window);
    info.and_then(|m| m.max_output)
        .or_else(|| profiles::find(cfg, model).map(|p| p.output))
        .filter(|n| *n > 0)
        .unwrap_or(usual)
        .min(cap)
        .min(window / 4)
        .max(1_024) as u32
}

pub fn chat_roots(projects: &[Project]) -> Roots {
    Roots {
        write: projects
            .iter()
            .filter_map(|p| dunce::canonicalize(&p.path).ok())
            .collect(),
        read: Vec::new(),
    }
}

pub fn project_paths(state: &AppState, chat: &Chat) -> Vec<PathBuf> {
    state
        .db
        .projects_for(chat)
        .into_iter()
        .map(|p| PathBuf::from(p.path))
        .collect()
}

fn skill_part(state: &AppState, chat: &Chat, text: &str) -> Option<Part> {
    let text = text.trim();
    let first = text.split_whitespace().next()?;
    let name = first.strip_prefix('/')?;
    let taken = crate::acp::load(state, &chat.model.provider_id)
        .is_ok_and(|c| c.commands.iter().any(|c| c.name == name));
    if taken {
        return None;
    }
    if let Ok((name, body)) = tools::skill::load(&state.db, name) {
        return Some(Part::File {
            path: format!("{name}/SKILL.md"),
            content: format!(
                "The user invoked the skill \"{name}\". Follow it for this request.\n\n{body}"
            ),
        });
    }
    let provider = &chat.model.provider_id;
    let mut paths = project_paths(state, chat);
    paths.extend(
        state
            .db
            .list_projects()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| chat.project_ids.contains(&p.id))
            .map(|p| PathBuf::from(p.path)),
    );
    let found = typed::Where::of(state, provider, paths).find(name)?;
    let claude_does_it = found.known_to_claude
        && chat.mode == ChatMode::Native
        && state
            .provider_config(provider)
            .is_ok_and(|c| c.kind == ProviderKind::ClaudeCode);
    if claude_does_it {
        return None;
    }
    Some(Part::File {
        path: crate::providers::logins::short_path(&found.path),
        content: found.filled(&text[first.len()..])?,
    })
}

fn mention_parts(roots: &Roots, text: &str) -> Vec<Part> {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?:^|\s)@([\w./\\-]+[\w])").unwrap());
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for cap in RE.captures_iter(text) {
        let raw = &cap[1];
        let Ok(path) = roots.resolve_read(raw) else {
            continue;
        };
        if !path.is_file() || !seen.insert(path.clone()) {
            continue;
        }
        let Ok(mut content) = tools::fs::read_text(&path) else {
            continue;
        };
        if content.len() > MAX_MENTION_BYTES {
            let cut = content.floor_char_boundary(MAX_MENTION_BYTES);
            content.truncate(cut);
            content.push_str("\n… [file truncated; use read_file for the rest]");
        }
        out.push(Part::File {
            path: roots.display(&path),
            content,
        });
    }
    out
}

fn user_parts(state: &AppState, chat: &Chat, text: &str, images: Vec<Part>) -> Vec<Part> {
    let projects: Vec<Project> = state.db.projects_for(chat);
    let roots = chat_roots(&projects);
    let mut parts = images;
    parts.extend(skill_part(state, chat, text));
    parts.extend(mention_parts(&roots, text));
    if !text.trim().is_empty() {
        parts.push(Part::Text {
            text: text.to_string(),
        });
    }
    parts
}

pub fn send_message(
    state: Arc<AppState>,
    app: AppHandle,
    chat_id: &str,
    mut input: UserInput,
    mode: RunMode,
) -> AppResult<()> {
    let files = input.files.take().unwrap_or_default();
    if input.text.trim().is_empty() && input.images.is_empty() && files.is_empty() {
        return Err(AppError::invalid("Message is empty."));
    }
    let chat = state.db.get_chat(chat_id)?;
    if let Some(request) = &input.create {
        crate::media::check(&state, request, &input.text, input.images.len())?;
    } else if chat.media {
        return Err(AppError::invalid(
            "This chat only makes images and videos. Start a new chat to talk to a model.",
        ));
    }
    let user = user_message(&state, &chat, input, files);
    let (chat, mode) = workflow::answering(&state, chat, mode);
    start_run(state, app, chat, user, mode)
}

fn order_parts(mut parts: Vec<Part>, order: Part, text: String) -> Vec<Part> {
    parts.retain(|p| matches!(p, Part::Image { .. }));
    parts.push(order);
    parts.push(Part::Text { text });
    parts
}

fn user_message(state: &AppState, chat: &Chat, input: UserInput, files: Vec<FileInput>) -> Message {
    let images: Vec<Part> = input
        .images
        .into_iter()
        .map(|img| Part::Image {
            media_type: img.media_type,
            data: img.data,
            name: img.name,
            cut: None,
        })
        .chain(files.into_iter().map(|f| Part::File {
            path: f.name,
            content: f.content,
        }))
        .collect();
    Message {
        id: new_id(),
        chat_id: chat.id.clone(),
        role: Role::User,
        parts: match input.create {
            Some(request) => {
                let base = match input.base {
                    Some(base) if chat.media => base,
                    _ if chat.media => MediaBase::Latest,
                    _ => MediaBase::Fresh,
                };
                let order = Part::Create {
                    request,
                    base,
                    literal: input.literal.filter(|l| !l.trim().is_empty()),
                };
                order_parts(images, order, input.text)
            }
            None => user_parts(state, chat, &input.text, images),
        },
        model: None,
        provider_id: None,
        usage: None,
        created_at: now_ms(),
        duration_ms: None,
    }
}

pub fn steer(state: &AppState, chat_id: &str, id: String, mut input: UserInput) -> AppResult<bool> {
    if input.create.is_some() || !state.inbox.is_open(chat_id) {
        return Ok(false);
    }
    let files = input.files.take().unwrap_or_default();
    if input.text.trim().is_empty() && input.images.is_empty() && files.is_empty() {
        return Err(AppError::invalid("Message is empty."));
    }
    let chat = state.db.get_chat(chat_id)?;
    let message = user_message(state, &chat, input, files);
    Ok(state.inbox.add(chat_id, inbox::Waiting { id, message }))
}

fn step_in(
    state: &AppState,
    app: &AppHandle,
    b: &mut MessageBuilder,
    waiting: Vec<inbox::Waiting>,
) {
    b.seal();
    if !b.msg.parts.is_empty() {
        save(state, app, b);
    }
    let mut at = now_ms().max(b.msg.created_at + 1);
    let mut taken = Vec::new();
    let mut user_messages = Vec::new();
    for w in waiting {
        let mut m = w.message;
        m.created_at = at;
        at += 1;
        if let Err(e) = state.db.upsert_message(&m) {
            log::error!("could not save a message: {}", e.message);
        }
        taken.push(w.id);
        user_messages.push(m);
    }
    let next = Message {
        id: new_id(),
        chat_id: b.msg.chat_id.clone(),
        role: Role::Assistant,
        parts: Vec::new(),
        model: b.msg.model.clone(),
        provider_id: b.msg.provider_id.clone(),
        usage: None,
        created_at: at,
        duration_ms: None,
    };
    let _ = state.db.set_active_run(&next);
    emit(
        app,
        AgentEvent::RunContinued {
            chat_id: next.chat_id.clone(),
            user_messages,
            assistant_message: next.clone(),
            taken,
        },
    );
    let text_tools = b.text_tools;
    *b = MessageBuilder::new(next);
    b.text_tools = text_tools;
}

fn did_something(m: &Message) -> bool {
    m.parts.iter().any(|p| match p {
        Part::Error { .. } | Part::Thinking { .. } | Part::Switch { .. } => false,
        Part::Text { text } => !text.trim().is_empty(),
        _ => true,
    })
}

fn approved_plan(messages: &[Message], asked: usize) -> Option<PlanInput> {
    let from = match messages[asked].parts.as_slice() {
        [Part::Text { text }] if text == BUILD_IT => asked.saturating_sub(1),
        _ => asked,
    };
    messages[from..]
        .iter()
        .rev()
        .flat_map(|m| m.parts.iter().rev())
        .find_map(|p| match p {
            Part::Tool { call }
                if call.name == "submit_plan"
                    && matches!(
                        call.meta,
                        Some(ToolMeta::Plan {
                            status: PlanStatus::Approved
                        })
                    ) =>
            {
                Some(PlanInput::from_input(&call.input))
            }
            _ => None,
        })
}

pub fn carry_on(state: Arc<AppState>, app: AppHandle, chat_id: &str) -> AppResult<()> {
    if state.runs.busy(chat_id) {
        return Err(AppError::invalid(
            "This chat is already working. Stop it or wait for it to finish.",
        ));
    }
    let mut chat = state.db.get_chat(chat_id)?;
    let kind = state
        .db
        .get_provider(&chat.model.provider_id)
        .map(|p| p.kind)
        .ok();
    if chat.mode == ChatMode::Native && !kind.is_some_and(|k| k.runs_itself()) {
        chat.mode = ChatMode::Agent;
        state.db.update_chat(&chat)?;
        emit(&app, AgentEvent::ChatUpdated { chat: chat.clone() });
    }
    let mut messages = state.db.list_messages(chat_id)?;
    let asked = messages
        .iter()
        .rposition(|m| m.role == Role::User)
        .ok_or_else(|| AppError::not_found("There's nothing to continue yet."))?;
    if !messages[asked + 1..].iter().any(did_something) {
        let id = messages[asked].id.clone();
        return resend(state, app, chat_id, &id, None);
    }
    let mut hit_limit = false;
    while let Some(m) = messages.last_mut()
        && m.role == Role::Assistant
    {
        let said = match m.parts.last() {
            Some(Part::Error { message }) => failover::says_limit(message),
            _ => break,
        };
        let moved = m.provider_id.as_deref() != Some(&chat.model.provider_id);
        if !said && !moved {
            break;
        }
        hit_limit |= said;
        m.parts.pop();
        let bare = !did_something(m);
        if bare {
            m.parts.clear();
            state.db.delete_messages_from(chat_id, m.created_at)?;
        } else {
            state.db.upsert_message(m)?;
        }
        emit(
            &app,
            AgentEvent::MessageSaved {
                chat_id: chat_id.to_string(),
                message: m.clone(),
            },
        );
        if !bare {
            break;
        }
        messages.pop();
    }
    let before = messages[asked..]
        .iter()
        .rfind(|m| m.role == Role::Assistant)
        .and_then(|m| {
            Some(ModelRef {
                provider_id: m.provider_id.clone()?,
                model_id: m.model.clone()?,
            })
        })
        .filter(|m| match kind {
            Some(ProviderKind::Acp) => m.provider_id != chat.model.provider_id,
            _ => *m != chat.model,
        });
    let parts = match &before {
        Some(old) => {
            providers::claude_code::forget(chat_id);
            providers::codex::end_run(chat_id);
            vec![Part::Switch {
                from: failover::name_of(&state, old),
                to: failover::name_of(&state, &chat.model),
                why: if hit_limit {
                    SwitchWhy::Limit
                } else {
                    SwitchWhy::Picked
                },
            }]
        }
        None => Vec::new(),
    };
    let mode = approved_plan(&messages, asked).map_or(RunMode::Normal, RunMode::Build);
    if go_on(state, app, chat, parts, mode) {
        Ok(())
    } else {
        Err(AppError::invalid(
            "This chat is already working. Stop it or wait for it to finish.",
        ))
    }
}

fn go_on(
    state: Arc<AppState>,
    app: AppHandle,
    chat: Chat,
    parts: Vec<Part>,
    mode: RunMode,
) -> bool {
    let run_id = new_id();
    let Some(cancel) = state.runs.start(&chat.id, &run_id) else {
        return false;
    };
    let last = state
        .db
        .list_messages(&chat.id)
        .ok()
        .and_then(|l| l.last().map(|m| m.created_at))
        .unwrap_or(0);
    let mut assistant = empty_reply(&chat, now_ms().max(last + 1));
    assistant.parts = parts;
    state.inbox.open(&chat.id);
    let _ = state.db.set_active_run(&assistant);
    let _ = state.db.touch_chat(&chat.id);
    emit(
        &app,
        AgentEvent::RunContinued {
            chat_id: chat.id.clone(),
            user_messages: Vec::new(),
            assistant_message: assistant.clone(),
            taken: Vec::new(),
        },
    );
    tauri::async_runtime::spawn(run(state, app, chat, assistant, run_id, cancel, mode));
    true
}

pub fn watching(state: &AppState, chat_id: &str) -> Vec<String> {
    let mut list = native::watching(chat_id);
    list.extend(background::watched(state, chat_id));
    list
}

pub fn tell_watching(state: &AppState, app: &AppHandle, chat_id: &str) {
    emit(
        app,
        AgentEvent::Watching {
            chat_id: chat_id.to_string(),
            tasks: watching(state, chat_id),
        },
    );
}

pub fn stop_watching(state: &AppState, app: &AppHandle, chat_id: &str) {
    native::let_go(chat_id);
    background::hush(state, chat_id);
    tell_watching(state, app, chat_id);
}

pub fn resend(
    state: Arc<AppState>,
    app: AppHandle,
    chat_id: &str,
    message_id: &str,
    text: Option<String>,
) -> AppResult<()> {
    let chat = state.db.get_chat(chat_id)?;
    let mut user = state
        .db
        .list_messages(chat_id)?
        .into_iter()
        .find(|m| m.id == message_id && m.role == Role::User)
        .ok_or_else(|| AppError::not_found("That message is no longer in this chat."))?;
    if let Some(text) = text {
        if text.trim().is_empty() {
            return Err(AppError::invalid("Message is empty."));
        }
        let order = user.parts.iter().find_map(|p| match p {
            Part::Create { request, base, .. } => Some(Part::Create {
                request: request.clone(),
                base: base.clone(),
                literal: None,
            }),
            _ => None,
        });
        let images: Vec<Part> = user
            .parts
            .into_iter()
            .filter(|p| matches!(p, Part::Image { .. }))
            .collect();
        user.parts = match order {
            Some(order) => order_parts(images, order, text),
            None => user_parts(&state, &chat, &text, images),
        };
    }
    if let Some(run) = state.db.workflow_run(chat_id)? {
        if let Some(index) = workflow::step_of(&user) {
            return workflow::redo(state, app, run, &user, index);
        }
        if run.request == user.id {
            return workflow::restart(state, app, run, user);
        }
    }
    start_run(state, app, chat, user, RunMode::Normal)
}

fn start_run(
    state: Arc<AppState>,
    app: AppHandle,
    mut chat: Chat,
    user: Message,
    mode: RunMode,
) -> AppResult<()> {
    let run_id = new_id();
    let cancel = state.runs.start(&chat.id, &run_id).ok_or_else(|| {
        AppError::invalid("This chat is already working. Stop it or wait for it to finish.")
    })?;
    let assistant = empty_reply(&chat, now_ms().max(user.created_at + 1));
    let made = crate::media::made_in(&state, &chat.id);
    let saved = state
        .db
        .upsert_message(&user)
        .and_then(|_| state.db.delete_messages_after(&chat.id, user.created_at));
    if let Err(e) = saved {
        state.runs.finish(&chat.id, &run_id);
        return Err(e);
    }
    if !crate::media::is_order(&user) {
        state.inbox.open(&chat.id);
    }
    crate::media::drop_unused(&state, made);
    workflow::drop_if_gone(&state, &app, &chat.id);
    if chat.summary_upto.is_some_and(|u| u >= user.created_at) {
        chat.summary = None;
        chat.summary_upto = None;
        emit(&app, AgentEvent::ChatUpdated { chat: chat.clone() });
    }
    let _ = state.db.set_active_run(&assistant);
    let _ = state.db.touch_chat(&chat.id);
    title::name_after_request(&state, &app, &mut chat, &user);
    emit(
        &app,
        AgentEvent::RunStarted {
            chat_id: chat.id.clone(),
            user_message: user,
            assistant_message: Some(assistant.clone()),
        },
    );
    tauri::async_runtime::spawn(run(state, app, chat, assistant, run_id, cancel, mode));
    Ok(())
}

pub fn cut(state: &AppState, app: &AppHandle, chat_id: &str, from: i64) -> AppResult<()> {
    let made = crate::media::made_in(state, chat_id);
    state.db.delete_messages_from(chat_id, from)?;
    crate::media::drop_unused(state, made);
    workflow::drop_if_gone(state, app, chat_id);
    if let Ok(chat) = state.db.get_chat(chat_id) {
        emit(app, AgentEvent::ChatUpdated { chat });
    }
    Ok(())
}

fn empty_reply(chat: &Chat, created_at: i64) -> Message {
    Message {
        id: new_id(),
        chat_id: chat.id.clone(),
        role: Role::Assistant,
        parts: Vec::new(),
        model: Some(chat.model.model_id.clone()),
        provider_id: Some(chat.model.provider_id.clone()),
        usage: None,
        created_at,
        duration_ms: None,
    }
}

async fn run(
    state: Arc<AppState>,
    app: AppHandle,
    chat: Chat,
    assistant: Message,
    run_id: String,
    cancel: CancellationToken,
    mode: RunMode,
) {
    let (_, result) = reply(&state, &app, &chat, assistant, &cancel, mode).await;
    finish(state, app, &chat, &run_id, result);
}

fn crashed() -> AppError {
    AppError::internal(
        "Something went wrong inside ZOwnCode, so this reply stopped. The rest of the app keeps working, and the \
         details are in the log.",
    )
}

async fn reply(
    state: &Arc<AppState>,
    app: &AppHandle,
    chat: &Chat,
    assistant: Message,
    cancel: &CancellationToken,
    mut mode: RunMode,
) -> (Message, AppResult<()>) {
    let mut b = MessageBuilder::new(assistant);
    let mut now = chat.clone();
    let mut relay = failover::Relay::new(state, chat);
    if let Some(r) = &mut relay
        && !matches!(mode, RunMode::Wake)
    {
        r.before(state, app, &mut now, &mut b, &mut mode, cancel)
            .await;
    }
    let result = loop {
        let result = AssertUnwindSafe(run_inner(state, app, &now, &mut b, cancel, &mut mode))
            .catch_unwind()
            .await
            .unwrap_or_else(|_| Err(crashed()));
        let (Err(e), Some(r)) = (&result, &mut relay) else {
            break result;
        };
        if !r
            .after(state, app, &mut now, &mut b, &mut mode, e, cancel)
            .await
        {
            break result;
        }
    };
    b.seal();
    if let Err(e) = &result
        && e.kind != ErrorKind::Cancelled
    {
        b.push_error(explain(&e.message));
    }
    if !b.msg.parts.is_empty() {
        let _ = state.db.upsert_message(&b.msg);
    }
    emit(
        app,
        AgentEvent::MessageSaved {
            chat_id: chat.id.clone(),
            message: b.msg.clone(),
        },
    );
    providers::claude_code::end_run(&chat.id);
    providers::codex::end_run(&chat.id);
    tauri::async_runtime::spawn(crate::commands::plans::refresh_usage(
        state.clone(),
        app.clone(),
        b.msg
            .provider_id
            .clone()
            .unwrap_or_else(|| chat.model.provider_id.clone()),
    ));
    let _ = state.db.clear_active_run(&chat.id);
    (b.msg, result)
}

fn finish(state: Arc<AppState>, app: AppHandle, chat: &Chat, run_id: &str, result: AppResult<()>) {
    let later = result
        .as_ref()
        .err()
        .and_then(|e| failover::wait_until(&state, chat, e));
    let (status, error) = match result {
        Ok(()) => (RunStatus::Idle, None),
        Err(e) if e.kind == ErrorKind::Cancelled => (RunStatus::Idle, None),
        Err(e) => (RunStatus::Error, Some(explain(&e.message))),
    };
    state.inbox.close(&chat.id);
    state.runs.finish(&chat.id, run_id);
    crate::planned::finished(&state, &app, &chat.id, error.as_deref(), later.is_some());
    emit(
        &app,
        AgentEvent::RunFinished {
            chat_id: chat.id.clone(),
            status,
            error,
            later,
        },
    );
    native::look_again(&chat.id);
    tell_watching(&state, &app, &chat.id);

    let made = state
        .db
        .last_request(&chat.id)
        .is_ok_and(|m| m.is_some_and(|m| crate::media::is_order(&m)));
    if status == RunStatus::Idle && !made {
        tauri::async_runtime::spawn(title::generate_title(
            state.clone(),
            app.clone(),
            chat.id.clone(),
        ));
        tauri::async_runtime::spawn(suggest::suggest_memories(state, app, chat.id.clone()));
    }
}

pub const INSTRUCTION_FILES: [&str; 3] =
    ["AGENTS.md", "CLAUDE.md", ".github/copilot-instructions.md"];

fn project_instructions(projects: &[Project]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for p in projects {
        for name in INSTRUCTION_FILES {
            let path = PathBuf::from(&p.path).join(name);
            if let Ok(text) = std::fs::read_to_string(&path) {
                let text: String = text.chars().take(20_000).collect();
                out.push((format!("{} ({name})", p.name), text));
                break;
            }
        }
    }
    out
}

struct RunCtx<'a> {
    state: &'a Arc<AppState>,
    app: &'a AppHandle,
    chat: &'a Chat,
    projects: Vec<Project>,
    roots: Roots,
    mcp: std::collections::HashMap<String, (crate::mcp::McpServer, String)>,
    output_cap: usize,
    skills: Vec<(String, String)>,
    search: Option<tools::websearch::Source>,
    cancel: &'a CancellationToken,
    session: String,
    only: Option<Vec<String>>,
    trusted: bool,
}

#[derive(Debug, Clone)]
pub enum RunMode {
    Normal,
    Build(PlanInput),
    Plan,
    Step(Option<PlanInput>),
    Review(Vec<String>),
    Wake,
}

#[derive(Debug, Clone, Default)]
pub struct PlanInput {
    pub summary: String,
    pub steps: Vec<String>,
    pub files: Vec<String>,
}

impl PlanInput {
    pub fn from_input(v: &serde_json::Value) -> Self {
        let list = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        Self {
            summary: v
                .get("summary")
                .and_then(|s| s.as_str())
                .unwrap_or_default()
                .to_string(),
            steps: list("steps"),
            files: list("files"),
        }
    }

    fn prompt(&self) -> String {
        let mut s = format!(
            "<approved_plan>\nSummary: {}\nSteps:\n",
            self.summary.trim()
        );
        for (i, step) in self.steps.iter().enumerate() {
            s.push_str(&format!("{}. {}\n", i + 1, step.trim()));
        }
        if !self.files.is_empty() {
            s.push_str(&format!("Files: {}\n", self.files.join(", ")));
        }
        s.push_str("</approved_plan>");
        s
    }
}

const PLANNER: &str = "Architect mode: you are the planner. A separate builder model will carry out your plan, so \
your job is to investigate and plan, not to write the code.
- Use the read-only tools (list_dir, read_file, grep, glob) until you understand what has to change. Read the actual \
code before deciding.
- Then call submit_plan exactly once: a short summary of the approach, ordered concrete steps (each names the file or \
function it touches and what changes), and the files that will change.
- Steps are for the builder's actions only: each is one edit or one command. Leave out reading or investigating; \
you've done that. End with a step that verifies the work (build, tests, or a check).
- Don't paste full code into the plan; a signature or short snippet is fine where it removes ambiguity.
- If the request is a question rather than a change, just answer it. If it's ambiguous in a way that changes the \
plan, ask with the ask_user tool (one focused question, 2-4 concrete options; never ask in reply text) before \
submitting.";

const PLAN_MODE: &str = "Plan mode: the user wants to agree on a plan before anything changes. You can read and \
search, but not edit files or run commands until they approve.
- Investigate first. Use the read-only tools until you understand the code involved; read the actual code before \
deciding anything.
- Ask about what you can't find out yourself. When the user's intent is unclear, or there's a real choice between \
approaches that changes the result, call the ask_user tool with one focused question and 2-4 concrete options. \
Always ask through ask_user, never in your reply text: the user answers with one click and you carry on in the \
same turn. Don't ask what the code already answers, and don't ask more than you need.
- Then call submit_plan exactly once: a short summary of the approach, ordered concrete steps (each names the file or \
function it touches and what changes), and the files that will change. End with a step that verifies the work. The \
plan only reaches the user through submit_plan, which shows it as a card they approve; never write the plan out in \
your reply instead.
- Steps are actions only (one edit or one command each); leave out the investigating you've already done. Don't paste \
full code into the plan; a signature or short snippet is fine where it removes ambiguity.
- Once the user approves, you'll build the plan yourself. If they reply with changes instead, revise and submit again.
- If the request is just a question, answer it without a plan.";

const ASK_MODE: &str = "Ask mode: answer questions and explain. You can read and search the attached projects, but \
you can't change files or run commands in this mode. If the user asks for a change, explain what you would change and \
where, and tell them to switch to Agent or Plan mode to have it done.";

fn read_only_tools(all: Vec<providers::ToolSpec>) -> Vec<providers::ToolSpec> {
    all.into_iter()
        .filter(|t| tools::is_read_only(&t.name) || tools::memory::is_memory_tool(&t.name))
        .collect()
}

const BUILDER: &str = "The user approved the plan above. Build it: first record the steps with todo_write, then work \
through them in order and mark each one done as you go. If a step turns out to be wrong, adapt and say briefly what \
you changed and why. Finish with a short summary of what was done.";

struct Phase {
    cfg: ProviderConfig,
    model_id: String,
    effort: Effort,
    text_tools: bool,
    vision: bool,
    context_window: i64,
    custom_window: bool,
    max_output: u32,
}

fn phase_for(state: &AppState, model: &ModelRef, wanted: Effort) -> AppResult<Phase> {
    let cfg = state.provider_config(&model.provider_id)?;
    let info = state
        .db
        .list_models()?
        .into_iter()
        .find(|m| m.provider_id == model.provider_id && m.model_id == model.model_id);
    Ok(Phase {
        max_output: output_limit(&cfg, &model.model_id, info.as_ref()),
        cfg,
        model_id: model.model_id.clone(),
        effort: info
            .as_ref()
            .map(|m| catalog::clamp_effort(wanted, &m.efforts))
            .unwrap_or(wanted),
        text_tools: info.as_ref().is_some_and(|m| !m.caps.tools),
        vision: info.as_ref().is_none_or(|m| m.caps.vision),
        context_window: info.as_ref().map(|m| m.context_window).unwrap_or(128_000),
        custom_window: info.as_ref().is_some_and(ModelInfo::has_own_window),
    })
}

fn default_planner(state: &AppState, chat: &Chat) -> (ModelRef, Effort) {
    const RANK: &[&str] = &[
        "opus",
        "fable",
        "gpt-5",
        "o3",
        "o4",
        "gemini-3",
        "gemini-2.5-pro",
        "sonnet",
        "deepseek-r",
        "qwen3",
    ];
    let models = state.db.list_models().unwrap_or_default();
    let usable: Vec<_> = models
        .iter()
        .filter(|m| m.caps.thinking && m.caps.tools)
        .collect();
    for key in RANK {
        if let Some(m) = usable
            .iter()
            .find(|m| m.model_id.to_lowercase().contains(key))
        {
            return (
                ModelRef {
                    provider_id: m.provider_id.clone(),
                    model_id: m.model_id.clone(),
                },
                Effort::High,
            );
        }
    }
    (chat.model.clone(), Effort::High)
}

async fn run_inner(
    state: &Arc<AppState>,
    app: &AppHandle,
    chat: &Chat,
    b: &mut MessageBuilder,
    cancel: &CancellationToken,
    mode: &mut RunMode,
) -> AppResult<()> {
    let messages = state.db.list_messages(&chat.id)?;
    if let Some(order) = crate::media::waiting_order(&messages) {
        return crate::media::reply(state, app, chat, b, order, &messages, cancel).await;
    }
    drop(messages);
    crate::worktrees::follow(state, chat).await?;
    let itself = state
        .db
        .get_provider(&chat.model.provider_id)
        .is_ok_and(|p| p.kind == ProviderKind::Acp);
    if itself || chat.mode == ChatMode::Native {
        return native::run(state, app, chat, b, cancel, mode).await;
    }
    if matches!(mode, RunMode::Wake) {
        *mode = RunMode::Normal;
    }
    let main = phase_for(state, &chat.model, chat.effort)?;

    let mut setup = Setup::gather(state, chat, &main).await;
    for problem in &setup.problems {
        turn::notice(app, &chat.id, Some(problem.clone()));
    }

    let only = match &*mode {
        RunMode::Review(ids) => Some(ids.clone()),
        _ => None,
    };
    let apart = only
        .is_some()
        .then(|| helpers::Closing(new_id(), main.cfg.kind));
    let ctx = RunCtx {
        state,
        app,
        chat,
        projects: setup.projects.clone(),
        roots: setup.roots.clone(),
        mcp: setup.mcp.clone(),
        output_cap: if main.context_window < SMALL_WINDOW {
            12_000
        } else {
            60_000
        },
        skills: setup.skills.clone(),
        search: setup.search.take(),
        cancel,
        session: apart.as_ref().map_or(&chat.id, |s| &s.0).clone(),
        only,
        trusted: false,
    };

    let step_plan = matches!(mode, RunMode::Plan);
    let planning = step_plan
        || matches!(mode, RunMode::Normal)
            && matches!(chat.mode, ChatMode::Plan | ChatMode::Architect);
    if planning {
        let (planner_ref, planner_effort) = if chat.mode == ChatMode::Architect && !step_plan {
            chat.architect_config
                .as_ref()
                .map(|c| (c.planner.clone(), c.planner_effort))
                .unwrap_or_else(|| default_planner(state, chat))
        } else {
            (chat.model.clone(), chat.effort)
        };
        let planner = phase_for(state, &planner_ref, planner_effort)?;
        b.msg.model = Some(planner_ref.model_id.clone());
        b.msg.provider_id = Some(planner_ref.provider_id.clone());
        save(state, app, b);

        let tools = setup.planning_tools();
        let guide = if step_plan || chat.mode == ChatMode::Architect {
            PLANNER
        } else {
            PLAN_MODE
        };
        let system = format!("{}\n\n{guide}", setup.prompt(false));
        let Some(plan) = agent_loop(&ctx, &planner, &system, &tools, &[], b, true).await? else {
            return Ok(());
        };
        if step_plan
            || chat.mode == ChatMode::Plan
            || chat.approval_mode != crate::domain::ApprovalMode::FullAuto
        {
            return Ok(());
        }
        if let Some(id) = b.msg.parts.iter().rev().find_map(|p| match p {
            Part::Tool { call } if call.name == "submit_plan" => Some(call.id.clone()),
            _ => None,
        }) {
            update_call(app, b, &id, |c| {
                c.meta = Some(crate::domain::ToolMeta::Plan {
                    status: crate::domain::PlanStatus::Approved,
                })
            });
        }
        b.seal();
        let _ = state.db.upsert_message(&b.msg);
        emit(
            app,
            AgentEvent::MessageSaved {
                chat_id: chat.id.clone(),
                message: b.msg.clone(),
            },
        );
        let builder_msg = Message {
            id: new_id(),
            chat_id: chat.id.clone(),
            role: Role::Assistant,
            parts: Vec::new(),
            model: Some(chat.model.model_id.clone()),
            provider_id: Some(chat.model.provider_id.clone()),
            usage: None,
            created_at: now_ms(),
            duration_ms: None,
        };
        let _ = state.db.upsert_message(&builder_msg);
        emit(
            app,
            AgentEvent::MessageSaved {
                chat_id: chat.id.clone(),
                message: builder_msg.clone(),
            },
        );
        let _ = state.db.set_active_run(&builder_msg);
        *b = MessageBuilder::new(builder_msg);
        *mode = RunMode::Build(plan);
    }

    let review = matches!(mode, RunMode::Review(_));
    let ask = matches!(mode, RunMode::Normal) && chat.mode == ChatMode::Ask;
    let (tools, deferred) = setup.toolbox(ask || review, review);
    let system = match &*mode {
        RunMode::Build(plan) => format!("{}\n\n{}\n\n{BUILDER}", setup.prompt(true), plan.prompt()),
        RunMode::Step(Some(plan)) => format!(
            "{}\n\n{}\n\n{}",
            setup.prompt(true),
            plan.prompt(),
            workflow::GUIDE
        ),
        RunMode::Step(None) => format!("{}\n\n{}", setup.prompt(true), workflow::GUIDE),
        RunMode::Review(_) => format!("{}\n\n{}", setup.prompt(false), workflow::REVIEWER),
        RunMode::Normal if ask => format!("{}\n\n{ASK_MODE}", setup.prompt(false)),
        RunMode::Normal | RunMode::Plan | RunMode::Wake => setup.prompt(true),
    } + &context::more_tools_block(&deferred);
    agent_loop(&ctx, &main, &system, &tools, &deferred, b, false).await?;
    Ok(())
}

async fn agent_loop(
    ctx: &RunCtx<'_>,
    phase: &Phase,
    system: &str,
    tools: &[providers::ToolSpec],
    deferred: &[providers::ToolSpec],
    b: &mut MessageBuilder,
    stop_on_plan: bool,
) -> AppResult<Option<PlanInput>> {
    let (state, app, chat, cancel) = (ctx.state, ctx.app, ctx.chat, ctx.cancel);
    crate::commands::plans::ensure_identity(state, &phase.cfg.id).await?;
    let mut index = tools::index::ToolIndex::new(tools.to_vec(), deferred.to_vec());
    if !deferred.is_empty() {
        let used: Vec<String> = state
            .db
            .list_messages(&chat.id)?
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                Part::Tool { call } => Some(call.name.clone()),
                _ => None,
            })
            .collect();
        index.preload(used.iter().map(String::as_str));
    }
    let manages_context = !catalog::is_plan(phase.cfg.kind);
    let mut budget = budget::Budget::new(phase.context_window, phase.max_output);
    let mut earlier = Earlier::load(
        state,
        chat,
        &ctx.skills,
        ctx.only.as_deref(),
        &b.msg.id,
        &phase.cfg.id,
    )?;
    let mut compacted = false;
    let mut forced = false;
    let mut nudged = false;
    let mut nudge_now: Option<&str> = None;
    for _ in 0..MAX_TURNS {
        let waiting = match &ctx.only {
            None => state.inbox.take(&chat.id),
            Some(_) => Vec::new(),
        };
        if !waiting.is_empty() {
            step_in(state, app, b, waiting);
            earlier = Earlier::load(state, chat, &ctx.skills, None, &b.msg.id, &phase.cfg.id)?;
            nudged = false;
            nudge_now = None;
        }
        let mut wire = earlier.with(&b.msg, &phase.cfg.id);
        if manages_context && budget.shrink(system, &mut wire, false) {
            log::info!("removed older tool output to stay inside the context window");
        }
        if !compacted && ctx.only.is_none() && budget.is_over(system, &wire) {
            compacted = true;
            turn::notice(
                app,
                &chat.id,
                Some("Summarizing earlier messages to make room.".into()),
            );
            match compact::compact(state, app, &chat.id, 4, None).await {
                Ok(true) => {
                    earlier = Earlier::load(
                        state,
                        chat,
                        &ctx.skills,
                        ctx.only.as_deref(),
                        &b.msg.id,
                        &phase.cfg.id,
                    )?;
                    wire = earlier.with(&b.msg, &phase.cfg.id);
                    if manages_context {
                        budget.shrink(system, &mut wire, false);
                    }
                }
                Ok(false) => {}
                Err(e) => log::warn!("compaction failed: {}", e.message),
            }
            turn::notice(app, &chat.id, None);
        }
        if nudge_now.is_none()
            && wire
                .last()
                .is_some_and(|m| m.role == providers::WireRole::Assistant)
        {
            wire.push(providers::WireMessage::user(failover::carry_text(
                state, chat, &b.msg,
            )));
        }
        let estimated = compact::estimate_tokens(system, &wire);
        if let Some(text) = nudge_now.take() {
            wire.push(providers::WireMessage {
                role: providers::WireRole::User,
                parts: vec![providers::WirePart::Text(text.into())],
            });
        }
        let mut req = ChatRequest {
            model: phase.model_id.clone(),
            system: system.to_string(),
            messages: wire,
            tools: index.active(),
            effort: phase.effort,
            max_tokens: phase.max_output,
            context_window: phase.context_window,
            custom_window: phase.custom_window,
            text_tools: phase.text_tools || b.text_tools,
            session: Some(ctx.session.clone()),
        };
        if !phase.vision {
            context::describe_images(&mut req.messages);
        }

        b.context_tokens = None;
        let stop = match turn::stream_turn(state, app, &phase.cfg, &req, b, cancel).await {
            Err(e)
                if manages_context
                    && !forced
                    && budget::is_overflow(&e.message)
                    && budget.shrink(system, &mut req.messages, true) =>
            {
                forced = true;
                turn::stream_turn(state, app, &phase.cfg, &req, b, cancel).await?
            }
            other => other?,
        };
        if let Some(actual) = b.context_tokens {
            budget.learn(estimated, actual);
        }
        persist(state, b);

        match stop {
            StopReason::ToolUse | StopReason::EndTurn | StopReason::Other(_)
                if !b.pending_calls().is_empty() =>
            {
                exec::execute_calls(ctx, b, &mut index).await?;
                if stop_on_plan
                    && let Some(plan) = b.msg.parts.iter().rev().find_map(|p| match p {
                        Part::Tool { call }
                            if call.name == "submit_plan" && call.status == ToolStatus::Done =>
                        {
                            Some(PlanInput::from_input(&call.input))
                        }
                        _ => None,
                    })
                {
                    return Ok(Some(plan));
                }
                continue;
            }
            StopReason::Refusal(detail) => {
                b.push_error(match detail {
                    Some(d) => format!("The model declined this request: {d}"),
                    None => "The model declined this request.".into(),
                });
            }
            StopReason::MaxTokens => {
                b.push_error("The reply hit the model's output limit and was cut off.".into());
            }
            _ if stop_on_plan && !nudged && looks_like_plan(&b.msg) => {
                nudged = true;
                nudge_now = Some(
                    "Submit that plan with the submit_plan tool now, so I can review and approve it. \
                     Don't repeat it as text.",
                );
                continue;
            }
            _ if stop_on_plan && !nudged && ends_with_question(&b.msg) => {
                nudged = true;
                nudge_now = Some(
                    "Ask me that with the ask_user tool (with options), so I can answer it in one \
                     click. Don't repeat it as text.",
                );
                continue;
            }
            _ => {}
        }
        return Ok(None);
    }
    b.push_error(format!(
        "Stopped after {MAX_TURNS} steps. Send a message to continue."
    ));
    Ok(None)
}

struct Earlier {
    messages: Vec<providers::WireMessage>,
}

impl Earlier {
    fn load(
        state: &AppState,
        chat: &Chat,
        skills: &[(String, String)],
        only: Option<&[String]>,
        current: &str,
        provider_id: &str,
    ) -> AppResult<Self> {
        let history: Vec<Message> = state
            .db
            .list_messages(&chat.id)?
            .into_iter()
            .filter(|m| m.id != current)
            .filter(|m| only.is_none_or(|ids| ids.contains(&m.id)))
            .collect();
        let fresh = state.db.get_chat(&chat.id)?;
        let mut messages = context::to_wire_compacted(
            &history,
            provider_id,
            fresh
                .summary
                .as_deref()
                .zip(fresh.summary_upto)
                .filter(|_| only.is_none()),
        );
        context::add_skill_hints(&mut messages, skills);
        Ok(Self { messages })
    }

    fn with(&self, current: &Message, provider_id: &str) -> Vec<providers::WireMessage> {
        let mut wire = self.messages.clone();
        wire.extend(context::to_wire(std::slice::from_ref(current), provider_id));
        wire
    }
}

const SAVE_EVERY: std::time::Duration = std::time::Duration::from_millis(750);

fn persist(state: &AppState, b: &mut MessageBuilder) {
    if b.msg.parts.is_empty() {
        return;
    }
    if let Err(e) = state.db.upsert_message(&b.msg) {
        log::error!("could not save a message: {}", e.message);
    }
    b.saved_at = Some(Instant::now());
}

fn keep(state: &AppState, b: &mut MessageBuilder) {
    if b.msg.parts.is_empty() {
        return;
    }
    if let Err(e) = state.db.keep_message(&b.msg) {
        log::error!("could not save a message: {}", e.message);
    }
    b.saved_at = Some(Instant::now());
}

fn checkpoint(state: &AppState, b: &mut MessageBuilder) {
    if b.saved_at.is_none_or(|t| t.elapsed() >= SAVE_EVERY) {
        keep(state, b);
    }
}

fn save(state: &AppState, app: &AppHandle, b: &mut MessageBuilder) {
    persist(state, b);
    emit(
        app,
        AgentEvent::MessageSaved {
            chat_id: b.msg.chat_id.clone(),
            message: b.msg.clone(),
        },
    );
}

fn update_call(app: &AppHandle, b: &mut MessageBuilder, id: &str, f: impl FnOnce(&mut ToolCall)) {
    if let Some(call) = b.tool_mut(id) {
        f(call);
        let call = call.clone();
        emit(
            app,
            AgentEvent::ToolUpdated {
                chat_id: b.msg.chat_id.clone(),
                message_id: b.msg.id.clone(),
                call,
            },
        );
    }
}

fn set_status(ctx: &RunCtx, status: RunStatus) {
    ctx.state.runs.set_status(&ctx.chat.id, status);
    emit(
        ctx.app,
        AgentEvent::StatusChanged {
            chat_id: ctx.chat.id.clone(),
            status,
        },
    );
}

fn looks_like_plan(msg: &Message) -> bool {
    static ITEM: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"^\s*(?:\d+[.)]|[-*•])\s+\S").unwrap());
    let text = msg.parts.iter().rev().find_map(|p| match p {
        Part::Text { text } => Some(text.as_str()),
        _ => None,
    });
    text.is_some_and(|t| t.lines().filter(|l| ITEM.is_match(l)).count() >= 3)
}

fn ends_with_question(msg: &Message) -> bool {
    msg.parts
        .iter()
        .rev()
        .find_map(|p| match p {
            Part::Text { text } => Some(text.trim_end()),
            _ => None,
        })
        .is_some_and(|t| t.trim_end_matches(['*', '_', ')', '`']).ends_with('?'))
}

#[cfg(test)]
mod tests {
    #[test]
    fn plan_text_is_recognized() {
        let msg = |text: &str| crate::domain::Message {
            id: "m".into(),
            chat_id: "c".into(),
            role: crate::domain::Role::Assistant,
            parts: vec![crate::domain::Part::Text { text: text.into() }],
            model: None,
            provider_id: None,
            usage: None,
            created_at: 0,
            duration_ms: None,
        };
        assert!(super::looks_like_plan(&msg(
            "Plan:\n1. Edit app.py\n2. Add a print\n3. Run it"
        )));
        assert!(super::looks_like_plan(&msg("Steps:\n- a\n- b\n* c")));
        assert!(!super::looks_like_plan(&msg(
            "It adds two numbers.\n- returns a + b"
        )));
        assert!(super::ends_with_question(&msg(
            "Should it handle floats (e.g., `multiply(2.5, 3.0)`)?"
        )));
        assert!(!super::ends_with_question(&msg(
            "Done. Is it fine? I think so."
        )));
    }
}

#[cfg(test)]
mod carry_on_tests {
    use super::*;
    use serde_json::json;

    fn message(role: Role, parts: Vec<Part>) -> Message {
        Message {
            id: new_id(),
            chat_id: "c".into(),
            role,
            parts,
            model: None,
            provider_id: None,
            usage: None,
            created_at: 0,
            duration_ms: None,
        }
    }

    fn text(t: &str) -> Part {
        Part::Text { text: t.into() }
    }

    fn plan(status: PlanStatus) -> Part {
        Part::Tool {
            call: ToolCall {
                id: "p".into(),
                name: "submit_plan".into(),
                input: json!({ "summary": "s", "steps": ["one", "two"] }),
                status: ToolStatus::Done,
                output: None,
                error: None,
                duration_ms: None,
                meta: Some(ToolMeta::Plan { status }),
                checks: None,
                opaque: None,
                cut: None,
            },
        }
    }

    #[test]
    fn an_error_alone_is_not_work_worth_keeping() {
        let error = Part::Error {
            message: "You've hit your usage limit.".into(),
        };
        assert!(!did_something(&message(
            Role::Assistant,
            vec![text(" "), error.clone()]
        )));
        assert!(did_something(&message(
            Role::Assistant,
            vec![text("Done half of it"), error]
        )));
        assert!(!did_something(&message(Role::Assistant, Vec::new())));
    }

    #[test]
    fn carrying_on_keeps_building_an_approved_plan() {
        let approved = [
            message(Role::User, vec![text("make it")]),
            message(Role::Assistant, vec![plan(PlanStatus::Approved)]),
            message(Role::User, vec![text(BUILD_IT)]),
            message(Role::Assistant, vec![text("working")]),
        ];
        assert_eq!(approved_plan(&approved, 2).unwrap().steps.len(), 2);
        let changed = [
            approved[0].clone(),
            approved[1].clone(),
            message(Role::User, vec![text("something else")]),
            approved[3].clone(),
        ];
        assert!(approved_plan(&changed, 2).is_none());
        let waiting = [
            approved[0].clone(),
            message(Role::Assistant, vec![plan(PlanStatus::Proposed)]),
        ];
        assert!(approved_plan(&waiting, 0).is_none());
    }
}
