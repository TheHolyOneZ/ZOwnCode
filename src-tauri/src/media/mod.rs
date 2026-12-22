pub mod chatgpt;
pub mod cloud;
pub mod follow;
pub mod recipes;
pub mod studio;
pub mod tool;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::agent::builder::MessageBuilder;
use crate::domain::{
    Chat, MediaBase, MediaKind, MediaRequest, MediaShape, Message, Part, ProviderKind, Role,
};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::local::download::stopped;
use crate::state::AppState;

pub const STUDIO_ID: &str = "studio";
const FOLDER: &str = "creations";
const CHOICE: &str = "media.choice";

pub struct Start {
    pub media_type: String,
    pub bytes: Vec<u8>,
}

pub struct Order {
    pub request: MediaRequest,
    pub prompt: String,
    pub start: Option<Start>,
    pub base: MediaBase,
    pub literal: Option<String>,
    pub previous: Option<String>,
}

pub struct Made {
    pub bytes: Vec<u8>,
    pub media_type: String,
    pub remote: Option<String>,
}

#[derive(Clone, Default)]
pub struct Progress {
    pub text: String,
    pub share: Option<f64>,
    pub preview: Option<String>,
}

impl Progress {
    pub fn said(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

pub type Tell<'a> = &'a (dyn Fn(Progress) + Send + Sync);

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaModel {
    pub provider_id: String,
    pub model_id: String,
    pub name: String,
    pub kind: MediaKind,
    pub source: String,
    pub local: bool,
    pub edits: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<[u32; 2]>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct MediaChoice {
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<MediaRequest>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<MediaRequest>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit: Option<MediaRequest>,
}

impl MediaChoice {
    fn slot(&mut self, kind: MediaKind, edits: bool) -> &mut Option<MediaRequest> {
        match kind {
            MediaKind::Image if edits => &mut self.edit,
            MediaKind::Image => &mut self.image,
            MediaKind::Video => &mut self.video,
        }
    }
}

pub fn plan_key(provider_id: &str) -> String {
    format!("plan.name.{provider_id}")
}

pub fn models(state: &AppState) -> Vec<MediaModel> {
    let mut out: Vec<MediaModel> = studio::list(&state.db)
        .into_iter()
        .filter(|m| m.check().is_ok())
        .filter_map(|m| {
            let recipe = recipes::find(&m.id)?;
            Some(MediaModel {
                provider_id: STUDIO_ID.into(),
                model_id: m.id,
                name: m.label,
                kind: m.kind,
                source: "This computer".into(),
                local: true,
                edits: recipe.edits,
                price: None,
                seconds: (m.kind == MediaKind::Video).then_some([1, 5]),
            })
        })
        .collect();
    for p in state.db.list_providers().unwrap_or_default() {
        if !p.enabled {
            continue;
        }
        let known = match p.kind {
            ProviderKind::Gemini => cloud::GEMINI,
            ProviderKind::Openai => cloud::OPENAI,
            ProviderKind::Codex => {
                let plan: Option<String> = state.db.get_setting(&plan_key(&p.id)).ok().flatten();
                if plan.is_some_and(|p| !p.eq_ignore_ascii_case("free")) {
                    out.push(MediaModel {
                        provider_id: p.id,
                        model_id: "chatgpt".into(),
                        name: "ChatGPT images".into(),
                        kind: MediaKind::Image,
                        source: p.name,
                        local: false,
                        edits: true,
                        price: None,
                        seconds: None,
                    });
                }
                continue;
            }
            _ => continue,
        };
        if state.secrets.get(&p.id).is_none_or(|k| k.is_empty()) {
            continue;
        }
        out.extend(known.iter().map(|m| MediaModel {
            provider_id: p.id.clone(),
            model_id: m.id.into(),
            name: m.name.into(),
            kind: m.kind,
            source: p.name.clone(),
            local: false,
            edits: true,
            price: m.price,
            seconds: (m.kind == MediaKind::Video).then_some(cloud::SECONDS),
        }));
    }
    out
}

pub fn choice(state: &AppState) -> MediaChoice {
    state
        .db
        .get_setting(CHOICE)
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn remember(state: &AppState, request: &MediaRequest, edits: bool) {
    let mut c = choice(state);
    *c.slot(request.kind, edits) = Some(request.clone());
    let _ = state.db.set_setting(CHOICE, &c);
}

pub fn usual(state: &AppState, kind: MediaKind, edits: bool) -> Option<MediaModel> {
    chosen(models(state), choice(state), kind, edits)
}

fn chosen(
    models: Vec<MediaModel>,
    mut c: MediaChoice,
    kind: MediaKind,
    edits: bool,
) -> Option<MediaModel> {
    let ready: Vec<MediaModel> = models
        .into_iter()
        .filter(|m| m.kind == kind && (m.edits || !edits))
        .collect();
    let liked = [c.slot(kind, edits).take(), c.slot(kind, false).take()];
    liked
        .iter()
        .flatten()
        .find_map(|l| {
            ready
                .iter()
                .find(|m| l.provider_id == m.provider_id && l.model_id == m.model_id)
        })
        .or(ready.first())
        .cloned()
}

pub fn extension(media_type: &str) -> &'static str {
    match media_type {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        _ => "png",
    }
}

pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [0x1a, 0x45, 0xdf, 0xa3, ..] => Some("video/webm"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some("video/mp4"),
        _ => None,
    }
}

pub async fn make(
    state: &Arc<AppState>,
    order: &Order,
    cancel: &CancellationToken,
    tell: Tell<'_>,
) -> AppResult<Made> {
    if order.prompt.trim().is_empty() {
        return Err(AppError::invalid(format!(
            "Describe the {} you want.",
            order.request.kind.word()
        )));
    }
    if order.request.provider_id == STUDIO_ID {
        return studio::make(state, order, cancel, tell).await;
    }
    let cfg = state.provider_config(&order.request.provider_id)?;
    tell(Progress::said(match order.request.kind {
        MediaKind::Image => "Making the image",
        MediaKind::Video => "Making the video. This can take a few minutes",
    }));
    let work = async {
        match cfg.kind {
            ProviderKind::Gemini => cloud::gemini(&state.http, &cfg, order).await,
            ProviderKind::Openai => cloud::openai(&state.http, &cfg, order).await,
            ProviderKind::Codex => {
                let desk = state
                    .data_dir
                    .join("engines")
                    .join(format!("work-{}", uuid::Uuid::new_v4().simple()));
                std::fs::create_dir_all(&desk)?;
                let done = chatgpt::make(&cfg, order, &desk).await;
                let _ = std::fs::remove_dir_all(&desk);
                done
            }
            _ => Err(AppError::invalid("This model can't make images or videos.")),
        }
    };
    tokio::select! {
        done = work => done,
        () = cancel.cancelled() => Err(stopped()),
    }
}

pub fn folder(state: &AppState) -> PathBuf {
    state.data_dir.join(FOLDER)
}

fn file_stem(prompt: &str) -> String {
    let mut out = String::new();
    for word in prompt
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
    {
        if out.chars().count() + word.chars().count() > 40 {
            break;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&word.to_lowercase());
    }
    if out.is_empty() {
        out.push_str("untitled");
    }
    out
}

pub fn keep(state: &AppState, made: &Made, prompt: &str) -> AppResult<String> {
    let dir = folder(state);
    std::fs::create_dir_all(&dir)?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let name = format!(
        "{}-{}.{}",
        file_stem(prompt),
        &id[..8],
        extension(&made.media_type)
    );
    crate::util::write_atomic(&dir.join(&name), &made.bytes)?;
    Ok(name)
}

pub fn path_of(state: &AppState, file: &str) -> AppResult<PathBuf> {
    let plain = !file.is_empty()
        && !file.starts_with('.')
        && Path::new(file).components().count() == 1
        && !file.contains(['/', '\\', ':']);
    let path = folder(state).join(file);
    if !plain || !path.is_file() {
        return Err(AppError::not_found("This file isn't there anymore."));
    }
    Ok(path)
}

fn files_in(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .flat_map(|m| &m.parts)
        .filter_map(|p| match p {
            Part::Media { file, .. } => Some(file.clone()),
            Part::Tool { call } => match &call.meta {
                Some(crate::domain::ToolMeta::Picture { file, .. }) => file.clone(),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

pub fn made_in(state: &AppState, chat_id: &str) -> Vec<String> {
    files_in(&state.db.list_messages(chat_id).unwrap_or_default())
}

pub fn drop_unused(state: &AppState, files: Vec<String>) {
    for f in files {
        if state.db.mentions_file(&f).unwrap_or(true) {
            continue;
        }
        if let Ok(path) = path_of(state, &f) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn order_in(message: &Message) -> Option<Order> {
    let (request, base, literal) = message.parts.iter().find_map(|p| match p {
        Part::Create {
            request,
            base,
            literal,
        } => Some((request.clone(), base.clone(), literal.clone())),
        _ => None,
    })?;
    let prompt = message
        .parts
        .iter()
        .filter_map(|p| match p {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let start = message.parts.iter().find_map(|p| match p {
        Part::Image {
            media_type, data, ..
        } => Some(Start {
            media_type: media_type.clone(),
            bytes: base64::engine::general_purpose::STANDARD
                .decode(data)
                .ok()?,
        }),
        _ => None,
    });
    Some(Order {
        request,
        prompt,
        start,
        base,
        literal,
        previous: None,
    })
}

pub fn waiting_order(messages: &[Message]) -> Option<Order> {
    order_in(messages.iter().rfind(|m| m.role == Role::User)?)
}

pub fn is_order(message: &Message) -> bool {
    message
        .parts
        .iter()
        .any(|p| matches!(p, Part::Create { .. }))
}

pub fn check(
    state: &AppState,
    request: &MediaRequest,
    text: &str,
    pictures: usize,
) -> AppResult<()> {
    let word = request.kind.word();
    if text.trim().is_empty() {
        return Err(AppError::invalid(format!("Describe the {word} you want.")));
    }
    let model = models(state)
        .into_iter()
        .find(|m| {
            m.kind == request.kind
                && m.provider_id == request.provider_id
                && m.model_id == request.model_id
        })
        .ok_or_else(|| AppError::invalid("This model isn't ready anymore. Choose another one."))?;
    if pictures > 1 {
        return Err(AppError::invalid("Only one image can be used at a time."));
    }
    if pictures == 1 && !model.edits {
        return Err(AppError::invalid(format!(
            "{} can't work from an image. Choose another model, or remove the image.",
            model.name
        )));
    }
    Ok(())
}

pub fn teller(app: &AppHandle, chat_id: &str) -> impl Fn(Progress) + Send + Sync + use<> {
    let (app, chat_id) = (app.clone(), chat_id.to_string());
    move |p: Progress| {
        emit(
            &app,
            AgentEvent::MediaProgress {
                chat_id: chat_id.clone(),
                text: p.text,
                share: p.share,
                preview: p.preview,
            },
        );
    }
}

pub async fn reply(
    state: &Arc<AppState>,
    app: &AppHandle,
    chat: &Chat,
    b: &mut MessageBuilder,
    order: Order,
    messages: &[Message],
    cancel: &CancellationToken,
) -> AppResult<()> {
    b.msg.model = Some(order.request.model_id.clone());
    b.msg.provider_id = Some(order.request.provider_id.clone());
    remember(state, &order.request, order.start.is_some());
    let tell = teller(app, &chat.id);
    let order = if chat.media {
        order
    } else {
        Order {
            base: MediaBase::Fresh,
            ..order
        }
    };
    let mut order = order;
    let mut remote = true;
    let (ready, made) = loop {
        let next = follow::next(state, order, messages, remote, cancel, &tell).await?;
        let follow::Next::Make(ready) = next else {
            b.msg.parts.push(Part::Text {
                text: "Nothing to change, so I didn't make a new one. Say what should be different, or describe \
                       something new."
                    .into(),
            });
            return Ok(());
        };
        match make(state, &ready.order, cancel, &tell).await {
            Err(e) if ready.order.previous.is_some() && cloud::forgotten(&e) => {
                order = waiting_order(messages).ok_or(e)?;
                remote = false;
            }
            made => break (ready, made?),
        }
    };
    let order = ready.order;
    let file = keep(state, &made, &order.prompt)?;
    b.msg.parts.push(Part::Media {
        kind: order.request.kind,
        file,
        shape: order.request.shape,
        prompt: order.prompt,
        from: ready.from,
        how: ready.how,
        helper: ready.helper,
        remote: made.remote,
    });
    Ok(())
}

pub fn note(kind: MediaKind, file: &str, prompt: &str) -> String {
    let word = kind.a_word();
    format!(
        "<made_in_app>Before this, the user had ZOwnCode make {word} without you. They asked for: \"{}\". It is shown \
         in the chat as {file}. You can't see it unless the user attaches it.</made_in_app>",
        prompt.chars().take(300).collect::<String>()
    )
}

pub fn shape_named(name: Option<&str>) -> MediaShape {
    match name {
        Some("wide") => MediaShape::Wide,
        Some("tall") => MediaShape::Tall,
        _ => MediaShape::Square,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_a_picture_keeps_the_usual_model() {
        let model = |id: &str, edits: bool| MediaModel {
            provider_id: "p".into(),
            model_id: id.into(),
            name: id.into(),
            kind: MediaKind::Image,
            source: String::new(),
            local: !edits,
            edits,
            price: None,
            seconds: None,
        };
        let models = || {
            vec![
                model("paid", true),
                model("free", false),
                model("other", true),
            ]
        };
        let order = |id: &str| MediaRequest {
            kind: MediaKind::Image,
            provider_id: "p".into(),
            model_id: id.into(),
            shape: MediaShape::Square,
            seconds: None,
        };
        let mut c = MediaChoice::default();
        *c.slot(MediaKind::Image, false) = Some(order("free"));
        *c.slot(MediaKind::Image, true) = Some(order("other"));
        let pick = |c: &MediaChoice, edits| {
            chosen(models(), c.clone(), MediaKind::Image, edits).map(|m| m.model_id)
        };
        assert_eq!(pick(&c, false).as_deref(), Some("free"));
        assert_eq!(pick(&c, true).as_deref(), Some("other"));
        c.edit = None;
        assert_eq!(pick(&c, true).as_deref(), Some("paid"));
        c.image = Some(order("other"));
        assert_eq!(pick(&c, true).as_deref(), Some("other"));
    }

    #[test]
    fn files_get_readable_names() {
        assert_eq!(
            file_stem("A small red paper-boat, on calm water at dawn"),
            "a-small-red-paper-boat-on"
        );
        assert_eq!(file_stem("ein Häuschen!"), "ein-häuschen");
        assert_eq!(file_stem("../../ ???"), "untitled");
    }

    #[test]
    fn file_types_are_recognised() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n"), Some("image/png"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"\0\0\0 ftypisom"), Some("video/mp4"));
        assert_eq!(sniff(b"hello"), None);
        for t in [
            "image/png",
            "image/jpeg",
            "image/webp",
            "video/mp4",
            "video/webm",
        ] {
            assert!(!extension(t).is_empty());
        }
    }
}
