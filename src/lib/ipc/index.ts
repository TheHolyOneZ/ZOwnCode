import { type Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AgentEvent,
  AgentInfo,
  AgentListing,
  AgentPatch,
  AppInfo,
  ApprovalMode,
  ApprovalRule,
  Attached,
  Attachment,
  Backend,
  Bootstrap,
  ChangedFile,
  ChangeHits,
  Chat,
  ChatTools,
  CheckSettings,
  Clash,
  CliChat,
  CommitDone,
  CommitRepo,
  ContextReport,
  Creation,
  Decision,
  DesktopSettings,
  DesktopState,
  DiffLine,
  Effort,
  FilePlace,
  FileSave,
  Folder,
  FolderLook,
  FoundLogin,
  GoOn,
  GoTo,
  Job,
  Kit,
  LimitRules,
  LocalOverview,
  LocalPlaces,
  McpAccess,
  McpSeen,
  McpServer,
  McpTool,
  MediaAbout,
  MediaHelper,
  MediaOverview,
  Memory,
  MemoryInput,
  Message,
  ModelInfo,
  ModelOverride,
  ModelPrice,
  ModelRef,
  Moved,
  NewAgent,
  NewChat,
  NewPull,
  NewWindow,
  OllamaStatus,
  OpenFile,
  OwnCommand,
  OwnCopy,
  PhoneChange,
  PhoneState,
  Place,
  PlaceResult,
  PlanAccount,
  PlanKind,
  PlannedTask,
  PlanUsage,
  Playable,
  Preview,
  Project,
  ProjectOverview,
  ProviderInfo,
  ProviderInput,
  ProviderSpend,
  PullOpened,
  PullProgress,
  PullRequest,
  PullText,
  RewindPreview,
  RunningPage,
  SafeBoxSettings,
  SafeBoxState,
  SavedFile,
  SearchEngine,
  SearchHit,
  SearchResult,
  SearchSettings,
  SearchState,
  ShareRepo,
  Skill,
  SkillCandidate,
  SkillDetail,
  SkillSource,
  SpeechEvent,
  SpeechStatus,
  StoreDetail,
  StoreModel,
  StoreSort,
  SymbolFound,
  TerminalEvent,
  TerminalInfo,
  TextSearch,
  ToolCall,
  UsageReport,
  UserInput,
  Visited,
  WidgetOutput,
  Workflow,
  WorkflowRun,
  WorkNote,
} from "@/lib/types";
import type { AppError } from "./gen/AppError";

export function errorMessage(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) return String((e as AppError).message);
  return String(e);
}

export const ipc = {
  appInfo: () => invoke<AppInfo>("app_info"),
  pickAttachments: () => invoke<Attachment[]>("pick_attachments"),
  readDropped: (paths: string[]) => invoke<Attachment[]>("read_dropped", { paths }),
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  setDefaultModel: (model: ModelRef) => invoke<void>("set_default_model", { model }),

  saveProvider: (input: ProviderInput) => invoke<ProviderInfo>("save_provider", { input }),
  deleteProvider: (id: string) => invoke<void>("delete_provider", { id }),
  refreshModels: (providerId: string) => invoke<ModelInfo[]>("refresh_models", { providerId }),
  listModels: () => invoke<ModelInfo[]>("list_models"),
  setModelFavorite: (providerId: string, modelId: string, favorite: boolean) =>
    invoke<void>("set_model_favorite", { providerId, modelId, favorite }),
  setModelOverride: (providerId: string, modelId: string, custom: ModelOverride | null) =>
    invoke<ModelInfo[]>("set_model_override", { providerId, modelId, custom }),

  agentCatalog: (refresh: boolean) => invoke<AgentListing[]>("agent_catalog", { refresh }),
  listAgents: () => invoke<AgentInfo[]>("list_agents"),
  addAgent: (input: NewAgent) => invoke<AgentInfo>("add_agent", { input }),
  saveAgent: (providerId: string, patch: AgentPatch) =>
    invoke<AgentInfo>("save_agent", { providerId, patch }),
  checkAgent: (providerId: string) => invoke<AgentInfo>("check_agent", { providerId }),
  updateAgent: (providerId: string) => invoke<AgentInfo>("update_agent", { providerId }),
  agentSignIn: (providerId: string, methodId: string) =>
    invoke<AgentInfo>("agent_sign_in", { providerId, methodId }),
  agentCancelSignIn: () => invoke<void>("agent_cancel_sign_in"),
  agentSignOut: (providerId: string) => invoke<AgentInfo>("agent_sign_out", { providerId }),
  agentChoices: (providerId: string, chatId?: string) =>
    invoke<Record<string, string>>("agent_choices", { providerId, chatId }),
  chooseAgentOption: (providerId: string, optionId: string, value: string, chatId?: string) =>
    invoke<Record<string, string>>("choose_agent_option", {
      providerId,
      chatId,
      optionId,
      value,
    }),

  planAccounts: () => invoke<PlanAccount[]>("plan_accounts"),
  planAccount: (id: string) => invoke<PlanAccount>("plan_account", { id }),
  planUsage: (id: string) => invoke<PlanUsage | null>("plan_usage", { id }),
  planConnect: (id: string) => invoke<PlanAccount>("plan_connect", { id }),
  planUpdateTool: () => invoke<PlanAccount[]>("plan_update_tool"),
  planAdd: (kind: PlanKind) => invoke<PlanAccount>("plan_add", { kind }),
  planFound: () => invoke<FoundLogin[]>("plan_found"),
  planAdopt: (kind: PlanKind, path: string, name?: string) =>
    invoke<PlanAccount>("plan_adopt", { kind, path, name }),
  planLogin: (id: string) => invoke<PlanAccount>("plan_login", { id }),
  planCancelLogin: () => invoke<void>("plan_cancel_login"),
  planRemove: (id: string) => invoke<void>("plan_remove", { id }),
  planRename: (id: string, name: string) => invoke<void>("plan_rename", { id, name }),
  planPin: (id: string) => invoke<PlanAccount>("plan_pin", { id }),
  planRebind: (id: string) => invoke<PlanAccount>("plan_rebind", { id }),
  providerSpend: () => invoke<ProviderSpend[]>("provider_spend"),
  usageReport: (since: number) => invoke<UsageReport>("usage_report", { since }),
  listPrices: () => invoke<Record<string, ModelPrice>>("list_prices"),
  mcpOverview: (look: boolean) => invoke<McpSeen[]>("mcp_overview", { look }),
  runWidget: (command: string, folder?: string) =>
    invoke<WidgetOutput>("run_widget", { command, folder }),

  openWindow: (w: NewWindow) => invoke<string>("open_window", { window: w }),
  focusWindow: (label: string) => invoke<boolean>("focus_window", { label }),
  closeWindow: () => invoke<void>("close_window"),
  setWindowTitle: (title: string) => invoke<void>("set_window_title", { title }),
  addProject: (path: string) => invoke<Project>("add_project", { path }),
  addProjects: (paths: string[]) => invoke<Project[]>("add_projects", { paths }),
  touchProject: (id: string) => invoke<Project>("touch_project", { id }),
  lookForProjects: (path: string) => invoke<FolderLook>("look_for_projects", { path }),
  updateProject: (project: Project) => invoke<Project>("update_project", { project }),
  removeProjects: (ids: string[]) => invoke<string[]>("remove_projects", { ids }),
  setProjectCover: (id: string, data: string | null) =>
    invoke<Project>("set_project_cover", { id, data }),
  getProjectCover: (id: string) => invoke<string | null>("get_project_cover", { id }),
  pickImage: (title: string) => invoke<Attachment | null>("pick_image", { title }),
  revealPath: (projectId: string, path: string, chatId?: string) =>
    invoke<void>("reveal_path", { projectId, path, chatId }),
  projectOverview: (id: string) => invoke<ProjectOverview>("project_overview", { id }),

  listCliChats: () => invoke<CliChat[]>("list_cli_chats"),
  bringCliChat: (path: string, effort: Effort, approvalMode: ApprovalMode, fallback?: ModelRef) =>
    invoke<Chat>("bring_cli_chat", { path, effort, approvalMode, fallback }),
  safeBox: () => invoke<SafeBoxState>("safe_box"),
  setSafeBox: (settings: SafeBoxSettings) => invoke<void>("set_safe_box", { settings }),
  phoneState: () => invoke<PhoneState>("phone_state"),
  changePhone: (change: PhoneChange) => invoke<PhoneState>("change_phone", { change }),
  newPhoneCode: () => invoke<PhoneState>("new_phone_code"),
  testPhone: () => invoke<void>("test_phone"),
  phoneHere: () => invoke<void>("phone_here"),
  listPlanned: () => invoke<PlannedTask[]>("list_planned"),
  savePlanned: (task: PlannedTask) => invoke<PlannedTask>("save_planned", { task }),
  deletePlanned: (id: string) => invoke<void>("delete_planned", { id }),
  runPlanned: (id: string) => invoke<string>("run_planned", { id }),
  workSince: (since: number) => invoke<WorkNote[]>("work_since", { since }),
  shareState: (chatId: string) => invoke<ShareRepo[]>("share_state", { chatId }),
  pushCommits: (chatId: string, root: string) =>
    invoke<ShareRepo>("push_commits", { chatId, root }),
  pullOf: (chatId: string, root: string) => invoke<PullRequest | null>("pull_of", { chatId, root }),
  pullText: (chatId: string, root: string, base: string) =>
    invoke<PullText>("pull_text", { chatId, root, base }),
  openPull: (chatId: string, root: string, pull: NewPull) =>
    invoke<PullOpened>("open_pull", { chatId, root, pull }),
  undoChange: (chatId: string, path: string, at: number, old: string[], now: string[]) =>
    invoke<void>("undo_change", { chatId, path, at, old, new: now }),
  createChat: (input: NewChat) => invoke<Chat>("create_chat", { input }),
  updateChat: (chat: Chat) => invoke<Chat>("update_chat", { chat }),
  deleteChat: (id: string) => invoke<string[]>("delete_chat", { id }),
  archiveChat: (id: string) => invoke<void>("archive_chat", { id }),
  archiveChats: (ids: string[]) => invoke<void>("archive_chats", { ids }),
  unarchiveChats: (ids: string[]) => invoke<void>("unarchive_chats", { ids }),
  deleteChats: (ids: string[]) => invoke<string[]>("delete_chats", { ids }),
  emptyChatIds: () => invoke<string[]>("empty_chat_ids"),
  getMessages: (chatId: string) => invoke<Message[]>("get_messages", { chatId }),
  catchUp: (chatId: string) => invoke<void>("catch_up", { chatId }),
  wholeCall: (messageId: string, callId: string) =>
    invoke<ToolCall>("whole_call", { messageId, callId }),
  messagePicture: (messageId: string, index: number) =>
    invoke<string>("message_picture", { messageId, index }),
  sendMessage: (chatId: string, input: UserInput) =>
    invoke<void>("send_message", { chatId, input }),
  cancelRun: (chatId: string) => invoke<boolean>("cancel_run", { chatId }),
  regenerate: (chatId: string) => invoke<void>("regenerate", { chatId }),
  carryOn: (chatId: string) => invoke<void>("carry_on", { chatId }),
  steer: (chatId: string, id: string, input: UserInput) =>
    invoke<boolean>("steer", { chatId, id, input }),
  callBack: (chatId: string, id: string) => invoke<void>("call_back", { chatId, id }),
  watchedChats: () => invoke<Record<string, string[]>>("watched_chats"),
  stopWatching: (chatId: string) => invoke<void>("stop_watching", { chatId }),
  compactChat: (chatId: string, focus?: string) =>
    invoke<boolean>("compact_chat", { chatId, focus }),
  contextReport: (chatId?: string, draft?: NewChat) =>
    invoke<ContextReport>("context_report", { chatId, draft }),
  exportChat: (chatId: string, path: string) => invoke<void>("export_chat", { chatId, path }),
  editMessage: (chatId: string, messageId: string, text: string) =>
    invoke<void>("edit_message", { chatId, messageId, text }),
  forkChat: (chatId: string, messageId: string) => invoke<Chat>("fork_chat", { chatId, messageId }),
  rewindPreview: (chatId: string, messageId: string) =>
    invoke<RewindPreview>("rewind_preview", { chatId, messageId }),
  rewind: (chatId: string, messageId: string, files: boolean, messages: boolean) =>
    invoke<number>("rewind", { chatId, messageId, files, messages }),
  executePlan: (chatId: string, messageId: string, callId: string, steps: string[]) =>
    invoke<void>("execute_plan", { chatId, messageId, callId, steps }),

  listWorkflows: () => invoke<Workflow[]>("list_workflows"),
  saveWorkflow: (workflow: Workflow) => invoke<Workflow>("save_workflow", { workflow }),
  deleteWorkflow: (id: string) => invoke<Workflow[]>("delete_workflow", { id }),
  listWorkflowRuns: () => invoke<WorkflowRun[]>("list_workflow_runs"),
  startWorkflow: (chatId: string, workflowId: string, input: UserInput) =>
    invoke<void>("start_workflow", { chatId, workflowId, input }),
  continueWorkflow: (chatId: string, how: GoOn, model: ModelRef | null) =>
    invoke<void>("continue_workflow", { chatId, how, model }),
  dismissWorkflow: (chatId: string) => invoke<void>("dismiss_workflow", { chatId }),
  findTestCommand: (projectIds: string[]) =>
    invoke<string | null>("find_test_command", { projectIds }),

  searchChanges: (chatId: string, query: string) =>
    invoke<ChangeHits[]>("search_changes", { chatId, query }),
  listChanges: (chatId: string) => invoke<ChangedFile[]>("list_changes", { chatId }),
  commitState: (chatId: string) => invoke<CommitRepo[]>("commit_state", { chatId }),
  commitMessage: (chatId: string, root: string) =>
    invoke<string>("commit_message", { chatId, root }),
  commitChanges: (chatId: string, root: string, message: string) =>
    invoke<CommitDone>("commit_changes", { chatId, root, message }),
  fileDiff: (chatId: string, path: string) => invoke<DiffLine[]>("file_diff", { chatId, path }),
  revertFile: (chatId: string, path: string) => invoke<void>("revert_file", { chatId, path }),
  revertAll: (chatId: string) => invoke<number>("revert_all", { chatId }),
  resolveApproval: (callId: string, decision: Decision) =>
    invoke<void>("resolve_approval", { callId, decision }),
  searchFiles: (projectIds: string[], query: string, chatId?: string) =>
    invoke<string[]>("search_files", { projectIds, query, chatId }),

  listOwnCopies: () => invoke<OwnCopy[]>("list_own_copies"),
  ownCopyProblem: (projectIds: string[]) =>
    invoke<string | null>("own_copy_problem", { projectIds }),
  startOwnCopy: (chatId: string) => invoke<OwnCopy[]>("start_own_copy", { chatId }),
  leaveOwnCopy: (chatId: string) => invoke<string[]>("leave_own_copy", { chatId }),
  bringChanges: (chatId: string) => invoke<Moved>("bring_changes", { chatId }),
  undoBringChanges: (chatId: string) => invoke<void>("undo_bring_changes", { chatId }),
  updateOwnCopy: (chatId: string) => invoke<Moved>("update_own_copy", { chatId }),
  projectNews: (chatId: string) => invoke<number>("project_news", { chatId }),

  listMemories: () => invoke<Memory[]>("list_memories"),
  createMemory: (input: MemoryInput) => invoke<Memory>("create_memory", { input }),
  updateMemory: (memory: Memory) => invoke<Memory>("update_memory", { memory }),
  deleteMemory: (id: string) => invoke<void>("delete_memory", { id }),

  desktopState: () => invoke<DesktopState>("desktop_state"),
  saveDesktopSettings: (settings: DesktopSettings) =>
    invoke<DesktopState>("save_desktop_settings", { settings }),
  setLater: (chats: number) => invoke<void>("set_later", { chats }),
  setTerminalCommand: (on: boolean) => invoke<DesktopState>("set_terminal_command", { on }),
  setFolderMenu: (on: boolean) => invoke<DesktopState>("set_folder_menu", { on }),
  takeRequests: () => invoke<GoTo[]>("take_requests"),

  helperModel: () => invoke<ModelRef | null>("helper_model"),
  setHelperModel: (model: ModelRef | null) => invoke<void>("set_helper_model", { model }),
  limitRules: () => invoke<LimitRules>("limit_rules"),
  setLimitRules: (rules: LimitRules) => invoke<LimitRules>("set_limit_rules", { rules }),
  standIn: (model: ModelRef) => invoke<ModelRef | null>("stand_in", { model }),
  searchSettings: () => invoke<SearchState>("search_settings"),
  saveSearchSettings: (settings: SearchSettings) =>
    invoke<void>("save_search_settings", { settings }),
  setSearchKey: (engine: SearchEngine, key: string | null) =>
    invoke<void>("set_search_key", { engine, key }),
  testSearch: (engine: SearchEngine, url: string) =>
    invoke<SearchResult[]>("test_search", { engine, url }),
  codeChecks: () => invoke<CheckSettings>("code_checks"),
  setCodeChecks: (enabled: boolean) => invoke<void>("set_code_checks", { enabled }),
  allowCodeChecks: (projectId: string, allow: boolean) =>
    invoke<void>("allow_code_checks", { projectId, allow }),
  getMemorySuggest: () => invoke<boolean>("get_memory_suggest"),
  setMemorySuggest: (enabled: boolean) => invoke<void>("set_memory_suggest", { enabled }),

  listApprovalRules: () => invoke<ApprovalRule[]>("list_approval_rules"),
  deleteApprovalRule: (id: string) => invoke<void>("delete_approval_rule", { id }),
  listArchivedChats: () => invoke<Chat[]>("list_archived_chats"),
  unarchiveChat: (id: string) => invoke<Chat>("unarchive_chat", { id }),
  dataDir: () => invoke<string>("data_dir"),
  searchMessages: (query: string) => invoke<SearchHit[]>("search_messages", { query }),
  openDataDir: () => invoke<void>("open_data_dir"),

  listKits: () => invoke<Kit[]>("list_kits"),
  saveKit: (kit: Kit) => invoke<Kit>("save_kit", { kit }),
  deleteKit: (id: string) => invoke<void>("delete_kit", { id }),
  projectKits: (projectId: string) => invoke<string[]>("project_kits", { projectId }),
  setProjectKits: (projectId: string, kitIds: string[]) =>
    invoke<void>("set_project_kits", { projectId, kitIds }),
  chatTools: (chatId: string) => invoke<ChatTools>("chat_tools", { chatId }),
  setChatTools: (chatId: string, tools: ChatTools) =>
    invoke<void>("set_chat_tools", { chatId, tools }),
  listMcpServers: () => invoke<McpServer[]>("list_mcp_servers"),
  saveMcpServers: (servers: McpServer[]) => invoke<void>("save_mcp_servers", { servers }),
  testMcpServer: (server: McpServer, renew = true) =>
    invoke<McpTool[]>("test_mcp_server", { server, renew }),
  mcpAccess: (id: string) => invoke<McpAccess>("mcp_access", { id }),
  setMcpHeaders: (id: string, headers: Record<string, string>) =>
    invoke<McpAccess>("set_mcp_headers", { id, headers }),
  setMcpAppSecret: (id: string, secret: string) =>
    invoke<void>("set_mcp_app_secret", { id, secret }),
  mcpRedirectAddress: () => invoke<string>("mcp_redirect_address"),
  signInMcpServer: (server: McpServer) => invoke<void>("sign_in_mcp_server", { server }),
  cancelMcpSignIn: () => invoke<void>("cancel_mcp_sign_in"),
  signOutMcpServer: (id: string) => invoke<McpAccess>("sign_out_mcp_server", { id }),
  forgetMcpServer: (id: string) => invoke<void>("forget_mcp_server", { id }),

  listTerminals: () => invoke<TerminalInfo[]>("list_terminals"),
  openTerminal: (at: {
    chatId?: string;
    projectId?: string;
    cwd?: string;
    shell?: string;
    cols: number;
    rows: number;
  }) => invoke<TerminalInfo>("open_terminal", { at }),
  rerunTerminal: (id: string, cols: number, rows: number) =>
    invoke<TerminalInfo>("rerun_terminal", { id, cols, rows }),
  attachTerminal: (
    id: string,
    view: number,
    after: number | undefined,
    output: Channel<ArrayBuffer>,
  ) => invoke<Attached>("attach_terminal", { id, view, after, output }),
  detachTerminal: (id: string, view: number, seen: number) =>
    invoke<number | null>("detach_terminal", { id, view, seen }),
  terminalSeen: (id: string, view: number, bytes: number) =>
    invoke<void>("terminal_seen", { id, view, bytes }),
  writeTerminal: (id: string, data: string) => invoke<void>("write_terminal", { id, data }),
  resizeTerminal: (id: string, cols: number, rows: number) =>
    invoke<void>("resize_terminal", { id, cols, rows }),
  stopTerminal: (id: string) => invoke<void>("stop_terminal", { id }),
  closeTerminal: (id: string) => invoke<void>("close_terminal", { id }),

  ownCommands: (providerId: string, projectIds: string[]) =>
    invoke<OwnCommand[]>("own_commands", { providerId, projectIds }),
  listSkills: () => invoke<Skill[]>("list_skills"),
  scanSkills: (source: SkillSource) => invoke<SkillCandidate[]>("scan_skills", { source }),
  installSkills: (source: SkillSource, dirs: string[]) =>
    invoke<Skill[]>("install_skills", { source, dirs }),
  setSkillEnabled: (id: string, enabled: boolean) =>
    invoke<void>("set_skill_enabled", { id, enabled }),
  deleteSkill: (id: string) => invoke<void>("delete_skill", { id }),
  readSkill: (id: string) => invoke<SkillDetail>("read_skill", { id }),

  ollamaStatus: () => invoke<OllamaStatus>("ollama_status"),
  ollamaStart: () => invoke<boolean>("ollama_start"),
  ollamaPull: (model: string) => invoke<void>("ollama_pull", { model }),
  ollamaDelete: (model: string) => invoke<void>("ollama_delete", { model }),

  localOverview: () => invoke<LocalOverview>("local_overview"),
  localPlaces: () => invoke<LocalPlaces>("local_places"),
  localPickFolder: () => invoke<Place | null>("local_pick_folder"),
  localInstall: (repo: string, variant: string, folder: string, eyes: boolean) =>
    invoke<void>("local_install", { repo, variant, folder, eyes }),
  localPause: (id: string) => invoke<void>("local_pause", { id }),
  localResume: (id: string) => invoke<void>("local_resume", { id }),
  localCancel: (id: string) => invoke<void>("local_cancel", { id }),
  localRemove: (id: string) => invoke<LocalOverview>("local_remove", { id }),
  localAddFile: () => invoke<LocalOverview | null>("local_add_file"),
  localFind: (folder: string) => invoke<LocalOverview>("local_find", { folder }),
  localUnload: () => invoke<LocalOverview>("local_unload"),
  localBackend: (backend: Backend) => invoke<LocalOverview>("local_backend", { backend }),
  localUpdateEngine: () => invoke<LocalOverview>("local_update_engine"),
  localReveal: (id: string) => invoke<void>("local_reveal", { id }),
  storeSearch: (query: string, sort: StoreSort, everyone: boolean) =>
    invoke<StoreModel[]>("store_search", { query, sort, everyone }),
  storeDetail: (id: string) => invoke<StoreDetail>("store_detail", { id }),
  mediaOverview: () => invoke<MediaOverview>("media_overview"),
  mediaInstall: (id: string, version: string, folder: string) =>
    invoke<void>("media_install", { id, version, folder }),
  mediaRemove: (id: string) => invoke<void>("media_remove", { id }),
  mediaModelReveal: (id: string) => invoke<void>("media_model_reveal", { id }),
  mediaRead: (file: string) => invoke<ArrayBuffer>("media_read", { file }),
  mediaReveal: (file: string) => invoke<void>("media_reveal", { file }),
  mediaOpen: (file: string) => invoke<void>("media_open", { file }),
  mediaSave: (file: string) => invoke<string | null>("media_save", { file }),
  mediaToProject: (chatId: string, file: string, projectId: string) =>
    invoke<string>("media_to_project", { chatId, file, projectId }),
  mediaWarmHelper: () => invoke<void>("media_warm_helper"),
  mediaSkipHelper: (chatId: string) => invoke<void>("media_skip_helper", { chatId }),
  mediaRecent: () => invoke<Creation[]>("media_recent"),
  mediaSetHelper: (helper: MediaHelper) => invoke<void>("media_set_helper", { helper }),
};

export const fileIpc = {
  places: (projectIds: string[], chatId?: string) =>
    invoke<FilePlace[]>("file_places", { projectIds, chatId }),
  folder: (path: string) => invoke<Folder>("list_folder", { path }),
  open: (path: string) => invoke<OpenFile>("open_file", { path }),
  stamps: (paths: string[]) => invoke<(string | null)[]>("file_stamps", { paths }),
  save: (file: FileSave, chatId?: string) => invoke<SavedFile>("save_file", { file, chatId }),
  findSymbol: (path: string, text: string, line: number, column: number, uses: boolean) =>
    invoke<SymbolFound>("find_symbol", { path, text, line, column, uses }),
  make: (path: string, dir: boolean) => invoke<string>("make_entry", { path, dir }),
  move: (from: string, to: string) => invoke<string>("move_entry", { from, to }),
  trash: (path: string) => invoke<void>("trash_entry", { path }),
  copy: (from: string, to: string) => invoke<void>("copy_file", { from, to }),
  show: (path: string, open: boolean) => invoke<void>("show_file", { path, open }),
  find: (root: string, query: string) => invoke<string[]>("find_paths", { root, query }),
  search: (root: string, query: string, options: { case: boolean; pattern: boolean }) =>
    invoke<TextSearch>("search_text", { root, query, ...options }),
  locate: (names: string[], projectIds: string[], chatId?: string) =>
    invoke<(string | null)[]>("locate_files", { names, projectIds, chatId }),
  place: (paths: string[], folder: string, moves: boolean, clash: Clash) =>
    invoke<PlaceResult>("place_entries", { paths, folder, moves, clash }),
  dragOut: (paths: string[], done: Channel<boolean>) => invoke<void>("drag_out", { paths, done }),
};

export const playIpc = {
  open: (path: string) => invoke<Playable>("play_file", { path }),
  close: (url: string) => invoke<void>("stop_playing", { url }),
  about: (path: string) => invoke<MediaAbout>("about_media", { path }),
  convert: (url: string, progress: Channel<number>) =>
    invoke<string>("convert_media", { url, progress }),
};

export const speechIpc = {
  status: () => invoke<SpeechStatus>("speech_status"),
  install: (progress: Channel<[number, number]>) => invoke<void>("install_speech", { progress }),
  stopInstall: () => invoke<void>("stop_speech_install"),
  remove: () => invoke<void>("remove_speech"),
  start: (events: Channel<SpeechEvent>) => invoke<void>("start_speech", { events }),
  finish: () => invoke<void>("finish_speech"),
  cancel: () => invoke<void>("cancel_speech"),
};

export const previewIpc = {
  open: (path: string, folder?: string) => invoke<Preview>("open_preview", { path, folder }),
  close: (port: number) => invoke<void>("close_preview", { port }),
  typed: (path: string, text?: string) => invoke<void>("preview_typed", { path, text }),
  visit: (address: string) => invoke<Visited>("visit_page", { address }),
  running: () => invoke<RunningPage[]>("running_pages"),
};

export const onPlanned = (fn: (list: PlannedTask[]) => void): Promise<UnlistenFn> =>
  listen<PlannedTask[]>("planned://changed", (e) => fn(e.payload));

export const onAgentEvents = (fn: (e: AgentEvent[]) => void): Promise<UnlistenFn> =>
  listen<AgentEvent[]>("agent://events", (e) => fn(e.payload));

export const onDesktopRequest = (fn: () => void): Promise<UnlistenFn> => listen("desktop://go", fn);

export const onDesktopChanged = (fn: () => void): Promise<UnlistenFn> =>
  listen("desktop://changed", fn);

export const onMcpSeen = (fn: () => void): Promise<UnlistenFn> => listen("mcp://seen", fn);

export const onTerminalEvent = (fn: (e: TerminalEvent) => void): Promise<UnlistenFn> =>
  listen<TerminalEvent>("terminal://event", (e) => fn(e.payload));

export const onLocalJobs = (fn: (jobs: Job[]) => void): Promise<UnlistenFn> =>
  listen<Job[]>("local://jobs", (e) => fn(e.payload));

export const onPullProgress = (fn: (p: PullProgress) => void): Promise<UnlistenFn> =>
  listen<PullProgress>("ollama://pull", (e) => fn(e.payload));
