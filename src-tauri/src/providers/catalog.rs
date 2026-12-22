use crate::domain::Effort;

const ALL: &[Effort] = &[
    Effort::Off,
    Effort::Low,
    Effort::Medium,
    Effort::High,
    Effort::Max,
];
const NO_OFF: &[Effort] = &[Effort::Low, Effort::Medium, Effort::High, Effort::Max];
const BUDGETED: &[Effort] = &[Effort::Off, Effort::Low, Effort::Medium, Effort::High];
const LMH: &[Effort] = &[Effort::Low, Effort::Medium, Effort::High];
const ON_OFF: &[Effort] = &[Effort::Off, Effort::Medium];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaudeThinking {
    AlwaysOn,
    BetweenTools,
    Adaptive,
    Budget,
}

fn claude_version(model: &str) -> Option<(&'static str, u32)> {
    let m = model.to_ascii_lowercase();
    let family = ["opus", "sonnet", "haiku", "fable", "mythos"]
        .into_iter()
        .find(|f| m.contains(f))?;
    let after = &m[m.find(family)? + family.len()..];
    let mut numbers = after
        .split(['-', '.', '@', ':'])
        .filter(|s| !s.is_empty())
        .map_while(|s| s.parse::<u32>().ok().filter(|_| s.len() <= 2));
    let Some(major) = numbers.next() else {
        return Some((family, 0));
    };
    Some((family, major * 100 + numbers.next().unwrap_or(0)))
}

pub fn claude_thinking(model: &str) -> ClaudeThinking {
    match claude_version(model) {
        Some(("fable" | "mythos", _)) => ClaudeThinking::AlwaysOn,
        Some(("sonnet", 505)) => ClaudeThinking::BetweenTools,
        Some(("opus" | "sonnet", v)) if v >= 505 => ClaudeThinking::AlwaysOn,
        Some(("haiku", v)) if v >= 600 => ClaudeThinking::AlwaysOn,
        Some(("haiku", v)) if v >= 500 => ClaudeThinking::Adaptive,
        Some(("opus" | "sonnet", v)) if v >= 406 => ClaudeThinking::Adaptive,
        _ => ClaudeThinking::Budget,
    }
}

pub fn claude_efforts(model: &str) -> Vec<Effort> {
    let mut out = match claude_thinking(model) {
        ClaudeThinking::AlwaysOn => NO_OFF.to_vec(),
        ClaudeThinking::BetweenTools | ClaudeThinking::Adaptive => ALL.to_vec(),
        ClaudeThinking::Budget => return BUDGETED.to_vec(),
    };
    if claude_version(model).is_none_or(|(_, v)| v != 406) {
        out.insert(out.len() - 1, Effort::Xhigh);
    }
    out
}

pub fn claude_supports_fallbacks(model: &str) -> bool {
    match claude_version(model) {
        Some(("opus", v)) => v >= 500,
        Some(("sonnet", v)) => v >= 505,
        Some(("fable", v)) => v >= 501,
        _ => false,
    }
}

pub fn claude_binds_thinking(model: &str) -> bool {
    match claude_version(model) {
        Some(("opus" | "sonnet" | "haiku", v)) => v >= 505,
        Some((_, v)) => v >= 501,
        None => false,
    }
}

pub fn claude_context(model: &str) -> i64 {
    match claude_version(model) {
        Some((_, v)) if (1..406).contains(&v) => 200_000,
        _ if model.contains("-3-") => 200_000,
        _ => 1_000_000,
    }
}

pub fn is_plan(kind: crate::domain::ProviderKind) -> bool {
    matches!(
        kind,
        crate::domain::ProviderKind::ClaudeCode | crate::domain::ProviderKind::Codex
    )
}

pub fn openai_is_reasoning(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.starts_with('o') && m.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
        || m.starts_with("gpt-5")
        || m.starts_with("gpt-6")
        || m.contains("codex")
}

pub fn openai_is_chat_model(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    let excluded = [
        "embedding",
        "tts",
        "whisper",
        "dall-e",
        "image",
        "audio",
        "realtime",
        "moderation",
        "transcribe",
        "search",
        "davinci",
        "babbage",
        "sora",
    ];
    (m.starts_with("gpt-") || m.starts_with("chatgpt") || openai_is_reasoning(&m))
        && !excluded.iter().any(|x| m.contains(x))
}

pub fn openai_efforts(model: &str) -> Vec<Effort> {
    if openai_is_reasoning(model) {
        LMH.to_vec()
    } else {
        vec![Effort::Off]
    }
}

pub fn gemini_uses_budget(model: &str) -> bool {
    model.contains("gemini-2")
}

pub fn gemini_efforts(model: &str, thinking: bool) -> Vec<Effort> {
    if !thinking {
        vec![Effort::Off]
    } else if gemini_uses_budget(model) {
        if model.contains("pro") {
            NO_OFF.to_vec()
        } else {
            ALL.to_vec()
        }
    } else {
        vec![Effort::Low, Effort::High]
    }
}

pub fn ollama_efforts(model: &str, thinking: bool) -> Vec<Effort> {
    if !thinking {
        vec![Effort::Off]
    } else if model.starts_with("gpt-oss") {
        vec![Effort::Low, Effort::Medium, Effort::High]
    } else {
        ON_OFF.to_vec()
    }
}

pub fn clamp_effort(requested: Effort, allowed: &[Effort]) -> Effort {
    if allowed.is_empty() || allowed.contains(&requested) {
        return requested;
    }
    *allowed
        .iter()
        .min_by_key(|e| (**e as i32 - requested as i32).abs())
        .unwrap_or(&requested)
}

pub fn pretty_label(id: &str) -> String {
    if let Some(rest) = id.strip_prefix("claude-") {
        let mut words: Vec<String> = Vec::new();
        let mut version: Vec<&str> = Vec::new();
        for part in rest.split('-') {
            if part.chars().all(|c| c.is_ascii_digit()) && part.len() <= 2 {
                version.push(part);
            } else if part.len() == 8 && part.chars().all(|c| c.is_ascii_digit()) {
            } else {
                let mut c = part.chars();
                words.push(
                    c.next()
                        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                        .unwrap_or_default(),
                );
            }
        }
        let v = version.join(".");
        return format!(
            "Claude {}{}",
            words.join(" "),
            if v.is_empty() {
                String::new()
            } else {
                format!(" {v}")
            }
        );
    }
    id.replace(':', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(pretty_label("claude-sonnet-5-5"), "Claude Sonnet 5.5");
        assert_eq!(pretty_label("claude-opus-5"), "Claude Opus 5");
        assert_eq!(
            pretty_label("claude-haiku-4-5-20251001"),
            "Claude Haiku 4.5"
        );
        assert_eq!(pretty_label("qwen3.5:9b"), "qwen3.5 9b");
    }

    #[test]
    fn claude_modes() {
        assert_eq!(claude_thinking("claude-opus-5-5"), ClaudeThinking::AlwaysOn);
        assert_eq!(
            claude_thinking("claude-fable-5-1"),
            ClaudeThinking::AlwaysOn
        );
        assert_eq!(
            claude_thinking("claude-sonnet-5-5"),
            ClaudeThinking::BetweenTools
        );
        assert_eq!(
            claude_thinking("claude-haiku-5-5"),
            ClaudeThinking::Adaptive
        );
        assert_eq!(claude_thinking("claude-opus-4-6"), ClaudeThinking::Adaptive);
        assert_eq!(claude_thinking("claude-haiku-4-5"), ClaudeThinking::Budget);
        for id in ["claude-opus-5-6", "claude-sonnet-5-6", "claude-fable-5-2"] {
            assert_eq!(claude_thinking(id), ClaudeThinking::AlwaysOn, "{id}");
            assert!(claude_supports_fallbacks(id) && claude_binds_thinking(id));
            assert!(!claude_efforts(id).contains(&Effort::Off));
            assert!(claude_efforts(id).contains(&Effort::Xhigh));
        }
        for id in [
            "claude-3-haiku-20240307",
            "claude-opus-4-20250514",
            "claude-haiku-4-5-20251001",
        ] {
            assert_eq!(claude_thinking(id), ClaudeThinking::Budget, "{id}");
            assert_eq!(claude_context(id), 200_000, "{id}");
        }
        assert_eq!(claude_context("claude-opus-4-6"), 1_000_000);
        assert!(!claude_efforts("claude-opus-4-6").contains(&Effort::Xhigh));
        assert!(!claude_supports_fallbacks("claude-haiku-5-5"));
        assert!(!claude_binds_thinking("claude-opus-5"));
    }

    #[test]
    fn clamps_to_nearest() {
        assert_eq!(clamp_effort(Effort::Off, NO_OFF), Effort::Low);
        assert_eq!(clamp_effort(Effort::Max, LMH), Effort::High);
        assert_eq!(
            clamp_effort(Effort::Medium, &[Effort::Low, Effort::High]),
            Effort::Low
        );
    }

    #[test]
    fn openai_classification() {
        assert!(openai_is_reasoning("o3"));
        assert!(openai_is_reasoning("gpt-5.1"));
        assert!(!openai_is_reasoning("gpt-4o"));
        assert!(openai_is_chat_model("gpt-4o-mini"));
        assert!(!openai_is_chat_model("text-embedding-3-small"));
        assert!(!openai_is_chat_model("gpt-4o-mini-tts"));
    }
}
