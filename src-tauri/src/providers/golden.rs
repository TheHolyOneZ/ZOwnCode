use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc::unbounded_channel;

use super::{
    ChatRequest, ProviderConfig, StopReason, StreamEvent, ToolSpec, WireMessage, WirePart, WireRole,
};
use crate::domain::{Effort, ProviderKind, Usage};
use crate::error::AppResult;

#[derive(Debug, Clone)]
struct Seen {
    target: String,
    head: String,
    body: Value,
}

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/providers/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

async fn serve(
    routes: Vec<(&'static str, &'static str, String)>,
) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let routes = routes.clone();
            let log = log.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let head_end = loop {
                    let n = sock.read(&mut tmp).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                while buf.len() < head_end + len {
                    let n = sock.read(&mut tmp).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let body = serde_json::from_slice(&buf[head_end..]).unwrap_or(Value::Null);
                let target = head.split_whitespace().nth(1).unwrap_or("").to_string();
                log.lock().unwrap().push(Seen {
                    target: target.clone(),
                    head: head.clone(),
                    body,
                });

                let path = target.split('?').next().unwrap_or("");
                let Some((_, ctype, payload)) = routes.iter().find(|(p, _, _)| path.ends_with(p))
                else {
                    let _ = sock
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                };
                let _ = sock
                    .write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    )
                    .await;
                for piece in payload.as_bytes().chunks(7) {
                    let mut frame = format!("{:x}\r\n", piece.len()).into_bytes();
                    frame.extend_from_slice(piece);
                    frame.extend_from_slice(b"\r\n");
                    if sock.write_all(&frame).await.is_err() {
                        return;
                    }
                    let _ = sock.flush().await;
                }
                let _ = sock.write_all(b"0\r\n\r\n").await;
                let _ = sock.shutdown().await;
            });
        }
    });
    (base, seen)
}

pub fn request(model: &str) -> ChatRequest {
    ChatRequest {
        model: model.into(),
        system: "You are a test.".into(),
        messages: vec![WireMessage {
            role: WireRole::User,
            parts: vec![WirePart::Text("Open main.rs".into())],
        }],
        tools: vec![ToolSpec {
            name: "read_file".into(),
            description: "Read a file.".into(),
            schema: json!({"type": "object", "properties": {"path": {"type": "string"}}}),
        }],
        effort: Effort::High,
        max_tokens: 4096,
        context_window: 32_768,
        custom_window: false,
        text_tools: false,
        session: None,
    }
}

async fn run(kind: ProviderKind, base: &str, model: &str) -> (AppResult<()>, Vec<StreamEvent>) {
    run_request(kind, base, &request(model)).await
}

async fn run_request(
    kind: ProviderKind,
    base: &str,
    req: &ChatRequest,
) -> (AppResult<()>, Vec<StreamEvent>) {
    let cfg = ProviderConfig {
        id: "p".into(),
        kind,
        base_url: base.into(),
        api_key: Some("test-key".into()),
        headers: vec![],
    };
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let (tx, mut rx) = unbounded_channel();
    let res = super::stream(&http, &cfg, req, tx).await;
    let mut events = Vec::new();
    while let Ok(e) = rx.try_recv() {
        events.push(e);
    }
    (res, events)
}

fn text(s: &str) -> StreamEvent {
    StreamEvent::Text(s.into())
}
fn think(s: &str) -> StreamEvent {
    StreamEvent::Thinking(s.into())
}
fn delta(id: &str, json: &str) -> StreamEvent {
    StreamEvent::ToolDelta {
        id: id.into(),
        json: json.into(),
    }
}
fn usage(input: u64, output: u64, read: u64, write: u64) -> StreamEvent {
    StreamEvent::Usage(Usage {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: read,
        cache_write_tokens: write,
        context_tokens: None,
        logged: None,
    })
}

#[tokio::test]
async fn anthropic_thinking_text_and_tool() {
    let (base, seen) = serve(vec![(
        "/v1/messages",
        "text/event-stream",
        fixture("anthropic_tool.sse"),
    )])
    .await;
    let (res, events) = run(ProviderKind::Anthropic, &base, "claude-opus-5-5").await;
    res.unwrap();
    assert_eq!(
        events,
        vec![
            think(""),
            think("The user wants the entry point "),
            think("read first."),
            StreamEvent::ThinkingEnd {
                opaque: Some(json!({"signature": "EqQBCgIYAhIM1gbcDa9GJwZA2b3h"}))
            },
            text("Let me look at "),
            text("`main.rs`."),
            StreamEvent::ToolStart {
                id: "toolu_01A".into(),
                name: "read_file".into()
            },
            delta("toolu_01A", ""),
            delta("toolu_01A", "{\"path\": \"src/"),
            delta("toolu_01A", "main.rs\"}"),
            StreamEvent::ToolEnd {
                id: "toolu_01A".into(),
                input: json!({"path": "src/main.rs"}),
                opaque: None
            },
            usage(120, 87, 800, 64),
            StreamEvent::Stop(StopReason::ToolUse),
        ]
    );
    let req = seen.lock().unwrap()[0].clone();
    assert!(
        req.head
            .to_ascii_lowercase()
            .contains("x-api-key: test-key")
    );
    assert_eq!(req.body["model"], "claude-opus-5-5");
    assert_eq!(req.body["stream"], true);
    assert_eq!(req.body["tools"][0]["name"], "read_file");
}

#[tokio::test]
async fn anthropic_refusal_and_redacted_thinking() {
    let (base, _) = serve(vec![(
        "/v1/messages",
        "text/event-stream",
        fixture("anthropic_refusal.sse"),
    )])
    .await;
    let (res, events) = run(ProviderKind::Anthropic, &base, "claude-opus-5-5").await;
    res.unwrap();
    assert_eq!(
        events,
        vec![
            think(""),
            StreamEvent::ThinkingEnd {
                opaque: Some(
                    json!({"type": "redacted_thinking", "data": "EmwKAhgBEgy3va3pzix/LafPsn4a"})
                )
            },
            usage(30, 5, 0, 0),
            StreamEvent::Stop(StopReason::Refusal(Some(
                "This request asks for malware.".into()
            ))),
        ]
    );
}

#[tokio::test]
async fn anthropic_error_mid_stream_fails_the_turn() {
    let (base, _) = serve(vec![(
        "/v1/messages",
        "text/event-stream",
        fixture("anthropic_error.sse"),
    )])
    .await;
    let (res, events) = run(ProviderKind::Anthropic, &base, "claude-opus-5-5").await;
    assert_eq!(res.unwrap_err().message, "Anthropic: Overloaded");
    assert_eq!(events, vec![text("Partial")]);
}

#[tokio::test]
async fn openai_responses_reasoning_and_function_call() {
    let (base, seen) = serve(vec![(
        "/responses",
        "text/event-stream",
        fixture("openai_responses_tool.sse"),
    )])
    .await;
    let (res, events) = run(ProviderKind::Openai, &base, "gpt-5.5").await;
    res.unwrap();
    let summary = "**Checking the file**\n\nI should read it before editing.";
    assert_eq!(
        events,
        vec![
            think("**Checking the file**\n\n"),
            think("I should read it before editing."),
            think("\n\n"),
            StreamEvent::ThinkingEnd {
                opaque: Some(json!({
                    "id": "rs_1",
                    "summary": [{"type": "summary_text", "text": summary}],
                    "encrypted_content": "gAAAAABo-encrypted",
                }))
            },
            StreamEvent::ToolStart {
                id: "call_abc".into(),
                name: "read_file".into()
            },
            delta("call_abc", "{\"path\":"),
            delta("call_abc", "\"src/main.rs\"}"),
            StreamEvent::ToolEnd {
                id: "call_abc".into(),
                input: json!({"path": "src/main.rs"}),
                opaque: Some(json!({"item_id": "fc_1"}))
            },
            usage(500, 64, 1000, 0),
            StreamEvent::Stop(StopReason::ToolUse),
        ]
    );
    let req = seen.lock().unwrap()[0].clone();
    assert!(
        req.head
            .to_ascii_lowercase()
            .contains("authorization: bearer test-key")
    );
    assert_eq!(req.body["store"], false);
    assert_eq!(req.body["include"][0], "reasoning.encrypted_content");
}

#[tokio::test]
async fn openai_responses_incomplete_is_max_tokens() {
    let (base, _) = serve(vec![(
        "/responses",
        "text/event-stream",
        fixture("openai_responses_incomplete.sse"),
    )])
    .await;
    let (res, events) = run(ProviderKind::Openai, &base, "gpt-5.5").await;
    res.unwrap();
    assert_eq!(
        events,
        vec![
            text("Hello"),
            text(" there"),
            usage(10, 2, 0, 0),
            StreamEvent::Stop(StopReason::MaxTokens),
        ]
    );
}

#[tokio::test]
async fn gemini_thought_text_and_function_call() {
    let (base, seen) = serve(vec![(
        ":streamGenerateContent",
        "text/event-stream",
        fixture("gemini_tool.sse"),
    )])
    .await;
    let (res, events) = run(ProviderKind::Gemini, &base, "gemini-3-pro-preview").await;
    res.unwrap();
    let StreamEvent::ToolStart { id, .. } = &events[3] else {
        panic!("expected a tool start, got {:?}", events[3]);
    };
    assert_eq!(
        events,
        vec![
            think("**Planning**\nRead the file first."),
            StreamEvent::ThinkingEnd { opaque: None },
            text("Let me check."),
            StreamEvent::ToolStart {
                id: id.clone(),
                name: "read_file".into()
            },
            StreamEvent::ToolEnd {
                id: id.clone(),
                input: json!({"path": "src/main.rs"}),
                opaque: Some(json!({"thoughtSignature": "CiQB0e2Kb-signature"}))
            },
            usage(100, 80, 100, 0),
            StreamEvent::Stop(StopReason::ToolUse),
        ]
    );
    let req = seen.lock().unwrap()[0].clone();
    assert_eq!(
        req.target,
        "/models/gemini-3-pro-preview:streamGenerateContent?alt=sse"
    );
    assert!(
        req.head
            .to_ascii_lowercase()
            .contains("x-goog-api-key: test-key")
    );
    assert_eq!(
        req.body["generationConfig"]["thinkingConfig"]["includeThoughts"],
        true
    );
}

#[tokio::test]
async fn openai_compatible_reasoning_and_parallel_tools() {
    let (base, _) = serve(vec![(
        "/chat/completions",
        "text/event-stream",
        fixture("openai_compat_tools.sse"),
    )])
    .await;
    let (res, events) = run(ProviderKind::OpenaiCompat, &base, "deepseek-reasoner").await;
    res.unwrap();
    assert_eq!(
        events,
        vec![
            think("Two files "),
            think("to read."),
            StreamEvent::ThinkingEnd {
                opaque: Some(json!({ "field": "reasoning_content" })),
            },
            text("Reading both."),
            StreamEvent::ToolStart {
                id: "call_1".into(),
                name: "read_file".into()
            },
            delta("call_1", "{\"path\":\"a.rs\"}"),
            StreamEvent::ToolStart {
                id: "call_2".into(),
                name: "read_file".into()
            },
            delta("call_2", "{\"path\":"),
            delta("call_2", "\"b.rs\"}"),
            StreamEvent::ToolEnd {
                id: "call_1".into(),
                input: json!({"path": "a.rs"}),
                opaque: None
            },
            StreamEvent::ToolEnd {
                id: "call_2".into(),
                input: json!({"path": "b.rs"}),
                opaque: None
            },
            usage(300, 50, 600, 0),
            StreamEvent::Stop(StopReason::ToolUse),
        ]
    );
}

#[tokio::test]
async fn ollama_thinking_text_and_tool() {
    let show = json!({"capabilities": ["completion", "tools", "thinking"], "model_info": {}});
    let (base, seen) = serve(vec![
        ("/api/show", "application/json", show.to_string()),
        (
            "/api/chat",
            "application/x-ndjson",
            fixture("ollama_tool.ndjson"),
        ),
    ])
    .await;
    let (res, events) = run(ProviderKind::Ollama, &base, "qwen3.5:9b").await;
    res.unwrap();
    let StreamEvent::ToolStart { id, .. } = &events[4] else {
        panic!("expected a tool start, got {:?}", events[4]);
    };
    assert_eq!(
        events,
        vec![
            think("Need to read"),
            think(" the file."),
            StreamEvent::ThinkingEnd { opaque: None },
            text("Reading it."),
            StreamEvent::ToolStart {
                id: id.clone(),
                name: "read_file".into()
            },
            StreamEvent::ToolEnd {
                id: id.clone(),
                input: json!({"path": "src/main.rs"}),
                opaque: None
            },
            usage(321, 45, 0, 0),
            StreamEvent::Stop(StopReason::ToolUse),
        ]
    );
    let chat = seen
        .lock()
        .unwrap()
        .iter()
        .find(|s| s.target == "/api/chat")
        .cloned()
        .unwrap();
    assert!(
        chat.body.get("think").is_some(),
        "thinking models get `think`"
    );
}

fn first_half(name: &str, stop_before: &str) -> String {
    let full = fixture(name);
    let cut = full
        .find(stop_before)
        .unwrap_or_else(|| panic!("{name} has no {stop_before}"));
    full[..cut].to_string()
}

#[tokio::test]
async fn cut_off_replies_are_network_errors() {
    use crate::error::ErrorKind;
    let show = json!({"capabilities": ["completion", "tools"], "model_info": {}});
    let cases = [
        (
            ProviderKind::Anthropic,
            "/v1/messages",
            "text/event-stream",
            first_half("anthropic_tool.sse", "event: message_delta"),
        ),
        (
            ProviderKind::Openai,
            "/responses",
            "text/event-stream",
            first_half("openai_responses_tool.sse", "event: response.completed"),
        ),
        (
            ProviderKind::Gemini,
            ":streamGenerateContent",
            "text/event-stream",
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Let me\"}]}}]}\n\n".into(),
        ),
        (
            ProviderKind::OpenaiCompat,
            "/chat/completions",
            "text/event-stream",
            ": keep-alive\n\n".into(),
        ),
        (
            ProviderKind::Ollama,
            "/api/chat",
            "application/x-ndjson",
            "{\"message\":{\"content\":\"Read\"},\"done\":false}\n".into(),
        ),
    ];
    for (kind, route, ctype, body) in cases {
        let (base, _) = serve(vec![
            ("/api/show", "application/json", show.to_string()),
            (route, ctype, body),
        ])
        .await;
        let (res, _) = run(kind, &base, "some-model").await;
        let err = res.expect_err(&format!("{kind:?} should notice a cut-off reply"));
        assert_eq!(err.kind, ErrorKind::Network, "{kind:?}: {}", err.message);
    }
}

#[tokio::test]
async fn a_silent_stream_times_out() {
    use crate::error::ErrorKind;
    use std::time::Duration;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((mut sock, _)) = listener.accept().await {
            let mut tmp = [0u8; 2048];
            let _ = sock.read(&mut tmp).await;
            let _ = sock
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\nb\r\ndata: one\n\n\r\n",
                )
                .await;
            open.push(sock);
        }
    });
    let http = reqwest::Client::new();
    let limit = Duration::from_millis(300);
    let resp = super::send_with_retry(limit, || http.get(&url))
        .await
        .unwrap();
    let mut seen = Vec::new();
    let err = super::for_each_sse(resp, limit, |_, data| {
        seen.push(data.to_string());
        Ok(true)
    })
    .await
    .unwrap_err();
    assert_eq!(seen, vec!["one"]);
    assert_eq!(err.kind, ErrorKind::Network);
}

#[tokio::test]
async fn models_without_tool_support_use_text_calls() {
    let (base, seen) = serve(vec![(
        "/chat/completions",
        "text/event-stream",
        concat!(
            "data: {\"error\":{\"code\":400,\"message\":\"m does not support tools\"}}\n\n",
            "data: [DONE]\n\n"
        )
        .into(),
    )])
    .await;
    let (res, events) = run(ProviderKind::OpenaiCompat, &base, "m").await;
    assert!(super::text_tools::rejects_tools(&res.unwrap_err().message));
    assert_eq!(events, vec![StreamEvent::NoTools]);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].body["tools"].is_array());
    assert!(seen[1].body.get("tools").is_none());
    let system = seen[1].body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("<tool_call>") && system.contains("read_file"));
}

#[tokio::test]
async fn text_calls_arrive_as_real_tool_calls() {
    let (base, _) = serve(vec![(
        "/chat/completions",
        "text/event-stream",
        concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Looking. <tool_call>{\\\"name\\\": \\\"read_file\\\", \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"\\\"arguments\\\": {\\\"path\\\": \\\"a.rs\\\"}}</tool_call>\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        )
        .into(),
    )])
    .await;
    let req = ChatRequest {
        text_tools: true,
        ..request("m")
    };
    let (res, events) = run_request(ProviderKind::OpenaiCompat, &base, &req).await;
    res.unwrap();
    assert_eq!(events[0], StreamEvent::Text("Looking. ".into()));
    assert!(matches!(&events[1], StreamEvent::ToolStart { name, .. } if name == "read_file"));
    assert!(
        matches!(&events[2], StreamEvent::ToolEnd { input, .. } if *input == json!({"path": "a.rs"}))
    );
    assert_eq!(events.last(), Some(&StreamEvent::Stop(StopReason::ToolUse)));
}
