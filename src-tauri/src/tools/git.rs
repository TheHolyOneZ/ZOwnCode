use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use super::guard::Roots;
use super::{Outcome, spec, str_arg};
use crate::error::{AppError, AppResult};
use crate::providers::ToolSpec;

pub fn spec_def() -> ToolSpec {
    spec(
        "git",
        "Look at the project's git state without changing it: status, diff (working tree, staged, or against a \
         ref), log, show a commit, blame a file, or list branches. Runs without asking the user. To commit, \
         switch branches or anything else that changes the repository, use run_command.",
        json!({"type": "object", "required": ["action"], "properties": {
            "action": {"type": "string", "enum": ["status", "diff", "log", "show", "blame", "branches"]},
            "path": {"type": "string", "description": "Limit to this file or folder (diff, log, blame; required for blame)."},
            "ref": {"type": "string", "description": "A commit, branch or tag: what to diff against, where log starts, or what to show (default HEAD)."},
            "staged": {"type": "boolean", "description": "diff: show staged changes instead of unstaged ones."},
            "limit": {"type": "integer", "description": "log: how many commits (default 20, max 100)."},
            "lines": {"type": "string", "description": "blame: a line range like 10,40."}
        }}),
    )
}

fn check_ref(r: &str) -> AppResult<&str> {
    let ok = !r.is_empty()
        && !r.starts_with('-')
        && r.len() <= 200
        && r.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._/~^@{}-:".contains(c));
    if ok {
        Ok(r)
    } else {
        Err(AppError::invalid(format!("\"{r}\" isn't a valid git ref.")))
    }
}

fn args_for(input: &Value, repo: &Path, roots: &Roots) -> AppResult<Vec<String>> {
    let action = str_arg(input, "action").unwrap_or("status");
    let path = match str_arg(input, "path")
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        Some(p) => {
            let abs = roots.resolve_read(p)?;
            let rel = abs.strip_prefix(repo).map_err(|_| {
                AppError::invalid(format!(
                    "{p} is outside the repository at {}",
                    repo.display()
                ))
            })?;
            Some(if rel.as_os_str().is_empty() {
                ".".to_string()
            } else {
                rel.to_string_lossy().replace('\\', "/")
            })
        }
        None => None,
    };
    let rev = str_arg(input, "ref")
        .map(str::trim)
        .filter(|r| !r.is_empty());
    let mut a: Vec<String> = match action {
        "status" => vec!["status".into(), "--short".into(), "--branch".into()],
        "diff" => {
            let mut a = vec!["diff".into(), "--stat".into(), "--patch".into()];
            if input
                .get("staged")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                a.push("--cached".into());
            }
            if let Some(r) = rev {
                a.push(check_ref(r)?.into());
            }
            a
        }
        "log" => {
            let n = input
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 100);
            let mut a = vec![
                "log".into(),
                format!("-n{n}"),
                "--date=short".into(),
                "--format=%h %ad %an  %s".into(),
            ];
            if let Some(r) = rev {
                a.push(check_ref(r)?.into());
            }
            a
        }
        "show" => vec![
            "show".into(),
            "--stat".into(),
            "--patch".into(),
            "--format=commit %H%nAuthor: %an <%ae>%nDate:   %ad%n%n%B".into(),
            check_ref(rev.unwrap_or("HEAD"))?.into(),
        ],
        "blame" => {
            if path.is_none() {
                return Err(AppError::invalid("blame needs a path."));
            }
            let mut a = vec!["blame".into(), "--date=short".into()];
            if let Some(lines) = str_arg(input, "lines")
                .map(str::trim)
                .filter(|l| !l.is_empty())
            {
                let valid = lines.split(',').count() == 2
                    && lines.split(',').all(|n| n.trim().parse::<u32>().is_ok());
                if !valid {
                    return Err(AppError::invalid("lines should look like 10,40."));
                }
                a.push(format!("-L{}", lines.replace(' ', "")));
            }
            if let Some(r) = rev {
                a.push(check_ref(r)?.into());
            }
            a
        }
        "branches" => vec![
            "branch".into(),
            "--list".into(),
            "--all".into(),
            "-vv".into(),
        ],
        other => return Err(AppError::invalid(format!("Unknown git action {other}."))),
    };
    if let Some(p) = path
        && action != "status"
        && action != "branches"
        && action != "show"
    {
        a.push("--".into());
        a.push(p);
    }
    Ok(a)
}

fn repo_for(input: &Value, roots: &Roots) -> AppResult<PathBuf> {
    if let Some(p) = str_arg(input, "path")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        && let Ok(abs) = roots.resolve_read(p)
        && let Some(root) = roots.write.iter().find(|r| abs.starts_with(r))
    {
        return Ok(root.clone());
    }
    roots
        .cwd()
        .map(Path::to_path_buf)
        .ok_or_else(|| AppError::invalid("Attach a project to use git."))
}

pub async fn output(repo: &Path, args: &[String]) -> AppResult<String> {
    let mut cmd = tokio::process::Command::new("git");
    if let Some(path) = crate::shellenv::path() {
        cmd.env("PATH", path);
    }
    cmd.arg("--no-pager")
        .args(["-c", "color.ui=false", "-c", "core.quotepath=false"])
        .args(args)
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(Duration::from_secs(20), cmd.output())
        .await
        .map_err(|_| AppError::invalid("git took longer than 20 seconds."))?
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::invalid("git isn't installed or isn't on the PATH.")
            } else {
                AppError::from(e)
            }
        })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let msg = stderr.trim();
        return Err(AppError::invalid(if msg.contains("not a git repository") {
            format!("{} isn't a git repository.", repo.display())
        } else {
            format!(
                "git {} failed: {msg}",
                args.first().map(String::as_str).unwrap_or("")
            )
        }));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub async fn run(roots: &Roots, input: &Value) -> AppResult<Outcome> {
    let repo = repo_for(input, roots)?;
    let args = args_for(input, &repo, roots)?;
    let stdout = output(&repo, &args).await?;
    let text = stdout.trim_end();
    Ok(Outcome {
        output: if text.is_empty() {
            match args[0].as_str() {
                "diff" => "No changes.".into(),
                "status" => "Nothing to report.".into(),
                _ => "(no output)".into(),
            }
        } else {
            text.to_string()
        },
        meta: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str) -> Roots {
        let dir = std::env::temp_dir().join(format!("zown-git-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dunce::canonicalize(&dir).unwrap();
        let git = |a: &[&str]| {
            std::process::Command::new("git")
                .args(a)
                .current_dir(&root)
                .output()
                .unwrap()
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "Tester"]);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "first commit"]);
        std::fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
        Roots {
            write: vec![root],
            read: Vec::new(),
        }
    }

    #[tokio::test]
    async fn reads_status_diff_log_and_blame() {
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let roots = repo("read");
        let status = run(&roots, &json!({"action": "status"})).await.unwrap();
        assert!(status.output.contains("a.txt"), "{}", status.output);
        let diff = run(&roots, &json!({"action": "diff", "path": "a.txt"}))
            .await
            .unwrap();
        assert!(diff.output.contains("+two"), "{}", diff.output);
        let log = run(&roots, &json!({"action": "log"})).await.unwrap();
        assert!(log.output.contains("first commit"));
        let blame = run(
            &roots,
            &json!({"action": "blame", "path": "a.txt", "lines": "1,1"}),
        )
        .await
        .unwrap();
        assert!(blame.output.contains("Tester"));
    }

    #[test]
    fn rejects_option_like_refs_and_outside_paths() {
        assert!(check_ref("--output=/tmp/x").is_err());
        assert!(check_ref("HEAD~2").is_ok());
        assert!(check_ref("feature/login").is_ok());
        assert!(check_ref("a b").is_err());
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let roots = repo("guard");
        let repo = roots.write[0].clone();
        assert!(
            args_for(
                &json!({"action": "diff", "path": "/etc/passwd"}),
                &repo,
                &roots
            )
            .is_err()
        );
        assert!(args_for(&json!({"action": "blame"}), &repo, &roots).is_err());
        assert!(args_for(&json!({"action": "rm"}), &repo, &roots).is_err());
    }
}
