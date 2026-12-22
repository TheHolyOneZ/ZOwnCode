use std::collections::HashSet;

use super::compact::estimate_tokens;
use super::context::CHECK_TAG;
use crate::providers::{WireMessage, WirePart};

const KEEP_RECENT: usize = 4;
const WORTH_REMOVING: usize = 600;

fn limit(window: usize, reply: usize) -> usize {
    let share = if window < 100_000 { 75 } else { 85 };
    window * share / 100 - reply.min(window / 4)
}

pub fn compacts_at(context_window: i64, max_output: u32) -> usize {
    limit(context_window.max(8_000) as usize, max_output as usize / 2)
}

pub struct Budget {
    window: usize,
    reply: usize,
    bias: i64,
    removed: HashSet<String>,
}

impl Budget {
    pub fn new(context_window: i64, max_output: u32) -> Self {
        Self {
            window: context_window.max(8_000) as usize,
            reply: max_output as usize / 2,
            bias: 0,
            removed: HashSet::new(),
        }
    }

    pub fn learn(&mut self, estimated: usize, actual: u64) {
        if actual > 0 {
            self.bias = actual as i64 - estimated as i64;
        }
    }

    fn tokens(&self, system: &str, wire: &[WireMessage]) -> usize {
        let raw = estimate_tokens(system, wire) as i64;
        (raw + self.bias).max(raw / 2) as usize
    }

    pub fn is_over(&self, system: &str, wire: &[WireMessage]) -> bool {
        self.tokens(system, wire) > limit(self.window, self.reply)
    }

    pub fn shrink(&mut self, system: &str, wire: &mut [WireMessage], force: bool) -> bool {
        for part in wire.iter_mut().flat_map(|m| &mut m.parts) {
            clear(part, &self.removed);
        }
        if !force && !self.is_over(system, wire) {
            return false;
        }
        let candidates: Vec<(String, usize)> = wire
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                WirePart::ToolResult {
                    call_id, content, ..
                } => Some((call_id.clone(), content.len())),
                WirePart::Text(t) => check_id(t).map(|id| (id.to_string(), t.len())),
                _ => None,
            })
            .collect();
        let spare = candidates.len().saturating_sub(KEEP_RECENT);
        let now = self.tokens(system, wire);
        let goal = if force { now / 2 } else { self.window / 2 };
        let mut left = now;
        let mut fresh = HashSet::new();
        for (id, len) in candidates.into_iter().take(spare) {
            if left <= goal {
                break;
            }
            if len < WORTH_REMOVING || self.removed.contains(&id) {
                continue;
            }
            left = left.saturating_sub(len / 4);
            fresh.insert(id);
        }
        if fresh.is_empty() {
            return false;
        }
        for part in wire.iter_mut().flat_map(|m| &mut m.parts) {
            clear(part, &fresh);
        }
        self.removed.extend(fresh);
        true
    }
}

fn check_id(text: &str) -> Option<&str> {
    text.strip_prefix(CHECK_TAG)?.split('"').next()
}

fn clear(part: &mut WirePart, ids: &HashSet<String>) {
    if let WirePart::Text(text) = part {
        if check_id(text).is_some_and(|id| ids.contains(id)) {
            let head = text.lines().next().unwrap_or_default();
            *text = format!("{head}\n[Output removed to free up space.]\n</check>");
        }
        return;
    }
    if let WirePart::ToolResult {
        call_id,
        name,
        content,
        ..
    } = part
        && ids.contains(call_id)
    {
        *content =
            format!("[Output removed to free up space. Call {name} again if you still need it.]");
    }
}

pub fn is_overflow(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    [
        "context_length_exceeded",
        "maximum context length",
        "context length",
        "context window",
        "prompt is too long",
        "too many tokens",
        "input token count",
        "exceeds the available context",
    ]
    .iter()
    .any(|k| m.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::WireRole;

    fn result(id: usize, len: usize) -> WireMessage {
        WireMessage {
            role: WireRole::User,
            parts: vec![WirePart::ToolResult {
                call_id: id.to_string(),
                name: "read_file".into(),
                content: "x".repeat(len),
                is_error: false,
            }],
        }
    }

    fn cleared(wire: &[WireMessage]) -> usize {
        wire.iter()
            .flat_map(|m| &m.parts)
            .filter(|p| matches!(p, WirePart::ToolResult { content, .. } if content.starts_with("[Output removed")))
            .count()
    }

    #[test]
    fn old_results_go_first_and_recent_ones_stay() {
        let mut budget = Budget::new(32_000, 8_000);
        let build = |n: usize| (0..n).map(|i| result(i, 12_000)).collect::<Vec<_>>();
        let mut small = build(3);
        assert!(!budget.shrink("", &mut small, false));
        let mut big = build(12);
        assert!(budget.is_over("", &big));
        assert!(budget.shrink("", &mut big, false));
        assert!(!budget.is_over("", &big));
        let first = cleared(&big);
        assert!((1..=8).contains(&first));
        assert!(
            matches!(&big[11].parts[0], WirePart::ToolResult { content, .. } if content.len() == 12_000)
        );
        let mut next = build(12);
        budget.shrink("", &mut next, false);
        assert_eq!(cleared(&next), first);
    }

    #[test]
    fn force_shrinks_below_the_limit_too() {
        let mut budget = Budget::new(1_000_000, 8_000);
        let mut wire: Vec<_> = (0..10).map(|i| result(i, 12_000)).collect();
        assert!(!budget.shrink("", &mut wire, false));
        assert!(budget.shrink("", &mut wire, true));
        assert!(cleared(&wire) >= 5);
    }

    #[test]
    fn learns_from_real_token_counts() {
        let mut budget = Budget::new(32_000, 8_000);
        let wire: Vec<_> = (0..5).map(|i| result(i, 12_000)).collect();
        assert!(!budget.is_over("", &wire));
        budget.learn(10_000, 20_000);
        assert!(budget.is_over("", &wire));
    }

    #[test]
    fn leaves_room_for_the_reply() {
        let over = |tokens: usize, window: i64, reply: u32| {
            Budget::new(window, reply).is_over("", &[result(0, tokens * 4)])
        };
        assert!(!over(10_000, 32_768, 8_000));
        assert!(over(22_000, 32_768, 8_000));
        assert!(!over(100_000, 1_000_000, 64_000));
    }

    #[test]
    fn recognizes_overflow_errors() {
        assert!(is_overflow(
            "400 This model's maximum context length is 8192 tokens"
        ));
        assert!(is_overflow("Anthropic: prompt is too long: 210000 tokens"));
        assert!(!is_overflow("401 invalid api key"));
    }
}
