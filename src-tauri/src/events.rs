use serde::Serialize;
use tauri::{AppHandle, Emitter};
use ts_rs::TS;

use crate::acp::AgentInfo;
use crate::domain::{Chat, Message, PlanUsage, RunStatus, ToolCall, Usage};
use crate::workflows::WorkflowRun;

pub const AGENT_EVENT: &str = "agent://event";

#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum AgentEvent {
    RunStarted {
        chat_id: String,
        user_message: Message,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        assistant_message: Option<Message>,
    },
    RunContinued {
        chat_id: String,
        user_messages: Vec<Message>,
        assistant_message: Message,
        taken: Vec<String>,
    },
    Watching {
        chat_id: String,
        tasks: Vec<String>,
    },
    TextDelta {
        chat_id: String,
        message_id: String,
        text: String,
    },
    ThinkingDelta {
        chat_id: String,
        message_id: String,
        text: String,
    },
    ThinkingDone {
        chat_id: String,
        message_id: String,
        duration_ms: u64,
    },
    ToolStarted {
        chat_id: String,
        message_id: String,
        call: ToolCall,
    },
    ToolInputDelta {
        chat_id: String,
        message_id: String,
        call_id: String,
        json: String,
    },
    ToolUpdated {
        chat_id: String,
        message_id: String,
        call: ToolCall,
    },
    ToolOutputDelta {
        chat_id: String,
        message_id: String,
        call_id: String,
        text: String,
    },
    MessageSaved {
        chat_id: String,
        message: Message,
    },
    Usage {
        chat_id: String,
        usage: Usage,
        context_tokens: u64,
    },
    RunFinished {
        chat_id: String,
        status: RunStatus,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        later: Option<i64>,
    },
    ChatUpdated {
        chat: Chat,
    },
    StatusChanged {
        chat_id: String,
        status: RunStatus,
    },
    Notice {
        chat_id: String,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    MediaProgress {
        chat_id: String,
        text: String,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        share: Option<f64>,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        preview: Option<String>,
    },
    FilesChanged {
        chat_id: String,
    },
    WorkflowChanged {
        chat_id: String,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        run: Option<WorkflowRun>,
    },
    MemoriesChanged {},
    ModelsChanged {},
    AgentChanged {
        agent: AgentInfo,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        chat_id: Option<String>,
        chosen: std::collections::BTreeMap<String, String>,
    },
    AgentProgress {
        id: String,
        text: String,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        percent: Option<u8>,
    },
    PlanUsage {
        provider_id: String,
        usage: PlanUsage,
    },
}

pub fn emit(app: &AppHandle, ev: AgentEvent) {
    crate::desktop::watch(app, &ev);
    if let Err(e) = app.emit(AGENT_EVENT, ev) {
        log::warn!("failed to emit agent event: {e}");
    }
}
