use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio::sync::watch;

use crate::domain::Message;

#[derive(Debug, Clone)]
pub struct Waiting {
    pub id: String,
    pub message: Message,
}

#[derive(Default)]
struct Slot {
    list: Vec<Waiting>,
    handed: HashSet<String>,
    called_back: Vec<String>,
}

pub struct Inbox {
    slots: Mutex<HashMap<String, Slot>>,
    bell: watch::Sender<u64>,
}

impl Default for Inbox {
    fn default() -> Self {
        Self {
            slots: Mutex::default(),
            bell: watch::Sender::new(0),
        }
    }
}

impl Inbox {
    fn slots(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ring(&self) {
        self.bell.send_modify(|n| *n = n.wrapping_add(1));
    }

    pub fn open(&self, chat: &str) {
        self.slots().insert(chat.to_string(), Slot::default());
    }

    pub fn close(&self, chat: &str) {
        self.slots().remove(chat);
    }

    pub fn listen(&self) -> watch::Receiver<u64> {
        let mut heard = self.bell.subscribe();
        heard.mark_changed();
        heard
    }

    pub fn is_open(&self, chat: &str) -> bool {
        self.slots().contains_key(chat)
    }

    pub fn add(&self, chat: &str, item: Waiting) -> bool {
        {
            let mut slots = self.slots();
            let Some(slot) = slots.get_mut(chat) else {
                return false;
            };
            if slot.handed.contains(&item.id) || slot.list.iter().any(|w| w.id == item.id) {
                return true;
            }
            slot.list.push(item);
        }
        self.ring();
        true
    }

    pub fn call_back(&self, chat: &str, id: &str) {
        {
            let mut slots = self.slots();
            let Some(slot) = slots.get_mut(chat) else {
                return;
            };
            let before = slot.list.len();
            slot.list.retain(|w| w.id != id);
            if slot.list.len() != before || !slot.handed.remove(id) {
                return;
            }
            slot.called_back.push(id.to_string());
        }
        self.ring();
    }

    pub fn waits(&self, chat: &str) -> bool {
        self.slots().get(chat).is_some_and(|s| !s.list.is_empty())
    }

    pub fn take(&self, chat: &str) -> Vec<Waiting> {
        let mut slots = self.slots();
        let Some(slot) = slots.get_mut(chat) else {
            return Vec::new();
        };
        let list = std::mem::take(&mut slot.list);
        slot.handed.extend(list.iter().map(|w| w.id.clone()));
        list
    }

    pub fn called_back(&self, chat: &str) -> Vec<String> {
        self.slots()
            .get_mut(chat)
            .map(|s| std::mem::take(&mut s.called_back))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Role;

    fn item(id: &str) -> Waiting {
        Waiting {
            id: id.into(),
            message: Message {
                id: format!("m-{id}"),
                chat_id: "c".into(),
                role: Role::User,
                parts: Vec::new(),
                model: None,
                provider_id: None,
                usage: None,
                created_at: 0,
                duration_ms: None,
            },
        }
    }

    fn ids(list: Vec<Waiting>) -> Vec<String> {
        list.into_iter().map(|w| w.id).collect()
    }

    #[test]
    fn only_a_working_chat_takes_messages_and_each_goes_out_once() {
        let inbox = Inbox::default();
        assert!(!inbox.add("c", item("a")));
        inbox.open("c");
        assert!(inbox.add("c", item("a")));
        assert!(inbox.add("c", item("b")));
        assert!(inbox.add("c", item("a")));
        assert!(inbox.waits("c"));
        assert_eq!(ids(inbox.take("c")), ["a", "b"]);
        assert!(inbox.add("c", item("a")));
        assert!(inbox.take("c").is_empty());
        inbox.close("c");
        assert!(!inbox.add("c", item("d")));
    }

    #[test]
    fn a_message_can_be_called_back_before_and_after_it_was_handed_over() {
        let inbox = Inbox::default();
        inbox.open("c");
        inbox.add("c", item("a"));
        inbox.call_back("c", "a");
        assert!(!inbox.waits("c"));
        assert!(inbox.called_back("c").is_empty());
        inbox.add("c", item("b"));
        inbox.take("c");
        inbox.call_back("c", "b");
        assert_eq!(inbox.called_back("c"), ["b"]);
        assert!(inbox.called_back("c").is_empty());
        inbox.add("c", item("b"));
        assert_eq!(ids(inbox.take("c")), ["b"]);
    }

    #[tokio::test]
    async fn nobody_misses_the_bell() {
        let inbox = Inbox::default();
        inbox.open("c");
        inbox.add("c", item("a"));
        let mut heard = inbox.listen();
        heard.changed().await.unwrap();
        inbox.add("c", item("b"));
        tokio::time::timeout(std::time::Duration::from_secs(1), heard.changed())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ids(inbox.take("c")), ["a", "b"]);
    }
}
