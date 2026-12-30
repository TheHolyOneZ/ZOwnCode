use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::workflows::StepKind;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProviderKind {
    Anthropic,
    Openai,
    Gemini,
    OpenaiCompat,
    Ollama,
    ClaudeCode,
    Codex,
    Acp,
    Local,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::Openai => "openai",
            Self::Gemini => "gemini",
            Self::OpenaiCompat => "openai_compat",
            Self::Ollama => "ollama",
            Self::ClaudeCode => "claude_code",
            Self::Codex => "codex",
            Self::Acp => "acp",
            Self::Local => "local",
        }
    }
    pub fn runs_itself(self) -> bool {
        matches!(self, Self::ClaudeCode | Self::Codex | Self::Acp)
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "anthropic" => Self::Anthropic,
            "openai" => Self::Openai,
            "gemini" => Self::Gemini,
            "openai_compat" => Self::OpenaiCompat,
            "ollama" => Self::Ollama,
            "claude_code" => Self::ClaudeCode,
            "codex" => Self::Codex,
            "acp" => Self::Acp,
            "local" => Self::Local,
            _ => return None,
        })
    }
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::Anthropic => "https://api.anthropic.com",
            Self::Openai => "https://api.openai.com/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Self::OpenaiCompat => "http://localhost:1234/v1",
            Self::Ollama => "http://localhost:11434",
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::Acp => "",
            Self::Local => "http://127.0.0.1",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Effort {
    Off,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "off" => Self::Off,
            "low" => Self::Low,
            "high" => Self::High,
            "xhigh" => Self::Xhigh,
            "max" => Self::Max,
            _ => Self::Medium,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ApprovalMode {
    Ask,
    AutoEdit,
    FullAuto,
}

impl ApprovalMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::AutoEdit => "auto_edit",
            Self::FullAuto => "full_auto",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "ask" => Self::Ask,
            "full_auto" => Self::FullAuto,
            _ => Self::AutoEdit,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RunStatus {
    Idle,
    Running,
    Waiting,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub hue: i64,
    pub instructions: String,
    #[ts(optional)]
    pub icon: Option<String>,
    #[ts(optional, type = "number")]
    pub cover_at: Option<i64>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    #[ts(type = "number")]
    pub last_opened: i64,
    #[serde(default)]
    #[ts(type = "number")]
    pub away_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModelRef {
    pub provider_id: String,
    pub model_id: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ChatMode {
    #[default]
    Agent,
    Plan,
    Ask,
    Architect,
    Native,
}

impl ChatMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Plan => "plan",
            Self::Ask => "ask",
            Self::Architect => "architect",
            Self::Native => "native",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "plan" => Self::Plan,
            "ask" => Self::Ask,
            "architect" => Self::Architect,
            "native" => Self::Native,
            _ => Self::Agent,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArchitectConfig {
    pub planner: ModelRef,
    pub planner_effort: Effort,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub project_ids: Vec<String>,
    pub model: ModelRef,
    pub effort: Effort,
    pub approval_mode: ApprovalMode,
    #[serde(default)]
    pub mode: ChatMode,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub architect_config: Option<ArchitectConfig>,
    pub pinned: bool,
    #[serde(default)]
    pub media: bool,
    pub updated_at: i64,
    pub status: RunStatus,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_upto: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModelCaps {
    pub tools: bool,
    pub thinking: bool,
    pub vision: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModelPrice {
    pub input: f64,
    pub output: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cache_read: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cache_write: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct ModelOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub context_window: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max_output: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tools: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vision: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModelInfo {
    pub provider_id: String,
    pub provider_kind: ProviderKind,
    pub model_id: String,
    pub label: String,
    pub context_window: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max_output: Option<i64>,
    pub caps: ModelCaps,
    pub efforts: Vec<Effort>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub price: Option<ModelPrice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom: Option<ModelOverride>,
    pub favorite: bool,
    #[serde(default)]
    pub older: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max_context: Option<i64>,
}

impl ModelInfo {
    pub fn has_own_window(&self) -> bool {
        self.custom
            .as_ref()
            .is_some_and(|c| c.context_window.is_some())
    }

    pub fn with_override(mut self, custom: Option<ModelOverride>) -> Self {
        if let Some(c) = &custom {
            self.context_window = c
                .context_window
                .map(|n| n.min(self.max_context.unwrap_or(n)))
                .unwrap_or(self.context_window);
            self.max_output = c.max_output.or(self.max_output);
            self.caps.tools = c.tools.unwrap_or(self.caps.tools);
            self.caps.vision = c.vision.unwrap_or(self.caps.vision);
        }
        self.custom = custom;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderInfo {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: String,
    pub has_key: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ToolStatus {
    Streaming,
    PendingApproval,
    Running,
    Done,
    Error,
    Denied,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_no: Option<u32>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_no: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DiffKind {
    Add,
    Del,
    Ctx,
    Hunk,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ToolMeta {
    Diff {
        path: String,
        added: u32,
        removed: u32,
        lines: Vec<DiffLine>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        created: Option<bool>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outside: Option<bool>,
    },
    Matches {
        count: u32,
        files: u32,
    },
    Read {
        path: String,
        lines: u32,
    },
    Command {
        command: String,
        cwd: String,
        exit_code: Option<i32>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        changed: Option<u32>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal: Option<String>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        files: Option<Vec<FileDiff>>,
    },
    Patch {
        files: Vec<FileDiff>,
    },
    Listing {
        path: String,
        entries: u32,
    },
    Fetch {
        url: String,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<u16>,
    },
    Search {
        query: String,
        engine: String,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        site: Option<String>,
        results: Vec<SearchResult>,
    },
    Helpers {
        helpers: Vec<Helper>,
    },
    Mcp {
        server: String,
        tool: String,
    },
    Picture {
        path: String,
        model: String,
        cloud: bool,
        shape: MediaShape,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    Step {
        title: String,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        details: Option<String>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        always: Option<String>,
    },
    Plan {
        status: PlanStatus,
    },
    Question {
        question: String,
        options: Vec<QuestionOption>,
        multiple: bool,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer: Option<String>,
    },
    Questions {
        list: Vec<AskedQuestion>,
    },
    Memory {
        id: String,
        content: String,
        scope: MemoryScope,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_id: Option<String>,
        action: MemoryAction,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AskedQuestion {
    pub question: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    pub options: Vec<QuestionOption>,
    pub multiple: bool,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FileChange {
    Created,
    Modified,
    Deleted,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileDiff {
    pub path: String,
    pub change: FileChange,
    pub added: u32,
    pub removed: u32,
    pub lines: Vec<DiffLine>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HelperStatus {
    Waiting,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Helper {
    pub title: String,
    pub status: HelperStatus,
    pub model: ModelRef,
    pub steps: Vec<String>,
    pub step_count: u32,
    pub usage: Usage,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QuestionOption {
    pub label: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PlanStatus {
    Proposed,
    Approved,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MemoryAction {
    Saved,
    Updated,
    Deleted,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    #[ts(type = "Record<string, unknown>")]
    pub input: Value,
    pub status: ToolStatus,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<ToolMeta>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checks: Option<CodeCheck>,
    #[ts(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opaque: Option<Value>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CodeCheck {
    pub checker: String,
    pub problems: Vec<crate::lsp::Problem>,
    pub total: u32,
    pub older: u32,
    pub offer: bool,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TodoItem {
    pub text: String,
    pub status: TodoStatus,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TodoStatus {
    Pending,
    InProgress,
    Done,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MemoryScope {
    User,
    Project,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MemoryStatus {
    Active,
    Suggested,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Memory {
    pub id: String,
    pub scope: MemoryScope,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub content: String,
    pub pinned: bool,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_chat_id: Option<String>,
    pub status: MemoryStatus,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SkillSourceKind {
    Folder,
    Zip,
    Github,
    Claude,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Kit {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub mcp: Vec<String>,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChatTools {
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub drop: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub dir: String,
    pub source: SkillSourceKind,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    pub enabled: bool,
    pub has_scripts: bool,
    pub installed_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
#[allow(clippy::large_enum_variant)]
pub enum Part {
    Text {
        text: String,
    },
    Thinking {
        text: String,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        streaming: Option<bool>,
        #[ts(skip)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opaque: Option<Value>,
    },
    Tool {
        call: ToolCall,
    },
    Todo {
        items: Vec<TodoItem>,
    },
    Memory {
        id: String,
        content: String,
        scope: MemoryScope,
    },
    Image {
        media_type: String,
        #[ts(as = "Option<String>", optional)]
        #[serde(default, skip_serializing_if = "String::is_empty")]
        data: String,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cut: Option<bool>,
    },
    File {
        path: String,
        #[ts(skip)]
        #[serde(default)]
        content: String,
    },
    Step {
        index: u32,
        total: u32,
        kind: StepKind,
        title: String,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        round: Option<u32>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rounds: Option<u32>,
        text: String,
    },
    Create {
        request: MediaRequest,
        #[serde(default)]
        base: MediaBase,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        literal: Option<String>,
    },
    Media {
        kind: MediaKind,
        file: String,
        shape: MediaShape,
        prompt: String,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        #[serde(default)]
        how: MediaHow,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        helper: Option<String>,
        #[ts(optional)]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remote: Option<String>,
    },
    Switch {
        from: String,
        to: String,
        why: SwitchWhy,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SwitchWhy {
    Limit,
    Reserve,
    Down,
    Picked,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MediaKind {
    Image,
    Video,
}

impl MediaKind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
        }
    }

    pub fn a_word(self) -> &'static str {
        match self {
            Self::Image => "an image",
            Self::Video => "a video",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MediaShape {
    #[default]
    Square,
    Wide,
    Tall,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MediaBase {
    #[default]
    Latest,
    Fresh,
    File(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MediaHow {
    #[default]
    New,
    Changed,
    Again,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaRequest {
    pub kind: MediaKind,
    pub provider_id: String,
    pub model_id: String,
    pub shape: MediaShape,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logged: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UsageWindow {
    pub label: String,
    pub used: f64,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlanUsage {
    pub status: String,
    #[serde(default)]
    pub windows: Vec<UsageWindow>,
    #[serde(default)]
    pub checked_at: i64,
}

impl PlanUsage {
    pub fn from_windows(windows: Vec<UsageWindow>) -> Self {
        let peak = windows.iter().map(|w| w.used).fold(0.0, f64::max);
        Self {
            status: if peak >= 1.0 {
                "rejected"
            } else if peak >= 0.8 {
                "allowed_warning"
            } else {
                "allowed"
            }
            .into(),
            windows,
            checked_at: crate::util::now_ms(),
        }
    }

    pub fn absorb(&mut self, newer: PlanUsage) {
        for w in newer.windows {
            match self.windows.iter_mut().find(|x| x.label == w.label) {
                Some(slot) => *slot = w,
                None => self.windows.push(w),
            }
        }
        self.status = newer.status;
        self.checked_at = newer.checked_at;
    }

    pub fn expire(&mut self, now_secs: i64) {
        for w in &mut self.windows {
            if w.resets_at.is_some_and(|t| t <= now_secs) {
                w.used = 0.0;
                w.resets_at = None;
                w.resets = None;
            }
        }
        if self.windows.iter().all(|w| w.used < 1.0) && self.status == "rejected" {
            self.status = "allowed".into();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub role: Role,
    pub parts: Vec<Part>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
    pub created_at: i64,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
}
