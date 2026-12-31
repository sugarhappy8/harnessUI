// Chat, message, streaming turn, mention, export, saved prompt, MCP prompt/resource, and project DTOs.

import type { ErrorInfo, ThinkingLimit } from "./common";
import type { ChatComputerMark } from "./connect";

export interface ChatSummary {
  id: number;
  title: string;
  updatedAt: number;
  snippet: string | null;
  /** [0.6.5 B13] Unix ms when the chat was pinned; null/absent when not pinned. */
  pinnedAt?: number | null;
  /** [0.6.5 C3] The project this chat belongs to; null/absent for standalone chats. */
  projectId?: number | null;
  /** [0.7.0 C14/C15] Origin badge when created by `"schedule"` or `"quickAsk"`. */
  startedBy?: string | null;
  /** [1.1.0 V1] The chat is archived; absent reads as not. */
  archived?: boolean;
}

/** [1.1.0 V1] What the models have written, from `chat_usage_stats`. */
export interface ChatUsageStats {
  /** Messages the models wrote: a reply that used tools is one for each step. */
  replies: number;
  /** Tokens the models read. */
  promptTokens: number;
  /** Tokens the models wrote. */
  completionTokens: number;
  thinkingMs: number;
  /** A row for each model, the one that wrote most first. The rows add up to the totals. */
  models: ChatModelUsage[];
}

/** [1.1.0 V1] One model's row of `ChatUsageStats`. */
export interface ChatModelUsage {
  /** Null for the replies that do not say which model wrote them. */
  modelRef: string | null;
  replies: number;
  promptTokens: number;
  completionTokens: number;
  thinkingMs: number;
  /** Unix ms. */
  lastUsedAt: number;
  /** Weighted by how long each reply took; null when no reply recorded its speed. */
  tokensPerSecond: number | null;
}

/** [0.6.0 C18] Per-chat thinking menu value sent to `set_chat_thinking_level`. */
export type ChatThinkingLevel = "off" | "short" | "medium" | "long" | null;

export interface Chat {
  id: number;
  title: string;
  modelRef: string | null;
  systemPrompt: string | null;
  leafMessageId: number | null;
  createdAt: number;
  updatedAt: number;
  /** Thinking is on for this chat (when the model can think). */
  thinking: boolean;
  /** [0.6.0 C18] Per-chat thinking level (`short`, `medium`, `long`); null/absent means Model's setting (or Off when `thinking` is false). */
  thinkingLevel?: Exclude<ThinkingLimit, "noLimit"> | null;
  /** The folder relative file paths start from. Null: the first approved folder. */
  workingFolder: string | null;
  /** [0.0.7 P5] The host the chat's messages go to when its model is on an endpoint on the
   *  internet (the header's "Cloud" mark); null or absent on this computer or the local network. */
  cloudHost?: string | null;
  /** [0.0.7 P5] The model is on an endpoint whose thinking the app switches (Claude). */
  endpointThinking?: boolean;
  /** [0.0.7 P5] ...but its thinking cannot stop: "off" asks it to think little ("Low"). */
  endpointThinkingLow?: boolean;
  /** [0.6.0 E4.2] Whether this chat uses the saved browser profile instead of its own memory-only browser context. */
  browserKeepSignins?: boolean;
  /** [0.6.0 CN1.8b] Paired computer mark when this chat's model runs on another of the owner's computers. */
  computer?: ChatComputerMark | null;
  /** [0.6.5 C3] The project this chat belongs to; null/absent for standalone chats. */
  projectId?: number | null;
  /** [1.1.0 V1] The chat is archived; absent reads as not. */
  archived?: boolean;
}

export type Role = "system" | "user" | "assistant" | "tool";
export type MessageStatus = "streaming" | "complete" | "stopped" | "error";

export interface MessageDto {
  id: number;
  parentId: number | null;
  role: Role;
  text: string;
  reasoning: string | null;
  /** [0.6.0 C18] How long the model thought before answering, in ms (null/absent for older replies). */
  thinkingMs?: number | null;
  status: MessageStatus;
  modelRef: string | null;
  promptTokens: number | null;
  completionTokens: number | null;
  tokensPerSecond: number | null;
  error: ErrorInfo | null;
  createdAt: number;
  /** All messages that share this message's parent, including itself, oldest first. */
  siblingIds: number[];
  /** Attached images (load with getAttachment). */
  imageIds: number[];
  /** Attached text and PDF files. */
  documents: { id: number; name: string }[];
  /** Tool calls the model made in this message. */
  toolCalls: ToolCallDto[];
  /** For a tool message: the result. */
  toolResult: ToolResultDto | null;
  /** For a user message: the files and definitions it mentioned. */
  mentions?: MentionRef[];
  /** [0.4.0 A3] The first line of a chat made by "Summarise and continue in a new chat": the
   *  title of the chat it carries on from. Shown as a note of the app, not as a message. */
  carriedFrom?: string | null;
  /** For the first message of a reply that changed files: what it changed. */
  changes?: ReplyChanges;
}

/** What a reply did to files on this computer. */
export interface ReplyChanges {
  files: ChangedFile[];
  /** Things the reply did that "Undo file changes" does not undo. */
  others: OtherChange[];
  undone: boolean;
}

export interface ChangedFile {
  path: string;
  /** The file's own name, without the folders. */
  name: string;
  change: "created" | "edited" | "deleted";
  /** A copy was kept, so it can be put back. */
  copy: boolean;
  trashed: boolean;
  undone: boolean;
}

export interface OtherChange {
  kind: "folderDeleted" | "moved";
  path: string;
  to: string | null;
}

/** What "Undo file changes" did. */
export interface UndoReport {
  restored: string[];
  removed: string[];
  skipped: {
    path: string;
    why: "changedSince" | "noCopy" | "copyMissing" | "alreadyUndone" | "failed";
    detail: string | null;
  }[];
}

export interface ToolCallDto {
  id: string;
  name: string;
  arguments: Record<string, unknown>;
  /** Recovered from the model's text rather than a native tool call. */
  recovered: boolean;
}

export interface ToolResultDto {
  callId: string;
  name: string;
  /** ok, error, denied, cancelled, refused, ... */
  status: string;
  text: string;
  imageCount: number;
}

/** A text or PDF file picked or dropped into the composer. */
export interface DocumentInput {
  fileName: string;
  /** Base64 of the bytes. */
  data: string;
}

/** A mention chosen in the picker, as sent with a message (`@path` or `@path#name`). */
export interface MentionInput {
  /** The file, absolute. */
  path: string;
  symbol?: string;
  container?: string;
  kind?: string;
  /** Where the definition was when it was picked. */
  line?: number;
}

/** One entry of the mention picker. */
export interface MentionHit {
  /** "file", or the kind of the definition ("function", "class", ...). */
  kind: string;
  /** The text of the mention: "src/lib.rs" or "src/lib.rs#parse_args". */
  label: string;
  path: string;
  symbol?: string;
  container?: string;
  line?: number;
  endLine?: number;
}

export interface MentionSearch {
  hits: MentionHit[];
  /** Still indexing: asking again may find more. */
  indexing: boolean;
  files: number;
  folders: number;
}

/** A mention stored with a sent message. */
export interface MentionRef {
  attachmentId: number;
  label: string;
  kind: string;
  path: string;
  symbol?: string;
  container?: string;
  startLine: number;
  endLine: number;
  truncated: boolean;
}

/** What the app would send for one mention, or why it cannot. */
export interface MentionCheck {
  label: string;
  kind: string;
  startLine: number;
  endLine: number;
  totalLines: number;
  truncated: boolean;
  error?: string;
}

/** An image picked, pasted or dropped into the composer. */
export interface ImageInput {
  mime: string;
  fileName: string;
  /** Base64 of the bytes, without a data: prefix. */
  data: string;
}

export interface ChatDetail {
  chat: Chat;
  messages: MessageDto[];
  /** [0.0.5 memory] The summary the model gets instead of the earlier messages of the
   *  shown branch (null when there is none; absent in older test fixtures). */
  summary?: EarlierSummary | null;
}

/** [0.0.5 memory] A summary of earlier messages. Model output: shown as plain text only. */
export interface EarlierSummary {
  /** The newest message it stands for; every message above it on the branch is covered. */
  lastMessageId: number;
  text: string;
}


export type TurnStreamEvent =
  | { type: "started"; userMessageId: number | null }
  | { type: "step"; step: number }
  | { type: "content"; text: string }
  | { type: "reasoning"; text: string }
  | { type: "discarded" }
  | { type: "messageSaved"; messageId: number; role: Role }
  | { type: "toolStarted"; callId: string; name: string; arguments: Record<string, unknown>; recovered: boolean }
  | { type: "toolProgress"; callId: string; text: string }
  | {
      type: "toolFinished";
      callId: string;
      name: string;
      status: string;
      text: string;
      decision: string;
      durationMs: number;
      ui: unknown;
    }
  | {
      type: "usage";
      promptTokens: number;
      completionTokens: number;
      tokensPerSecond: number | null;
      contextUsed: number | null;
      nCtx: number | null;
    }
  | { type: "note"; text: string }
  | { type: "compacted"; stage: number }
  | { type: "finished"; status: string; message: string | null };


// ---- Chat export (0.5.0 C2.1) ------------------------------------------------

export interface ExportOptions {
  attachments: boolean;
  reasoning: boolean;
  tools: boolean;
}

export type ExportFormat = "markdown" | "html";

export interface ExportWords {
  you: string;
  assistant: string;
  thinking: string;
  tool: string;
  sources: string;
  artifacts: string;
  model: string;
  started: string;
  attached: string;
  notKept: string;
  pictureTooBig: string;
  appFolder: string;
  untitled: string;
  allFolder: string;
  toolNames: Record<string, string>;
}

export interface FailedChat {
  chatId: number;
  title: string;
}

export interface ExportAllReport {
  folder: string;
  saved: number;
  failed: FailedChat[];
}

export interface ExportProgress {
  done: number;
  total: number;
}


// ---- Saved prompts & MCP prompts/resources (0.6.5 C5) ------------------------

export interface SavedPrompt {
  id: string;
  name: string;
  text: string;
  modelRef?: string | null;
  systemPrompt?: string | null;
  tools?: string[] | null;
  starterKey?: string | null;
}

export interface McpPromptArgument {
  name: string;
  description?: string | null;
  required: boolean;
}

export interface McpPromptInfo {
  server: string;
  name: string;
  title?: string | null;
  description?: string | null;
  arguments: McpPromptArgument[];
}

export interface McpPromptPreview {
  previewId: string;
  server: string;
  name: string;
  title?: string | null;
  text: string;
  truncated: boolean;
}

export interface McpResourceInfo {
  server: string;
  uri: string;
  name: string;
  title?: string | null;
  description?: string | null;
  mimeType?: string | null;
}

export interface McpResourcePreview {
  previewId: string;
  server: string;
  uri: string;
  name: string;
  text: string;
  truncated: boolean;
}

export interface McpSendItem {
  previewId: string;
}

// ---- Projects (0.6.5 C3) -----------------------------------------------------

export interface Project {
  id: number;
  name: string;
  folder: string | null;
  defaultModelRef: string | null;
  folded: boolean;
  chats: number;
  /** [0.6.5 C3.9] Library id when the project has its own library (C1). */
  libraryId?: number | null;
}

export interface ProjectPatch {
  name?: string;
  defaultModelRef?: string | null;
  folded?: boolean;
  ownLibrary?: boolean;
}


/** [0.6.5 D6.2] Incremental tail of messages after `afterId` on the current branch. */
export interface MessagesAfter {
  messages: MessageDto[];
  parentSiblingIds: number[];
}

// ---- Scheduled tasks (0.7.0 C14) --------------------------------------------

export type ScheduleRuleKind = "daily" | "weekdays" | "weekly";

export interface ScheduleRule {
  kind: ScheduleRuleKind;
  /** 0 = Monday .. 6 = Sunday (used when kind === "weekly"). */
  weekday?: number | null;
  /** Local wall-clock time as "HH:MM" (00:00..23:59). */
  time: string;
}

export interface ScheduleRun {
  id: number;
  scheduleId: number;
  kind: "scheduled" | "manual";
  dueAt: string;
  chatId: number | null;
  state: "started" | "done" | "missed" | "skipped";
  reason: string | null;
  unloadedOther: boolean;
  createdAt: number;
}

export interface ScheduleSummary {
  id: number;
  name: string;
  sourceChatId: number | null;
  prompt: string;
  modelRef: string;
  workingFolder: string | null;
  rule: ScheduleRule;
  paused: boolean;
  lastRunAt: string | null;
  createdAt: number;
  lastRun: ScheduleRun | null;
  missedRun: ScheduleRun | null;
}

export interface ScheduleSaveInput {
  id?: number | null;
  sourceChatId?: number | null;
  name: string;
  prompt: string;
  rule: ScheduleRule;
}

// ---- Quick ask (0.7.0 C15) --------------------------------------------------

export interface QuickAskSettings {
  shortcut: string | null;
  /** Why the shortcut does nothing, when it could not be registered. */
  shortcutError?: string | null;
  includeCopied: boolean;
}


