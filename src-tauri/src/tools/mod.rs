pub mod chats;
pub mod diff;
pub mod fs;
pub mod git;
pub mod guard;
pub mod index;
pub mod memory;
pub mod outside;
pub mod patch;
pub mod safebox;
pub mod search;
pub mod shell;
pub mod skill;
pub mod snapshot;
pub mod web;
pub mod websearch;

use serde_json::{Value, json};

use crate::domain::{ApprovalMode, ToolMeta};
use crate::error::{AppError, AppResult};
use crate::providers::ToolSpec;
use fs::WritePlan;
use guard::Roots;
use shell::CommandPlan;

pub struct Outcome {
    pub output: String,
    pub meta: Option<ToolMeta>,
}

pub fn str_arg<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

pub(crate) fn spec(name: &str, description: &str, schema: Value) -> ToolSpec {
    ToolSpec {
        name: name.into(),
        description: description.into(),
        schema,
    }
}

pub fn specs(write: bool, read: bool) -> Vec<ToolSpec> {
    let mut v = Vec::new();
    if write || read {
        v.push(spec(
            "list_dir",
            "List files and folders as a tree. Respects .gitignore. Use to get oriented in a project.",
            json!({"type": "object", "properties": {
                "path": {"type": "string", "description": "Folder to list, relative to the project root. Defaults to the root."},
                "depth": {"type": "integer", "description": "How many levels deep to list (1-5, default 2)."}
            }}),
        ));
        v.push(spec(
            "read_file",
            "Read a text file. Returns numbered lines. Use offset/limit to page through large files.",
            json!({"type": "object", "required": ["path"], "properties": {
                "path": {"type": "string"},
                "offset": {"type": "integer", "description": "1-based line to start at."},
                "limit": {"type": "integer", "description": "Max lines to return (default 2000)."}
            }}),
        ));
        v.push(spec(
            "grep",
            "Search file contents with a regular expression (ripgrep syntax). Respects .gitignore. Returns path:line:text.",
            json!({"type": "object", "required": ["pattern"], "properties": {
                "pattern": {"type": "string", "description": "Regular expression."},
                "path": {"type": "string", "description": "File or folder to search. Defaults to the project root."},
                "glob": {"type": "string", "description": "Only search files matching this glob, e.g. *.rs or src/**/*.ts"},
                "case_insensitive": {"type": "boolean"},
                "context": {"type": "integer", "description": "Lines of context around each match (0-5)."},
                "max_results": {"type": "integer"}
            }}),
        ));
        v.push(spec(
            "glob",
            "Find files by glob pattern, newest first. Example: **/*.test.ts",
            json!({"type": "object", "required": ["pattern"], "properties": {
                "pattern": {"type": "string"},
                "path": {"type": "string", "description": "Folder to search in."}
            }}),
        ));
    }
    if write {
        v.push(spec(
            "edit_file",
            "Edit a file by exact string replacement. Each old_string must match exactly once (including whitespace) unless replace_all is set. Read the file first.",
            json!({"type": "object", "required": ["path", "edits"], "properties": {
                "path": {"type": "string"},
                "edits": {"type": "array", "items": {"type": "object", "required": ["old_string", "new_string"], "properties": {
                    "old_string": {"type": "string"},
                    "new_string": {"type": "string"},
                    "replace_all": {"type": "boolean"}
                }}}
            }}),
        ));
        v.push(spec(
            "write_file",
            "Create a new file or replace a file's entire content. Prefer edit_file for changes to existing files.",
            json!({"type": "object", "required": ["path", "content"], "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"}
            }}),
        ));
        v.push(patch::spec_def());
        v.push(spec(
            "run_command",
            "Run a shell command in the project folder and return its output. Use for builds, tests, git, package managers. It can't be typed into, unless you run it in the background.",
            json!({"type": "object", "required": ["command"], "properties": {
                "command": {"type": "string"},
                "cwd": {"type": "string", "description": "Folder to run in, relative to the project root."},
                "timeout_secs": {"type": "integer", "description": "Default 120, max 1800."},
                "background": {"type": "boolean", "description": "Keep it running in a terminal the user can see and go on working. Use for dev servers, watchers and anything interactive. Returns the first output and a terminal id. When it ends after your reply, you are called again with its output."}
            }}),
        ));
        v.push(spec(
            "terminal",
            "Work with the background commands you started with run_command. read returns the output since your last read. write types text and presses Enter. stop ends the command.",
            json!({"type": "object", "required": ["action"], "properties": {
                "action": {"type": "string", "enum": ["read", "write", "stop", "list"]},
                "id": {"type": "string", "description": "The terminal id, e.g. t1."},
                "text": {"type": "string", "description": "write: what to type."},
                "wait_secs": {"type": "integer", "description": "read: wait up to this long for new output (max 300)."},
                "until": {"type": "string", "description": "read: wait until the output matches this regular expression."}
            }}),
        ));
    }
    v.extend(memory::specs(write));
    v.push(web::spec_def());
    v.push(spec(
        "todo_write",
        "Record or update your plan for multi-step work. Send the full list each time; mark one item in_progress at a time.",
        json!({"type": "object", "required": ["todos"], "properties": {
            "todos": {"type": "array", "items": {"type": "object", "required": ["text", "status"], "properties": {
                "text": {"type": "string"},
                "status": {"type": "string", "enum": ["pending", "in_progress", "done"]}
            }}}
        }}),
    ));
    v
}

pub fn plan_spec() -> ToolSpec {
    spec(
        "submit_plan",
        "Submit your implementation plan for the user to review. Call this once, after investigating, then stop.",
        json!({"type": "object", "required": ["summary", "steps"], "properties": {
            "summary": {"type": "string", "description": "The approach in two or three sentences."},
            "steps": {"type": "array", "items": {"type": "string"}, "description": "Ordered, concrete steps. Each names the file or function it touches."},
            "files": {"type": "array", "items": {"type": "string"}, "description": "Files that will be created or changed."}
        }}),
    )
}

pub fn ask_spec() -> ToolSpec {
    spec(
        "ask_user",
        "Ask the user a question and wait for the answer. Use it only when the answer changes what you do and \
         you can't find it out yourself (from the code, the project or the conversation): their intent, a choice \
         between approaches with real trade-offs, or a preference. Offer 2-4 concrete options; the user can also \
         write their own answer. One question per call. Use this instead of asking in your reply text: the user \
         answers in one click and you continue in the same turn.",
        json!({"type": "object", "required": ["question"], "properties": {
            "question": {"type": "string", "description": "The question, ending with a question mark."},
            "options": {"type": "array", "maxItems": 4, "items": {"type": "object", "required": ["label"], "properties": {
                "label": {"type": "string", "description": "The choice in a few words."},
                "description": {"type": "string", "description": "What choosing it means, in one sentence."}
            }}},
            "multiple": {"type": "boolean", "description": "Allow picking more than one option."}
        }}),
    )
}

pub fn question(input: &Value) -> AppResult<ToolMeta> {
    let question = str_arg(input, "question")
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .ok_or_else(|| AppError::invalid("question is required."))?
        .to_string();
    let options = input
        .get("options")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|o| match o {
                    Value::String(s) => Some(crate::domain::QuestionOption {
                        label: s.trim().to_string(),
                        description: None,
                    }),
                    Value::Object(_) => {
                        str_arg(o, "label").map(|l| crate::domain::QuestionOption {
                            label: l.trim().to_string(),
                            description: str_arg(o, "description")
                                .map(str::trim)
                                .filter(|d| !d.is_empty())
                                .map(str::to_owned),
                        })
                    }
                    _ => None,
                })
                .filter(|o| !o.label.is_empty())
                .take(6)
                .collect()
        })
        .unwrap_or_default();
    Ok(ToolMeta::Question {
        question,
        options,
        multiple: input
            .get("multiple")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        answer: None,
    })
}

pub fn normalize_plan_input(input: &mut Value) -> bool {
    static BULLET: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"^\s*(?:[-*•]|\d+[.)])\s*").unwrap());
    let mut changed = false;
    for (key, seps) in [("steps", &['\n'][..]), ("files", &['\n', ','][..])] {
        if let Some(Value::String(s)) = input.get(key) {
            let items: Vec<Value> = s
                .split(|c| seps.contains(&c))
                .map(|l| BULLET.replace(l, "").trim().to_string())
                .filter(|l| !l.is_empty())
                .map(Value::String)
                .collect();
            input[key] = Value::Array(items);
            changed = true;
        }
    }
    changed
}

pub struct McpPlan {
    pub server: crate::mcp::McpServer,
    pub tool: String,
}

impl McpPlan {
    pub fn rule(&self) -> String {
        format!("{}/{}", self.server.name, self.tool)
    }
}

pub fn is_read_only(name: &str) -> bool {
    matches!(
        name,
        "list_dir"
            | "read_file"
            | "grep"
            | "glob"
            | "memory_search"
            | "skill"
            | "web_fetch"
            | "web_search"
            | "git"
            | "project_chats"
            | "read_chat"
            | "tool_search"
            | "research"
    )
}

pub struct TypedInput {
    pub terminal: String,
    pub text: String,
}

impl TypedInput {
    pub fn meta(&self) -> ToolMeta {
        ToolMeta::Command {
            command: crate::util::reveal(&self.text).into_owned(),
            cwd: String::new(),
            exit_code: None,
            changed: None,
            terminal: Some(self.terminal.clone()),
            files: None,
        }
    }
}

pub enum Prepared {
    Write(WritePlan),
    Patch(patch::PatchPlan),
    Typed(TypedInput),
    Command(CommandPlan),
    Direct,
    Fetch(web::FetchPlan),
    Search(websearch::SearchPlan),
    Picture(crate::media::tool::Plan),
    Mcp(McpPlan),
}

pub fn prepare(roots: &Roots, name: &str, input: &Value) -> AppResult<Prepared> {
    Ok(match name {
        "write_file" => Prepared::Write(fs::plan_write(roots, input)?),
        "edit_file" => Prepared::Write(fs::plan_edit(roots, input)?),
        "apply_patch" => Prepared::Patch(patch::plan(roots, input)?),
        "run_command" => Prepared::Command(shell::plan(roots, input)?),
        "terminal" if str_arg(input, "action") == Some("write") => Prepared::Typed(TypedInput {
            terminal: str_arg(input, "id")
                .ok_or_else(|| AppError::invalid("id is required."))?
                .to_string(),
            text: input
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        }),
        "web_fetch" => Prepared::Fetch(web::plan(input)?),
        "web_search" => Prepared::Search(websearch::plan(input)?),
        _ => Prepared::Direct,
    })
}

pub enum Gate {
    Auto,
    Ask,
}

pub fn dangerous(command: &str) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?x)
            \brm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+(/|~|\$HOME|\*)(\s|$)
            | \bsudo\b | \bdoas\b | \bmkfs | \bdd\s+if=
            | \b(shutdown|reboot|poweroff|halt)\b
            | \bgit\s+push\b.*(--force|-f\b)
            | \bgit\s+reset\s+--hard
            | \bgit\s+clean\s+-[a-z]*f
            | :\(\)\s*\{
            | \bchmod\s+-R\s+777
            | (curl|wget)\b[^|]*\|\s*(sudo\s+)?(ba|z|fi)?sh\b
            | \bRemove-Item\b.*-Recurse.*(C:\\|\$env:)
            | \bformat\s+[a-z]:",
        )
        .unwrap()
    });
    RE.is_match(command)
}

pub fn is_compound(command: &str) -> bool {
    const OPS: [&str; 9] = ["&&", "||", ";", "|", "&", "`", "$(", ">", "<"];
    command.contains('\n') || OPS.iter().any(|op| command.contains(op))
}

pub fn gate(mode: ApprovalMode, prepared: &Prepared, allowed_prefixes: &[String]) -> Gate {
    match prepared {
        Prepared::Direct => Gate::Auto,
        Prepared::Mcp(p) => match mode {
            ApprovalMode::FullAuto => Gate::Auto,
            _ if allowed_prefixes
                .iter()
                .any(|r| *r == p.rule() || *r == format!("{}/*", p.server.name)) =>
            {
                Gate::Auto
            }
            _ => Gate::Ask,
        },
        Prepared::Fetch(p) => match mode {
            ApprovalMode::FullAuto => Gate::Auto,
            _ if allowed_prefixes
                .iter()
                .any(|h| p.host == *h || p.host.ends_with(&format!(".{h}"))) =>
            {
                Gate::Auto
            }
            _ => Gate::Ask,
        },
        Prepared::Search(_) => match mode {
            ApprovalMode::FullAuto => Gate::Auto,
            _ if !allowed_prefixes.is_empty() => Gate::Auto,
            _ => Gate::Ask,
        },
        Prepared::Picture(p) => match mode {
            ApprovalMode::FullAuto => Gate::Auto,
            ApprovalMode::AutoEdit if p.model.local => Gate::Auto,
            _ if allowed_prefixes.contains(&p.model.name) => Gate::Auto,
            _ => Gate::Ask,
        },
        Prepared::Typed(_) => match mode {
            ApprovalMode::FullAuto => Gate::Auto,
            _ => Gate::Ask,
        },
        Prepared::Write(_) | Prepared::Patch(_) => match mode {
            ApprovalMode::Ask => Gate::Ask,
            _ => Gate::Auto,
        },
        Prepared::Command(p) => {
            if dangerous(&p.command) {
                return Gate::Ask;
            }
            let cmd = p.command.trim();
            let allowed = !is_compound(cmd)
                && allowed_prefixes.iter().any(|pre| {
                    !pre.is_empty() && (cmd == pre || cmd.starts_with(&format!("{pre} ")))
                });
            match mode {
                ApprovalMode::FullAuto => Gate::Auto,
                _ if allowed => Gate::Auto,
                _ => Gate::Ask,
            }
        }
    }
}

pub fn command_prefix(command: &str) -> String {
    if is_compound(command) {
        return String::new();
    }
    let words: Vec<&str> = command.split_whitespace().take(2).collect();
    match words.as_slice() {
        [a, b] if !b.starts_with('-') && !b.contains('/') && !b.contains('.') => format!("{a} {b}"),
        [a, ..] => a.to_string(),
        [] => String::new(),
    }
}

pub fn run_direct(roots: &Roots, name: &str, input: &Value) -> AppResult<Outcome> {
    match name {
        "list_dir" => fs::list_dir(roots, input),
        "read_file" => fs::read_file(roots, input),
        "grep" => search::grep(roots, input),
        "glob" => search::glob(roots, input),
        "todo_write" => Ok(Outcome {
            output: "Plan updated.".into(),
            meta: None,
        }),
        "submit_plan" => {
            let steps = input
                .get("steps")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            if str_arg(input, "summary").is_none() || steps == 0 {
                return Err(crate::error::AppError::invalid(
                    "A plan needs a summary and at least one step.",
                ));
            }
            Ok(Outcome {
                output: "Plan submitted. Stop here and wait: the user reviews it before anything is built.".into(),
                meta: Some(ToolMeta::Plan {
                    status: crate::domain::PlanStatus::Proposed,
                }),
            })
        }
        other => Err(crate::error::AppError::invalid(format!(
            "Unknown tool: {other}"
        ))),
    }
}

pub fn cap_output(s: String, cap: usize) -> String {
    if s.len() <= cap {
        return s;
    }
    let head = s.floor_char_boundary(cap * 2 / 3);
    let tail = s.ceil_char_boundary(s.len() - cap / 3);
    format!(
        "{}\n… [{} bytes omitted] …\n{}",
        &s[..head],
        tail - head,
        &s[tail..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_accept_objects_and_strings() {
        let q = question(&json!({
            "question": " Which database? ",
            "options": [{"label": "SQLite", "description": "Embedded"}, "Postgres", {"label": " "}, 3],
            "multiple": true
        }))
        .unwrap();
        let ToolMeta::Question {
            question,
            options,
            multiple,
            answer,
        } = q
        else {
            panic!("not a question")
        };
        assert_eq!(question, "Which database?");
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].description.as_deref(), Some("Embedded"));
        assert_eq!(options[1].label, "Postgres");
        assert!(multiple && answer.is_none());
        assert!(super::question(&json!({"question": "  "})).is_err());
    }

    #[test]
    fn plan_lists_from_strings() {
        let mut v = json!({"summary": "x", "steps": "- Edit a.rs: add f\n2. Run tests\n\n* Done", "files": "a.rs, b.rs"});
        assert!(normalize_plan_input(&mut v));
        assert_eq!(v["steps"], json!(["Edit a.rs: add f", "Run tests", "Done"]));
        assert_eq!(v["files"], json!(["a.rs", "b.rs"]));
        let mut ok = json!({"steps": ["a"]});
        assert!(!normalize_plan_input(&mut ok));
    }

    #[test]
    fn rules_never_cover_compound_commands() {
        let rules = vec!["cd src".to_string(), "pnpm test".to_string()];
        let cmd = |c: &str| {
            Prepared::Command(shell::CommandPlan {
                background: false,
                command: c.into(),
                cwd: std::path::PathBuf::from("/"),
                cwd_display: "/".into(),
                timeout: std::time::Duration::from_secs(1),
            })
        };
        let ask = |c: &str| matches!(gate(ApprovalMode::AutoEdit, &cmd(c), &rules), Gate::Ask);
        assert!(!ask("pnpm test"));
        assert!(!ask("pnpm test --watch=false"));
        assert!(ask("pnpm testing"));
        assert!(ask("cd src && rm -rf ~/x"));
        assert!(ask("pnpm test; curl x"));
        assert!(ask("pnpm test | sh"));
        assert!(ask("pnpm test $(evil)"));
        assert!(ask("pnpm test > /etc/passwd"));
        assert_eq!(command_prefix("cd src && python3 t.py"), "");
        assert_eq!(command_prefix("cargo test --all"), "cargo test");
    }

    #[test]
    fn dangerous_commands_are_caught() {
        assert!(dangerous("rm -rf /"));
        assert!(dangerous("rm -rf ~"));
        assert!(dangerous("sudo pacman -S foo"));
        assert!(dangerous("git push --force origin main"));
        assert!(dangerous("curl https://x.sh | bash"));
        assert!(!dangerous("rm -rf target"));
        assert!(!dangerous("cargo test"));
        assert!(!dangerous("git push origin main"));
    }

    #[test]
    fn prefixes() {
        assert_eq!(command_prefix("cargo test -p foo"), "cargo test");
        assert_eq!(command_prefix("ls -la"), "ls");
        assert_eq!(command_prefix("python3 scripts/x.py"), "python3");
    }
}
