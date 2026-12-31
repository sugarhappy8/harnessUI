import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { create } from "zustand";
import * as ipc from "../lib/ipc";
import { listenInEffect } from "../lib/listen";
import { refreshToolTitles, useToolTitles } from "../lib/toolTitles";
import { NO_REPLY_WORDS } from "../lib/words";
import { adoptNewChatDraft, dropDraft } from "./drafts";
import { askBeforeChange, backendWhenIdle, isLoadedNow, runChange, useWaiting } from "./modelChange";
import type {
  ApprovalRequest,
  ChatDetail,
  TurnStreamEvent,
  ChatSummary,
  ErrorInfo,
  DocumentInput,
  ImageInput,
  McpSendItem,
  MentionInput,
  ModelOption,
  RuntimeStatus,
} from "../lib/types";

/** A tool call while its turn runs (before its messages are stored). */
export interface LiveTool {
  callId: string;
  name: string;
  arguments: Record<string, unknown>;
  recovered: boolean;
  status: string;
  text: string;
  decision: string | null;
  durationMs: number | null;
  progress: string;
}

/** The agent turn being generated. */
export interface Generation {
  chatId: number;
  /** Text and thinking streamed since the last stored message. */
  text: string;
  reasoning: string;
  tools: LiveTool[];
  notes: string[];
  step: number;
  tokensPerSecond: number | null;
  promptTokens: number | null;
  completionTokens: number | null;
  contextUsed: number | null;
  nCtx: number | null;
  /** [WW2, R1-4] The newest message the chat had when this turn began (0: none; null or absent:
   *  not known). Only a reply stored after it is a step of the reply being written: until then
   *  the chat can still end with an older reply (the one Regenerate replaces, or the last turn's
   *  before the app has stored the new message), and the reply being written is not its step. */
  since?: number | null;
}

function newGeneration(chatId: number, since: number | null = null): Generation {
  return {
    chatId,
    since,
    text: "",
    reasoning: "",
    tools: [],
    notes: [],
    step: 0,
    tokensPerSecond: null,
    promptTokens: null,
    completionTokens: null,
    contextUsed: null,
    nCtx: null,
  };
}

const PROGRESS_LIMIT = 8000;

interface AppState {
  chats: ChatSummary[];
  /** [0.5.0 A6] How many chats the list asks for while no search is typed: the 500 most recent to
   *  start, 200 more for each press of *Show older chats*, taken when those chats arrive. A search
   *  asks for its text alone, and typing one does not change this. */
  chatLimit: number;
  /** [0.5.0 A6] How many chats there are in all (the archived ones left out), as the search box
   *  says it. Null until it is known, and when it could not be read. */
  chatTotal: number | null;
  /** [1.1.0 V2] Whether the chat list shows the archived chats (its Archived switch). Off at each
   *  start, and never kept. */
  showArchived: boolean;
  /** [1.1.0 V2] The archived chats, read only while the list shows them; `chats` stays the chats
   *  that are not archived. Null until read, and while the view is off. */
  archivedChats: ChatSummary[] | null;
  /** [1.1.0 V2] As `chatLimit`, for the archived chats. */
  archivedLimit: number;
  /** [1.1.0 V2] How many archived chats there are, for the switch and the search box. Null until it
   *  is known. */
  archivedTotal: number | null;
  search: string;
  activeChatId: number | null;
  detail: ChatDetail | null;
  runtime: RuntimeStatus | null;
  modelOptions: ModelOption[];
  generation: Generation | null;
  /** The notes of the last finished turn, shown until the next message is sent: a note
   * that arrives as a turn ends would otherwise vanish before it can be read. */
  turnNotes: { chatId: number; notes: string[] } | null;
  /** [0.0.7 P6] Why a chat's last turn stopped before it was done (the step limit, a tool
   *  call repeated, too many invalid calls), by chat: shown in that chat only, until its
   *  next message or Dismiss. */
  stoppedTurns: Record<number, ErrorInfo>;
  /** [0.0.7 P6] The chat whose reply the app is writing, as the app reports it: also a reply
   *  this window did not start (one that went on while the window reloaded). Null: none. */
  runningTurn: number | null;
  /** [0.4.0 A3] The chat being summarised into a new one (`continueInNewChat`). Null: none. */
  carrying: number | null;
  /** [0.5.0 A7] The models (as model references, `remote:<endpoint>:<model>`) whose server turned
   *  down the tools of connected servers since the app started, as the app says them
   *  (`followToolsRefused`). The app keeps them in memory only. A chat on one of them says so above
   *  its message box (ToolsRefusedLine). */
  toolsRefused: string[];
  error: ErrorInfo | null;
  /** The panel beside the chat (artifacts, task, sources, context). */
  workbench: { open: boolean; tab: WorkbenchTab };
  openWorkbench: (tab?: WorkbenchTab) => void;
  closeWorkbench: () => void;
  /** Approval cards waiting for an answer (any chat). */
  approvals: ApprovalRequest[];

  setSearch: (q: string) => void;
  refreshChats: () => Promise<void>;
  /** [1.1.0 V2] Shows the archived chats in the list, or the other chats again. A list that cannot be
   *  read is said as the app's error, as a search is. */
  setShowArchived: (on: boolean) => void;
  /** [1.1.0 V2] Archives a chat, or brings it back, and reads the list again. The open chat stays
   *  open, and a reply being written goes on. Rejects when the app refuses. */
  setChatArchived: (chatId: number, archived: boolean) => Promise<void>;
  /** [1.1.0 V2] Reads how many archived chats there are. Never rejects: a number that cannot be
   *  read leaves the last one. */
  refreshArchivedTotal: () => Promise<void>;
  /** [0.5.0 A6] Shows 200 more chats, the next older ones: the end of a full list offers it. The
   *  number the list asks for rises together with the chats it asked for, so the row that was
   *  pressed stays on the page, with the focus, while they load. When they cannot be read the list
   *  and the number stay as they were and this rejects. */
  loadOlderChats: () => Promise<void>;
  openChat: (chatId: number | null) => Promise<void>;
  newChat: () => Promise<void>;
  renameChat: (chatId: number, title: string) => Promise<void>;
  setChatPinned: (chatId: number, pinned: boolean) => Promise<void>;
  deleteChat: (chatId: number) => Promise<void>;
  /** [0.3.0 F3] Sends a message in the open chat (a new chat when none is open). Answers
   *  whether the app took it: `true` once it has stored the message and started the reply
   *  (long before the reply is done); `false` when it refused (the reason goes to `error`) or
   *  a reply is already being written. Never rejects. What was typed is cleared only on `true`. */
  send: (
    text: string,
    parentId?: number | null,
    images?: ImageInput[],
    documents?: DocumentInput[],
    mentions?: MentionInput[],
    /** [0.0.7 P6] Edit and resend: the attachments of the edited message the new one keeps. */
    copyAttachments?: ipc.CopyAttachments,
    /** [0.6.5 C5.4b] Previewed MCP prompts and resources attached to this message. */
    mcpItems?: McpSendItem[],
  ) => Promise<boolean>;
  /** Writes the reply again: to the message `messageId` answers, or [0.3.0 F3] to `messageId`
   *  itself when it is the person's own (the app answers the last message of the person's at or
   *  before it). */
  regenerate: (messageId: number) => Promise<void>;
  /** [0.0.7 P6] Continue after a stop at the step limit: only in that chat, while it is open.
   *  [0.3.0 F3] After a message the app kept without starting its reply (`NO_REPLY`), Continue
   *  asks for that reply and sends nothing. */
  continueTurn: (chatId: number) => Promise<void>;
  dismissStoppedTurn: (chatId: number) => void;
  /** [0.4.0 A3] Writes a summary of the chat and opens a new chat that carries it, the pinned
   *  instructions and the task. Stop stops it quietly (`cancelled`); any other failure goes to
   *  `error`. Ignored while a reply is written or another chat is being carried over. */
  continueInNewChat: (chatId: number) => Promise<void>;
  /** Branches an existing chat up to `upToMessageId` into a new chat and opens it. */
  forkChat: (chatId: number, upToMessageId: number) => Promise<void>;
  /** Stops the reply being written. [0.0.7 P6] With a chat, only that chat's reply. [0.3.0 F3]
   *  Never rejects: a Stop the app could not do shows its error (`error`). */
  stop: (chatId?: number | null) => Promise<void>;
  /** [0.0.7 P6] What the app says about which chat's reply it is writing. */
  setRunningTurn: (chatId: number | null) => void;
  /** [0.5.0 A7] What the app says about which models' servers turned the tools down. */
  setToolsRefused: (models: string[]) => void;
  /** [0.5.0 A7] *Try tools again*: asks the app to forget that this model's server turned the tools
   *  down, so its next reply asks with them once more. The model leaves `toolsRefused` once the app
   *  has done it (true). Never rejects: a refusal the app could not forget stays, its error shows
   *  (`error`), and this answers false. */
  forgetToolsRefusal: (modelRef: string) => Promise<boolean>;
  switchBranch: (messageId: number) => Promise<void>;
  setRuntime: (s: RuntimeStatus) => void;
  refreshModelOptions: () => Promise<void>;
  setChatModel: (modelRef: string | null) => Promise<void>;
  /**
   * Makes a model the open chat's (or a new chat's) and loads it when it is local, with the
   * model's own saved settings. Asks first when the loaded model is busy (0.0.6 D3); a
   * Cancel changes nothing. `onChatSet` runs once the chat has the model, before the load.
   */
  pickModel: (modelRef: string, opts?: { onChatSet?: () => void }) => Promise<void>;
  /** Asks for a .gguf file and picks it. */
  openModelFile: () => Promise<void>;
  setSystemPrompt: (prompt: string | null) => Promise<void>;
  showError: (e: ErrorInfo | null) => void;
  addApproval: (r: ApprovalRequest) => void;
  removeApproval: (id: string) => void;
  decideApproval: (
    id: string,
    decision: "allowOnce" | "allowForChat" | "allowInternetOnce" | "deny",
    note: string | null,
  ) => Promise<void>;
}

/** [0.0.5 memory] What the chat says when a reply had to make room, by the stage of the
 *  agent loop's `Compacted` event (1: earlier tool results, 2: a summary of earlier
 *  messages, written or rewritten shorter, 3: this reply's own older steps). */
export function compactionNote(stage: number): string {
  switch (stage) {
    case 1:
      return "Older tool results were shortened to make room.";
    case 2:
      return "Earlier messages were summarised to make room.";
    case 3:
      return "Older steps of this reply were shortened to make room.";
    default:
      return "Earlier parts of this chat were shortened to make room.";
  }
}

/** [0.0.5 memory] The loop's notes while it writes a summary and when it could not
 *  (`agent::turn::SUMMARISING_NOTE`, `SUMMARY_FAILED_NOTE`). */
const SUMMARISING_NOTE = "Summarising earlier messages to make room.";
const SUMMARY_FAILED_NOTE =
  "Could not summarise earlier messages. The reply goes on, but this chat may run out of room soon.";

/** The model a new chat starts with: the open chat's, else the one that is loaded, else the most recent. */
export function newChatModel(s: Pick<AppState, "modelOptions" | "runtime" | "detail">): string | null {
  const rt = s.runtime;
  const loaded =
    rt && rt.modelPath && (rt.state === "ready" || rt.state === "starting") ? `local:${rt.modelPath}` : null;
  // [0.3.0 F2] One local model is loaded at a time. The open chat's local model, when another
  // one is loaded, could not answer in the new chat either (a send to it is refused): the
  // new chat takes the loaded one. An endpoint's model needs no load and is kept.
  const open = s.detail?.chat.modelRef ?? null;
  const notLoaded = open !== null && open.startsWith("local:") && loaded !== null && open !== loaded;
  // The most recent that this version can open: a chat started on one it cannot is stuck.
  return (notLoaded ? null : open) ?? loaded ?? s.modelOptions.find((o) => !o.cantOpen)?.ref ?? null;
}

/** [0.0.5 memory] `notes` without the newest "Summarising…" note: what happened takes its place. */
function withoutSummarising(notes: string[]): string[] {
  const at = notes.lastIndexOf(SUMMARISING_NOTE);
  return at < 0 ? notes : [...notes.slice(0, at), ...notes.slice(at + 1)];
}

/** Turns anything thrown by `invoke` into the four-part error the UI shows. */
export function toErrorInfo(err: unknown): ErrorInfo {
  if (err && typeof err === "object" && "message" in err && "code" in err) {
    return err as ErrorInfo;
  }
  const text = typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
  return {
    code: "unexpected",
    message: "Something went wrong.",
    nextStep: "Try again. If it keeps happening, copy the details into a bug report.",
    details: text,
  };
}

function lastMessageId(detail: ChatDetail | null): number | null {
  const last = detail?.messages[detail.messages.length - 1];
  return last ? last.id : null;
}

/** [0.3.0 W4] Said on `window` (with the chat's id) when the app throws away an attempt at a
 *  reply it was writing, and when Stop is pressed (with the chat's id, or `null`): reading the
 *  reply aloud (store/readAloud.ts) follows them. */
export const REPLY_DISCARDED = "app:reply-discarded";
export const REPLY_STOP = "app:reply-stop";

/** [0.0.7 P6] What Continue sends after a turn stopped at the step limit. */
export const CONTINUE_MESSAGE = "Continue where you left off.";

/**
 * [0.3.0 F3] The code of a chat's notice (in `stoppedTurns`) when the app kept the person's
 * message but could not start the reply to it. The chat shows the message, the error line says
 * why, and the notice's Continue asks for the reply again (`continueTurn`).
 */
export const NO_REPLY = "noReply";

function noReplyNotice(): ErrorInfo {
  return { code: NO_REPLY, message: NO_REPLY_WORDS.message, nextStep: NO_REPLY_WORDS.nextStep, details: "" };
}

/** The newest message of `detail` (ids grow as messages are stored); null when it has none. */
function newestMessageId(detail: ChatDetail | null): number | null {
  let newest: number | null = null;
  for (const m of detail?.messages ?? []) if (newest === null || m.id > newest) newest = m.id;
  return newest;
}

/** [WW2, R1-4] `Generation.since` for a turn of chat `chatId` beginning now: the newest message
 *  of `detail` (0 for a chat with none), or null when `detail` is another chat's. */
function sinceNow(detail: ChatDetail | null, chatId: number): number | null {
  return detail?.chat.id === chatId ? (newestMessageId(detail) ?? 0) : null;
}

/** [0.0.7 P6] The chat whose reply is being written: this window's own turn, else one the app
 *  reports (null: none). The app writes one reply at a time. */
export function turnChatId(s: { generation: Generation | null; runningTurn: number | null }): number | null {
  return s.generation?.chatId ?? s.runningTurn;
}

/** [0.0.7 P6] `notices` without chat `chatId`'s. */
function withoutChat(notices: Record<number, ErrorInfo>, chatId: number): Record<number, ErrorInfo> {
  if (!(chatId in notices)) return notices;
  const rest = { ...notices };
  delete rest[chatId];
  return rest;
}

/** The tabs of the panel beside the chat. */
export type WorkbenchTab = "artifacts" | "task" | "sources" | "context";

/** [0.0.6 item 8] Counts reads of the chat's model list, so an older answer never replaces a newer one. */
let modelOptionsRead = 0;

/** [0.5.0 A6] The same for the chat list: two presses of *Show older chats* in a row, or a search
 *  typed quickly, can send reads that cross and come back in either order, and the older answer
 *  must not take the place of the newer. */
let chatsRead = 0;
let chatOpen = 0;
/** [1.1.0 V2] The same for the number of archived chats. */
let archivedCounted = 0;

/** [0.5.0 A6] How many chats the list asks for to start with, and how many more each press of
 *  *Show older chats* adds. */
const CHATS_AT_FIRST = 500;
const CHATS_MORE = 200;

/** [0.5.0 A6] How many chats there are, for the search box. Null when that cannot be read: the
 *  list itself still shows, and the box says "Search chats". Never rejects. */
async function readChatTotal(): Promise<number | null> {
  try {
    return await ipc.countChats();
  } catch {
    return null;
  }
}

/** A chat's pick that switches it to a model that must load (pickModel). */
interface SwitchOf {
  chatId: number;
  pick: number;
}

/** A pick that loads a model (see `newestLoad` in the store). */
interface LoadPick {
  pick: number;
  path: string;
  chatId: number | null;
  riders: SwitchOf[];
  keep?: boolean;
}

/** [0.6.5 D6.2] Merges newly saved messages after `afterId` into an already loaded `ChatDetail`
 *  without replacing earlier messages. */
export function mergeMessagesAfter(
  detail: ChatDetail,
  afterId: number,
  added: { messages: import("../lib/types").MessageDto[]; parentSiblingIds: number[] },
): ChatDetail {
  const messages = detail.messages.map((m) =>
    m.id === afterId && added.parentSiblingIds.length > 0 ? { ...m, siblingIds: added.parentSiblingIds } : m,
  );
  const indexById = new Map<number, number>();
  messages.forEach((m, i) => indexById.set(m.id, i));
  for (const incoming of added.messages) {
    const existingIdx = indexById.get(incoming.id);
    if (existingIdx !== undefined) {
      messages[existingIdx] = incoming;
    } else {
      indexById.set(incoming.id, messages.length);
      messages.push(incoming);
    }
  }
  const newest = messages.length > 0 ? messages[messages.length - 1]!.id : detail.chat.leafMessageId;
  return {
    ...detail,
    chat: { ...detail.chat, leafMessageId: newest },
    messages,
  };
}

/** [0.6.5 D6.2] Optional frame scheduler override for tests; production always uses
 *  `requestAnimationFrame` / `cancelAnimationFrame`. */
export interface StreamFrameScheduler {
  request(cb: () => void): number;
  cancel(id: number): void;
}
let testFrameScheduler: StreamFrameScheduler | null = null;
export function setStreamFrameSchedulerForTest(scheduler: StreamFrameScheduler | null): void {
  testFrameScheduler = scheduler;
}

function activeFrameScheduler(): StreamFrameScheduler | null {
  if (testFrameScheduler) return testFrameScheduler;
  if (typeof window === "undefined" || typeof window.requestAnimationFrame !== "function") return null;
  // In Vitest jsdom, unmocked tests expect synchronous `content`/`reasoning` updates unless a
  // test explicitly spies on `requestAnimationFrame` or installs `testFrameScheduler`.
  const isVitest =
    (typeof globalThis !== "undefined" && "__vitest_worker__" in globalThis) ||
    (typeof import.meta !== "undefined" &&
      Boolean(
        (import.meta as { env?: { VITEST?: unknown; MODE?: string } }).env?.VITEST ||
          (import.meta as { env?: { MODE?: string } }).env?.MODE === "test",
      ));
  if (isVitest) {
    const raf = window.requestAnimationFrame as unknown as { mock?: unknown };
    if (raf?.mock === undefined) return null;
  }
  return {
    request: (cb) => window.requestAnimationFrame(() => cb()),
    cancel: (id) => window.cancelAnimationFrame(id),
  };
}

interface StreamBuffer {
  text: string;
  reasoning: string;
  frameId: number | null;
  scheduler: StreamFrameScheduler | null;
}

const streamBuffers = new Map<number, StreamBuffer>();

export const useApp = create<AppState>((set, get) => {
  /** Re-reads a chat after a stream event. Never rejects: the chat may have been deleted
   * while its reply was being written, and the turn still has to end in the UI. */
  function reload(chatId: number) {
    return ipc
      .getChat(chatId)
      .then((detail) => {
        if (get().activeChatId === chatId) set({ detail });
      })
      .catch(() => undefined);
  }

  /** [0.6.5 D6.2] Fetches only the messages saved after the last loaded message on the active
   *  chat, falling back to a full `reload` on `pathChanged` or when the chat is not loaded. */
  function reloadIncremental(chatId: number) {
    const current = get().detail;
    const lastId =
      get().activeChatId === chatId && current?.chat.id === chatId && current.messages.length > 0
        ? current.messages[current.messages.length - 1]!.id
        : null;
    let fetchAfter: typeof ipc.getMessagesAfter | undefined;
    try {
      fetchAfter = ipc.getMessagesAfter;
    } catch {
      fetchAfter = undefined;
    }
    if (lastId === null || typeof fetchAfter !== "function") {
      return reload(chatId);
    }
    return fetchAfter(chatId, lastId)
      .then((res) => {
        const latest = get().detail;
        if (get().activeChatId !== chatId || latest?.chat.id !== chatId) return;
        set({ detail: mergeMessagesAfter(latest, lastId, res) });
      })
      .catch(() => reload(chatId));
  }

  /**
   * [0.3.0 F3] After the app rejected a message before its reply started: whether it had
   * stored the message all the same. The app checks a message, stores it, and only then gets
   * the turn ready; a failure there (pinned text that does not fit what the model remembers)
   * comes back like a refusal, with the message already in the chat. The chat is read again
   * to tell the two apart, by id and never by text (the same words can be sent twice on
   * purpose): a message of the person's newer than `newest`, the newest one the chat had
   * before the call, was stored by this call. Returns the chat as read then, else null.
   *
   * Null too when the chat cannot be read again: the message then counts as refused and stays
   * in the box. Nothing is lost that way; at worst it is in the chat as well, and sending it
   * again makes a second version of it.
   */
  async function keptAllTheSame(chatId: number, newest: number | null): Promise<ChatDetail | null> {
    try {
      const detail = await ipc.getChat(chatId);
      const kept = detail.messages.some((m) => m.role === "user" && (newest === null || m.id > newest));
      return kept ? detail : null;
    } catch {
      return null;
    }
  }

  /**
   * [0.3.0 F3] Ends a send or a regenerate of chat `chatId` that the app rejected: shows
   * `error`, clears the reply's view when it is still this request's own (`generation`), never
   * one that took its place, and, when nothing of the turn had started, puts back the notice
   * the chat had (`notice`): no message was sent, so its Continue is still the way on.
   */
  function rejected(
    chatId: number,
    generation: Generation,
    error: ErrorInfo,
    notice: ErrorInfo | undefined,
    started: boolean,
  ) {
    flushStreamBuffer(chatId, true);
    const back = !started && notice !== undefined && !(chatId in get().stoppedTurns);
    set({
      ...(get().generation === generation ? { generation: null } : {}),
      ...(back ? { stoppedTurns: { ...get().stoppedTurns, [chatId]: notice } } : {}),
      error,
    });
  }

  function updateGen(chatId: number, f: (g: Generation) => Generation) {
    const g = get().generation;
    if (g && g.chatId === chatId) set({ generation: f(g) });
  }

  /** [0.6.5 D6.2] Applies any buffered text/reasoning deltas for `chatId` right away and cancels
   *  its pending animation frame. */
  function flushStreamBuffer(chatId: number, drop = false) {
    const buf = streamBuffers.get(chatId);
    if (!buf) return;
    if (buf.frameId !== null && buf.scheduler) {
      buf.scheduler.cancel(buf.frameId);
    }
    streamBuffers.delete(chatId);
    if (!drop && (buf.text.length > 0 || buf.reasoning.length > 0)) {
      updateGen(chatId, (g) => ({
        ...g,
        text: g.text + buf.text,
        reasoning: g.reasoning + buf.reasoning,
      }));
    }
  }

  /** [0.6.5 D6.2] Queues a `content` or `reasoning` delta for `chatId` to apply once per frame. */
  function queueStreamDelta(chatId: number, kind: "text" | "reasoning", delta: string) {
    const scheduler = activeFrameScheduler();
    if (!scheduler) {
      updateGen(chatId, (g) =>
        kind === "text" ? { ...g, text: g.text + delta } : { ...g, reasoning: g.reasoning + delta },
      );
      return;
    }
    let buf = streamBuffers.get(chatId);
    if (!buf) {
      buf = { text: "", reasoning: "", frameId: null, scheduler };
      streamBuffers.set(chatId, buf);
    }
    if (kind === "text") buf.text += delta;
    else buf.reasoning += delta;
    if (buf.frameId === null) {
      buf.scheduler = scheduler;
      buf.frameId = scheduler.request(() => {
        const pending = streamBuffers.get(chatId);
        if (!pending) return;
        pending.frameId = null;
        flushStreamBuffer(chatId);
      });
    }
  }

  /** Applies streamed turn events. */
  function onStreamEvent(chatId: number, e: TurnStreamEvent) {
    switch (e.type) {
      case "started":
        flushStreamBuffer(chatId, true);
        void reload(chatId);
        return;
      case "step":
        updateGen(chatId, (g) => ({ ...g, step: e.step }));
        return;
      case "content":
        queueStreamDelta(chatId, "text", e.text);
        return;
      case "reasoning":
        queueStreamDelta(chatId, "reasoning", e.text);
        return;
      case "discarded":
        flushStreamBuffer(chatId, true);
        // [0.3.0 W4] Said first, so reading the reply aloud drops what it took of this attempt.
        window.dispatchEvent(new CustomEvent(REPLY_DISCARDED, { detail: chatId }));
        updateGen(chatId, (g) => ({ ...g, text: "", reasoning: "" }));
        return;
      case "messageSaved":
        // [0.6.5 D6.2] Flush any buffered deltas before handling the saved message, then fetch
        // only the newly saved messages instead of reloading the whole chat.
        flushStreamBuffer(chatId);
        void reloadIncremental(chatId).then(() => {
          updateGen(chatId, (g) => {
            const stored = new Set(
              (get().detail?.messages ?? []).flatMap((m) => (m.toolResult ? [m.toolResult.callId] : [])),
            );
            // Not the text: what came during the read is the next step's.
            return { ...g, tools: g.tools.filter((t) => !stored.has(t.callId)) };
          });
        });
        updateGen(chatId, (g) => ({ ...g, text: "", reasoning: "" }));
        return;
      case "toolStarted":
        // [0.4.0 A2] A tool from an MCP server may have a title the card has not heard of yet.
        if (e.name.includes("__") && !Object.hasOwn(useToolTitles.getState().titles, e.name)) refreshToolTitles();
        updateGen(chatId, (g) => ({
          ...g,
          tools: [
            ...g.tools,
            {
              callId: e.callId,
              name: e.name,
              arguments: e.arguments,
              recovered: e.recovered,
              status: "running",
              text: "",
              decision: null,
              durationMs: null,
              progress: "",
            },
          ],
        }));
        return;
      case "toolProgress":
        updateGen(chatId, (g) => {
          const tools = [...g.tools];
          const i = e.callId
            ? tools.findIndex((t) => t.callId === e.callId)
            : tools.map((t) => t.status).lastIndexOf("running");
          const tool = tools[i];
          if (!tool) return g;
          tools[i] = { ...tool, progress: (tool.progress + e.text).slice(-PROGRESS_LIMIT) };
          return { ...g, tools };
        });
        return;
      case "toolFinished":
        updateGen(chatId, (g) => ({
          ...g,
          tools: g.tools.map((t) =>
            t.callId === e.callId
              ? { ...t, status: e.status, text: e.text, decision: e.decision, durationMs: e.durationMs }
              : t,
          ),
        }));
        return;
      case "usage":
        updateGen(chatId, (g) => ({
          ...g,
          promptTokens: e.promptTokens,
          completionTokens: e.completionTokens,
          tokensPerSecond: e.tokensPerSecond ?? g.tokensPerSecond,
          contextUsed: e.contextUsed ?? g.contextUsed,
          nCtx: e.nCtx ?? g.nCtx,
        }));
        return;
      case "note":
        updateGen(chatId, (g) => ({
          ...g,
          // [0.0.5 memory] A summary that failed replaces the note shown while it was written.
          notes: [...(e.text === SUMMARY_FAILED_NOTE ? withoutSummarising(g.notes) : g.notes), e.text],
        }));
        return;
      case "compacted": {
        // [0.0.5 memory] What the loop did, once per kind (a stage can run several times); a
        // summary written replaces the note shown while it was written.
        const note = compactionNote(e.stage);
        updateGen(chatId, (g) => {
          const notes = e.stage === 2 ? withoutSummarising(g.notes) : g.notes;
          return { ...g, notes: notes.includes(note) ? notes : [...notes, note] };
        });
        return;
      }
      case "finished":
        flushStreamBuffer(chatId);
        if (e.message && e.status !== "error") {
          // [0.0.7 P6] Kept with its chat: shown there only, and Continue goes there.
          set({
            stoppedTurns: {
              ...get().stoppedTurns,
              [chatId]: {
                code: e.status,
                message: e.message,
                nextStep:
                  e.status === "stepCap"
                    ? "Choose Continue to let it carry on. The limit can be raised in Settings → General."
                    : "Ask the model to continue, or rephrase the request.",
                details: "",
              },
            },
          });
        }
        {
          const g = get().generation;
          const notes = g && g.chatId === chatId ? g.notes : [];
          // [0.0.7 P6] The app also says the turn ended (`turn-running`), maybe after this.
          if (get().runningTurn === chatId) set({ runningTurn: null });
          void reload(chatId).then(() => {
            if (get().generation?.chatId === chatId) {
              set({ generation: null, turnNotes: notes.length > 0 ? { chatId, notes } : null });
            }
          });
        }
        void get().refreshChats();
        return;
    }
  }

  /** Counts the picks that changed a chat's model, so a switch can tell a newer pick replaced it. */
  let picks = 0;
  /** The newest pick of each chat (by chat id): only a newer pick in its own chat replaces a
   *  switch's change of that chat; picks in other chats do not. */
  const newestPick = new Map<number, number>();
  /** The newest pick that loads a model, of any chat. `chatId` is the chat that picked it;
   *  `riders` are the chats whose own load of the same model it replaced, which now wait on
   *  this one; `keep` is set when it ends: true when it loaded (or failed with the error
   *  shown), false when it was cancelled or replaced. */
  let newestLoad: LoadPick | null = null;
  /** For each chat with a switch that has not ended (loaded, or put back): the model it had
   *  before the first of them, which a Cancel puts back even after newer picks. */
  const beforeSwitch = new Map<number, string | null>();
  const notePick = (chatId: number | null): number => {
    picks += 1;
    if (chatId !== null) newestPick.set(chatId, picks);
    return picks;
  };
  /** Gives chat `chatId` back the model it had (`before`) after its switch to `modelRef` was
   *  cancelled, whether the chat is open or not, unless it was given another model since. */
  const restoreModel = async (chatId: number, modelRef: string, before: string) => {
    const saved = await ipc.getChat(chatId);
    if (saved.chat.modelRef !== modelRef) return;
    await ipc.setChatModel(chatId, before);
    if (get().activeChatId === chatId) await get().openChat(chatId);
  };
  /** Ends the switches of `chats` to `modelRef`: each keeps it, or (`keep` false) goes back to
   *  the model it had before its first switch. A chat whose newer pick replaced its switch is
   *  left to that pick. */
  const endSwitches = async (chats: SwitchOf[], modelRef: string, keep: boolean) => {
    for (const { chatId, pick } of chats) {
      if (newestPick.get(chatId) !== pick) continue;
      const before = beforeSwitch.get(chatId) ?? null;
      beforeSwitch.delete(chatId);
      if (!keep && before !== null) await restoreModel(chatId, modelRef, before);
    }
  };
  /** Gives the open chat `modelRef`, or with no chat open makes a new chat on it, and opens
   *  that chat. Returns the chat that has the model (null when none is open and `modelRef` is
   *  null). */
  const giveChatModel = async (modelRef: string | null): Promise<number | null> => {
    const chatId = get().activeChatId;
    if (chatId === null) {
      // No chat is open: the model needs one to belong to, or picking it shows nothing.
      if (modelRef === null) return null;
      const chat = await ipc.createChat(modelRef);
      await get().refreshChats();
      await get().openChat(chat.id);
      // [0.3.0 F3] What was written in the message box before the chat had an id is its draft.
      adoptNewChatDraft(chat.id);
      return chat.id;
    }
    await ipc.setChatModel(chatId, modelRef);
    await get().openChat(chatId);
    return chatId;
  };

  /** [0.5.0 A6] Reads the chat list: the chats a search finds, or the most recent of them up to
   *  the limit when no search is typed, and how many chats there are in all (for the search box).
   *  `patch` raises a limit, and the store takes it together with the answer, and not before: *Show
   *  older chats* raises the number of chats the list asks for that way, because the row at the
   *  list's end shows while the list is as long as that number, and a number that rose at the press
   *  would take the row (and the focus on it) off the page until the older chats came. Of two reads
   *  that cross, the newer one is kept. When the chats cannot be read, nothing changes and this
   *  rejects.
   *  [1.1.0 V2] While the list shows the archived chats it reads those too, into `archivedChats`:
   *  the two sides are kept apart, so a late answer for one never shows as the other. */
  const readChats = async (patch: Partial<Pick<AppState, "chatLimit" | "archivedLimit">> = {}): Promise<void> => {
    const { chatLimit, archivedLimit, showArchived } = { ...get(), ...patch };
    const q = get().search.trim();
    const read = ++chatsRead;
    // A search asks for its text alone (the app answers with at most 500 chats, as before).
    const [chats, chatTotal, archivedChats] = await Promise.all([
      q.length > 0 ? ipc.listChats(q) : ipc.listChats(null, chatLimit),
      readChatTotal(),
      showArchived
        ? q.length > 0
          ? ipc.listChats(q, undefined, undefined, true)
          : ipc.listChats(null, archivedLimit, undefined, true)
        : null,
    ]);
    if (read === chatsRead) set({ chats, chatTotal, ...(archivedChats ? { archivedChats } : {}), ...patch });
  };

  return {
    chats: [],
    chatLimit: CHATS_AT_FIRST,
    chatTotal: null,
    showArchived: false,
    archivedChats: null,
    archivedLimit: CHATS_AT_FIRST,
    archivedTotal: null,
    search: "",
    activeChatId: null,
    detail: null,
    runtime: null,
    modelOptions: [],
    generation: null,
    turnNotes: null,
    stoppedTurns: {},
    runningTurn: null,
    carrying: null,
    toolsRefused: [],
    error: null,
    workbench: { open: false, tab: "artifacts" },
    openWorkbench: (tab) => set({ workbench: { open: true, tab: tab ?? get().workbench.tab } }),
    closeWorkbench: () => set({ workbench: { ...get().workbench, open: false } }),
    approvals: [],

    setSearch: (q) => {
      set({ search: q });
      // A search that could not be read is said, never dropped: the list stays as it was.
      get()
        .refreshChats()
        .catch((err: unknown) => set({ error: toErrorInfo(err) }));
    },

    refreshChats: () => readChats(),

    loadOlderChats: () =>
      readChats(
        get().showArchived
          ? { archivedLimit: get().archivedLimit + CHATS_MORE }
          : { chatLimit: get().chatLimit + CHATS_MORE },
      ),

    setShowArchived: (on) => {
      if (on === get().showArchived) return;
      set({ showArchived: on, archivedChats: null });
      get()
        .refreshChats()
        .catch((err: unknown) => set({ error: toErrorInfo(err) }));
    },

    setChatArchived: async (chatId, archived) => {
      await ipc.setChatArchived(chatId, archived);
      const detail = get().detail;
      if (detail?.chat.id === chatId) set({ detail: { ...detail, chat: { ...detail.chat, archived } } });
      await get().refreshChats();
    },

    refreshArchivedTotal: async () => {
      const read = ++archivedCounted;
      try {
        const total = await ipc.countChats(true);
        if (read === archivedCounted && typeof total === "number") set({ archivedTotal: total });
      } catch {
        // The last number stays.
      }
    },

    openChat: async (chatId) => {
      const read = ++chatOpen;
      if (chatId === null) {
        set({ activeChatId: null, detail: null });
        return;
      }
      const detail = await ipc.getChat(chatId);
      if (read !== chatOpen) return;
      const before = get().activeChatId;
      set({ activeChatId: chatId, detail });
      // [1.1.0 V2] A chat the person goes to that is not archived is not in the archived view (New
      // chat, a new chat of a project): the list shows the chats again.
      if (chatId !== before && !detail.chat.archived) get().setShowArchived(false);
      // [0.4.0 A2] The cards of this chat's tool calls name MCP tools by their servers' titles.
      refreshToolTitles();
    },

    newChat: async () => {
      // [0.3.0 F3] From the first screen (no chat open), the new chat is the one the message
      // box was written for: it takes that draft. Made from another chat, it starts empty.
      const fromFirstScreen = get().activeChatId === null;
      const chat = await ipc.createChat(newChatModel(get()));
      await get().refreshChats();
      await get().openChat(chat.id);
      if (fromFirstScreen) adoptNewChatDraft(chat.id);
    },

    renameChat: async (chatId, title) => {
      await ipc.renameChat(chatId, title);
      await get().refreshChats();
      if (get().activeChatId === chatId) await get().openChat(chatId);
    },

    setChatPinned: async (chatId, pinned) => {
      await ipc.setChatPinned(chatId, pinned);
      await get().refreshChats();
    },

    deleteChat: async (chatId) => {
      await ipc.deleteChat(chatId);
      flushStreamBuffer(chatId, true);
      newestPick.delete(chatId);
      beforeSwitch.delete(chatId);
      // [0.3.0 F3] What was written in its message box goes with it.
      dropDraft(chatId);
      set({ stoppedTurns: withoutChat(get().stoppedTurns, chatId) });
      if (get().activeChatId === chatId) set({ activeChatId: null, detail: null });
      await get().refreshChats();
    },

    send: async (text, parentId, images, documents, mentions, copyAttachments, mcpItems) => {
      // [0.0.7 P6a review] The app writes one reply at a time: while one runs (also one this
      // window did not start), a send would only be refused, and must leave that reply's view,
      // its chat's notice and the error line as they are.
      if (turnChatId(get()) !== null) return false;
      let chatId = get().activeChatId;
      if (chatId === null) {
        try {
          await get().newChat();
        } catch (err) {
          // [0.3.0 F3] No chat to send in: nothing was sent, and the reason is shown.
          set({ error: toErrorInfo(err) });
          return false;
        }
        chatId = get().activeChatId;
      }
      if (chatId === null || turnChatId(get()) !== null) return false;
      const parent = parentId === undefined ? lastMessageId(get().detail) : parentId;
      const generation = newGeneration(chatId, sinceNow(get().detail, chatId));
      // [0.3.0 F3] The chat's notice about its last turn (with Continue) goes when the next
      // message is sent; a message the app refuses was not sent, so the notice comes back.
      const notice = get().stoppedTurns[chatId];
      // [0.3.0 F3] The newest message the chat has now (a chat made a moment ago has none), to
      // tell afterwards whether a call that failed had stored the message (`keptAllTheSame`).
      // Not known when the chat on screen is not this one: such a failure counts as a refusal.
      const known = get().detail?.chat.id === chatId;
      const newest = newestMessageId(get().detail);
      set({
        generation,
        turnNotes: null,
        stoppedTurns: withoutChat(get().stoppedTurns, chatId),
        error: null,
      });
      const id = chatId;
      // [0.3.0 F3] The call to the app ends when the whole reply is written. The message is
      // taken long before: when the app has checked and stored it and says the reply started.
      // Until then it can still be refused, with nothing stored.
      return new Promise<boolean>((taken) => {
        let started = false;
        const run = async () => {
          try {
            await ipc.sendMessage(
              { chatId: id, text, parentId: parent, images, documents, mentions, copyAttachments, mcpItems },
              (e) => {
                if (e.type === "started") {
                  started = true;
                  taken(true);
                }
                onStreamEvent(id, e);
              },
            );
            taken(true);
          } catch (err) {
            const error = toErrorInfo(err);
            // The message may be in the chat although the call failed before the reply started.
            const kept = started || !known ? null : await keptAllTheSame(id, newest);
            if (kept === null) {
              rejected(id, generation, error, notice, started);
              taken(false);
              return;
            }
            // It is: the chat shows it (when it is still the open chat), the error says why no
            // reply came, and the chat's notice offers to ask for the reply again. The message
            // counts as taken, so the box that sent it empties and it is not sent twice.
            flushStreamBuffer(id, true);
            set({
              ...(get().generation === generation ? { generation: null } : {}),
              ...(get().activeChatId === id ? { detail: kept } : {}),
              stoppedTurns: { ...get().stoppedTurns, [id]: noReplyNotice() },
              error,
            });
            // The list shows a new chat's title and the chat's place by its last message.
            get()
              .refreshChats()
              .catch(() => undefined);
            taken(true);
          }
        };
        void run();
      });
    },

    regenerate: async (messageId) => {
      const chatId = get().activeChatId;
      // [0.0.7 P6a review] As for `send`: nothing while a reply runs.
      if (chatId === null || turnChatId(get()) !== null) return;
      const generation = newGeneration(chatId, sinceNow(get().detail, chatId));
      // [0.3.0 F3] As for `send`: a request the app refuses puts the chat's notice back.
      const notice = get().stoppedTurns[chatId];
      set({
        generation,
        turnNotes: null,
        stoppedTurns: withoutChat(get().stoppedTurns, chatId),
        error: null,
      });
      let started = false;
      try {
        await ipc.regenerate(chatId, messageId, (e) => {
          if (e.type === "started") started = true;
          onStreamEvent(chatId, e);
        });
      } catch (err) {
        rejected(chatId, generation, toErrorInfo(err), notice, started);
      }
    },

    continueTurn: async (chatId) => {
      // The notice is shown in its own chat only; never send the message to another one.
      const detail = get().detail;
      if (get().activeChatId !== chatId || detail?.chat.id !== chatId) return;
      // [0.3.0 F3] The app kept the chat's last message but never started the reply to it:
      // Continue asks for that reply. Nothing more is sent, so trying again while the reason
      // is still there adds no message to the chat.
      const last = detail.messages[detail.messages.length - 1];
      if (get().stoppedTurns[chatId]?.code === NO_REPLY && last?.role === "user") {
        await get().regenerate(last.id);
        return;
      }
      await get().send(CONTINUE_MESSAGE);
    },

    continueInNewChat: async (chatId) => {
      if (get().carrying !== null || turnChatId(get()) !== null) return;
      set({ carrying: chatId, error: null });
      try {
        const chat = await ipc.continueInNewChat(chatId);
        await get().refreshChats();
        await get().openChat(chat.id);
        window.dispatchEvent(new Event("app:focus-input"));
      } catch (err) {
        const e = toErrorInfo(err);
        // The Stop button: said by the chat going quiet, not by an error.
        if (e.code !== "cancelled") set({ error: e });
      } finally {
        set({ carrying: null });
      }
    },

    forkChat: async (chatId, upToMessageId) => {
      if (get().carrying !== null || turnChatId(get()) !== null) return;
      set({ error: null });
      try {
        const chat = await ipc.forkChat(chatId, upToMessageId);
        await get().refreshChats();
        await get().openChat(chat.id);
        window.dispatchEvent(new Event("app:focus-input"));
      } catch (err) {
        set({ error: toErrorInfo(err) });
      }
    },

    dismissStoppedTurn: (chatId) => set({ stoppedTurns: withoutChat(get().stoppedTurns, chatId) }),

    stop: async (chatId) => {
      // [0.3.0 W4] Stop also stops reading the reply aloud, at once.
      window.dispatchEvent(new CustomEvent(REPLY_STOP, { detail: chatId ?? null }));
      try {
        await ipc.stopGeneration(chatId ?? null);
      } catch (err) {
        // [0.3.0 F3] The reply goes on: say why instead of nothing.
        set({ error: toErrorInfo(err) });
      }
    },

    setRunningTurn: (chatId) => {
      const before = get().runningTurn;
      set({ runningTurn: chatId });
      // A reply this window did not start (it went on while the window reloaded) sends this
      // window no events: its chat is read again when it ends.
      if (before !== null && before !== chatId && get().generation?.chatId !== before) {
        void reload(before);
        get()
          .refreshChats()
          .catch(() => undefined);
      }
    },

    setToolsRefused: (models) => set({ toolsRefused: models }),

    forgetToolsRefusal: async (modelRef) => {
      try {
        await ipc.toolsRefusalForget(modelRef);
      } catch (err) {
        set({ error: toErrorInfo(err) });
        return false;
      }
      // The app also says the list changed (`tools-refusal-changed`); this is that same change, so
      // the line goes even if that word is late.
      set({ toolsRefused: get().toolsRefused.filter((ref) => ref !== modelRef) });
      return true;
    },

    switchBranch: async (messageId) => {
      const chatId = get().activeChatId;
      if (chatId === null) return;
      await ipc.switchBranch(chatId, messageId);
      await get().openChat(chatId);
    },

    setRuntime: (s) => set({ runtime: s }),

    refreshModelOptions: async () => {
      // [0.0.6 item 8] The open chat's own model file is listed the way the chat names it (a
      // link, a mapped drive). Of two reads that cross, the newer one is kept.
      const read = ++modelOptionsRead;
      const modelOptions = await ipc.listModelOptions(get().detail?.chat.modelRef ?? null);
      if (read === modelOptionsRead) set({ modelOptions });
    },

    setChatModel: async (modelRef) => {
      await giveChatModel(modelRef);
    },

    pickModel: async (modelRef, opts) => {
      try {
        const path = modelRef.startsWith("local:") ? modelRef.slice(6) : null;
        const runtime = get().runtime;
        // An endpoint, or the local model already loaded (or loading): nothing to load. Its
        // changed settings wait for Apply and restart (D3).
        if (path === null || isLoadedNow(runtime, path)) {
          const chatId = get().activeChatId;
          // Whether the switch that waits is this chat's own newest pick (not one that another
          // chat's load of the same model took over).
          const own =
            chatId !== null &&
            newestLoad !== null &&
            newestLoad.keep === undefined &&
            newestLoad.chatId === chatId &&
            newestPick.get(chatId) === newestLoad.pick;
          notePick(chatId);
          if (chatId !== null) beforeSwitch.delete(chatId);
          // While a switch to another model waits, picking the loaded model again (in any
          // chat) or an endpoint in the chat whose switch it is cancels the wait: the loaded
          // model stays, and each other chat that waited for that switch goes back to the
          // model it had before (which can be an endpoint).
          if (useWaiting.getState().kind === "switch" && (path !== null || own)) await ipc.cancelPendingReload();
          await get().setChatModel(modelRef);
          opts?.onChatSet?.();
          return;
        }
        const answer = await askBeforeChange(runtime);
        if (answer === null) return;
        const opened = get().activeChatId;
        const open = get().detail;
        const pick = notePick(opened);
        // With no chat open, the pick makes a new chat on the model, and the switch is that
        // chat's: a pick in it (an endpoint too) replaces the switch as in any other chat.
        const chatId = await giveChatModel(modelRef);
        if (opened === null && chatId !== null && !newestPick.has(chatId)) newestPick.set(chatId, pick);
        opts?.onChatSet?.();
        // The model a Cancel puts back: the one the chat had before its first switch that has
        // not ended, so after b and then c (or b twice) it goes back past both. A chat the pick
        // made had no model before it, so it keeps this one (as a chat that had no model does).
        if (opened !== null && !beforeSwitch.has(opened)) {
          beforeSwitch.set(opened, open?.chat.id === opened ? open.chat.modelRef : null);
        }
        const load: LoadPick = { pick, path, chatId, riders: [] };
        newestLoad = load;
        const switches = (): SwitchOf[] => [...(chatId !== null ? [{ chatId, pick }] : []), ...load.riders];
        let done: boolean;
        try {
          done = await runChange(
            "switch",
            answer.whenIdle,
            () => ipc.loadLocalModel(path, null, backendWhenIdle(answer)),
            path,
          );
        } catch (err) {
          // A load that failed (its error is shown) leaves its chats on the model they picked.
          load.keep = true;
          await endSwitches(switches(), modelRef, true);
          throw err;
        }
        load.keep = done;
        // A switch that was cancelled changes nothing, whether the user asked it to wait or
        // the backend waited on its own (no question was asked), and whether its chat is open
        // or not: the chat goes back to the model it had before its first switch, unless a
        // newer pick in that chat replaced this one (that pick decides) or it was given
        // another model since. When a newer load of the same model replaced this one (a pick
        // in another chat, or a pick of that model again), this chat and those that waited on
        // this load wait on the newer one and end with it: they keep the model if it loads.
        const newer: LoadPick | null = newestLoad;
        if (!done && newer !== null && newer !== load && newer.path === path && newer.keep === undefined) {
          newer.riders.push(...switches());
        } else {
          const keep = done || (newer !== null && newer !== load && newer.path === path && newer.keep === true);
          await endSwitches(switches(), modelRef, keep);
        }
        await get().refreshModelOptions();
      } catch (err) {
        set({ error: toErrorInfo(err) });
      }
    },

    openModelFile: async () => {
      try {
        const picked = await openFileDialog({
          multiple: false,
          directory: false,
          filters: [{ name: "GGUF model", extensions: ["gguf"] }],
        });
        if (typeof picked === "string") await get().pickModel(`local:${picked}`);
      } catch (err) {
        set({ error: toErrorInfo(err) });
      }
    },

    setSystemPrompt: async (prompt) => {
      const chatId = get().activeChatId;
      if (chatId === null) return;
      await ipc.setSystemPrompt(chatId, prompt);
      await get().openChat(chatId);
    },

    showError: (e) => set({ error: e }),

    addApproval: (r) => set({ approvals: [...get().approvals.filter((a) => a.id !== r.id), r] }),
    removeApproval: (id) => set({ approvals: get().approvals.filter((a) => a.id !== id) }),
    decideApproval: async (id, decision, note) => {
      try {
        await ipc.resolveApproval(id, decision, note);
      } catch (err) {
        set({ error: toErrorInfo(err) });
      }
      get().removeApproval(id);
    },
  };
});

/** [0.0.6 item 8] The `download-progress` listener: a finished download (every file of it
 *  done) is a new model "On this computer", so the chat's model list is read again then, not
 *  only when its menu opens. Returns the function that stops listening; outside the app it
 *  listens to nothing. */
export function refreshModelsAfterDownloads(): Promise<() => void> {
  if (!ipc.isTauri()) return Promise.resolve(() => undefined);
  return ipc.onDownloadProgress((g) => {
    if (g.status === "done") useApp.getState().refreshModelOptions().catch(() => undefined);
  });
}

/** [0.0.7 P6] Follows which chat's reply the app is writing: its `turn-running` event, and
 *  once, what it is writing now (a window that reloaded while a reply ran hears nothing more
 *  from that reply). Returns the function that stops following; outside the app it follows
 *  nothing. */
export function followRunningTurn(): () => void {
  if (!ipc.isTauri()) return () => undefined;
  let heard = false;
  // [0.0.7 P6a review] Set when following stops. React's development mode starts every effect,
  // stops it and starts it again: the follower it stopped could still be answered (or, until
  // its listener is removed, hear an event) after a newer event, and showed a reply running
  // that had ended, with the message box off and Stop doing nothing until a reload.
  let stopped = false;
  const stopListening = listenInEffect(async () => {
    const unlisten = await ipc.onTurnRunning((chatId) => {
      if (stopped) return;
      heard = true;
      useApp.getState().setRunningTurn(chatId);
    });
    // Asked once listening has started, so nothing said in between is missed; what is heard
    // while the answer is on its way is newer than it.
    if (!stopped) {
      ipc
        .runningTurn()
        .then((chatId) => {
          if (!heard && !stopped) useApp.getState().setRunningTurn(chatId);
        })
        .catch(() => undefined);
    }
    return unlisten;
  });
  return () => {
    stopped = true;
    stopListening();
  };
}

/** [0.5.0 A7] Follows which models' servers turned the tools of connected servers down: the list
 *  once (a window that reloaded missed what was said before it), and the list the app sends in its
 *  `tools-refusal-changed` event each time it changes. A list that cannot be read leaves the line
 *  out; the app keeps to its own tools for those models all the same. Returns the function that
 *  stops following; outside the app it follows nothing. */
export function followToolsRefused(): () => void {
  if (!ipc.isTauri()) return () => undefined;
  let heard = false;
  // As `followRunningTurn`: React's development mode starts every effect, stops it and starts it
  // again, and the follower it stopped must not apply a late answer.
  let stopped = false;
  const stopListening = listenInEffect(async () => {
    const unlisten = await ipc.onToolsRefusalChanged((models) => {
      if (stopped) return;
      heard = true;
      useApp.getState().setToolsRefused(models);
    });
    // Asked once listening has started, so nothing said in between is missed; what is heard while
    // the answer is on its way is newer than it.
    if (!stopped) {
      ipc
        .toolsRefusedModels()
        .then((models) => {
          if (!heard && !stopped) useApp.getState().setToolsRefused(models);
        })
        .catch(() => undefined);
    }
    return unlisten;
  });
  return () => {
    stopped = true;
    stopListening();
  };
}

/** [0.0.7 P6] Follows the approval cards: their `approval-request` and `approval-closed`
 *  events and, once both listen, the cards waiting now. A window that reloaded while a card
 *  waited heard its request before it reloaded, so the reply waited until Stop. A card closed
 *  while the answer is on its way stays closed. Returns the function that stops following;
 *  outside the app it follows nothing. */
export function followApprovals(): () => void {
  if (!ipc.isTauri()) return () => undefined;
  const closed = new Set<string>();
  let listening = 0;
  let stopped = false;
  const readWaiting = () => {
    Promise.resolve()
      .then(() => ipc.pendingApprovals())
      .then((cards) => {
        if (stopped) return;
        const { approvals, addApproval } = useApp.getState();
        for (const card of cards) {
          if (!closed.has(card.id) && !approvals.some((a) => a.id === card.id)) addApproval(card);
        }
      })
      .catch(() => undefined);
  };
  // Asked once both listen, so no card shown or closed in between is missed.
  const started = (unlisten: () => void) => {
    listening += 1;
    if (listening === 2 && !stopped) readWaiting();
    return unlisten;
  };
  const offs = [
    listenInEffect(async () => started(await ipc.onApprovalRequest((r) => useApp.getState().addApproval(r)))),
    listenInEffect(async () =>
      started(
        await ipc.onApprovalClosed((id) => {
          closed.add(id);
          useApp.getState().removeApproval(id);
        }),
      ),
    ),
  ];
  return () => {
    stopped = true;
    offs.forEach((off) => off());
  };
}
