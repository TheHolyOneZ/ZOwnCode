use std::process::Stdio;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::{Made, Order};
use crate::domain::MediaShape;
use crate::error::{AppError, AppResult};
use crate::providers::ProviderConfig;
use crate::providers::claude_code::Account;
use crate::providers::codex;

const LIMIT: Duration = Duration::from_secs(420);
const OFF: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "apps",
    "plugins",
    "multi_agent",
    "browser_use",
    "computer_use",
    "hooks",
    "goals",
];
const RULES: &str = "You turn requests into pictures. Call the image generation tool exactly once with the user's \
request, without asking anything back. If you have no image generation tool, or it fails, say so in one sentence.";
pub const NEEDS_PLUS: &str =
    "ChatGPT didn't make an image. Making images this way needs ChatGPT Plus or higher.";

fn request(order: &Order) -> String {
    let shape = match order.request.shape {
        MediaShape::Square => "square",
        MediaShape::Wide => "wide, 3:2",
        MediaShape::Tall => "tall, 2:3",
    };
    format!("{}\n\nShape of the image: {shape}.", order.prompt)
}

enum Heard {
    Thread(String),
    Picture(Value),
    Words(String),
    Done,
    Problem(String),
    Else,
}

fn hear(v: &Value) -> Heard {
    if v["id"] == 1 {
        return match v["result"]["thread"]["id"].as_str() {
            Some(id) => Heard::Thread(id.to_string()),
            None => Heard::Problem(
                v["error"]["message"]
                    .as_str()
                    .unwrap_or("Codex didn't start.")
                    .to_string(),
            ),
        };
    }
    let p = &v["params"];
    match v["method"].as_str() {
        Some("item/completed") => match p["item"]["type"].as_str() {
            Some("imageGeneration") => Heard::Picture(p["item"].clone()),
            Some("agentMessage") => {
                Heard::Words(p["item"]["text"].as_str().unwrap_or_default().to_string())
            }
            _ => Heard::Else,
        },
        Some("turn/completed") => match p["turn"]["error"]["message"].as_str() {
            Some(e) => Heard::Problem(e.to_string()),
            None => Heard::Done,
        },
        _ => Heard::Else,
    }
}

fn open(item: &Value) -> AppResult<Made> {
    if item["failure"]["type"] == "usageLimitExceeded" {
        return Err(AppError::provider(
            "Your ChatGPT plan has no images left for now. Try again later or use another model.",
        ));
    }
    let bytes = match item["result"].as_str().filter(|r| !r.is_empty()) {
        Some(data) => STANDARD.decode(data).ok(),
        None => item["savedPath"]
            .as_str()
            .and_then(|p| std::fs::read(p).ok()),
    };
    match bytes.filter(|b| !b.is_empty()) {
        Some(bytes) => Ok(Made {
            media_type: super::sniff(&bytes).unwrap_or("image/png").into(),
            bytes,
            remote: None,
        }),
        None => Err(AppError::provider("ChatGPT couldn't finish this image.")),
    }
}

pub async fn make(cfg: &ProviderConfig, order: &Order, desk: &std::path::Path) -> AppResult<Made> {
    let account = Account::of(cfg);
    let bin = codex::locate(&account.command)
        .ok_or_else(|| AppError::provider("Codex isn't installed on this computer."))?;
    let mut cmd = codex::codex(&bin, &account);
    cmd.args(["app-server", "--enable", "image_generation"]);
    for f in OFF {
        cmd.args(["--disable", f]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| AppError::provider(format!("Couldn't start Codex: {e}")))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(AppError::internal("no pipes"));
    };
    let mut lines = BufReader::new(stdout).lines();
    let hello = [
        json!({ "id": 0, "method": "initialize", "params": { "clientInfo": {
            "name": "zowncode", "title": "ZOwnCode", "version": env!("CARGO_PKG_VERSION")
        }}}),
        json!({ "method": "initialized" }),
        json!({ "id": 1, "method": "thread/start", "params": {
            "ephemeral": true, "sandbox": "read-only", "approvalPolicy": "never",
            "cwd": desk, "baseInstructions": RULES
        }}),
    ];
    for m in hello {
        stdin.write_all(format!("{m}\n").as_bytes()).await?;
    }
    let mut input = vec![json!({ "type": "text", "text": request(order) })];
    if let Some(s) = &order.start {
        let file = desk.join(format!("start.{}", super::extension(&s.media_type)));
        std::fs::write(&file, &s.bytes)?;
        input.push(json!({ "type": "localImage", "path": file }));
    }
    let work = async {
        let mut said = String::new();
        while let Some(line) = lines.next_line().await? {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match hear(&v) {
                Heard::Thread(id) => {
                    let turn = json!({ "id": 2, "method": "turn/start", "params": {
                        "threadId": id, "effort": "low", "input": input
                    }});
                    stdin.write_all(format!("{turn}\n").as_bytes()).await?;
                }
                Heard::Picture(item) => return open(&item),
                Heard::Words(w) => said = w,
                Heard::Done => {
                    log::info!("no image from ChatGPT: {said}");
                    return Err(AppError::provider(NEEDS_PLUS));
                }
                Heard::Problem(p) => return Err(codex::failed(&p)),
                Heard::Else => {}
            }
        }
        Err(AppError::provider("Codex stopped unexpectedly."))
    };
    let done = tokio::time::timeout(LIMIT, work)
        .await
        .unwrap_or_else(|_| Err(AppError::network("ChatGPT took too long. Try again.")));
    let _ = child.start_kill();
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_events_are_understood() {
        let item = |item: Value| json!({ "method": "item/completed", "params": { "item": item } });
        assert!(matches!(
            hear(&json!({ "id": 1, "result": { "thread": { "id": "t" } } })),
            Heard::Thread(t) if t == "t"
        ));
        assert!(matches!(
            hear(&json!({ "method": "turn/completed", "params": { "turn": { "id": "x" } } })),
            Heard::Done
        ));
        let Heard::Picture(p) = hear(&item(
            json!({ "type": "imageGeneration", "id": "1", "status": "completed", "result": "iVBORw0KGgo=" }),
        )) else {
            panic!("no image");
        };
        assert_eq!(open(&p).unwrap().media_type, "image/png");
        let e = open(&json!({ "failure": { "type": "usageLimitExceeded" } }))
            .err()
            .unwrap();
        assert!(e.message.contains("no images left"));
    }
}
