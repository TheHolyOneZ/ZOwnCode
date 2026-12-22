use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use super::Desktop;
use crate::domain::Project;
use crate::error::AppResult;

pub const EVENT: &str = "desktop://go";

const HELP: &str = "\
Usage: zowncode [folder or file] [message]

Opens the folder as a project and starts a new chat in it. A file opens the
project it belongs to and mentions the file. The message is only filled in,
you send it yourself.

Options:
  -m, --message <text>  Fill in the message box
  -n, --new             Start a new chat
      --foreground      Keep running in this terminal and print the log
  -v, --version         Print the version
  -h, --help            Print this help";

#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum GoTo {
    Project {
        project: Project,
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    Chat {
        chat_id: String,
    },
    NewChat {
        #[ts(optional)]
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    Composer {},
    Settings {},
    Failed {
        message: String,
    },
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cli {
    pub target: Option<String>,
    pub message: Option<String>,
    pub new_chat: bool,
    pub foreground: bool,
    pub token: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Run(Cli),
    Print(String),
    Wrong(String),
}

pub fn parse(args: &[String]) -> Parsed {
    let mut cli = Cli::default();
    let mut plain = Vec::new();
    let mut rest = args.iter().skip(1);
    let mut only_plain = false;
    while let Some(arg) = rest.next() {
        if only_plain || !arg.starts_with('-') || arg == "-" {
            plain.push(arg.clone());
            continue;
        }
        let (name, value) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        match name {
            "--" => only_plain = true,
            "-h" | "--help" => return Parsed::Print(HELP.into()),
            "-v" | "-V" | "--version" => {
                return Parsed::Print(format!("ZOwnCode {}", env!("CARGO_PKG_VERSION")));
            }
            "-n" | "--new" => cli.new_chat = true,
            "--foreground" => cli.foreground = true,
            "-m" | "--message" => match value.or_else(|| rest.next().cloned()) {
                Some(text) => cli.message = Some(text),
                None => return Parsed::Wrong(format!("{name} needs a text after it.")),
            },
            "--activation-token" => cli.token = value.or_else(|| rest.next().cloned()),
            _ => return Parsed::Wrong(format!("Unknown option {arg}.")),
        }
    }
    let mut plain = plain.into_iter();
    cli.target = plain.next();
    let words: Vec<String> = plain.collect();
    if !words.is_empty() && cli.message.is_none() {
        cli.message = Some(words.join(" "));
    }
    cli.message = cli.message.filter(|m| !m.trim().is_empty());
    Parsed::Run(cli)
}

pub fn locate(target: &str, cwd: &Path) -> Option<PathBuf> {
    let from_url = target
        .starts_with("file://")
        .then(|| url::Url::parse(target).ok()?.to_file_path().ok())
        .flatten();
    let path = from_url.unwrap_or_else(|| match target.strip_suffix('"') {
        Some(drive) => PathBuf::from(format!("{drive}{}", std::path::MAIN_SEPARATOR)),
        None => PathBuf::from(target),
    });
    dunce::canonicalize(cwd.join(path)).ok()
}

fn repository(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

fn home_of(file: &Path, known: &[Project]) -> Option<PathBuf> {
    known
        .iter()
        .map(|p| PathBuf::from(&p.path))
        .filter(|p| file.starts_with(p))
        .max_by_key(|p| p.components().count())
        .or_else(|| repository(file))
        .or_else(|| file.parent().map(Path::to_path_buf))
}

fn mention(root: &Path, file: &Path, message: Option<String>) -> String {
    let inside = file.strip_prefix(root).unwrap_or(file);
    let name = inside.to_string_lossy().replace('\\', "/");
    format!("@{name} {}", message.unwrap_or_default())
}

pub fn handle(app: &AppHandle, args: &[String], cwd: &Path) {
    let cli = match parse(args) {
        Parsed::Run(cli) => cli,
        Parsed::Print(_) => return,
        Parsed::Wrong(message) => {
            send(app, GoTo::Failed { message });
            return;
        }
    };
    if let Some(target) = &cli.target {
        send(app, resolve(app, target, cwd, cli.message.clone()));
    } else if cli.new_chat || cli.message.is_some() {
        send(app, GoTo::NewChat { text: cli.message });
    }
}

fn resolve(app: &AppHandle, target: &str, cwd: &Path, message: Option<String>) -> GoTo {
    let Some(path) = locate(target, cwd) else {
        return GoTo::Failed {
            message: format!("There is no file or folder called {target}."),
        };
    };
    let opened = || -> AppResult<GoTo> {
        let state = app.state::<std::sync::Arc<crate::state::AppState>>();
        let (folder, text) = if path.is_dir() {
            (path.clone(), message)
        } else {
            let root = home_of(&path, &state.db.list_projects()?).unwrap_or_else(|| path.clone());
            let text = mention(&root, &path, message);
            (root, Some(text))
        };
        let project =
            crate::commands::projects::add_project(state, folder.to_string_lossy().into_owned())?;
        Ok(GoTo::Project { project, text })
    };
    opened().unwrap_or_else(|e| GoTo::Failed { message: e.message })
}

pub fn send(app: &AppHandle, to: GoTo) {
    if let Some(d) = app.try_state::<Desktop>() {
        super::held(&d.waiting).push(to);
        let _ = app.emit(EVENT, ());
    }
}

#[cfg(windows)]
fn use_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    unsafe {
        AttachConsole(u32::MAX);
    }
}

#[cfg(not(windows))]
fn use_console() {}

pub fn before_start(args: &[String]) -> Option<i32> {
    let cli = match parse(args) {
        Parsed::Print(text) => {
            use_console();
            println!("{text}");
            return Some(0);
        }
        Parsed::Wrong(message) => {
            use_console();
            eprintln!("{message}\n\n{HELP}");
            return Some(2);
        }
        Parsed::Run(cli) => cli,
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    if let Some(target) = &cli.target
        && locate(target, &cwd).is_none()
    {
        use_console();
        eprintln!("There is no file or folder called {target}.");
        return Some(1);
    }
    #[cfg(unix)]
    return unix_start(args, &cli, &cwd);
    #[cfg(not(unix))]
    None
}

#[cfg(unix)]
fn unix_start(args: &[String], cli: &Cli, cwd: &Path) -> Option<i32> {
    use std::io::IsTerminal;
    use std::os::unix::process::CommandExt;

    let asked = cli.target.is_some() || cli.message.is_some() || cli.new_chat;
    let in_terminal = std::io::stdout().is_terminal() || std::io::stderr().is_terminal();
    let token = cli.token.is_none().then(desktop_token).flatten();
    if in_terminal && !cli.foreground && (asked || !cfg!(debug_assertions)) {
        let mut cmd = std::process::Command::new(super::own_program());
        cmd.args(args.iter().skip(1));
        if let Some(token) = token {
            cmd.arg(format!("--activation-token={token}"));
        }
        cmd.current_dir(cwd)
            .env(crate::shellenv::FROM_TERMINAL, "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        for name in crate::tools::shell::leaked_env() {
            cmd.env_remove(name);
        }
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        return match cmd.spawn() {
            Ok(_) => Some(0),
            Err(e) => {
                eprintln!("ZOwnCode couldn't start: {e}");
                Some(1)
            }
        };
    }
    if let (Some(token), Ok(program)) = (token, std::env::current_exe()) {
        let failed = std::process::Command::new(program)
            .args(args.iter().skip(1))
            .arg(format!("--activation-token={token}"))
            .exec();
        log::debug!("could not pass the activation token on: {failed}");
    }
    None
}

#[cfg(unix)]
fn desktop_token() -> Option<String> {
    if cfg!(target_os = "macos") {
        return None;
    }
    ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Cli {
        let args: Vec<String> = std::iter::once("zowncode")
            .chain(args.iter().copied())
            .map(str::to_owned)
            .collect();
        match parse(&args) {
            Parsed::Run(cli) => cli,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn reads_a_folder_and_a_message() {
        let cli = run(&[".", "why", "does", "it", "fail"]);
        assert_eq!(cli.target.as_deref(), Some("."));
        assert_eq!(cli.message.as_deref(), Some("why does it fail"));
        let cli = run(&["-m", "hello there", "--activation-token=kwin-7", "-n"]);
        assert_eq!(cli.target, None);
        assert_eq!(cli.message.as_deref(), Some("hello there"));
        assert_eq!(cli.token.as_deref(), Some("kwin-7"));
        assert!(cli.new_chat);
        assert_eq!(run(&["--", "-odd"]).target.as_deref(), Some("-odd"));
        assert_eq!(run(&[]), Cli::default());
    }

    #[test]
    fn explains_itself() {
        let parsed = |a: &str| parse(&["zowncode".to_string(), a.to_string()]);
        assert!(matches!(parsed("--help"), Parsed::Print(t) if t.contains("Usage")));
        assert!(matches!(parsed("-v"), Parsed::Print(t) if t.starts_with("ZOwnCode ")));
        assert!(matches!(parsed("--nope"), Parsed::Wrong(_)));
        assert!(matches!(parsed("-m"), Parsed::Wrong(_)));
    }

    #[test]
    fn finds_paths_and_the_project_a_file_belongs_to() {
        let dir = std::env::temp_dir().join(format!("zown-open-{}", crate::util::new_id()));
        std::fs::create_dir_all(dir.join("repo/.git")).unwrap();
        std::fs::create_dir_all(dir.join("repo/a b")).unwrap();
        std::fs::write(dir.join("repo/a b/x.ts"), "").unwrap();
        let dir = dunce::canonicalize(&dir).unwrap();
        let file = dir.join("repo/a b/x.ts");
        assert_eq!(locate("a b/x.ts", &dir.join("repo")), Some(file.clone()));
        let url = url::Url::from_file_path(&file).unwrap();
        assert_eq!(locate(url.as_str(), &dir), Some(file.clone()));
        assert_eq!(locate("missing", &dir), None);
        assert_eq!(home_of(&file, &[]), Some(dir.join("repo")));
        assert_eq!(
            mention(&dir.join("repo"), &file, Some("what is this?".into())),
            "@a b/x.ts what is this?"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
