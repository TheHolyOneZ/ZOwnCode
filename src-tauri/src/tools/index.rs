use serde_json::{Value, json};

use super::{Outcome, spec, str_arg};
use crate::error::AppResult;
use crate::providers::ToolSpec;

pub const DEFER_MCP_OVER: usize = 10;

pub fn spec_def() -> ToolSpec {
    spec(
        "tool_search",
        "Your tool index. Lists every tool you can use with what it does, finds tools for a job with `query`, \
         and loads tools that aren't loaded yet (the ones under <more_tools> in your instructions) when you pass \
         their names in `load`; loaded tools stay available for the rest of the task.",
        json!({"type": "object", "properties": {
            "query": {"type": "string", "description": "What you want to do, e.g. \"create an issue\" or \"query the database\"."},
            "load": {"type": "array", "items": {"type": "string"}, "description": "Names of tools to load."}
        }}),
    )
}

#[derive(Default)]
pub struct ToolIndex {
    pub base: Vec<ToolSpec>,
    pub deferred: Vec<ToolSpec>,
    pub loaded: Vec<ToolSpec>,
}

impl ToolIndex {
    pub fn new(base: Vec<ToolSpec>, deferred: Vec<ToolSpec>) -> Self {
        Self {
            base,
            deferred,
            loaded: Vec::new(),
        }
    }

    pub fn active(&self) -> Vec<ToolSpec> {
        self.base.iter().chain(&self.loaded).cloned().collect()
    }

    pub fn offers(&self, name: &str) -> bool {
        self.base
            .iter()
            .chain(&self.loaded)
            .chain(&self.deferred)
            .any(|t| t.name == name)
    }

    pub fn preload<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        for n in names {
            if let Some(t) = self.deferred.iter().find(|t| t.name == n)
                && !self.loaded.iter().any(|l| l.name == n)
            {
                self.loaded.push(t.clone());
            }
        }
    }

    pub fn run(&mut self, input: &Value) -> AppResult<Outcome> {
        let mut out = String::new();
        let names: Vec<String> = input
            .get("load")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .collect()
            })
            .unwrap_or_default();
        for name in &names {
            if self
                .base
                .iter()
                .chain(&self.loaded)
                .any(|t| &t.name == name)
            {
                out.push_str(&format!("{name} is already available.\n"));
            } else if let Some(t) = self.deferred.iter().find(|t| &t.name == name).cloned() {
                out.push_str(&format!("Loaded {}.\n{}\n", t.name, describe(&t)));
                self.loaded.push(t);
            } else {
                out.push_str(&format!("There's no tool called {name}.\n"));
            }
        }

        let query = str_arg(input, "query")
            .map(str::trim)
            .filter(|q| !q.is_empty());
        if query.is_some() || names.is_empty() {
            let words: Vec<String> = query
                .unwrap_or("")
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.len() > 2)
                .map(str::to_owned)
                .collect();
            let mut rows: Vec<(usize, &ToolSpec, bool)> = self
                .base
                .iter()
                .chain(&self.loaded)
                .map(|t| (t, true))
                .chain(
                    self.deferred
                        .iter()
                        .filter(|t| !self.loaded.iter().any(|l| l.name == t.name))
                        .map(|t| (t, false)),
                )
                .map(|(t, on)| {
                    let hay = format!("{} {}", t.name, t.description).to_lowercase();
                    (
                        words.iter().filter(|w| hay.contains(w.as_str())).count(),
                        t,
                        on,
                    )
                })
                .filter(|(score, _, _)| words.is_empty() || *score > 0)
                .collect();
            rows.sort_by_key(|r| std::cmp::Reverse(r.0));
            if rows.is_empty() {
                out.push_str(
                    "No tool matches that. Without a query, tool_search lists everything.\n",
                );
            } else {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(if words.is_empty() {
                    "Your tools:\n"
                } else {
                    "Matching tools:\n"
                });
                for (_, t, on) in rows {
                    out.push_str(&format!(
                        "- {}{}: {}\n",
                        t.name,
                        if on { "" } else { " (not loaded)" },
                        first_sentence(&t.description)
                    ));
                }
                if self.deferred.len() > self.loaded.len() {
                    out.push_str("\nLoad a tool marked (not loaded) with tool_search {\"load\": [\"name\"]}.\n");
                }
            }
        }
        Ok(Outcome {
            output: out.trim_end().to_string(),
            meta: None,
        })
    }
}

pub fn first_sentence(s: &str) -> String {
    let s = s.trim();
    let end = s
        .char_indices()
        .find(|&(i, c)| c == '.' && s[i + 1..].starts_with(' '))
        .map(|(i, _)| i + 1)
        .unwrap_or(s.len());
    let line = &s[..end];
    if line.chars().count() > 160 {
        format!("{}…", line.chars().take(160).collect::<String>().trim_end())
    } else {
        line.to_string()
    }
}

fn describe(t: &ToolSpec) -> String {
    let mut s = t.description.trim().to_string();
    let required: Vec<&str> = t.schema["required"]
        .as_array()
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if let Some(props) = t.schema["properties"].as_object()
        && !props.is_empty()
    {
        s.push_str("\nParameters:");
        for (name, p) in props {
            s.push_str(&format!(
                "\n- {name} ({}{}){}",
                p["type"].as_str().unwrap_or("any"),
                if required.contains(&name.as_str()) {
                    ", required"
                } else {
                    ""
                },
                p["description"]
                    .as_str()
                    .map(|d| format!(": {d}"))
                    .unwrap_or_default()
            ));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, desc: &str) -> ToolSpec {
        spec(
            name,
            desc,
            json!({"type": "object", "required": ["id"], "properties": {
                "id": {"type": "string", "description": "Issue number."}
            }}),
        )
    }

    #[test]
    fn lists_finds_and_loads() {
        let mut idx = ToolIndex::new(
            vec![tool("read_file", "Read a file. Returns numbered lines.")],
            vec![
                tool(
                    "mcp__gh__create_issue",
                    "[gh] Create a GitHub issue. Needs a repo.",
                ),
                tool("mcp__db__query", "[db] Run a SQL query."),
            ],
        );
        assert!(idx.offers("read_file") && idx.offers("mcp__db__query"));
        assert!(!idx.offers("write_file"));
        let all = idx.run(&json!({})).unwrap().output;
        assert!(all.contains("- read_file: Read a file."));
        assert!(all.contains("mcp__db__query (not loaded)"));

        let found = idx
            .run(&json!({"query": "open an issue on github"}))
            .unwrap()
            .output;
        assert!(found.starts_with("Matching tools:\n- mcp__gh__create_issue"));
        assert!(!found.contains("read_file"));

        let loaded = idx
            .run(&json!({"load": ["mcp__gh__create_issue", "nope"]}))
            .unwrap()
            .output;
        assert!(loaded.contains("Loaded mcp__gh__create_issue."));
        assert!(loaded.contains("- id (string, required): Issue number."));
        assert!(loaded.contains("There's no tool called nope."));
        assert_eq!(idx.active().len(), 2);

        idx.preload(["mcp__db__query", "mcp__gh__create_issue"]);
        assert_eq!(idx.active().len(), 3);
    }
}
