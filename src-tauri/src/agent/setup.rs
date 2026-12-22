use std::collections::HashMap;
use std::sync::Arc;

use super::{Phase, SERVER_WAIT, chat_roots, context, helpers, project_instructions};
use crate::domain::{Chat, ChatMode, Project, ProviderKind};
use crate::error::{AppError, ErrorKind};
use crate::providers::{ToolSpec, catalog};
use crate::skills::typed;
use crate::state::AppState;
use crate::tools::{self, guard::Roots};

pub const SMALL_WINDOW: i64 = 64_000;

pub struct Setup {
    pub projects: Vec<Project>,
    pub roots: Roots,
    pub skills: Vec<(String, String)>,
    pub search: Option<tools::websearch::Source>,
    pub mcp: HashMap<String, (crate::mcp::McpServer, String)>,
    pub problems: Vec<String>,
    searches: bool,
    pictures: bool,
    servers: Vec<ToolSpec>,
    instructions: Vec<(String, String)>,
    memories: Vec<String>,
    siblings: Vec<String>,
    own_copy: Option<String>,
    window: i64,
    kind: ProviderKind,
}

impl Setup {
    pub async fn gather(state: &Arc<AppState>, chat: &Chat, main: &Phase) -> Self {
        let projects: Vec<Project> = state.db.projects_for(chat);
        let mut roots = chat_roots(&projects);
        let kit = state.db.active_tools(&chat.id, &chat.project_ids);
        let skills: Vec<(String, String)> = state
            .db
            .list_skills()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| (s.enabled || kit.skills.contains(&s.id)) && !kit.dropped.contains(&s.id))
            .map(|s| (s.name, s.description))
            .collect();
        if !skills.is_empty()
            && let Ok(dir) = dunce::canonicalize(state.data_dir.join("skills"))
        {
            roots.read.push(dir);
        }
        let paths = super::project_paths(state, chat);
        roots
            .read
            .extend(typed::Where::of(state, &chat.model.provider_id, paths).skill_folders());
        let siblings = state.sibling_chats(&chat.id, || {
            tools::chats::siblings(&state.db, chat)
                .into_iter()
                .take(8)
                .map(|c| {
                    let names: Vec<&str> = c
                        .project_ids
                        .iter()
                        .filter_map(|id| projects.iter().find(|p| &p.id == id))
                        .map(|p| p.name.as_str())
                        .collect();
                    format!("\"{}\" ({})", c.title, names.join(", "))
                })
                .collect()
        });
        let mut instructions = project_instructions(&projects);
        instructions.extend(kit.instructions.iter().cloned());

        let search = tools::websearch::Source::find(state, &main.cfg, &chat.model.model_id);
        let mut setup = Self {
            memories: tools::memory::prompt_lines(&state.db, &projects),
            own_copy: crate::worktrees::prompt_note(state, chat),
            searches: search.is_some(),
            pictures: crate::media::usual(state, crate::domain::MediaKind::Image, false).is_some(),
            search,
            window: main.context_window,
            kind: main.cfg.kind,
            mcp: HashMap::new(),
            problems: Vec::new(),
            servers: Vec::new(),
            projects,
            roots,
            skills,
            instructions,
            siblings,
        };
        setup.connect(state, &kit.mcp).await;
        setup
    }

    async fn connect(&mut self, state: &Arc<AppState>, extra: &std::collections::HashSet<String>) {
        let wanted: Vec<crate::mcp::McpServer> = state
            .db
            .get_setting::<Vec<crate::mcp::McpServer>>(crate::mcp::SETTING)
            .ok()
            .flatten()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.enabled || extra.contains(&s.id))
            .collect();
        let clients = futures_util::future::join_all(wanted.iter().map(|s| async move {
            tokio::time::timeout(SERVER_WAIT, state.mcp.client(s))
                .await
                .unwrap_or_else(|_| {
                    Err(AppError::network(format!("{} is still starting.", s.name)))
                })
        }))
        .await;
        for (server, client) in wanted.iter().zip(clients) {
            match client {
                Ok(client) => {
                    for t in client.tools().iter() {
                        let name = crate::mcp::free_name(
                            crate::mcp::tool_name(&server.name, &t.name),
                            |n| self.mcp.contains_key(n),
                        );
                        self.servers.push(ToolSpec {
                            name: name.clone(),
                            description: format!("[{}] {}", server.name, t.description),
                            schema: t.input_schema.clone(),
                        });
                        self.mcp.insert(name, (server.clone(), t.name.clone()));
                    }
                }
                Err(e) => {
                    log::warn!("MCP server {} unavailable: {}", server.name, e.message);
                    self.problems.push(if e.kind == ErrorKind::Auth {
                        format!(
                            "{} needs you to sign in again. Open Settings, then Tools.",
                            server.name
                        )
                    } else {
                        format!("The {} tools aren't available right now.", server.name)
                    });
                }
            }
        }
    }

    pub fn tools(&self) -> Vec<ToolSpec> {
        let writes = !self.roots.write.is_empty();
        let mut t = tools::specs(writes, !self.roots.read.is_empty());
        if self.searches {
            t.push(tools::websearch::spec_def());
        }
        if !self.skills.is_empty() {
            t.push(tools::skill::spec_def());
        }
        if writes {
            t.push(tools::git::spec_def());
            if self.pictures {
                t.push(crate::media::tool::spec_def());
            }
            t.extend(tools::chats::specs());
            if self.window >= 32_000 {
                t.push(helpers::spec_def());
            }
        }
        t.push(tools::index::spec_def());
        t
    }

    pub fn toolbox(&self, read_only: bool, review: bool) -> (Vec<ToolSpec>, Vec<ToolSpec>) {
        let mut tools = self.tools();
        if self.window < SMALL_WINDOW {
            tools.retain(|t| t.name != "apply_patch");
        }
        let mut deferred = Vec::new();
        if read_only {
            tools = super::read_only_tools(tools);
        } else if self.servers.len() > tools::index::DEFER_MCP_OVER && !catalog::is_plan(self.kind)
        {
            deferred = self.servers.clone();
        } else {
            tools.extend(self.servers.iter().cloned());
        }
        if !review {
            tools.push(tools::ask_spec());
        }
        (tools, deferred)
    }

    pub fn planning_tools(&self) -> Vec<ToolSpec> {
        let mut tools: Vec<_> = self
            .tools()
            .into_iter()
            .filter(|t| tools::is_read_only(&t.name))
            .collect();
        tools.push(tools::ask_spec());
        tools.push(tools::plan_spec());
        tools
    }

    pub fn sections(&self, full_tools: bool) -> Vec<(context::Section, String)> {
        context::sections(&context::PromptContext {
            projects: &self.projects,
            instructions: self.instructions.clone(),
            memories: self.memories.clone(),
            skills: self.skills.clone(),
            tools_enabled: full_tools && !self.roots.write.is_empty(),
            memory_tools: full_tools,
            sibling_chats: self.siblings.clone(),
            own_copy: self.own_copy.clone(),
        })
    }

    pub fn prompt(&self, full_tools: bool) -> String {
        self.sections(full_tools)
            .into_iter()
            .map(|(_, text)| text)
            .collect()
    }

    pub fn is_server_tool(&self, name: &str) -> bool {
        self.mcp.contains_key(name)
    }

    pub fn now(&self, chat: &Chat) -> (Vec<(context::Section, String)>, Vec<ToolSpec>, String) {
        if matches!(chat.mode, ChatMode::Plan | ChatMode::Architect) {
            return (self.sections(false), self.planning_tools(), String::new());
        }
        let ask = chat.mode == ChatMode::Ask;
        let (tools, deferred) = self.toolbox(ask, false);
        (
            self.sections(!ask),
            tools,
            context::more_tools_block(&deferred),
        )
    }
}
