use std::time::Instant;

use futures_util::future::BoxFuture;
use futures_util::{FutureExt, StreamExt};

use super::approvals::Decision;
use super::builder::MessageBuilder;
use super::{
    RunCtx, background, checkpoint, checks, helpers, persist, set_status, undo, update_call,
};
use crate::domain::{RunStatus, ToolCall, ToolStatus};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::events::{AgentEvent, emit};
use crate::tools::safebox::{self, SafeBox};
use crate::tools::{self, Gate, Outcome, Prepared, fs::WritePlan};

const PARALLEL: usize = 8;
const REPEAT_LIMIT: usize = 3;

fn runs_in_parallel(ctx: &RunCtx, call: &ToolCall) -> bool {
    !ctx.mcp.contains_key(&call.name)
        && call.input.get("__invalid_json").is_none()
        && matches!(
            call.name.as_str(),
            "list_dir"
                | "read_file"
                | "grep"
                | "glob"
                | "git"
                | "memory_search"
                | "project_chats"
                | "read_chat"
        )
}

fn stopped() -> AppError {
    AppError::new(ErrorKind::Cancelled, "Stopped")
}

pub(super) async fn execute_calls(
    ctx: &RunCtx<'_>,
    b: &mut MessageBuilder,
    index: &mut tools::index::ToolIndex,
) -> AppResult<()> {
    for call in b.pending_calls() {
        if !index.offers(&call.name) {
            update_call(ctx.app, b, &call.id, |c| {
                c.status = ToolStatus::Error;
                c.error = Some(format!(
                    "The tool {} isn't available right now, so nothing was done. Use the tools you were given for \
                     this request.",
                    call.name
                ));
            });
        }
    }
    let calls = b.pending_calls();
    let mut rest = calls.as_slice();
    while let Some(first) = rest.first() {
        if ctx.cancel.is_cancelled() {
            return Err(stopped());
        }
        let together = rest.iter().take_while(|c| runs_in_parallel(ctx, c)).count();
        if together > 1 {
            execute_together(ctx, b, &rest[..together]).await?;
            rest = &rest[together..];
        } else {
            execute_one(ctx, b, index, first.clone()).await?;
            rest = &rest[1..];
        }
        checkpoint(ctx.state, b);
    }
    if let Some(last) = calls.last() {
        checks::late(ctx, b, &last.id).await;
    }
    let news = ctx.state.terminals.news(&ctx.chat.id);
    if !news.is_empty()
        && let Some(last) = calls.last()
    {
        update_call(ctx.app, b, &last.id, |c| {
            let text = c.output.get_or_insert_default();
            text.push_str(&format!("\n\n{}", news.join("\n")));
        });
    }
    Ok(())
}

async fn execute_together(
    ctx: &RunCtx<'_>,
    b: &mut MessageBuilder,
    calls: &[ToolCall],
) -> AppResult<()> {
    let work: Vec<BoxFuture<'_, _>> = calls.iter().map(|c| timed(ctx, c).boxed()).collect();
    let mut results = futures_util::stream::iter(work).buffer_unordered(PARALLEL);
    while let Some((id, result, started)) = results.next().await {
        finish_call(ctx, b, id, result, started)?;
    }
    Ok(())
}

async fn timed<'a>(ctx: &RunCtx<'_>, call: &'a ToolCall) -> (&'a str, AppResult<Outcome>, Instant) {
    let started = Instant::now();
    let result = tokio::select! {
        r = direct(ctx, call) => r,
        _ = ctx.cancel.cancelled() => Err(stopped()),
    };
    (call.id.as_str(), result, started)
}

pub(super) async fn direct(ctx: &RunCtx<'_>, call: &ToolCall) -> AppResult<Outcome> {
    let name = call.name.as_str();
    if name == "git" {
        return tools::git::run(&ctx.roots, &call.input).await;
    }
    if name == "terminal" {
        return background::tool(ctx, &call.input).await;
    }
    let state = ctx.state.clone();
    let roots = ctx.roots.clone();
    let projects = ctx.projects.clone();
    let chat = ctx.chat.clone();
    let owned = call.clone();
    let skills = ctx.skills.clone();
    let result = tokio::task::spawn_blocking(move || {
        let (name, input) = (owned.name.as_str(), &owned.input);
        if tools::memory::is_memory_tool(name) {
            tools::memory::run(&state.db, &chat.id, &projects, name, input)
        } else if name == "skill" {
            tools::skill::run(&state.db, &skills, input)
        } else if tools::chats::is_chat_tool(name) {
            tools::chats::run(&state.db, &chat, name, input)
        } else {
            tools::run_direct(&roots, name, input)
        }
    })
    .await
    .unwrap_or_else(|e| {
        log::error!("tool {name} crashed: {e}");
        Err(AppError::internal(format!(
            "The {name} tool stopped working on this input."
        )))
    });
    if result.is_ok() && tools::memory::changes_memories(name) {
        emit(ctx.app, AgentEvent::MemoriesChanged {});
    }
    result
}

fn finish_call(
    ctx: &RunCtx<'_>,
    b: &mut MessageBuilder,
    id: &str,
    result: AppResult<Outcome>,
    started: Instant,
) -> AppResult<()> {
    let ms = started.elapsed().as_millis() as u64;
    let repeats = b.repeats(id);
    match result {
        Ok(outcome) => {
            let mut output = tools::cap_output(outcome.output, ctx.output_cap);
            if repeats >= REPEAT_LIMIT {
                output.push_str(&format!(
                    "\n\n[You have now made this exact call {repeats} times in a row. Repeating it won't change the \
                     result: try another approach, or tell the user what is blocking you.]"
                ));
            }
            update_call(ctx.app, b, id, |c| {
                c.status = ToolStatus::Done;
                c.output = Some(output);
                c.meta = outcome.meta.or(c.meta.take());
                c.duration_ms = Some(ms);
            });
            Ok(())
        }
        Err(e) if e.kind == ErrorKind::Cancelled => {
            update_call(ctx.app, b, id, |c| {
                c.status = ToolStatus::Error;
                c.error = Some("Stopped before it finished.".into());
            });
            Err(e)
        }
        Err(e) => {
            update_call(ctx.app, b, id, |c| {
                c.status = ToolStatus::Error;
                c.error = Some(e.message);
                c.duration_ms = Some(ms);
            });
            Ok(())
        }
    }
}

async fn execute_one(
    ctx: &RunCtx<'_>,
    b: &mut MessageBuilder,
    index: &mut tools::index::ToolIndex,
    mut call: ToolCall,
) -> AppResult<()> {
    let started = Instant::now();
    if call.input.get("__invalid_json").is_some() {
        update_call(ctx.app, b, &call.id, |c| {
            c.status = ToolStatus::Error;
            c.error =
                Some("The tool input was not valid JSON. Try again with valid arguments.".into());
        });
        return Ok(());
    }

    if call.name == "submit_plan" && tools::normalize_plan_input(&mut call.input) {
        let fixed = call.input.clone();
        update_call(ctx.app, b, &call.id, |c| c.input = fixed);
    }

    if call.name == "ask_user" {
        ask_user(ctx, b, &call).await?;
        persist(ctx.state, b);
        return Ok(());
    }
    if call.name == helpers::NAME {
        let result = helpers::run(ctx, b, &call).await;
        finish_call(ctx, b, &call.id, result, started)?;
        persist(ctx.state, b);
        return Ok(());
    }
    if call.name == "tool_search" {
        let started = Instant::now();
        let result = index.run(&call.input);
        let ms = started.elapsed().as_millis() as u64;
        update_call(ctx.app, b, &call.id, |c| {
            match result {
                Ok(o) => {
                    c.status = ToolStatus::Done;
                    c.output = Some(o.output);
                }
                Err(e) => {
                    c.status = ToolStatus::Error;
                    c.error = Some(e.message);
                }
            }
            c.duration_ms = Some(ms);
        });
        persist(ctx.state, b);
        return Ok(());
    }

    let prepared = match ctx.mcp.get(&call.name) {
        Some((server, tool)) => Ok(Prepared::Mcp(tools::McpPlan {
            server: server.clone(),
            tool: tool.clone(),
        })),
        None if call.name == crate::media::tool::NAME => {
            crate::media::tool::plan(ctx.state, &ctx.roots, &call.input).map(Prepared::Picture)
        }
        None => tools::prepare(&ctx.roots, &call.name, &call.input),
    };
    let prepared = match prepared {
        Ok(p) => p,
        Err(e) => {
            update_call(ctx.app, b, &call.id, |c| {
                c.status = ToolStatus::Error;
                c.error = Some(e.message);
            });
            return Ok(());
        }
    };

    let rule_tool = match prepared {
        Prepared::Fetch(_) => "web_fetch",
        Prepared::Search(_) => tools::websearch::RULE,
        Prepared::Mcp(_) => "mcp",
        Prepared::Picture(_) => crate::media::tool::NAME,
        _ => "run_command",
    };
    let prefixes = ctx
        .state
        .db
        .approval_prefixes(&ctx.chat.project_ids, rule_tool)
        .unwrap_or_default();
    if !ctx.trusted
        && let Gate::Ask = tools::gate(ctx.chat.approval_mode, &prepared, &prefixes)
    {
        let preview = match &prepared {
            Prepared::Write(p) => Some(p.meta()),
            Prepared::Patch(p) => Some(p.meta()),
            Prepared::Typed(p) => Some(p.meta()),
            Prepared::Command(p) => Some(tools::shell::meta(p, None)),
            Prepared::Fetch(p) => Some(p.meta()),
            Prepared::Search(p) => {
                let engine = ctx.search.as_ref().map_or("", |s| s.name());
                Some(p.meta(engine, Vec::new()))
            }
            Prepared::Mcp(p) => Some(crate::domain::ToolMeta::Mcp {
                server: p.server.name.clone(),
                tool: p.tool.clone(),
            }),
            Prepared::Picture(p) => Some(p.meta(None)),
            Prepared::Direct => None,
        };
        update_call(ctx.app, b, &call.id, |c| {
            c.status = ToolStatus::PendingApproval;
            c.meta = preview;
        });
        persist(ctx.state, b);
        set_status(ctx, RunStatus::Waiting);
        let rx = ctx.state.approvals.wait(&call.id);
        let decision = tokio::select! {
            d = rx => d.unwrap_or(Decision::Deny { note: None }),
            _ = ctx.cancel.cancelled() => {
                ctx.state.approvals.forget(&call.id);
                update_call(ctx.app, b, &call.id, |c| {
                    c.status = ToolStatus::Denied;
                    c.error = Some("The run was stopped before this was approved.".into());
                });
                return Err(AppError::new(ErrorKind::Cancelled, "Stopped"));
            }
        };
        set_status(ctx, RunStatus::Running);
        match decision {
            Decision::Approve | Decision::Answer { .. } | Decision::Answers { .. } => {}
            Decision::AlwaysAllow => {
                if let Prepared::Command(p) = &prepared {
                    let prefix = tools::command_prefix(&p.command);
                    if !prefix.is_empty() {
                        let project = ctx.chat.project_ids.first().map(String::as_str);
                        let _ = ctx
                            .state
                            .db
                            .add_approval_rule(project, "run_command", &prefix);
                    }
                }
                if let Prepared::Mcp(p) = &prepared {
                    let _ = ctx.state.db.add_approval_rule(None, "mcp", &p.rule());
                }
                if let Prepared::Fetch(p) = &prepared {
                    let _ = ctx.state.db.add_approval_rule(None, "web_fetch", &p.host);
                }
                if let Prepared::Picture(p) = &prepared {
                    let tool = crate::media::tool::NAME;
                    let _ = ctx.state.db.add_approval_rule(None, tool, &p.model.name);
                }
                if let Prepared::Search(_) = &prepared {
                    let rule = tools::websearch::RULE;
                    let _ = ctx.state.db.add_approval_rule(None, rule, "Web search");
                }
            }
            Decision::Deny { note } => {
                let msg = match note.filter(|n| !n.trim().is_empty()) {
                    Some(n) => format!("The user denied this action and said: {n}"),
                    None => "The user denied this action. Ask what they'd like instead, or try another approach.".into(),
                };
                update_call(ctx.app, b, &call.id, |c| {
                    c.status = ToolStatus::Denied;
                    c.error = Some(msg);
                });
                return Ok(());
            }
        }
    }

    let mut edits = Vec::new();
    let result: AppResult<tools::Outcome> = match prepared {
        Prepared::Write(plan) if plan.is_stale() => match refresh(ctx, &call, plan) {
            Ok(plan) => write(ctx, b, &call, plan, &mut edits),
            Err(e) => Err(e),
        },
        Prepared::Write(plan) => write(ctx, b, &call, plan, &mut edits),
        Prepared::Patch(plan) => patch(ctx, b, &call, plan, &mut edits),
        Prepared::Typed(typed) => background::type_into(ctx, &typed).await,
        Prepared::Command(plan) if plan.background => {
            update_call(ctx.app, b, &call.id, |c| {
                c.meta = Some(tools::shell::meta(&plan, None))
            });
            background::start(ctx, &b.msg.id, &call.id, &plan).await
        }
        Prepared::Command(plan) => {
            update_call(ctx.app, b, &call.id, |c| {
                c.meta = Some(tools::shell::meta(&plan, None))
            });
            let (chat_id, msg_id, call_id) =
                (ctx.chat.id.clone(), b.msg.id.clone(), call.id.clone());
            let app = ctx.app.clone();
            let shots = undo::before(ctx.state, &ctx.roots.write, &plan.command).await;
            let apart = tools::outside::before(&plan.command, &plan.cwd, &ctx.roots.write).await;
            let inside = safebox::for_chat(ctx.state, ctx.chat);
            let mut res = tools::shell::run(&plan, inside.as_deref(), ctx.cancel, move |text| {
                emit(
                    &app,
                    AgentEvent::ToolOutputDelta {
                        chat_id: chat_id.clone(),
                        message_id: msg_id.clone(),
                        call_id: call_id.clone(),
                        text,
                    },
                );
            })
            .await;
            let changed = undo::after(
                ctx.state,
                ctx.app,
                [&ctx.chat.id, &b.msg.id, &call.id],
                &shots,
            )
            .await;
            let paths: Vec<_> = changed.iter().map(|c| c.path.clone()).collect();
            checks::after_command(ctx, &plan.command, &paths).await;
            if let Ok(o) = &mut res
                && !changed.is_empty()
            {
                let names: Vec<String> = paths.iter().map(|p| ctx.roots.display(p)).collect();
                o.output.push_str(&undo::note(&names));
                let diffs = undo::diffs(&changed, |p| ctx.roots.display(p));
                undo::put_in(&mut o.meta, changed.len(), diffs);
            }
            let apart = tools::outside::after(apart).await;
            if inside.is_some()
                && let Ok(o) = &mut res
                && let Some(why) = SafeBox::explain(&o.output)
            {
                o.output.push_str(why);
            }
            if let Ok(o) = &mut res {
                undo::put_in(&mut o.meta, apart.len(), undo::outside_diffs(&apart));
            }
            res
        }
        Prepared::Fetch(plan) => tools::web::run(&plan, ctx.cancel).await,
        Prepared::Search(plan) => search(ctx, &plan).await,
        Prepared::Picture(plan) => {
            update_call(ctx.app, b, &call.id, |c| c.meta = Some(plan.meta(None)));
            picture(ctx, b, &call, plan).await
        }
        Prepared::Mcp(plan) => {
            let meta = crate::domain::ToolMeta::Mcp {
                server: plan.server.name.clone(),
                tool: plan.tool.clone(),
            };
            match ctx.state.mcp.client(&plan.server).await {
                Ok(client) => match client
                    .call(&plan.tool, call.input.clone(), ctx.cancel)
                    .await
                {
                    Ok((text, false)) => Ok(tools::Outcome {
                        output: text,
                        meta: Some(meta),
                    }),
                    Ok((text, true)) => Err(AppError::invalid(if text.is_empty() {
                        "The tool reported an error.".into()
                    } else {
                        text
                    })),
                    Err(e) => {
                        if matches!(e.kind, ErrorKind::Network | ErrorKind::Internal) {
                            ctx.state.mcp.drop_server(&plan.server.id);
                        }
                        Err(e)
                    }
                },
                Err(e) => Err(e),
            }
        }
        Prepared::Direct => direct(ctx, &call).await,
    };
    finish_call(ctx, b, &call.id, result, started)?;
    checks::after_edit(ctx, b, &call.id, edits).await;
    Ok(())
}

pub(super) async fn search(
    ctx: &RunCtx<'_>,
    plan: &tools::websearch::SearchPlan,
) -> AppResult<Outcome> {
    use tools::websearch::{Source, question, run};
    let source = ctx.search.as_ref().ok_or_else(|| {
        AppError::invalid("Web search isn't set up. The user can do that in Settings → Tools.")
    })?;
    let own = match source {
        Source::Own(cfg, model) => {
            let (system, input) = question(plan);
            Some(super::side::request(
                ctx.state, cfg, model, system, input, 1_500,
            ))
        }
        Source::Engine { .. } => None,
    };
    run(&ctx.state.http, source, plan, own, ctx.cancel).await
}

async fn picture(
    ctx: &RunCtx<'_>,
    b: &MessageBuilder,
    call: &ToolCall,
    mut plan: crate::media::tool::Plan,
) -> AppResult<Outcome> {
    let tell = crate::media::teller(ctx.app, &ctx.chat.id);
    let (bytes, outcome) = plan.make(ctx.state, &ctx.roots, ctx.cancel, &tell).await?;
    let before = std::fs::read(&plan.path).ok();
    if let Some(dir) = plan.path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::util::write_atomic(&plan.path, &bytes)?;
    if let Err(e) = ctx.state.db.add_checkpoint(
        &ctx.chat.id,
        &b.msg.id,
        &call.id,
        &plan.path.to_string_lossy(),
        before.as_deref(),
        &bytes,
    ) {
        log::error!("no undo point for {}: {}", plan.display, e.message);
    }
    emit(
        ctx.app,
        AgentEvent::FilesChanged {
            chat_id: ctx.chat.id.clone(),
        },
    );
    Ok(outcome)
}

fn refresh(ctx: &RunCtx<'_>, call: &ToolCall, stale: WritePlan) -> AppResult<WritePlan> {
    let changed = || {
        AppError::invalid(format!(
            "{} changed on disk while this edit was waiting, so nothing was written. Read the file again and redo \
             the edit on its current content.",
            stale.display
        ))
    };
    if call.name != "edit_file" {
        return Err(changed());
    }
    match tools::prepare(&ctx.roots, &call.name, &call.input) {
        Ok(Prepared::Write(plan)) => Ok(plan),
        _ => Err(changed()),
    }
}

fn write(
    ctx: &RunCtx<'_>,
    b: &MessageBuilder,
    call: &ToolCall,
    plan: WritePlan,
    edits: &mut Vec<checks::Edit>,
) -> AppResult<Outcome> {
    let before = std::fs::read(&plan.path).ok();
    let outcome = plan.apply()?;
    if let Err(e) = ctx.state.db.add_checkpoint(
        &ctx.chat.id,
        &b.msg.id,
        &call.id,
        &plan.path.to_string_lossy(),
        before.as_deref(),
        plan.new.as_bytes(),
    ) {
        log::error!("no undo point for {}: {}", plan.display, e.message);
    }
    emit(
        ctx.app,
        AgentEvent::FilesChanged {
            chat_id: ctx.chat.id.clone(),
        },
    );
    edits.push(checks::Edit {
        path: plan.path,
        before: plan.old,
        after: Some(plan.new),
    });
    Ok(outcome)
}

fn patch(
    ctx: &RunCtx<'_>,
    b: &MessageBuilder,
    call: &ToolCall,
    plan: tools::patch::PatchPlan,
    edits: &mut Vec<checks::Edit>,
) -> AppResult<Outcome> {
    let plan = match plan.stale() {
        None => plan,
        Some(name) => {
            let name = name.to_string();
            match tools::prepare(&ctx.roots, &call.name, &call.input) {
                Ok(Prepared::Patch(fresh)) => fresh,
                _ => {
                    return Err(AppError::invalid(format!(
                        "{name} changed on disk while this patch was waiting, so nothing was written. Read it again \
                         and send a new patch."
                    )));
                }
            }
        }
    };
    let outcome = plan.apply(|step, before| {
        let after = if step.change == crate::domain::FileChange::Deleted {
            ""
        } else {
            &step.plan.new
        };
        if let Err(e) = ctx.state.db.add_checkpoint(
            &ctx.chat.id,
            &b.msg.id,
            &call.id,
            &step.plan.path.to_string_lossy(),
            before.as_deref(),
            after.as_bytes(),
        ) {
            log::error!("no undo point for {}: {}", step.plan.display, e.message);
        }
    })?;
    emit(
        ctx.app,
        AgentEvent::FilesChanged {
            chat_id: ctx.chat.id.clone(),
        },
    );
    edits.extend(plan.steps.into_iter().map(|s| checks::Edit {
        path: s.plan.path,
        before: s.plan.old,
        after: (s.change != crate::domain::FileChange::Deleted).then_some(s.plan.new),
    }));
    Ok(outcome)
}

async fn ask_user(ctx: &RunCtx<'_>, b: &mut MessageBuilder, call: &ToolCall) -> AppResult<()> {
    let meta = match tools::question(&call.input) {
        Ok(m) => m,
        Err(e) => {
            update_call(ctx.app, b, &call.id, |c| {
                c.status = ToolStatus::Error;
                c.error = Some(e.message);
            });
            return Ok(());
        }
    };
    update_call(ctx.app, b, &call.id, |c| {
        c.status = ToolStatus::PendingApproval;
        c.meta = Some(meta);
    });
    persist(ctx.state, b);
    set_status(ctx, RunStatus::Waiting);
    let rx = ctx.state.approvals.wait(&call.id);
    let decision = tokio::select! {
        d = rx => d.unwrap_or(Decision::Deny { note: None }),
        _ = ctx.cancel.cancelled() => {
            ctx.state.approvals.forget(&call.id);
            update_call(ctx.app, b, &call.id, |c| {
                c.status = ToolStatus::Error;
                c.error = Some("The run was stopped before this was answered.".into());
            });
            return Err(AppError::new(ErrorKind::Cancelled, "Stopped"));
        }
    };
    set_status(ctx, RunStatus::Running);
    let answer = match decision {
        Decision::Answer { text } if !text.trim().is_empty() => Some(text.trim().to_string()),
        _ => None,
    };
    let output = match &answer {
        Some(a) => format!("The user answered: {a}"),
        None => "The user skipped this question. Go with the most sensible option, say in one line what \
                 you assumed, and continue."
            .to_string(),
    };
    update_call(ctx.app, b, &call.id, |c| {
        c.status = ToolStatus::Done;
        c.output = Some(output);
        if let Some(crate::domain::ToolMeta::Question { answer: a, .. }) = c.meta.as_mut() {
            *a = answer;
        }
    });
    Ok(())
}
