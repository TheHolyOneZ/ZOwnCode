use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::St;
use super::commit::{QUICK, Repo, asked, repos, tidy};
use crate::agent::side;
use crate::domain::ProviderKind;
use crate::error::{AppError, AppResult};
use crate::providers;

const NETWORK: Duration = Duration::from_secs(180);
const LOOKUP: Duration = Duration::from_secs(12);
const DIFF_ROOM: usize = 30_000;

const WRITER: &str = "You write pull requests. The first line is the title: at most 70 characters, says what changes. Then an \
empty line, then a short description in Markdown for the person who reviews it: what changes and why, and how it was checked if \
that is known. No headings unless there is a lot to say, no filler, no quotes around it, no code fences around the whole text.";

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ShareRepo {
    pub root: String,
    pub name: String,
    pub branch: String,
    pub main: String,
    pub ahead: u32,
    pub behind: u32,
    pub pushed: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web: Option<String>,
    pub host: CodeHost,
    pub direct: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum CodeHost {
    Github,
    Gitlab,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u32,
    pub url: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PullText {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NewPull {
    pub title: String,
    pub body: String,
    pub base: String,
    #[ts(optional)]
    #[serde(default)]
    pub branch: Option<String>,
    pub draft: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PullOpened {
    pub url: String,
    pub made: bool,
}

pub fn web_address(remote: &str) -> Option<String> {
    let r = remote.trim().trim_end_matches('/').trim_end_matches(".git");
    if let Some((_, rest)) = r.split_once("://") {
        let rest = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
        let (host, path) = rest.split_once('/')?;
        let host = host.split(':').next()?;
        return (host.contains('.') && !path.is_empty()).then(|| format!("https://{host}/{path}"));
    }
    let (host, path) = r.split_once(':')?;
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    (host.contains('.') && !path.is_empty() && !host.contains(['/', '\\']))
        .then(|| format!("https://{host}/{path}"))
}

fn host_of(web: &str) -> CodeHost {
    let host = web
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or_default();
    if host == "github.com" || host.starts_with("github.") {
        CodeHost::Github
    } else if host == "gitlab.com" || host.starts_with("gitlab.") {
        CodeHost::Gitlab
    } else {
        CodeHost::Other
    }
}

fn enc(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

fn page_for(web: &str, host: CodeHost, branch: &str, new: &NewPull) -> String {
    let (title, body) = (enc(&new.title), enc(&new.body));
    match host {
        CodeHost::Gitlab => format!(
            "{web}/-/merge_requests/new?merge_request%5Bsource_branch%5D={}&merge_request%5Btarget_branch%5D={}\
             &merge_request%5Btitle%5D={title}&merge_request%5Bdescription%5D={body}",
            enc(branch),
            enc(&new.base)
        ),
        _ => format!(
            "{web}/compare/{}...{}?expand=1&title={title}&body={body}",
            enc(&new.base).replace("%2F", "/"),
            enc(branch).replace("%2F", "/")
        ),
    }
}

fn gh() -> Option<PathBuf> {
    let path = crate::shellenv::path().or_else(|| std::env::var_os("PATH"))?;
    let name = if cfg!(windows) { "gh.exe" } else { "gh" };
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

async fn ask_gh(root: &Path, args: &[&str], limit: Duration) -> AppResult<Result<String, String>> {
    let Some(gh) = gh() else {
        return Ok(Err("not installed".into()));
    };
    let mut cmd = tokio::process::Command::new(gh);
    if let Some(path) = crate::shellenv::path() {
        cmd.env("PATH", path);
    }
    cmd.args(args)
        .current_dir(root)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(limit, cmd.output())
        .await
        .map_err(|_| AppError::network("GitHub took too long to answer."))??;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    Ok(if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        Err(text(&out.stderr))
    })
}

impl Repo {
    async fn remote_name(&self, branch: &str) -> Option<String> {
        if let Some(r) = self
            .line(&["config", &format!("branch.{branch}.remote")])
            .await
        {
            return Some(r);
        }
        let all = self.line(&["remote"]).await?;
        let mut names = all.lines();
        let first = names.next()?.to_string();
        Some(if all.lines().any(|n| n == "origin") {
            "origin".into()
        } else {
            first
        })
    }

    async fn main_branch(&self, remote: &str) -> String {
        let head = format!("refs/remotes/{remote}/HEAD");
        if let Some(b) = self.line(&["symbolic-ref", "--short", "-q", &head]).await {
            return b.trim_start_matches(&format!("{remote}/")).to_string();
        }
        for name in ["main", "master", "develop", "trunk"] {
            let at = format!("refs/remotes/{remote}/{name}");
            if self
                .line(&["rev-parse", "--verify", "-q", &at])
                .await
                .is_some()
            {
                return name.into();
            }
        }
        "main".into()
    }

    async fn count(&self, range: &[&str]) -> u32 {
        let args = [&["rev-list", "--count"][..], range].concat();
        self.line(&args)
            .await
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    }

    pub(super) async fn sharing(&self, name: &str) -> Option<ShareRepo> {
        let branch = self
            .line(&["symbolic-ref", "--short", "-q", "HEAD"])
            .await?;
        self.line(&["rev-parse", "--verify", "-q", "HEAD"]).await?;
        let remote = self.remote_name(&branch).await;
        let upstream = self
            .line(&[
                "rev-parse",
                "--abbrev-ref",
                "--symbolic-full-name",
                "@{upstream}",
            ])
            .await;
        let (ahead, behind) = match &upstream {
            Some(u) => (
                self.count(&[&format!("{u}..HEAD")]).await,
                self.count(&[&format!("HEAD..{u}")]).await,
            ),
            None => (self.count(&["HEAD", "--not", "--remotes"]).await, 0),
        };
        let main = match &remote {
            Some(r) => self.main_branch(r).await,
            None => "main".into(),
        };
        let address = match &remote {
            Some(r) => self.line(&["remote", "get-url", r]).await,
            None => None,
        };
        let web = address.as_deref().and_then(web_address);
        let host = web.as_deref().map_or(CodeHost::Other, host_of);
        Some(ShareRepo {
            root: self.root.to_string_lossy().into_owned(),
            name: name.to_string(),
            pushed: upstream.is_some(),
            branch,
            main,
            ahead,
            behind,
            remote,
            web,
            host,
            direct: host == CodeHost::Github && gh().is_some(),
        })
    }

    pub(super) async fn push(&self, branch: &str) -> AppResult<()> {
        let remote = self.remote_name(branch).await.ok_or_else(|| {
            AppError::invalid("This project has no server to push to yet. Add one with: git remote add origin <address>")
        })?;
        let to = self
            .line(&["config", &format!("branch.{branch}.merge")])
            .await
            .unwrap_or_else(|| format!("refs/heads/{branch}"));
        let what = format!("refs/heads/{branch}:{to}");
        let out = self
            .git(&["push", "--set-upstream", &remote, &what], None, NETWORK)
            .await?;
        if out.status.success() {
            return Ok(());
        }
        Err(not_pushed(&String::from_utf8_lossy(&out.stderr)))
    }
}

fn not_pushed(said: &str) -> AppError {
    let has = |list: &[&str]| list.iter().any(|w| said.contains(w));
    if has(&["non-fast-forward", "fetch first", "[rejected]"]) {
        return AppError::invalid(
            "The server has commits you don't have yet. Get them first, for example with: git pull --rebase",
        );
    }
    if has(&[
        "could not read Username",
        "Authentication failed",
        "Permission denied (publickey",
        "terminal prompts disabled",
        "403",
    ]) {
        return AppError::invalid(
            "The server didn't let Git in. Sign in once in a terminal, for GitHub with: gh auth login",
        );
    }
    let lines: Vec<&str> = said
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("hint:"))
        .collect();
    AppError::invalid(format!(
        "Git didn't push:\n{}",
        lines[lines.len().saturating_sub(8)..].join("\n")
    ))
}

async fn found(state: &St<'_>, chat_id: &str, root: &str) -> AppResult<(Repo, ShareRepo)> {
    let (repo, view) = repos(state.inner(), chat_id)
        .await?
        .into_iter()
        .find(|(_, v)| v.root == root)
        .ok_or_else(|| AppError::not_found("This project isn't in Git."))?;
    let share = repo
        .sharing(&view.name)
        .await
        .ok_or_else(|| AppError::invalid("Switch to a branch first."))?;
    Ok((repo, share))
}

#[tauri::command]
pub async fn share_state(state: St<'_>, chat_id: String) -> AppResult<Vec<ShareRepo>> {
    let mut out = Vec::new();
    for (repo, view) in repos(state.inner(), &chat_id).await? {
        out.extend(repo.sharing(&view.name).await);
    }
    Ok(out)
}

#[tauri::command]
pub async fn push_commits(state: St<'_>, chat_id: String, root: String) -> AppResult<ShareRepo> {
    let (repo, share) = found(&state, &chat_id, &root).await?;
    repo.push(&share.branch).await?;
    repo.sharing(&share.name)
        .await
        .ok_or_else(|| AppError::internal("the branch is gone"))
}

#[tauri::command]
pub async fn pull_of(
    state: St<'_>,
    chat_id: String,
    root: String,
) -> AppResult<Option<PullRequest>> {
    let (repo, share) = found(&state, &chat_id, &root).await?;
    if !share.direct || !share.pushed || share.branch == share.main {
        return Ok(None);
    }
    let args = ["pr", "view", &share.branch, "--json", "number,url,state"];
    Ok(ask_gh(&repo.root, &args, LOOKUP)
        .await?
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok()))
}

#[tauri::command]
pub async fn pull_text(
    state: St<'_>,
    chat_id: String,
    root: String,
    base: String,
) -> AppResult<PullText> {
    let (repo, share) = found(&state, &chat_id, &root).await?;
    let state = state.inner().clone();
    let chat = state.db.get_chat(&chat_id)?;
    let from = match &share.remote {
        Some(r) => format!("{r}/{base}"),
        None => base,
    };
    let range = format!("{from}...HEAD");
    let commits = repo
        .line(&[
            "log",
            "--no-merges",
            "--format=- %s%n%b",
            &format!("{from}..HEAD"),
        ])
        .await
        .unwrap_or_default();
    let model = crate::agent::failover::available(&state, &chat.model);
    let cfg = state.provider_config(&model.provider_id)?;
    if cfg.kind == ProviderKind::Acp {
        return Ok(PullText {
            title: chat.title,
            body: commits,
        });
    }
    let mut diff = repo
        .line(&["diff", "--no-color", "--no-ext-diff", &range])
        .await
        .unwrap_or_default();
    if diff.len() > DIFF_ROOM {
        diff.truncate(diff.floor_char_boundary(DIFF_ROOM));
        diff.push_str("\n… (cut)");
    }
    let request = state
        .db
        .last_request(&chat_id)?
        .map(|m| asked(&m))
        .unwrap_or_default();
    let req = side::request(
        &state,
        &cfg,
        &model.model_id,
        WRITER,
        format!(
            "<commits>\n{commits}\n</commits>\n\n<request>\n{request}\n</request>\n\n<changes>\n{diff}\n</changes>"
        ),
        900,
    );
    let said = tidy(&providers::complete_text(&state.http, &cfg, &req).await?);
    let (title, body) = said.split_once('\n').unwrap_or((&said, ""));
    if title.trim().is_empty() {
        return Err(AppError::provider("The model sent an empty text."));
    }
    Ok(PullText {
        title: title.trim().trim_start_matches(['#', ' ']).to_string(),
        body: body.trim().to_string(),
    })
}

#[tauri::command]
pub async fn open_pull(
    state: St<'_>,
    chat_id: String,
    root: String,
    pull: NewPull,
) -> AppResult<PullOpened> {
    if pull.title.trim().is_empty() {
        return Err(AppError::invalid("Give the pull request a title first."));
    }
    let (repo, share) = found(&state, &chat_id, &root).await?;
    let branch = match pull.branch.as_deref().map(str::trim) {
        Some(new) if !new.is_empty() && new != share.branch => {
            repo.make_branch(new).await?;
            new.to_string()
        }
        _ if share.branch == pull.base => {
            return Err(AppError::invalid(format!(
                "These commits are on {}. Give them a branch of their own first.",
                share.branch
            )));
        }
        _ => share.branch.clone(),
    };
    repo.push(&branch).await?;
    let web = share.web.clone().ok_or_else(|| {
        AppError::invalid("Pushed. This server has no page for pull requests that I know.")
    })?;
    if share.direct {
        let mut args = vec![
            "pr",
            "create",
            "--head",
            &branch,
            "--base",
            &pull.base,
            "--title",
            &pull.title,
            "--body",
            &pull.body,
        ];
        if pull.draft {
            args.push("--draft");
        }
        match ask_gh(&repo.root, &args, NETWORK).await? {
            Ok(said) => {
                let url = said.lines().rev().find(|l| l.starts_with("https://"));
                return Ok(PullOpened {
                    url: url.unwrap_or(&web).to_string(),
                    made: true,
                });
            }
            Err(why) if why.contains("already exists") => {
                let url = why
                    .lines()
                    .rev()
                    .find_map(|l| l.split_whitespace().find(|w| w.starts_with("https://")));
                return Ok(PullOpened {
                    url: url.unwrap_or(&web).to_string(),
                    made: true,
                });
            }
            Err(why) => log::warn!("gh pr create: {why}"),
        }
    }
    Ok(PullOpened {
        url: page_for(&web, share.host, &branch, &pull),
        made: false,
    })
}

impl Repo {
    async fn make_branch(&self, name: &str) -> AppResult<()> {
        if self
            .line(&["check-ref-format", "--branch", name])
            .await
            .is_none()
        {
            return Err(AppError::invalid(format!(
                "Git doesn't allow \"{name}\" as a branch name."
            )));
        }
        let args = ["switch", "--create", name];
        let out = self.git(&args, None, QUICK).await?;
        if out.status.success() {
            Ok(())
        } else {
            Err(crate::git::problem(&args, &out))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::commit::tests::{put, repo};
    use super::*;

    async fn run(r: &Repo, args: &[&str]) {
        let out = r.git(args, None, QUICK).await.unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[tokio::test]
    async fn counts_pushes_and_never_forces() {
        let server =
            std::env::temp_dir().join(format!("zown-server-{}.git", crate::util::new_id()));
        let r = repo("push").await;
        let address = server.to_string_lossy().into_owned();
        run(&r, &["init", "-q", "--bare", "-b", "main", &address]).await;
        let one = put(&r, "one.txt", "1\n");
        r.commit(&[one.1], "One").await.unwrap();

        let s = r.sharing("p").await.unwrap();
        assert_eq!(
            (s.branch.as_str(), s.ahead, s.pushed, s.remote),
            ("main", 1, false, None)
        );
        assert!(
            r.push("main")
                .await
                .unwrap_err()
                .message
                .contains("no server")
        );

        run(&r, &["remote", "add", "origin", &address]).await;
        r.push("main").await.unwrap();
        let s = r.sharing("p").await.unwrap();
        assert_eq!(
            (s.ahead, s.behind, s.pushed, s.main.as_str()),
            (0, 0, true, "main")
        );

        r.make_branch("feature/tides").await.unwrap();
        assert!(r.make_branch("bad..name").await.is_err());
        let two = put(&r, "two.txt", "2\n");
        r.commit(&[two.1], "Two").await.unwrap();
        let s = r.sharing("p").await.unwrap();
        assert_eq!(
            (s.branch.as_str(), s.ahead, s.pushed),
            ("feature/tides", 1, false)
        );
        r.push("feature/tides").await.unwrap();

        run(&r, &["commit", "-q", "--amend", "-m", "Two, changed"]).await;
        let why = r.push("feature/tides").await.unwrap_err().message;
        assert!(why.contains("commits you don't have"), "{why}");
        assert_eq!(r.sharing("p").await.unwrap().behind, 1);
        let _ = std::fs::remove_dir_all(&r.root);
        let _ = std::fs::remove_dir_all(server);
    }

    #[test]
    fn knows_where_a_project_lives() {
        for (remote, web) in [
            ("git@github.com:me/app.git", "https://github.com/me/app"),
            ("https://github.com/me/app.git", "https://github.com/me/app"),
            (
                "https://me:token@github.com/me/app",
                "https://github.com/me/app",
            ),
            (
                "ssh://git@gitlab.example.com:2222/team/sub/app.git",
                "https://gitlab.example.com/team/sub/app",
            ),
        ] {
            assert_eq!(web_address(remote).as_deref(), Some(web), "{remote}");
        }
        for none in [
            "/srv/app.git",
            "C:\\repos\\app",
            "../app",
            "file:///srv/app",
        ] {
            assert_eq!(web_address(none), None, "{none}");
        }
        assert_eq!(host_of("https://gitlab.example.com/x/y"), CodeHost::Gitlab);
        let new = NewPull {
            title: "Add tides & more".into(),
            body: "a\nb".into(),
            base: "main".into(),
            branch: None,
            draft: false,
        };
        assert_eq!(
            page_for(
                "https://github.com/me/app",
                CodeHost::Github,
                "feature/x",
                &new
            ),
            "https://github.com/me/app/compare/main...feature/x?expand=1&title=Add%20tides%20%26%20more&body=a%0Ab"
        );
        assert!(
            page_for("https://gitlab.com/me/app", CodeHost::Gitlab, "x", &new)
                .contains("source_branch%5D=x&")
        );
    }
}
