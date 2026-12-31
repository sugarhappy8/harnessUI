import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { DropdownMenu } from "radix-ui";
import { Archive, ArchiveRestore, ArrowDown, Brain, CalendarClock, Check, ChevronDown, ChevronRight, Download, FolderKanban, PanelLeft, Search } from "lucide-react";
import { focusInputIfLost } from "../lib/focusInput";
import * as ipc from "../lib/ipc";
import { isMac } from "../lib/shortcut";
import {
  ARCHIVE_WORDS,
  CANT_OPEN,
  CHAT_WORDS,
  COMPOSER_WORDS,
  EMPTY,
  EXPORT_WORDS,
  IDLE_UNLOAD_WORDS,
  PROJECT_WORDS,
  SCHEDULES,
  THINKING_HEADER,
  retryCanWork,
  switchWaitingReason,
} from "../lib/words";
import { NO_REPLY, useApp, toErrorInfo, turnChatId } from "../store/app";
import { useCompareAnswers } from "../store/compareAnswers";
import { useProjects } from "../store/projects";
import { followReplies } from "../store/readAloud";
import { changeWaits, holdsModel, isLoadedNow, switchingTo, useWaiting } from "../store/modelChange";
import { MessageItem } from "./MessageItem";
import { move, MOTION, wantsStill } from "../lib/motion";
import { Composer } from "./Composer";
import type { ChatFix } from "./talk/TalkPanel";
import { ModelPicker } from "./ModelPicker";
import { CloudMark } from "./CloudMark";
import { ComputerChip } from "./connect/ComputerChip";
import { RuntimeIndicator } from "./RuntimeIndicator";
import { UsageLine } from "./UsageLine";
import { MEMORY_ERRORS, MemoryErrorActions, ModelSettingsAction } from "./MemoryErrorActions";
import { ModelGate, gateFailed, gateShows } from "./ModelGate";
import { ToolsRefusedLine } from "./ToolsRefusedLine";
import { SystemPromptDialog } from "./SystemPromptDialog";
import { ExportChatDialog } from "./ExportChatDialog";
import { CompareAnswers } from "./CompareAnswers";
import { RepeatDialog } from "./RepeatDialog";
import { ErrorBanner } from "./ErrorBanner";
import { ToolCallCard, type ToolCallView } from "./ToolCallCard";
import { ToolGroup } from "./ToolGroup";
import { ToolsPanel } from "./ToolsPanel";
import { Changing } from "./light/Changing";
import { ApprovalModeMenu } from "./AllowAllButton";
import { FolderChip, visiblePath } from "./FolderChip";
import { ApprovalCard } from "./ApprovalCard";
import { LiveReadAloud } from "./ReadAloudButton";
import { EmptyFoot, EmptyState } from "./EmptyState";
import { Starters } from "./Starters";
import { CARD_BUTTON } from "./studio/styles";
import { FOCUS_RING, HEADER_CONTROL, SECTION_BAR } from "./ui/styles";
import { Tip } from "./ui/Tip";
import { INPUT_DELAY_MS } from "../lib/useInputDelay";
import { usePageVisible, usePoll } from "../lib/usePoll";
import type { MessageDto, ModelBusy, ToolResultDto } from "../lib/types";
import { changesToReplace, type Replaced } from "../lib/replyChanges";
import { useWide } from "../lib/useWide";
import { useChatMode } from "../lib/approvalMode";
import { HeaderMoreMenu, MORE_MENU_ITEM, THINKING_MENU_OPTIONS } from "./HeaderMoreMenu";
import { CHAT_COLUMN } from "./chatStyles";
import { setThinkingLevel, thinkingLevelWord, thinkingMenuKey } from "./chatThinking";
import { toolsJustRun, waitLine } from "../lib/waitWords";
import { drawsMessage, stepPart, toolRuns } from "../lib/toolGroups";
import { AgainDialog } from "./ReplyChanges";
import {
  ContextMeter,
  LiveReply,
  ReplyAuthor,
  ReplyChangesUnder,
  SummaryDivider,
  contextMeterTitle,
  replyModelName,
  summaryDividerAfter,
} from "./chat/ChatParts";
import { ChatFindBar } from "./chat/ChatFindBar";
import { findMatchingMessageIds, nextMatchIndex } from "./chat/chatFind";

export { ContextMeter, SummaryDivider, contextMeterTitle, replyModelName, summaryDividerAfter };

// The chat's page since 0.3.0 Task C2: the section's grey page (`studio-page` on the root, as
// Studio's and Voice's), with the faint glow of the accent behind the messages. The messages,
// the notices above the message box and the box itself share one column (`CHAT_COLUMN`, 45rem);
// the messages of different turns are `space-y-5` apart, and the steps of one reply follow each
// other closely.

/** [0.5.0 A5] What the chat's hidden status line says when this chat's own reply ends, by the
 *  newest reply's own status and error: it stopped, it was cut off part-way (A3), it failed with
 *  these words, or it finished. Nothing for a chat with no reply, and nothing for a reply the chat
 *  still holds as being written: its end is not stored yet, so it is not said. */
function replyEndWords(newest: MessageDto | undefined): string {
  if (!newest || newest.status === "streaming") return "";
  if (newest.status === "stopped") return CHAT_WORDS.statusStopped;
  if (newest.error?.code === "cut_off") return CHAT_WORDS.statusCutOff;
  if (newest.error) return CHAT_WORDS.statusError(newest.error.message);
  return CHAT_WORDS.statusFinished;
}

/** [0.3.0 C2] Whether the shown message `i` is a step of the reply the message above it began:
 *  a reply that calls tools is stored as one message for each of its steps. */
function continuesReply(shown: MessageDto[], i: number): boolean {
  return shown[i]?.role === "assistant" && shown[i - 1]?.role === "assistant";
}

/** [0.3.0 C2] How such a step follows the one above it: closely, the turns' own gap taken back. */
const CONTINUES = " -mt-4.5";

/** A row that is laid out also where it is not seen (`.message-row` in styles.css). */
const DRAWN_ROW = { contentVisibility: "visible" } as const;

/** [0.3.0 C4] The header's own buttons, in the look every control of the header shares
 *  (`HEADER_CONTROL`: quiet ghost buttons, and only a control that holds a state shows it: here a
 *  level the person picked instead of the model's own setting). */
const THINKING_BUTTON = `${HEADER_CONTROL} border border-transparent px-1.5 data-picked:border-border data-picked:bg-surface data-picked:text-fg data-picked:shadow-soft data-picked:hover:border-border-strong`;
/** [WW5 Q-1] Show chats, at the start of the bar while the chat list is folded: a bare icon. */
const SHOW_CHATS_BUTTON = `${HEADER_CONTROL} w-7 justify-center`;

/** [0.0.5 memory] The Model settings button moved to MemoryErrorActions (0.4.0 A3). */
export { ModelSettingsAction };

/** Messages rendered at first in a long chat. */
const RECENT_MESSAGES = 80;

/** [0.3.0 F2] Who uses the loaded model, for "The model changes when the reply ends": asked
 *  every 1.5 seconds while a switch to the chat's model waits, as the header's waiting line asks. */
const readBusy = () => ipc.modelBusy();
const busyDelay = () => 1500;

/** The chat. `chatListFolded`: the chat list is folded away (Ctrl/⌘ B, or by the Panel in a narrow
 *  window), so the top bar starts with Show chats, which calls `onShowChatList` (Task WW5). */
export function ChatView(
  props: { chatListFolded?: boolean; onShowChatList?: () => void; showingClosesPanel?: boolean } = {},
) {
  const {
    detail,
    generation,
    turnNotes,
    runtime,
    error,
    send,
    regenerate,
    stop,
    switchBranch,
    setSystemPrompt,
    showError,
    approvals,
    decideApproval,
    openChat,
    workbench,
    openWorkbench,
    closeWorkbench,
    chats,
    runningTurn,
    stoppedTurns,
    continueTurn,
    dismissStoppedTurn,
    pickModel,
    forkChat,
    setChatArchived,
  } = useApp();
  // A change of what is loaded that waits, and the model a switch loads while its call runs.
  const waiting = useWaiting((s) => s.change);
  const switchPath = useWaiting((s) => s.path);
  const visible = usePageVisible();
  const [promptOpen, setPromptOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [repeatOpen, setRepeatOpen] = useState(false);
  const projects = useProjects((s) => s.projects);
  const activeProject =
    detail?.chat.projectId != null ? (projects.find((p) => p.id === detail.chat.projectId) ?? null) : null;
  // [0.6.5 B14.2] Composer's "+" menu and "/" list open the instructions dialog via this event.
  useEffect(() => {
    const onOpenInstructions = (event: Event) => {
      const targetId = (event as CustomEvent<unknown>).detail;
      if (detail && (targetId === detail.chat.id || targetId == null)) {
        setPromptOpen(true);
      }
    };
    window.addEventListener("app:open-chat-instructions", onOpenInstructions);
    return () => window.removeEventListener("app:open-chat-instructions", onOpenInstructions);
  }, [detail]);
  // [0.3.0 W4] Reading aloud follows the chat: the reply being written, with *Read replies
  // aloud* on, and what stops reading (a new send, Stop, another chat, leaving the chat).
  useEffect(() => followReplies(), []);
  // Long chats render their latest messages; earlier ones on request.
  const [earlier, setEarlier] = useState<{ chatId: number | null; count: number }>({ chatId: null, count: 0 });
  const scrollerRef = useRef<HTMLDivElement>(null);
  // Follow new text only while the reader is at the bottom; scrolling up to read stops it.
  const pinnedRef = useRef(true);
  const [pinned, setPinned] = useState(true);
  // [0.0.7 P6] The chat whose reply is being written (the app writes one at a time; also one
  // this window did not start). Nothing new can start meanwhile (`busy`); Stop belongs to
  // that chat (`busyHere`), and any other chat names it instead (`elsewhere`).
  const turnChat = turnChatId({ generation, runningTurn });
  const busy = turnChat !== null;
  const busyHere = detail !== null && turnChat === detail.chat.id;
  const elsewhere = turnChat !== null && !busyHere ? turnChat : null;
  const messages = useMemo(
    () => (detail?.messages ?? []).filter((m) => m.role === "user" || m.role === "assistant"),
    [detail],
  );
  // Tool results by call id, shown inside the card of the call that asked for them.
  const results = useMemo(() => {
    const map = new Map<string, ToolResultDto>();
    for (const m of detail?.messages ?? []) if (m.toolResult) map.set(m.toolResult.callId, m.toolResult);
    return map;
  }, [detail]);
  const lastAssistantId = [...messages].reverse().find((m) => m.role === "assistant")?.id;
  const chatKey = detail?.chat.id ?? null;
  // [1.1.0 V4] The command palette's Export chat… and Repeat on a schedule… open the same dialogs
  // as More does, for the chat the palette was opened on.
  useEffect(() => {
    const isHere = (event: Event) => chatKey !== null && (event as CustomEvent<unknown>).detail === chatKey;
    const onExport = (event: Event) => {
      if (isHere(event)) setExportOpen(true);
    };
    const onRepeat = (event: Event) => {
      if (isHere(event)) setRepeatOpen(true);
    };
    window.addEventListener("app:export-chat", onExport);
    window.addEventListener("app:repeat-chat", onRepeat);
    return () => {
      window.removeEventListener("app:export-chat", onExport);
      window.removeEventListener("app:repeat-chat", onRepeat);
    };
  }, [chatKey]);
  const extra = earlier.chatId === chatKey ? earlier.count : 0;
  // In-chat Find (Ctrl+F / Cmd+F) state, cleared whenever switching conversations.
  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [findIndex, setFindIndex] = useState(0);
  const [findChatKey, setFindChatKey] = useState<number | null>(chatKey);
  const findInputRef = useRef<HTMLInputElement>(null);
  if (findChatKey !== chatKey) {
    setFindChatKey(chatKey);
    if (findOpen) setFindOpen(false);
    if (findQuery) setFindQuery("");
    if (findIndex !== 0) setFindIndex(0);
  }
  const hasFindableMessages = detail !== null && messages.length > 0;
  useEffect(() => {
    const onFind = () => {
      if (!hasFindableMessages) return;
      setFindOpen(true);
      requestAnimationFrame(() => {
        findInputRef.current?.focus();
        findInputRef.current?.select();
      });
    };
    window.addEventListener("app:find-in-chat", onFind);
    return () => window.removeEventListener("app:find-in-chat", onFind);
  }, [hasFindableMessages]);
  const matchIds = useMemo(
    () => (findOpen ? findMatchingMessageIds(messages, findQuery) : []),
    [findOpen, messages, findQuery],
  );
  const matchSet = useMemo(() => new Set(matchIds), [matchIds]);
  const activeFindIndex = matchIds.length > 0 ? Math.min(findIndex, matchIds.length - 1) : 0;
  const activeMatchId = matchIds.length > 0 ? matchIds[activeFindIndex]! : null;
  const activeMatchPos = activeMatchId !== null ? messages.findIndex((m) => m.id === activeMatchId) : -1;
  const findExtra =
    findOpen && activeMatchPos >= 0
      ? Math.max(0, messages.length - RECENT_MESSAGES - activeMatchPos)
      : 0;
  // What Find showed stays: closing it, or a word with no match, must not take away the message
  // the reader was brought to.
  if (findExtra > extra && findChatKey === chatKey) setEarlier({ chatId: chatKey, count: findExtra });
  const hidden = Math.max(0, messages.length - RECENT_MESSAGES - Math.max(extra, findExtra));
  const shown = messages.slice(hidden);
  const openFind = useCallback(() => {
    if (!hasFindableMessages) return;
    setFindOpen(true);
    requestAnimationFrame(() => {
      findInputRef.current?.focus();
      findInputRef.current?.select();
    });
  }, [hasFindableMessages]);
  const closeFind = useCallback(() => {
    setFindOpen(false);
    setFindQuery("");
    setFindIndex(0);
  }, []);
  const stepFind = useCallback(
    (delta: 1 | -1) => {
      if (matchIds.length === 0) return;
      setFindIndex((cur) => nextMatchIndex(cur, matchIds.length, delta));
    },
    [matchIds.length],
  );
  const live = generation && detail && generation.chatId === detail.chat.id ? generation : null;
  // [0.3.0 C2] The reply being written goes on from its steps already stored (the chat's last
  // message is the model's): it follows them under the reply's one line. [WW2, R1-4] Only steps
  // stored since this turn began are its own: until then the chat can still end with the reply
  // Regenerate replaces, or the last turn's, and the reply being written is a reply of its own.
  const lastShown = messages[messages.length - 1];
  const liveContinues =
    lastShown?.role === "assistant" && (live?.since == null || lastShown.id > live.since);
  const chatApprovals = approvals.filter((a) => detail && a.chatId === detail.chat.id);
  const newestApproval = chatApprovals.at(-1);
  // [0.0.7 P6] The running turn's messages come after its chat's last user message (ids grow
  // along a branch): a call stored before it without a result (the app closed while it ran)
  // was cancelled, whatever runs now.
  const lastUserId = [...messages].reverse().find((m) => m.role === "user")?.id ?? -1;
  const stopped = detail ? (stoppedTurns[detail.chat.id] ?? null) : null;
  // [0.0.7 P6a review] The sidebar's list holds only the chats a search finds: a running chat it
  // leaves out is looked up in the whole list, so the line still names it. [1.1.0 V2] The whole
  // list leaves the archived chats out, so those are looked at too.
  const listedTitle = elsewhere !== null ? (chats.find((c) => c.id === elsewhere)?.title ?? null) : null;
  const [lookedUp, setLookedUp] = useState<{ chatId: number; title: string } | null>(null);
  useEffect(() => {
    if (elsewhere === null || listedTitle !== null) return;
    let alive = true;
    ipc
      .listChats(null)
      .then(async (all) => {
        const found =
          all.find((c) => c.id === elsewhere) ??
          (await ipc.listChats(null, undefined, undefined, true)).find((c) => c.id === elsewhere);
        if (alive && found) setLookedUp({ chatId: elsewhere, title: found.title });
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [elsewhere, listedTitle]);
  const elsewhereTitle = listedTitle ?? (lookedUp?.chatId === elsewhere ? lookedUp.title : null);
  const elsewhereWaits = elsewhere !== null && approvals.some((a) => a.chatId === elsewhere);
  // What makes the chat follow its end while it is there. [0.0.6 final pass] The reply's notes
  // count too: one can arrive after an approval card is drawn and push its buttons under the
  // message box. Joined, not added, so one part growing as another shrinks still counts.
  const scrollKey = [
    messages.length,
    live ? live.text.length : 0,
    live ? live.tools.length : 0,
    live ? live.reasoning.length : 0,
    live ? live.notes.length : 0,
    chatApprovals.length,
  ].join(":");

  // [0.3.0 P1] Only a list of messages follows its end: the welcome screen and an empty chat are
  // read from their top.
  const isList = detail !== null && (messages.length > 0 || live !== null || busyHere);
  const isListRef = useRef(isList);
  // Before the layout effects below, which read it.
  useLayoutEffect(() => {
    isListRef.current = isList;
  });
  const columnRef = useRef<HTMLDivElement>(null);
  // What came while the chat was open is new and comes in; what it opened with is simply there.
  const newestId = messages.reduce((top, m) => Math.max(top, m.id), 0);
  const [openedWith, setOpenedWith] = useState({ chatId: chatKey, newestId });
  if (openedWith.chatId !== chatKey) setOpenedWith({ chatId: chatKey, newestId });
  // Another chat: the page settles in once, as a whole, however long it is.
  const chatDrawn = useRef(chatKey);
  useLayoutEffect(() => {
    if (chatDrawn.current === chatKey) return;
    chatDrawn.current = chatKey;
    if (isListRef.current) move(scrollerRef.current, [{ opacity: 0.3 }, { opacity: 1 }], { ms: MOTION.quick, ease: "ease-out", name: "chat" });
  }, [chatKey]);
  // Where the scroller was at its last scroll event: a move up from there is the reader's.
  const lastTopRef = useRef(0);
  const follow = useCallback((pin: boolean) => {
    pinnedRef.current = pin;
    setPinned(pin);
  }, []);
  useEffect(() => {
    if (!findOpen || activeMatchId === null) return;
    const el = columnRef.current?.querySelector<HTMLElement>(`[data-message-row="${activeMatchId}"]`);
    if (el) {
      follow(false);
      el.scrollIntoView?.({ behavior: wantsStill() ? "auto" : "smooth", block: "center" });
    }
  }, [findOpen, activeMatchId, follow]);
  const onScroll = useCallback(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const fromEnd = el.scrollHeight - el.scrollTop - el.clientHeight;
    const up = el.scrollTop < lastTopRef.current;
    lastTopRef.current = el.scrollTop;
    // [0.3.0 P1] Any move up away from the very end stops following, even a touchpad's few
    // pixels, so the reader is not pulled back by the next words. A move the page makes as rows
    // grow (scroll anchoring) goes down, and never stops it; near the end it starts again.
    if (up && fromEnd > 2) follow(false);
    else if (fromEnd < 80) follow(true);
  }, [follow]);
  /** Puts the scroller at its end now (it is there before the browser paints). */
  const toEnd = useCallback(() => {
    const el = scrollerRef.current;
    if (!el) return;
    el.scrollTo({ top: el.scrollHeight });
    lastTopRef.current = el.scrollTop;
  }, []);
  const toBottom = useCallback(
    (smooth: boolean) => {
      const el = scrollerRef.current;
      if (!el) return;
      el.scrollTo({ top: el.scrollHeight, behavior: smooth && !wantsStill() ? "smooth" : "auto" });
      lastTopRef.current = el.scrollTop;
      follow(true);
    },
    [follow],
  );
  // Opening a chat starts at its end; the welcome screen and an empty chat at their top.
  useLayoutEffect(() => {
    if (isListRef.current) {
      toBottom(false);
    } else {
      scrollerRef.current?.scrollTo({ top: 0 });
      lastTopRef.current = 0;
      follow(true);
    }
  }, [chatKey, toBottom, follow]);
  useLayoutEffect(() => {
    if (pinnedRef.current && isListRef.current) toEnd();
  }, [scrollKey, toEnd]);
  // [0.3.0 P1] The rows are drawn at a guessed height (`content-visibility: auto` in styles.css)
  // and take their real one once on screen, after the jump to the end; a picture or a code block
  // can grow later too. While the chat follows its end it goes on to the new end each time the
  // column changes size; the observer runs before the browser paints, so a short chat shows no
  // jump, and a reader who scrolled up stays where they are. [0.4.1 T5] The same when the view
  // itself gets shorter (the talk panel, taller than the box it replaces, takes its place).
  useEffect(() => {
    const column = columnRef.current;
    if (!column || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      if (pinnedRef.current && isListRef.current) toEnd();
    });
    observer.observe(column);
    if (scrollerRef.current) observer.observe(scrollerRef.current);
    return () => observer.disconnect();
  }, [toEnd]);

  const modelRef = detail?.chat.modelRef ?? null;
  const localPath = modelRef?.startsWith("local:") ? modelRef.slice(6) : null;
  // [0.3.0 F7] The model list dims this chat's model: this version cannot open the file.
  const modelOptions = useApp((s) => s.modelOptions);
  const cantOpen = modelOptions.some((o) => o.ref === modelRef && o.cantOpen === true);
  // [0.3.0 F2] One local model is loaded at a time, and each chat remembers its own. What the
  // runtime reports (ready, how much it remembers, tools, thinking) is this chat's only while
  // the loaded model is this chat's: the app refuses a message sent to any other.
  const mine = localPath !== null && holdsModel(runtime, localPath);
  const loadedHere = localPath !== null && isLoadedNow(runtime, localPath);
  // A switch to this chat's model is on its way (a pick gives the chat its model, then asks
  // for the load) and the app has not started the load yet: the header already says the
  // model loads, or that the switch waits for the reply to end (RuntimeIndicator).
  const switching = localPath !== null && switchingTo(runtime, localPath, switchPath);
  const switchWaits = switching && changeWaits(runtime, waiting);
  const busyCounts = usePoll<ModelBusy>(switchWaits && visible, readBusy, busyDelay);
  // Another model is loaded, is loading or failed to load: here the header says
  // "Not loaded · Load", which loads this chat's own.
  const otherModel =
    localPath !== null &&
    !!runtime &&
    !mine &&
    (runtime.state === "ready" || runtime.state === "starting" || runtime.state === "failed");
  // [0.5.0 B3.1] Shared show predicate: while ModelGate shows above the box, the header goes quiet,
  // the box asks to load a model, and Load it takes the single main button slot (B3.4).
  const gate = detail !== null && gateShows(modelRef, runtime, cantOpen, switching);
  // The card above the box says what the model's state is about: the header only names it.
  const failedHere = detail !== null && gateFailed(modelRef, runtime);
  const gateSays = gate || failedHere;
  // [0.6.5 D3.2b] After an idle unload, the composer stays open; Send reloads the model first.
  const idleUnloaded =
    localPath !== null &&
    runtime?.state === "stopped" &&
    runtime.unloadedPath !== null &&
    runtime.unloadReason?.kind === "idle" &&
    !cantOpen &&
    !switching;
  /** Loads the chat's model again for a message that waits, and answers whether it is loaded (or
   *  loading) now. A load refused at once (the file was moved) never changes the runtime's state,
   *  so the message box has only this answer to go by. The app is asked, since its last status
   *  event may come after the load's own answer. */
  const wakeModel = async (ref: string): Promise<boolean> => {
    await pickModel(ref);
    try {
      useApp.getState().setRuntime(await ipc.runtimeStatus());
    } catch {
      // The status last heard is used.
    }
    return isLoadedNow(useApp.getState().runtime, ref.slice("local:".length));
  };
  let disabledReason: string | null = null;
  // [0.4.0 A3] A model that is loading holds Send back instead of refusing it: the message
  // waits in the box and goes out when the model is ready (Composer).
  let holdReason: string | null = null;
  // [0.4.1 T5] What Talk's list offers for the chat model, by the same reason: the picker, the
  // header's Load, or nothing while the model comes by itself.
  let talkChatFix: ChatFix = null;
  const STILL_LOADING = "The model is still loading…";
  // With no chat open, sending starts one with the loaded model.
  if (!detail) {
    if (runtime?.state === "starting") holdReason = STILL_LOADING;
    else if (runtime?.state !== "ready") {
      disabledReason = "Choose a model to start chatting";
      talkChatFix = "choose";
    }
  } else if (!modelRef) {
    disabledReason = "Choose a model above to start chatting";
    talkChatFix = "choose";
  } else if (switchWaits) disabledReason = switchWaitingReason(busyCounts);
  else if (switching) holdReason = STILL_LOADING;
  // [0.3.0 F7] A file this version cannot open: the header offers another model, not Load.
  else if (cantOpen && !(mine && runtime?.state === "ready")) {
    disabledReason = CANT_OPEN.messageBox;
    talkChatFix = "choose";
  } else if (gate) {
    disabledReason = CHAT_WORDS.loadToContinue;
    talkChatFix = otherModel || runtime?.unloadedPath ? "load" : "chooseOrLoad";
  } else if (idleUnloaded) {
    talkChatFix = "load";
  } else if (modelRef.startsWith("local:") && runtime?.state === "starting") holdReason = STILL_LOADING;
  // [WW2, R2-17] The chat's own model failed to load: the step that can fix it, the failure's
  // own, else what the header offers (RuntimeIndicator: no Try again when it cannot work).
  else if (mine && runtime?.state === "failed") {
    const again = retryCanWork(runtime.loadFailure);
    disabledReason = CHAT_WORDS.loadFailed(runtime.error?.nextStep || (again ? CHAT_WORDS.loadAgain : CHAT_WORDS.loadAnother));
    talkChatFix = again ? "load" : "chooseOrLoad";
  } else if (modelRef.startsWith("local:") && runtime?.state !== "ready") {
    disabledReason = "The model is not loaded. Pick it again from the list above.";
    talkChatFix = "chooseOrLoad";
  }
  // [0.0.7 P6] The app writes one reply at a time; the line above the box names the chat.
  if (disabledReason === null && elsewhere !== null) {
    disabledReason = "You can send when the reply in the other chat is done";
    holdReason = null;
    talkChatFix = null;
  }
  // [0.3.0 F3] A local model loaded without its picture file reads no pictures, and the app
  // refuses a message that has one. Known only once the model is ready, and about this chat
  // only when the loaded model is its own (with no chat open, sending starts one on the loaded
  // model). The message box says so under an attached picture, and only its Send is off.
  const readsNoPictures = runtime?.state === "ready" && !runtime.vision && (detail ? loadedHere : true);

  // Context usage: the last known prompt + completion tokens against the context size.
  const lastAssistant = [...messages].reverse().find((m) => m.role === "assistant");
  const used =
    live?.contextUsed != null
      ? live.contextUsed
      : live?.promptTokens != null
        ? live.promptTokens + (live.completionTokens ?? 0)
        : lastAssistant?.promptTokens !== null && lastAssistant?.promptTokens !== undefined
          ? lastAssistant.promptTokens + (lastAssistant.completionTokens ?? 0)
          : null;
  const nCtx = live?.nCtx ?? (loadedHere ? (runtime?.nCtx ?? null) : null);
  // Thinking menu: a local model that can think, or [0.0.7 P5] Claude on its endpoint.
  const thinkingSwitch = !!detail && ((loadedHere && !!runtime?.thinking) || !!detail.chat.endpointThinking);
  // [0.0.7 P5] A model whose thinking cannot stop (Claude Opus 5.5): "Off" reads as "Low".
  const thinkingLow = !!detail?.chat.endpointThinkingLow;
  const thinkingKey = detail ? thinkingMenuKey(detail.chat) : "model";
  const thinkingLabel = THINKING_HEADER.button(thinkingLevelWord(thinkingKey, thinkingLow));

  // [0.0.5 memory] The summary the model gets instead of the earlier messages, and the
  // message its line goes under.
  const summary = detail?.summary ?? null;
  const dividerAfter = summary ? summaryDividerAfter(messages, summary.lastMessageId) : null;

  // [0.5.0 A5] The hidden status line (`data-chat-status`) says once how this chat's own reply
  // ended: the reply this window sent here (`live`) was being written a moment ago, is not now, and
  // the chat is still the same one. The store clears `live` only after it has read the chat again,
  // so the newest reply is the one that ended. It is not `busyHere`: that is also true while the app
  // writes a reply this window did not start (the window reloaded while it ran, and reads the chat
  // again only after the reply ends, so the newest reply is still an older one) and while
  // "Summarise and continue in a new chat" holds the turn (the newest reply is the one that was too
  // long). Neither is a reply that just ended, so neither says anything: the chat says the first is
  // still being written, and the second has its own button and error line. `seen` is what the last
  // render knew, so a change is caught as it happens (state set while rendering, the way React's
  // guide writes "adjusting state when a prop changes", not a second render after an effect).
  // Another chat opening, or a new reply starting, empties the line: nothing is said for those, and
  // the next end is a change a screen reader hears, also when its words are the same. A reply that
  // ends in a chat that is not open is not said here. Nothing is said either when something else
  // says how the turn ended: a new error line (the app refused the message, or the reply broke off
  // before its end was stored: nothing was written, the alert says why, and "finished" would be
  // untrue), or the notice of a turn that stopped for a reason of its own (`stopped`: the step limit,
  // too many invalid tool calls, a repeated call).
  const writing = live !== null;
  const [seen, setSeen] = useState({ chatId: chatKey, writing, error });
  const [chatStatus, setChatStatus] = useState("");
  const moved = seen.chatId !== chatKey || seen.writing !== writing;
  if (moved || seen.error !== error) {
    setSeen({ chatId: chatKey, writing, error });
    if (moved) {
      const ended =
        seen.chatId === chatKey && seen.writing && !writing && (error === null || error === seen.error) && stopped === null;
      setChatStatus(ended ? replyEndWords(lastAssistant) : "");
    }
  }

  // Stable callbacks, so the memoised messages are not rendered again for every token.
  // [0.0.7 P6] The new message keeps the attachments left in the edit box. [0.3.0 F3] The edit
  // box hears whether the app took the message, and stays open with the edit when it did not.
  // [WW4 P-4] An edit the app took sends the keyboard to the message box from here: the edited
  // row may have left the list by then (the chat shows the edit's branch), with its edit box
  // and the focus in it.
  // [0.4.0 B1] Running again over a reply that changed files asks first and lists them; nothing
  // starts, and no state changes, before the answer.
  const [again, setAgain] = useState<
    (Replaced & { kind: "regenerate" | "edit"; answer: (proceed: boolean) => void }) | null
  >(null);
  const againRef = useRef(again);
  useEffect(() => {
    againRef.current = again;
  }, [again]);
  useEffect(() => {
    if (againRef.current) {
      againRef.current.answer(false);
    }
  }, [chatKey]);
  const askAgain = useCallback(
    (kind: "regenerate" | "edit", fromIndex: number): Promise<boolean> => {
      const replaced = changesToReplace(messages, fromIndex, kind);
      if (replaced.files.length === 0 && replaced.others.length === 0 && replaced.commands === 0) return Promise.resolve(true);
      return new Promise<boolean>((resolve) => {
        setAgain({
          ...replaced,
          kind,
          answer: (proceed) => {
            setAgain(null);
            resolve(proceed);
          },
        });
      });
    },
    [messages],
  );
  const editResend = useCallback(
    async (m: MessageDto, text: string, attachmentIds: number[]) => {
      if (!(await askAgain("edit", messages.findIndex((x) => x.id === m.id)))) return false;
      const taken = await send(
        text,
        m.parentId,
        undefined,
        undefined,
        undefined,
        attachmentIds.length > 0 ? { messageId: m.id, attachmentIds } : undefined,
      );
      if (taken) window.dispatchEvent(new Event("app:focus-input"));
      return taken;
    },
    [send, askAgain, messages],
  );
  // [WW2 R2-19] Regenerate goes away while the new reply is written: the message box takes the
  // keyboard's place, not the page.
  const onRegenerate = useCallback(
    (id: number) => {
      void askAgain(
        "regenerate",
        messages.findIndex((x) => x.id === id),
      ).then((proceed) => {
        if (!proceed) return;
        window.dispatchEvent(new Event("app:focus-input"));
        void regenerate(id);
      });
    },
    [regenerate, askAgain, messages],
  );
  const onSwitchBranch = useCallback(
    (id: number) => void switchBranch(id).catch((e: unknown) => showError(toErrorInfo(e))),
    [switchBranch, showError],
  );
  // [0.5.0 A3.2] Continue under the newest reply cut off part-way asks this chat for the rest. A
  // stable callback, as the ones above: MessageItem is memoised and must not redraw per render.
  // Continue goes away while the reply is written, so the message box takes the keyboard's
  // place, as Regenerate's does (WW2 R2-19).
  const continueHere = useCallback(() => {
    if (chatKey === null) return;
    window.dispatchEvent(new Event("app:focus-input"));
    void continueTurn(chatKey);
  }, [chatKey, continueTurn]);
  const chatModelRef = detail?.chat.modelRef ?? null;
  const onCompare = useCallback(
    (msg: MessageDto) => {
      if (chatKey === null) return;
      useCompareAnswers.getState().openFor(chatKey, msg.id, msg.text, chatModelRef);
    },
    [chatKey, chatModelRef],
  );
  const onFork = useCallback(
    (id: number) => {
      if (chatKey === null) return;
      void forkChat(chatKey, id);
    },
    [chatKey, forkChat],
  );

  const headerRef = useRef<HTMLElement>(null);
  // [0.5.0 B1.1] Wide at 56rem (896 px) and wider, or while unmeasured (jsdom); compact below.
  const wide = useWide(headerRef, 56, true);
  const chatMode = useChatMode(detail?.chat.id ?? -1);
  const fullAccess = chatMode === "fullAccess";
  const toolsUnsupported = loadedHere && runtime?.state === "ready" && !runtime.supportsTools;
  const compactExtra =
    used !== null || live?.tokensPerSecond != null ? (
      <div className="flex flex-wrap items-center gap-2">
        {used !== null && <ContextMeter used={used} nCtx={nCtx} />}
        {live?.tokensPerSecond != null && (
          <span data-speed className="shrink-0 text-xs whitespace-nowrap text-fg-muted tabular-nums">
            {live.tokensPerSecond.toFixed(1)} tokens/s
          </span>
        )}
      </div>
    ) : null;

  const showChatsTip = props.showingClosesPanel
    ? CHAT_WORDS.showChatsClosesPanel(isMac)
    : CHAT_WORDS.showChatsFor(isMac);
  const showChatsButton = props.chatListFolded && (
    <Tip content={showChatsTip} side="bottom">
      <button
        type="button"
        data-show-chats
        aria-label={CHAT_WORDS.showChatsFor(isMac)}
        aria-description={props.showingClosesPanel ? CHAT_WORDS.closesPanel : undefined}
        onClick={props.onShowChatList}
        className={SHOW_CHATS_BUTTON}
      >
        <PanelLeft size={16} aria-hidden />
      </button>
    </Tip>
  );

  // The first to give way to the model's name. More always has the project (`projectItem`), for the
  // header with no room for this: the narrowest, and sooner with Allow all or Full access in words.
  const projectLink = activeProject && (
    <Tip content={`${PROJECT_WORDS.projectTag(visiblePath(activeProject.name))}\n${PROJECT_WORDS.editProject}`}>
      <button
        type="button"
        data-project-link={activeProject.id}
        onClick={() => useProjects.getState().openEditDialog(activeProject.id)}
        className={`${HEADER_CONTROL} max-w-[10rem] min-w-12 shrink-[100]! px-2 text-xs text-fg-muted hover:text-fg ${!detail ? "" : chatMode === "ask" ? "@max-[28rem]/header:hidden" : "@max-[72rem]/header:hidden"}`}
      >
        <span className="truncate">{visiblePath(activeProject.name)}</span>
        <span aria-hidden>›</span>
      </button>
    </Tip>
  );

  // [1.1.0 V2] Archive, or Unarchive for a chat that is archived. The chat stays open, and a reply
  // being written goes on.
  const archiveItem = detail && (
    <DropdownMenu.Item
      className={MORE_MENU_ITEM}
      onSelect={() =>
        void setChatArchived(detail.chat.id, !detail.chat.archived).catch((e: unknown) => showError(toErrorInfo(e)))
      }
    >
      {detail.chat.archived ? (
        <ArchiveRestore size={14} aria-hidden className="shrink-0 text-fg-muted" />
      ) : (
        <Archive size={14} aria-hidden className="shrink-0 text-fg-muted" />
      )}
      <span className="min-w-0 truncate">{detail.chat.archived ? ARCHIVE_WORDS.unarchive : ARCHIVE_WORDS.archive}</span>
    </DropdownMenu.Item>
  );

  const projectItem = activeProject && (
    <DropdownMenu.Item className={MORE_MENU_ITEM} onSelect={() => useProjects.getState().openEditDialog(activeProject.id)}>
      <FolderKanban size={14} aria-hidden className="shrink-0 text-fg-muted" />
      <span className="min-w-0 truncate">{PROJECT_WORDS.projectTag(visiblePath(activeProject.name))}</span>
    </DropdownMenu.Item>
  );

  // [0.7.0 B10] Unified empty view (no chat or empty chat) and "More below" sentinel.
  const empty = !detail || (messages.length === 0 && !live);
  const justSentFromEmptyRef = useRef(false);
  useLayoutEffect(() => {
    if (!empty && justSentFromEmptyRef.current) {
      justSentFromEmptyRef.current = false;
      if (document.activeElement === document.body || document.activeElement === null) {
        window.dispatchEvent(new Event("app:focus-input"));
      }
    }
  }, [empty]);
  const emptyEndRef = useRef<HTMLDivElement | null>(null);
  const [moreBelow, setMoreBelow] = useState(false);
  useEffect(() => {
    if (!empty) return;
    const target = emptyEndRef.current;
    const root = scrollerRef.current;
    if (!target || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) => {
        const entry = entries[0];
        if (entry) setMoreBelow(!entry.isIntersecting);
      },
      { root, threshold: 0.1 },
    );
    observer.observe(target);
    return () => observer.disconnect();
  }, [empty]);

  // [0.6.5 B7.1] Group 2+ consecutive tool calls with no drawn message between them under one row.
  const waitingIds = new Set(chatApprovals.map((a) => a.callId));
  const trailingLiveTools = live
    ? live.tools.filter((t) => !messages.some((m) => m.toolCalls.some((c) => c.id === t.callId)))
    : [];
  const runs = toolRuns(
    shown,
    trailingLiveTools.map((t) => t.callId),
  );
  const allCalls = new Map<string, ToolCallView>();
  for (const m of shown) {
    for (const c of m.toolCalls) {
      const r = results.get(c.id);
      const liveTool = live?.tools.find((t) => t.callId === c.id);
      allCalls.set(
        c.id,
        liveTool ?? {
          callId: c.id,
          name: c.name,
          arguments: c.arguments,
          recovered: c.recovered,
          // [0.0.7 P6] Running only while its own turn runs, in this chat.
          status: r?.status ?? (busyHere && m.id > lastUserId ? "running" : "cancelled"),
          text: r?.text ?? "",
        },
      );
    }
  }
  for (const t of trailingLiveTools) {
    allCalls.set(t.callId, t);
  }
  const groupedLiveIds = new Set<string>();
  for (const run of runs) {
    if (run.firstMessageId !== null) {
      for (const id of run.callIds) groupedLiveIds.add(id);
    }
  }
  const liveOnlyRun = runs.find((r) => r.firstMessageId === null) ?? null;

  return (
    <main className="studio-page flex min-w-0 flex-1 flex-col">
      {!wide ? (
        <header
          ref={headerRef}
          data-chat-header
          className={`${SECTION_BAR} flex-nowrap gap-1`}
        >
          {showChatsButton}
          {projectLink}
          {detail ? (
            <>
              {/* One row here too, down to the 360 pixels beside the Panel. By the header's width
                  alone, for the model's name (12 characters of it): Whole computer gives its words
                  first, then Allow all or Full access and the status chip. Their colour, their
                  names and their tips stay. */}
              <div className="flex min-w-0 grow items-center gap-1">
                <ModelPicker />
                <CloudMark host={detail.chat.cloudHost} />
                <ComputerChip computer={detail.chat.computer} compact />
                <RuntimeIndicator
                  compact
                  quiet={gateSays}
                  extra={compactExtra}
                  used={used}
                  nCtx={nCtx}
                  meterTitle={used !== null ? contextMeterTitle(used, nCtx) : null}
                />
              </div>
              <div className="ml-auto flex shrink-0 items-center gap-1">
                <ApprovalModeMenu chatId={detail.chat.id} compact />
                {fullAccess && (
                  <FolderChip chatId={detail.chat.id} workingFolder={detail.chat.workingFolder ?? null} />
                )}
                <span className="relative inline-flex">
                  <HeaderMoreMenu
                    chatId={detail.chat.id}
                    toolsUnsupported={toolsUnsupported}
                    fullAccess={fullAccess}
                    thinking={thinkingSwitch ? { key: thinkingKey, lowForOff: thinkingLow } : null}
                    onSystemPrompt={() => setPromptOpen(true)}
                    panelOpen={workbench.open}
                    onPanel={(open) => (open ? openWorkbench() : closeWorkbench())}
                  >
                    {projectItem}
                    {hasFindableMessages && (
                      <DropdownMenu.Item className={MORE_MENU_ITEM} onSelect={openFind}>
                        <Search size={14} aria-hidden className="shrink-0 text-fg-muted" />
                        <span className="min-w-0 truncate">Find in this chat</span>
                      </DropdownMenu.Item>
                    )}
                    <DropdownMenu.Item className={MORE_MENU_ITEM} onSelect={() => setExportOpen(true)}>
                      <Download size={14} aria-hidden className="shrink-0 text-fg-muted" />
                      <span className="min-w-0 truncate">{EXPORT_WORDS.menuItem}</span>
                    </DropdownMenu.Item>
                    <DropdownMenu.Item className={MORE_MENU_ITEM} onSelect={() => setRepeatOpen(true)}>
                      <CalendarClock size={14} aria-hidden className="shrink-0 text-fg-muted" />
                      <span className="min-w-0 truncate">{SCHEDULES.menuItem}</span>
                    </DropdownMenu.Item>
                    {archiveItem}
                  </HeaderMoreMenu>
                  <ToolsPanel
                    key={detail.chat.id}
                    chatId={detail.chat.id}
                    nCtx={nCtx}
                    workingFolder={detail.chat.workingFolder ?? null}
                    browserKeepSignins={detail.chat.browserKeepSignins ?? false}
                    unsupported={toolsUnsupported}
                    compact
                  />
                </span>
              </div>
            </>
          ) : (
            <>
              <ModelPicker />
              <RuntimeIndicator compact />
              <div className="min-w-0 flex-1">
                <UsageLine />
              </div>
            </>
          )}
        </header>
      ) : (
      /* One row of one height, whatever the chat does (SECTION_BAR: the same in Studio and Voice,
          so the sill never jumps). From left to right: the model with its state, this computer's
          usage, the reply's figures, the chat's buttons. Nothing here wraps. What a narrower
          header has no room for goes whole, by the header's width: first the words beside the
          model's name (they are in its menu), then the usage line's other figures (in its menu; its
          own room decides, and it keeps one), then the words of Thinking, Ask first and Tools (their
          names and their tips stay). Allow all and Full access say themselves in words, so with them
          Thinking's words go sooner. The figures' place (`data-model-status`) is kept from the
          start, so the model's name never moves when they come. Under 56rem the compact header above takes over.
          The tallest thing in it is two lines of small words (a note on the loaded model), which
          fit in the bar's height. */
      <header
        ref={headerRef}
        data-chat-header
        // Its size never depends on what stands in it. Said to the browser too, or each new figure
        // of the computer's usage lays out and paints the whole window again (WebKit).
        className={`${SECTION_BAR} group/header h-[3.25rem] flex-nowrap gap-x-1.5 contain-strict`}
      >
        {/* [WW5 Q-1] While the chat list is folded, the one way back to it on screen (Ctrl/⌘ B
            does the same): with the Panel open too, as the person asks for it. */}
        {showChatsButton}
        <div data-header-model className="flex min-w-0 grow items-center gap-x-2">
          <div data-model-line className="flex min-w-0 shrink items-center gap-x-1.5">
            {projectLink}
            <ModelPicker />
            <CloudMark host={detail?.chat.cloudHost} />
            <ComputerChip computer={detail?.chat.computer} />
            <RuntimeIndicator quiet={gateSays} />
          </div>
          <div data-model-usage className={detail ? "@container/usage min-w-[3.75rem] flex-1" : "min-w-0 flex-1"}>
            <UsageLine crowded={detail !== null} />
          </div>
          {detail && (
            <div data-model-status className="flex min-w-[5rem] shrink-0 items-center justify-end gap-2 @min-[62rem]/header:min-w-[8.5rem]">
              {used !== null && (
                <span className="enter-fade inline-flex">
                  <ContextMeter used={used} nCtx={nCtx} />
                </span>
              )}
              {live?.tokensPerSecond != null && (
                <span data-speed className="enter-fade shrink-0 text-xs whitespace-nowrap text-fg-muted tabular-nums">
                  {live.tokensPerSecond.toFixed(1)} tokens/s
                </span>
              )}
            </div>
          )}
        </div>
        {detail && (
          // [0.5.0 B2.1] Calmer wide controls: Folder, Thinking (when supported), Approval, Tools,
          // and More (System prompt and Panel beside the chat).
          <div data-header-controls className="flex shrink-0 items-center gap-1">
            <FolderChip chatId={detail.chat.id} workingFolder={detail.chat.workingFolder ?? null} />
            {thinkingSwitch && (
              <DropdownMenu.Root>
                <Tip content={thinkingLabel}>
                  <DropdownMenu.Trigger asChild>
                    <button
                      type="button"
                      aria-label={thinkingLabel}
                      data-picked={thinkingKey === "model" ? undefined : ""}
                      className={`group ${THINKING_BUTTON}`}
                    >
                      <Brain size={15} aria-hidden />
                      {/* The model's own setting is what nobody changed: the word alone says it is
                          here. A level that was picked is what is said first. */}
                      <span
                        data-thinking-words
                        className={
                          (chatMode === "ask" ? "" : "@max-[72rem]/header:hidden ") +
                          (thinkingKey === "model" ? "@max-[72rem]/header:group-has-[[data-lines-below]]/header:hidden" : "")
                        }
                      >
                        {thinkingKey === "model" ? (
                          <>
                            {THINKING_HEADER.thinking}
                            <span className="hidden @min-[84rem]/header:inline">
                              {thinkingLabel.slice(THINKING_HEADER.thinking.length)}
                            </span>
                          </>
                        ) : (
                          <>
                            <span className="@max-[72rem]/header:hidden">{THINKING_HEADER.button("")}</span>
                            {thinkingLevelWord(thinkingKey, thinkingLow)}
                          </>
                        )}
                      </span>
                      <ChevronDown
                        size={13}
                        aria-hidden
                        className={`text-fg-muted transition-transform duration-150 group-data-[state=open]:rotate-180 ${chatMode === "ask" ? "" : "@max-[72rem]/header:hidden"}`}
                      />
                    </button>
                  </DropdownMenu.Trigger>
                </Tip>
                <DropdownMenu.Portal>
                  <DropdownMenu.Content
                    align="end"
                    sideOffset={4}
                    className="z-50 min-w-44 rounded-xl border border-border bg-surface p-1.5 text-sm shadow-pop"
                  >
                    <DropdownMenu.RadioGroup
                      value={thinkingKey}
                      onValueChange={(val) => {
                        const opt = THINKING_MENU_OPTIONS.find((o) => o.key === val);
                        if (opt) setThinkingLevel(detail.chat.id, opt.level);
                      }}
                    >
                      {THINKING_MENU_OPTIONS.map((opt) => (
                        <DropdownMenu.RadioItem key={opt.key} value={opt.key} className={MORE_MENU_ITEM}>
                          <span className="min-w-0 flex-1 truncate">
                            {thinkingLevelWord(opt.key, thinkingLow)}
                          </span>
                          <DropdownMenu.ItemIndicator>
                            <Check size={14} aria-hidden className="text-accent" />
                          </DropdownMenu.ItemIndicator>
                        </DropdownMenu.RadioItem>
                      ))}
                    </DropdownMenu.RadioGroup>
                  </DropdownMenu.Content>
                </DropdownMenu.Portal>
              </DropdownMenu.Root>
            )}
            <ApprovalModeMenu chatId={detail.chat.id} />
            {/* [0.0.7 P6a review] A panel of its own for each chat: nothing it held for the
                previous chat (its tools, its folders, a lookup on its way) can be saved here. */}
            <ToolsPanel
              key={detail.chat.id}
              chatId={detail.chat.id}
              nCtx={nCtx}
              workingFolder={detail.chat.workingFolder ?? null}
              browserKeepSignins={detail.chat.browserKeepSignins ?? false}
              unsupported={toolsUnsupported}
            />
            <HeaderMoreMenu
              chatId={detail.chat.id}
              items={["systemPrompt", "panel"]}
              toolsUnsupported={toolsUnsupported}
              fullAccess={fullAccess}
              thinking={thinkingSwitch ? { key: thinkingKey, lowForOff: thinkingLow } : null}
              onSystemPrompt={() => setPromptOpen(true)}
              panelOpen={workbench.open}
              onPanel={(open) => (open ? openWorkbench() : closeWorkbench())}
            >
              {projectItem}
              {hasFindableMessages && (
                <DropdownMenu.Item className={MORE_MENU_ITEM} onSelect={openFind}>
                  <Search size={14} aria-hidden className="shrink-0 text-fg-muted" />
                  <span className="min-w-0 truncate">Find in this chat</span>
                </DropdownMenu.Item>
              )}
              <DropdownMenu.Item className={MORE_MENU_ITEM} onSelect={() => setExportOpen(true)}>
                <Download size={14} aria-hidden className="shrink-0 text-fg-muted" />
                <span className="min-w-0 truncate">{EXPORT_WORDS.menuItem}</span>
              </DropdownMenu.Item>
              <DropdownMenu.Item className={MORE_MENU_ITEM} onSelect={() => setRepeatOpen(true)}>
                <CalendarClock size={14} aria-hidden className="shrink-0 text-fg-muted" />
                <span className="min-w-0 truncate">{SCHEDULES.menuItem}</span>
              </DropdownMenu.Item>
              {archiveItem}
            </HeaderMoreMenu>
          </div>
        )}
      </header>
      )}

      <div className="relative min-h-0 flex-1">
      <ChatFindBar
        open={findOpen}
        query={findQuery}
        matchCount={matchIds.length}
        activeIndex={activeFindIndex}
        inputRef={findInputRef}
        onQueryChange={(q) => {
          setFindQuery(q);
          setFindIndex(0);
        }}
        onStep={stepFind}
        onClose={closeFind}
      />
      <div
        ref={scrollerRef}
        onScroll={onScroll}
        data-chat-scroller
        className={`h-full overflow-y-auto ${empty ? "" : "fade-ends"}`}
      >
        {empty && (
          <div data-empty-center className="flex min-h-full flex-col justify-center py-4">
            <EmptyState gate={failedHere ? "failed" : gate ? "notLoaded" : null} />
            {error && (
              <div className={`mx-auto w-full ${CHAT_COLUMN} px-4 pb-2`}>
                <ErrorBanner error={error} onDismiss={() => showError(null)} />
              </div>
            )}
            {detail && <ModelGate modelRef={modelRef} cantOpen={cantOpen} switching={switching} />}
            {detail && <ToolsRefusedLine modelRef={modelRef} />}
            <Composer
              busy={busyHere}
              disabledReason={disabledReason}
              holdReason={holdReason}
              talkChatFix={talkChatFix}
              idleUnloadHint={idleUnloaded && disabledReason === null ? IDLE_UNLOAD_WORDS.composerIdleHint : null}
              onWakeBeforeSend={idleUnloaded && disabledReason === null && modelRef ? () => wakeModel(modelRef) : null}
              picturesReason={readsNoPictures ? COMPOSER_WORDS.cantReadPictures : null}
              chatId={detail?.chat.id ?? null}
              onSend={async (t, images, documents, mentions, mcpItems) => {
                justSentFromEmptyRef.current = true;
                const taken = await send(t, undefined, images, documents, mentions, undefined, mcpItems);
                if (!taken) justSentFromEmptyRef.current = false;
                return taken;
              }}
              onStop={() => void (detail ? stop(detail.chat.id) : undefined)}
              below={
                <>
                  <Starters />
                  <EmptyFoot />
                </>
              }
            />
            <div ref={emptyEndRef} className="h-px w-full" aria-hidden />
          </div>
        )}
        <div
          ref={columnRef}
          data-chat-column
          className={`mx-auto ${CHAT_COLUMN} space-y-5 px-4 py-6` + (empty ? " hidden" : "")}
        >
          {hidden > 0 && (
            <div className="text-center">
              <button
                type="button"
                onClick={() => setEarlier({ chatId: chatKey, count: extra + RECENT_MESSAGES })}
                className={`${CARD_BUTTON} text-fg-muted`}
              >
                Show {Math.min(hidden, RECENT_MESSAGES)} earlier messages ({hidden} hidden)
              </button>
            </div>
          )}
          {shown.map((m, i) => {
            const isActiveMatch = activeMatchId === m.id;
            const isMatch = matchSet.has(m.id);
            const highlightClass = isActiveMatch
              ? " rounded-2xl bg-accent/8 p-2 -mx-2 ring-2 ring-accent/45 transition-colors"
              : isMatch
                ? " rounded-2xl bg-accent/4 px-2 py-1 -mx-2 transition-colors"
                : "";
            return (
            // [0.3.0 C2] Who wrote a reply is said once, above its first step (also when that one
            // is only a tool call); the steps after it follow closely.
            <div
              key={m.id}
              data-message-row={m.id}
              data-find-match={isMatch ? "" : undefined}
              data-find-active={isActiveMatch ? "" : undefined}
              className={"message-row space-y-2" + (continuesReply(shown, i) ? CONTINUES : "") + highlightClass}
              // The newest rows are always laid out: a reply takes the place of its live text at the
              // height it has, never for a moment at the guessed one, which let the page slip up.
              style={i >= shown.length - 3 ? DRAWN_ROW : undefined}
            >
              {m.role === "assistant" && !continuesReply(shown, i) && <ReplyAuthor modelRef={m.modelRef} />}
              {m.carriedFrom != null && (
                // [0.4.0 A3] Where a continued chat comes from: a note of the app, not the person's words.
                <p data-carried-note className="text-center text-meta">
                  {CHAT_WORDS.carriedNote(m.carriedFrom)}
                </p>
              )}
              {drawsMessage(m) && (
                <MessageItem
                  message={m}
                  fresh={m.id > openedWith.newestId}
                  isLastAssistant={m.id === lastAssistantId}
                  busy={busy}
                  onRegenerate={onRegenerate}
                  onEditResend={editResend}
                  onSwitchBranch={onSwitchBranch}
                  onContinue={continueHere}
                  onCompare={detail ? onCompare : undefined}
                  onFork={detail ? onFork : undefined}
                  // [0.5.0 B3] A chat that no longer fits the model's memory: its choices are in
                  // the notice under the reply, the newest reply's with Summarise as the main step.
                  errorActions={
                    detail && m.error && MEMORY_ERRORS.has(m.error.code) ? (
                      <MemoryErrorActions
                        code={m.error.code}
                        chatId={detail.chat.id}
                        localPath={localPath}
                        newest={m.id === lastAssistantId}
                        main={!gate}
                      />
                    ) : undefined
                  }
                />
              )}
              {(() => {
                const part = stepPart(runs, m);
                if (part.kind === "inRun") return null;
                if (part.kind === "start") {
                  const groupCalls = part.run.callIds
                    .map((id) => allCalls.get(id))
                    .filter((c): c is ToolCallView => c !== undefined);
                  const groupRunning = groupCalls.some((c) => c.status === "running" || c.status === "waiting");
                  return (
                    <ToolGroup
                      key={part.run.callIds[0]}
                      calls={groupCalls}
                      running={groupRunning}
                      waitingIds={waitingIds}
                    />
                  );
                }
                return m.toolCalls.map((c) => {
                  const stored = allCalls.get(c.id);
                  if (!stored) return null;
                  const waiting = waitingIds.has(c.id);
                  // [0.6.0 B9.1] While an approval card is open for this call, hide the waiting tool
                  // card so the action shows once; once answered, its status moves on and it returns.
                  // Keep `run_subagent` visible in "waiting" status: the approval card is for one of
                  // the helper's inner actions, not `run_subagent` itself, and the card carries its
                  // live progress line.
                  if (waiting && stored.status === "running") {
                    if (stored.name !== "run_subagent") return null;
                    return <ToolCallCard key={c.id} call={{ ...stored, status: "waiting" }} />;
                  }
                  return <ToolCallCard key={c.id} call={stored} />;
                });
              })()}
              {detail && !busyHere && m.role === "assistant" && shown[i + 1]?.role !== "assistant" && (
                <ReplyChangesUnder chatId={detail.chat.id} steps={messages.slice(0, hidden + i + 1)} busy={busy} />
              )}
              {summary && dividerAfter === m.id && <SummaryDivider text={summary.text} />}
            </div>
            );
          })}
          {live && (
            // As tall as a stored message's row (its 3 px above and below), so nothing moves
            // when the reply is stored.
            <div className={"enter-fade space-y-2 py-[3px]" + (liveContinues ? CONTINUES : "")}>
              {!liveContinues && <ReplyAuthor modelRef={null} live />}
              {liveOnlyRun ? (
                (() => {
                  const groupCalls = liveOnlyRun.callIds
                    .map((id) => allCalls.get(id))
                    .filter((c): c is ToolCallView => c !== undefined);
                  const groupRunning = groupCalls.some((c) => c.status === "running" || c.status === "waiting");
                  return (
                    <ToolGroup
                      key={liveOnlyRun.callIds[0]}
                      calls={groupCalls}
                      running={groupRunning}
                      waitingIds={waitingIds}
                    />
                  );
                })()
              ) : (
                trailingLiveTools
                  .filter((t) => !groupedLiveIds.has(t.callId))
                  .map((t) => {
                    // [0.6.0 B9.1] Same rule for live tool calls waiting on an open approval card.
                    const waiting = t.status === "running" && waitingIds.has(t.callId);
                    if (waiting && t.name !== "run_subagent") return null;
                    return <ToolCallCard key={t.callId} call={waiting ? { ...t, status: "waiting" } : t} />;
                  })
              )}
              {live.reasoning && (
                // The same look as a stored reply's thinking (MessageItem.tsx), open while written.
                <details className="niche group/thinking rounded-lg text-sm" open>
                  <summary
                    className={`flex cursor-pointer list-none items-center gap-1.5 rounded-xl px-3 py-1.5 text-fg-muted select-none hover:text-fg [&::-webkit-details-marker]:hidden ${FOCUS_RING}`}
                  >
                    <ChevronRight size={14} className="shrink-0 transition-transform group-open/thinking:rotate-90" aria-hidden />
                    Thinking…
                  </summary>
                  <div className="border-t border-border px-3 py-2 wrap-anywhere whitespace-pre-wrap text-fg-muted">{live.reasoning}</div>
                </details>
              )}
              {live.text ? (
                <LiveReply text={live.text} />
              ) : (
                live.tools.every((t) => t.status !== "running") &&
                chatApprovals.length === 0 && (() => {
                  const waitText = waitLine({
                    loading: false,
                    secondsLeft: null,
                    reasoning: Boolean(live.reasoning),
                    toolsDone: toolsJustRun(detail?.messages ?? [], live.since ?? null, live.tools),
                  });
                  return (
                    <div className="enter-fade flex items-center gap-2.5">
                      <div className="typing-dots shrink-0" role="status" aria-label={waitText}>
                        <span />
                        <span />
                        <span />
                      </div>
                      <span data-wait-line className="min-w-0 truncate text-meta">
                        <Changing value={waitText} className="max-w-full truncate align-bottom" />
                      </span>
                    </div>
                  );
                })()
              )}
              {/* [0.3.0 W4] Read aloud as it is written: getting ready, Stop reading, or why not.
                  Under words it is at least as tall as the row of small buttons that a stored reply
                  has there (MessageItem.tsx), so the words stay where they are when it is stored. */}
              <div className={live.text ? "min-h-6" : "contents"}>
                <LiveReadAloud />
              </div>
              {live.notes.map((n, i) => (
                <p key={i} className="text-meta">
                  {n}
                </p>
              ))}
            </div>
          )}
          {/* Task FW1: a reply that ended with nothing stored keeps its read-aloud row, with Stop
              reading, while what was queued of it is read. */}
          {!live && <LiveReadAloud ended />}
          {busyHere && !live && (
            // [0.0.7 P6] A reply this window did not start (it went on while the window
            // reloaded) sends no text here: its messages are read when it ends.
            <div className="flex items-center gap-3 text-meta" data-turn-detached>
              <div className="typing-dots" aria-hidden>
                <span />
                <span />
                <span />
              </div>
              The reply is still being written. It shows here when it is done.
            </div>
          )}
          {!live && detail && turnNotes?.chatId === detail.chat.id && (
            <div className="mb-6 space-y-1" aria-label="Notes from the last reply">
              {turnNotes.notes.map((n, i) => (
                <p key={i} className="text-meta">
                  {n}
                </p>
              ))}
            </div>
          )}
          {chatApprovals.map((a) => (
            <ApprovalCard
              key={a.id}
              request={a}
              cloudHost={detail?.chat.cloudHost ?? null}
              onDecide={(d, note) => void decideApproval(a.id, d, note)}
            />
          ))}
        </div>
      </div>
        {!pinned && isList && (
          <Tip content="Jump to the latest message">
            <button
              type="button"
              onClick={() => toBottom(true)}
              aria-label="Jump to the latest message"
              className={`enter absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full border border-border bg-surface/95 p-2 text-fg-muted shadow-float backdrop-blur-sm hover:-translate-y-0.5 hover:border-border-strong hover:text-fg hover:shadow-pop ${FOCUS_RING}`}
            >
              <ArrowDown size={16} aria-hidden />
            </button>
          </Tip>
        )}
        {empty && moreBelow && (
          <div
            data-more-below
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 bottom-0 flex items-end justify-center pb-2 text-xs text-fg-muted"
          >
            <span className="raised inline-flex items-center gap-1 rounded-full px-2.5 py-1">
              <ChevronDown size={14} aria-hidden />
              {EMPTY.moreBelow}
            </span>
          </div>
        )}
      </div>
      {/* [WW2 R2-18] A reply that waits for an answer is said here, politely, without moving
          anyone's focus: its cards are at the end of the chat, and nothing else says they came.
          Always there, so a change is heard. [WW4] It names what waits by the newest card's own
          title.
          [0.5.0 A5] The messages are not a live region (a screen reader read a whole chat aloud
          each time another was opened, and parts of a reply twice while it was written), so this
          line and the next are the only live regions of the messages and the reply. The message
          box's notices (`data-composer-notices`), and the notice and error lines under the chat,
          are live by their own `aria-live` or `role`. */}
      <p data-approval-status aria-live="polite" aria-atomic="true" className="sr-only">
        {newestApproval ? CHAT_WORDS.approvalsWaiting(chatApprovals.length, newestApproval.summary) : ""}
      </p>
      {/* [0.5.0 A5] How this chat's own reply ended, said once (`replyEndWords`), as the line above
          says an approval waits: always there, empty until then. Like that line it has no `role`
          of its own: aria-live and aria-atomic make it a live region, and a second `status` in the
          chat is one more to tell from the notices that have that role (the stopped-turn box). */}
      <p data-chat-status aria-live="polite" aria-atomic="true" className="sr-only">
        {chatStatus}
      </p>

      {detail && stopped && (
        // [0.0.7 P6] Why this chat's last turn stopped: kept with the chat, so it never shows
        // in another one, and Continue goes on here.
        <div className={`mx-auto w-full ${CHAT_COLUMN} px-4 pb-2`}>
          {stopped.code === "stepCap" || stopped.code === NO_REPLY ? (
            // Not a failure: the turn stopped at the step limit, and the model can go on.
            // [0.3.0 F3] Or the app kept the person's message without starting the reply (the
            // error line below says why): Continue asks for that reply again.
            // [0.0.7] Continue appears as the turn ends, when the app may also bring its window
            // back after stepping aside for computer use: it ignores clicks for a moment.
            <ErrorBanner
              error={stopped}
              tone="notice"
              onDismiss={() => dismissStoppedTurn(detail.chat.id)}
              action={
                busy
                  ? undefined
                  : {
                      label: CHAT_WORDS.continue,
                      onClick: () => void continueTurn(detail.chat.id),
                      delayMs: INPUT_DELAY_MS,
                      secondary:
                        gate ||
                        lastAssistant?.error?.code === "context_full" ||
                        lastAssistant?.error?.code === "context_overflow",
                    }
              }
            />
          ) : (
            <ErrorBanner error={stopped} onDismiss={() => dismissStoppedTurn(detail.chat.id)} />
          )}
        </div>
      )}
      {!empty && error && (
        <div className={`mx-auto w-full ${CHAT_COLUMN} px-4 pb-2`}>
          <ErrorBanner error={error} onDismiss={() => showError(null)} />
        </div>
      )}
      {elsewhere !== null && (
        // [0.0.7 P6] Not a Stop here: it would stop the other chat's reply.
        <div className={`mx-auto w-full ${CHAT_COLUMN} px-4 pb-1`}>
          <p data-turn-elsewhere className="text-sm text-fg-muted">
            {elsewhereTitle === null
              ? elsewhereWaits
                ? "A reply in another chat is waiting for your approval."
                : "A reply is running in another chat."
              : elsewhereWaits
                ? `A reply in “${elsewhereTitle}” is waiting for your approval.`
                : `A reply is running in “${elsewhereTitle}”.`}{" "}
            <button
              type="button"
              onClick={() => void openChat(elsewhere).catch((e: unknown) => showError(toErrorInfo(e)))}
              className="text-accent underline underline-offset-2 hover:text-fg"
            >
              Open it
            </button>
          </p>
        </div>
      )}
      {!empty && detail && <ModelGate modelRef={modelRef} cantOpen={cantOpen} switching={switching} />}
      {/* [0.5.0 A7] The server of this chat's model turned the tools of connected servers down: said
          with the notices above the message box, with Try tools again. */}
      {!empty && detail && <ToolsRefusedLine modelRef={modelRef} />}
      {!empty && (
        <Composer
          busy={busyHere}
          disabledReason={disabledReason}
          holdReason={holdReason}
          talkChatFix={talkChatFix}
          idleUnloadHint={idleUnloaded && disabledReason === null ? IDLE_UNLOAD_WORDS.composerIdleHint : null}
          onWakeBeforeSend={idleUnloaded && disabledReason === null && modelRef ? () => wakeModel(modelRef) : null}
          picturesReason={readsNoPictures ? COMPOSER_WORDS.cantReadPictures : null}
          chatId={detail?.chat.id ?? null}
          onSend={(t, images, documents, mentions, mcpItems) =>
            send(t, undefined, images, documents, mentions, undefined, mcpItems)
          }
          onStop={() => void (detail ? stop(detail.chat.id) : undefined)}
        />
      )}
      <SystemPromptDialog
        // One per chat: when another chat is opened under it, it never saves this one's text there.
        key={detail?.chat.id ?? "none"}
        open={promptOpen}
        initial={detail?.chat.systemPrompt ?? ""}
        onOpenChange={setPromptOpen}
        onSave={(t) => void setSystemPrompt(t).catch((e: unknown) => showError(toErrorInfo(e)))}
      />
      {detail && (
        <ExportChatDialog
          mode="single"
          open={exportOpen}
          onOpenChange={setExportOpen}
          // [1.1.0 V4] The menu or the palette it was chosen in is gone when it closes.
          onCloseAutoFocus={focusInputIfLost}
          chatId={detail.chat.id}
          chatTitle={detail.chat.title}
        />
      )}
      {detail && (
        <RepeatDialog
          open={repeatOpen}
          onOpenChange={setRepeatOpen}
          onCloseAutoFocus={focusInputIfLost}
          sourceChatId={detail.chat.id}
          defaultName={detail.chat.title}
          defaultPrompt={[...messages].reverse().find((m) => m.role === "user")?.text ?? ""}
        />
      )}
      <CompareAnswers />
      {again && <AgainDialog kind={again.kind} files={again.files} others={again.others} commands={again.commands} onAnswer={again.answer} />}
    </main>
  );
}
