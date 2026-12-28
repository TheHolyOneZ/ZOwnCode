pub mod agents;
pub mod app;
pub mod attach;
pub mod carry;
pub mod changes;
pub mod chats;
pub mod checks;
pub mod commit;
pub mod desktop;
pub mod files;
pub mod helpers;
pub mod kits;
pub mod limits;
pub mod local;
pub mod mcp;
pub mod media;
pub mod memories;
pub mod ollama;
pub mod plans;
pub mod preview;
pub mod projects;
pub mod providers;
pub mod rewind;
pub mod search;
pub mod settings;
pub mod skills;
pub mod speech;
pub mod terminals;
pub mod widgets;
pub mod workflows;
pub mod worktrees;

use std::sync::Arc;

use crate::state::AppState;

pub type St<'a> = tauri::State<'a, Arc<AppState>>;
