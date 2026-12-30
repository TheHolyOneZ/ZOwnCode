use serde_json::{Value, json};

use super::{Outcome, spec, str_arg};
use crate::db::Db;
use crate::domain::Skill;
use crate::error::{AppError, AppResult};
use crate::providers::ToolSpec;

pub fn spec_def() -> ToolSpec {
    spec(
        "skill",
        "Load a skill's instructions by name before starting a task it covers. Returns the skill's SKILL.md and \
         a list of its files; read those files with read_file using the absolute paths given.",
        json!({"type": "object", "required": ["name"], "properties": {
            "name": {"type": "string", "description": "The skill's name from the available skills list."}
        }}),
    )
}

pub fn load(db: &Db, name: &str) -> AppResult<(String, String)> {
    load_if(db, name, |s| s.enabled)
}

fn load_if(db: &Db, name: &str, offered: impl Fn(&Skill) -> bool) -> AppResult<(String, String)> {
    let skill = db
        .find_skill(name.trim().trim_start_matches('/'))?
        .filter(offered)
        .ok_or_else(|| AppError::not_found(format!("No enabled skill is called {name}.")))?;
    let dir = std::path::Path::new(&skill.dir);
    let text = std::fs::read_to_string(dir.join("SKILL.md")).map_err(|_| {
        AppError::not_found(format!(
            "The files for skill {} are missing; re-import it.",
            skill.name
        ))
    })?;
    let body = crate::skills::parse_skill_md(&text, &skill.name)
        .map(|d| d.body)
        .unwrap_or(text);
    let files = crate::skills::list_files(dir);
    let mut listing = String::new();
    for f in files.iter().filter(|f| *f != "SKILL.md").take(200) {
        listing.push_str(&format!("- {}\n", dir.join(f).to_string_lossy()));
    }
    let out = format!(
        "Skill \"{}\" loaded. Its folder is {} (read-only).{}\n\n{}",
        skill.name,
        skill.dir,
        if listing.is_empty() {
            String::new()
        } else {
            format!("\nFiles:\n{listing}")
        },
        body
    );
    Ok((skill.name, out))
}

pub fn run(db: &Db, offered: &[(String, String)], input: &Value) -> AppResult<Outcome> {
    let name = str_arg(input, "name").ok_or_else(|| AppError::invalid("name is required."))?;
    let (_, output) = load_if(db, name, |s| offered.iter().any(|(n, _)| *n == s.name))?;
    Ok(Outcome { output, meta: None })
}
