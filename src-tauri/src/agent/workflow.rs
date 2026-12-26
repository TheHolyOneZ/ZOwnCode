use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Arc;

use futures_util::FutureExt;
use serde::Deserialize;
use serde_json::json;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::builder::MessageBuilder;
use super::{
    PlanInput, RunCtx, RunMode, UserInput, chat_roots, crashed, empty_reply, exec, finish, reply,
    testing, title, user_message,
};
use crate::domain::{
    ApprovalMode, Chat, ChatMode, DiffKind, Message, ModelRef, Part, PlanStatus, Project,
    ProviderKind, Role, ToolCall, ToolMeta, ToolStatus,
};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::events::{AgentEvent, emit};
use crate::state::AppState;
use crate::tools;
use crate::util::{new_id, now_ms};
use crate::workflows::{StepKind, StepState, Workflow, WorkflowRun, WorkflowStatus, WorkflowStep};

const CHECK_SECS: u64 = 1_200;
const DIFF_CAP: usize = 60_000;
const NAMED: usize = 60;

pub const GUIDE: &str = "This chat is running a workflow: a chain of steps the user chose, each one sent to you as a \
<workflow_step> message. Do what the current step asks, completely, and nothing that belongs to a later step: those \
start on their own when you finish. Command results the workflow collected itself appear as <check> blocks. End each \
step with a short summary of what you did.";

pub const REVIEWER: &str = "You are the reviewer. Another model just changed this project to carry out the user's \
request, and you give the work a fresh, independent look. You can read and search, but not change anything.
- Judge the result against what the user asked for: is anything missing, wrong, or different from the request?
- Look for real problems: bugs, broken callers elsewhere in the project, unhandled errors and edge cases, security \
holes, tests that don't test what they claim. Confirm each one by reading the code around it; don't guess.
- Report only what is worth fixing now, most important first. For each: the file and line, what goes wrong and when, \
and how to fix it. Leave out style preferences, praise, and a summary of the changes.
- If nothing needs fixing, say so in one sentence.
- End your reply with one last line, either \"Verdict: pass\" or \"Verdict: changes needed\".";

#[derive(Debug, Clone, Copy, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GoOn {
    Continue,
    Skip,
}

enum End {
    Done(Option<String>),
    Skipped(String),
    Failed(String),
    Ask(Option<String>),
}

enum Checked {
    Passed,
    Refused,
    Failed(String),
}

struct Engine {
    state: Arc<AppState>,
    app: AppHandle,
    run: WorkflowRun,
    run_id: String,
    cancel: CancellationToken,
    clock: i64,
    place: Option<(String, i64)>,
    again: bool,
}

fn publish(state: &AppState, app: &AppHandle, run: &WorkflowRun) {
    if let Err(e) = state.db.save_workflow_run(run) {
        log::warn!("could not save a workflow: {}", e.message);
    }
    emit(
        app,
        AgentEvent::WorkflowChanged {
            chat_id: run.chat_id.clone(),
            run: Some(run.clone()),
        },
    );
}

pub fn drop_run(state: &AppState, app: &AppHandle, chat_id: &str) -> AppResult<()> {
    if state.db.delete_workflow_run(chat_id)? {
        emit(
            app,
            AgentEvent::WorkflowChanged {
                chat_id: chat_id.to_string(),
                run: None,
            },
        );
    }
    Ok(())
}

pub(super) fn drop_if_gone(state: &AppState, app: &AppHandle, chat_id: &str) {
    let Ok(Some(run)) = state.db.workflow_run(chat_id) else {
        return;
    };
    let kept = state
        .db
        .list_messages(chat_id)
        .is_ok_and(|list| list.iter().any(|m| m.id == run.request));
    if !kept {
        let _ = drop_run(state, app, chat_id);
    }
}

pub(super) fn step_of(m: &Message) -> Option<usize> {
    m.parts.iter().find_map(|p| match p {
        Part::Step { index, .. } => Some(*index as usize),
        _ => None,
    })
}

fn ready(state: &AppState, chat: &Chat, run: &WorkflowRun) -> AppResult<()> {
    if chat.project_ids.is_empty() {
        return Err(AppError::invalid(
            "Add a project to this chat first. A workflow needs files to work on.",
        ));
    }
    let models = state.db.list_models()?;
    let missing = run.steps.iter().map(|s| &s.step).find(|s| {
        s.model.as_ref().is_some_and(|r| {
            !models
                .iter()
                .any(|m| m.provider_id == r.provider_id && m.model_id == r.model_id)
        })
    });
    match missing {
        Some(s) => Err(AppError::invalid(format!(
            "The model for the step \"{}\" isn't available any more. Choose another one for it in Settings, then Workflows.",
            s.title
        ))),
        None => Ok(()),
    }
}

fn step_chat(chat: &Chat, kind: StepKind, by: Option<&WorkflowStep>, runs: ProviderKind) -> Chat {
    let mut c = chat.clone();
    if let Some(model) = by.and_then(|s| s.model.clone()) {
        c.model = model;
    }
    if let Some(effort) = by.and_then(|s| s.effort) {
        c.effort = effort;
    }
    let looks = matches!(kind, StepKind::Plan | StepKind::Review);
    c.mode = if chat.mode == ChatMode::Native && runs.runs_itself() && !looks {
        ChatMode::Native
    } else {
        ChatMode::Agent
    };
    if looks && runs == ProviderKind::Acp {
        c.approval_mode = ApprovalMode::Ask;
    }
    c
}

fn kind_of(state: &AppState, model: &ModelRef) -> AppResult<ProviderKind> {
    Ok(state.db.get_provider(&model.provider_id)?.kind)
}

fn chat_for(
    state: &AppState,
    chat: &Chat,
    kind: StepKind,
    by: Option<&WorkflowStep>,
) -> AppResult<Chat> {
    let model = by.and_then(|s| s.model.as_ref()).unwrap_or(&chat.model);
    Ok(step_chat(chat, kind, by, kind_of(state, model)?))
}

pub(super) fn answering(state: &AppState, chat: Chat, mode: RunMode) -> (Chat, RunMode) {
    let step = match state.db.workflow_run(&chat.id) {
        Ok(Some(run)) if run.status == WorkflowStatus::Waiting => {
            run.current().map(|s| s.step.clone())
        }
        _ => None,
    };
    match step {
        Some(s) if s.kind == StepKind::Plan && matches!(mode, RunMode::Normal) => {
            match chat_for(state, &chat, StepKind::Plan, Some(&s)) {
                Ok(planner) => (planner, RunMode::Plan),
                Err(_) => (chat, mode),
            }
        }
        _ => (chat, mode),
    }
}

fn claim(state: &AppState, chat_id: &str, run_id: &str) -> AppResult<CancellationToken> {
    state.runs.start(chat_id, run_id).ok_or_else(|| {
        AppError::invalid("This chat is already working. Stop it or wait for it to finish.")
    })
}

pub fn start(
    state: Arc<AppState>,
    app: AppHandle,
    chat_id: &str,
    workflow: &Workflow,
    mut input: UserInput,
) -> AppResult<()> {
    if input.text.trim().is_empty() {
        return Err(AppError::invalid("Say what the workflow should work on."));
    }
    let chat = state.db.get_chat(chat_id)?;
    let files = input.files.take().unwrap_or_default();
    let user = user_message(&state, &chat, input, files);
    let run = WorkflowRun::new(chat_id, workflow, &user.id, user.created_at);
    begin(state, app, &chat, run, user)
}

pub(super) fn restart(
    state: Arc<AppState>,
    app: AppHandle,
    mut run: WorkflowRun,
    user: Message,
) -> AppResult<()> {
    let chat = state.db.get_chat(&run.chat_id)?;
    run.go_to(0);
    run.started_at = now_ms();
    begin(state, app, &chat, run, user)
}

fn begin(
    state: Arc<AppState>,
    app: AppHandle,
    chat: &Chat,
    run: WorkflowRun,
    user: Message,
) -> AppResult<()> {
    ready(&state, chat, &run)?;
    let run_id = new_id();
    let cancel = claim(&state, &chat.id, &run_id)?;
    let saved = state
        .db
        .upsert_message(&user)
        .and_then(|_| state.db.delete_messages_after(&chat.id, user.created_at));
    if let Err(e) = saved {
        state.runs.finish(&chat.id, &run_id);
        return Err(e);
    }
    let clock = user.created_at;
    title::name_after_request(&state, &app, &mut chat.clone(), &user);
    emit(
        &app,
        AgentEvent::RunStarted {
            chat_id: chat.id.clone(),
            user_message: user,
            assistant_message: None,
        },
    );
    launch(state, app, run, run_id, cancel, clock, None, false);
    Ok(())
}

pub(super) fn redo(
    state: Arc<AppState>,
    app: AppHandle,
    mut run: WorkflowRun,
    message: &Message,
    index: usize,
) -> AppResult<()> {
    let chat = state.db.get_chat(&run.chat_id)?;
    run.go_to(index);
    ready(&state, &chat, &run)?;
    let run_id = new_id();
    let cancel = claim(&state, &chat.id, &run_id)?;
    if let Err(e) = state.db.delete_messages_from(&chat.id, message.created_at) {
        state.runs.finish(&chat.id, &run_id);
        return Err(e);
    }
    let place = Some((message.id.clone(), message.created_at));
    let clock = message.created_at - 1;
    launch(state, app, run, run_id, cancel, clock, place, false);
    Ok(())
}

pub fn waits_for_plan(state: &AppState, chat_id: &str) -> bool {
    state
        .db
        .workflow_run(chat_id)
        .ok()
        .flatten()
        .is_some_and(|r| {
            r.status == WorkflowStatus::Waiting
                && r.current().is_some_and(|s| s.step.kind == StepKind::Plan)
        })
}

pub fn go_on(
    state: Arc<AppState>,
    app: AppHandle,
    chat_id: &str,
    how: GoOn,
    model: Option<ModelRef>,
) -> AppResult<()> {
    let mut run = state
        .db
        .workflow_run(chat_id)?
        .ok_or_else(|| AppError::not_found("This chat has no workflow to continue."))?;
    let chat = state.db.get_chat(chat_id)?;
    let at = run.position as usize;
    let messages = state.db.list_messages(chat_id)?;
    let mut again = false;
    if let Some(model) = &model {
        run.swap_model(at, model);
    }
    match (run.status, how) {
        (WorkflowStatus::Running, _) if state.runs.busy(chat_id) => {
            return Err(AppError::invalid("This workflow is already running."));
        }
        (WorkflowStatus::Done, _) => {
            return Err(AppError::invalid("This workflow is already finished."));
        }
        (WorkflowStatus::Waiting, _) => {
            if let Some((m, id)) = proposed(&messages, &run) {
                approve(&state, &app, m, &id);
            }
            run.go_to(at + 1);
        }
        (_, GoOn::Skip) => {
            run.go_to(at + 1);
            if let Some(s) = run.steps.get_mut(at) {
                s.state = StepState::Skipped;
                s.note = Some("Skipped by you".into());
            }
        }
        (status, GoOn::Continue) => {
            again = status == WorkflowStatus::Stopped;
            run.go_to(at);
        }
    }
    ready(&state, &chat, &run)?;
    let run_id = new_id();
    let cancel = claim(&state, chat_id, &run_id)?;
    let clock = messages.last().map_or(0, |m| m.created_at);
    launch(state, app, run, run_id, cancel, clock, None, again);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn launch(
    state: Arc<AppState>,
    app: AppHandle,
    mut run: WorkflowRun,
    run_id: String,
    cancel: CancellationToken,
    clock: i64,
    place: Option<(String, i64)>,
    again: bool,
) {
    run.status = WorkflowStatus::Running;
    run.note = None;
    publish(&state, &app, &run);
    let engine = Engine {
        state,
        app,
        run,
        run_id,
        cancel,
        clock,
        place,
        again,
    };
    tauri::async_runtime::spawn(engine.drive());
}

fn since<'a>(messages: &'a [Message], run: &WorkflowRun) -> &'a [Message] {
    let at = messages
        .iter()
        .position(|m| m.id == run.request)
        .unwrap_or(0);
    &messages[at..]
}

fn plan_call(m: &Message) -> Option<&ToolCall> {
    m.parts.iter().rev().find_map(|p| match p {
        Part::Tool { call } if call.name == "submit_plan" && call.status == ToolStatus::Done => {
            Some(call)
        }
        _ => None,
    })
}

fn is_approved(call: &ToolCall) -> bool {
    matches!(
        call.meta,
        Some(ToolMeta::Plan {
            status: PlanStatus::Approved
        })
    )
}

fn proposed(messages: &[Message], run: &WorkflowRun) -> Option<(Message, String)> {
    let kind = run.current().map(|s| s.step.kind);
    if kind != Some(StepKind::Plan) {
        return None;
    }
    let (m, call) = since(messages, run)
        .iter()
        .rev()
        .find_map(|m| plan_call(m).map(|c| (m, c)))?;
    (!is_approved(call)).then(|| (m.clone(), call.id.clone()))
}

fn approved(messages: &[Message], run: &WorkflowRun) -> Option<PlanInput> {
    since(messages, run)
        .iter()
        .rev()
        .find_map(plan_call)
        .filter(|c| is_approved(c))
        .map(|c| PlanInput::from_input(&c.input))
        .filter(|p| !p.steps.is_empty())
}

fn approve(state: &AppState, app: &AppHandle, mut m: Message, call_id: &str) {
    for p in &mut m.parts {
        if let Part::Tool { call } = p
            && call.id == call_id
        {
            call.meta = Some(ToolMeta::Plan {
                status: PlanStatus::Approved,
            });
        }
    }
    let _ = state.db.upsert_message(&m);
    emit(
        app,
        AgentEvent::MessageSaved {
            chat_id: m.chat_id.clone(),
            message: m,
        },
    );
}

fn verdict(m: &Message) -> Option<bool> {
    let text = m.parts.iter().rev().find_map(|p| match p {
        Part::Text { text } if !text.trim().is_empty() => Some(text.as_str()),
        _ => None,
    })?;
    text.lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(6)
        .find_map(|l| {
            let plain: String = l
                .chars()
                .filter(|c| !matches!(c, '*' | '_' | '`' | '#' | '"' | '>'))
                .collect::<String>()
                .to_lowercase();
            let said = plain
                .split_once("verdict")?
                .1
                .trim_start_matches([':', ' ', '-']);
            if said.starts_with("pass") || said.starts_with("approve") {
                Some(true)
            } else if said.starts_with("change") || said.starts_with("fail") {
                Some(false)
            } else {
                None
            }
        })
}

fn rounds(n: u32) -> String {
    if n == 1 {
        "1 round".into()
    } else {
        format!("{n} rounds")
    }
}

fn gist(output: &str) -> String {
    output
        .chars()
        .filter(|c| !c.is_ascii_digit() && !c.is_whitespace())
        .collect()
}

fn plan_text(step: &WorkflowStep, itself: bool, again: bool) -> String {
    let mut s = String::new();
    if again {
        s.push_str("This step was stopped before it was finished. Pick it up from where it was.\n");
    }
    s.push_str(
        "Plan the user's request. Read the code that matters first, then propose the plan. Don't change any files \
         and don't run commands that change anything.",
    );
    if itself {
        s.push_str(
            " Write the plan as a short numbered list of concrete steps, each naming the file it touches, then stop \
             and wait.",
        );
    }
    if !step.instructions.is_empty() {
        s.push_str(&format!("\n\n{}", step.instructions));
    }
    s
}

fn work_text(step: &WorkflowStep, planned: bool, later: &[&str], again: bool) -> String {
    let mut s = String::new();
    if again {
        s.push_str(
            "This step was stopped before it was finished. Look at what is already done, then finish it.\n",
        );
    }
    if step.instructions.is_empty() {
        s.push_str(if planned {
            "Carry out the approved plan, step by step, until the user's request is complete. If a step turns out to \
             be wrong, adapt and say briefly what you changed and why."
        } else {
            "Carry out the user's request until it is complete."
        });
    } else {
        s.push_str(&step.instructions);
    }
    if !later.is_empty() {
        s.push_str(&format!(
            "\n\nLater steps start on their own: {}. Leave their work to them.",
            later.join(", ")
        ));
    }
    s
}

fn fix_check_text(round: u32, of: u32, same: bool, again: bool) -> String {
    let mut s = format!(
        "The check above failed. Find the cause and fix it (round {round} of {of}).\n\
         - Fix the code, not the check: don't skip, weaken or delete tests to get past it. If a test itself is wrong, \
         correct it and say why.\n\
         - Run single tests while you work if that helps. The full check runs again on its own when you finish."
    );
    if same {
        s.push_str(
            "\n- The result is the same as before your last change, so that change missed the cause. Look again and \
             try something else.",
        );
    }
    if again {
        s.push_str("\n- An earlier try at this was stopped halfway. Look at what is already changed first.");
    }
    s
}

const FIX_REVIEW: &str = "The review above asks for changes. Work through its points and fix them. If a point is \
wrong, leave the code as it is and say why. Don't start anything the review didn't ask for.";

struct Changed {
    names: Vec<String>,
    diff: String,
}

fn unified(name: &str, old: &str, new: &str) -> String {
    let d = tools::diff::diff(old, new);
    let mut s = format!("--- {name}\n+++ {name}\n");
    for l in &d.lines {
        s.push_str(match l.kind {
            DiffKind::Add => "+",
            DiffKind::Del => "-",
            DiffKind::Ctx => " ",
            DiffKind::Hunk => "",
        });
        s.push_str(&l.text);
        s.push('\n');
    }
    s
}

fn changed_since(state: &AppState, chat: &Chat, at: i64) -> Changed {
    let roots = chat_roots(&projects(state, chat));
    let mut out = Changed {
        names: Vec::new(),
        diff: String::new(),
    };
    let text = |b: &[u8]| {
        if b.iter().take(8_000).any(|c| *c == 0) {
            format!("(binary file, {} bytes)\n", b.len())
        } else {
            String::from_utf8_lossy(b).into_owned()
        }
    };
    let mut left_out = 0;
    for o in state.db.originals_since(&chat.id, at).unwrap_or_default() {
        let path = Path::new(&o.path);
        let now = std::fs::read(path).ok();
        if now == o.before {
            continue;
        }
        let name = roots.display(path);
        let part = match (&o.before, &now) {
            (Some(_), None) => format!("--- {name}\n+++ /dev/null\n(the file was deleted)\n"),
            (before, _) => unified(
                &name,
                &before.as_deref().map(text).unwrap_or_default(),
                &now.as_deref().map(text).unwrap_or_default(),
            ),
        };
        out.names.push(name);
        if out.diff.len() + part.len() > DIFF_CAP {
            left_out += 1;
        } else {
            out.diff.push_str(&part);
        }
    }
    if left_out > 0 {
        out.diff.push_str(&format!(
            "\n({left_out} more changed files are too long to show here. Read them with your tools.)\n"
        ));
    }
    out
}

fn review_text(
    step: &WorkflowStep,
    plan: Option<&PlanInput>,
    changed: Option<&Changed>,
    earlier: Option<&str>,
    itself: bool,
) -> String {
    let mut s = String::new();
    if itself {
        s.push_str(REVIEWER);
        s.push_str("\n\n");
    }
    match changed {
        Some(c) => {
            let more = c.names.len().saturating_sub(NAMED);
            s.push_str(&format!(
                "Review the changes made for the request above. Changed files: {}{}. The full diff is attached; read \
                 the files themselves for context.",
                c.names[..c.names.len().min(NAMED)].join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ));
        }
        None => s.push_str(
            "Review the uncommitted changes in this project (see them with git status and git diff), keeping the \
             request above in mind. If there are none, say so and pass.",
        ),
    }
    if let Some(plan) = plan {
        s.push_str(&format!(
            "\n\nThe plan the user approved:\n{}",
            plan.prompt()
        ));
    }
    if let Some(text) = earlier {
        s.push_str(&format!(
            "\n\nYour earlier review of this work said:\n<earlier_review>\n{}\n</earlier_review>\nIts points were \
             worked on since. Check that they are really fixed and that the fixes broke nothing. Don't bring up new \
             minor points now.",
            text.trim()
        ));
    }
    if !step.instructions.is_empty() {
        s.push_str(&format!("\n\nThe user also asks: {}", step.instructions));
    }
    s
}

fn projects(state: &AppState, chat: &Chat) -> Vec<Project> {
    state.db.projects_for(chat)
}

pub fn test_command(projects: &[Project]) -> Option<(String, String)> {
    projects
        .iter()
        .find_map(|p| testing::find(Path::new(&p.path)).map(|c| (c, p.path.clone())))
}

fn said(m: &Message) -> String {
    m.parts
        .iter()
        .filter_map(|p| match p {
            Part::Text { text } => Some(text.trim()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

impl Engine {
    async fn drive(mut self) {
        let result = AssertUnwindSafe(self.walk())
            .catch_unwind()
            .await
            .unwrap_or_else(|_| Err(crashed()));
        if let Err(e) = &result {
            let at = self.run.position as usize;
            if let Some(s) = self.run.steps.get_mut(at) {
                s.state = StepState::Pending;
            }
            self.run.status = WorkflowStatus::Stopped;
            self.run.note = (e.kind != ErrorKind::Cancelled).then(|| e.message.clone());
            self.publish();
        }
        match self.state.db.get_chat(&self.run.chat_id) {
            Ok(chat) => finish(self.state, self.app, &chat, &self.run_id, result),
            Err(_) => self.state.runs.finish(&self.run.chat_id, &self.run_id),
        }
    }

    fn publish(&self) {
        publish(&self.state, &self.app, &self.run);
    }

    fn mark(&mut self, at: usize, state: StepState, note: Option<String>) {
        if let Some(s) = self.run.steps.get_mut(at) {
            s.state = state;
            s.note = note;
        }
    }

    fn tick(&mut self) -> i64 {
        self.clock = now_ms().max(self.clock + 1);
        self.clock
    }

    async fn walk(&mut self) -> AppResult<()> {
        loop {
            if self.cancel.is_cancelled() {
                return Err(AppError::new(ErrorKind::Cancelled, "Stopped"));
            }
            let at = self.run.position as usize;
            let Some(step) = self.run.steps.get(at).map(|s| s.step.clone()) else {
                self.run.status = WorkflowStatus::Done;
                self.publish();
                return Ok(());
            };
            let last = at + 1 == self.run.steps.len();
            self.mark(at, StepState::Running, None);
            self.publish();
            let end = match step.kind {
                StepKind::Plan => self.plan(at, &step, last).await?,
                StepKind::Work => self.work(at, &step).await?,
                StepKind::Check => self.check(at, &step).await?,
                StepKind::Review => self.review(at, &step).await?,
                StepKind::Fix => End::Skipped("This step can't run on its own".into()),
            };
            self.again = false;
            let mut wait = step.pause && !last && step.kind != StepKind::Plan;
            match end {
                End::Done(note) => self.mark(at, StepState::Done, note),
                End::Skipped(note) => {
                    wait = false;
                    self.mark(at, StepState::Skipped, Some(note));
                }
                End::Failed(note) => {
                    self.mark(at, StepState::Failed, Some(note.clone()));
                    self.run.status = WorkflowStatus::Failed;
                    self.run.note = Some(note);
                    self.publish();
                    return Ok(());
                }
                End::Ask(note) => {
                    wait = true;
                    self.mark(at, StepState::Done, None);
                    self.run.note = note;
                }
            }
            if wait {
                self.run.status = WorkflowStatus::Waiting;
                self.publish();
                return Ok(());
            }
            self.run.position += 1;
            self.run.round = 0;
        }
    }

    fn messages(&self) -> AppResult<Vec<Message>> {
        self.state.db.list_messages(&self.run.chat_id)
    }

    fn step_part(&self, at: usize, kind: StepKind, title: &str, rounds: u32, text: String) -> Part {
        Part::Step {
            index: at as u32,
            total: self.run.steps.len() as u32,
            kind,
            title: title.into(),
            round: (self.run.round > 0).then_some(self.run.round),
            rounds: (rounds > 0).then_some(rounds),
            text,
        }
    }

    fn open(&mut self, parts: Vec<Part>) -> Message {
        let (id, created_at) = match self.place.take() {
            Some((id, at)) => {
                self.clock = at;
                (id, at)
            }
            None => (new_id(), self.tick()),
        };
        Message {
            id,
            chat_id: self.run.chat_id.clone(),
            role: Role::User,
            parts,
            model: None,
            provider_id: None,
            usage: None,
            created_at,
            duration_ms: None,
        }
    }

    async fn say(&mut self, chat: &Chat, parts: Vec<Part>, mode: RunMode) -> AppResult<Message> {
        let user = self.open(parts);
        self.state.db.upsert_message(&user)?;
        let mode = match mode {
            RunMode::Review(mut ids) => {
                ids.push(user.id.clone());
                RunMode::Review(ids)
            }
            other => other,
        };
        let at = self.tick();
        let assistant = empty_reply(chat, at);
        let _ = self.state.db.set_active_run(&assistant);
        let _ = self.state.db.touch_chat(&chat.id);
        emit(
            &self.app,
            AgentEvent::RunStarted {
                chat_id: chat.id.clone(),
                user_message: user,
                assistant_message: Some(assistant.clone()),
            },
        );
        let (message, result) =
            reply(&self.state, &self.app, chat, assistant, &self.cancel, mode).await;
        result?;
        if let Some(Part::Error { message }) = message.parts.last() {
            return Err(AppError::provider(message.clone()));
        }
        tauri::async_runtime::spawn(title::generate_title(
            self.state.clone(),
            self.app.clone(),
            chat.id.clone(),
        ));
        Ok(message)
    }

    fn chat(&self) -> AppResult<Chat> {
        self.state.db.get_chat(&self.run.chat_id)
    }

    fn itself(&self, chat: &Chat) -> bool {
        chat.mode == ChatMode::Native
            || kind_of(&self.state, &chat.model).is_ok_and(|k| k == ProviderKind::Acp)
    }

    async fn plan(&mut self, at: usize, step: &WorkflowStep, last: bool) -> AppResult<End> {
        let chat = chat_for(&self.state, &self.chat()?, StepKind::Plan, Some(step))?;
        let itself = self.itself(&chat);
        let text = plan_text(step, itself, self.again);
        let part = self.step_part(at, StepKind::Plan, &step.title, 0, text);
        let message = self.say(&chat, vec![part], RunMode::Plan).await?;
        let call = plan_call(&message).map(|c| c.id.clone());
        Ok(match call {
            _ if last => End::Done(None),
            Some(_) if step.pause => End::Ask(None),
            Some(id) => {
                approve(&self.state, &self.app, message, &id);
                End::Done(None)
            }
            None if itself && !step.pause => End::Done(None),
            None if itself => End::Ask(None),
            None => End::Ask(Some(
                "No plan was proposed. Answer above, or go on without one.".into(),
            )),
        })
    }

    async fn work(&mut self, at: usize, step: &WorkflowStep) -> AppResult<End> {
        let chat = chat_for(&self.state, &self.chat()?, StepKind::Work, Some(step))?;
        let plan = approved(&self.messages()?, &self.run);
        let later: Vec<&str> = self.run.steps[at + 1..]
            .iter()
            .map(|s| s.step.title.as_str())
            .collect();
        let text = work_text(step, plan.is_some(), &later, self.again);
        let part = self.step_part(at, StepKind::Work, &step.title, 0, text);
        self.say(&chat, vec![part], RunMode::Step(plan)).await?;
        Ok(End::Done(None))
    }

    async fn check(&mut self, at: usize, step: &WorkflowStep) -> AppResult<End> {
        let chat = self.chat()?;
        crate::worktrees::follow(&self.state, &chat).await?;
        let projects = projects(&self.state, &chat);
        let found = if step.command.is_empty() {
            test_command(&projects)
        } else {
            projects
                .first()
                .map(|p| (step.command.clone(), p.path.clone()))
        };
        let Some((command, dir)) = found else {
            return Ok(End::Skipped(
                "No test command was found in this project. You can set one for this step in Settings.".into(),
            ));
        };
        let by = if step.model.is_some() {
            Some(step.clone())
        } else {
            self.run.builder_before(at).cloned()
        };
        let fixer = chat_for(&self.state, &chat, StepKind::Fix, by.as_ref())?;
        let mut trusted = !step.command.is_empty();
        let mut before: Option<String> = None;
        let mut idle = false;
        loop {
            let done = self
                .run_check(at, step, &fixer, &projects, [&command, &dir], trusted)
                .await?;
            let output = match done {
                Checked::Passed => {
                    return Ok(End::Done(Some(match self.run.round {
                        0 => "Passed".into(),
                        n => format!("Passed after {}", rounds(n)),
                    })));
                }
                Checked::Refused => {
                    return Ok(End::Skipped("You didn't allow the command".into()));
                }
                Checked::Failed(output) => output,
            };
            trusted = true;
            let now = gist(&output);
            let same = before.as_ref() == Some(&now);
            if self.run.round >= step.rounds {
                return Ok(End::Failed(match step.rounds {
                    0 => format!("{command} failed"),
                    n => format!("{command} still fails after {}", rounds(n)),
                }));
            }
            if same && idle {
                return Ok(End::Failed(format!(
                    "{command} still fails, and the last round changed nothing"
                )));
            }
            self.run.round += 1;
            self.publish();
            let started = now_ms();
            let text = fix_check_text(self.run.round, step.rounds, same, self.again);
            self.again = false;
            let part = self.step_part(at, StepKind::Fix, &step.title, step.rounds, text);
            let plan = approved(&self.messages()?, &self.run);
            self.say(&fixer, vec![part], RunMode::Step(plan)).await?;
            idle = self
                .state
                .db
                .originals_since(&chat.id, started)
                .is_ok_and(|l| l.is_empty());
            before = Some(now);
        }
    }

    async fn run_check(
        &mut self,
        at: usize,
        step: &WorkflowStep,
        chat: &Chat,
        projects: &[Project],
        [command, dir]: [&str; 2],
        trusted: bool,
    ) -> AppResult<Checked> {
        let call_id = format!("check_{}", new_id());
        let parts = vec![
            self.step_part(at, StepKind::Check, &step.title, step.rounds, String::new()),
            Part::Tool {
                call: ToolCall {
                    id: call_id.clone(),
                    name: "run_command".into(),
                    input: json!({ "command": command, "cwd": dir, "timeout_secs": CHECK_SECS }),
                    status: ToolStatus::Running,
                    output: None,
                    error: None,
                    duration_ms: None,
                    meta: None,
                    checks: None,
                    opaque: None,
                    cut: None,
                },
            },
        ];
        let message = self.open(parts);
        self.state.db.upsert_message(&message)?;
        emit(
            &self.app,
            AgentEvent::RunStarted {
                chat_id: chat.id.clone(),
                user_message: message.clone(),
                assistant_message: None,
            },
        );
        let window = self
            .state
            .db
            .list_models()?
            .into_iter()
            .find(|m| m.provider_id == chat.model.provider_id && m.model_id == chat.model.model_id)
            .map_or(128_000, |m| m.context_window);
        let ctx = RunCtx {
            state: &self.state,
            app: &self.app,
            chat,
            projects: projects.to_vec(),
            roots: chat_roots(projects),
            mcp: Default::default(),
            output_cap: (window / 6).clamp(4_000, 24_000) as usize,
            skills: Vec::new(),
            search: None,
            cancel: &self.cancel,
            session: chat.id.clone(),
            only: None,
            trusted,
        };
        let mut b = MessageBuilder::new(message);
        let shell = tools::specs(true, true)
            .into_iter()
            .filter(|t| t.name == "run_command")
            .collect();
        let mut index = tools::index::ToolIndex::new(shell, Vec::new());
        let ran = exec::execute_calls(&ctx, &mut b, &mut index).await;
        b.seal();
        self.state.db.upsert_message(&b.msg)?;
        emit(
            &self.app,
            AgentEvent::MessageSaved {
                chat_id: chat.id.clone(),
                message: b.msg.clone(),
            },
        );
        ran?;
        let Some(call) = b.tool_mut(&call_id) else {
            return Err(AppError::internal("The check disappeared."));
        };
        Ok(match (&call.status, &call.meta) {
            (ToolStatus::Denied, _) => Checked::Refused,
            (
                ToolStatus::Done,
                Some(ToolMeta::Command {
                    exit_code: Some(0), ..
                }),
            ) => Checked::Passed,
            _ => Checked::Failed(
                call.output
                    .clone()
                    .or(call.error.clone())
                    .unwrap_or_default(),
            ),
        })
    }

    async fn review(&mut self, at: usize, step: &WorkflowStep) -> AppResult<End> {
        let base = self.chat()?;
        let chat = chat_for(&self.state, &base, StepKind::Review, Some(step))?;
        let itself = self.itself(&chat);
        let builder = self.run.builder_before(at).cloned();
        let fixer = chat_for(&self.state, &base, StepKind::Fix, builder.as_ref())?;
        let mut earlier: Option<String> = None;
        loop {
            let changed = changed_since(&self.state, &base, self.run.started_at);
            let changed = (!changed.names.is_empty()).then_some(changed);
            if changed.is_none() && builder.is_some() {
                return Ok(End::Skipped("Nothing was changed".into()));
            }
            let messages = self.messages()?;
            let plan = approved(&messages, &self.run);
            let text = review_text(
                step,
                plan.as_ref(),
                changed.as_ref(),
                earlier.as_deref(),
                itself,
            );
            let mut parts =
                vec![self.step_part(at, StepKind::Review, &step.title, step.rounds, text)];
            if let Some(c) = changed {
                parts.push(Part::File {
                    path: "changes.diff".into(),
                    content: c.diff,
                });
            }
            let asked: Vec<String> = since(&messages, &self.run)
                .iter()
                .filter(|m| m.role == Role::User && step_of(m).is_none())
                .map(|m| m.id.clone())
                .collect();
            let message = self.say(&chat, parts, RunMode::Review(asked)).await?;
            let round = self.run.round;
            match verdict(&message) {
                Some(true) => {
                    return Ok(End::Done(Some(if round == 0 {
                        "No problems found".into()
                    } else {
                        format!("Clean after {}", rounds(round))
                    })));
                }
                None => return Ok(End::Done(Some("No clear verdict, please read it".into()))),
                Some(false) if round >= step.rounds => {
                    return Ok(End::Done(Some(if step.rounds == 0 {
                        "Changes suggested".into()
                    } else {
                        "Some points are still open".into()
                    })));
                }
                Some(false) => {}
            }
            earlier = Some(said(&message));
            self.run.round += 1;
            self.publish();
            let part = self.step_part(
                at,
                StepKind::Fix,
                &step.title,
                step.rounds,
                FIX_REVIEW.into(),
            );
            self.say(&fixer, vec![part], RunMode::Step(plan)).await?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Effort;
    use crate::workflows::built_in;

    fn message(role: Role, parts: Vec<Part>) -> Message {
        Message {
            id: new_id(),
            chat_id: "c".into(),
            role,
            parts,
            model: None,
            provider_id: None,
            usage: None,
            created_at: 1,
            duration_ms: None,
        }
    }

    fn text(t: &str) -> Part {
        Part::Text { text: t.into() }
    }

    fn plan(status: PlanStatus) -> Part {
        Part::Tool {
            call: ToolCall {
                id: "p".into(),
                name: "submit_plan".into(),
                input: json!({ "summary": "s", "steps": ["one"] }),
                status: ToolStatus::Done,
                output: None,
                error: None,
                duration_ms: None,
                meta: Some(ToolMeta::Plan { status }),
                checks: None,
                opaque: None,
                cut: None,
            },
        }
    }

    #[test]
    fn verdicts_are_read_from_the_last_lines() {
        let says = |t: &str| verdict(&message(Role::Assistant, vec![text(t)]));
        assert_eq!(says("All good.\n\nVerdict: pass"), Some(true));
        assert_eq!(says("1. Bug\n\n**Verdict: changes needed**"), Some(false));
        assert_eq!(says("**Verdict:** pass\n"), Some(true));
        assert_eq!(says("My verdict is that it works"), None);
        assert_eq!(says("Looks fine"), None);
    }

    #[test]
    fn an_approved_plan_reaches_the_next_steps() {
        let request = message(Role::User, vec![text("do it")]);
        let mut run = WorkflowRun::new("c", &built_in()[0], &request.id, 1);
        let old = message(Role::Assistant, vec![plan(PlanStatus::Approved)]);
        let list = vec![
            old,
            request,
            message(Role::Assistant, vec![plan(PlanStatus::Proposed)]),
        ];
        assert!(approved(&list, &run).is_none());
        assert!(proposed(&list, &run).is_some());
        run.position = 1;
        assert!(proposed(&list, &run).is_none());
        let mut list = list;
        list[2].parts = vec![plan(PlanStatus::Approved)];
        assert_eq!(approved(&list, &run).unwrap().steps, ["one"]);
    }

    #[test]
    fn steps_change_the_model_and_keep_looking_steps_harmless() {
        let chat = Chat {
            id: "c".into(),
            title: "t".into(),
            project_ids: vec![],
            model: ModelRef {
                provider_id: "p".into(),
                model_id: "m".into(),
            },
            effort: Effort::Medium,
            approval_mode: ApprovalMode::FullAuto,
            mode: ChatMode::Native,
            architect_config: None,
            pinned: false,
            media: false,
            updated_at: 0,
            status: crate::domain::RunStatus::Idle,
            summary: None,
            summary_upto: None,
        };
        let mut step = built_in()[0].steps[3].clone();
        step.model = Some(ModelRef {
            provider_id: "q".into(),
            model_id: "n".into(),
        });
        step.effort = Some(Effort::High);
        let c = step_chat(
            &chat,
            StepKind::Review,
            Some(&step),
            ProviderKind::ClaudeCode,
        );
        assert_eq!(c.model.model_id, "n");
        assert_eq!(c.effort, Effort::High);
        assert_eq!(c.mode, ChatMode::Agent);
        assert_eq!(c.approval_mode, ApprovalMode::FullAuto);
        let c = step_chat(&chat, StepKind::Review, None, ProviderKind::Acp);
        assert_eq!(c.approval_mode, ApprovalMode::Ask);
        let c = step_chat(&chat, StepKind::Work, None, ProviderKind::ClaudeCode);
        assert_eq!(c.mode, ChatMode::Native);
        let c = step_chat(&chat, StepKind::Work, None, ProviderKind::Ollama);
        assert_eq!(c.mode, ChatMode::Agent);
    }

    #[test]
    fn the_same_failure_is_recognized_despite_timings() {
        assert_eq!(gist("1 failed in 0.31s\n"), gist("1 failed in 12.04s"));
        assert_ne!(gist("a failed"), gist("b failed"));
    }

    #[test]
    fn diffs_are_written_for_reviewers() {
        let d = unified("a.txt", "one\ntwo\n", "one\nthree\n");
        assert!(d.starts_with("--- a.txt\n+++ a.txt\n@@ "));
        assert!(d.contains("\n-two\n+three\n"));
    }
}
