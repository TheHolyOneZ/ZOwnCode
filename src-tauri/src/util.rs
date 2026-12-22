use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

pub fn reveal(text: &str) -> std::borrow::Cow<'_, str> {
    let hidden = |c: char| {
        matches!(c,
            '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}')
            || (c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
    };
    if !text.contains(hidden) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        if hidden(c) {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out.into()
}

pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    replace_file(path, bytes, false)
}

pub fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    replace_file(path, bytes, true)
}

fn replace_file(path: &std::path::Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    use std::io::Write;
    if must_keep_inode(path) {
        return std::fs::write(path, bytes);
    }
    let dir = path.parent().unwrap_or(std::path::Path::new("."));
    let temp = dir.join(format!(".{}.zowncode-tmp", new_id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = match options.open(&temp) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return std::fs::write(path, bytes);
        }
        Err(e) => return Err(e),
    };
    let existing = std::fs::metadata(path).ok().map(|m| m.permissions());
    let written = (|| {
        file.write_all(bytes)?;
        file.sync_data()?;
        drop(file);
        match existing {
            _ if private => {}
            Some(p) => std::fs::set_permissions(&temp, p)?,
            None => default_mode(&temp)?,
        }
        std::fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

#[cfg(unix)]
fn must_keep_inode(path: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let me = unsafe { libc::geteuid() };
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink() || m.nlink() > 1 || m.uid() != me)
}

#[cfg(not(unix))]
fn must_keep_inode(path: &std::path::Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink())
}

#[cfg(unix)]
fn default_mode(temp: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    static MODE: std::sync::LazyLock<u32> = std::sync::LazyLock::new(|| {
        let probe = std::env::temp_dir().join(format!("zowncode-{}", new_id()));
        let mode = std::fs::File::create_new(&probe)
            .and_then(|f| f.metadata())
            .map(|m| m.permissions().mode() & 0o777)
            .unwrap_or(0o644);
        let _ = std::fs::remove_file(&probe);
        mode
    });
    std::fs::set_permissions(temp, std::fs::Permissions::from_mode(*MODE))
}

#[cfg(not(unix))]
fn default_mode(_: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_are_shown() {
        assert_eq!(reveal("ls -la\n"), "ls -la\n");
        assert_eq!(reveal("rm \u{202e}x\u{200b}"), "rm \\u{202e}x\\u{200b}");
    }

    #[test]
    fn atomic_writes_replace_and_leave_nothing_behind() {
        let dir = std::env::temp_dir().join(new_id());
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.sh");
        write_atomic(&file, b"one").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        write_atomic(&file, b"two").unwrap();
        let key = dir.join("key");
        write_private(&key, b"k").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&key).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        std::fs::remove_file(&key).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o755);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
