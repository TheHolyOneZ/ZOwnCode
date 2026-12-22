use std::time::Duration;

use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};

use super::{ChatRequest, ProviderConfig, anthropic, gemini, openai_responses, send_with_retry};
use crate::domain::{ProviderKind, SearchResult};
use crate::error::{AppError, AppResult};

const LIMIT: Duration = Duration::from_secs(90);
const SEARCHES: u32 = 3;

pub fn has_own(kind: ProviderKind) -> bool {
    matches!(
        kind,
        ProviderKind::Anthropic | ProviderKind::Openai | ProviderKind::Gemini
    )
}

#[derive(Debug, Default)]
pub struct Found {
    pub answer: String,
    pub results: Vec<SearchResult>,
}

impl Found {
    fn add(&mut self, url: &str, title: &str, date: Option<&str>) -> &mut SearchResult {
        let at = match self.results.iter().position(|r| r.url == url) {
            Some(at) => at,
            None => {
                self.results.push(SearchResult {
                    title: title.trim().to_string(),
                    url: url.to_string(),
                    snippet: None,
                    date: date.map(str::to_owned),
                });
                self.results.len() - 1
            }
        };
        let r = &mut self.results[at];
        if r.title.is_empty() {
            r.title = title.trim().to_string();
        }
        r
    }

    fn quote(&mut self, url: &str, title: &str, text: Option<&str>) {
        let r = self.add(url, title, None);
        if r.snippet.is_none() {
            r.snippet = text
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned);
        }
    }
}

async fn ask(make: impl Fn() -> RequestBuilder) -> AppResult<Value> {
    let res = send_with_retry(LIMIT, make).await?;
    tokio::time::timeout(LIMIT, res.json::<Value>())
        .await
        .map_err(|_| AppError::network("The web search took too long."))?
        .map_err(|e| AppError::provider(format!("The search reply could not be read: {e}")))
}

pub async fn own(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    site: Option<&str>,
) -> AppResult<Found> {
    let key = cfg
        .api_key
        .clone()
        .ok_or_else(|| AppError::provider("Add an API key in Settings → Providers."))?;
    match cfg.kind {
        ProviderKind::Anthropic => {
            let mut body = anthropic::side_body(req);
            let mut tool = json!({
                "type": "web_search_20250305", "name": "web_search", "max_uses": SEARCHES
            });
            if let Some(site) = site {
                tool["allowed_domains"] = json!([site]);
            }
            body["tools"] = json!([tool]);
            let url = cfg.url("v1/messages");
            let v = ask(|| {
                cfg.with_headers(
                    http.post(&url)
                        .header("x-api-key", &key)
                        .header("anthropic-version", anthropic::VERSION)
                        .json(&body),
                )
            })
            .await?;
            read_anthropic(&v)
        }
        ProviderKind::Openai => {
            let mut body = openai_responses::build_body(req);
            let mut tool = json!({ "type": "web_search", "search_context_size": "low" });
            if let Some(site) = site {
                tool["filters"] = json!({ "allowed_domains": [site] });
            }
            body["stream"] = json!(false);
            body["tools"] = json!([tool]);
            body["include"] = json!(["web_search_call.action.sources"]);
            let url = cfg.url("responses");
            let v = ask(|| cfg.with_headers(http.post(&url).bearer_auth(&key).json(&body))).await?;
            Ok(read_openai(&v))
        }
        ProviderKind::Gemini => {
            let mut body = gemini::build_body(req);
            body["tools"] = json!([{ "google_search": {} }]);
            let url = cfg.url(&format!(
                "{}:generateContent",
                gemini::model_path(&req.model)
            ));
            let v = ask(|| {
                cfg.with_headers(http.post(&url).header("x-goog-api-key", &key).json(&body))
            })
            .await?;
            Ok(read_gemini(&v))
        }
        _ => Err(AppError::invalid("This provider has no web search.")),
    }
}

fn each<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    v[key].as_array().into_iter().flatten()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

fn read_anthropic(v: &Value) -> AppResult<Found> {
    let mut found = Found::default();
    let mut failed = None;
    for block in each(v, "content") {
        match text(block, "type") {
            "web_search_tool_result" => {
                if let Some(code) = block["content"]["error_code"].as_str() {
                    failed = Some(code.to_string());
                }
                for r in each(block, "content").filter(|r| r["type"] == "web_search_result") {
                    found.add(text(r, "url"), text(r, "title"), r["page_age"].as_str());
                }
            }
            "text" => {
                found.answer.push_str(text(block, "text"));
                for c in each(block, "citations") {
                    if let Some(url) = c["url"].as_str() {
                        found.quote(url, text(c, "title"), c["cited_text"].as_str());
                    }
                }
            }
            _ => {}
        }
    }
    match failed {
        Some(code) if found.results.is_empty() => Err(AppError::provider(match code.as_str() {
            "too_many_requests" => "Too many web searches right now. Try again shortly.".into(),
            "query_too_long" => "The search query is too long.".into(),
            _ => format!("The web search failed ({code})."),
        })),
        _ => Ok(found),
    }
}

fn read_openai(v: &Value) -> Found {
    let mut found = Found::default();
    for item in each(v, "output") {
        for part in each(item, "content") {
            found.answer.push_str(text(part, "text"));
            for a in each(part, "annotations").filter(|a| a["type"] == "url_citation") {
                found.quote(text(a, "url"), text(a, "title"), None);
            }
        }
    }
    for item in each(v, "output").filter(|i| i["type"] == "web_search_call") {
        for s in each(&item["action"], "sources") {
            if let Some(url) = s["url"].as_str() {
                found.add(url, text(s, "title"), None);
            }
        }
    }
    found
}

fn read_gemini(v: &Value) -> Found {
    let mut found = Found::default();
    let reply = &v["candidates"][0];
    for part in each(&reply["content"], "parts").filter(|p| p["thought"] != true) {
        found.answer.push_str(text(part, "text"));
    }
    let about = &reply["groundingMetadata"];
    let chunks: Vec<&Value> = each(about, "groundingChunks").map(|c| &c["web"]).collect();
    for support in each(about, "groundingSupports") {
        for i in each(support, "groundingChunkIndices").filter_map(Value::as_u64) {
            if let Some(web) = chunks.get(i as usize) {
                let said = support["segment"]["text"].as_str();
                found.quote(text(web, "uri"), text(web, "title"), said);
            }
        }
    }
    for web in chunks {
        if let Some(url) = web["uri"].as_str() {
            found.add(url, text(web, "title"), None);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_claude_results() {
        let v = json!({"content": [
            {"type": "text", "text": "I'll look."},
            {"type": "server_tool_use", "id": "s", "name": "web_search", "input": {"query": "q"}},
            {"type": "web_search_tool_result", "tool_use_id": "s", "content": [
                {"type": "web_search_result", "url": "https://a.dev", "title": "A", "page_age": "May 1, 2026", "encrypted_content": "x"},
                {"type": "web_search_result", "url": "https://b.dev", "title": "B", "encrypted_content": "x"}
            ]},
            {"type": "text", "text": " It is 7.", "citations": [
                {"type": "web_search_result_location", "url": "https://b.dev", "title": "B", "cited_text": "version 7"}
            ]}
        ]});
        let f = read_anthropic(&v).unwrap();
        assert_eq!(f.answer, "I'll look. It is 7.");
        assert_eq!(f.results.len(), 2);
        assert_eq!(f.results[0].date.as_deref(), Some("May 1, 2026"));
        assert_eq!(f.results[1].snippet.as_deref(), Some("version 7"));
        let v = json!({"content": [{"type": "web_search_tool_result", "content":
            {"type": "web_search_tool_result_error", "error_code": "unavailable"}}]});
        assert!(
            read_anthropic(&v)
                .unwrap_err()
                .message
                .contains("unavailable")
        );
    }

    #[test]
    fn reads_openai_results() {
        let v = json!({"output": [
            {"type": "web_search_call", "action": {"type": "search", "query": "q", "sources": [
                {"type": "url", "url": "https://a.dev"}, {"type": "url", "url": "https://b.dev"}, {"type": "api", "name": "weather"}
            ]}},
            {"type": "message", "content": [{"type": "output_text", "text": "Seven.", "annotations": [
                {"type": "url_citation", "url": "https://b.dev", "title": "B"}
            ]}]}
        ]});
        let f = read_openai(&v);
        assert_eq!(f.answer, "Seven.");
        let urls: Vec<_> = f
            .results
            .iter()
            .map(|r| (r.url.as_str(), r.title.as_str()))
            .collect();
        assert_eq!(urls, [("https://b.dev", "B"), ("https://a.dev", "")]);
    }

    #[test]
    fn reads_gemini_results() {
        let v = json!({"candidates": [{
            "content": {"parts": [{"text": "hm", "thought": true}, {"text": "Seven."}]},
            "groundingMetadata": {
                "groundingChunks": [{"web": {"uri": "https://a", "title": "a.dev"}}, {"web": {"uri": "https://b", "title": "b.dev"}}],
                "groundingSupports": [{"segment": {"text": "Seven."}, "groundingChunkIndices": [1]}]
            }
        }]});
        let f = read_gemini(&v);
        assert_eq!(f.answer, "Seven.");
        assert_eq!(f.results[0].title, "b.dev");
        assert_eq!(f.results[0].snippet.as_deref(), Some("Seven."));
        assert_eq!(f.results.len(), 2);
    }
}
