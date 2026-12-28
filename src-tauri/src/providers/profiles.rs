use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

use super::{ProviderConfig, catalog};
use crate::domain::{Effort, ModelCaps, ModelInfo, ModelPrice, ProviderKind};

#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "c")]
    pub context: i64,
    #[serde(rename = "o", default)]
    pub output: i64,
    #[serde(rename = "t", default)]
    pub tools: bool,
    #[serde(rename = "v", default)]
    pub vision: bool,
    #[serde(rename = "r")]
    pub reasoning: Option<Vec<String>>,
    #[serde(rename = "p", default)]
    price: Vec<Option<f64>>,
    #[serde(rename = "x", default)]
    tiers: Vec<Vec<Option<f64>>>,
    #[serde(skip)]
    rates: std::sync::OnceLock<Option<Rates>>,
    #[serde(rename = "w")]
    open: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rates {
    pub usual: ModelPrice,
    pub beyond: Vec<(u64, ModelPrice)>,
}

impl Rates {
    pub fn at(&self, prompt: u64) -> &ModelPrice {
        self.beyond
            .iter()
            .rev()
            .find(|(from, _)| prompt > *from)
            .map_or(&self.usual, |(_, p)| p)
    }
}

fn price_from(list: &[Option<f64>]) -> Option<ModelPrice> {
    let at = |i: usize| list.get(i).copied().flatten();
    Some(ModelPrice {
        input: at(0)?,
        output: at(1)?,
        cache_read: at(2),
        cache_write: at(3),
    })
}

#[derive(Deserialize)]
struct Snapshot {
    providers: HashMap<String, HashMap<String, Profile>>,
}

static SNAPSHOT: LazyLock<Snapshot> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/models.json")).unwrap_or_else(|e| {
        log::error!("the bundled model list is unreadable: {e}");
        Snapshot {
            providers: HashMap::new(),
        }
    })
});

static OPEN: LazyLock<HashMap<&'static str, &'static Profile>> = LazyLock::new(|| {
    let mut out: HashMap<&str, &Profile> = HashMap::new();
    for p in SNAPSHOT.providers.values().flat_map(HashMap::values) {
        if let Some(name) = &p.open {
            out.entry(name.as_str())
                .and_modify(|old| {
                    if (p.context, &p.name) > (old.context, &old.name) {
                        *old = p;
                    }
                })
                .or_insert(p);
        }
    }
    out
});

impl Profile {
    fn price(&self) -> Option<ModelPrice> {
        price_from(&self.price)
    }

    pub fn rates(&self) -> Option<&Rates> {
        self.rates
            .get_or_init(|| {
                let beyond = self
                    .tiers
                    .iter()
                    .filter_map(|t| Some(((*t.first()?)? as u64, price_from(t.get(1..)?)?)))
                    .collect();
                Some(Rates {
                    usual: self.price()?,
                    beyond,
                })
            })
            .as_ref()
    }
}

pub fn vendor(cfg: &ProviderConfig) -> Option<&'static str> {
    let host = url::Url::parse(&cfg.base_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    const HOSTS: &[(&str, &str)] = &[
        ("openrouter.ai", "openrouter"),
        ("groq.com", "groq"),
        ("deepseek.com", "deepseek"),
        ("mistral.ai", "mistral"),
        ("x.ai", "xai"),
        ("together.xyz", "togetherai"),
        ("together.ai", "togetherai"),
        ("cerebras.ai", "cerebras"),
        ("fireworks.ai", "fireworks-ai"),
        ("moonshot.ai", "moonshotai"),
        ("moonshot.cn", "moonshotai"),
        ("z.ai", "zai"),
        ("minimax.io", "minimax"),
        ("aliyuncs.com", "alibaba"),
        ("cohere.ai", "cohere"),
        ("cohere.com", "cohere"),
        ("huggingface.co", "huggingface"),
        ("deepinfra.com", "deepinfra"),
        ("nvidia.com", "nvidia"),
        ("perplexity.ai", "perplexity"),
        ("ollama.com", "ollama-cloud"),
        ("anthropic.com", "anthropic"),
        ("openai.com", "openai"),
        ("googleapis.com", "google"),
    ];
    HOSTS
        .iter()
        .find(|(suffix, _)| host == *suffix || host.ends_with(&format!(".{suffix}")))
        .map(|(_, v)| *v)
        .or(match cfg.kind {
            ProviderKind::Anthropic => Some("anthropic"),
            ProviderKind::Openai => Some("openai"),
            ProviderKind::Gemini => Some("google"),
            _ => None,
        })
}

fn undated(id: &str) -> &str {
    match id.rsplit_once('-') {
        Some((head, tail)) if tail.len() == 8 && tail.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => id,
    }
}

pub fn exact(vendor: &str, model: &str) -> Option<&'static Profile> {
    let list = SNAPSHOT.providers.get(vendor)?;
    list.get(model).or_else(|| list.get(undated(model)))
}

pub fn similar(model: &str) -> Option<&'static Profile> {
    let name = model.rsplit('/').next()?.to_ascii_lowercase();
    let name = name.split(':').next()?;
    let trimmed = [
        ".gguf", "-gguf", "-awq", "-gptq", "-fp8", "-mlx", "-4bit", "-8bit",
    ]
    .iter()
    .fold(name, |n, s| n.strip_suffix(s).unwrap_or(n));
    OPEN.get(trimmed).copied()
}

pub fn find(cfg: &ProviderConfig, model: &str) -> Option<&'static Profile> {
    vendor(cfg)
        .and_then(|v| exact(v, model))
        .or_else(|| similar(model))
}

pub fn levels_to_efforts(levels: &[String]) -> Vec<Effort> {
    let has = |l: &str| levels.iter().any(|x| x == l);
    let mut out = Vec::new();
    if has("none") || has("minimal") || has("toggle") {
        out.push(Effort::Off);
    }
    for (name, effort) in [
        ("low", Effort::Low),
        ("medium", Effort::Medium),
        ("high", Effort::High),
        ("xhigh", Effort::Xhigh),
        ("max", Effort::Max),
    ] {
        if has(name) {
            out.push(effort);
        }
    }
    match out.as_slice() {
        [] => vec![Effort::Medium],
        [Effort::Off] => vec![Effort::Off, Effort::Medium],
        _ => out,
    }
}

pub fn wire_level(levels: &[String], effort: Effort) -> Option<&str> {
    let named = |l: &str| levels.iter().map(String::as_str).find(|x| *x == l);
    match effort {
        Effort::Off => named("none").or_else(|| named("minimal")),
        e => named(e.as_str()),
    }
}

#[derive(Default)]
pub struct Draft {
    pub id: String,
    pub label: Option<String>,
    pub context: Option<i64>,
    pub max_context: Option<i64>,
    pub output: Option<i64>,
    pub tools: Option<bool>,
    pub vision: Option<bool>,
    pub efforts: Option<Vec<Effort>>,
    pub price: Option<ModelPrice>,
}

impl Draft {
    pub fn finish(self, cfg: &ProviderConfig) -> ModelInfo {
        let own = vendor(cfg).and_then(|v| exact(v, &self.id));
        let known = own.or_else(|| similar(&self.id));
        let positive = |n: Option<i64>| n.filter(|n| *n > 0);
        let efforts = self
            .efforts
            .or_else(|| {
                known.map(|p| match &p.reasoning {
                    Some(levels) => levels_to_efforts(levels),
                    None => vec![Effort::Off],
                })
            })
            .unwrap_or_else(|| guess_efforts(&self.id));
        ModelInfo {
            provider_id: cfg.id.clone(),
            provider_kind: cfg.kind,
            label: self
                .label
                .or_else(|| own.map(|p| p.name.clone()))
                .unwrap_or_else(|| catalog::pretty_label(&self.id)),
            context_window: positive(self.context)
                .or_else(|| positive(known.map(|p| p.context)))
                .unwrap_or(32_768),
            max_output: positive(self.output).or_else(|| positive(own.map(|p| p.output))),
            caps: ModelCaps {
                tools: self
                    .tools
                    .or_else(|| known.map(|p| p.tools))
                    .unwrap_or(true),
                thinking: efforts.iter().any(|e| *e != Effort::Off),
                vision: self
                    .vision
                    .or_else(|| known.map(|p| p.vision))
                    .unwrap_or_else(|| guess_vision(&self.id)),
            },
            efforts,
            price: self.price.or_else(|| own.and_then(Profile::price)),
            custom: None,
            favorite: false,
            older: false,
            max_context: positive(self.max_context)
                .or_else(|| positive(self.context))
                .or_else(|| positive(own.map(|p| p.context))),
            model_id: self.id,
        }
    }
}

fn guess_efforts(id: &str) -> Vec<Effort> {
    let lower = id.to_ascii_lowercase();
    let thinks = [
        "-r1",
        "qwq",
        "think",
        "reason",
        "qwen3",
        "gpt-oss",
        "deepseek",
        "magistral",
    ]
    .iter()
    .any(|k| lower.contains(k));
    if thinks {
        vec![Effort::Off, Effort::Low, Effort::Medium, Effort::High]
    } else {
        vec![Effort::Off]
    }
}

fn guess_vision(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    ["vision", "-vl", "pixtral", "llava"]
        .iter()
        .any(|k| lower.contains(k))
}

pub fn per_million(v: &Value) -> Option<f64> {
    v.as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| v.as_f64())
        .filter(|n| *n >= 0.0)
        .map(|n| (n * 1e6 * 1e6).round() / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(kind: ProviderKind, url: &str) -> ProviderConfig {
        ProviderConfig {
            id: "p".into(),
            kind,
            base_url: url.into(),
            api_key: None,
            headers: Vec::new(),
        }
    }

    fn draft(id: &str) -> Draft {
        Draft {
            id: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn vendors_come_from_the_address() {
        let v = |url: &str| vendor(&cfg(ProviderKind::OpenaiCompat, url));
        assert_eq!(v("https://api.groq.com/openai/v1"), Some("groq"));
        assert_eq!(v("https://api.x.ai/v1"), Some("xai"));
        assert_eq!(v("https://api.z.ai/api/paas/v4"), Some("zai"));
        assert_eq!(v("http://localhost:1234/v1"), None);
        assert_eq!(v("https://notgroq.com/v1"), None);
    }

    #[test]
    fn known_models_get_their_real_profile() {
        let c = cfg(ProviderKind::Anthropic, "https://api.anthropic.com");
        let m = draft("claude-opus-5-6").finish(&c);
        assert_eq!(m.context_window, 1_000_000);
        assert_eq!(m.max_output, Some(128_000));
        assert!(m.caps.vision && m.caps.tools && m.caps.thinking);
        let price = m.price.unwrap();
        assert_eq!((price.input, price.output), (4.0, 20.0));
        assert!(!m.efforts.contains(&Effort::Off));
        assert!(m.efforts.contains(&Effort::Xhigh));
    }

    #[test]
    fn live_values_win_and_unknown_models_still_work() {
        let c = cfg(ProviderKind::OpenaiCompat, "http://localhost:8000/v1");
        let m = Draft {
            context: Some(16_384),
            ..draft("my-own-finetune")
        }
        .finish(&c);
        assert_eq!(m.context_window, 16_384);
        assert!(m.caps.tools && !m.caps.thinking && !m.caps.vision);
        assert!(m.price.is_none());
        assert_eq!(draft("something-new").finish(&c).context_window, 32_768);
    }

    #[test]
    fn local_copies_of_open_models_are_recognized_without_a_price() {
        let c = cfg(ProviderKind::OpenaiCompat, "http://localhost:8000/v1");
        let name = OPEN
            .iter()
            .find(|(_, p)| p.tools && !p.price.is_empty())
            .map(|(n, _)| *n)
            .unwrap();
        let m = draft(&format!("Some-Org/{}-GGUF", name.to_uppercase())).finish(&c);
        assert_eq!(m.context_window, OPEN[name].context);
        assert!(m.price.is_none());
        assert!(m.max_output.is_none());
    }

    #[test]
    fn effort_levels_round_trip() {
        let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            levels_to_efforts(&l(&["toggle", "low", "high", "max"])),
            vec![Effort::Off, Effort::Low, Effort::High, Effort::Max]
        );
        assert_eq!(levels_to_efforts(&l(&[])), vec![Effort::Medium]);
        assert_eq!(
            levels_to_efforts(&l(&["toggle"])),
            vec![Effort::Off, Effort::Medium]
        );
        let levels = l(&["minimal", "low", "xhigh"]);
        assert_eq!(wire_level(&levels, Effort::Off), Some("minimal"));
        assert_eq!(wire_level(&levels, Effort::Xhigh), Some("xhigh"));
        assert_eq!(wire_level(&levels, Effort::Medium), None);
    }

    #[test]
    fn prices_are_per_million_tokens() {
        assert_eq!(per_million(&serde_json::json!("0.0000002")), Some(0.2));
        assert_eq!(per_million(&serde_json::json!("-1")), None);
    }
}
