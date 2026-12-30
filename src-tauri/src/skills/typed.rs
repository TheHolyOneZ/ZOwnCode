use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_yaml_ng::Value as Yaml;
use ts_rs::TS;

use crate::domain::ProviderKind;
use crate::providers::claude_code;
use crate::state::AppState;

const MOST: usize = 400;
const MAX_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct OwnCommand {
    pub name: String,
    pub description: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub skill: bool,
    pub project: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Skills,
    Commands,
    Prompts,
}

#[derive(Debug, Clone)]
struct Place {
    dir: PathBuf,
    kind: Kind,
    project: bool,
    known_to_claude: bool,
}

#[derive(Debug, Clone)]
pub struct Typed {
    pub shown: OwnCommand,
    pub path: PathBuf,
    pub known_to_claude: bool,
    kind: Kind,
}

#[derive(Debug, Default)]
pub struct Where {
    pub home: PathBuf,
    pub account: Option<PathBuf>,
    pub claude: Vec<PathBuf>,
    pub codex: Vec<PathBuf>,
    pub projects: Vec<PathBuf>,
}

impl Where {
    pub fn of(state: &AppState, provider_id: &str, projects: Vec<PathBuf>) -> Self {
        let mut at = Self {
            home: claude_code::home().unwrap_or_default(),
            projects,
            ..Self::default()
        };
        for p in state.db.list_providers().unwrap_or_default() {
            let dir = p
                .headers
                .iter()
                .find(|(k, _)| k == claude_code::PROFILE_KEY)
                .map(|(_, v)| PathBuf::from(v));
            match (p.kind, dir) {
                (ProviderKind::ClaudeCode, dir) => {
                    if p.id == provider_id {
                        at.account = dir.clone();
                    }
                    at.claude.extend(dir);
                }
                (ProviderKind::Codex, Some(dir)) => at.codex.push(dir),
                _ => {}
            }
        }
        at
    }

    fn places(&self) -> Vec<Place> {
        let own = self
            .account
            .clone()
            .unwrap_or_else(|| self.home.join(".claude"));
        let mut claude = vec![own.clone(), self.home.join(".claude")];
        claude.extend(self.claude.iter().cloned());
        let mut codex = vec![self.home.join(".codex")];
        codex.extend(self.codex.iter().cloned());
        let mut out = Vec::new();
        let mut put = |dir: PathBuf, kind, project, known_to_claude| {
            out.push(Place {
                dir,
                kind,
                project,
                known_to_claude,
            });
        };
        for d in &claude {
            put(d.join("skills"), Kind::Skills, false, *d == own);
        }
        put(self.home.join(".agents/skills"), Kind::Skills, false, false);
        for d in &codex {
            put(d.join("skills"), Kind::Skills, false, false);
        }
        for (i, p) in self.projects.iter().enumerate() {
            put(p.join(".claude/skills"), Kind::Skills, true, i == 0);
            put(p.join(".agents/skills"), Kind::Skills, true, false);
        }
        for d in &claude {
            put(d.join("commands"), Kind::Commands, false, *d == own);
        }
        for (i, p) in self.projects.iter().enumerate() {
            put(p.join(".claude/commands"), Kind::Commands, true, i == 0);
        }
        for d in &codex {
            put(d.join("prompts"), Kind::Prompts, false, false);
        }
        let mut seen = HashSet::new();
        out.retain(|p| dunce::canonicalize(&p.dir).is_ok_and(|real| seen.insert(real)));
        out
    }

    pub fn skill_folders(&self) -> Vec<PathBuf> {
        self.places()
            .into_iter()
            .filter(|p| p.kind == Kind::Skills)
            .filter_map(|p| dunce::canonicalize(p.dir).ok())
            .collect()
    }

    pub fn list(&self) -> Vec<Typed> {
        let mut names = HashSet::new();
        self.places()
            .iter()
            .flat_map(files)
            .filter_map(|(name, path, place)| read(name, path, place))
            .filter(|t| names.insert(t.shown.name.clone()))
            .take(MOST)
            .collect()
    }

    pub fn known_to(&self, kind: ProviderKind) -> HashSet<String> {
        let codex = |path: &Path| {
            path.components().any(|c| c.as_os_str() == ".agents")
                || path.starts_with(self.home.join(".codex"))
                || self.codex.iter().any(|d| path.starts_with(d))
        };
        self.list()
            .into_iter()
            .filter(|t| t.shown.skill)
            .filter(|t| match kind {
                ProviderKind::ClaudeCode => t.known_to_claude,
                ProviderKind::Codex => codex(&t.path),
                _ => false,
            })
            .map(|t| t.shown.name)
            .collect()
    }

    pub fn find(&self, name: &str) -> Option<Typed> {
        self.list().into_iter().find(|t| t.shown.name == name)
    }
}

fn files(place: &Place) -> Vec<(String, PathBuf, &Place)> {
    let depth = if place.kind == Kind::Commands { 5 } else { 2 };
    let mut out: Vec<_> = ignore::WalkBuilder::new(&place.dir)
        .git_ignore(false)
        .git_exclude(false)
        .git_global(false)
        .ignore(false)
        .follow_links(true)
        .max_depth(Some(depth))
        .build()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter_map(|e| {
            let rel = e.path().strip_prefix(&place.dir).ok()?;
            let name = match place.kind {
                Kind::Skills => {
                    let folder = rel.parent()?.file_name()?;
                    (e.file_name() == "SKILL.md").then(|| folder.to_string_lossy().into_owned())?
                }
                _ => {
                    let bare = rel.to_string_lossy().replace('\\', "/");
                    bare.strip_suffix(".md")?.replace('/', ":")
                }
            };
            Some((name, e.into_path(), place))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn usable(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
}

fn split(text: &str) -> (Yaml, String) {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let Some((head, body)) = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
    else {
        return (Yaml::Null, text.trim().to_string());
    };
    let body = body.trim_start_matches('-').trim().to_string();
    let meta = serde_yaml_ng::from_str(head).unwrap_or_else(|_| {
        Yaml::Mapping(
            head.lines()
                .filter_map(|l| l.split_once(':'))
                .map(|(k, v)| (k.trim().into(), v.trim().trim_matches(['"', '\'']).into()))
                .collect(),
        )
    });
    (meta, body)
}

fn words(v: &Yaml) -> Option<String> {
    match v {
        Yaml::String(s) => Some(s.trim().to_string()),
        Yaml::Number(n) => Some(n.to_string()),
        Yaml::Sequence(list) => Some(format!(
            "[{}]",
            list.iter().filter_map(words).collect::<Vec<_>>().join(", ")
        )),
        _ => None,
    }
    .filter(|s| !s.is_empty())
}

fn read(name: String, path: PathBuf, place: &Place) -> Option<Typed> {
    if std::fs::metadata(&path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let (meta, body) = split(&text);
    if meta.get("user-invocable").and_then(Yaml::as_bool) == Some(false) {
        return None;
    }
    let skill = place.kind == Kind::Skills;
    let name = meta
        .get("name")
        .filter(|_| skill)
        .and_then(words)
        .filter(|n| usable(n))
        .unwrap_or(name);
    if !usable(&name) {
        return None;
    }
    let description = meta.get("description").and_then(words).or_else(|| {
        body.lines()
            .map(|l| l.trim_start_matches('#').trim())
            .find(|l| !l.is_empty())
            .map(str::to_string)
    });
    Some(Typed {
        shown: OwnCommand {
            name,
            description: description
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(300)
                .collect(),
            hint: meta.get("argument-hint").and_then(words),
            skill,
            project: place.project,
        },
        path,
        known_to_claude: place.known_to_claude,
        kind: place.kind,
    })
}

fn quoted(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in args.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.get_or_insert_default().push(c),
            None if (c == '"' || c == '\'') && word.is_none() => {
                quote = Some(c);
                word = Some(String::new());
            }
            None if c == '"' => quote = Some(c),
            None if c.is_whitespace() => out.extend(word.take()),
            None => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    out
}

fn fill(body: &str, args: &str, names: &[String], first: usize) -> String {
    static SLOT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(\\)?\$(?:ARGUMENTS\[(\d+)\]|(ARGUMENTS)\b|(\d+)|([A-Za-z_][\w-]*))").unwrap()
    });
    let list = quoted(args);
    let mut used = false;
    let text = SLOT.replace_all(body, |c: &regex::Captures| {
        let whole = c[0].to_string();
        let slot = c.get(5).map(|m| names.iter().position(|n| n == m.as_str()));
        if slot == Some(None) {
            return whole;
        }
        if c.get(1).is_some() {
            return whole[1..].to_string();
        }
        used = true;
        if c.get(3).is_some() {
            return args.to_string();
        }
        if let Some(Some(i)) = slot {
            return list.get(i).cloned().unwrap_or_default();
        }
        let at = c.get(2).map(|m| (m, 0)).or(c.get(4).map(|m| (m, first)));
        at.and_then(|(m, base)| m.as_str().parse::<usize>().ok()?.checked_sub(base))
            .and_then(|i| list.get(i).cloned())
            .unwrap_or(whole)
    });
    if used || args.is_empty() {
        text.into_owned()
    } else {
        format!("{text}\n\nARGUMENTS: {args}")
    }
}

impl Typed {
    pub fn filled(&self, args: &str) -> Option<String> {
        let (meta, body) = split(&std::fs::read_to_string(&self.path).ok()?);
        let names: Vec<String> = match meta.get("arguments") {
            Some(Yaml::Sequence(l)) => l.iter().filter_map(words).collect(),
            Some(Yaml::String(s)) => s.split_whitespace().map(str::to_string).collect(),
            _ => Vec::new(),
        };
        let text = fill(
            &body,
            args.trim(),
            &names,
            usize::from(self.kind == Kind::Prompts),
        );
        let name = &self.shown.name;
        let mut lead = if self.shown.skill {
            let dir = self.path.parent().unwrap_or(Path::new("")).display();
            format!(
                "The user invoked the skill \"{name}\". Follow it for this request. The files it mentions are in {dir}."
            )
        } else {
            format!("The user ran their own command /{name}. Do what it says.")
        };
        if text.contains("!`") || text.contains("```!") {
            lead.push_str(
                " Where it has !`a command` or a ```! block, run that command yourself and use its output.",
            );
        }
        Some(format!("{lead}\n\n{text}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn somewhere() -> Where {
        let root = std::env::temp_dir().join(format!("zown-typed-{}", crate::util::new_id()));
        std::fs::create_dir_all(root.join("home")).unwrap();
        Where {
            home: root.join("home"),
            account: Some(root.join("home/.claude-2")),
            claude: vec![root.join("home/.claude-2"), root.join("home/.claude-3")],
            codex: Vec::new(),
            projects: vec![root.join("one"), root.join("two")],
        }
    }

    #[test]
    fn finds_commands_and_skills_and_settles_clashes() {
        let w = somewhere();
        put(
            &w.home,
            ".claude-2/skills/tides/SKILL.md",
            "---\nname: tides\ndescription: Reads tide tables\n---\nRead them.",
        );
        put(
            &w.home,
            ".claude-3/commands/ship.md",
            "# Ship it\nAll of it.",
        );
        put(&w.home, ".codex/prompts/draft.md", "Draft $1.");
        put(
            &w.home,
            ".claude/skills/hidden/SKILL.md",
            "---\ndescription: x\nuser-invocable: false\n---\nx",
        );
        put(
            &w.projects[0],
            ".claude/commands/front/part.md",
            "---\ndescription: \"Make: a part\"\nargument-hint: [name] [size]\n---\nMake $0.",
        );
        put(&w.projects[0], ".claude/commands/tides.md", "Not this one.");
        put(&w.projects[1], ".claude/commands/bad name.md", "No.");

        let list = w.list();
        let names: Vec<_> = list.iter().map(|t| t.shown.name.as_str()).collect();
        assert_eq!(names, ["tides", "ship", "front:part", "draft"]);
        assert!(list[0].shown.skill && list[0].known_to_claude);
        assert_eq!(list[1].shown.description, "Ship it");
        assert!(!list[1].known_to_claude);
        assert_eq!(list[2].shown.description, "Make: a part");
        assert_eq!(list[2].shown.hint.as_deref(), Some("[name] [size]"));
        assert!(list[2].shown.project && list[2].known_to_claude);
        let draft = w.find("draft").unwrap().filled("a plan").unwrap();
        assert!(draft.ends_with("Draft a."), "{draft}");
        let tides = w.find("tides").unwrap().filled("for May").unwrap();
        assert!(tides.contains("skills") && tides.ends_with("ARGUMENTS: for May"));
        std::fs::remove_dir_all(w.home.parent().unwrap()).unwrap();
    }

    #[test]
    fn fills_in_what_was_typed() {
        let f = |body, args| fill(body, args, &["issue".into(), "branch".into()], 0);
        assert_eq!(f("Fix $ARGUMENTS now", "12 main"), "Fix 12 main now");
        assert_eq!(f("$0 then $1 then $2", "\"a b\" c"), "a b then c then $2");
        assert_eq!(f("$ARGUMENTS[1]!", "a it's"), "it's!");
        assert_eq!(f("Fix $issue on $branch.", "12"), "Fix 12 on .");
        assert_eq!(f("Costs \\$1.00 in $HOME", ""), "Costs $1.00 in $HOME");
        assert_eq!(f("Just do it", "fast"), "Just do it\n\nARGUMENTS: fast");
        assert_eq!(fill("$1 and $2", "a b", &[], 1), "a and b");
    }
}
