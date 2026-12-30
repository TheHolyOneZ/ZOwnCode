pub mod typed;

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};

const MAX_FILES: usize = 2000;
const MAX_ZIP_BYTES: u64 = 60 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 200 * 1024 * 1024;
const SCRIPT_EXTS: &[&str] = &[
    "py", "sh", "bash", "zsh", "fish", "js", "mjs", "cjs", "ts", "ps1", "psm1", "rb", "pl", "bat",
    "cmd", "exe",
];
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "__pycache__",
    ".venv",
    "target",
    "dist",
];

#[derive(Debug, Clone)]
pub struct SkillDoc {
    pub name: String,
    pub description: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct SkillCandidate {
    pub name: String,
    pub description: String,
    pub dir: String,
    pub files: Vec<String>,
    pub has_scripts: bool,
    pub body: String,
    pub installed: bool,
    #[ts(optional)]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct SkillSource {
    pub kind: crate::domain::SkillSourceKind,
    #[ts(optional)]
    pub value: Option<String>,
}

pub fn parse_skill_md(text: &str, folder_name: &str) -> AppResult<SkillDoc> {
    let text = text.trim_start_matches('\u{feff}');
    let rest = text.strip_prefix("---").ok_or_else(|| {
        AppError::invalid("SKILL.md has no front matter (it should start with ---).")
    })?;
    let end = rest
        .find("\n---")
        .ok_or_else(|| AppError::invalid("SKILL.md front matter is not closed with ---."))?;
    let yaml = &rest[..end];
    let body = rest[end + 4..].trim_start_matches(['-']).trim().to_string();
    let meta: serde_yaml_ng::Value = serde_yaml_ng::from_str(yaml)
        .map_err(|e| AppError::invalid(format!("SKILL.md front matter isn't valid YAML: {e}")))?;
    let get = |k: &str| {
        meta.get(k)
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
    };
    let name = get("name")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| folder_name.to_string());
    let name = normalize_name(&name);
    if name.is_empty() {
        return Err(AppError::invalid("The skill has no usable name."));
    }
    let description = get("description")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::invalid("SKILL.md needs a description so the agent knows when to use it.")
        })?;
    Ok(SkillDoc {
        name,
        description: description.chars().take(1024).collect(),
        body,
    })
}

fn normalize_name(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if (c == '-' || c == '_' || c == ' ' || c == '.') && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(64).collect()
}

fn is_script(path: &Path) -> bool {
    let ext_hit = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SCRIPT_EXTS.contains(&e.to_ascii_lowercase().as_str()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = std::fs::metadata(path)
            && m.is_file()
            && m.permissions().mode() & 0o111 != 0
        {
            return true;
        }
    }
    ext_hit
}

pub fn list_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let walker = ignore::WalkBuilder::new(dir)
        .hidden(false)
        .git_ignore(false)
        .follow_links(false)
        .filter_entry(|e| !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
        .build();
    for e in walker.filter_map(Result::ok) {
        if e.file_type().is_some_and(|t| t.is_file())
            && let Ok(rel) = e.path().strip_prefix(dir)
        {
            out.push(rel.to_string_lossy().replace('\\', "/"));
            if out.len() >= MAX_FILES {
                break;
            }
        }
    }
    out.sort();
    out
}

pub fn scan_dir(root: &Path, depth: usize, installed: &[String]) -> Vec<SkillCandidate> {
    let mut found = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(false)
        .follow_links(true)
        .max_depth(Some(depth))
        .filter_entry(|e| !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
        .build();
    for e in walker.filter_map(Result::ok) {
        if e.file_name() != "SKILL.md" || !e.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Some(dir) = e.path().parent() else {
            continue;
        };
        found.push(candidate(dir, installed));
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|c| seen.insert(c.name.clone()));
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn candidate(dir: &Path, installed: &[String]) -> SkillCandidate {
    let folder = dir
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let files = list_files(dir);
    let has_scripts = files.iter().any(|f| is_script(&dir.join(f)));
    let text = std::fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
    let (name, description, body, problem) = match parse_skill_md(&text, &folder) {
        Ok(d) => (d.name, d.description, d.body, None),
        Err(e) => (
            normalize_name(&folder),
            String::new(),
            text,
            Some(e.message),
        ),
    };
    SkillCandidate {
        installed: installed.contains(&name),
        name,
        description,
        dir: dir.to_string_lossy().into_owned(),
        files,
        has_scripts,
        body: body.chars().take(40_000).collect(),
        problem,
    }
}

pub fn for_chat(db: &crate::db::Db, chat: &crate::domain::Chat) -> Vec<(String, String)> {
    let kit = db.active_tools(&chat.id, &chat.project_ids);
    db.list_skills()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| (s.enabled || kit.skills.contains(&s.id)) && !kit.dropped.contains(&s.id))
        .map(|s| (s.name, s.description))
        .collect()
}

pub fn claude_roots(project_paths: &[String]) -> Vec<(PathBuf, usize)> {
    let mut roots = Vec::new();
    let home =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    if let Some(h) = home {
        roots.push((h.join(".claude/skills"), 3));
        roots.push((h.join(".claude/plugins/cache"), 8));
    }
    for p in project_paths {
        roots.push((Path::new(p).join(".claude/skills"), 3));
    }
    roots.into_iter().filter(|(p, _)| p.is_dir()).collect()
}

pub fn unzip(bytes: &[u8], dest: &Path) -> AppResult<()> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| AppError::invalid(format!("That isn't a readable zip file: {e}")))?;
    if archive.len() > 20_000 {
        return Err(AppError::invalid("The archive has too many files."));
    }
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let mut f = archive
            .by_index(i)
            .map_err(|e| AppError::invalid(format!("Couldn't read the archive: {e}")))?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        let is_link = f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000);
        if is_link {
            continue;
        }
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        total += f.size();
        if total > MAX_UNPACKED_BYTES {
            return Err(AppError::invalid("The archive is too large to unpack."));
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut buf = Vec::with_capacity(f.size().min(16 * 1024 * 1024) as usize);
        (&mut f).take(MAX_UNPACKED_BYTES).read_to_end(&mut buf)?;
        std::fs::write(&out, buf)?;
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub struct GithubRef {
    pub owner: String,
    pub repo: String,
    pub reference: Option<String>,
    pub subpath: Option<String>,
}

pub fn parse_github(input: &str) -> AppResult<GithubRef> {
    let s = input.trim().trim_end_matches('/');
    let s = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    let s = s.strip_prefix("www.").unwrap_or(s);
    let s = s.strip_prefix("github.com/").unwrap_or(s);
    let parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 || s.contains("..") {
        return Err(AppError::invalid(
            "Use a GitHub URL like https://github.com/anthropics/skills or owner/repo.",
        ));
    }
    let repo = parts[1].trim_end_matches(".git").to_string();
    let (reference, subpath) = if parts.len() >= 4 && (parts[2] == "tree" || parts[2] == "blob") {
        let sub = parts[4..].join("/");
        let sub = sub
            .trim_end_matches("/SKILL.md")
            .trim_end_matches("SKILL.md")
            .to_string();
        (Some(parts[3].to_string()), (!sub.is_empty()).then_some(sub))
    } else {
        (None, None)
    };
    Ok(GithubRef {
        owner: parts[0].to_string(),
        repo,
        reference,
        subpath,
    })
}

pub async fn fetch_github(
    http: &reqwest::Client,
    gh: &GithubRef,
    dest: &Path,
) -> AppResult<PathBuf> {
    let url = match &gh.reference {
        Some(r) => format!(
            "https://api.github.com/repos/{}/{}/zipball/{}",
            gh.owner, gh.repo, r
        ),
        None => format!(
            "https://api.github.com/repos/{}/{}/zipball",
            gh.owner, gh.repo
        ),
    };
    let res = http
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| AppError::network(format!("Couldn't reach GitHub: {e}")))?;
    let status = res.status();
    if status.as_u16() == 404 {
        return Err(AppError::not_found(format!(
            "GitHub has no public repo {}/{}{}.",
            gh.owner,
            gh.repo,
            gh.reference
                .as_deref()
                .map(|r| format!(" at {r}"))
                .unwrap_or_default()
        )));
    }
    if !status.is_success() {
        return Err(AppError::network(format!("GitHub returned {status}.")));
    }
    if res.content_length().is_some_and(|n| n > MAX_ZIP_BYTES) {
        return Err(AppError::invalid("That repository is too large to import."));
    }
    let bytes = res
        .bytes()
        .await
        .map_err(|e| AppError::network(format!("Download failed: {e}")))?;
    if bytes.len() as u64 > MAX_ZIP_BYTES {
        return Err(AppError::invalid("That repository is too large to import."));
    }
    let dest_owned = dest.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || unzip(&bytes, &dest_owned))
        .await
        .map_err(|e| AppError::internal(e.to_string()))??;
    let top = std::fs::read_dir(dest)?
        .filter_map(Result::ok)
        .find(|e| e.path().is_dir())
        .map(|e| e.path())
        .unwrap_or_else(|| dest.to_path_buf());
    let scan = match &gh.subpath {
        Some(sub) => top.join(sub),
        None => top,
    };
    if !scan.is_dir() {
        return Err(AppError::not_found(
            "That folder doesn't exist in the repository.",
        ));
    }
    Ok(scan)
}

pub fn copy_skill(src: &Path, dest: &Path) -> AppResult<()> {
    if dest.exists() {
        std::fs::remove_dir_all(dest)?;
    }
    std::fs::create_dir_all(dest)?;
    for rel in list_files(src) {
        let from = src.join(&rel);
        let to = dest.join(&rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&from, &to)?;
    }
    Ok(())
}

pub fn hash_dir(dir: &Path) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for rel in list_files(dir) {
        h.update(rel.as_bytes());
        if let Ok(bytes) = std::fs::read(dir.join(&rel)) {
            h.update(&bytes);
        }
    }
    h.finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_front_matter() {
        let d = parse_skill_md(
            "---\nname: PDF Tools\ndescription: Work with PDFs.\nallowed-tools: Read, Bash\n---\n# PDF\n\nUse pypdf.",
            "pdf",
        )
        .unwrap();
        assert_eq!(d.name, "pdf-tools");
        assert_eq!(d.description, "Work with PDFs.");
        assert!(d.body.starts_with("# PDF"));
        assert_eq!(
            parse_skill_md("---\ndescription: x\n---\nbody", "My_Skill")
                .unwrap()
                .name,
            "my-skill"
        );
        assert!(parse_skill_md("---\nname: a\n---\nbody", "a").is_err());
        assert!(parse_skill_md("no front matter", "a").is_err());
    }

    #[test]
    fn parses_github_urls() {
        let g = parse_github("https://github.com/anthropics/skills").unwrap();
        assert_eq!(
            (g.owner.as_str(), g.repo.as_str(), g.reference, g.subpath),
            ("anthropics", "skills", None, None)
        );
        let g = parse_github("https://github.com/anthropics/skills/tree/main/document-skills/pdf")
            .unwrap();
        assert_eq!(g.reference.as_deref(), Some("main"));
        assert_eq!(g.subpath.as_deref(), Some("document-skills/pdf"));
        let g = parse_github("owner/repo.git").unwrap();
        assert_eq!(g.repo, "repo");
        assert!(parse_github("not a url").is_err());
        assert!(parse_github("https://github.com/a/b/tree/main/../../etc").is_err());
    }

    #[test]
    fn scans_zips_and_copies() {
        let tmp = std::env::temp_dir().join(format!("zown-skills-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("repo/good/SKILL.md", opts).unwrap();
            std::io::Write::write_all(
                &mut z,
                b"---\nname: good\ndescription: Does good things.\n---\nSteps.",
            )
            .unwrap();
            z.start_file("repo/good/scripts/run.py", opts).unwrap();
            std::io::Write::write_all(&mut z, b"print(1)").unwrap();
            z.start_file("repo/bad/SKILL.md", opts).unwrap();
            std::io::Write::write_all(&mut z, b"no front matter").unwrap();
            z.start_file("../escape.txt", opts).unwrap();
            std::io::Write::write_all(&mut z, b"x").unwrap();
            z.finish().unwrap();
        }
        let stage = tmp.join("stage");
        unzip(buf.get_ref(), &stage).unwrap();
        assert!(!tmp.join("escape.txt").exists());

        let found = scan_dir(&stage, 6, &["good".to_string()]);
        assert_eq!(found.len(), 2);
        let good = found.iter().find(|c| c.name == "good").unwrap();
        assert!(good.has_scripts && good.installed && good.problem.is_none());
        assert_eq!(good.files, vec!["SKILL.md", "scripts/run.py"]);
        assert!(
            found
                .iter()
                .find(|c| c.name == "bad")
                .unwrap()
                .problem
                .is_some()
        );

        let dest = tmp.join("installed/good");
        copy_skill(Path::new(&good.dir), &dest).unwrap();
        assert!(dest.join("scripts/run.py").exists());
        assert_eq!(hash_dir(&dest), hash_dir(Path::new(&good.dir)));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
