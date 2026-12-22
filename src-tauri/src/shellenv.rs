#[cfg(unix)]
use std::ffi::OsStr;
use std::ffi::OsString;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
pub const FROM_TERMINAL: &str = "ZOWNCODE_FROM_TERMINAL";
#[cfg(unix)]
const MARK: &str = "__zowncode_path__";

static FOUND: OnceLock<Option<OsString>> = OnceLock::new();

pub fn path() -> Option<OsString> {
    FOUND.get().cloned().flatten()
}

pub fn dirs() -> Vec<PathBuf> {
    path()
        .or_else(|| std::env::var_os("PATH"))
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

#[cfg(windows)]
pub fn learn() {}

#[cfg(unix)]
pub fn learn() {
    use std::io::IsTerminal;

    if std::io::stdin().is_terminal() || std::env::var_os(FROM_TERMINAL).is_some() {
        return;
    }
    std::thread::spawn(|| {
        let shell = login_shell();
        let started = Instant::now();
        let found = ask(&shell, Duration::from_secs(8)).map(|p| {
            merge(
                &p,
                &std::env::var_os("PATH").unwrap_or_default(),
                std::env::var_os("APPDIR").as_deref(),
            )
        });
        match &found {
            Some(_) => log::debug!(
                "read the PATH from {} in {} ms",
                shell.display(),
                started.elapsed().as_millis()
            ),
            None => log::warn!("{} didn't say what its PATH is", shell.display()),
        }
        let _ = FOUND.set(found);
    });
}

#[cfg(unix)]
fn merge(shell: &OsStr, inherited: &OsStr, bundle: Option<&OsStr>) -> OsString {
    let mut seen = std::collections::HashSet::new();
    let dirs: Vec<PathBuf> = std::env::split_paths(shell)
        .chain(std::env::split_paths(inherited))
        .filter(|d| d.is_absolute())
        .filter(|d| bundle.is_none_or(|b| b.is_empty() || !d.starts_with(b)))
        .filter(|d| seen.insert(d.clone()))
        .collect();
    std::env::join_paths(dirs).unwrap_or_else(|_| inherited.to_owned())
}

#[cfg(unix)]
pub fn login_shell() -> PathBuf {
    std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|s| s.is_file())
        .or_else(passwd_shell)
        .unwrap_or_else(|| "/bin/sh".into())
}

#[cfg(unix)]
fn passwd_shell() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut text = vec![0; 16 * 1024];
    let mut out = std::ptr::null_mut();
    let code = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &mut entry,
            text.as_mut_ptr(),
            text.len(),
            &mut out,
        )
    };
    if code != 0 || out.is_null() || entry.pw_shell.is_null() {
        return None;
    }
    let shell = unsafe { std::ffi::CStr::from_ptr(entry.pw_shell) };
    Some(PathBuf::from(OsStr::from_bytes(shell.to_bytes()))).filter(|s| s.is_file())
}

#[cfg(unix)]
fn ask(shell: &Path, limit: Duration) -> Option<OsString> {
    use std::io::Read;
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::process::CommandExt;

    let known = ["bash", "zsh", "fish", "ksh", "sh", "dash"];
    let name = shell.file_name().and_then(OsStr::to_str).unwrap_or("");
    let shell = if known.contains(&name) {
        shell
    } else {
        Path::new("/bin/sh")
    };
    let line = format!("printf %s {MARK}; printenv PATH; printf %s {MARK}");
    let mut cmd = std::process::Command::new(shell);
    cmd.args(["-i", "-l", "-c", &line])
        .env("ZOWNCODE_READING_ENV", "1")
        .env("TERM", "dumb")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    for leaked in crate::tools::shell::leaked_env() {
        cmd.env_remove(leaked);
    }
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let mut buf = [0; 4096];
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 {
                break;
            }
            all.extend_from_slice(&buf[..n]);
            if let Some(found) = between(&all) {
                let _ = tx.send(found);
                return;
            }
        }
    });
    let found = rx.recv_timeout(limit).ok();
    unsafe {
        libc::killpg(child.id() as i32, libc::SIGKILL);
    }
    let _ = child.wait();
    found.filter(|p| !p.is_empty()).map(OsString::from_vec)
}

#[cfg(unix)]
fn between(all: &[u8]) -> Option<Vec<u8>> {
    let mark = MARK.as_bytes();
    let find = |from: usize| {
        all[from..]
            .windows(mark.len())
            .position(|w| w == mark)
            .map(|at| at + from)
    };
    let start = find(0)? + mark.len();
    let end = find(start)?;
    Some(all[start..end].trim_ascii().to_vec())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(name: &str, body: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("zown-shellenv-{}", crate::util::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(name);
        std::fs::write(&file, body).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        (dir, file)
    }

    #[test]
    fn puts_the_shells_folders_first_and_drops_the_bundles_own() {
        let merged = merge(
            OsStr::new("/home/a/.nvm/bin:/usr/bin:relative"),
            OsStr::new("/tmp/.mount_Z/usr/bin:/usr/bin:/opt/x"),
            Some(OsStr::new("/tmp/.mount_Z")),
        );
        assert_eq!(merged, "/home/a/.nvm/bin:/usr/bin:/opt/x");
    }

    #[test]
    fn reads_the_path_between_the_noise() {
        let (dir, shell) = script(
            "bash",
            &format!(
                "#!/bin/sh\necho 'Welcome back!'\nprintf %s {MARK}\necho /a/bin:/b/bin\nprintf %s {MARK}\necho bye\nsleep 30 &\n"
            ),
        );
        let started = Instant::now();
        assert_eq!(
            ask(&shell, Duration::from_secs(5)).unwrap(),
            "/a/bin:/b/bin"
        );
        assert!(started.elapsed() < Duration::from_secs(4));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn gives_up_on_a_shell_that_hangs() {
        let (dir, shell) = script("zsh", "#!/bin/sh\nsleep 30\n");
        let started = Instant::now();
        assert!(ask(&shell, Duration::from_millis(300)).is_none());
        assert!(started.elapsed() < Duration::from_secs(3));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn knows_the_login_shell() {
        assert!(login_shell().is_file());
    }
}
