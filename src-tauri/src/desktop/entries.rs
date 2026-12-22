use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::error::{AppError, AppResult};

#[cfg(not(windows))]
const MARK: &str = "Added by ZOwnCode";
const LABEL: &str = "Open in ZOwnCode";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CommandState {
    pub built_in: bool,
    pub installed: bool,
    pub path: String,
    pub reachable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FolderMenuState {
    pub places: Vec<String>,
    pub installed: bool,
}

fn write(path: &Path, text: &str, runnable: bool) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)?;
    #[cfg(unix)]
    if runnable {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = runnable;
    Ok(())
}

#[cfg(not(windows))]
fn ours(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|t| t.contains(MARK))
}

#[cfg(windows)]
fn ours(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|t| t.contains("zowncode.exe"))
}

fn remove(path: &Path) -> AppResult<()> {
    if path.exists() && ours(path) {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn folders_on_path() -> Vec<PathBuf> {
    crate::shellenv::dirs()
}

fn built_in(program: &Path) -> bool {
    folders_on_path().iter().any(|d| {
        let there = d.join(if cfg!(windows) {
            "zowncode.exe"
        } else {
            "zowncode"
        });
        !ours(&there)
            && dunce::canonicalize(&there)
                .ok()
                .zip(dunce::canonicalize(program).ok())
                .is_some_and(|(a, b)| a == b)
    })
}

fn command_file() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let local = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(local).join("Microsoft/WindowsApps/zowncode.cmd"))
    }
    #[cfg(not(windows))]
    {
        let home = super::home()?;
        let own = home.join(".local/bin");
        let on_path = folders_on_path();
        let places = [
            own.clone(),
            home.join("bin"),
            "/opt/homebrew/bin".into(),
            "/usr/local/bin".into(),
        ];
        let place = places
            .into_iter()
            .find(|d| on_path.contains(d) && d.is_dir() && writable(d))
            .unwrap_or(own);
        Some(place.join("zowncode"))
    }
}

#[cfg(not(windows))]
fn writable(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(dir.as_os_str().as_bytes())
        .is_ok_and(|d| unsafe { libc::access(d.as_ptr(), libc::W_OK) } == 0)
}

fn command_text(program: &Path) -> String {
    #[cfg(windows)]
    {
        format!(
            "@echo off\r\nstart \"\" \"{}\" %*\r\n",
            program.display().to_string().replace('%', "%%")
        )
    }
    #[cfg(not(windows))]
    {
        format!(
            "#!/bin/sh\n# {MARK}\nexec {} \"$@\"\n",
            sh_quote(&program.to_string_lossy())
        )
    }
}

pub fn command_state() -> CommandState {
    let program = super::own_program();
    if built_in(&program) {
        return CommandState {
            built_in: true,
            installed: true,
            path: program.to_string_lossy().into_owned(),
            reachable: true,
        };
    }
    let Some(file) = command_file() else {
        return CommandState::default();
    };
    CommandState {
        built_in: false,
        installed: ours(&file),
        reachable: file
            .parent()
            .is_some_and(|d| folders_on_path().iter().any(|p| p == d)),
        path: super::tilde(&file.to_string_lossy()),
    }
}

pub fn set_command(on: bool) -> AppResult<()> {
    let file =
        command_file().ok_or_else(|| AppError::internal("There is no folder for the command."))?;
    if !on {
        return remove(&file);
    }
    if file.exists() && !ours(&file) {
        return Err(AppError::invalid(format!(
            "{} already exists and isn't from ZOwnCode, so it was left alone.",
            super::tilde(&file.to_string_lossy())
        )));
    }
    write(&file, &command_text(&super::own_program()), true)
}

pub fn refresh() {
    if command_file().is_some_and(|f| ours(&f))
        && !built_in(&super::own_program())
        && let Err(e) = set_command(true)
    {
        log::warn!("could not refresh the zowncode command: {}", e.message);
    }
    if folder_menu_state().installed
        && let Err(e) = set_folder_menu(true)
    {
        log::warn!("could not refresh the folder menu: {}", e.message);
    }
}

#[cfg(target_os = "linux")]
mod menu {
    use super::*;

    pub struct Entry {
        pub place: &'static str,
        pub program: &'static str,
        pub file: PathBuf,
        pub text: String,
        pub runnable: bool,
    }

    pub fn desktop_quote(text: &str) -> String {
        let mut out = String::from("\"");
        for c in text.chars() {
            match c {
                '"' | '`' | '$' => {
                    out.push_str("\\\\");
                    out.push(c);
                }
                '\\' => out.push_str("\\\\\\\\"),
                '%' => out.push_str("%%"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    fn script(program: &Path, selected: &str) -> String {
        let program = sh_quote(&program.to_string_lossy());
        format!(
            "#!/bin/sh\n# {MARK}\nfirst=$(printf '%s\\n' \"${selected}\" | head -n 1)\nexec {program} \"${{first:-$PWD}}\"\n"
        )
    }

    pub fn entries(data: &Path, config: &Path, program: &Path) -> Vec<Entry> {
        let exec = desktop_quote(&program.to_string_lossy());
        let kde = format!(
            "[Desktop Entry]\n# {MARK}\nType=Service\nMimeType=inode/directory;\nActions=openInZOwnCode;\n\n[Desktop Action openInZOwnCode]\nName={LABEL}\nIcon=zowncode\nExec={exec} %f\n"
        );
        let nemo = format!(
            "[Nemo Action]\n# {MARK}\nActive=true\nName={LABEL}\nComment={LABEL}\nExec={exec} %F\nIcon-Name=zowncode\nSelection=s\nExtensions=dir;\nQuote=double\n"
        );
        let send_to = format!(
            "[Desktop Entry]\n# {MARK}\nType=Application\nVersion=1.0\nName=ZOwnCode\nIcon=zowncode\nExec={exec} %f\nMimeType=inode/directory;\nNoDisplay=true\n"
        );
        let des_ema = format!(
            "[Desktop Entry]\n# {MARK}\nType=Action\nName={LABEL}\nIcon=zowncode\nProfiles=folder;\n\n[X-Action-Profile folder]\nMimeTypes=inode/directory;\nSelectionCount==1\nExec={exec} %f\n"
        );
        vec![
            Entry {
                place: "Dolphin",
                program: "dolphin",
                file: data.join("kio/servicemenus/zowncode.desktop"),
                text: kde,
                runnable: true,
            },
            Entry {
                place: "Files",
                program: "nautilus",
                file: data.join("nautilus/scripts").join(LABEL),
                text: script(program, "NAUTILUS_SCRIPT_SELECTED_FILE_PATHS"),
                runnable: true,
            },
            Entry {
                place: "Nemo",
                program: "nemo",
                file: data.join("nemo/actions/zowncode.nemo_action"),
                text: nemo,
                runnable: false,
            },
            Entry {
                place: "Caja",
                program: "caja",
                file: config.join("caja/scripts").join(LABEL),
                text: script(program, "CAJA_SCRIPT_SELECTED_FILE_PATHS"),
                runnable: true,
            },
            Entry {
                place: "Thunar",
                program: "thunar",
                file: data.join("Thunar/sendto/zowncode.desktop"),
                text: send_to,
                runnable: false,
            },
            Entry {
                place: "PCManFM",
                program: "pcmanfm-qt",
                file: data.join("file-manager/actions/zowncode.desktop"),
                text: des_ema,
                runnable: false,
            },
        ]
    }

    pub fn here() -> Vec<Entry> {
        let Some(home) = super::super::home() else {
            return Vec::new();
        };
        let dir = |name: &str, or: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(or))
        };
        let on_path = folders_on_path();
        entries(
            &dir("XDG_DATA_HOME", ".local/share"),
            &dir("XDG_CONFIG_HOME", ".config"),
            &super::super::own_program(),
        )
        .into_iter()
        .filter(|e| on_path.iter().any(|d| d.join(e.program).is_file()))
        .collect()
    }
}

#[cfg(target_os = "linux")]
pub fn folder_menu_state() -> FolderMenuState {
    let here = menu::here();
    FolderMenuState {
        installed: here.iter().any(|e| ours(&e.file)),
        places: here.iter().map(|e| e.place.to_string()).collect(),
    }
}

#[cfg(target_os = "linux")]
pub fn set_folder_menu(on: bool) -> AppResult<()> {
    for e in menu::here() {
        if !on {
            remove(&e.file)?;
        } else if !e.file.exists() || ours(&e.file) {
            write(&e.file, &e.text, e.runnable)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
mod registry {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    use super::*;

    const PLACES: [(&str, &str); 3] = [
        ("Directory", "%1"),
        ("Directory\\Background", "%V"),
        ("Drive", "%1"),
    ];

    fn key(place: &str) -> String {
        format!("Software\\Classes\\{place}\\shell\\ZOwnCode")
    }

    pub fn there() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(key(PLACES[0].0))
            .is_ok()
    }

    pub fn set(on: bool) -> AppResult<()> {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let program = super::super::own_program();
        let program = program.display();
        for (place, what) in PLACES {
            if on {
                let (entry, _) = user.create_subkey(key(place))?;
                entry.set_value("", &LABEL)?;
                entry.set_value("Icon", &format!("\"{program}\""))?;
                let (command, _) = entry.create_subkey("command")?;
                command.set_value("", &format!("\"{program}\" \"{what}\""))?;
            } else if user.open_subkey(key(place)).is_ok() {
                user.delete_subkey_all(key(place))?;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
pub fn folder_menu_state() -> FolderMenuState {
    FolderMenuState {
        places: vec!["Explorer".into()],
        installed: registry::there(),
    }
}

#[cfg(windows)]
pub fn set_folder_menu(on: bool) -> AppResult<()> {
    registry::set(on)
}

#[cfg(target_os = "macos")]
pub fn folder_menu_state() -> FolderMenuState {
    FolderMenuState {
        places: Vec::new(),
        installed: false,
    }
}

#[cfg(target_os = "macos")]
pub fn set_folder_menu(_on: bool) -> AppResult<()> {
    let _ = LABEL;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_command_survives_odd_paths() {
        let text = command_text(Path::new("/opt/it's here/ZOwnCode.AppImage"));
        assert!(text.starts_with("#!/bin/sh\n"));
        assert!(text.contains(MARK));
        assert!(text.contains("exec '/opt/it'\\''s here/ZOwnCode.AppImage' \"$@\""));
    }

    #[test]
    fn leaves_files_of_others_alone() {
        let dir = std::env::temp_dir().join(format!("zown-entries-{}", crate::util::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let theirs = dir.join("zowncode");
        std::fs::write(&theirs, "#!/bin/sh\necho mine\n").unwrap();
        remove(&theirs).unwrap();
        assert!(theirs.exists());
        let own = dir.join("deep/er/zowncode");
        write(&own, &command_text(Path::new("/usr/bin/true")), true).unwrap();
        assert!(ours(&own));
        assert!(std::process::Command::new(&own).status().unwrap().success());
        remove(&own).unwrap();
        assert!(!own.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn every_file_manager_gets_its_own_entry() {
        let all = menu::entries(
            Path::new("/d"),
            Path::new("/c"),
            Path::new("/opt/a b/$x/zowncode"),
        );
        assert_eq!(all.len(), 6);
        for e in &all {
            assert!(e.text.contains(MARK), "{}", e.place);
            assert!(e.text.contains("/opt/a b/"), "{}", e.place);
        }
        assert_eq!(menu::desktop_quote("a$b%c"), "\"a\\\\$b%%c\"");
        let kde = &all[0];
        assert_eq!(kde.file, Path::new("/d/kio/servicemenus/zowncode.desktop"));
        assert!(kde.runnable);
    }
}
