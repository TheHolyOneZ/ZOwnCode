use serde::Deserialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::St;
use crate::agent::native::bring::{self, CliChat};
use crate::agent::{self, DEFAULT_TITLE, UserInput};
use crate::domain::{
    ApprovalMode, ArchitectConfig, Chat, ChatMode, Effort, Message, ModelRef, Part, PlanStatus,
    RunStatus, ToolCall, ToolMeta,
};
use crate::error::AppError;
use crate::error::AppResult;
use crate::events::{AgentEvent, emit};
use crate::state::AppState;
use crate::util::{new_id, now_ms};
use crate::worktrees;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NewChat {
    pub model: ModelRef,
    pub effort: Effort,
    pub approval_mode: ApprovalMode,
    #[serde(default)]
    pub mode: ChatMode,
    #[ts(optional)]
    #[serde(default)]
    pub architect_config: Option<ArchitectConfig>,
    #[serde(default)]
    pub project_ids: Vec<String>,
    #[ts(optional)]
    #[serde(default)]
    pub own_copy: Option<String>,
    #[ts(optional)]
    #[serde(default)]
    pub media: Option<bool>,
}

impl NewChat {
    fn into_chat(self) -> Chat {
        Chat {
            id: new_id(),
            title: DEFAULT_TITLE.to_string(),
            project_ids: self.project_ids,
            model: self.model,
            effort: self.effort,
            approval_mode: self.approval_mode,
            mode: self.mode,
            architect_config: self.architect_config,
            pinned: false,
            media: self.media.unwrap_or(false),
            updated_at: now_ms(),
            status: RunStatus::Idle,
            summary: None,
            summary_upto: None,
        }
    }
}

#[tauri::command]
pub async fn create_chat(state: St<'_>, input: NewChat) -> AppResult<Chat> {
    make_chat(&state, input).await
}

pub async fn make_chat(state: &AppState, input: NewChat) -> AppResult<Chat> {
    let own_copy = input.own_copy.clone();
    let chat = input.into_chat();
    state.db.insert_chat(&chat)?;
    if let Some(hint) = own_copy
        && let Err(e) = worktrees::start(state, &chat, &hint).await
    {
        state.db.delete_chat(&chat.id)?;
        return Err(e);
    }
    for pid in &chat.project_ids {
        let _ = state.db.touch_project(pid);
    }
    Ok(chat)
}

#[tauri::command(async)]
pub fn list_cli_chats(state: St<'_>) -> Vec<CliChat> {
    bring::list(&state)
}

#[tauri::command(async)]
pub fn bring_cli_chat(
    state: St<'_>,
    path: String,
    effort: Effort,
    approval_mode: ApprovalMode,
    fallback: Option<ModelRef>,
) -> AppResult<Chat> {
    let want = bring::Wanted {
        path,
        effort,
        approval_mode,
        fallback,
    };
    bring::bring(&state, want, |folder| {
        super::projects::project_at(&state, folder).ok()
    })
}

#[tauri::command(async)]
pub fn update_chat(state: St<'_>, chat: Chat) -> AppResult<Chat> {
    state.db.update_chat(&chat)?;
    let mut c = state.db.get_chat(&chat.id)?;
    c.status = state.runs.status(&c.id);
    Ok(c)
}

#[tauri::command]
pub async fn delete_chat(app: AppHandle, state: St<'_>, id: String) -> AppResult<Vec<String>> {
    state.runs.cancel(&id);
    state.terminals.close_chat(&app, &id);
    crate::providers::claude_code::forget(&id);
    crate::providers::codex::end_run(&id);
    crate::agent::native::forget(&state, &id);
    state.agents.forget_chat(&id);
    let _ = state.db.delete_setting(&crate::acp::chat_key(&id));
    let _ = state
        .db
        .delete_setting(&crate::db::kits::chat_tools_key(&id));
    let copies = state.db.chat_worktrees(&id)?;
    let kept = super::worktrees::let_go(state.inner(), &app, copies).await;
    let made = crate::media::made_in(&state, &id);
    state.db.delete_chat(&id)?;
    crate::media::drop_unused(&state, made);
    Ok(kept)
}

#[tauri::command]
pub async fn delete_chats(
    app: AppHandle,
    state: St<'_>,
    ids: Vec<String>,
) -> AppResult<Vec<String>> {
    let mut kept = Vec::new();
    for id in ids {
        kept.extend(delete_chat(app.clone(), state.clone(), id).await?);
    }
    Ok(kept)
}

#[tauri::command(async)]
pub fn archive_chats(app: AppHandle, state: St<'_>, ids: Vec<String>) -> AppResult<()> {
    for id in &ids {
        state.runs.cancel(id);
        agent::native::let_go(id);
        state.terminals.close_chat(&app, id);
        state.db.archive_chat(id)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn unarchive_chats(state: St<'_>, ids: Vec<String>) -> AppResult<()> {
    for id in &ids {
        state.db.unarchive_chat(id)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn empty_chat_ids(state: St<'_>) -> AppResult<Vec<String>> {
    state.db.empty_chat_ids()
}

#[tauri::command(async)]
pub fn archive_chat(state: St<'_>, id: String) -> AppResult<()> {
    state.db.archive_chat(&id)
}

#[tauri::command(async)]
pub fn get_messages(state: St<'_>, chat_id: String) -> AppResult<Vec<Message>> {
    let mut messages = state.db.list_messages(&chat_id)?;
    if state.runs.status(&chat_id) == RunStatus::Idle {
        messages.iter_mut().for_each(crate::db::runs::settle);
    }
    messages.iter_mut().for_each(crate::light::message);
    Ok(messages)
}

#[tauri::command]
pub fn catch_up(state: St<'_>, chat_id: String) {
    state.runs.catch_up(&chat_id);
}

#[tauri::command(async)]
pub fn whole_call(state: St<'_>, message_id: String, call_id: String) -> AppResult<ToolCall> {
    state
        .db
        .message(&message_id)?
        .parts
        .into_iter()
        .find_map(|p| match p {
            Part::Tool { call } if call.id == call_id => Some(call),
            _ => None,
        })
        .ok_or_else(|| AppError::not_found("That step is no longer in this chat."))
}

#[tauri::command(async)]
pub fn message_picture(state: St<'_>, message_id: String, index: usize) -> AppResult<String> {
    match state.db.message(&message_id)?.parts.into_iter().nth(index) {
        Some(Part::Image {
            media_type, data, ..
        }) => Ok(format!("data:{media_type};base64,{data}")),
        _ => Err(AppError::not_found("That image is no longer in this chat.")),
    }
}

#[tauri::command(async)]
pub fn send_message(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    input: UserInput,
) -> AppResult<()> {
    agent::send_message(
        state.inner().clone(),
        app,
        &chat_id,
        input,
        agent::RunMode::Normal,
    )
}

#[tauri::command]
pub async fn compact_chat(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    focus: Option<String>,
) -> AppResult<bool> {
    if state.runs.status(&chat_id) != RunStatus::Idle {
        return Err(AppError::invalid(
            "Wait for this chat to finish before compacting it.",
        ));
    }
    agent::compact::compact(state.inner(), &app, &chat_id, 2, focus.as_deref()).await
}

#[tauri::command]
pub async fn context_report(
    state: St<'_>,
    chat_id: Option<String>,
    draft: Option<NewChat>,
) -> AppResult<agent::report::ContextReport> {
    let chat = match (chat_id, draft) {
        (Some(id), _) => state.db.get_chat(&id)?,
        (None, Some(draft)) => draft.into_chat(),
        _ => return Err(AppError::invalid("There is no chat to look at.")),
    };
    agent::report::report(state.inner(), &chat).await
}

#[tauri::command(async)]
pub fn export_chat(state: St<'_>, chat_id: String, path: String) -> AppResult<()> {
    let chat = state.db.get_chat(&chat_id)?;
    let messages = state.db.list_messages(&chat_id)?;
    std::fs::write(&path, chat_markdown(&chat, &messages))?;
    Ok(())
}

pub fn chat_markdown(chat: &Chat, messages: &[Message]) -> String {
    let mut out = format!("# {}\n\n", chat.title);
    for m in messages {
        let who = if m.role == crate::domain::Role::User {
            "You"
        } else {
            "ZOwnCode"
        };
        out.push_str(&format!("## {who}\n\n"));
        for p in &m.parts {
            match p {
                Part::Text { text } => out.push_str(&format!("{}\n\n", text.trim())),
                Part::File { path, .. } => out.push_str(&format!("_Attached `{path}`_\n\n")),
                Part::Step { title, .. } => out.push_str(&format!("_Workflow step: {title}_\n\n")),
                Part::Media { kind, file, .. } => {
                    out.push_str(&format!("_Made a {}: `{file}`_\n\n", kind.word()))
                }
                Part::Tool { call } => {
                    if call.name == "submit_plan" {
                        let plan = agent::PlanInput::from_input(&call.input);
                        out.push_str(&format!("**Plan:** {}\n\n", plan.summary));
                        for (i, s) in plan.steps.iter().enumerate() {
                            out.push_str(&format!("{}. {s}\n", i + 1));
                        }
                        out.push('\n');
                    } else {
                        let what = ["path", "command", "pattern", "query", "name"]
                            .iter()
                            .find_map(|k| call.input.get(*k).and_then(|v| v.as_str()))
                            .unwrap_or("");
                        out.push_str(&format!("> `{}` {what}\n\n", call.name));
                    }
                }
                Part::Switch { from, to, .. } => {
                    out.push_str(&format!("> {to} went on from {from}.\n\n"));
                }
                Part::Error { message } => out.push_str(&format!("> Error: {message}\n\n")),
                _ => {}
            }
        }
    }
    out
}

#[tauri::command(async)]
pub fn regenerate(app: AppHandle, state: St<'_>, chat_id: String) -> AppResult<()> {
    let last = state
        .db
        .list_messages(&chat_id)?
        .into_iter()
        .rev()
        .find(|m| m.role == crate::domain::Role::User)
        .ok_or_else(|| AppError::not_found("There's nothing to regenerate yet."))?;
    agent::resend(state.inner().clone(), app, &chat_id, &last.id, None)
}

#[tauri::command(async)]
pub fn edit_message(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    message_id: String,
    text: String,
) -> AppResult<()> {
    agent::resend(
        state.inner().clone(),
        app,
        &chat_id,
        &message_id,
        Some(text),
    )
}

#[tauri::command]
pub async fn fork_chat(state: St<'_>, chat_id: String, message_id: String) -> AppResult<Chat> {
    let source = state.db.get_chat(&chat_id)?;
    let messages = state.db.list_messages(&chat_id)?;
    let cut = messages
        .iter()
        .find(|m| m.id == message_id)
        .map(|m| m.created_at)
        .ok_or_else(|| AppError::not_found("That message is no longer in this chat."))?;
    let now = now_ms();
    let chat = Chat {
        id: new_id(),
        title: format!("{} (fork)", source.title)
            .chars()
            .take(80)
            .collect(),
        updated_at: now,
        pinned: false,
        status: RunStatus::Idle,
        ..source
    };
    state.db.insert_chat(&chat)?;
    for m in messages.into_iter().filter(|m| m.created_at <= cut) {
        state.db.upsert_message(&Message {
            id: new_id(),
            chat_id: chat.id.clone(),
            ..m
        })?;
    }
    if let Err(e) = worktrees::fork(&state, &chat_id, &chat).await {
        let copies = state.db.chat_worktrees(&chat.id)?;
        worktrees::release_all(&state, copies).await;
        state.db.delete_chat(&chat.id)?;
        return Err(e);
    }
    Ok(chat)
}

#[tauri::command(async)]
pub fn execute_plan(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    message_id: String,
    call_id: String,
    steps: Vec<String>,
) -> AppResult<()> {
    let mut messages = state.db.list_messages(&chat_id)?;
    let msg = messages
        .iter_mut()
        .find(|m| m.id == message_id)
        .ok_or_else(|| AppError::not_found("That plan is no longer in this chat."))?;
    let call = msg
        .parts
        .iter_mut()
        .find_map(|p| match p {
            Part::Tool { call } if call.id == call_id && call.name == "submit_plan" => Some(call),
            _ => None,
        })
        .ok_or_else(|| AppError::not_found("That plan is no longer in this chat."))?;
    let steps: Vec<String> = steps
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if !steps.is_empty() {
        call.input["steps"] = serde_json::json!(steps);
    }
    call.meta = Some(ToolMeta::Plan {
        status: PlanStatus::Approved,
    });
    let plan = agent::PlanInput::from_input(&call.input);
    if plan.steps.is_empty() {
        return Err(AppError::invalid("The plan has no steps left to build."));
    }
    let saved = msg.clone();
    state.db.upsert_message(&saved)?;
    emit(
        &app,
        AgentEvent::MessageSaved {
            chat_id: chat_id.clone(),
            message: saved,
        },
    );
    if agent::workflow::waits_for_plan(&state, &chat_id) {
        return agent::workflow::go_on(
            state.inner().clone(),
            app,
            &chat_id,
            agent::workflow::GoOn::Continue,
            None,
        );
    }
    let mut chat = state.db.get_chat(&chat_id)?;
    if chat.mode == ChatMode::Plan {
        chat.mode = ChatMode::Agent;
        state.db.update_chat(&chat)?;
        chat.status = state.runs.status(&chat.id);
        emit(&app, AgentEvent::ChatUpdated { chat });
    }
    agent::send_message(
        state.inner().clone(),
        app,
        &chat_id,
        UserInput {
            text: agent::BUILD_IT.into(),
            images: Vec::new(),
            files: None,
            create: None,
            base: None,
            literal: None,
        },
        agent::RunMode::Build(plan),
    )
}

#[tauri::command]
pub fn cancel_run(state: St<'_>, chat_id: String) -> bool {
    state.runs.cancel(&chat_id)
}

#[tauri::command(async)]
pub fn carry_on(app: AppHandle, state: St<'_>, chat_id: String) -> AppResult<()> {
    agent::carry_on(state.inner().clone(), app, &chat_id)
}

#[tauri::command(async)]
pub fn steer(state: St<'_>, chat_id: String, id: String, input: UserInput) -> AppResult<bool> {
    agent::steer(&state, &chat_id, id, input)
}

#[tauri::command]
pub fn call_back(state: St<'_>, chat_id: String, id: String) {
    state.inbox.call_back(&chat_id, &id);
}

#[tauri::command(async)]
pub fn watched_chats(state: St<'_>) -> AppResult<std::collections::HashMap<String, Vec<String>>> {
    Ok(state
        .db
        .list_chats()?
        .into_iter()
        .map(|c| (agent::watching(&state, &c.id), c.id))
        .filter(|(tasks, _)| !tasks.is_empty())
        .map(|(tasks, id)| (id, tasks))
        .collect())
}

#[tauri::command]
pub fn stop_watching(app: AppHandle, state: St<'_>, chat_id: String) {
    agent::stop_watching(&state, &app, &chat_id);
}
