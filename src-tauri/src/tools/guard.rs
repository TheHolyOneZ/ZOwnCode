use std::path::{Component, Path, PathBuf};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct Roots {
    pub write: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
}

impl Roots {
    pub fn cwd(&self) -> Option<&Path> {
        self.write.first().map(PathBuf::as_path)
    }

    pub fn resolve_read(&self, input: &str) -> AppResult<PathBuf> {
        let p = self.absolute(input)?;
        let canon = dunce::canonicalize(&p)
            .map_err(|_| AppError::not_found(format!("No such file or folder: {input}")))?;
        if self
            .write
            .iter()
            .chain(&self.read)
            .any(|r| canon.starts_with(r))
        {
            Ok(canon)
        } else {
            Err(outside(input))
        }
    }

    pub fn resolve_write(&self, input: &str) -> AppResult<PathBuf> {
        let p = normalize(&self.absolute(input)?);
        let mut ancestor = p.as_path();
        let mut rest: Vec<std::ffi::OsString> = Vec::new();
        let canon_ancestor = loop {
            match dunce::canonicalize(ancestor) {
                Ok(c) => break c,
                Err(_) => {
                    rest.push(
                        ancestor
                            .file_name()
                            .ok_or_else(|| outside(input))?
                            .to_owned(),
                    );
                    ancestor = ancestor.parent().ok_or_else(|| outside(input))?;
                }
            }
        };
        let mut full = canon_ancestor;
        for part in rest.iter().rev() {
            full.push(part);
        }
        if self.write.iter().any(|r| full.starts_with(r)) {
            Ok(full)
        } else {
            Err(outside(input))
        }
    }

    fn absolute(&self, input: &str) -> AppResult<PathBuf> {
        let input = input.trim();
        if input.is_empty() {
            return self.cwd().map(Path::to_path_buf).ok_or_else(no_project);
        }
        let expanded = if let Some(rest) = input.strip_prefix("~/") {
            std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(|h| PathBuf::from(h).join(rest))
                .unwrap_or_else(|| PathBuf::from(input))
        } else {
            PathBuf::from(input)
        };
        if expanded.is_absolute() {
            return Ok(expanded);
        }
        let cwd = self.cwd().ok_or_else(no_project)?;
        let mut comps = expanded.components();
        if let (Some(Component::Normal(first)), Some(name)) = (comps.next(), cwd.file_name())
            && first == name
            && !cwd.join(first).exists()
        {
            return Ok(cwd.join(comps.as_path()));
        }
        Ok(cwd.join(expanded))
    }

    pub fn display(&self, p: &Path) -> String {
        for r in &self.write {
            if let Ok(rel) = p.strip_prefix(r) {
                let s = rel.to_string_lossy().replace('\\', "/");
                return if s.is_empty() { ".".into() } else { s };
            }
        }
        p.to_string_lossy().into_owned()
    }
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn outside(input: &str) -> AppError {
    AppError::denied(format!(
        "{input} is outside the attached project folders. Only files inside them can be used."
    ))
}

fn no_project() -> AppError {
    AppError::invalid("No project is attached to this chat, so there is no folder to work in.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(dir: &Path) -> Roots {
        Roots {
            write: vec![dunce::canonicalize(dir).unwrap()],
            read: vec![],
        }
    }

    #[test]
    fn strips_a_leading_project_name() {
        let tmp = std::env::temp_dir().join(format!("zown-guard-name-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("myproj/src")).unwrap();
        let r = roots(&tmp.join("myproj"));
        let root = dunce::canonicalize(tmp.join("myproj")).unwrap();
        assert_eq!(
            r.resolve_write("myproj/notes.txt").unwrap(),
            root.join("notes.txt")
        );
        assert_eq!(r.resolve_write("src/a.rs").unwrap(), root.join("src/a.rs"));
        std::fs::create_dir_all(tmp.join("myproj/myproj")).unwrap();
        assert_eq!(r.resolve_write("myproj/x").unwrap(), root.join("myproj/x"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn blocks_escapes() {
        let tmp = std::env::temp_dir().join(format!("zown-guard-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("proj/src")).unwrap();
        std::fs::write(tmp.join("proj/src/a.rs"), "x").unwrap();
        std::fs::write(tmp.join("secret.txt"), "s").unwrap();
        let r = roots(&tmp.join("proj"));

        assert!(r.resolve_read("src/a.rs").is_ok());
        assert!(r.resolve_read("../secret.txt").is_err());
        assert!(
            r.resolve_read(tmp.join("secret.txt").to_str().unwrap())
                .is_err()
        );
        assert!(r.resolve_write("src/new/file.rs").is_ok());
        assert!(r.resolve_write("../evil.rs").is_err());
        assert!(r.resolve_write("src/../../evil.rs").is_err());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(tmp.join("secret.txt"), tmp.join("proj/link.txt")).unwrap();
            assert!(r.resolve_read("link.txt").is_err());
            std::os::unix::fs::symlink(&tmp, tmp.join("proj/up")).unwrap();
            assert!(r.resolve_write("up/evil.rs").is_err());
        }
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
