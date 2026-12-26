use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use tokio_util::sync::CancellationToken;

use crate::domain::RunStatus;

pub struct RunHandle {
    pub run_id: String,
    pub cancel: CancellationToken,
    pub status: RunStatus,
}

#[derive(Default)]
pub struct RunRegistry {
    runs: Mutex<HashMap<String, RunHandle>>,
    behind: Mutex<HashSet<String>>,
}

impl RunRegistry {
    pub fn start(&self, chat_id: &str, run_id: &str) -> Option<CancellationToken> {
        let mut runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        if runs.contains_key(chat_id) {
            return None;
        }
        let token = CancellationToken::new();
        runs.insert(
            chat_id.to_string(),
            RunHandle {
                run_id: run_id.to_string(),
                cancel: token.clone(),
                status: RunStatus::Running,
            },
        );
        Some(token)
    }

    pub fn set_status(&self, chat_id: &str, status: RunStatus) {
        if let Some(r) = self
            .runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_mut(chat_id)
        {
            r.status = status;
        }
    }

    pub fn status(&self, chat_id: &str) -> RunStatus {
        self.runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(chat_id)
            .map(|r| r.status)
            .unwrap_or(RunStatus::Idle)
    }

    pub fn catch_up(&self, chat_id: &str) {
        if self.busy(chat_id) {
            self.behind
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(chat_id.to_string());
        }
    }

    pub fn is_behind(&self, chat_id: &str) -> bool {
        self.behind
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(chat_id)
    }

    pub fn active(&self) -> Vec<(String, RunStatus)> {
        self.runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(|(id, r)| (id.clone(), r.status))
            .collect()
    }

    pub fn busy(&self, chat_id: &str) -> bool {
        self.runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(chat_id)
    }

    pub fn cancel(&self, chat_id: &str) -> bool {
        match self
            .runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(chat_id)
        {
            Some(r) => {
                r.cancel.cancel();
                true
            }
            None => false,
        }
    }

    pub fn finish(&self, chat_id: &str, run_id: &str) {
        let mut runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        if runs.get(chat_id).is_some_and(|r| r.run_id == run_id) {
            runs.remove(chat_id);
        }
    }
}
