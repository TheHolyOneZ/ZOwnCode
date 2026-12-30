use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, LocalResult, NaiveDateTime, TimeDelta, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;
use ts_rs::TS;

use crate::agent::{self, UserInput, failover};
use crate::commands::chats::{NewChat, make_chat};
use crate::desktop::{Desktop, notify, phone};
use crate::domain::{ApprovalMode, Chat, ChatMode, Effort, ModelRef, RunStatus};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::state::AppState;
use crate::util::{new_id, now_ms};

pub const CHANGED: &str = "planned://changed";

const LOOK_EVERY: Duration = Duration::from_secs(20);
const SETTLE_IN: Duration = Duration::from_secs(6);
const ON_TIME: i64 = 5 * 60_000;
const SHORTEST: u32 = 15;
const LONGEST: u32 = 60 * 24 * 30;
const KEPT: usize = 12;
const AWAKE_FOR: i64 = 14 * 3_600_000;
const NAME: usize = 60;

const LIMIT: &str = "Reached the limit. It goes on by itself once that resets.";
const CLOSED: &str = "ZOwnCode was closed while this was running.";

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum When {
    Once { at: i64 },
    Weekly { minute: u32, days: Vec<u32> },
    Every { minutes: u32 },
    Reset {},
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PlannedState {
    Running,
    Paused,
    Done,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlannedRun {
    pub at: i64,
    pub state: PlannedState,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlannedTask {
    pub id: String,
    pub name: String,
    pub text: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub model: ModelRef,
    pub effort: Effort,
    pub approval_mode: ApprovalMode,
    pub mode: ChatMode,
    #[serde(default)]
    pub own_copy: bool,
    #[serde(default)]
    pub same_chat: bool,
    #[serde(default)]
    pub catch_up: bool,
    #[serde(default)]
    pub awake: bool,
    pub on: bool,
    pub when: When,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_at: Option<i64>,
    #[serde(default)]
    pub runs: Vec<PlannedRun>,
}

impl PlannedTask {
    fn note(&mut self, state: PlannedState, chat_id: Option<String>, note: Option<String>) {
        self.runs.insert(
            0,
            PlannedRun {
                at: now_ms(),
                state,
                chat_id,
                note,
            },
        );
        self.runs.truncate(KEPT);
    }

    fn running(&self) -> bool {
        self.runs.iter().any(|r| r.state == PlannedState::Running)
    }

    fn last_chat(&self) -> Option<&str> {
        self.runs.iter().find_map(|r| r.chat_id.as_deref())
    }
}

static GATE: Mutex<()> = Mutex::new(());
static BELL: LazyLock<Notify> = LazyLock::new(Notify::new);

fn gate() -> MutexGuard<'static, ()> {
    GATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn real<Z: TimeZone>(zone: &Z, naive: NaiveDateTime) -> Option<DateTime<Z>> {
    (0..=3).find_map(|h| {
        match zone.from_local_datetime(&naive.checked_add_signed(TimeDelta::hours(h))?) {
            LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => Some(t),
            LocalResult::None => None,
        }
    })
}

fn next_time<Z: TimeZone>(when: &When, after: &DateTime<Z>) -> Option<i64> {
    match when {
        When::Once { at } => Some(*at).filter(|at| *at > after.timestamp_millis()),
        When::Every { minutes } => Some(after.timestamp_millis() + i64::from(*minutes) * 60_000),
        When::Weekly { minute, days } => {
            let today = after.date_naive();
            (0..=8).find_map(|n| {
                let day = today.checked_add_days(Days::new(n))?;
                if !days.contains(&day.weekday().num_days_from_monday()) {
                    return None;
                }
                let naive = day.and_hms_opt(minute / 60, minute % 60, 0)?;
                real(&after.timezone(), naive)
                    .filter(|t| t > after)
                    .map(|t| t.timestamp_millis())
            })
        }
        When::Reset {} => None,
    }
}

fn plan_next(state: &AppState, task: &PlannedTask) -> Option<i64> {
    match &task.when {
        When::Reset {} => failover::next_reset(state, &task.model, now_ms()),
        when => next_time(when, &Local::now()),
    }
}

fn first_words(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    if line.chars().count() <= NAME {
        return line.to_string();
    }
    let cut: String = line.chars().take(NAME).collect();
    let whole = cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a);
    format!("{}…", whole.trim_end_matches([',', '.', ':', ';']))
}

fn checked(mut task: PlannedTask) -> AppResult<PlannedTask> {
    task.text = task.text.trim().to_string();
    if task.text.is_empty() {
        return Err(AppError::invalid("Write what the agent should do."));
    }
    task.name = task.name.trim().to_string();
    if task.name.is_empty() {
        task.name = first_words(&task.text);
    }
    match &mut task.when {
        When::Weekly { minute, days } => {
            days.retain(|d| *d < 7);
            days.sort_unstable();
            days.dedup();
            if days.is_empty() {
                return Err(AppError::invalid("Choose at least one day."));
            }
            *minute = (*minute).min(24 * 60 - 1);
        }
        When::Every { minutes } => *minutes = (*minutes).clamp(SHORTEST, LONGEST),
        When::Once { .. } | When::Reset {} => {}
    }
    if task.project_id.is_none() {
        task.own_copy = false;
    }
    Ok(task)
}

pub fn save(state: &AppState, app: &AppHandle, task: PlannedTask) -> AppResult<PlannedTask> {
    let mut task = checked(task)?;
    let held = gate();
    let known = state
        .db
        .list_planned()?
        .into_iter()
        .find(|t| t.id == task.id);
    if task.id.is_empty() {
        task.id = new_id();
    }
    task.runs = known.as_ref().map(|k| k.runs.clone()).unwrap_or_default();
    task.next_at = match &known {
        _ if !task.on => None,
        Some(k) if k.on && k.when == task.when && k.model == task.model && k.next_at.is_some() => {
            k.next_at
        }
        _ => plan_next(state, &task),
    };
    if task.on && task.next_at.is_none() {
        return Err(AppError::invalid(match task.when {
            When::Reset {} => {
                "This account has no limit running right now, so there's nothing to wait for. Start it now or choose a time."
            }
            _ => "That time is already over. Choose a later one.",
        }));
    }
    state.db.put_planned(&task)?;
    drop(held);
    told(state, app);
    Ok(task)
}

pub fn remove(state: &AppState, app: &AppHandle, id: &str) -> AppResult<()> {
    {
        let _held = gate();
        state.db.delete_planned(id)?;
    }
    told(state, app);
    Ok(())
}

fn edit(state: &AppState, id: &str, change: impl FnOnce(&mut PlannedTask)) -> AppResult<()> {
    let _held = gate();
    let Some(mut task) = state.db.list_planned()?.into_iter().find(|t| t.id == id) else {
        return Ok(());
    };
    change(&mut task);
    state.db.put_planned(&task)
}

fn told(state: &AppState, app: &AppHandle) {
    let list = state.db.list_planned().unwrap_or_default();
    if let Some(desktop) = app.try_state::<Desktop>() {
        let soon = now_ms() + AWAKE_FOR;
        desktop
            .planned
            .store(list.iter().filter(|t| t.on).count(), Ordering::Relaxed);
        desktop.planned_awake.store(
            list.iter()
                .any(|t| t.on && t.awake && t.next_at.is_some_and(|at| at < soon)),
            Ordering::Relaxed,
        );
        desktop.awake.poke();
    }
    let _ = app.emit(CHANGED, &list);
    BELL.notify_one();
}

fn chat_for(state: &AppState, task: &PlannedTask) -> Option<Chat> {
    if !task.same_chat {
        return None;
    }
    let id = task.last_chat()?;
    let mut chat = state
        .db
        .list_chats()
        .ok()?
        .into_iter()
        .find(|c| c.id == id)?;
    chat.model = task.model.clone();
    chat.effort = task.effort;
    chat.approval_mode = task.approval_mode;
    chat.mode = task.mode;
    Some(chat)
}

async fn begin(state: &Arc<AppState>, app: &AppHandle, task: &PlannedTask) -> AppResult<String> {
    if let Some(id) = &task.project_id {
        let there = state.db.list_projects()?.into_iter().find(|p| p.id == *id);
        match there {
            None => {
                return Err(AppError::not_found(
                    "Its project isn't in ZOwnCode anymore.",
                ));
            }
            Some(p) if !std::path::Path::new(&p.path).is_dir() => {
                return Err(AppError::not_found(format!(
                    "The folder of {} isn't there: {}",
                    p.name, p.path
                )));
            }
            Some(_) => {}
        }
    }
    let chat = match chat_for(state, task) {
        Some(chat) => {
            state.db.update_chat(&chat)?;
            chat
        }
        None => {
            let input = NewChat {
                model: task.model.clone(),
                effort: task.effort,
                approval_mode: task.approval_mode,
                mode: task.mode,
                architect_config: None,
                project_ids: task.project_id.iter().cloned().collect(),
                own_copy: task.own_copy.then(|| task.name.clone()),
                media: None,
            };
            let mut chat = make_chat(state, input).await?;
            chat.title = task.name.clone();
            state.db.update_chat(&chat)?;
            chat
        }
    };
    emit(app, AgentEvent::ChatUpdated { chat: chat.clone() });
    edit(state, &task.id, |t| {
        t.note(PlannedState::Running, Some(chat.id.clone()), None);
    })?;
    let input = UserInput {
        text: task.text.clone(),
        images: Vec::new(),
        files: None,
        create: None,
        base: None,
        literal: None,
    };
    if let Err(e) = agent::send_message(
        state.clone(),
        app.clone(),
        &chat.id,
        input,
        agent::RunMode::Normal,
    ) {
        let note = e.message.clone();
        edit(state, &task.id, |t| {
            if let Some(r) = t.runs.first_mut() {
                r.state = PlannedState::Failed;
                r.note = Some(note);
            }
        })?;
        return Err(e);
    }
    Ok(chat.id)
}

pub async fn run_now(state: &Arc<AppState>, app: &AppHandle, id: &str) -> AppResult<String> {
    let task = state
        .db
        .list_planned()?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| AppError::not_found("This planned task doesn't exist anymore."))?;
    if task.running() {
        return Err(AppError::invalid("It's still working on this."));
    }
    let done = begin(state, app, &task).await;
    told(state, app);
    done
}

fn ended(run: &mut PlannedRun, error: Option<&str>, later: bool) {
    if later {
        run.state = PlannedState::Paused;
        run.note = Some(LIMIT.into());
        return;
    }
    run.state = if error.is_some() {
        PlannedState::Failed
    } else {
        PlannedState::Done
    };
    run.note = error.map(|e| e.lines().next().unwrap_or_default().to_string());
}

pub fn finished(
    state: &AppState,
    app: &AppHandle,
    chat_id: &str,
    error: Option<&str>,
    later: bool,
) {
    let open = |r: &PlannedRun| {
        r.chat_id.as_deref() == Some(chat_id)
            && !matches!(r.state, PlannedState::Done | PlannedState::Skipped)
    };
    let list = state.db.list_planned().unwrap_or_default();
    let Some(task) = list.iter().find(|t| t.runs.iter().any(open)) else {
        return;
    };
    let changed = edit(state, &task.id, |t| {
        if let Some(r) = t.runs.iter_mut().find(|r| open(r)) {
            ended(r, error, later);
        }
    });
    if let Err(e) = changed {
        log::warn!("could not note how a planned task ended: {}", e.message);
    }
    told(state, app);
}

pub fn is_planned(state: &AppState, chat_id: &str) -> Option<String> {
    state
        .db
        .list_planned()
        .ok()?
        .into_iter()
        .find(|t| t.runs.iter().any(|r| r.chat_id.as_deref() == Some(chat_id)))
        .map(|t| t.name)
}

pub fn prompt_note(state: &AppState, chat: &Chat) -> Option<String> {
    let name = is_planned(state, &chat.id)?;
    Some(format!(
        "This chat was started by the user's planned task \"{name}\", so they are probably not at the computer. Work \
         on your own as far as you can. If something is unclear, take the careful option and say so instead of asking. \
         End with a short summary of what you did, what you found and what still needs the user."
    ))
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Start,
    Later(i64),
    Skip(&'static str),
}

fn step(
    task: &PlannedTask,
    now: i64,
    was_away: bool,
    folder_busy: bool,
    free_at: Option<i64>,
) -> Step {
    let Some(at) = task.next_at.filter(|_| task.on) else {
        return Step::Wait;
    };
    if at > now {
        return Step::Wait;
    }
    if task.running() {
        return Step::Skip("The last one was still working.");
    }
    let paused = task
        .runs
        .first()
        .is_some_and(|r| r.state == PlannedState::Paused);
    if paused && free_at.is_some() {
        return Step::Skip("The last one still waits for the limit.");
    }
    if let Some(at) = free_at.filter(|_| task.when == When::Reset {}) {
        return Step::Later(at);
    }
    if was_away && now - at > ON_TIME && !task.catch_up {
        return Step::Skip("ZOwnCode wasn't running at that time.");
    }
    if folder_busy {
        return Step::Wait;
    }
    Step::Start
}

fn move_on(state: &AppState, task: &mut PlannedTask) {
    match task.when {
        When::Once { .. } | When::Reset {} => {
            task.on = false;
            task.next_at = None;
        }
        _ => task.next_at = plan_next(state, task),
    }
}

async fn look(state: &Arc<AppState>, app: &AppHandle, was_away: bool) {
    let ids: Vec<String> = state
        .db
        .list_planned()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t.on && t.next_at.is_some_and(|at| at <= now_ms()))
        .map(|t| t.id)
        .collect();
    let mut any = false;
    for id in ids {
        let list = state.db.list_planned().unwrap_or_default();
        let Some(task) = list.iter().find(|t| t.id == id) else {
            continue;
        };
        let folder_busy = !task.own_copy
            && list.iter().any(|o| {
                o.id != id && !o.own_copy && o.running() && o.project_id == task.project_id
            })
            && task.project_id.is_some();
        let now = now_ms();
        let free = failover::full_until(state, &task.model, now);
        match step(task, now, was_away, folder_busy, free) {
            Step::Wait => continue,
            Step::Later(at) => {
                let _ = edit(state, &id, |t| t.next_at = Some(at));
            }
            Step::Skip(why) => {
                let _ = edit(state, &id, |t| {
                    t.note(PlannedState::Skipped, None, Some(why.into()));
                    move_on(state, t);
                });
            }
            Step::Start => {
                let _ = edit(state, &id, |t| move_on(state, t));
                log::info!("starting the planned task {id}");
                if let Err(e) = begin(state, app, task).await {
                    log::warn!("a planned task could not start: {}", e.message);
                    let why = e.message.clone();
                    let _ = edit(state, &id, |t| {
                        if t.runs
                            .first()
                            .is_none_or(|r| r.state != PlannedState::Failed || r.at < now)
                        {
                            t.note(PlannedState::Failed, None, Some(why));
                        }
                    });
                    let title = format!("{} couldn't start", task.name);
                    notify::say(app, &title, &e.message);
                    phone::say(app, &title, &e.message);
                }
            }
        }
        any = true;
    }
    if any {
        told(state, app);
    }
}

fn tidy_up(state: &AppState) {
    for t in state.db.list_planned().unwrap_or_default() {
        if !t.running() {
            continue;
        }
        let _ = edit(state, &t.id, |t| {
            for r in &mut t.runs {
                let alive = r
                    .chat_id
                    .as_deref()
                    .is_some_and(|c| state.runs.status(c) != RunStatus::Idle);
                if r.state == PlannedState::Running && !alive {
                    r.state = PlannedState::Failed;
                    r.note = Some(CLOSED.into());
                }
            }
        });
    }
}

pub fn start(state: Arc<AppState>, app: AppHandle) {
    tidy_up(&state);
    told(&state, &app);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE_IN).await;
        let mut last = 0;
        loop {
            let now = now_ms();
            look(&state, &app, now - last > ON_TIME).await;
            last = now;
            let _ = tokio::time::timeout(LOOK_EVERY, BELL.notified()).await;
        }
    });
}
