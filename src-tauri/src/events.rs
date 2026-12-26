use std::sync::{LazyLock, Mutex, Once, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use ts_rs::TS;

use crate::acp::AgentInfo;
use crate::domain::{Chat, Message, PlanUsage, RunStatus, ToolCall, Usage};
use crate::workflows::WorkflowRun;

pub const AGENT_EVENTS: &str = "agent://events";

const PAUSE: Duration = Duration::from_millis(33);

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

impl AgentEvent {
    fn light(mut self) -> Self {
        match &mut self {
            Self::MessageSaved { message, .. } => crate::light::message(message),
            Self::RunStarted { user_message, .. } => crate::light::message(user_message),
            Self::RunContinued { user_messages, .. } => {
                user_messages.iter_mut().for_each(crate::light::message);
            }
            Self::ToolUpdated { call, .. } => crate::light::call(call),
            _ => {}
        }
        self
    }

    fn absorb(&mut self, next: &Self) -> bool {
        match (self, next) {
            (
                Self::TextDelta {
                    message_id, text, ..
                },
                Self::TextDelta {
                    message_id: id,
                    text: more,
                    ..
                },
            )
            | (
                Self::ThinkingDelta {
                    message_id, text, ..
                },
                Self::ThinkingDelta {
                    message_id: id,
                    text: more,
                    ..
                },
            )
            | (
                Self::ToolInputDelta {
                    call_id: message_id,
                    json: text,
                    ..
                },
                Self::ToolInputDelta {
                    call_id: id,
                    json: more,
                    ..
                },
            )
            | (
                Self::ToolOutputDelta {
                    call_id: message_id,
                    text,
                    ..
                },
                Self::ToolOutputDelta {
                    call_id: id,
                    text: more,
                    ..
                },
            ) if message_id == id => {
                text.push_str(more);
                true
            }
            (
                Self::ToolUpdated {
                    message_id, call, ..
                },
                Self::ToolUpdated {
                    message_id: id,
                    call: newer,
                    ..
                },
            ) if message_id == id && call.id == newer.id && newer.output.is_some() => {
                *call = newer.clone();
                true
            }
            (Self::MessageSaved { message, .. }, Self::MessageSaved { message: newer, .. })
                if message.id == newer.id =>
            {
                *message = newer.clone();
                true
            }
            _ => false,
        }
    }
}

#[derive(Default)]
struct Outbox {
    waiting: Mutex<Vec<AgentEvent>>,
    more: Notify,
}

static OUTBOX: LazyLock<Outbox> = LazyLock::new(Outbox::default);

fn add(list: &mut Vec<AgentEvent>, ev: AgentEvent) {
    if !list.last_mut().is_some_and(|last| last.absorb(&ev)) {
        list.push(ev);
    }
}

pub fn emit(app: &AppHandle, ev: AgentEvent) {
    static START: Once = Once::new();
    crate::desktop::watch(app, &ev);
    let ev = ev.light();
    add(
        &mut OUTBOX
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        ev,
    );
    OUTBOX.more.notify_one();
    START.call_once(|| {
        tauri::async_runtime::spawn(deliver(app.clone()));
    });
}

async fn deliver(app: AppHandle) {
    loop {
        OUTBOX.more.notified().await;
        let list = std::mem::take(
            &mut *OUTBOX
                .waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        if list.is_empty() {
            continue;
        }
        if let Err(e) = app.emit(AGENT_EVENTS, list) {
            log::warn!("failed to emit agent events: {e}");
        }
        tokio::time::sleep(PAUSE).await;
    }
}
