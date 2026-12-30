use similar::{ChangeTag, TextDiff};

use crate::domain::{DiffKind, DiffLine};

#[derive(Default)]
pub struct DiffSummary {
    pub added: u32,
    pub removed: u32,
    pub lines: Vec<DiffLine>,
}

const MAX_LINES: usize = 600;

pub fn diff(old: &str, new: &str) -> DiffSummary {
    let d = TextDiff::from_lines(old, new);
    let mut added = 0;
    let mut removed = 0;
    let mut lines = Vec::new();
    for group in d.grouped_ops(3) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        let old_start = first.old_range().start;
        let new_start = first.new_range().start;
        let old_len = last.old_range().end - old_start;
        let new_len = last.new_range().end - new_start;
        if lines.len() < MAX_LINES {
            lines.push(DiffLine {
                kind: DiffKind::Hunk,
                text: format!(
                    "@@ -{},{} +{},{} @@",
                    old_start + 1,
                    old_len,
                    new_start + 1,
                    new_len
                ),
                old_no: None,
                new_no: None,
            });
        }
        for op in &group {
            for ch in d.iter_changes(op) {
                let text = ch.value().trim_end_matches(['\n', '\r']).to_string();
                let (kind, old_no, new_no) = match ch.tag() {
                    ChangeTag::Equal => (
                        DiffKind::Ctx,
                        ch.old_index().map(|i| i as u32 + 1),
                        ch.new_index().map(|i| i as u32 + 1),
                    ),
                    ChangeTag::Delete => {
                        removed += 1;
                        (DiffKind::Del, ch.old_index().map(|i| i as u32 + 1), None)
                    }
                    ChangeTag::Insert => {
                        added += 1;
                        (DiffKind::Add, None, ch.new_index().map(|i| i as u32 + 1))
                    }
                };
                if lines.len() < MAX_LINES {
                    lines.push(DiffLine {
                        kind,
                        text,
                        old_no,
                        new_no,
                    });
                }
            }
        }
    }
    DiffSummary {
        added,
        removed,
        lines,
    }
}

pub fn take_back(text: &str, at: usize, old: &[String], new: &[String]) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let from = at.checked_sub(1)?;
    let there = lines.get(from..from + new.len())?;
    let bare = |l: &str| l.trim_end_matches(['\n', '\r']).to_string();
    if there.iter().zip(new).any(|(l, n)| bare(l) != *n) {
        return None;
    }
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let closed = |s: &str| s.is_empty() || s.ends_with('\n');
    let mut out: String = lines[..from].concat();
    let rest: String = lines[from + new.len()..].concat();
    if !old.is_empty() && !closed(&out) {
        out.push_str(end);
    }
    let last_open = rest.is_empty() && !closed(there.last().copied().unwrap_or(text));
    out.push_str(&old.join(end));
    if !old.is_empty() && !last_open {
        out.push_str(end);
    }
    out.push_str(&rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_changes() {
        let d = super::diff("a\nb\nc\n", "a\nB\nc\nd\n");
        assert_eq!((d.added, d.removed), (2, 1));
        assert!(d.lines[0].text.starts_with("@@"));
    }
}
