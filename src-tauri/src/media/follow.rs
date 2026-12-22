use std::sync::{Arc, LazyLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::{Order, Progress, STUDIO_ID, Start, Tell, extension, models, path_of, sniff};
use crate::agent::side;
use crate::domain::{
    MediaBase, MediaHow, MediaKind, Message, ModelInfo, ModelRef, Part, ProviderKind, Role,
};
use crate::error::AppResult;
use crate::local::download::stopped;
use crate::providers;
use crate::state::AppState;

const SETTING: &str = "media.helper";
const REMEMBERED: usize = 8;
const PATIENCE: Duration = Duration::from_secs(60);

static SKIPPED: LazyLock<broadcast::Sender<String>> = LazyLock::new(|| broadcast::channel(8).0);
const LONGEST: usize = 2_400;

const SYSTEM: &str = "You write prompts for a model that makes images or videos. A person is working on them in a \
chat. You get what was made so far and their new message, and you reply with the prompt and nothing else: no quotes, \
no heading, no explanation.

- Praise, doubts and small talk don't belong in the prompt. \"Good, but the sky is too bright\" means the sky has to \
get darker.
- Keep everything they didn't complain about.
- Don't add ideas of your own.
- Write in English. Text that should be readable in the picture stays in their language, in quotes.
- When they only say that they like it and want no change at all, reply with the single word NOTHING.";

const CHANGE: &str = "The model sees the latest result and changes it. Write one short instruction that says what to \
change, and end it with \"Keep everything else the same.\"";
const WHOLE: &str = "The model sees nothing and starts from zero. Write the complete description of the new result: \
take the prompt it is based on, work in what they want now, and leave out what they rejected.";
const MOTION: &str = "The model gets the image as the first frame of a video. Describe in one to three sentences what \
moves and how, and what the camera does.";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MediaHelper {
    Auto,
    Off,
    Model(ModelRef),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Past {
    said: String,
    prompt: String,
    file: String,
    kind: MediaKind,
    from: Option<String>,
    remote: Option<String>,
    provider_id: String,
}

pub struct Ready {
    pub order: Order,
    pub from: Option<String>,
    pub how: MediaHow,
    pub helper: Option<String>,
}

pub enum Next {
    Make(Box<Ready>),
    Nothing,
}

fn said(m: &Message) -> String {
    m.parts
        .iter()
        .filter_map(|p| match p {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn past(messages: &[Message]) -> Vec<Past> {
    let mut asked = String::new();
    let mut out = Vec::new();
    for m in messages {
        if m.role == Role::User {
            asked = said(m);
            continue;
        }
        for p in &m.parts {
            if let Part::Media {
                kind,
                file,
                prompt,
                from,
                remote,
                ..
            } = p
            {
                out.push(Past {
                    said: asked.clone(),
                    prompt: prompt.clone(),
                    file: file.clone(),
                    kind: *kind,
                    from: from.clone(),
                    remote: remote.clone(),
                    provider_id: m.provider_id.clone().unwrap_or_default(),
                });
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Task {
    Change,
    Whole,
    Motion,
}

#[derive(Debug, PartialEq)]
struct Plan {
    task: Task,
    start: Option<String>,
    remote: Option<String>,
}

fn plan(kind: MediaKind, provider_id: &str, edits: bool, base: &Past) -> Plan {
    let picture = match base.kind {
        MediaKind::Image => Some(base.file.clone()),
        MediaKind::Video => base.from.clone().filter(|_| kind == MediaKind::Video),
    }
    .filter(|_| edits);
    let own = base
        .remote
        .clone()
        .filter(|_| kind == MediaKind::Video && base.kind == kind)
        .filter(|_| base.provider_id == provider_id);
    let task = match (kind, base.kind) {
        _ if own.is_some() => Task::Change,
        (MediaKind::Image, MediaKind::Image) if picture.is_some() => Task::Change,
        (MediaKind::Video, _) if picture.is_some() => Task::Motion,
        _ => Task::Whole,
    };
    Plan {
        task,
        start: picture.filter(|_| own.is_none()),
        remote: own,
    }
}

fn read(state: &AppState, file: &str) -> AppResult<Start> {
    let bytes = std::fs::read(path_of(state, file)?)?;
    let media_type = sniff(&bytes).unwrap_or("image/png").to_string();
    Ok(Start { media_type, bytes })
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn story(past: &[Past], base: usize, wish: &str, task: Task) -> String {
    let first = past.len().saturating_sub(REMEMBERED).min(base);
    let mut out = String::from("<made_so_far>\n");
    for (i, p) in past.iter().enumerate().skip(first) {
        out.push_str(&format!(
            "{}. {}. They wrote: \"{}\"\n   Prompt that was used: \"{}\"\n",
            i + 1,
            match p.kind {
                MediaKind::Image => "Image",
                MediaKind::Video => "Video",
            },
            clip(&p.said, 500),
            clip(&p.prompt, 1_200),
        ));
    }
    out.push_str(&format!(
        "</made_so_far>\n\nThe new message is about number {}.\n\n<new_message>\n{}\n</new_message>\n\n{}",
        base + 1,
        clip(wish, 2_000),
        match task {
            Task::Change => CHANGE,
            Task::Whole => WHOLE,
            Task::Motion => MOTION,
        }
    ));
    out
}

fn tidy(raw: &str) -> String {
    let text = raw.rsplit("</think>").next().unwrap_or(raw).trim();
    let text = text
        .trim_start_matches("```text")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let text = ["Prompt:", "prompt:", "**Prompt:**"]
        .iter()
        .find_map(|p| text.strip_prefix(p))
        .unwrap_or(text)
        .trim();
    let inner = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .filter(|t| !t.contains('"'));
    clip(inner.unwrap_or(text).trim(), LONGEST)
}

fn wants_nothing(answer: &str) -> bool {
    answer
        .trim_matches(|c: char| !c.is_alphabetic())
        .eq_ignore_ascii_case("nothing")
}

fn plain(task: Task, base: &Past, wish: &str) -> String {
    match task {
        Task::Whole => format!("{} {wish}", with_stop(&base.prompt)),
        Task::Change | Task::Motion => wish.to_string(),
    }
}

fn with_stop(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() || s.ends_with(['.', '!', '?']) {
        s.to_string()
    } else {
        format!("{s}.")
    }
}

pub fn setting(state: &AppState) -> MediaHelper {
    state
        .db
        .get_setting(SETTING)
        .ok()
        .flatten()
        .unwrap_or(MediaHelper::Auto)
}

pub fn set(state: &AppState, helper: &MediaHelper) -> AppResult<()> {
    state.db.set_setting(SETTING, helper)
}

fn best(models: &[ModelInfo], usual: Option<&ModelRef>) -> Option<ModelInfo> {
    let own =
        |m: &&ModelInfo| matches!(m.provider_kind, ProviderKind::Ollama | ProviderKind::Local);
    let is_usual = |m: &&ModelInfo| {
        usual.is_some_and(|u| u.provider_id == m.provider_id && u.model_id == m.model_id)
    };
    let here: Vec<&ModelInfo> = models.iter().filter(own).collect();
    let pick = here
        .iter()
        .copied()
        .find(|m| is_usual(m))
        .or_else(|| here.iter().copied().find(|m| m.favorite))
        .or_else(|| here.first().copied())
        .or_else(|| {
            models
                .iter()
                .filter(|m| m.provider_kind != ProviderKind::Acp)
                .find(is_usual)
        });
    pick.cloned()
}

pub fn helper(state: &AppState) -> Option<ModelInfo> {
    let models = state.db.list_models().ok()?;
    match setting(state) {
        MediaHelper::Off => None,
        MediaHelper::Model(r) => models
            .iter()
            .find(|m| m.provider_id == r.provider_id && m.model_id == r.model_id)
            .cloned(),
        MediaHelper::Auto => {
            let usual: Option<ModelRef> = state.db.get_setting("default_model").ok().flatten();
            best(&models, usual.as_ref())
        }
    }
}

pub fn skip(chat_id: &str) {
    let _ = SKIPPED.send(chat_id.to_string());
}

async fn skipped(chat_id: &str) {
    let mut said = SKIPPED.subscribe();
    loop {
        match said.recv().await {
            Ok(id) if id == chat_id => return,
            Err(broadcast::error::RecvError::Closed) => std::future::pending().await,
            _ => {}
        }
    }
}

pub async fn warm(state: &AppState) {
    let Some(model) = helper(state).filter(|m| m.provider_kind == ProviderKind::Ollama) else {
        return;
    };
    if let Ok(cfg) = state.provider_config(&model.provider_id) {
        providers::ollama::warm(&state.http, &cfg, &model.model_id, model.context_window).await;
    }
}

async fn write(
    state: &Arc<AppState>,
    model: &ModelInfo,
    input: String,
    for_local: bool,
) -> AppResult<String> {
    let cfg = state.provider_config(&model.provider_id)?;
    let req = side::request(state, &cfg, &model.model_id, SYSTEM, input, 700);
    let answer = tokio::time::timeout(PATIENCE, providers::complete_text(&state.http, &cfg, &req))
        .await
        .map_err(|_| crate::error::AppError::network("the helper took too long"));
    if for_local && cfg.kind == ProviderKind::Ollama {
        providers::ollama::unload(&state.http, &cfg, &req.model).await;
    }
    Ok(tidy(&answer??))
}

fn alone(order: Order) -> Next {
    let how = if order.start.is_some() {
        MediaHow::Changed
    } else {
        MediaHow::New
    };
    Next::Make(Box::new(Ready {
        order,
        from: None,
        how,
        helper: None,
    }))
}

pub async fn next(
    state: &Arc<AppState>,
    mut order: Order,
    messages: &[Message],
    remote: bool,
    cancel: &CancellationToken,
    tell: Tell<'_>,
) -> AppResult<Next> {
    let chat_id = messages.last().map_or("", |m| m.chat_id.as_str());
    let before = messages
        .iter()
        .rposition(|m| m.role == Role::User)
        .unwrap_or(messages.len());
    let past = past(&messages[..before]);
    let at = match &order.base {
        MediaBase::Fresh => None,
        MediaBase::Latest => past.len().checked_sub(1),
        MediaBase::File(f) => past.iter().rposition(|p| p.file == *f),
    };
    let Some(at) = at.filter(|_| order.start.is_none()) else {
        if let Some(literal) = order.literal.take() {
            order.prompt = literal;
        }
        return Ok(alone(order));
    };
    let base = &Past {
        remote: past[at].remote.clone().filter(|_| remote),
        ..past[at].clone()
    };
    let request = &order.request;
    let edits = models(state)
        .iter()
        .any(|m| m.edits && m.provider_id == request.provider_id && m.model_id == request.model_id);
    let mut plan = plan(request.kind, &request.provider_id, edits, base);
    if let Some(file) = &plan.start {
        match read(state, file) {
            Ok(start) => order.start = Some(start),
            Err(_) => {
                plan.start = None;
                plan.task = Task::Whole;
            }
        }
    }
    let wish = order.prompt.trim().to_string();
    let mut helped = None;
    order.prompt = match order.literal.take() {
        Some(literal) => literal,
        None => match helper(state) {
            Some(model) => {
                tell(Progress::said("Writing the prompt"));
                let input = story(&past, at, &wish, plan.task);
                let local = request.provider_id == STUDIO_ID;
                let answer = tokio::select! {
                    a = write(state, &model, input, local) => a,
                    () = skipped(chat_id) => Ok(String::new()),
                    () = cancel.cancelled() => return Err(stopped()),
                };
                match answer {
                    Ok(a) if wants_nothing(&a) => return Ok(Next::Nothing),
                    Ok(a) if !a.is_empty() => {
                        helped = Some(model.label.clone());
                        a
                    }
                    Ok(_) => plain(plan.task, base, &wish),
                    Err(e) => {
                        log::warn!("no help with the prompt: {}", e.message);
                        plain(plan.task, base, &wish)
                    }
                }
            }
            None => plain(plan.task, base, &wish),
        },
    };
    order.previous = plan.remote.clone();
    let from = plan.start.or_else(|| Some(base.file.clone()));
    Ok(Next::Make(Box::new(Ready {
        order,
        from,
        how: if plan.task == Task::Whole {
            MediaHow::Again
        } else {
            MediaHow::Changed
        },
        helper: helped,
    })))
}

pub fn preview_url(bytes: &[u8]) -> Option<String> {
    use base64::Engine;
    let kind = sniff(bytes).filter(|t| t.starts_with("image/"))?;
    let whole = match extension(kind) {
        "png" => bytes.ends_with(&[0xae, 0x42, 0x60, 0x82]),
        "jpg" => bytes.ends_with(&[0xff, 0xd9]),
        _ => true,
    };
    (whole && bytes.len() < 3_000_000).then(|| {
        format!(
            "data:{kind};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::MediaShape;

    fn made(file: &str, kind: MediaKind) -> Past {
        Past {
            said: "a boat".into(),
            prompt: "A red paper boat on calm water".into(),
            file: file.into(),
            kind,
            from: None,
            remote: None,
            provider_id: "g".into(),
        }
    }

    #[test]
    fn a_follow_up_uses_the_picture_when_the_model_can() {
        let p = made("a.png", MediaKind::Image);
        let change = plan(MediaKind::Image, "g", true, &p);
        assert_eq!(
            (change.task, change.start.as_deref()),
            (Task::Change, Some("a.png"))
        );
        let again = plan(MediaKind::Image, "studio", false, &p);
        assert_eq!((again.task, again.start), (Task::Whole, None));
        let moving = plan(MediaKind::Video, "g", true, &p);
        assert_eq!(
            (moving.task, moving.start.as_deref()),
            (Task::Motion, Some("a.png"))
        );
        let still = plan(
            MediaKind::Image,
            "g",
            true,
            &made("v.mp4", MediaKind::Video),
        );
        assert_eq!((still.task, still.start), (Task::Whole, None));
    }

    #[test]
    fn a_video_goes_on_where_it_was_made() {
        let mut v = made("v.mp4", MediaKind::Video);
        v.remote = Some("i1".into());
        v.from = Some("a.png".into());
        let own = plan(MediaKind::Video, "g", true, &v);
        assert_eq!(
            (own.task, own.remote.as_deref(), own.start),
            (Task::Change, Some("i1"), None)
        );
        let other = plan(MediaKind::Video, "studio", true, &v);
        assert_eq!(
            (other.task, other.remote, other.start.as_deref()),
            (Task::Motion, None, Some("a.png"))
        );
    }

    #[test]
    fn the_past_pairs_requests_with_results() {
        let message = |role, parts| Message {
            id: crate::util::new_id(),
            chat_id: "c".into(),
            role,
            parts,
            model: None,
            provider_id: Some("g".into()),
            usage: None,
            created_at: 0,
            duration_ms: None,
        };
        let text = |t: &str| Part::Text { text: t.into() };
        let media = |f: &str| Part::Media {
            kind: MediaKind::Image,
            file: f.into(),
            shape: MediaShape::Square,
            prompt: format!("prompt of {f}"),
            from: None,
            how: MediaHow::New,
            helper: None,
            remote: None,
        };
        let all = [
            message(Role::User, vec![text("a boat")]),
            message(Role::Assistant, vec![media("a.png")]),
            message(Role::User, vec![text("good")]),
            message(Role::Assistant, vec![text("Nothing to change.")]),
            message(Role::User, vec![text("at night")]),
            message(Role::Assistant, vec![media("b.png")]),
        ];
        let p = past(&all);
        assert_eq!(p.len(), 2);
        assert_eq!(
            (p[1].said.as_str(), p[1].file.as_str()),
            ("at night", "b.png")
        );
        let s = story(&p, 0, "darker", Task::Whole);
        assert!(
            s.contains("about number 1.") && s.contains("prompt of a.png") && s.contains(WHOLE)
        );
    }

    #[test]
    fn answers_are_cleaned() {
        assert_eq!(
            tidy("<think>hm</think>\n\"A red boat at night\""),
            "A red boat at night"
        );
        assert_eq!(tidy("```text\nPrompt: A boat\n```"), "A boat");
        assert_eq!(
            tidy("A sign that says \"Open\""),
            "A sign that says \"Open\""
        );
        assert!(wants_nothing(" Nothing. ") && !wants_nothing("Nothing but sky"));
        assert_eq!(
            plain(Task::Whole, &made("a", MediaKind::Image), "at night"),
            "A red paper boat on calm water. at night"
        );
    }

    #[test]
    fn models_on_this_computer_help_first() {
        let model = |id: &str, kind: ProviderKind, favorite: bool| ModelInfo {
            provider_id: kind.as_str().into(),
            provider_kind: kind,
            model_id: id.into(),
            label: id.into(),
            context_window: 32_768,
            max_output: None,
            caps: Default::default(),
            efforts: Vec::new(),
            price: None,
            custom: None,
            favorite,
            older: false,
            max_context: None,
        };
        let usual = ModelRef {
            provider_id: "claude_code".into(),
            model_id: "opus".into(),
        };
        let mut all = vec![
            model("opus", ProviderKind::ClaudeCode, true),
            model("small", ProviderKind::Ollama, false),
            model("big", ProviderKind::Ollama, true),
        ];
        assert_eq!(best(&all, Some(&usual)).unwrap().model_id, "big");
        all.truncate(1);
        assert_eq!(best(&all, Some(&usual)).unwrap().model_id, "opus");
        assert!(best(&all, None).is_none());
    }

    #[test]
    fn half_written_previews_are_skipped() {
        let mut png = b"\x89PNG\r\n\x1a\n....IEND".to_vec();
        assert!(preview_url(&png).is_none());
        png.extend([0xae, 0x42, 0x60, 0x82]);
        assert!(
            preview_url(&png)
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
    }
}
