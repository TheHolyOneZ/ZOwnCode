use std::collections::HashMap;
use std::sync::Mutex;

use serde::Deserialize;
use tokio::sync::oneshot;
use ts_rs::TS;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum Decision {
    Approve,
    AlwaysAllow,
    Deny {
        #[ts(optional)]
        note: Option<String>,
    },
    Answer {
        text: String,
    },
    Answers {
        list: Vec<String>,
    },
}

#[derive(Default)]
pub struct Approvals {
    pending: Mutex<HashMap<String, oneshot::Sender<Decision>>>,
}

impl Approvals {
    pub fn wait(&self, call_id: &str) -> oneshot::Receiver<Decision> {
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(call_id.to_string(), tx);
        rx
    }

    pub fn resolve(&self, call_id: &str, decision: Decision) -> bool {
        match self
            .pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(call_id)
        {
            Some(tx) => tx.send(decision).is_ok(),
            None => false,
        }
    }

    pub fn waiting(&self, call_id: &str) -> bool {
        self.pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(call_id)
            .is_some_and(|tx| !tx.is_closed())
    }

    pub fn forget(&self, call_id: &str) {
        self.pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(call_id);
    }
}
