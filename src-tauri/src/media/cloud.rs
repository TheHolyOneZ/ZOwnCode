use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};

use super::{Made, Order};
use crate::domain::{MediaKind, MediaShape};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::providers::ProviderConfig;

const REVISION: &str = "2026-05-20";
const GEMINI_FILES: &str = "https://generativelanguage.googleapis.com/v1beta/files/";

pub struct CloudModel {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: MediaKind,
    pub price: Option<f64>,
}

pub const GEMINI: &[CloudModel] = &[
    CloudModel {
        id: "gemini-nano-banana-3",
        name: "Nano Banana 3",
        kind: MediaKind::Image,
        price: Some(0.0336),
    },
    CloudModel {
        id: "gemini-3-pro-image",
        name: "Nano Banana Pro",
        kind: MediaKind::Image,
        price: Some(0.134),
    },
    CloudModel {
        id: "gemini-omni-1.2-flash",
        name: "Gemini Omni Flash",
        kind: MediaKind::Video,
        price: Some(0.07),
    },
];

pub const OPENAI: &[CloudModel] = &[
    CloudModel {
        id: "gpt-image-2.6-flare",
        name: "GPT Image 2.6 Flare",
        kind: MediaKind::Image,
        price: None,
    },
    CloudModel {
        id: "gpt-image-2.6-sunburst",
        name: "GPT Image 2.6 Sunburst",
        kind: MediaKind::Image,
        price: None,
    },
];

pub const SECONDS: [u32; 2] = [3, 15];

fn ratio(shape: MediaShape) -> &'static str {
    match shape {
        MediaShape::Square => "1:1",
        MediaShape::Wide => "16:9",
        MediaShape::Tall => "9:16",
    }
}

fn gemini_body(order: &Order) -> Value {
    let r = &order.request;
    let mut input = Vec::new();
    if let Some(s) = &order.start {
        input.push(json!({
            "type": "image",
            "mime_type": s.media_type,
            "data": STANDARD.encode(&s.bytes),
        }));
    }
    input.push(json!({ "type": "text", "text": order.prompt }));
    let format = match r.kind {
        MediaKind::Image => json!({ "type": "image", "aspect_ratio": ratio(r.shape) }),
        MediaKind::Video => json!({
            "type": "video",
            "aspect_ratio": if r.shape == MediaShape::Tall { "9:16" } else { "16:9" },
            "duration": format!("{}s", r.seconds.unwrap_or(5).clamp(SECONDS[0], SECONDS[1])),
        }),
    };
    let mut body = json!({ "model": r.model_id, "input": input, "response_format": format });
    if let Some(id) = &order.previous {
        body["previous_interaction_id"] = json!(id);
    }
    body
}

enum Found {
    Data(Made),
    File(String, String),
}

fn gemini_result(reply: &Value, kind: MediaKind) -> AppResult<Found> {
    let want = match kind {
        MediaKind::Image => "image",
        MediaKind::Video => "video",
    };
    let blocks: Vec<&Value> = reply["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["type"] == "model_output")
        .flat_map(|s| s["content"].as_array().into_iter().flatten())
        .collect();
    if let Some(b) = blocks.iter().rev().find(|b| b["type"] == want) {
        let usual = match kind {
            MediaKind::Image => "image/png",
            MediaKind::Video => "video/mp4",
        };
        let media_type = b["mime_type"].as_str().unwrap_or(usual).to_string();
        if let Some(data) = b["data"].as_str().filter(|d| !d.is_empty()) {
            return Ok(Found::Data(Made {
                bytes: decode(data)?,
                media_type,
                remote: None,
            }));
        }
        if let Some(uri) = b["uri"].as_str() {
            return Ok(Found::File(uri.to_string(), media_type));
        }
    }
    let said: Vec<&str> = blocks.iter().filter_map(|b| b["text"].as_str()).collect();
    Err(nothing("Gemini", kind, &said.join(" ")))
}

fn nothing(who: &str, kind: MediaKind, said: &str) -> AppError {
    let said = said.trim();
    AppError::provider(if said.is_empty() {
        format!(
            "{who} didn't return {}. Try describing it differently.",
            kind.a_word()
        )
    } else {
        format!("{who} didn't make {}. It said: {said}", kind.a_word())
    })
}

fn decode(data: &str) -> AppResult<Vec<u8>> {
    STANDARD
        .decode(data)
        .map_err(|_| AppError::provider("The answer was damaged on the way. Try again."))
}

fn openai_size(shape: MediaShape) -> &'static str {
    match shape {
        MediaShape::Square => "1024x1024",
        MediaShape::Wide => "1536x1024",
        MediaShape::Tall => "1024x1536",
    }
}

fn openai_body(order: &Order) -> (&'static str, Value) {
    let mut body = json!({
        "model": order.request.model_id,
        "prompt": order.prompt,
        "size": openai_size(order.request.shape),
    });
    match &order.start {
        None => ("images/generations", body),
        Some(s) => {
            let url = format!("data:{};base64,{}", s.media_type, STANDARD.encode(&s.bytes));
            body["images"] = json!([{ "image_url": url }]);
            body["store"] = json!(false);
            ("images/edits", body)
        }
    }
}

pub fn forgotten(e: &AppError) -> bool {
    e.kind == ErrorKind::Provider
        && (e.message.contains("answered with 404") || e.message.contains("interaction"))
}

async fn send(who: &str, kind: MediaKind, rb: RequestBuilder) -> AppResult<Value> {
    let limit = match kind {
        MediaKind::Image => 300,
        MediaKind::Video => 1_200,
    };
    let reply = rb
        .timeout(Duration::from_secs(limit))
        .send()
        .await
        .map_err(|e| {
            AppError::network(if e.is_timeout() {
                format!("{who} took too long. Try again.")
            } else {
                format!("Couldn't reach {who}. Check your connection and try again.")
            })
        })?;
    let status = reply.status();
    let body: Value = reply.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(body);
    }
    let said = body["error"]["message"]
        .as_str()
        .or_else(|| body[0]["error"]["message"].as_str())
        .unwrap_or("no reason given");
    Err(AppError::provider(match status.as_u16() {
        401 | 403 => format!("{who} didn't accept the API key: {said}"),
        429 => format!("{who} says the limit is reached: {said}"),
        s => format!("{who} answered with {s}: {said}"),
    }))
}

fn key<'a>(cfg: &'a ProviderConfig, who: &str) -> AppResult<&'a str> {
    cfg.api_key
        .as_deref()
        .ok_or_else(|| AppError::provider(format!("Add your {who} key in Settings → Providers.")))
}

pub async fn gemini(http: &Client, cfg: &ProviderConfig, order: &Order) -> AppResult<Made> {
    let key = key(cfg, "Gemini")?;
    let kind = order.request.kind;
    let rb = cfg
        .with_headers(http.post(cfg.url("interactions")))
        .header("x-goog-api-key", key)
        .header("api-revision", REVISION)
        .json(&gemini_body(order));
    let reply = send("Gemini", kind, rb).await?;
    let made = match gemini_result(&reply, kind)? {
        Found::Data(made) => made,
        Found::File(uri, media_type) => fetch_file(http, key, &uri, media_type).await?,
    };
    Ok(Made {
        remote: reply["id"]
            .as_str()
            .filter(|_| kind == MediaKind::Video)
            .map(Into::into),
        ..made
    })
}

fn file_id(uri: &str) -> AppResult<&str> {
    let id = uri.rsplit_once("files/").map_or("", |(_, id)| id);
    let id = id.split([':', '?', '/']).next().unwrap_or("");
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::provider(
            "Gemini sent an address that isn't usable.",
        ));
    }
    Ok(id)
}

async fn fetch_file(http: &Client, key: &str, uri: &str, media_type: String) -> AppResult<Made> {
    let base = format!("{GEMINI_FILES}{}", file_id(uri)?);
    for _ in 0..120 {
        let rb = http.get(&base).header("x-goog-api-key", key);
        let state = send("Gemini", MediaKind::Image, rb).await?;
        match state["state"].as_str() {
            Some("ACTIVE") => {
                let bytes = http
                    .get(format!("{base}:download?alt=media"))
                    .header("x-goog-api-key", key)
                    .timeout(Duration::from_secs(600))
                    .send()
                    .await
                    .and_then(reqwest::Response::error_for_status)
                    .map_err(|_| AppError::network("The finished file couldn't be downloaded."))?
                    .bytes()
                    .await
                    .map_err(|_| AppError::network("The finished file couldn't be downloaded."))?;
                return Ok(Made {
                    bytes: bytes.to_vec(),
                    media_type,
                    remote: None,
                });
            }
            Some("FAILED") => return Err(AppError::provider("Gemini couldn't finish this one.")),
            _ => tokio::time::sleep(Duration::from_secs(5)).await,
        }
    }
    Err(AppError::network("Gemini took too long. Try again."))
}

pub async fn openai(http: &Client, cfg: &ProviderConfig, order: &Order) -> AppResult<Made> {
    let key = key(cfg, "OpenAI")?;
    let (path, body) = openai_body(order);
    let rb = cfg
        .with_headers(http.post(cfg.url(path)))
        .bearer_auth(key)
        .json(&body);
    let reply = send("OpenAI", order.request.kind, rb).await?;
    match reply["data"][0]["b64_json"].as_str() {
        Some(data) => Ok(Made {
            bytes: decode(data)?,
            media_type: match reply["output_format"].as_str() {
                Some("jpeg") => "image/jpeg".into(),
                Some("webp") => "image/webp".into(),
                _ => "image/png".into(),
            },
            remote: None,
        }),
        None => Err(nothing("OpenAI", order.request.kind, "")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::studio::tests::order;
    use super::*;
    use crate::media::Start;

    fn with_start(mut o: Order) -> Order {
        o.start = Some(Start {
            media_type: "image/png".into(),
            bytes: b"abc".to_vec(),
        });
        o
    }

    #[test]
    fn gemini_gets_the_documented_request() {
        let b = gemini_body(&order("m", MediaKind::Image, MediaShape::Tall));
        assert_eq!(
            b,
            json!({
                "model": "m",
                "input": [{ "type": "text", "text": "a small red paper boat" }],
                "response_format": { "type": "image", "aspect_ratio": "9:16" }
            })
        );
        let mut o = with_start(order("v", MediaKind::Video, MediaShape::Square));
        o.request.seconds = Some(40);
        let b = gemini_body(&o);
        assert_eq!(b["input"][0]["data"], "YWJj");
        assert_eq!(b["response_format"]["duration"], "15s");
        assert_eq!(b["response_format"]["aspect_ratio"], "16:9");
    }

    #[test]
    fn gemini_answers_are_read() {
        let reply = |content: Value| {
            json!({ "steps": [
                { "type": "user_input", "content": [{ "type": "text", "text": "x" }] },
                { "type": "model_output", "content": content }
            ]})
        };
        let ok = reply(json!([{ "type": "video", "mime_type": "video/mp4", "data": "YWJj" }]));
        let Found::Data(m) = gemini_result(&ok, MediaKind::Video).unwrap() else {
            panic!("no data");
        };
        assert_eq!(
            (m.bytes.as_slice(), m.media_type.as_str()),
            (&b"abc"[..], "video/mp4")
        );
        let far = reply(json!([{ "type": "video", "uri": "files/ab-1" }]));
        assert!(matches!(
            gemini_result(&far, MediaKind::Video),
            Ok(Found::File(u, _)) if file_id(&u).unwrap() == "ab-1"
        ));
        let no = reply(json!([{ "type": "text", "text": "I can't draw that." }]));
        let Err(e) = gemini_result(&no, MediaKind::Image) else {
            panic!("no error");
        };
        assert!(e.message.contains("I can't draw that."), "{}", e.message);
        assert!(file_id("https://evil.example/x").is_err());
        assert!(file_id("files/../x").is_err());
    }

    #[test]
    fn openai_edits_send_the_picture() {
        let (path, b) = openai_body(&order("g", MediaKind::Image, MediaShape::Wide));
        assert_eq!(
            (path, &b["size"]),
            ("images/generations", &json!("1536x1024"))
        );
        let (path, b) = openai_body(&with_start(order(
            "g",
            MediaKind::Image,
            MediaShape::Square,
        )));
        assert_eq!(path, "images/edits");
        assert_eq!(b["images"][0]["image_url"], "data:image/png;base64,YWJj");
    }
}
