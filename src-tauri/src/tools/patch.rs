use std::collections::HashSet;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::fs::{WritePlan, read_text};
use super::guard::Roots;
use super::{Outcome, diff, spec};
use crate::domain::{FileChange, FileDiff, ToolMeta};
use crate::error::{AppError, AppResult};
use crate::providers::ToolSpec;

const SHAPE: &str = "Send the patch like this:\n*** Begin Patch\n*** Update File: src/a.ts\n@@ function name\n \
unchanged line\n-old line\n+new line\n*** Add File: src/b.ts\n+first line\n*** Delete File: src/c.ts\n*** End Patch";

pub fn spec_def() -> ToolSpec {
    spec(
        "apply_patch",
        "Change several files, or several places, in one step. Everything is applied or nothing. Prefer it over many \
         edit_file calls. Format:\n*** Begin Patch\n*** Update File: path\n@@ optional line that comes before the \
         change, e.g. a function header\n unchanged line (starts with a space)\n-removed line\n+added line\n*** Add \
         File: path\n+every line of the new file\n*** Delete File: path\n*** End Patch\nAfter Update File, a line \
         \"*** Move to: path\" renames it. Give about three unchanged lines around each change so the place is unique.",
        json!({"type": "object", "required": ["patch"], "properties": {
            "patch": {"type": "string"}
        }}),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Keep,
    Drop,
    Add,
}

#[derive(Debug, Default, PartialEq)]
struct Hunk {
    anchors: Vec<String>,
    near: Option<usize>,
    lines: Vec<(Kind, String)>,
    at_end: bool,
}

#[derive(Debug, PartialEq)]
enum Op {
    Add {
        path: String,
        text: String,
    },
    Delete {
        path: String,
    },
    Update {
        path: String,
        to: Option<String>,
        hunks: Vec<Hunk>,
    },
}

fn wrong(message: impl Into<String>) -> AppError {
    AppError::invalid(format!("{}\n\n{SHAPE}", message.into()))
}

fn after<'a>(line: &'a str, lead: &str) -> Option<&'a str> {
    line.strip_prefix(lead).map(str::trim)
}

fn parse(text: &str) -> AppResult<Vec<Op>> {
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let first = lines
        .iter()
        .find(|l| l.starts_with("*** ") || l.starts_with("--- ") || l.starts_with("diff --git"));
    match first {
        Some(l) if l.starts_with("*** ") && !lines.iter().any(|l| l.starts_with("+++ ")) => {
            parse_own(&lines)
        }
        Some(_) => parse_unified(&lines),
        None => Err(wrong("This isn't a patch.")),
    }
}

fn parse_own(lines: &[&str]) -> AppResult<Vec<Op>> {
    let mut ops: Vec<Op> = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        if line.starts_with("*** Begin Patch") || (ops.is_empty() && !line.starts_with("*** ")) {
            continue;
        }
        if line.starts_with("*** End Patch") {
            break;
        }
        if let Some(path) = after(line, "*** Add File:") {
            ops.push(Op::Add {
                path: path.into(),
                text: String::new(),
            });
        } else if let Some(path) = after(line, "*** Delete File:") {
            ops.push(Op::Delete { path: path.into() });
        } else if let Some(path) = after(line, "*** Update File:") {
            ops.push(Op::Update {
                path: path.into(),
                to: None,
                hunks: Vec::new(),
            });
        } else {
            match ops.last_mut() {
                Some(Op::Add { text, .. }) => {
                    let Some(rest) = line.strip_prefix('+') else {
                        if line.trim().is_empty() {
                            continue;
                        }
                        return Err(wrong(format!(
                            "Line {}: every line of an added file starts with +.",
                            n + 1
                        )));
                    };
                    text.push_str(rest);
                    text.push('\n');
                }
                Some(Op::Update { to, hunks, .. }) => {
                    if let Some(path) = after(line, "*** Move to:") {
                        *to = Some(path.into());
                    } else if line.starts_with("*** End of File") {
                        if let Some(h) = hunks.last_mut() {
                            h.at_end = true;
                        }
                    } else {
                        change_line(hunks, line, n)?;
                    }
                }
                _ if line.trim().is_empty() => {}
                _ => {
                    return Err(wrong(format!("Line {} doesn't belong to a file.", n + 1)));
                }
            }
        }
    }
    if ops.is_empty() {
        return Err(wrong("The patch names no files."));
    }
    Ok(ops)
}

fn change_line(hunks: &mut Vec<Hunk>, line: &str, n: usize) -> AppResult<()> {
    if let Some(head) = line.strip_prefix("@@") {
        let anchor = head.trim().trim_end_matches("@@").trim().to_string();
        let fresh = hunks.last().is_none_or(|h| !h.lines.is_empty());
        if fresh {
            hunks.push(Hunk::default());
        }
        if let Some(h) = hunks.last_mut()
            && !anchor.is_empty()
        {
            h.anchors.push(anchor);
        }
        return Ok(());
    }
    if hunks.is_empty() {
        hunks.push(Hunk::default());
    }
    let Some(h) = hunks.last_mut() else {
        return Ok(());
    };
    let (kind, text) = match line.chars().next() {
        None => (Kind::Keep, ""),
        Some(' ') => (Kind::Keep, &line[1..]),
        Some('-') => (Kind::Drop, &line[1..]),
        Some('+') => (Kind::Add, &line[1..]),
        Some('\\') => return Ok(()),
        Some(_) => {
            return Err(wrong(format!(
                "Line {} must start with a space, - or +.",
                n + 1
            )));
        }
    };
    h.lines.push((kind, text.to_string()));
    Ok(())
}

fn parse_unified(lines: &[&str]) -> AppResult<Vec<Op>> {
    static SPOT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@(.*)").unwrap()
    });
    let clean = |p: &str| -> Option<String> {
        let p = p.split('\t').next().unwrap_or(p).trim();
        let p = p.trim_matches('"');
        (p != "/dev/null").then(|| {
            p.strip_prefix("a/")
                .or_else(|| p.strip_prefix("b/"))
                .unwrap_or(p)
                .to_string()
        })
    };
    let mut ops: Vec<Op> = Vec::new();
    let mut n = 0;
    while n < lines.len() {
        let (Some(old), Some(new)) = (
            lines[n].strip_prefix("--- "),
            lines.get(n + 1).and_then(|l| l.strip_prefix("+++ ")),
        ) else {
            n += 1;
            continue;
        };
        n += 2;
        let mut hunks: Vec<Hunk> = Vec::new();
        while let Some(c) = lines.get(n).and_then(|l| SPOT.captures(l)) {
            let count =
                |i: usize| -> usize { c.get(i).map_or(1, |m| m.as_str().parse().unwrap_or(0)) };
            let (mut left, mut right) = (count(2), count(4));
            hunks.push(Hunk {
                near: c[1].parse::<usize>().ok().map(|x| x.saturating_sub(1)),
                ..Hunk::default()
            });
            n += 1;
            while n < lines.len() && (left > 0 || right > 0 || lines[n].starts_with('\\')) {
                let line = lines[n];
                match line.chars().next() {
                    Some('-') => left = left.saturating_sub(1),
                    Some('+') => right = right.saturating_sub(1),
                    Some('\\') => {}
                    _ => {
                        left = left.saturating_sub(1);
                        right = right.saturating_sub(1);
                    }
                }
                change_line(&mut hunks, line, n)?;
                n += 1;
            }
        }
        match (clean(old), clean(new)) {
            (None, Some(path)) => ops.push(Op::Add {
                path,
                text: hunks
                    .iter()
                    .flat_map(|h| &h.lines)
                    .filter(|(k, _)| *k == Kind::Add)
                    .map(|(_, t)| format!("{t}\n"))
                    .collect(),
            }),
            (Some(path), None) => ops.push(Op::Delete { path }),
            (Some(path), Some(to)) => ops.push(Op::Update {
                to: (to != path).then_some(to),
                path,
                hunks,
            }),
            (None, None) => {}
        }
    }
    if ops.is_empty() {
        return Err(wrong("The patch names no files."));
    }
    Ok(ops)
}

fn plainer(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{2018}'..='\u{201b}' => '\'',
            '\u{201c}'..='\u{201f}' => '"',
            '\u{a0}' | '\u{2002}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => ' ',
            c => c,
        })
        .collect()
}

fn same(a: &str, b: &str, loose: u8) -> bool {
    match loose {
        0 => a == b,
        1 => a.trim_end() == b.trim_end(),
        2 => a.trim() == b.trim(),
        _ => plainer(a) == plainer(b),
    }
}

fn places(file: &[String], old: &[&str], from: usize, loose: u8) -> Vec<usize> {
    if old.len() > file.len() {
        return Vec::new();
    }
    (from..=file.len() - old.len())
        .filter(|at| {
            old.iter()
                .zip(&file[*at..])
                .all(|(want, have)| same(want, have, loose))
        })
        .collect()
}

fn find(file: &[String], h: &Hunk, from: usize, path: &str, n: usize) -> AppResult<usize> {
    let mut old: Vec<&str> = h
        .lines
        .iter()
        .filter(|(k, _)| *k != Kind::Add)
        .map(|(_, t)| t.as_str())
        .collect();
    let mut start = from;
    for anchor in &h.anchors {
        let hit = (0..=3)
            .find_map(|loose| {
                (start..file.len())
                    .chain(0..start)
                    .find(|i| same(&file[*i], anchor, loose))
            })
            .or_else(|| (start..file.len()).find(|i| file[*i].contains(anchor.as_str())));
        match hit {
            Some(at) => start = at + 1,
            None if old.is_empty() => {
                return Err(AppError::invalid(format!(
                    "{path}: the line \"{anchor}\" was not found."
                )));
            }
            None => {}
        }
    }
    if old.is_empty() {
        return Ok(if h.anchors.is_empty() {
            h.near.map_or(file.len(), |x| x.min(file.len()))
        } else {
            start
        });
    }
    while h
        .lines
        .last()
        .is_some_and(|(k, t)| *k == Kind::Keep && t.is_empty())
        && old.len() > 1
        && places(file, &old, 0, 3).is_empty()
        && old.last() == Some(&"")
    {
        old.pop();
    }
    for loose in 0..=3 {
        for from in [start, 0] {
            let found = places(file, &old, from, loose);
            match found.as_slice() {
                [] => continue,
                [one] => return Ok(*one),
                many => {
                    if h.at_end
                        && let Some(last) = many.last()
                    {
                        return Ok(*last);
                    }
                    if let Some(near) = h.near {
                        return Ok(many
                            .iter()
                            .copied()
                            .min_by_key(|x| x.abs_diff(near))
                            .unwrap_or(many[0]));
                    }
                    if !h.anchors.is_empty() || (from > 0 && from == start) {
                        return Ok(many[0]);
                    }
                    return Err(AppError::invalid(format!(
                        "{path}: change {n} fits {} places. Add more unchanged lines around it, or an @@ line naming \
                         the function it is in.",
                        many.len()
                    )));
                }
            }
        }
    }
    let shown: String = old
        .iter()
        .take(6)
        .map(|l| format!("  {l}\n"))
        .collect::<String>();
    Err(AppError::invalid(format!(
        "{path}: these lines of change {n} are not in the file. Read the file again and copy them exactly:\n{shown}"
    )))
}

fn update(old: &str, hunks: &[Hunk], path: &str) -> AppResult<String> {
    let crlf = old.contains("\r\n");
    let ended = old.is_empty() || old.ends_with('\n');
    let mut file: Vec<String> = old
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    let mut from = 0;
    for (n, h) in hunks.iter().enumerate() {
        if h.lines.iter().all(|(k, _)| *k == Kind::Keep) {
            continue;
        }
        let mut at = find(&file, h, from, path, n + 1)?;
        let begin = at;
        let mut fresh = Vec::new();
        for (kind, text) in &h.lines {
            match kind {
                Kind::Add => fresh.push(text.clone()),
                Kind::Drop => at += 1,
                Kind::Keep => {
                    if let Some(line) = file.get(at) {
                        fresh.push(line.clone());
                        at += 1;
                    }
                }
            }
        }
        from = begin + fresh.len();
        file.splice(begin..at.min(file.len()), fresh);
    }
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut text = file.join(eol);
    if ended && !file.is_empty() {
        text.push_str(eol);
    }
    Ok(text)
}

#[derive(Debug, Clone)]
pub struct Step {
    pub plan: WritePlan,
    pub change: FileChange,
}

impl Step {
    fn is_stale(&self) -> bool {
        match self.change {
            FileChange::Deleted => {
                read_text(&self.plan.path).ok().as_ref() != self.plan.old.as_ref()
            }
            _ => self.plan.is_stale(),
        }
    }

    pub fn apply(&self) -> AppResult<()> {
        if self.change == FileChange::Deleted {
            std::fs::remove_file(&self.plan.path)?;
        } else {
            self.plan.apply()?;
        }
        Ok(())
    }

    fn undo(&self) {
        let undone = match &self.plan.old {
            Some(old) => crate::util::write_atomic(&self.plan.path, old.as_bytes()),
            None => std::fs::remove_file(&self.plan.path),
        };
        if let Err(e) = undone {
            log::error!("could not take back {}: {e}", self.plan.display);
        }
    }
}

#[derive(Debug, Clone)]
pub struct PatchPlan {
    pub steps: Vec<Step>,
}

impl PatchPlan {
    pub fn meta(&self) -> ToolMeta {
        ToolMeta::Patch {
            files: self
                .steps
                .iter()
                .map(|s| {
                    let new = if s.change == FileChange::Deleted {
                        ""
                    } else {
                        &s.plan.new
                    };
                    let d = diff::diff(s.plan.old.as_deref().unwrap_or(""), new);
                    FileDiff {
                        path: s.plan.display.clone(),
                        change: s.change,
                        added: d.added,
                        removed: d.removed,
                        lines: d.lines,
                        outside: None,
                    }
                })
                .collect(),
        }
    }

    pub fn stale(&self) -> Option<&str> {
        self.steps
            .iter()
            .find(|s| s.is_stale())
            .map(|s| s.plan.display.as_str())
    }

    pub fn apply(&self, mut done: impl FnMut(&Step, Option<Vec<u8>>)) -> AppResult<Outcome> {
        let before: Vec<Option<Vec<u8>>> = self
            .steps
            .iter()
            .map(|s| std::fs::read(&s.plan.path).ok())
            .collect();
        for (n, step) in self.steps.iter().enumerate() {
            if let Err(e) = step.apply() {
                for earlier in self.steps[..n].iter().rev() {
                    earlier.undo();
                }
                return Err(AppError::invalid(format!(
                    "{} could not be changed, so nothing was: {}",
                    step.plan.display, e.message
                )));
            }
        }
        for (step, before) in self.steps.iter().zip(before) {
            done(step, before);
        }
        let meta = self.meta();
        let mut output = String::new();
        if let ToolMeta::Patch { files } = &meta {
            for f in files {
                let word = match f.change {
                    FileChange::Created => "Created",
                    FileChange::Modified => "Updated",
                    FileChange::Deleted => "Deleted",
                };
                output.push_str(&format!(
                    "{word} {} (+{} −{}).\n",
                    f.path, f.added, f.removed
                ));
            }
        }
        Ok(Outcome {
            output: output.trim_end().to_string(),
            meta: Some(meta),
        })
    }
}

pub fn plan(roots: &Roots, input: &Value) -> AppResult<PatchPlan> {
    let text = ["patch", "input", "diff"]
        .iter()
        .find_map(|k| input.get(k).and_then(Value::as_str))
        .or_else(|| input.as_str())
        .ok_or_else(|| wrong("patch is required."))?;
    let mut steps: Vec<Step> = Vec::new();
    let existing = |raw: &str| -> AppResult<(PathBuf, String)> {
        let path = roots.resolve_write(raw)?;
        if !path.is_file() {
            return Err(AppError::not_found(format!("{raw} does not exist.")));
        }
        let text = read_text(&path)?;
        Ok((path, text))
    };
    let step = |path: PathBuf, old: Option<String>, new: String, change: FileChange| Step {
        plan: WritePlan {
            display: roots.display(&path),
            path,
            old,
            new,
        },
        change,
    };
    for op in parse(text)? {
        match op {
            Op::Add { path: raw, text } => {
                let path = roots.resolve_write(&raw)?;
                if path.exists() {
                    return Err(AppError::invalid(format!(
                        "{raw} already exists. Use *** Update File, or write_file to replace it."
                    )));
                }
                steps.push(step(path, None, text, FileChange::Created));
            }
            Op::Delete { path: raw } => {
                let (path, old) = existing(&raw)?;
                steps.push(step(path, Some(old), String::new(), FileChange::Deleted));
            }
            Op::Update {
                path: raw,
                to,
                hunks,
            } => {
                let (path, old) = existing(&raw)?;
                let new = update(&old, &hunks, &raw)?;
                match to {
                    Some(to) => {
                        let target = roots.resolve_write(&to)?;
                        if target.exists() {
                            return Err(AppError::invalid(format!("{to} already exists.")));
                        }
                        steps.push(step(target, None, new, FileChange::Created));
                        steps.push(step(path, Some(old), String::new(), FileChange::Deleted));
                    }
                    None if new == old => {}
                    None => steps.push(step(path, Some(old), new, FileChange::Modified)),
                }
            }
        }
    }
    let mut seen = HashSet::new();
    if let Some(twice) = steps.iter().find(|s| !seen.insert(s.plan.path.clone())) {
        return Err(AppError::invalid(format!(
            "{} appears twice. Put all its changes under one file header.",
            twice.plan.display
        )));
    }
    if steps.is_empty() {
        return Err(wrong("The patch changes nothing."));
    }
    Ok(PatchPlan { steps })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patched(old: &str, patch: &str) -> AppResult<String> {
        match parse(patch)?.remove(0) {
            Op::Update { hunks, path, .. } => update(old, &hunks, &path),
            _ => panic!("not an update"),
        }
    }

    #[test]
    fn changes_several_places_and_keeps_the_rest() {
        let old = "fn a() {\n    one();\n    two();\n}\n\nfn b() {\n    one();\n    two();\n}\n";
        let new = patched(
            old,
            "*** Begin Patch\n*** Update File: x.rs\n@@ fn b() {\n     one();\n-    two();\n+    three();\n*** End Patch",
        )
        .unwrap();
        assert_eq!(
            new,
            "fn a() {\n    one();\n    two();\n}\n\nfn b() {\n    one();\n    three();\n}\n"
        );
        let two = patched(
            "a\nb\nc\nd\ne\n",
            "*** Update File: x\n a\n-b\n+B\n@@\n d\n-e\n+E\n+F",
        )
        .unwrap();
        assert_eq!(two, "a\nB\nc\nd\nE\nF\n");
    }

    #[test]
    fn forgives_spaces_and_quotes_but_not_guesses() {
        let old = "\tlet a = “x”;  \r\n\tlet b = 1;\r\nend";
        let new = patched(
            old,
            "*** Update File: x\n let a = \"x\";\n-let b = 1;\n+\tlet b = 2;",
        )
        .unwrap();
        assert_eq!(new, "\tlet a = “x”;  \r\n\tlet b = 2;\r\nend");
        let twice = patched("x\ny\nx\ny\n", "*** Update File: x\n x\n-y\n+z").unwrap_err();
        assert!(twice.message.contains("fits 2 places"));
        let gone = patched("x\n", "*** Update File: x\n-nope\n+z").unwrap_err();
        assert!(gone.message.contains("not in the file"));
    }

    #[test]
    fn unified_diffs_use_their_line_numbers() {
        let old = "x\ny\nx\ny\nx\ny\n";
        let new = patched(
            old,
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -3,2 +3,3 @@ something\n x\n-y\n+z\n+--- w\n",
        )
        .unwrap();
        assert_eq!(new, "x\ny\nx\nz\n--- w\nx\ny\n");
        let ops = parse("--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,2 @@\n+a\n+b\n--- a/old.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-a\n").unwrap();
        assert_eq!(
            ops,
            vec![
                Op::Add {
                    path: "new.txt".into(),
                    text: "a\nb\n".into()
                },
                Op::Delete {
                    path: "old.txt".into()
                },
            ]
        );
    }

    #[test]
    fn a_whole_patch_is_applied_or_nothing() {
        let dir = std::env::temp_dir().join(format!("zown-patch-{}", crate::util::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dunce::canonicalize(dir).unwrap();
        let roots = Roots {
            write: vec![dir.clone()],
            read: vec![],
        };
        std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(dir.join("c.txt"), "gone\n").unwrap();
        let text = "*** Begin Patch\n*** Update File: a.txt\n*** Move to: sub/b.txt\n one\n-two\n+2\n*** Add File: n.txt\n+hi\n*** Delete File: c.txt\n*** End Patch";
        let p = plan(&roots, &json!({ "patch": text })).unwrap();
        assert_eq!(p.steps.len(), 4);
        let mut saved = Vec::new();
        let out = p
            .apply(|s, before| saved.push((s.plan.display.clone(), before.is_some())))
            .unwrap();
        assert!(out.output.contains("Created sub/b.txt (+2 −0)."));
        assert_eq!(
            std::fs::read_to_string(dir.join("sub/b.txt")).unwrap(),
            "one\n2\n"
        );
        assert!(!dir.join("a.txt").exists() && !dir.join("c.txt").exists());
        assert_eq!(saved.iter().filter(|s| s.1).count(), 2);

        let again = plan(
            &roots,
            &json!({ "patch": "*** Add File: q.txt\n+q\n*** Update File: n.txt\n-hi\n+ho" }),
        )
        .unwrap();
        std::fs::write(dir.join("n.txt"), "changed\n").unwrap();
        assert_eq!(again.stale(), Some("n.txt"));
        std::fs::remove_file(dir.join("n.txt")).unwrap();
        std::fs::create_dir(dir.join("n.txt")).unwrap();
        assert!(again.apply(|_, _| {}).is_err());
        assert!(!dir.join("q.txt").exists());

        for bad in [
            "*** Add File: ../x\n+a",
            "*** Delete File: missing",
            "hello",
            "*** Update File: sub/b.txt\n one\n-2\n+3\n*** Update File: sub/b.txt\n-one\n+1",
        ] {
            assert!(plan(&roots, &json!({ "patch": bad })).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
