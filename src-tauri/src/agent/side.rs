use crate::domain::{Effort, ProviderKind};
use crate::providers::{ChatRequest, ProviderConfig, WireMessage, WirePart, WireRole, catalog};
use crate::state::AppState;

const THINKING_ROOM: u32 = 4_000;

pub fn request(
    state: &AppState,
    cfg: &ProviderConfig,
    chat_model: &str,
    system: &str,
    input: String,
    reply: u32,
) -> ChatRequest {
    let models = state.db.list_models().unwrap_or_default();
    let own = |id: &str| {
        models
            .iter()
            .find(|m| m.provider_id == cfg.id && m.model_id == id)
    };
    let needed = (input.len() / 3) as i64 + i64::from(reply + THINKING_ROOM);
    let light = match cfg.kind {
        ProviderKind::Anthropic | ProviderKind::ClaudeCode => models
            .iter()
            .filter(|m| m.provider_id == cfg.id && m.model_id.contains("haiku"))
            .find(|m| m.context_window > needed),
        _ => None,
    };
    let info = light.or_else(|| own(chat_model));
    let effort = info
        .map(|m| catalog::clamp_effort(Effort::Off, &m.efforts))
        .unwrap_or(Effort::Off);
    let room = if effort == Effort::Off {
        0
    } else {
        THINKING_ROOM
    };
    let limit = info.and_then(|m| m.max_output).unwrap_or(i64::MAX);
    ChatRequest {
        model: info.map_or_else(|| chat_model.to_string(), |m| m.model_id.clone()),
        system: system.to_string(),
        messages: vec![WireMessage {
            role: WireRole::User,
            parts: vec![WirePart::Text(input)],
        }],
        tools: Vec::new(),
        effort,
        max_tokens: i64::from(reply + room).min(limit) as u32,
        context_window: info.map_or(32_768, |m| m.context_window),
        custom_window: false,
        text_tools: false,
        session: None,
    }
}
