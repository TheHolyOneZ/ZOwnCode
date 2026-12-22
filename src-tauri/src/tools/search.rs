use std::io;
use std::path::{Path, PathBuf};

use grep_regex::RegexMatcherBuilder;
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkContext, SinkMatch};
use serde_json::Value;

use super::fs::walker;
use super::guard::Roots;
use super::{Outcome, str_arg};
use crate::domain::ToolMeta;
use crate::error::{AppError, AppResult};

const MAX_OUTPUT: usize = 24 * 1024;

struct Collect<'a> {
    out: &'a mut String,
    display: String,
    matches: u32,
    max: u32,
    last_line: Option<u64>,
    truncated: bool,
}

impl Collect<'_> {
    fn push_line(&mut self, sep: char, lnum: Option<u64>, bytes: &[u8]) -> bool {
        if self.out.len() > MAX_OUTPUT {
            self.truncated = true;
            return false;
        }
        if let (Some(last), Some(n)) = (self.last_line, lnum)
            && n > last + 1
        {
            self.out.push_str("--\n");
        }
        let text = String::from_utf8_lossy(bytes);
        let text = text.trim_end_matches(['\n', '\r']);
        let text = if text.len() > 400 {
            format!("{}…", &text[..text.floor_char_boundary(400)])
        } else {
            text.to_string()
        };
        self.out.push_str(&format!(
            "{}{sep}{}{sep}{}\n",
            self.display,
            lnum.unwrap_or(0),
            text
        ));
        self.last_line = lnum;
        true
    }
}

impl Sink for Collect<'_> {
    type Error = io::Error;

    fn matched(&mut self, _s: &Searcher, m: &SinkMatch<'_>) -> Result<bool, io::Error> {
        self.matches += 1;
        if self.matches > self.max {
            self.truncated = true;
            return Ok(false);
        }
        Ok(self.push_line(':', m.line_number(), m.bytes()))
    }

    fn context(&mut self, _s: &Searcher, c: &SinkContext<'_>) -> Result<bool, io::Error> {
        Ok(self.push_line('-', c.line_number(), c.bytes()))
    }
}

fn glob_matcher(pattern: &str) -> AppResult<globset::GlobMatcher> {
    Ok(globset::GlobBuilder::new(pattern)
        .literal_separator(false)
        .case_insensitive(cfg!(windows))
        .build()
        .map_err(|e| AppError::invalid(format!("Bad glob {pattern}: {e}")))?
        .compile_matcher())
}

fn rel_matches(glob: &Option<globset::GlobMatcher>, root: &Path, p: &Path) -> bool {
    match glob {
        None => true,
        Some(g) => {
            let rel = p.strip_prefix(root).unwrap_or(p);
            g.is_match(rel) || p.file_name().is_some_and(|n| g.is_match(n))
        }
    }
}

pub fn grep(roots: &Roots, input: &Value) -> AppResult<Outcome> {
    let pattern =
        str_arg(input, "pattern").ok_or_else(|| AppError::invalid("pattern is required"))?;
    let base = roots.resolve_read(str_arg(input, "path").unwrap_or(""))?;
    let ci = input
        .get("case_insensitive")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let context = input
        .get("context")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(5) as usize;
    let max = input
        .get("max_results")
        .and_then(Value::as_u64)
        .unwrap_or(200)
        .clamp(1, 1000) as u32;
    let glob = str_arg(input, "glob").map(glob_matcher).transpose()?;

    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(ci)
        .build(pattern)
        .map_err(|e| AppError::invalid(format!("Bad regex: {e}")))?;
    let mut searcher = SearcherBuilder::new()
        .binary_detection(BinaryDetection::quit(0))
        .line_number(true)
        .before_context(context)
        .after_context(context)
        .build();

    let mut out = String::new();
    let mut total = 0u32;
    let mut files = 0u32;
    let mut truncated = false;
    let files_iter: Box<dyn Iterator<Item = PathBuf>> = if base.is_file() {
        Box::new(std::iter::once(base.clone()))
    } else {
        Box::new(
            walker(&base, None)
                .filter_map(Result::ok)
                .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
                .map(|e| e.into_path()),
        )
    };
    for path in files_iter {
        if !rel_matches(&glob, &base, &path) {
            continue;
        }
        let before = out.len();
        let mut sink = Collect {
            out: &mut out,
            display: roots.display(&path),
            matches: 0,
            max: max.saturating_sub(total),
            last_line: None,
            truncated: false,
        };
        let _ = searcher.search_path(&matcher, &path, &mut sink);
        let (m, t) = (sink.matches.min(sink.max), sink.truncated);
        if m > 0 {
            files += 1;
            total += m;
        }
        if out.len() > before && context > 0 {
            out.push('\n');
        }
        if t || total >= max || out.len() > MAX_OUTPUT {
            truncated = true;
            break;
        }
    }
    if total == 0 {
        out = format!("No matches for /{pattern}/.\n");
    } else if truncated {
        out.push_str(&format!(
            "… results truncated after {total} matches. Narrow the search with path or glob.\n"
        ));
    }
    Ok(Outcome {
        output: out,
        meta: Some(ToolMeta::Matches {
            count: total,
            files,
        }),
    })
}

pub fn glob(roots: &Roots, input: &Value) -> AppResult<Outcome> {
    let pattern =
        str_arg(input, "pattern").ok_or_else(|| AppError::invalid("pattern is required"))?;
    let base = roots.resolve_read(str_arg(input, "path").unwrap_or(""))?;
    let g = Some(glob_matcher(pattern)?);
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = walker(&base, None)
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter(|e| rel_matches(&g, &base, e.path()))
        .map(|e| {
            let m = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            (m, e.into_path())
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    let total = found.len();
    let mut out: String = found
        .iter()
        .take(300)
        .map(|(_, p)| format!("{}\n", roots.display(p)))
        .collect();
    if total == 0 {
        out = format!("No files match {pattern}.\n");
    } else if total > 300 {
        out.push_str(&format!("… {} more files.\n", total - 300));
    }
    Ok(Outcome {
        output: out,
        meta: Some(ToolMeta::Matches {
            count: total as u32,
            files: total as u32,
        }),
    })
}

pub fn find_files(roots: &Roots, query: &str, limit: usize) -> Vec<String> {
    use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
    use nucleo_matcher::{Config, Matcher};

    let mut paths: Vec<String> = Vec::new();
    for root in &roots.write {
        for e in walker(root, Some(12)).filter_map(Result::ok) {
            if e.file_type().is_some_and(|t| t.is_file()) {
                paths.push(roots.display(e.path()));
                if paths.len() > 50_000 {
                    break;
                }
            }
        }
    }
    if query.trim().is_empty() {
        paths.sort_by_key(|p| p.len());
        paths.truncate(limit);
        return paths;
    }
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut scored = pattern.match_list(paths, &mut matcher);
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.len().cmp(&b.0.len())));
    scored.into_iter().take(limit).map(|(p, _)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn grep_and_glob_respect_gitignore() {
        let dir = std::env::temp_dir().join(format!("zown-search-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("dist")).unwrap();
        std::fs::write(dir.join(".gitignore"), "dist/\n").unwrap();
        std::fs::write(dir.join("src/a.rs"), "fn register() {}\nfn other() {}\n").unwrap();
        std::fs::write(dir.join("src/b.ts"), "register();\n").unwrap();
        std::fs::write(dir.join("dist/c.rs"), "fn register() {}\n").unwrap();
        let roots = Roots {
            write: vec![dunce::canonicalize(&dir).unwrap()],
            read: vec![],
        };

        let o = grep(&roots, &json!({"pattern": "register", "glob": "*.rs"})).unwrap();
        assert!(
            o.output.contains("src/a.rs:1:fn register() {}"),
            "{}",
            o.output
        );
        assert!(!o.output.contains("dist/"));
        assert!(matches!(
            o.meta,
            Some(ToolMeta::Matches { count: 1, files: 1 })
        ));

        let g = glob(&roots, &json!({"pattern": "**/*.ts"})).unwrap();
        assert_eq!(g.output.trim(), "src/b.ts");

        assert_eq!(
            find_files(&roots, "bts", 5).first().map(String::as_str),
            Some("src/b.ts")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
