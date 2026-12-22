use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Claude,
    Codex,
}

impl Tool {
    fn command(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    fn marks(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &[".credentials.json", ".claude.json"],
            Self::Codex => &["auth.json"],
        }
    }

    fn of_variable(name: &str) -> Self {
        if name.eq_ignore_ascii_case("CODEX_HOME") {
            Self::Codex
        } else {
            Self::Claude
        }
    }

    fn default_dir(self, home: &Path) -> PathBuf {
        home.join(match self {
            Self::Claude => ".claude",
            Self::Codex => ".codex",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub tool: Tool,
    pub dir: PathBuf,
    pub name: Option<String>,
}

const STARTUP_FILES: &[&str] = &[
    ".bashrc",
    ".bash_aliases",
    ".bash_profile",
    ".profile",
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".aliases",
    ".config/fish/config.fish",
    ".config/nushell/config.nu",
    ".config/nushell/env.nu",
    "Documents/PowerShell/Microsoft.PowerShell_profile.ps1",
    "Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1",
];

const STARTUP_DIRS: &[&str] = &[".config/fish/conf.d", ".config/fish/functions", ".zshrc.d"];

const MAX_STARTUP_FILE: u64 = 512 * 1024;

fn startup_texts(home: &Path) -> Vec<String> {
    let read = |p: PathBuf| {
        let small = std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() < MAX_STARTUP_FILE);
        small.then(|| std::fs::read(&p).ok()).flatten()
    };
    let listed = STARTUP_DIRS
        .iter()
        .filter_map(|d| std::fs::read_dir(home.join(d)).ok())
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()));
    STARTUP_FILES
        .iter()
        .map(|f| home.join(f))
        .chain(listed)
        .filter_map(read)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect()
}

fn expand(raw: &str, home: &Path) -> Option<PathBuf> {
    let raw = raw.trim().replace('\\', "/");
    let home = home.to_string_lossy();
    let mut full = raw;
    for name in ["${HOME}", "$HOME", "$env:USERPROFILE", "%USERPROFILE%", "~"] {
        if let Some(rest) = full.strip_prefix(name) {
            full = format!("{home}{rest}");
            break;
        }
    }
    let path = PathBuf::from(full.trim_end_matches('/'));
    (path.is_absolute() && !full.contains('$')).then_some(path)
}

#[derive(Default)]
struct Shortcuts {
    folders: Vec<Login>,
    plain: Vec<(Tool, String)>,
}

fn shortcuts(text: &str, home: &Path) -> Shortcuts {
    static FOLDER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\b(CLAUDE_CONFIG_DIR|CODEX_HOME)["']?\s*[= ]\s*(?:"([^"]+)"|'([^']+)'|([^\s"';]+))"#)
            .unwrap()
    });
    static ALIAS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*(?:alias|abbr)\s+(?:-\S+\s+)*([\w.-]+)[\s=]+(.*)$").unwrap()
    });
    static FUNCTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*(?:function\s+([\w.-]+)|([\w.-]+)\s*\(\)|def\s+([\w.-]+))").unwrap()
    });
    let mut out = Shortcuts::default();
    let mut function: Option<String> = None;
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if let Some(c) = FUNCTION.captures(line) {
            function = c
                .iter()
                .skip(1)
                .flatten()
                .next()
                .map(|m| m.as_str().to_string());
        }
        let alias = ALIAS.captures(line);
        let name = alias
            .as_ref()
            .map(|c| c[1].to_string())
            .or_else(|| function.clone());
        let folder = FOLDER.captures(line).and_then(|c| {
            let raw = c.get(2).or(c.get(3)).or(c.get(4))?.as_str();
            Some((Tool::of_variable(&c[1]), expand(raw, home)?))
        });
        if let Some((tool, dir)) = folder {
            out.folders.push(Login { tool, dir, name });
        } else if let Some(c) = &alias {
            let target = c[2].trim().trim_matches(['"', '\'']).trim();
            for tool in [Tool::Claude, Tool::Codex] {
                if target == tool.command() && &c[1] != target {
                    out.plain.push((tool, c[1].to_string()));
                }
            }
        }
        if matches!(line.trim(), "}" | "end") {
            function = None;
        }
    }
    out
}

fn holds_login(tool: Tool, dir: &Path) -> bool {
    tool.marks().iter().any(|m| dir.join(m).is_file())
}

fn beside_the_default(home: &Path) -> Vec<Login> {
    [home.to_path_buf(), home.join(".config")]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let bare = name.trim_start_matches('.');
            let tool = [Tool::Claude, Tool::Codex]
                .into_iter()
                .find(|t| bare.starts_with(t.command()))?;
            Some(Login {
                tool,
                dir: e.path(),
                name: None,
            })
        })
        .collect()
}

pub fn find_in(home: &Path) -> Vec<Login> {
    let mut found: Vec<Login> = startup_texts(home)
        .iter()
        .flat_map(|t| shortcuts(t, home).folders)
        .collect();
    let mut beside = beside_the_default(home);
    beside.sort_by(|a, b| a.dir.cmp(&b.dir));
    found.extend(beside);
    let mut out: Vec<Login> = Vec::new();
    for l in found {
        let real = dunce::canonicalize(&l.dir).unwrap_or_else(|_| l.dir.clone());
        let default = l.tool.default_dir(home);
        let is_default = real == dunce::canonicalize(&default).unwrap_or(default);
        if is_default || !holds_login(l.tool, &real) {
            continue;
        }
        match out.iter_mut().find(|o| o.dir == real) {
            Some(o) => o.name = o.name.take().or(l.name),
            None => out.push(Login { dir: real, ..l }),
        }
    }
    out
}

pub fn find() -> Vec<Login> {
    super::claude_code::home()
        .map(|h| find_in(&h))
        .unwrap_or_default()
}

pub fn default_name(tool: Tool) -> Option<String> {
    let home = super::claude_code::home()?;
    startup_texts(&home)
        .iter()
        .flat_map(|t| shortcuts(t, &home).plain)
        .find(|(t, _)| *t == tool)
        .map(|(_, name)| name)
}

pub fn short_path(dir: &Path) -> String {
    super::claude_code::home()
        .and_then(|h| dir.strip_prefix(&h).ok().map(Path::to_path_buf))
        .map(|rest| format!("~/{}", rest.to_string_lossy()))
        .unwrap_or_else(|| dir.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRIVE: &str = if cfg!(windows) { "C:" } else { "" };

    fn at(path: &str) -> PathBuf {
        PathBuf::from(format!("{DRIVE}{path}"))
    }

    #[test]
    fn shortcuts_name_the_folders() {
        let home = at("/home/a");
        let text = format!(
            "alias claude1 'claude'\n\
            alias claude2 'env CLAUDE_CONFIG_DIR=$HOME/.claude-acc2 claude'\n\
            alias claude3='CLAUDE_CONFIG_DIR=~/.claude-acc3 claude'\n\
            # alias old='CLAUDE_CONFIG_DIR=~/.claude-old claude'\n\
            work() {{\n  CODEX_HOME=\"{DRIVE}/srv/my codex\" codex \"$@\"\n}}\n\
            export CLAUDE_CONFIG_DIR=$XDG_CONFIG_HOME/claude\n"
        );
        let s = shortcuts(&text, &home);
        let seen: Vec<(PathBuf, Option<&str>)> = s
            .folders
            .iter()
            .map(|l| (l.dir.clone(), l.name.as_deref()))
            .collect();
        assert_eq!(
            seen,
            [
                (at("/home/a/.claude-acc2"), Some("claude2")),
                (at("/home/a/.claude-acc3"), Some("claude3")),
                (at("/srv/my codex"), Some("work")),
            ]
        );
        assert_eq!(s.folders[2].tool, Tool::Codex);
        assert_eq!(s.plain, [(Tool::Claude, "claude1".to_string())]);
    }

    #[test]
    fn fish_functions_and_powershell_count_too() {
        let home = at("/home/a");
        let fish =
            "function claude4\n    set -lx CLAUDE_CONFIG_DIR $HOME/.c4\n    claude $argv\nend\n";
        let s = shortcuts(fish, &home);
        assert_eq!(s.folders[0].name.as_deref(), Some("claude4"));
        assert_eq!(s.folders[0].dir, at("/home/a/.c4"));
        let ps =
            "function claude5 { $env:CLAUDE_CONFIG_DIR = \"$env:USERPROFILE\\.claude5\"; claude }";
        let s = shortcuts(ps, &home);
        assert_eq!(s.folders[0].name.as_deref(), Some("claude5"));
        assert_eq!(s.folders[0].dir, at("/home/a/.claude5"));
    }

    #[test]
    fn only_folders_with_a_login_are_found() {
        let home = std::env::temp_dir().join(format!("zown-logins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for (dir, file) in [
            (".claude", ".credentials.json"),
            (".claude-acc2", ".credentials.json"),
            (".claude-empty", "notes.txt"),
            (".codex-work", "auth.json"),
            (".codex", "auth.json"),
        ] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
            std::fs::write(home.join(dir).join(file), "{}").unwrap();
        }
        std::fs::write(
            home.join(".zshrc"),
            "alias claude2='CLAUDE_CONFIG_DIR=$HOME/.claude-acc2 claude'\n\
             alias gone='CLAUDE_CONFIG_DIR=$HOME/.claude-gone claude'\n",
        )
        .unwrap();
        let found = find_in(&home);
        let names: Vec<(String, Option<String>)> = found
            .iter()
            .map(|l| {
                (
                    l.dir.file_name().unwrap().to_string_lossy().into_owned(),
                    l.name.clone(),
                )
            })
            .collect();
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(
            names,
            [
                (".claude-acc2".to_string(), Some("claude2".to_string())),
                (".codex-work".to_string(), None),
            ]
        );
    }
}
