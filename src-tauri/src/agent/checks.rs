use std::path::{Path, PathBuf};
use std::time::Duration;

use super::builder::MessageBuilder;
use super::{RunCtx, update_call};
use crate::commands::checks::{DECLINED, RULE, SETTING};
use crate::domain::{ApprovalMode, CodeCheck, Project};
use crate::lsp::{self, Checked, Checks, Problem};

const LIMIT: Duration = Duration::from_secs(12);
const MAX_FILES: usize = 6;
const TOLD: usize = 10;
const KEPT: usize = 30;
const LONGEST: usize = 400;

pub(super) struct Edit {
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: Option<String>,
}

enum Leave {
    Given,
    Refused,
    Open,
}

fn home_of<'a>(projects: &'a [Project], path: &Path) -> Option<&'a Project> {
    projects
        .iter()
        .filter(|p| path.starts_with(&p.path))
        .max_by_key(|p| p.path.len())
}

fn leave(ctx: &RunCtx<'_>, project: &Project) -> Leave {
    if ctx.chat.approval_mode == ApprovalMode::FullAuto {
        return Leave::Given;
    }
    let db = &ctx.state.db;
    let ids = std::slice::from_ref(&project.id);
    if db.approval_prefixes(ids, RULE).is_ok_and(|r| !r.is_empty()) {
        return Leave::Given;
    }
    let declined: Vec<String> = db.get_setting(DECLINED).ok().flatten().unwrap_or_default();
    if declined.contains(&project.id) {
        Leave::Refused
    } else {
        Leave::Open
    }
}

fn enabled(ctx: &RunCtx<'_>) -> bool {
    ctx.state
        .db
        .get_setting::<bool>(SETTING)
        .ok()
        .flatten()
        .unwrap_or(true)
}

pub(super) async fn after_edit(
    ctx: &RunCtx<'_>,
    b: &mut MessageBuilder,
    call_id: &str,
    edits: Vec<Edit>,
) {
    if edits.is_empty() {
        return;
    }
    let touched: Vec<(PathBuf, u8)> = edits
        .iter()
        .map(|e| {
            let how = match (&e.before, &e.after) {
                (_, None) => 3,
                (None, _) => 1,
                _ => 2,
            };
            (e.path.clone(), how)
        })
        .collect();
    ctx.state.lsp.touched(&touched).await;
    if !enabled(ctx) {
        return;
    }
    let found = tokio::select! {
        r = tokio::time::timeout(LIMIT, look(ctx, call_id, &edits)) => r.ok().flatten(),
        _ = ctx.cancel.cancelled() => None,
    };
    let Some(check) = found else { return };
    let text = say(&check);
    update_call(ctx.app, b, call_id, |c| {
        if let (Some(text), Some(output)) = (text, c.output.as_mut()) {
            output.push_str(&text);
        }
        if check.offer || !check.problems.is_empty() || check.older > 0 {
            c.checks = Some(check);
        }
    });
}

async fn look(ctx: &RunCtx<'_>, call_id: &str, edits: &[Edit]) -> Option<CodeCheck> {
    let mut all = CodeCheck::default();
    let mut any = false;
    for edit in edits.iter().filter(|e| e.after.is_some()).take(MAX_FILES) {
        let after = edit.after.as_deref().unwrap_or_default();
        let mut plain = Checks {
            fresh: lsp::syntax(&edit.path, after),
            older: 0,
        };
        if !plain.fresh.is_empty() {
            if let Some(before) = &edit.before
                && !lsp::syntax(&edit.path, before).is_empty()
            {
                plain.older = plain.fresh.len() as u32;
                plain.fresh.clear();
            }
            add(ctx, &mut all, "Syntax", &edit.path, plain);
            any = true;
            continue;
        }
        let Some(project) = home_of(&ctx.projects, &edit.path) else {
            continue;
        };
        let root = Path::new(&project.path);
        match leave(ctx, project) {
            Leave::Refused => {}
            Leave::Open => {
                if !all.offer
                    && let Some(name) = ctx.state.lsp.offers(root, &edit.path)
                    && ctx.state.lsp.first_offer(&project.id)
                {
                    all.checker = name.to_string();
                    all.offer = true;
                    all.project_id = Some(project.id.clone());
                    any = true;
                }
            }
            Leave::Given => {
                let before = edit.before.as_deref();
                match ctx.state.lsp.check(root, &edit.path, before, true).await {
                    Checked::Done(name, checks) => {
                        add(ctx, &mut all, name, &edit.path, checks);
                        any = true;
                    }
                    Checked::Warming => {
                        ctx.state
                            .lsp
                            .remember(&ctx.chat.id, call_id, root, &edit.path);
                    }
                    Checked::Unavailable => {}
                }
            }
        }
    }
    any.then_some(all)
}

fn add(ctx: &RunCtx<'_>, all: &mut CodeCheck, by: &str, path: &Path, checks: Checks) {
    if all.checker.is_empty() || all.offer {
        all.checker = by.to_string();
        all.offer = false;
        all.project_id = None;
    } else if all.checker != by && !all.checker.split(", ").any(|c| c == by) {
        all.checker = format!("{}, {by}", all.checker);
    }
    let shown = ctx.roots.display(path);
    all.older += checks.older;
    for p in checks.fresh {
        all.total += 1;
        if all.problems.len() < KEPT {
            let message = p.message.trim();
            all.problems.push(Problem {
                path: shown.clone(),
                message: match message.char_indices().nth(LONGEST) {
                    Some((i, _)) => format!("{}…", &message[..i]),
                    None => message.to_string(),
                },
                ..p
            });
        }
    }
}

fn say(check: &CodeCheck) -> Option<String> {
    if check.offer {
        return None;
    }
    let count = |n: u32| {
        if n == 1 {
            "1 error".to_string()
        } else {
            format!("{n} errors")
        }
    };
    let mut text = String::new();
    if check.problems.is_empty() {
        text.push_str(&format!("\n\n[{}: no new errors", check.checker));
        if check.older > 0 {
            text.push_str(&format!(
                "; still there from before: {}",
                count(check.older)
            ));
        }
        text.push(']');
        return Some(text);
    }
    text.push_str(&format!(
        "\n\n[{}: this edit left {}. Fix what your next edits don't already cover]",
        check.checker,
        count(check.total)
    ));
    for p in check.problems.iter().take(TOLD) {
        let message = p.message.replace('\n', "\n  ");
        text.push_str(&format!("\n{}:{}:{} {message}", p.path, p.line, p.column));
        if let Some(code) = &p.code {
            text.push_str(&format!(" ({code})"));
        }
    }
    let more = (check.total as usize).saturating_sub(TOLD);
    if more > 0 {
        text.push_str(&format!("\nand {more} more"));
    }
    if check.older > 0 {
        text.push_str(&format!(
            "\n[there before this edit: {}]",
            count(check.older)
        ));
    }
    Some(text)
}

pub(super) async fn late(ctx: &RunCtx<'_>, b: &mut MessageBuilder, last: &str) {
    let mut news = String::new();
    for (call_id, root, path) in ctx.state.lsp.remembered(&ctx.chat.id) {
        let Checked::Done(name, checks) = ctx.state.lsp.check(&root, &path, None, false).await
        else {
            continue;
        };
        let mut check = CodeCheck::default();
        add(ctx, &mut check, name, &path, checks);
        if check.problems.is_empty() {
            continue;
        }
        news.push_str(&say(&check).unwrap_or_default());
        update_call(ctx.app, b, &call_id, |c| c.checks = Some(check));
    }
    if !news.is_empty() {
        let news = news.replace(
            ": this edit left ",
            " has finished checking an earlier edit, which left ",
        );
        update_call(ctx.app, b, last, |c| {
            c.output.get_or_insert_default().push_str(&news);
        });
    }
}

pub(super) async fn after_command(ctx: &RunCtx<'_>, command: &str, changed: &[PathBuf]) {
    if changes_packages(command) {
        for root in &ctx.roots.write {
            ctx.state.lsp.stop(Some(root));
        }
    } else if !changed.is_empty() {
        let touched: Vec<(PathBuf, u8)> = changed
            .iter()
            .map(|p| (p.clone(), if p.exists() { 2 } else { 3 }))
            .collect();
        ctx.state.lsp.touched(&touched).await;
    }
}

fn changes_packages(command: &str) -> bool {
    const TOOLS: &[&str] = &[
        "npm", "pnpm", "yarn", "bun", "pip", "pip3", "uv", "poetry", "pipenv", "conda", "go",
        "cargo", "dart", "flutter", "swift", "bear", "cmake", "meson",
    ];
    const DOES: &[&str] = &[
        "install",
        "i",
        "ci",
        "add",
        "remove",
        "rm",
        "uninstall",
        "update",
        "upgrade",
        "up",
        "sync",
        "get",
        "mod",
        "pub",
        "link",
        "resolve",
        "package",
    ];
    command.split(['\n', ';', '&', '|']).any(|part| {
        let words: Vec<&str> = part.split_whitespace().collect();
        words.iter().enumerate().any(|(n, w)| {
            TOOLS.contains(w)
                && (matches!(*w, "bear" | "cmake" | "meson")
                    || (matches!(*w, "yarn" | "pnpm") && words.len() == n + 1)
                    || words[n + 1..].iter().take(3).any(|a| DOES.contains(a)))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_new_packages() {
        for c in [
            "npm install",
            "cd web && pnpm add zod",
            "yarn",
            "python -m pip install x",
            "uv sync",
            "go mod tidy",
            "cargo add serde",
            "cmake -B build",
        ] {
            assert!(changes_packages(c), "{c}");
        }
        for c in [
            "npm test",
            "cargo test",
            "go build ./...",
            "echo install",
            "yarn test",
        ] {
            assert!(!changes_packages(c), "{c}");
        }
    }

    #[test]
    fn says_what_is_new() {
        let problem = |n: u32| Problem {
            path: "a.ts".into(),
            line: n,
            column: 1,
            message: "bad".into(),
            code: Some("2322".into()),
        };
        let mut check = CodeCheck {
            checker: "TypeScript".into(),
            older: 2,
            ..CodeCheck::default()
        };
        assert_eq!(
            say(&check).unwrap(),
            "\n\n[TypeScript: no new errors; still there from before: 2 errors]"
        );
        check.problems = (1..=12).map(problem).collect();
        check.total = 12;
        let text = say(&check).unwrap();
        assert!(text.contains("left 12 errors"));
        assert!(
            text.contains("\na.ts:10:1 bad (2322)\nand 2 more\n[there before this edit: 2 errors")
        );
        check.offer = true;
        assert!(say(&check).is_none());
    }
}
