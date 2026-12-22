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

#[cfg(test)]
mod tests {
    #[test]
    fn counts_changes() {
        let d = super::diff("a\nb\nc\n", "a\nB\nc\nd\n");
        assert_eq!((d.added, d.removed), (2, 1));
        assert!(d.lines[0].text.starts_with("@@"));
    }
}
