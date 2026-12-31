// Typed wrappers around Tauri commands. The webview has no other way to reach the
// system: no shell, filesystem or HTTP plugin is installed (ARCHITECTURE.md 13.2).
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AgentBrowserProgress,
  ApprovedFolder,
  AuditFilter,
  AuditRow,
  HotkeyStatus,
  BackendInfo,
  CatalogListEntry,
  Chat,
  CompareFacts,
  CompareItem,
  FileChecks,
  ChatDetail,
  TurnStreamEvent,
  ToolDto,
  ToolTitleDto,
  McpServerDto,
  McpImportPreview,
  ApprovalRequest,
  SkillList,
  BrowserSettings,
  ComputerStatus,
  GitIdentity,
  GitInfo,
  Convention,
  BrowserStatus,
  UpdateInfo,
  UpdateState,
  UpdateStatus,
  ChatSummary,
  ChatUsageStats,
  DiagnosticsReport,
  DiskUsage,
  DocumentInput,
  MentionCheck,
  MentionInput,
  MentionSearch,
  MessagesAfter,
  DownloadGroup,
  FirstRunInfo,
  HardwareInfo,
  HubSort,
  ImageInput,
  InstalledModel,
  LocalModelSettings,
  ModelBusy,
  ModelLoadInfo,
  ModelLoadSettings,
  ModelOption,
  PackInfo,
  PackProgress,
  Provider,
  ProviderKind,
  RepoView,
  RuntimeStatus,
  SearchPage,
  ShareApp,
  ShareSetup,
  ShareStatus,
} from "./types";
import type {
  ExportAllReport,
  ExportFormat,
  ExportOptions,
  ExportProgress,
  ExportWords,
  UndoReport,
} from "./types";

export interface AppInfo {
  name: string;
  version: string;
  identifier: string;
  os: string;
  arch: string;
  /** The start of the commit the build was made from; empty when the build could not tell. */
  commit: string;
  /** [0.6.5 E2.5] Whether pre-upgrade copies of app.db exist in the data folder. */
  upgradeCopies?: boolean;
}

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const appInfo = () => invoke<AppInfo>("app_info");

// Chats
/** The most recent chats, or the chats a search finds. [0.5.0 A6] `limit` is how many of them to
 *  list (the app lists 500 when it is left out); a search is called without it. [1.1.0 V1] A search
 *  is for every word of `query`, in any order; `archived` lists the archived chats only, which are
 *  left out otherwise. */
export const listChats = (
  query: string | null,
  limit?: number,
  projectId?: number | null,
  archived?: boolean,
) => {
  const args: Record<string, unknown> = { query };
  if (limit !== undefined) args.limit = limit;
  if (projectId !== undefined && projectId !== null) args.projectId = projectId;
  if (archived) args.archived = true;
  return invoke<ChatSummary[]>("list_chats", args);
};
/** [0.5.0 A6] How many chats there are in all, the archived ones left out: the search box says it.
 *  [1.1.0 V1] With `archived`, how many archived ones there are. */
export const countChats = (archived?: boolean) =>
  archived ? invoke<number>("count_chats", { archived: true }) : invoke<number>("count_chats");
export const createChat = (modelRef: string | null, projectId?: number | null) =>
  invoke<Chat>("create_chat", projectId === undefined ? { modelRef } : { modelRef, projectId });
export const getChat = (chatId: number) => invoke<ChatDetail>("get_chat", { chatId });
/** [0.6.5 D6.2] Fetches only the messages saved after `afterId` on the chat's current branch. */
export const getMessagesAfter = (chatId: number, afterId: number) =>
  invoke<MessagesAfter>("get_messages_after", { chatId, afterId });
export const renameChat = (chatId: number, title: string) =>
  invoke<void>("rename_chat", { chatId, title });
export const setChatPinned = (chatId: number, pinned: boolean) =>
  invoke<void>("set_chat_pinned", { chatId, pinned });
/** [1.1.0 V1] Archives a chat, or brings it back. Its pin, its project and its place in the list
 *  stay as they are. */
export const setChatArchived = (chatId: number, archived: boolean) =>
  invoke<void>("set_chat_archived", { chatId, archived });
/** [1.1.0 V1] What the models have written in the last `sinceDays` days (24 hours each, up to
 *  now), or ever with null. Counted on this computer from its own chats. */
export const chatUsageStats = (sinceDays: number | null) =>
  invoke<ChatUsageStats>("chat_usage_stats", { sinceDays });
export const deleteChat = (chatId: number) => invoke<void>("delete_chat", { chatId });
export const setChatModel = (chatId: number, modelRef: string | null) =>
  invoke<void>("set_chat_model", { chatId, modelRef });
/** [0.4.0 A3] Summarises the chat with its own model and starts a new chat from the summary. */
export const continueInNewChat = (chatId: number) =>
  invoke<{ chat: Chat }>("continue_in_new_chat", { chatId }).then((r) => r.chat);
/** Branches a conversation up to `upToMessageId` into a new independent chat. */
export const forkChat = (chatId: number, upToMessageId: number) =>
  invoke<Chat>("fork_chat", { chatId, upToMessageId });
export const setSystemPrompt = (chatId: number, systemPrompt: string | null) =>
  invoke<void>("set_system_prompt", { chatId, systemPrompt });
/** Picks one of the chat's approved folders as its working folder; null goes back to the first one. */
export const setChatWorkingFolder = (chatId: number, path: string | null) =>
  invoke<void>("set_chat_working_folder", { chatId, path });
export const switchBranch = (chatId: number, messageId: number) =>
  invoke<void>("switch_branch", { chatId, messageId });

export interface SendOptions {
  chatId: number;
  text: string;
  /** The message the new user message answers. Null for the first message. */
  parentId: number | null;
  images?: ImageInput[];
  documents?: DocumentInput[];
  /** Mentions chosen in the picker. */
  mentions?: MentionInput[];
  /** [0.6.5 C5.4b] Previewed MCP prompts or resources attached to this message. */
  mcpItems?: import("./types").McpSendItem[];
  /** [0.0.7 P6] Edit and resend: the attachments of the edited message the new one keeps. */
  copyAttachments?: CopyAttachments;
}

/** [0.0.7 P6] The user message being edited and the attachments of it (images, files and
 *  mentions, by attachment id) that the new message keeps. */
export interface CopyAttachments {
  messageId: number;
  attachmentIds: number[];
}

export function sendMessage(opts: SendOptions, onEvent: (e: TurnStreamEvent) => void) {
  const channel = new Channel<TurnStreamEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("send_message", { ...opts, onEvent: channel });
}

export function regenerate(
  chatId: number,
  assistantMessageId: number,
  onEvent: (e: TurnStreamEvent) => void,
) {
  const channel = new Channel<TurnStreamEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("regenerate", { chatId, assistantMessageId, onEvent: channel });
}

/** [0.4.0 B1] Puts back the files the reply that starts with this message changed. */
export const undoReplyChanges = (chatId: number, firstMessageId: number) =>
  invoke<UndoReport>("undo_reply_changes", { chatId, firstMessageId });

/** Stops the reply being written. [0.0.7 P6] With a chat, only when the reply is that chat's. */
export const stopGeneration = (chatId?: number | null) => invoke<void>("stop_generation", { chatId: chatId ?? null });
/** [0.0.7 P6] The chat whose reply the app is writing now (null: none). */
export const runningTurn = () => invoke<number | null>("running_turn");
/** [0.4.0 A6] Ends one running command, not the reply. False: nothing ran under that id. */
export const killCommand = (chatId: number, callId: string) => invoke<boolean>("kill_command", { chatId, callId });
/** [0.0.7 P6] Sent when a reply starts and when it ends: the chat whose reply is being
 *  written now (null: none). */
export function onTurnRunning(handler: (chatId: number | null) => void): Promise<UnlistenFn> {
  return listen<number | null>("turn-running", (e) => handler(e.payload));
}

// Chat export (0.5.0 C2.1)
export const exportChat = (
  chatId: number,
  format: ExportFormat,
  options: ExportOptions,
  words: ExportWords,
  path: string,
) => invoke<string>("export_chat", { chatId, format, options, words, path });

export const exportChatHtml = (chatId: number, options: ExportOptions, words: ExportWords) =>
  invoke<string>("export_chat_html", { chatId, options, words });

export const exportAllChats = (
  format: ExportFormat,
  options: ExportOptions,
  words: ExportWords,
  folder: string,
) => invoke<ExportAllReport>("export_all_chats", { format, options, words, folder });

export const openExportInBrowser = (chatId: number, options: ExportOptions, words: ExportWords) =>
  invoke<void>("open_export_in_browser", { chatId, options, words });

export function onExportProgress(handler: (progress: ExportProgress) => void): Promise<UnlistenFn> {
  return listen<ExportProgress>("export-progress", (e) => handler(e.payload));
}

// Mentions
export const searchMentions = (chatId: number | null, query: string, limit?: number) =>
  invoke<MentionSearch>("search_mentions", { chatId, query, limit });
export const resolveMentions = (chatId: number, mentions: MentionInput[]) =>
  invoke<MentionCheck[]>("resolve_mentions", { chatId, mentions });

// Models and runtime
export const runtimeStatus = () => invoke<RuntimeStatus>("runtime_status");
export const listBackends = (reprobe: boolean) => invoke<BackendInfo[]>("list_backends", { reprobe });
/**
 * Runs a change of what is loaded. Resolves to `false` when it was replaced or cancelled
 * before it happened (error code `load_replaced`), which is not an error.
 */
async function unlessReplaced(change: Promise<void>): Promise<boolean> {
  try {
    await change;
    return true;
  } catch (err) {
    if (err && typeof err === "object" && (err as { code?: unknown }).code === "load_replaced") return false;
    throw err;
  }
}
/**
 * Loads a local model and resolves when it is ready. Resolves to `false` when another
 * model was picked meanwhile: that load replaced this one, which is not an error.
 * Without `settings` (0.0.5) the model loads with its own saved settings. `whenIdle`
 * (0.0.5, D3): wait until nothing uses the model ("Restart when it ends"; `false` when
 * the wait is cancelled); without it, load now and stop whatever uses the model.
 */
export const loadLocalModel = (path: string, settings?: LocalModelSettings | null, whenIdle?: boolean) =>
  unlessReplaced(
    invoke<void>("load_local_model", { path, settings: settings ?? null, whenIdle: whenIdle ?? null }),
  );
/**
 * Unloads the model. `whenIdle` as for `loadLocalModel`; resolves to `false` when a
 * waiting unload was cancelled or replaced.
 */
export const unloadModel = (whenIdle?: boolean) =>
  unlessReplaced(invoke<void>("unload_model", { whenIdle: whenIdle ?? null }));
/** [0.0.6 item 8] `chatModel`: the asking chat's model reference, whose own file is listed the
 *  way it names it (a link, a mapped drive); no other chat sees that spelling. */
export const listModelOptions = (chatModel?: string | null) =>
  invoke<ModelOption[]>("list_model_options", { chatModel: chatModel ?? null });
export const getLocalModelSettings = () =>
  invoke<LocalModelSettings>("get_local_model_settings");
export const setLocalModelSettings = (settings: LocalModelSettings) =>
  invoke<void>("set_local_model_settings", { settings });
/** [0.6.5 D3.2] Resets the idle-unload timer while Talk or Model settings is open. */
export const keepChatModelAwake = () => invoke<void>("keep_chat_model_awake");
/**
 * The backend check. `whenIdle` (D3) is the answer to the question, as for Reload: its timed
 * generation replaces the loaded model. Resolves to null when it waited for the model to be
 * free and that wait was cancelled or replaced.
 */
export async function runDiagnostics(modelPath: string | null, whenIdle: boolean): Promise<DiagnosticsReport | null> {
  let report: DiagnosticsReport | null = null;
  const done = await unlessReplaced(
    invoke<DiagnosticsReport>("run_diagnostics", { modelPath, whenIdle }).then((r) => {
      report = r;
    }),
  );
  return done ? report : null;
}
export const openLogsFolder = () => invoke<void>("open_logs_folder");

// 0.0.5: one model's load settings, reload and what is using the model (WP1b; stubs
// return fixed sample data until it lands).
export const modelLoadInfo = (path: string) => invoke<ModelLoadInfo>("model_load_info", { path });
/**
 * The panel's facts as if `overrides` were saved, so the fit marks follow unsaved choices.
 * Nothing is saved and nothing restarts; values outside the lists are refused.
 */
export const previewModelLoadSettings = (path: string, overrides: ModelLoadSettings) =>
  invoke<ModelLoadInfo>("model_load_info", { path, overrides });
export const setModelLoadSettings = (path: string, overrides: ModelLoadSettings) =>
  invoke<ModelLoadInfo>("set_model_load_settings", { path, overrides });
/** "Reset to defaults": forgets the model's own settings. */
export const resetModelLoadSettings = (path: string) =>
  invoke<ModelLoadInfo>("reset_model_load_settings", { path });
/**
 * Restarts the loaded model with its current settings (Reload, Apply and restart). `force`
 * restarts even when nothing changed; `whenIdle` waits until nothing uses the model.
 * Resolves to `false` when a waiting reload was cancelled or replaced.
 */
export const reloadLocalModel = (force: boolean, whenIdle: boolean) =>
  unlessReplaced(invoke<void>("reload_local_model", { force, whenIdle }));
/** Cancels the reload, load or unload that waits for the model to be free. */
export const cancelPendingReload = () => invoke<void>("cancel_pending_reload");
export const modelBusy = () => invoke<ModelBusy>("model_busy");

export function onRuntimeStatus(handler: (s: RuntimeStatus) => void): Promise<UnlistenFn> {
  return listen<RuntimeStatus>("runtime-status", (e) => handler(e.payload));
}

// Providers (endpoints: servers on this computer or the network, and cloud AI companies)
export const listProviders = () => invoke<Provider[]>("list_providers");
export const saveProvider = (p: {
  id: number | null;
  name: string;
  kind: ProviderKind;
  baseUrl: string;
  apiKey: string | null;
  clearApiKey: boolean;
  /** [0.0.7 P5] The context size chosen for the endpoint; absent or null is Automatic. */
  contextLength?: number | null;
}) => invoke<Provider>("save_provider", { provider: p });
export const deleteProvider = (id: number) => invoke<void>("delete_provider", { id });
export const testProvider = (id: number) => invoke<ModelOption[]>("test_provider", { id });
/** [0.5.0 A7] The models (as model references) whose server turned down the tools of connected servers
 *  since the app started. The app keeps the list in memory only, and sends `tools-refusal-changed`
 *  with the list as it is now whenever it changes. */
export const toolsRefusedModels = () => invoke<string[]>("tools_refused_models");
/** [0.5.0 A7] "Try tools again": the next reply for this model asks with the tools of connected servers once more. */
export const toolsRefusalForget = (modelRef: string) => invoke<void>("tools_refusal_forget", { modelRef });
/** [0.5.0 A7] Sent each time that list changes (a reply found a server turning the tools down,
 *  *Try tools again*, an endpoint saved or deleted): the list as it is now, in order. */
export function onToolsRefusalChanged(handler: (models: string[]) => void): Promise<UnlistenFn> {
  return listen<string[]>("tools-refusal-changed", (e) => handler(e.payload));
}

// Settings
export const getSetting = <T>(key: string) => invoke<T | null>("get_setting", { key });
export const setSetting = (key: string, value: unknown) => invoke<void>("set_setting", { key, value });

// Model manager (M2)

export const hubSearch = (text: string, sort: HubSort, allGguf: boolean) =>
  invoke<SearchPage>("hub_search", { query: { text, sort, allGguf } });
export const hubSearchNext = (next: string) => invoke<SearchPage>("hub_search_next", { next });
export const hubRepo = (repoId: string, ctx: number | null) =>
  invoke<RepoView>("hub_repo", { repoId, ctx });
/** [0.3.0 F7] What the click on Download would find for each file of a page, by the path of each
 *  row's first file, at the commit the page showed: asked once the page shows. */
export const hubFileChecks = (repoId: string, revision: string) =>
  invoke<FileChecks>("hub_file_checks", { repoId, revision });
export const hubTokenStatus = () => invoke<{ saved: boolean; account: string | null }>("hub_token_status");
export const hubSetToken = (token: string) => invoke<string>("hub_set_token", { token });
export const hubClearToken = () => invoke<void>("hub_clear_token");

export const startDownload = (repoId: string, commit: string, label: string, withProjector: boolean) =>
  invoke<string>("download_start", { repoId, commit, label, withProjector });
export const startCatalogDownload = (entryId: string) =>
  invoke<string>("download_catalog_entry", { entryId });
export const pauseDownload = (groupId: string) => invoke<void>("download_pause", { groupId });
export const resumeDownload = (groupId: string) => invoke<void>("download_resume", { groupId });
export const cancelDownload = (groupId: string) => invoke<void>("download_cancel", { groupId });
export const listDownloads = () => invoke<DownloadGroup[]>("list_downloads");
export function onDownloadProgress(handler: (g: DownloadGroup) => void): Promise<UnlistenFn> {
  return listen<DownloadGroup>("download-progress", (e) => handler(e.payload));
}

export const listInstalledModels = () => invoke<InstalledModel[]>("list_installed_models");
export const importModel = (path: string) => invoke<InstalledModel>("import_model", { path });
// [0.0.7 P2] An installed model's image file from its Hugging Face repository: what it offers
// (asked only when the user looks for one, and saved on the model's row), and its download
// (the id of the download group, followed through download-progress).
export const imageFileOffer = (path: string) =>
  invoke<import("./types").ImageFileOffer>("image_file_offer", { path });
export const downloadImageFile = (path: string) => invoke<string>("download_image_file", { path });
// [0.0.7 P2 review M1] "Try it again": forgets that its image file couldn't be read.
export const forgetUnreadableImageFile = (path: string) =>
  invoke<boolean>("forget_unreadable_image_file", { path });
/** Takes a model off the Installed list (`deleteFiles`: and a download's files). [0.0.7 P6]
 *  Resolves to a note for the user when files were left in place (outside the models folder). */
export const deleteModel = (id: number, deleteFiles: boolean) =>
  invoke<string | null>("delete_model", { id, deleteFiles });
export const diskUsage = () => invoke<DiskUsage>("disk_usage");
export const diskOverview = () => invoke<import("./types").DiskOverview>("disk_overview");
export const setModelsDir = (path: string) => invoke<void>("set_models_dir", { path });
export const hardwareInfo = () => invoke<HardwareInfo>("hardware_info");

// 0.0.5 comparison (WP4a; stubs return fixed sample data until it lands). `ctx` null
// means the defaults' context.
export const catalogList = (ctx: number | null) => invoke<CatalogListEntry[]>("catalog_list", { ctx });
export const compareFacts = (items: CompareItem[], ctx: number | null) =>
  invoke<CompareFacts[]>("compare_facts", { items, ctx });

export const firstRunInfo = () => invoke<FirstRunInfo>("first_run_info");
export const completeFirstRun = () => invoke<void>("complete_first_run");
export const refreshCatalog = () => invoke<number>("refresh_catalog");

// Backend downloads (CUDA, ROCm)
export const listPacks = () => invoke<PackInfo[]>("list_packs");
export const downloadPack = (id: string, acceptLicense: boolean) =>
  invoke<void>("download_pack", { id, acceptLicense });
export const cancelPackDownload = (id: string) => invoke<void>("cancel_pack_download", { id });
/** `olderOnly`: remove only the builds an update left unused, and keep the one that works. */
export const removePack = (id: string, olderOnly?: boolean) => invoke<void>("remove_pack", { id, olderOnly });
export function onPackProgress(handler: (p: PackProgress) => void): Promise<UnlistenFn> {
  return listen<PackProgress>("pack-progress", (e) => handler(e.payload));
}
export const getHfEndpoint = () => invoke<string | null>("get_hf_endpoint");
export const setHfEndpoint = (endpoint: string | null) => invoke<void>("set_hf_endpoint", { endpoint });
export const getAttachment = (id: number) => invoke<string>("get_attachment", { id });

// Permissions and audit (M3)
export const listApprovedFolders = (chatId: number | null) =>
  invoke<ApprovedFolder[]>("list_approved_folders", { chatId });
export const approveFolder = (chatId: number | null) => invoke<ApprovedFolder | null>("approve_folder", { chatId });
export const removeApprovedFolder = (id: number) => invoke<void>("remove_approved_folder", { id });
export const listAudit = (filter: AuditFilter) => invoke<AuditRow[]>("list_audit", { filter });
export const exportAudit = (filter: AuditFilter, format: "jsonl" | "csv") =>
  invoke<string | null>("export_audit", { filter, format });
export const getAuditKeepDays = () => invoke<number | null>("get_audit_keep_days");
export const setAuditKeepDays = (days: number | null) =>
  invoke<number | null>("set_audit_keep_days", { days });
export const eraseAuditHistory = () => invoke<number>("erase_audit_history");
export const stopHotkeyStatus = () => invoke<HotkeyStatus>("stop_hotkey_status");
export const setStopHotkey = (accelerator: string) => invoke<HotkeyStatus>("set_stop_hotkey", { accelerator });
/** Sent when the hotkey is registered at start and whenever it changes. */
export function onStopHotkeyStatus(handler: (s: HotkeyStatus) => void): Promise<UnlistenFn> {
  return listen<HotkeyStatus>("stop-hotkey-status", (e) => handler(e.payload));
}
export function onStopRequested(handler: () => void): Promise<UnlistenFn> {
  return listen("stop-requested", () => handler());
}

// Agent turns: approvals
export const resolveApproval = (
  id: string,
  decision: "allowOnce" | "allowForChat" | "allowInternetOnce" | "deny",
  note: string | null,
) => invoke<void>("resolve_approval", { id, decision, note });
/** [0.0.7 P6] The approval cards waiting for an answer now, oldest first (a window that
 *  reloaded while one waited heard its `approval-request` before it reloaded). */
export const pendingApprovals = () => invoke<ApprovalRequest[]>("pending_approvals");
// Approval modes: Ask first, Allow all or Full access (only these commands change them)
/** How a chat's tool calls are approved, as the app names the modes. */
export type ApprovalModeName = "ask" | "allowAll" | "fullAccess";
export const getChatApprovalMode = (chatId: number) =>
  invoke<ApprovalModeName>("get_chat_approval_mode", { chatId });
/** Resolves to the mode the chat is in now. */
export const setChatApprovalMode = (chatId: number, mode: ApprovalModeName) =>
  invoke<ApprovalModeName>("set_chat_approval_mode", { chatId, mode });
export const getDefaultApprovalMode = () => invoke<ApprovalModeName>("get_default_approval_mode");
/** Saved across restarts. Every chat follows the new default, also chats switched by hand. */
export const setDefaultApprovalMode = (mode: ApprovalModeName) =>
  invoke<void>("set_default_approval_mode", { mode });

// Tools and MCP servers
export const listChatTools = (chatId: number) => invoke<ToolDto[]>("list_chat_tools", { chatId });
export const setChatTools = (chatId: number, enabled: string[]) =>
  invoke<void>("set_chat_tools", { chatId, enabled }).then(() => {
    // [0.0.4 context] The Context tab reads the next request again.
    window.dispatchEvent(new CustomEvent("chat-tools-changed", { detail: chatId }));
  });
// Adaptive tool selection: which of the tools that are on a turn shows the model.
export const getToolSelection = () => invoke<import("./types").ToolSelection>("get_tool_selection");
export const setToolSelection = (auto: boolean) =>
  invoke<import("./types").ToolSelection>("set_tool_selection", { auto });
export const clearChatGrants = (chatId: number) => invoke<void>("clear_chat_grants", { chatId });
export const listMcpServers = () => invoke<McpServerDto[]>("list_mcp_servers");
export const previewMcpConfig = (json: string) => invoke<McpImportPreview[]>("preview_mcp_config", { json });
export const addMcpServers = (json: string, names: string[], moveCredentials: boolean) =>
  invoke<void>("add_mcp_servers", { json, names, moveCredentials });
export const removeMcpServer = (name: string) => invoke<void>("remove_mcp_server", { name });
export const setMcpServerEnabled = (name: string, enabled: boolean) =>
  invoke<void>("set_mcp_server_enabled", { name, enabled });
export const restartMcpServer = (name: string) => invoke<void>("restart_mcp_server", { name });
export const setMcpToolPref = (
  server: string,
  tool: string,
  enabled: boolean,
  allowAnyArgs: boolean,
  alwaysAsk: boolean,
) => invoke<void>("set_mcp_tool_pref", { server, tool, enabled, allowAnyArgs, alwaysAsk });
export const mcpServerLog = (name: string) => invoke<string[]>("mcp_server_log", { name });

export function onApprovalRequest(handler: (r: ApprovalRequest) => void): Promise<UnlistenFn> {
  return listen<ApprovalRequest>("approval-request", (e) => handler(e.payload));
}

export function onApprovalClosed(handler: (id: string) => void): Promise<UnlistenFn> {
  return listen<string>("approval-closed", (e) => handler(e.payload));
}

/** A chat's approval mode changed in the app (null: every chat's may have). */
export function onApprovalModeChanged(handler: (chatId: number | null) => void): Promise<UnlistenFn> {
  return listen<number | null>("approval-mode-changed", (e) => handler(e.payload));
}

export function onMcpChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("mcp-changed", () => handler());
}
export const listServerTools = (server: string) => invoke<ToolDto[]>("list_server_tools", { server });
export const listToolTitles = () => invoke<ToolTitleDto[]>("list_tool_titles");

// Skills
export const listSkills = () => invoke<SkillList>("list_skills");
export const importSkill = (zip: boolean) => invoke<string | null>("import_skill", { zip });
export const setSkillEnabled = (name: string, enabled: boolean) =>
  invoke<void>("set_skill_enabled", { name, enabled });
export const deleteSkill = (name: string) => invoke<void>("delete_skill", { name });
export const getSkillSource = (name: string) => invoke<string>("get_skill_source", { name });
export const validateSkill = (text: string, folder: string) => invoke<string[]>("validate_skill", { text, folder });
export const saveSkill = (folder: string, text: string, isNew: boolean) =>
  invoke<string[]>("save_skill", { folder, text, isNew });
export const setSharedSkills = (enabled: boolean) => invoke<void>("set_shared_skills", { enabled });
export const openSkillsFolder = () => invoke<void>("open_skills_folder");
export const loadedSkills = (chatId: number) => invoke<string[]>("loaded_skills", { chatId });
export const unloadSkill = (chatId: number, name: string) => invoke<void>("unload_skill", { chatId, name });
export const setChatThinking = (chatId: number, on: boolean) => invoke<void>("set_chat_thinking", { chatId, on });
export const setChatThinkingLevel = (chatId: number, level: "off" | "short" | "medium" | "long" | null) =>
  invoke<void>("set_chat_thinking_level", { chatId, level });

// 0.0.5 Other apps use the loaded model (WP5a; stubs return fixed sample data and change
// nothing until it lands).
export const shareStatus = () => invoke<ShareStatus>("share_status");
export const setShareEnabled = (on: boolean) => invoke<ShareStatus>("set_share_enabled", { on });
export const setSharePort = (port: number) => invoke<ShareStatus>("set_share_port", { port });
/** The sharing key, shown only on request. */
export const revealShareKey = () => invoke<string>("reveal_share_key");
export const newShareKey = () => invoke<ShareStatus>("new_share_key");
export const shareSetup = (app: ShareApp) => invoke<ShareSetup>("share_setup", { app });

// Updates
export const updateStatus = () => invoke<UpdateStatus>("update_status");
export const setUpdateAutoCheck = (on: boolean) => invoke<void>("set_update_auto_check", { on });
export const checkForUpdate = () => invoke<UpdateInfo | null>("check_for_update");
/** Installs the downloaded update and restarts the app (on success it does not return). */
export const installUpdate = () => invoke<void>("install_update");
/** Every change in what the updater is doing: checking, downloading, ready, failed. */
export function onUpdateState(handler: (s: UpdateState) => void): Promise<UnlistenFn> {
  return listen<UpdateState>("update-state", (e) => handler(e.payload));
}
/** A newer version was downloaded and its signature verified: it can be installed. */
export function onUpdateReady(handler: (u: UpdateInfo) => void): Promise<UnlistenFn> {
  return listen<UpdateInfo>("update-ready", (e) => handler(e.payload));
}

// Terminal
export const getTerminalPassThrough = () => invoke<string[]>("get_terminal_pass_through");
export const setTerminalPassThrough = (names: string[]) =>
  invoke<string[]>("set_terminal_pass_through", { names });

// Browser tool
export const browserStatus = () => invoke<BrowserStatus>("browser_status");
export const setBrowserSettings = (settings: BrowserSettings) => invoke<void>("set_browser_settings", { settings });
export const chooseBrowserPath = (clear: boolean) => invoke<string | null>("choose_browser_path", { clear });
export const downloadAgentBrowser = () => invoke<void>("download_agent_browser");
export const cancelAgentBrowserDownload = () => invoke<void>("cancel_agent_browser_download");
export const removeAgentBrowser = () => invoke<void>("remove_agent_browser");
export const setChatBrowserKeepSignins = (chatId: number, keep: boolean) =>
  invoke<void>("set_chat_browser_keep_signins", { chatId, keep });
export const clearBrowserSignins = () => invoke<void>("clear_browser_signins");
export function onAgentBrowserProgress(handler: (p: AgentBrowserProgress) => void): Promise<UnlistenFn> {
  return listen<AgentBrowserProgress>("agent-browser-progress", (e) => handler(e.payload));
}

// Computer use
export const computerStatus = (modelRef: string | null) => invoke<ComputerStatus>("computer_status", { modelRef });
/** Saves the convention chosen for a model; `null` goes back to Automatic. */
export const setComputerProfile = (modelRef: string, convention: Convention | null) =>
  invoke<void>("set_computer_profile", { modelRef, convention });

// Git
export const gitInfo = () => invoke<GitInfo>("git_info");
export const setGitToken = (host: string, token: string) => invoke<string[]>("set_git_token", { host, token });
export const removeGitToken = (host: string) => invoke<string[]>("remove_git_token", { host });
export const setGitIdentity = (identity: GitIdentity) => invoke<void>("set_git_identity", { identity });
/** With the chat of a running turn, the window comes back at its next card, the end of the turn or Stop. */
export const minimizeMainWindow = (chatId?: number | null) =>
  invoke<void>("minimize_main_window", { chatId: chatId ?? null });

// Saved tool output (0.0.4): the whole text of a result the model saw shortened.
export interface SavedToolOutput {
  id: number;
  tool: string;
  lines: number;
  bytes: number;
  text: string;
}
export const getToolOutput = (chatId: number, id: number) =>
  invoke<SavedToolOutput>("get_tool_output", { chatId, id });
/** The output the app saved for one tool call of the chat, if any. */
export const toolOutputForCall = (chatId: number, callId: string) =>
  invoke<number | null>("tool_output_for_call", { chatId, callId });

// Tested settings per model, and coding benchmarks (0.0.4, src-tauri/src/evals/).
export const getModelProfile = (modelRef: string) =>
  invoke<import("../components/evals/types").ProfileView>("get_model_profile", { modelRef });
export const forgetModelProfile = (key: string) => invoke<boolean>("forget_model_profile", { key });
export const startCapabilityCheck = (modelRef: string) =>
  invoke<import("../components/evals/types").ModelProfile>("start_capability_check", { modelRef });
export const cancelEval = () => invoke<boolean>("cancel_eval");
export const listBenchTasks = () =>
  invoke<import("../components/evals/types").BenchTaskInfo[]>("list_bench_tasks");
export const startBenchmark = (modelRef: string) =>
  invoke<import("../components/evals/types").BenchRun>("start_benchmark", { modelRef });
export const listBenchRuns = () =>
  invoke<import("../components/evals/types").BenchSummary[]>("list_bench_runs");
export const getBenchRun = (id: string) =>
  invoke<import("../components/evals/types").BenchRun>("get_bench_run", { id });
export function onEvalProgress(
  handler: (p: import("../components/evals/types").EvalProgress) => void,
): Promise<UnlistenFn> {
  return listen<import("../components/evals/types").EvalProgress>("eval-progress", (e) => handler(e.payload));
}

// 0.0.5 Coding apps (direction B, experimental): what the Tools panel shows, and looking
// for Claude Code and Codex when the user turns the group on (the files are located,
// never run).
export const codingAppsStatus = () => invoke<import("./types").CodingAppsStatus>("coding_apps_status");
export const findCodingApps = () => invoke<import("./types").CodingAppsStatus>("find_coding_apps");

// 0.0.6 item 5: Settings → Reverse engineering. Downloads start only after the owner
// accepts the licences in the tab's dialog; `force` answers "Stop and continue" when rea is
// working on a file (otherwise the command answers with the code `busy`).
type RevComponent = import("./types").ReverseComponent;
type RevStatus = import("./types").ReverseStatus;
export const reverseStatus = () => invoke<RevStatus>("reverse_status");
export const reverseDownload = (component: RevComponent, acceptLicense: boolean) =>
  invoke<void>("reverse_download", { component, acceptLicense });
export const reverseCancel = (component: RevComponent) => invoke<void>("reverse_cancel", { component });
export const reverseDiscardPartial = (component: RevComponent) =>
  invoke<RevStatus>("reverse_discard_partial", { component });
export const reverseRemove = (component: RevComponent, force: boolean) =>
  invoke<RevStatus>("reverse_remove", { component, force });
export const reverseSetDecompiler = (decompiler: import("./types").ReverseDecompiler, force: boolean) =>
  invoke<RevStatus>("reverse_set_decompiler", { decompiler, force });
export const reverseClearCache = (force: boolean) => invoke<RevStatus>("reverse_clear_cache", { force });
export const reverseInstallAppleTools = () => invoke<void>("reverse_install_apple_tools");
export function onReverseProgress(handler: (p: import("./types").ReverseProgress) => void): Promise<UnlistenFn> {
  return listen<import("./types").ReverseProgress>("reverse-progress", (e) => handler(e.payload));
}

// 0.0.6 item 5 (WP9h): files the owner drops on the window. Tauri delivers their paths (the
// webview's own drop events carry none); `reverse_dropped` says what the message box does
// with each (at most 8 a time). With no paths it only says whether rea is installed.
export const reverseDropped = (chatId: number, paths: string[]) =>
  invoke<import("./types").DropAnswer>("reverse_dropped", { chatId, paths });
export async function onDroppedPaths(handler: (paths: string[]) => void): Promise<UnlistenFn> {
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type === "drop") handler(e.payload.paths);
  });
}

/** Where files held over the window are (CSS pixels), and null once they are let go or taken away.
 *  Only the place: whoever takes them listens for the drop itself. */
export async function onFilesOver(handler: (at: { x: number; y: number } | null) => void): Promise<UnlistenFn> {
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type === "leave" || e.payload.type === "drop") return handler(null);
    // Windows gives screen pixels, the others the page's own.
    const scale = /Windows/.test(navigator.userAgent) ? window.devicePixelRatio || 1 : 1;
    handler({ x: e.payload.position.x / scale, y: e.payload.position.y / scale });
  });
}

// 0.0.6 item 6 (WP10e; commands are WP10d's): llama.cpp's own measurement of where the
// model would go with the unsaved choices `overrides` (nothing is saved, nothing loads;
// values outside the lists are refused), and this computer's usage now (read on this
// computer only, while the window is visible).
type Offload = import("./types").OffloadPreview;
export const offloadMeasure = (path: string, overrides: ModelLoadSettings) =>
  invoke<Offload>("offload_measure", { path, overrides });
export const usageNow = () => invoke<import("./types").UsageNow>("usage_now");

// 0.6.0 (E6.4): Settings → What this app contacted.
export const listNetworkContacts = () => invoke<import("./types").NetworkContactDto[]>("list_network_contacts");

// 0.6.0 (D1.4b–D1.4c): Model MTP speed-up files (`mtp-*.gguf`).
export const downloadSpeedupFile = (modelId: number) =>
  invoke<void>("download_speedup_file", { modelId });
export const forgetUnreadableSpeedupFile = (modelId: number) =>
  invoke<void>("forget_unreadable_speedup_file", { modelId });

// 0.6.0 (D5.3a): Measure a model across every usable graphics engine in turn.
export const testEngineSpeeds = (path: string) =>
  invoke<import("./types").EngineSpeedReport>("test_engine_speeds", { path });
export const stopEngineSpeedTest = () => invoke<void>("stop_engine_speed_test");
export function onEngineSpeedProgress(
  handler: (p: import("./types").EngineSpeedProgress) => void,
): Promise<UnlistenFn> {
  return listen<import("./types").EngineSpeedProgress>("engine-speed-progress", (e) => handler(e.payload));
}

// 0.6.0 (CN1.9): Connect Part 1 — LAN pairing & encrypted sharing between own computers.
export const connectStatus = () => invoke<import("./types").ConnectStatus>("connect_status");
export const setConnectSharing = (on: boolean) =>
  invoke<import("./types").ConnectStatus>("set_connect_sharing", { on });
export const setConnectName = (name: string) =>
  invoke<import("./types").ConnectStatus>("set_connect_name", { name });
export const setConnectOptions = (options: {
  allowRemoteLoad?: boolean;
  autoStopMinutes?: number;
  keepAwake?: boolean;
}) => invoke<import("./types").ConnectStatus>("set_connect_options", options);
export const setConnectRelay = (args: import("./types").ConnectRelayArgs) =>
  invoke<import("./types").ConnectStatus>("set_connect_relay", {
    kind: args.kind,
    ...(args.region !== undefined ? { region: args.region } : {}),
    ...(args.url !== undefined ? { url: args.url } : {}),
  });
export const connectPairOpen = () => invoke<import("./types").PairWindowDto>("connect_pair_open");
/** `windowOnly`: close the code this computer shows, and leave its own try to pair alone. */
export const connectPairCancel = (windowOnly = false) =>
  windowOnly
    ? invoke<void>("connect_pair_cancel", { windowOnly })
    : invoke<void>("connect_pair_cancel");
export const connectPairAnswer = (accept: boolean) => invoke<void>("connect_pair_answer", { accept });
export const connectPairListNearby = () =>
  invoke<import("./types").NearbyPairComputerDto[]>("connect_pair_list_nearby");
export const connectPairWithCode = (id: string, code: string) =>
  invoke<import("./types").PairResultDto>("connect_pair_with_code", { id, code });
export const connectPairWithQr = (text: string) =>
  invoke<import("./types").PairResultDto>("connect_pair_with_qr", { text });
export const connectScanBegin = () => invoke<void>("connect_scan_begin");
export const connectScanFrame = (raw: Uint8Array) =>
  invoke<import("./types").ScanFrameResult>("connect_scan_frame", raw);
export const connectScanEnd = () => invoke<void>("connect_scan_end");
export const connectRemove = (id: string) =>
  invoke<import("./types").ConnectStatus>("connect_remove", { id });
export const connectSetDeviceAllowed = (args: {
  id: string;
  canUseMine?: boolean;
  iUseTheirs?: boolean;
  lendMemory?: boolean;
  borrowMemory?: boolean;
}) => invoke<import("./types").ConnectStatus>("connect_set_device_allowed", args);
export const connectStopNow = () => invoke<import("./types").ConnectStatus>("connect_stop_now");
export const connectLoadOn = (id: string, key: string) =>
  invoke<import("./types").LoadOnResult>("connect_load_on", { id, key });
export const connectListEngines = (id: string) =>
  invoke<import("./types").ConnectEngines>("connect_list_engines", { id });
export const connectClearRpcCache = () => invoke<number>("connect_clear_rpc_cache");

export function onConnectStatus(handler: (s: import("./types").ConnectStatus) => void): Promise<UnlistenFn> {
  return listen<import("./types").ConnectStatus>("connect:status", (e) => handler(e.payload));
}
export function onConnectPairRequest(handler: (r: import("./types").PairRequestEvent) => void): Promise<UnlistenFn> {
  return listen<import("./types").PairRequestEvent>("connect:pair-request", (e) => handler(e.payload));
}
export function onConnectPairResult(handler: (r: import("./types").PairResultDto) => void): Promise<UnlistenFn> {
  return listen<import("./types").PairResultDto>("connect:pair-result", (e) => handler(e.payload));
}
export function onConnectNotice(handler: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>("connect:notice", (e) => handler(e.payload));
}

// 0.6.5 (A1.7): start-up recovery/crash notices and live database damage events.
export const takeStartNotices = () => invoke<import("./types").StartNoticesDto>("take_start_notices");
export function onDbProblem(handler: () => void): Promise<UnlistenFn> {
  return listen<void>("db-problem", () => handler());
}

// 0.6.5 (C2 step 2): full backup & staged restore.
export const backupInspect = () =>
  invoke<import("./types").BackupInspectResult | null>("backup_inspect");
export const backupOverview = () =>
  invoke<import("./types").BackupOverview>("backup_overview");
export const backupCreate = (includeGallery: boolean) =>
  invoke<import("./types").BackupResult | null>("backup_create", { includeGallery });
export const backupRestore = (token: string) =>
  invoke<void>("backup_restore", { token });
export function onBackupProgress(
  handler: (p: import("./types").BackupProgress) => void,
): Promise<UnlistenFn> {
  return listen<import("./types").BackupProgress>("backup-progress", (e) => handler(e.payload));
}
export function onRestoreProgress(
  handler: (p: import("./types").BackupProgress) => void,
): Promise<UnlistenFn> {
  return listen<import("./types").BackupProgress>("restore-progress", (e) => handler(e.payload));
}

// 0.6.5 (B8.2 + B8.4): Redo undone reply file changes and view per-file text diff.
export const redoReplyChanges = (chatId: number, firstMessageId: number) =>
  invoke<UndoReport>("redo_reply_changes", { chatId, firstMessageId });
export const replyChangeDiff = (chatId: number, firstMessageId: number, path: string) =>
  invoke<string>("reply_change_diff", { chatId, firstMessageId, path });

// 0.6.5 (C5.2): Saved prompts.
export const listSavedPrompts = () => invoke<import("./types").SavedPrompt[]>("list_saved_prompts");
export const saveSavedPrompt = (prompt: import("./types").SavedPrompt) =>
  invoke<import("./types").SavedPrompt>("save_saved_prompt", { prompt });
export const deleteSavedPrompt = (id: string) => invoke<void>("delete_saved_prompt", { id });
export const restoreStarterPrompts = () =>
  invoke<import("./types").SavedPrompt[]>("restore_starter_prompts");
export const listPromptTools = () => invoke<ToolDto[]>("list_prompt_tools");
/** `fallbackModelRef`: the model of the new chat when the prompt names none, or one that is gone. */
export const startChatWithPrompt = (id: string, fallbackModelRef: string | null = null) =>
  invoke<Chat>("start_chat_with_prompt", { id, fallbackModelRef });

// 0.6.5 (C5.4b): MCP prompts and resources.
export const listMcpPrompts = () => invoke<import("./types").McpPromptInfo[]>("list_mcp_prompts");
export const previewMcpPrompt = (server: string, name: string, args: Record<string, string>) =>
  invoke<import("./types").McpPromptPreview>("preview_mcp_prompt", { server, name, arguments: args });
export const listMcpResources = (query: string) =>
  invoke<import("./types").McpResourceInfo[]>("list_mcp_resources", { query });
export const previewMcpResource = (server: string, uri: string) =>
  invoke<import("./types").McpResourcePreview>("preview_mcp_resource", { server, uri });

// 0.6.5 (C3): Projects.
export const listProjects = () => invoke<import("./types").Project[]>("list_projects");
export const createProject = (name: string) => invoke<import("./types").Project>("create_project", { name });
export const updateProject = (id: number, patch: import("./types").ProjectPatch) =>
  invoke<import("./types").Project>("update_project", { id, patch });
export const deleteProject = (id: number) => invoke<void>("delete_project", { id });
export const setChatProject = (chatId: number, projectId: number | null) =>
  invoke<Chat>("set_chat_project", { chatId, projectId });
export const approveProjectFolder = (id: number) =>
  invoke<import("./types").Project | null>("approve_project_folder", { id });
export const removeProjectFolder = (id: number) =>
  invoke<import("./types").Project>("remove_project_folder", { id });
export const listProjectTools = (projectId: number) =>
  invoke<ToolDto[]>("list_project_tools", { projectId });
export const setProjectTools = (projectId: number, enabled: string[]) =>
  invoke<void>("set_project_tools", { projectId, enabled });
export function onProjectsChanged(handler: () => void): Promise<UnlistenFn> {
  return listen<void>("projects-changed", () => handler());
}

// 0.6.5 (C1): Ask my folder / Library.
/** `rescan` false: without having the folders looked through again when the last look is old. */
export const libraryStatus = (libraryId?: number, rescan?: boolean) =>
  invoke<import("./types").LibraryStatus>("library_status", {
    ...(libraryId === undefined ? {} : { libraryId }),
    ...(rescan === undefined ? {} : { rescan }),
  });
export const libraryRescan = () => invoke<import("./types").LibraryStatus>("library_rescan");
export const librarySetPaused = (paused: boolean) =>
  invoke<import("./types").LibraryStatus>("library_set_paused", { paused });
export const libraryAddFolder = (libraryId?: number) =>
  invoke<import("./types").AddFolderResult | null>(
    "library_add_folder",
    libraryId === undefined ? {} : { libraryId },
  );
export const libraryRemoveFolder = (folderId: number) =>
  invoke<void>("library_remove_folder", { folderId });
export const libraryFiles = (
  filter: "skipped" | "failed",
  offset: number,
  limit: number,
  libraryId?: number,
) =>
  invoke<import("./types").LibraryFile[]>("library_files", {
    ...(libraryId === undefined ? {} : { libraryId }),
    filter,
    offset,
    limit,
  });
export const libraryDeleteIndex = () => invoke<void>("library_delete_index");
export const libraryCreate = (name: string) =>
  invoke<import("./types").CreatedLibrary>("library_create", { name });
export const libraryDelete = (libraryId: number) => invoke<void>("library_delete", { libraryId });
export const libraryOpenFile = (chatId: number, n: number) =>
  invoke<void>("library_open_file", { chatId, n });
export const libraryShowInFolder = (chatId: number, n: number) =>
  invoke<void>("library_show_in_folder", { chatId, n });
export const libraryModelDownload = (which: "embed" | "rerank") =>
  invoke<string>("library_model_download", { which });
export const libraryModelRemove = (which: "embed" | "rerank") =>
  invoke<void>("library_model_remove", { which });
export function onLibraryChanged(
  handler: (event: import("./types").LibraryChangedEvent) => void,
): Promise<UnlistenFn> {
  return listen<import("./types").LibraryChangedEvent>("library-changed", (e) => handler(e.payload));
}

// 0.6.5 (E3.6, E5.5, E9.3): terminal confinement, sealed preview status, click test.
export const getTerminalConfinement = () =>
  invoke<import("./types").TerminalConfinementStatus>("get_terminal_confinement");
export const setTerminalUnconfined = (on: boolean) =>
  invoke<import("./types").TerminalConfinementStatus>("set_terminal_unconfined", { on });
export function onTerminalConfinementChanged(
  handler: (status: import("./types").TerminalConfinementStatus) => void,
): Promise<UnlistenFn> {
  return listen<import("./types").TerminalConfinementStatus>("terminal-confinement-changed", (e) =>
    handler(e.payload),
  );
}
export const previewNetworkStatus = () =>
  invoke<import("./types").PreviewNetworkStatus>("preview_network_status");
export const testClicks = (modelRef: string, round: number, confirmedRemote: boolean) =>
  invoke<import("./types").ClickTestRound>("test_clicks", { modelRef, round, confirmedRemote });

// 0.6.5 (B17.1): shared "This computer" hardware strip.
export const thisComputer = () => invoke<import("./types").HardwareLine>("this_computer");

// 0.7.0 (C10): compare answers side by side from 2–3 models.
export function answerWith(
  chatId: number,
  userMessageId: number,
  modelRef: string,
  onEvent: (e: TurnStreamEvent) => void,
) {
  const channel = new Channel<TurnStreamEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("answer_with", { chatId, userMessageId, modelRef, onEvent: channel });
}

export function compareDifferences(
  chatId: number,
  userMessageId: number,
  answerIds: number[],
  modelRef: string,
  onEvent: (e: TurnStreamEvent) => void,
) {
  const channel = new Channel<TurnStreamEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("compare_differences", {
    chatId,
    userMessageId,
    answerIds,
    modelRef,
    onEvent: channel,
  });
}

// 0.7.0 (C14): scheduled tasks.
export const schedulesList = () => invoke<import("./types").ScheduleSummary[]>("schedules_list");
export const scheduleSave = (input: import("./types").ScheduleSaveInput) =>
  invoke<import("./types").ScheduleSummary>("schedule_save", { input });
export const scheduleDelete = (id: number) => invoke<boolean>("schedule_delete", { id });
export const scheduleSetPaused = (id: number, paused: boolean) =>
  invoke<void>("schedule_set_paused", { id, paused });
export const scheduleRuns = (scheduleId: number, limit?: number) =>
  invoke<import("./types").ScheduleRun[]>("schedule_runs", { id: scheduleId, limit: limit ?? 20 });
export const scheduleRunNow = (id: number) => invoke<{ chatId: number }>("schedule_run_now", { id });
export function onSchedulesChanged(handler: () => void): Promise<UnlistenFn> {
  return listen<void>("schedules-changed", () => handler());
}

// 0.7.0 (C15): Quick ask floating window settings and open-chat listener.
export const quickaskSettings = () =>
  invoke<import("./types").QuickAskSettings>("quickask_settings");
export const setQuickaskHotkey = (combo: string | null) =>
  invoke<import("./types").QuickAskSettings>("set_quickask_hotkey", { combo });
export const setQuickaskIncludeCopied = (on: boolean) =>
  invoke<import("./types").QuickAskSettings>("set_quickask_include_copied", { on });
export const quickaskOpen = () => invoke<void>("quickask_open");
export function onOpenChat(handler: (chatId: number) => void): Promise<UnlistenFn> {
  return listen<number>("open-chat", (e) => handler(e.payload));
}

// 0.7.0 (D3.3-D3.5): saved chat KV cache snapshots on disk.
export interface ChatMemoryStatus {
  enabled: boolean;
  usedBytes: number;
  snapshotCount: number;
  maxBytes: number;
}
export const chatMemoryStatus = () => invoke<ChatMemoryStatus>("chat_memory_status");
export const setChatMemoryEnabled = (enabled: boolean) =>
  invoke<ChatMemoryStatus>("set_chat_memory_enabled", { enabled });
export const clearChatMemory = () => invoke<ChatMemoryStatus>("clear_chat_memory");

// 0.7.0 (C19): MCP OAuth 2.1 sign-in.
export const mcpSignIn = (serverId: number) => invoke<string>("mcp_sign_in", { serverId });
export const mcpCancelSignIn = (serverId: number) => invoke<void>("mcp_cancel_sign_in", { serverId });
export const mcpSignOut = (serverId: number) => invoke<void>("mcp_sign_out", { serverId });
export function onMcpSignIn(
  handler: (event: import("./types").McpSignInEvent) => void,
): Promise<UnlistenFn> {
  return listen<import("./types").McpSignInEvent>("mcp-sign-in", (e) => handler(e.payload));
}

// 0.8.5: Hands Free floating pill, visual guide, and settings.
export const handsfreeStatus = () =>
  invoke<import("./types").HandsFreeStatus>("handsfree_status");
export const handsfreeRequestPermissions = (
  kind: "screen" | "accessibility" | "all" = "all",
  openSettings = false,
) =>
  invoke<import("./types").HandsFreeStatus>("handsfree_request_permissions", {
    kind,
    openSettings,
  });
export const handsfreeOpen = (mode?: import("./types").HandsFreeMode) =>
  invoke<import("./types").HandsFreeStatus>("handsfree_open", { mode: mode ?? null });
export const handsfreeClose = () => invoke<void>("handsfree_close");
export const handsfreeResize = (height: number) =>
  invoke<void>("handsfree_resize", { height });
export const handsfreeStartTask = (
  goal: string,
  mode: import("./types").HandsFreeMode,
  speed: import("./types").HandsFreeSpeed,
) => invoke<import("./types").HandsFreeStatus>("handsfree_start_task", { goal, mode, speed });
export const handsfreeSteer = (instruction: string) =>
  invoke<import("./types").HandsFreeStatus>("handsfree_steer", { instruction });
export const handsfreePause = () =>
  invoke<import("./types").HandsFreeStatus>("handsfree_pause");
export const handsfreeResume = () =>
  invoke<import("./types").HandsFreeStatus>("handsfree_resume");
export const handsfreeNextGuide = () => invoke<void>("handsfree_next_guide");
export const handsfreeStop = () =>
  invoke<import("./types").HandsFreeStatus>("handsfree_stop");
export const handsfreeConfirmAction = (
  id: string,
  decision: import("./types").HandsFreeConfirmDecision,
) => invoke<import("./types").HandsFreeStatus>("handsfree_confirm_action", { id, decision });
export const handsfreeOpenMain = (target?: "models" | "settings" | "voice") =>
  invoke<void>("handsfree_open_main", { target: target ?? "models" });
export const handsfreeListVisionModels = () =>
  invoke<import("./types").HandsFreeVisionModel[]>("handsfree_list_vision_models");
export const handsfreeLoadVisionModel = (path: string) =>
  invoke<import("./types").HandsFreeStatus>("handsfree_load_vision_model", { path });
export const handsfreePrepareVoice = () =>
  invoke<import("./types").HandsFreeStatus>("handsfree_prepare_voice");
export const handsfreeInstallVoice = (kind: "speech" | "voice") =>
  invoke<import("./types").HandsFreeStatus>("handsfree_install_voice", { kind });
export const handsfreeVoiceStart = (id: string) =>
  invoke<void>("handsfree_voice_start", { id });
export const handsfreeVoiceAppend = (id: string, pcm: number[]) =>
  invoke<void>("handsfree_voice_append", { id, pcm });
export const handsfreeVoiceCommit = (id: string) =>
  invoke<string>("handsfree_voice_commit", { id });
export const handsfreeVoiceCancel = (id: string) =>
  invoke<void>("handsfree_voice_cancel", { id });
export const handsfreeVoiceTranscribe = (id: string, pcm: number[]) =>
  invoke<string>("handsfree_voice_transcribe", { id, pcm });
export const handsfreeSpeak = (requestId: string, text: string) =>
  invoke<ArrayBuffer>("handsfree_speak", { requestId, text });
export const handsfreeSpeakCancel = (requestId?: string | null) =>
  invoke<void>("handsfree_speak_cancel", { requestId: requestId ?? null });
export const handsfreeSettings = () =>
  invoke<import("./types").HandsFreeSettings>("handsfree_settings");
export const handsfreeSetSettings = (settings: import("./types").HandsFreeSettings) =>
  invoke<import("./types").HandsFreeSettings>("handsfree_set_settings", { settings });
export const handsfreeSetHotkey = (combo: string | null) =>
  invoke<import("./types").HandsFreeSettings>("handsfree_set_hotkey", { combo });
export function onHandsFreeState(
  handler: (status: import("./types").HandsFreeStatus) => void,
): Promise<UnlistenFn> {
  return listen<import("./types").HandsFreeStatus>("handsfree-state", (e) => handler(e.payload));
}
export function onHandsFreeOpenMain(
  handler: (target: string) => void,
): Promise<UnlistenFn> {
  return listen<string>("handsfree-open-main", (e) => handler(e.payload));
}









