use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::{Notify, oneshot};

use super::super::inbox::Waiting;
use super::*;
use crate::mcp::share::{self, Offer};

const GRACE: Duration = Duration::from_secs(8);
const RETRY: Duration = Duration::from_secs(2);
const TRIES: usize = 3;
const ANSWER: Duration = Duration::from_secs(5);
const LAST_WORDS: Duration = Duration::from_secs(4);
const LABEL: usize = 90;
const LEND: Duration = Duration::from_secs(20);

pub(super) struct Live {
    pub p: Proc,
    pub asks: mpsc::UnboundedReceiver<(Value, Value)>,
    pub bridge: Arc<cc::Bridge>,
    pub session: String,
    pub key: String,
    pub approval: ApprovalMode,
    pub chat: Chat,
    pub tasks: Vec<String>,
    pub timers: usize,
    pub alarm: bool,
    pub acks: bool,
    pub stirred: bool,
    pub early: VecDeque<Value>,
    pub unread: Vec<Waiting>,
    pub own: Option<String>,
    pub withdrawn: HashMap<String, String>,
    pub shared: Vec<Offer>,
}

struct Slot {
    want: CancellationToken,
    back: oneshot::Receiver<Live>,
    again: Arc<Notify>,
    tasks: Vec<String>,
    pid: Option<u32>,
}

static PARKED: LazyLock<Mutex<HashMap<String, Slot>>> = LazyLock::new(Mutex::default);

fn parked() -> MutexGuard<'static, HashMap<String, Slot>> {
    PARKED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn clip_label(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= LABEL {
        return line.to_string();
    }
    let cut: String = line.chars().take(LABEL).collect();
    format!("{}…", cut.trim_end())
}

pub(super) fn task_labels(v: &Value) -> Vec<String> {
    v["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let said = ["description", "command", "task_type"]
                .iter()
                .find_map(|k| t[*k].as_str().filter(|s| !s.trim().is_empty()));
            clip_label(said.unwrap_or("Background task"))
        })
        .collect()
}

pub(super) fn opens_turn(v: &Value) -> bool {
    match v["type"].as_str().unwrap_or_default() {
        "stream_event" | "assistant" => v["parent_tool_use_id"].is_null(),
        "system" => v["subtype"] == "init",
        _ => false,
    }
}

impl Live {
    pub async fn say(&mut self, v: Value) -> AppResult<()> {
        self.p.write(&v.to_string(), false).await
    }

    pub async fn control(&mut self, request: Value) -> AppResult<String> {
        let id = crate::util::new_id();
        self.say(json!({ "type": "control_request", "request_id": id, "request": request }))
            .await?;
        Ok(id)
    }

    pub async fn lend(&mut self, offers: Vec<Offer>, wait: bool) -> AppResult<()> {
        if offers == self.shared {
            return Ok(());
        }
        let hub = cc::hub().await?;
        let servers = share::entries(&hub, &offers)?;
        let id = self
            .control(json!({ "subtype": "mcp_set_servers", "servers": servers }))
            .await?;
        self.shared = offers;
        if !wait {
            return Ok(());
        }
        let end = tokio::time::Instant::now() + LEND;
        while let Ok(Some(v)) = tokio::time::timeout_at(end, self.p.events.recv()).await {
            let reply = &v["response"];
            if v["type"] == "control_response" && reply["request_id"] == id.as_str() {
                if reply["subtype"] == "error" {
                    log::warn!("Claude Code didn't take the tools: {}", reply["error"]);
                }
                return Ok(());
            }
            self.learn(&v);
            self.early.push_back(v);
        }
        Ok(())
    }

    pub fn waits(&self) -> bool {
        !self.tasks.is_empty() || self.timers > 0 || self.alarm
    }

    pub fn labels(&self) -> Vec<String> {
        let mut list = self.tasks.clone();
        if self.timers > 0 || self.alarm {
            list.push("a timer".into());
        }
        list
    }

    pub fn learn(&mut self, v: &Value) {
        if v["type"] != "system" {
            return;
        }
        match v["subtype"].as_str().unwrap_or_default() {
            "background_tasks_changed" => {
                self.tasks = task_labels(v);
                self.stirred = true;
            }
            "task_notification" if !self.tasks.is_empty() => self.stirred = true,
            _ => {}
        }
    }

    pub fn used_tool(&mut self, name: &str, input: &Value) {
        match name {
            "ScheduleWakeup" => self.alarm = input["stop"].as_bool() != Some(true),
            "CronCreate" => self.timers += 1,
            "CronDelete" => self.timers = self.timers.saturating_sub(1),
            _ => {}
        }
    }

    pub async fn hand(&mut self, w: Waiting, provider: &str) -> AppResult<()> {
        let Some(wire) = context::to_wire(std::slice::from_ref(&w.message), provider).pop() else {
            return Ok(());
        };
        let line = cc::user_line_as(&w.message.id, cc::content_blocks(&wire));
        self.p.write(&line, false).await?;
        self.unread.push(w);
        Ok(())
    }

    pub async fn withdraw(&mut self, id: &str) -> AppResult<()> {
        let Some(w) = self.unread.iter().find(|w| w.id == id) else {
            return Ok(());
        };
        let request = json!({ "subtype": "cancel_async_message", "message_uuid": w.message.id });
        let asked = self.control(request).await?;
        self.withdrawn.insert(asked, id.to_string());
        Ok(())
    }

    pub fn answered(&mut self, v: &Value) {
        let reply = &v["response"];
        let Some(id) = reply["request_id"]
            .as_str()
            .and_then(|r| self.withdrawn.remove(r))
        else {
            return;
        };
        if reply["response"]["cancelled"] == true {
            self.unread.retain(|w| w.id != id);
        }
    }

    pub fn read(&mut self, uuid: &str) -> Option<Waiting> {
        self.acks = true;
        if self.own.as_deref() == Some(uuid) {
            self.own = None;
            return None;
        }
        let at = self.unread.iter().position(|w| w.message.id == uuid)?;
        Some(self.unread.remove(at))
    }

    pub async fn hold_still(&mut self) -> bool {
        let unread: Vec<String> = self
            .unread
            .drain(..)
            .map(|w| w.message.id)
            .chain(self.own.take())
            .collect();
        for id in unread {
            let withdraw = json!({ "subtype": "cancel_async_message", "message_uuid": id });
            if self.control(withdraw).await.is_err() {
                return false;
            }
        }
        if self
            .control(json!({ "subtype": "interrupt" }))
            .await
            .is_err()
        {
            return false;
        }
        let settled = async {
            while let Some(v) = self.p.events.recv().await {
                self.learn(&v);
                if v["type"] == "result" {
                    return true;
                }
            }
            false
        };
        tokio::time::timeout(ANSWER, settled).await.unwrap_or(false)
    }
}

fn ask_to_end(pid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pid) = pid {
        unsafe {
            libc::kill(pid as i32, libc::SIGTERM);
        }
    }
    #[cfg(windows)]
    tools::shell::kill_tree(pid);
}

pub(super) async fn end(mut live: Live) {
    ask_to_end(live.p.child.id());
    let _ = tokio::time::timeout(LAST_WORDS, live.p.child.wait()).await;
}

async fn give_back(give: oneshot::Sender<Live>, live: Live) {
    if let Err(live) = give.send(live) {
        end(live).await;
    }
}

pub(super) async fn take(chat_id: &str) -> Option<Live> {
    let slot = parked().remove(chat_id)?;
    slot.want.cancel();
    slot.back.await.ok()
}

pub(super) fn park(state: &Arc<AppState>, app: &AppHandle, live: Live) {
    let chat = live.chat.id.clone();
    let (give, back) = oneshot::channel();
    let slot = Slot {
        want: CancellationToken::new(),
        back,
        again: Arc::new(Notify::new()),
        tasks: live.labels(),
        pid: live.p.child.id(),
    };
    let (want, again) = (slot.want.clone(), slot.again.clone());
    let old = parked().insert(chat, slot);
    if let Some(old) = old {
        old.want.cancel();
    }
    tauri::async_runtime::spawn(watch(state.clone(), app.clone(), live, want, again, give));
}

async fn watch(
    state: Arc<AppState>,
    app: AppHandle,
    mut live: Live,
    want: CancellationToken,
    again: Arc<Notify>,
    give: oneshot::Sender<Live>,
) {
    let chat = live.chat.id.clone();
    let mut tries = 0;
    let soon = || tokio::time::Instant::now() + GRACE;
    let mut over = (!live.waits()).then(soon);
    loop {
        if !live.early.is_empty() {
            if state.runs.busy(&chat) {
                tries = 0;
            } else if tries == TRIES {
                break;
            } else if wake(&state, &app, &live.chat) {
                tries += 1;
            }
            tokio::select! {
                biased;
                _ = want.cancelled() => return give_back(give, live).await,
                _ = again.notified() => {}
                _ = tokio::time::sleep(RETRY) => {}
            }
            continue;
        }
        let end = over.unwrap_or_else(tokio::time::Instant::now);
        tokio::select! {
            biased;
            _ = want.cancelled() => return give_back(give, live).await,
            v = live.p.events.recv() => {
                let Some(v) = v else { break };
                live.learn(&v);
                if opens_turn(&v) {
                    live.early.push_back(v);
                    over = None;
                } else {
                    over = (!live.waits()).then(soon);
                    show(&state, &app, &chat, live.labels());
                }
            }
            _ = tokio::time::sleep_until(end), if over.is_some() => break,
        }
    }
    if !want.is_cancelled() {
        parked().remove(&chat);
    }
    end(live).await;
    super::super::tell_watching(&state, &app, &chat);
}

fn show(state: &AppState, app: &AppHandle, chat: &str, tasks: Vec<String>) {
    let changed = {
        let mut all = parked();
        match all.get_mut(chat) {
            Some(slot) if slot.tasks != tasks => {
                slot.tasks = tasks;
                true
            }
            _ => false,
        }
    };
    if changed {
        super::super::tell_watching(state, app, chat);
    }
}

fn wake(state: &Arc<AppState>, app: &AppHandle, as_it_was: &Chat) -> bool {
    let Ok(now) = state.db.get_chat(&as_it_was.id) else {
        return false;
    };
    let chat = Chat {
        model: as_it_was.model.clone(),
        effort: as_it_was.effort,
        mode: as_it_was.mode,
        ..now
    };
    super::super::go_on(
        state.clone(),
        app.clone(),
        chat,
        Vec::new(),
        super::super::RunMode::Wake,
    )
}

pub fn watching(chat_id: &str) -> Vec<String> {
    parked()
        .get(chat_id)
        .map(|s| s.tasks.clone())
        .unwrap_or_default()
}

pub fn count() -> usize {
    parked().len()
}

pub fn look_again(chat_id: &str) {
    if let Some(slot) = parked().get(chat_id) {
        slot.again.notify_one();
    }
}

pub fn let_go(chat_id: &str) {
    let gone = parked().remove(chat_id);
    if let Some(slot) = gone {
        slot.want.cancel();
    }
}

pub fn shutdown() {
    for (_, slot) in parked().drain() {
        ask_to_end(slot.pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_tasks_are_named_for_the_user() {
        let v = json!({ "tasks": [
            { "task_id": "a", "description": "Run the tests\nwith more", "task_type": "local_bash" },
            { "task_id": "b", "description": " ", "command": "npm run dev" },
            { "task_id": "c" },
            { "task_id": "d", "description": "x".repeat(200) },
        ]});
        let labels = task_labels(&v);
        assert_eq!(
            labels[..3],
            ["Run the tests", "npm run dev", "Background task"]
        );
        assert_eq!(labels[3].chars().count(), LABEL + 1);
        assert!(task_labels(&json!({ "tasks": [] })).is_empty());
    }

    #[test]
    fn only_a_new_turn_wakes_a_chat() {
        assert!(opens_turn(&json!({ "type": "system", "subtype": "init" })));
        assert!(opens_turn(&json!({ "type": "stream_event", "event": {} })));
        assert!(!opens_turn(
            &json!({ "type": "stream_event", "parent_tool_use_id": "t" })
        ));
        for quiet in [
            "task_updated",
            "task_notification",
            "background_tasks_changed",
        ] {
            assert!(!opens_turn(&json!({ "type": "system", "subtype": quiet })));
        }
        assert!(!opens_turn(&json!({ "type": "rate_limit_event" })));
    }
}
