use std::path::{Path, PathBuf};

use serde_json::Value;

use super::diff;
use super::guard::Roots;
use super::{Outcome, str_arg};
use crate::domain::ToolMeta;
use crate::error::{AppError, AppResult};

pub const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".next",
    ".venv",
    "__pycache__",
    ".turbo",
    ".cache",
];

pub fn walker(root: &Path, max_depth: Option<usize>) -> ignore::Walk {
    let mut b = ignore::WalkBuilder::new(root);
    b.hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .require_git(false)
        .max_depth(max_depth)
        .filter_entry(|e| {
            let dir = e.file_type().is_some_and(|t| t.is_dir());
            !e.file_name()
                .to_str()
                .is_some_and(|n| n == ".git" || (dir && SKIP_DIRS.contains(&n)))
        });
    b.build()
}

pub fn list_dir(roots: &Roots, input: &Value) -> AppResult<Outcome> {
    let path = roots.resolve_read(str_arg(input, "path").unwrap_or(""))?;
    if !path.is_dir() {
        return Err(AppError::invalid(format!(
            "{} is a file, not a folder",
            roots.display(&path)
        )));
    }
    let depth = input
        .get("depth")
        .and_then(Value::as_u64)
        .unwrap_or(2)
        .clamp(1, 5) as usize;
    let mut entries: Vec<(PathBuf, bool)> = walker(&path, Some(depth))
        .filter_map(Result::ok)
        .filter(|e| e.depth() > 0)
        .map(|e| {
            (
                e.path().to_path_buf(),
                e.file_type().is_some_and(|t| t.is_dir()),
            )
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let total = entries.len();
    let mut out = format!("{}/\n", roots.display(&path));
    for (p, is_dir) in entries.iter().take(500) {
        let rel = p.strip_prefix(&path).unwrap_or(p);
        let level = rel.components().count();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push_str(&"  ".repeat(level));
        out.push_str(&name);
        if *is_dir {
            out.push('/');
        }
        out.push('\n');
    }
    if total > 500 {
        out.push_str(&format!(
            "… {} more entries not shown. List a subfolder to see them.\n",
            total - 500
        ));
    }
    Ok(Outcome {
        output: out,
        meta: Some(ToolMeta::Listing {
            path: roots.display(&path),
            entries: total as u32,
        }),
    })
}

const MAX_READ_BYTES: usize = 120_000;

pub fn read_text(path: &Path) -> AppResult<String> {
    let bytes = std::fs::read(path)?;
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return Err(AppError::invalid(format!(
            "{} looks like a binary file.",
            path.display()
        )));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn read_file(roots: &Roots, input: &Value) -> AppResult<Outcome> {
    let raw = str_arg(input, "path").ok_or_else(|| AppError::invalid("path is required"))?;
    let path = roots.resolve_read(raw)?;
    if path.is_dir() {
        return Err(AppError::invalid(format!(
            "{raw} is a folder. Use list_dir to see its contents."
        )));
    }
    let text = read_text(&path)?;
    let offset = input
        .get("offset")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1) as usize;
    let limit = input
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(2000)
        .clamp(1, 5000) as usize;
    let total_lines = text.lines().count();
    let mut out = String::new();
    let mut shown = 0usize;
    for (i, line) in text.lines().enumerate().skip(offset - 1).take(limit) {
        let line = if line.len() > 2000 {
            format!(
                "{}… [line truncated]",
                &line[..line.floor_char_boundary(2000)]
            )
        } else {
            line.to_string()
        };
        out.push_str(&format!("{:>6}\t{}\n", i + 1, line));
        shown += 1;
        if out.len() > MAX_READ_BYTES {
            out.push_str("… [output truncated; read a smaller range with offset/limit]\n");
            break;
        }
    }
    let end = offset - 1 + shown;
    if end < total_lines && !out.ends_with("limit]\n") {
        out.push_str(&format!(
            "… [{} more lines; continue with offset={}]\n",
            total_lines - end,
            end + 1
        ));
    }
    if text.is_empty() {
        out.push_str("[empty file]\n");
    }
    Ok(Outcome {
        output: out,
        meta: Some(ToolMeta::Read {
            path: roots.display(&path),
            lines: shown as u32,
        }),
    })
}

#[derive(Debug, Clone)]
pub struct WritePlan {
    pub path: PathBuf,
    pub display: String,
    pub old: Option<String>,
    pub new: String,
}

impl WritePlan {
    pub fn meta(&self) -> ToolMeta {
        let d = diff::diff(self.old.as_deref().unwrap_or(""), &self.new);
        ToolMeta::Diff {
            path: self.display.clone(),
            added: d.added,
            removed: d.removed,
            lines: d.lines,
            created: self.old.is_none().then_some(true),
            outside: None,
        }
    }

    pub fn is_stale(&self) -> bool {
        match &self.old {
            Some(old) => read_text(&self.path).is_ok_and(|now| now != *old),
            None => self.path.exists(),
        }
    }

    pub fn apply(&self) -> AppResult<Outcome> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::util::write_atomic(&self.path, self.new.as_bytes())?;
        let meta = self.meta();
        let (added, removed) = match &meta {
            ToolMeta::Diff { added, removed, .. } => (*added, *removed),
            _ => (0, 0),
        };
        let output = if self.old.is_none() {
            format!(
                "Created {} ({} lines).",
                self.display,
                self.new.lines().count()
            )
        } else {
            format!("Updated {} (+{added} −{removed}).", self.display)
        };
        Ok(Outcome {
            output,
            meta: Some(meta),
        })
    }
}

pub fn plan_write(roots: &Roots, input: &Value) -> AppResult<WritePlan> {
    let raw = str_arg(input, "path").ok_or_else(|| AppError::invalid("path is required"))?;
    let content = input
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::invalid("content is required"))?;
    let path = roots.resolve_write(raw)?;
    if path.is_dir() {
        return Err(AppError::invalid(format!("{raw} is a folder")));
    }
    let old = if path.exists() {
        Some(read_text(&path)?)
    } else {
        None
    };
    Ok(WritePlan {
        display: roots.display(&path),
        path,
        old,
        new: content.to_string(),
    })
}

pub fn plan_edit(roots: &Roots, input: &Value) -> AppResult<WritePlan> {
    let raw = str_arg(input, "path").ok_or_else(|| AppError::invalid("path is required"))?;
    let path = roots.resolve_write(raw)?;
    if !path.exists() {
        return Err(AppError::not_found(format!(
            "{raw} does not exist. Use write_file to create it."
        )));
    }
    let old = read_text(&path)?;

    let mut edits: Vec<(String, String, bool)> = Vec::new();
    let parsed_from_string = match input.get("edits") {
        Some(Value::String(s)) => match serde_json::from_str::<Value>(s) {
            Ok(v @ Value::Array(_)) => Some(v),
            _ => {
                return Err(AppError::invalid(
                    "edits must be a JSON array, not a string. Send it like: \"edits\": [{\"old_string\": \"exact text\", \"new_string\": \"replacement\"}] using double quotes.",
                ));
            }
        },
        _ => None,
    };
    let list_value = parsed_from_string.as_ref().or_else(|| input.get("edits"));
    if let Some(list) = list_value.and_then(Value::as_array) {
        for e in list {
            edits.push((
                e.get("old_string")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                e.get("new_string")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                e.get("replace_all")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            ));
        }
    } else if let Some(o) = input.get("old_string").and_then(Value::as_str) {
        edits.push((
            o.to_string(),
            input
                .get("new_string")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            input
                .get("replace_all")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        ));
    }
    if edits.is_empty() {
        return Err(AppError::invalid(
            "Nothing to change. Send \"edits\": [{\"old_string\": \"exact text from the file\", \"new_string\": \"replacement\"}].",
        ));
    }

    let crlf = old.contains("\r\n");
    let fix = |s: &str| {
        if crlf && !s.contains("\r\n") {
            s.replace('\n', "\r\n")
        } else {
            s.to_string()
        }
    };
    let mut text = old.clone();
    for (i, (o, n, all)) in edits.iter().enumerate() {
        if o.is_empty() {
            return Err(AppError::invalid(format!(
                "Edit {}: old_string is empty",
                i + 1
            )));
        }
        let (o, n) = (fix(o), fix(n));
        let count = text.matches(&o).count();
        match count {
            0 => {
                return Err(AppError::invalid(format!(
                    "Edit {}: old_string was not found in {raw}. Re-read the file and copy the exact text, including indentation.",
                    i + 1
                )));
            }
            1 => text = text.replacen(&o, &n, 1),
            _ if *all => text = text.replace(&o, &n),
            _ => {
                return Err(AppError::invalid(format!(
                    "Edit {}: old_string matches {count} places in {raw}. Include more surrounding lines to make it unique, or set replace_all.",
                    i + 1
                )));
            }
        }
    }
    if text == old {
        return Err(AppError::invalid("The edits don't change the file."));
    }
    Ok(WritePlan {
        display: roots.display(&path),
        path,
        old: Some(old),
        new: text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn setup(name: &str, content: &str) -> (Roots, PathBuf) {
        let dir = std::env::temp_dir().join(format!("zown-fs-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("f.txt"), content).unwrap();
        (
            Roots {
                write: vec![dunce::canonicalize(&dir).unwrap()],
                read: vec![],
            },
            dir,
        )
    }

    #[test]
    fn walks_skip_git_even_when_it_is_a_file() {
        let (_, dir) = setup("dotgit", "a\n");
        std::fs::write(dir.join(".git"), "gitdir: /elsewhere\n").unwrap();
        std::fs::write(dir.join(".gitignore"), "x\n").unwrap();
        std::fs::write(dir.join("target"), "a file\n").unwrap();
        let mut names: Vec<String> = walker(&dir, Some(1))
            .filter_map(Result::ok)
            .filter(|e| e.depth() == 1)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, [".gitignore", "f.txt", "target"]);
    }

    #[test]
    fn edit_requires_unique_match() {
        let (r, dir) = setup("uniq", "a\nb\na\n");
        let err = plan_edit(
            &r,
            &json!({"path": "f.txt", "old_string": "a", "new_string": "x"}),
        )
        .unwrap_err();
        assert!(err.message.contains("matches 2"));
        let p = plan_edit(&r, &json!({"path": "f.txt", "edits": [{"old_string": "a", "new_string": "x", "replace_all": true}]})).unwrap();
        assert_eq!(p.new, "x\nb\nx\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn edit_accepts_stringified_edits() {
        let (r, dir) = setup("strjson", "print(\"hi\")\n");
        let p = plan_edit(&r, &json!({"path": "f.txt", "edits": "[{\"old_string\": \"hi\", \"new_string\": \"yo\"}]"})).unwrap();
        assert_eq!(p.new, "print(\"yo\")\n");
        let err = plan_edit(
            &r,
            &json!({"path": "f.txt", "edits": "[{'old_string': 'hi', 'new_string': 'yo'}]"}),
        )
        .unwrap_err();
        assert!(err.message.contains("JSON array"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn edit_preserves_crlf() {
        let (r, dir) = setup("crlf", "one\r\ntwo\r\nthree\r\n");
        let p = plan_edit(
            &r,
            &json!({"path": "f.txt", "old_string": "one\ntwo", "new_string": "1\n2"}),
        )
        .unwrap();
        assert_eq!(p.new, "1\r\n2\r\nthree\r\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn read_numbers_lines_and_pages() {
        let (r, dir) = setup("read", "l1\nl2\nl3\n");
        let o = read_file(&r, &json!({"path": "f.txt", "offset": 2, "limit": 1})).unwrap();
        assert!(o.output.starts_with("     2\tl2"));
        assert!(o.output.contains("continue with offset=3"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
