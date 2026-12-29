import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Popover } from "radix-ui";
import { AlertTriangle, FolderPlus, Trash2, Wrench } from "lucide-react";
import * as ipc from "../lib/ipc";
import { listenInEffect } from "../lib/listen";
import type { ApprovedFolder, CodingAppsStatus, ToolDto } from "../lib/types";
import { useApp, toErrorInfo } from "../store/app";
import { useHeader } from "../store/header";
import { useChatMode } from "../lib/approvalMode";
import { BROWSER_CHATS, HEADER, LIBRARY_SOURCE_WORDS, PROJECT_WORDS } from "../lib/words";
import { visiblePath } from "./FolderChip";
import { CheckboxField } from "./ui/CheckboxField";
import { RadioField } from "./ui/RadioField";
import { SwitchField } from "./ui/SwitchField";
import { SkeletonLines } from "./light/Skeleton";
import { Tip } from "./ui/Tip";
import { HEADER_CONTROL } from "./ui/styles";

const SERVER_LABEL: Record<string, string> = {
  files: "Files",
  terminal: "Terminal",
  git: "Git",
  skills: "Skills",
  browser: "Browser",
  computer: "Computer",
  subagents: "Subagents",
  artifacts: "Artifacts",
  search: "Web search",
  library: "Library",
  media: "Pictures and speech",
  reverse: "Reverse engineering",
};

/** One line under a group's name, for groups that need a word of explanation. */
const SERVER_NOTE: Record<string, string> = {
  subagents:
    "Lets the model hand a task to a helper that works in its own context with the same tools and the same approvals.",
  library: LIBRARY_SOURCE_WORDS.toolsNote,
  media:
    "Lets the model ask to make a picture, short video clip, or spoken clip on this computer. Always asks you first and never spends money online.",
  // In Ask first and Allow all; Full access has its own line below.
  reverse: "Lets the model look inside program files in this chat's folders with rea. It never runs them.",
};

/** The Reverse engineering note in Full access, where rea may open any file but those the
 *  path sandbox keeps from every mode, harnessUI's own among them (item5-spec.md, the
 *  per-mode table). */
const REVERSE_NOTE_FULL_ACCESS =
  "Lets the model look inside any program file on this computer except harnessUI's own, with rea. It never runs them.";

/** The line under "Folders for this chat" in Ask first and Allow all, where the file tools'
 *  path sandbox holds them to the chat's approved folders. */
const FOLDERS_NOTE =
  "File tools work only inside these folders. The selected one is the working folder, where relative paths start.";

/** The same line in Full access: `approvals::widen` adds the whole computer, with the home
 *  folder as the working folder when the chat has none, and the path sandbox still refuses
 *  the folders it refuses in every mode (`permissions::forbidden_for_tools`: harnessUI's
 *  data, logs, install folder and browser profile, and the system's saved keys). */
const FOLDERS_NOTE_FULL_ACCESS =
  "Full access is on, so file tools can reach every folder on this computer except harnessUI's own and the folders where the system keeps saved keys. The selected one is the working folder, where relative paths start. With no folder here, they start in your home folder.";

/**
 * The Reverse engineering group (0.0.6 item 5). Its 37 tools are always listed; the ones that
 * can't run yet carry the backend's reason (`ReverseServer::unavailable_reason`, pinned in
 * `mcp_cmd.rs`'s tests), recognised here by their first words.
 */
const REVERSE = "reverse";
const REVERSE_NOT_SET_UP = "Not set up yet.";
const REVERSE_NEEDS_DECOMPILER = "Needs a decompiler.";
const REVERSE_DECOMPILER_LINE = "Readable code needs a decompiler. Install one in Settings → Reverse engineering.";

/**
 * What the Reverse engineering group says about itself: one reason every tool shares (not set
 * up), or every tool but `open_binary` (Apple's command line tools, an update), shown once
 * with a button to its Settings tab; or, when only the tools that need a decompiler can't
 * run, one line saying so. Other reasons stay on their tools.
 */
type ReverseNote = { kind: "group"; reason: string; setUp: boolean } | { kind: "decompiler" } | null;

function reverseNote(list: ToolDto[]): ReverseNote {
  const shared = (tools: ToolDto[]) => {
    const reason = tools[0]?.schemaError ?? null;
    return reason !== null && tools.every((t) => !t.available && t.schemaError === reason) ? reason : null;
  };
  const all = shared(list);
  if (all !== null) return { kind: "group", reason: all, setUp: all.startsWith(REVERSE_NOT_SET_UP) };
  const open = list.filter((t) => t.original === "open_binary");
  const rest = shared(list.filter((t) => t.original !== "open_binary"));
  if (rest !== null && !rest.startsWith(REVERSE_NEEDS_DECOMPILER) && open.every((t) => !t.schemaError)) {
    return { kind: "group", reason: rest, setUp: false };
  }
  return list.some((t) => t.schemaError?.startsWith(REVERSE_NEEDS_DECOMPILER)) ? { kind: "decompiler" } : null;
}

/** Whether the group's own line already says why this tool can't run. */
function saidByReverseNote(note: ReverseNote, t: ToolDto): boolean {
  if (note === null || !t.schemaError) return false;
  return note.kind === "group" ? t.schemaError === note.reason : t.schemaError.startsWith(REVERSE_NEEDS_DECOMPILER);
}

/** Groups shown after every other group. */
const LAST_GROUPS = ["subagents"];

/**
 * The Coding apps group (0.0.6, experimental): the local model hands a task to Claude Code
 * or Codex. It has a section of its own after the other groups: switching it on looks for
 * the programs (their files are located, never run) and names each by its full path.
 */
const CODING_APPS = "coding_apps";
const CODING_NOTE =
  "Lets the model hand a task to Claude Code or Codex on this computer. They work online with your own account. Every request asks you first, except in Full access.";

/** No tools: what the panel holds before the shown chat's own list is read. */
const NO_TOOLS: ToolDto[] = [];

/** The chat's switched-on tools after turning `names` on or off. */
function switched(list: ToolDto[], names: string[], on: boolean): string[] {
  const current = new Set(list.filter((t) => t.enabledInChat && !t.companion).map((t) => t.exposed));
  for (const n of names) {
    if (on) current.add(n);
    else current.delete(n);
  }
  return [...current];
}

/** `list` as it is once `names` are on or off, shown before the app has saved it. */
function withSwitched(list: ToolDto[], names: string[], on: boolean): ToolDto[] {
  return list.map((t) => (names.includes(t.exposed) ? { ...t, enabledInChat: on } : t));
}

/** What the small mark next to a tool that is on says, and its tooltip. */
const MARK = {
  shown: { text: "shown", title: "Sent with every request in this chat" },
  onRequest: {
    text: "on request",
    title: "Sent when a message is about it, or when the model looks it up",
  },
};

/**
 * The tools switched on for this chat (9.3). The switches decide what the model may use.
 * Of the tools that are on, each request carries a small set that fits the task (marked
 * "shown"); the others (marked "on request") are sent when a message is about them, and
 * the model can look them up. The context estimate counts what a request carries.
 * Also the chat's loaded skills (10) and the folders its file tools may use, with the
 * working folder.
 */
export function ToolsPanel(props: {
  chatId: number;
  nCtx: number | null;
  /** The chat's own loaded model can't call tools. [0.3.0 F2] The panel says why, no tool can
   *  be switched, and nothing says what a request carries (it carries no tool): the token
   *  cost, the "shown" and "on request" marks, the tools that always come along. */
  unsupported?: boolean;
  /** The chat's stored working folder (null: the first approved folder). */
  workingFolder?: string | null;
  /** [0.6.0 E4.2] Whether this chat keeps browser sign-ins in the saved profile on disk. */
  browserKeepSignins?: boolean;
  /** [0.5.0 B1.1] Compact header: draws no trigger, anchors to its parent (More's wrapper). */
  compact?: boolean;
}) {
  // [0.0.7 P6a review] The tools read last, with the chat they were read for. Only the shown
  // chat's own list is shown and switched: a switch saves the whole list to the shown chat,
  // so until its own list is read (or when that read fails) there is nothing to switch.
  const [read, setRead] = useState<{ chatId: number; list: ToolDto[] } | null>(null);
  // A switch saves the whole list, so a second one, before the first is saved and read again,
  // starts from the list with the first in it: `newest` is what the panel shows or is about to.
  const newest = useRef(read);
  const show = useCallback((next: { chatId: number; list: ToolDto[] }) => {
    newest.current = next;
    setRead(next);
  }, []);
  /** The last change made here to the shown chat's tools. */
  const change = useRef<{ chatId: number; saved: boolean } | null>(null);
  /** Changes are saved one after the other: the last one made is the one that stays. */
  const saves = useRef<Promise<void>>(Promise.resolve());
  const ownList = read !== null && read.chatId === props.chatId;
  const tools = ownList ? read.list : NO_TOOLS;
  const [folders, setFolders] = useState<ApprovedFolder[]>([]);
  const [loaded, setLoaded] = useState<string[]>([]);
  const open = useHeader((s) => s.toolsOpen);
  const setOpen = useHeader((s) => s.setToolsOpen);
  const [gitFallback, setGitFallback] = useState<string | null>(null);
  // "Choose tools for each task automatically" (a setting for every chat). On until read.
  const [auto, setAuto] = useState(true);
  // [0.6.0 E4.2] Per-chat Keep sign-ins optimistic override keyed by chatId.
  const [keepOverride, setKeepOverride] = useState<{ chatId: number; keep: boolean } | null>(null);
  const keepSignins =
    keepOverride !== null && keepOverride.chatId === props.chatId
      ? keepOverride.keep
      : (props.browserKeepSignins ?? false);
  // Coding apps (0.0.6): what was found when the group was last switched on.
  const [coding, setCoding] = useState<CodingAppsStatus | null>(null);
  const [finding, setFinding] = useState(false);
  const showError = useApp((s) => s.showError);
  const openChat = useApp((s) => s.openChat);
  const cloudHost = useApp((s) => (s.detail && s.detail.chat.id === props.chatId ? s.detail.chat.cloudHost : null));
  // The mode the header's approval menu reads and keeps up to date ("ask" until read, so a
  // note never says more than the chat allows); the Reverse engineering note and the
  // folders' line follow it.
  const mode = useChatMode(props.chatId);

  // [0.0.7 P6] The chat the panel shows now. Tools read for another chat (an answer that
  // arrives after a switch) are dropped: a switch would save them to this chat.
  const shownChat = useRef(props.chatId);
  useEffect(() => {
    shownChat.current = props.chatId;
  }, [props.chatId]);

  const refresh = useCallback(() => {
    const chatId = props.chatId;
    // Not a list read before a change was saved, which lacks it: the save reads the list again.
    const before = change.current;
    const unsaved = before !== null && !before.saved && before.chatId === chatId;
    ipc
      .listChatTools(chatId)
      .then((list) => {
        if (shownChat.current === chatId && !unsaved && change.current === before) show({ chatId, list });
      })
      .catch((e) => showError(toErrorInfo(e)));
  }, [props.chatId, showError, show]);

  // Global folders and this chat's own; loaded skills; the selection setting. Read when
  // the panel opens.
  const refreshChatState = useCallback(() => {
    ipc
      .listApprovedFolders(props.chatId)
      .then(setFolders)
      .catch((e) => showError(toErrorInfo(e)));
    ipc
      .loadedSkills(props.chatId)
      .then(setLoaded)
      .catch((e) => showError(toErrorInfo(e)));
    ipc
      .getToolSelection()
      .then((s) => setAuto(s.auto))
      .catch((e) => showError(toErrorInfo(e)));
    ipc
      .codingAppsStatus()
      .then(setCoding)
      .catch((e) => showError(toErrorInfo(e)));
  }, [props.chatId, showError]);

  useEffect(() => {
    void ipc
      .gitInfo()
      .then((i) => setGitFallback(i.notice))
      .catch(() => setGitFallback(null));
  }, []);

  // [0.5.0 B1.1] Publish mount/unmount so openToolsPanel() never leaves a stale open state.
  useEffect(() => {
    const h = useHeader.getState();
    h.setPanelMounted(true);
    h.setToolsOpen(false);
    return () => {
      const end = useHeader.getState();
      end.setPanelMounted(false);
      end.setToolsOpen(false);
      end.setToolCount(null);
    };
  }, []);

  // [0.5.0 B1.1] Refresh whenever toolsOpen rises (trigger, More menu, or openToolsPanel).
  const wasOpen = useRef(false);
  useEffect(() => {
    if (open && !wasOpen.current) {
      refresh();
      refreshChatState();
    }
    wasOpen.current = open;
  }, [open, refresh, refreshChatState]);

  // Also re-read when the model's context becomes known or changes: whether the Browser
  // group is on in a new chat depends on it.
  useEffect(() => {
    refresh();
    // Tools switched elsewhere (the note about a dropped program). A change made here reads the
    // list again itself, once it is saved.
    const switchedElsewhere = (e: Event) => {
      const own = change.current;
      const saving = own !== null && !own.saved && own.chatId === props.chatId;
      if ((e as CustomEvent<number>).detail === props.chatId && !saving) refresh();
    };
    window.addEventListener("chat-tools-changed", switchedElsewhere);
    // [0.0.7 P6] Stopped even when it starts after this cleanup ran.
    const stop = listenInEffect(() => ipc.onMcpChanged(refresh));
    return () => {
      window.removeEventListener("chat-tools-changed", switchedElsewhere);
      stop();
    };
  }, [refresh, props.nCtx, props.chatId]);

  // The companions (find_tools, call_tool, read_output, update_task) come along with any
  // other tool. They are not switches and are not counted as tools that are on.
  const usable = (t: ToolDto) => t.enabledInChat && t.available && !t.schemaError;
  const enabled = tools.filter((t) => !t.companion && usable(t));
  const enabledCount = ownList ? enabled.length : null;
  useEffect(() => {
    useHeader.getState().setToolCount(enabledCount);
  }, [enabledCount]);
  const companions = tools.filter((t) => t.companion && usable(t));
  // What a request carries: the tools that are shown, and [0.0.7] the list of every tool
  // that is on with the call guide in the system message.
  const cost =
    tools.filter((t) => t.shown).reduce((n, t) => n + t.tokenEstimate, 0) + (tools[0]?.guideTokens ?? 0);
  const groups = useMemo(() => {
    const m = new Map<string, ToolDto[]>();
    for (const t of tools) {
      if (!t.companion && t.server !== CODING_APPS) m.set(t.server, [...(m.get(t.server) ?? []), t]);
    }
    const all = [...m.entries()];
    return [...all.filter(([s]) => !LAST_GROUPS.includes(s)), ...all.filter(([s]) => LAST_GROUPS.includes(s))];
  }, [tools]);

  /** Turns `names` on or off in `chatId`, whose tools are `list`. */
  function save(chatId: number, list: ToolDto[], names: string[], on: boolean): Promise<void> {
    const enabled = switched(list, names, on);
    const mine = { chatId, saved: false };
    if (shownChat.current === chatId) {
      change.current = mine;
      show({ chatId, list: withSwitched(list, names, on) });
    }
    saves.current = saves.current
      .then(() => ipc.setChatTools(chatId, enabled))
      .catch((e) => showError(toErrorInfo(e)))
      .then(() => {
        mine.saved = true;
        // What was stored, also after a save that failed.
        if (change.current === mine) refresh();
      });
    return saves.current;
  }

  function toggle(names: string[], on: boolean) {
    const now = newest.current;
    if (now === null || now.chatId !== props.chatId) return;
    void save(now.chatId, now.list, names, on);
  }

  const codingTools = tools.filter((t) => t.server === CODING_APPS && !t.companion);
  const codingNames = codingTools.filter((t) => t.available && !t.schemaError).map((t) => t.exposed);
  const codingOn =
    codingNames.length > 0 && codingNames.every((n) => codingTools.find((t) => t.exposed === n)?.enabledInChat);

  /** On: look for the programs again, then turn on the tools of the ones found. Off: turn them off here. */
  async function switchCodingApps(on: boolean) {
    if (!on) {
      toggle(codingNames, false);
      return;
    }
    // Usable before the chat's list is shown: it reads that chat's own list below and saves
    // only that, never what the panel holds.
    const chatId = props.chatId;
    setFinding(true);
    try {
      setCoding(await ipc.findCodingApps());
      let list: ToolDto[];
      let before: typeof change.current;
      do {
        // With every switch pressed meanwhile in it.
        before = change.current;
        await saves.current;
        list = await ipc.listChatTools(chatId);
      } while (shownChat.current === chatId && change.current !== before);
      // [0.0.7 P6a review] Into this panel only while it still shows that chat: after a switch
      // it would be the next chat's list, and a switch there would save it to that chat. The
      // chat it was switched on in still gets its coding apps below.
      if (shownChat.current === chatId) show({ chatId, list });
      const names = list
        .filter((t) => t.server === CODING_APPS && !t.companion && t.available && !t.schemaError)
        .map((t) => t.exposed);
      if (names.length > 0) await save(chatId, list, names, true);
    } catch (e) {
      showError(toErrorInfo(e));
    } finally {
      setFinding(false);
    }
  }

  async function chooseAutomatically(on: boolean) {
    try {
      const next = await ipc.setToolSelection(on);
      setAuto(next.auto);
      refresh();
    } catch (e) {
      showError(toErrorInfo(e));
    }
  }

  async function toggleKeepSignins(keep: boolean) {
    setKeepOverride({ chatId: props.chatId, keep });
    try {
      await ipc.setChatBrowserKeepSignins(props.chatId, keep);
      if (useApp.getState().activeChatId === props.chatId) await openChat(props.chatId);
    } catch (e) {
      setKeepOverride(null);
      showError(toErrorInfo(e));
    }
  }

  // The folder the backend uses: the stored one while it is still approved, else the first.
  const stored = props.workingFolder ?? null;
  const workingId = (folders.find((f) => f.path === stored) ?? folders[0])?.id ?? null;

  async function approveFolder() {
    try {
      if (await ipc.approveFolder(props.chatId)) setFolders(await ipc.listApprovedFolders(props.chatId));
    } catch (e) {
      showError(toErrorInfo(e));
    }
  }

  async function removeFolder(id: number) {
    try {
      await ipc.removeApprovedFolder(id);
      setFolders(await ipc.listApprovedFolders(props.chatId));
    } catch (e) {
      showError(toErrorInfo(e));
    }
  }

  async function chooseWorkingFolder(path: string) {
    try {
      await ipc.setChatWorkingFolder(props.chatId, path);
      if (useApp.getState().activeChatId === props.chatId) await openChat(props.chatId);
    } catch (e) {
      showError(toErrorInfo(e));
    }
  }

  async function unload(name: string) {
    try {
      await ipc.unloadSkill(props.chatId, name);
      setLoaded((l) => l.filter((n) => n !== name));
    } catch (e) {
      showError(toErrorInfo(e));
    }
  }

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      {props.compact ? (
        <Popover.Anchor className="pointer-events-none absolute inset-0" />
      ) : (
        <Tip content="Tools for this chat">
          <Popover.Trigger asChild>
            <button
              type="button"
              data-tools-button
              // [0.3.0 C4] The header's quiet ghost button, as wide and high as before.
              className={`${HEADER_CONTROL} px-2`}
            >
              <Wrench size={15} aria-hidden />{" "}
              {props.unsupported ? (
                // [0.0.6 header-layout r2] Shorter in the narrowest header (under @md, the smallest
                // window), so the chat's buttons still fit on one row there; the panel says why.
                <>
                  <span data-tools-label="full" className="@max-md:hidden">
                    Tools (unavailable)
                  </span>
                  <span data-tools-label="short" className="hidden @max-md:inline">
                    No tools
                  </span>
                </>
              ) : (
                <span className="@max-[62rem]:sr-only">{HEADER.tools(enabled.length)}</span>
              )}
            </button>
          </Popover.Trigger>
        </Tip>
      )}
      <Popover.Portal>
        <Popover.Content
          align="end"
          sideOffset={6}
          // The keyboard goes to the panel itself: on its first part it would open that part's tip,
          // right over the panel's title.
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            (e.currentTarget as HTMLElement).focus({ preventScroll: true });
          }}
          onCloseAutoFocus={
            props.compact
              ? (e) => {
                  const more = document.querySelector<HTMLElement>("header[data-chat-header] [data-header-more]");
                  if (!more) return;
                  e.preventDefault();
                  more.focus();
                }
              : undefined
          }
          className="enter z-50 max-h-[70vh] w-96 overflow-y-auto rounded-xl border outline-none border-border bg-surface p-3 text-sm shadow-pop"
        >
          <div className="mb-2 flex items-baseline justify-between">
            <h2 className="font-medium">Tools for this chat</h2>
            {!props.unsupported && (
              <Tip content="Context the tool descriptions take on every request">
                <span data-tools-cost tabIndex={0} className="rounded-sm text-xs text-fg-muted">
                  ~{cost.toLocaleString()} tokens
                  {props.nCtx ? ` (${Math.round((cost / props.nCtx) * 100)}% of context)` : ""}
                </span>
              </Tip>
            )}
          </div>
          {props.unsupported && (
            <p className="mb-2 flex items-start gap-1 text-xs text-warning">
              <AlertTriangle size={12} className="mt-0.5 shrink-0" aria-hidden />
              This model&apos;s chat template has no tool-calling format, so it can&apos;t request tools. Pick a model
              with the Tools badge to use files, terminal or browser.
            </p>
          )}
          {!props.unsupported && props.nCtx && cost > props.nCtx * 0.25 && (
            <p className="mb-2 flex items-start gap-1 text-xs text-warning">
              <AlertTriangle size={12} className="mt-0.5 shrink-0" aria-hidden />
              The switched-on tools take a large part of the context. Switch off the ones this chat does not need.
            </p>
          )}
          <div className="mb-3 rounded-lg bg-bg-subtle px-2.5 py-2">
            <SwitchField
              label={<span className="font-medium">Choose tools for each task automatically</span>}
              description="The model gets the tools that fit your message and can look up the others, so requests stay small."
              checked={auto}
              disabled={props.unsupported}
              onChange={(checked) => void chooseAutomatically(checked)}
            />
          </div>
          {groups.map(([server, list]) => {
            const names = list.filter((t) => t.available && !t.schemaError).map((t) => t.exposed);
            const allOn = names.length > 0 && names.every((n) => list.find((t) => t.exposed === n)?.enabledInChat);
            // The Browser group when no browser is installed: every tool carries the same
            // reason, shown once on the group with the way to fix it.
            const reason = list[0]?.schemaError ?? null;
            const noBrowser =
              server === "browser" && reason !== null && list.every((t) => !t.available && t.schemaError === reason);
            // [0.0.6 item 5] Reverse engineering: switching the group saves every one of its tools
            // by name, also those that can't run yet, so they work once a decompiler or Apple's
            // tools are installed (item5-spec R19). Nothing to switch before rea is set up.
            const note = server === REVERSE ? reverseNote(list) : null;
            const switches =
              server !== REVERSE ? names : note?.kind === "group" && note.setUp ? [] : list.map((t) => t.exposed);
            return (
              <section key={server} className="mb-3">
                <CheckboxField
                  checked={allOn}
                  disabled={props.unsupported || switches.length === 0}
                  onChange={(checked) => toggle(switches, checked)}
                  label={
                    <span className="font-medium">
                      {SERVER_LABEL[server] ?? server}
                      {server === "terminal" && (
                        <span className="text-xs font-normal text-fg-muted"> — runs commands as you; not a sandbox</span>
                      )}
                      {server === "git" && gitFallback && (
                        <Tip content={gitFallback}>
                          <span tabIndex={0} className="rounded-sm text-xs font-normal text-warning">
                            {" "}— built-in Git library (no hooks, https only)
                          </span>
                        </Tip>
                      )}
                    </span>
                  }
                />
                {SERVER_NOTE[server] && (
                  <p className="mt-0.5 pl-6 text-xs text-fg-muted">
                    {server === REVERSE && mode === "fullAccess" ? REVERSE_NOTE_FULL_ACCESS : SERVER_NOTE[server]}
                  </p>
                )}
                {server === "library" && cloudHost && (
                  <p className="mt-0.5 pl-6 text-xs text-warning">{LIBRARY_SOURCE_WORDS.cloudLine}</p>
                )}
                {noBrowser && (
                  <div className="mt-1 pl-6 text-xs">
                    <p className="flex items-start gap-1 text-warning">
                      <AlertTriangle size={12} className="mt-0.5 shrink-0" aria-hidden />
                      {reason}
                    </p>
                    <button
                      type="button"
                      className="raised mt-1 rounded-md px-2 py-0.5"
                      onClick={() => {
                        setOpen(false);
                        window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "browser" }));
                      }}
                    >
                      Set up the browser
                    </button>
                  </div>
                )}
                {note && (
                  <div className="mt-1 pl-6 text-xs">
                    <p className="flex items-start gap-1 text-warning">
                      <AlertTriangle size={12} className="mt-0.5 shrink-0" aria-hidden />
                      {note.kind === "group" ? note.reason : REVERSE_DECOMPILER_LINE}
                    </p>
                    <button
                      type="button"
                      className="raised mt-1 rounded-md px-2 py-0.5"
                      onClick={() => {
                        setOpen(false);
                        window.dispatchEvent(new CustomEvent("app:open-settings", { detail: REVERSE }));
                      }}
                    >
                      {note.kind === "group" && note.setUp ? "Set up reverse engineering" : "Open Reverse engineering settings"}
                    </button>
                  </div>
                )}
                <ul className="mt-1 space-y-1 pl-6">
                  {list.map((t) => (
                    <li key={t.exposed}>
                      <div className="flex items-start gap-2">
                        <div className="min-w-0 flex-1">
                          <CheckboxField
                            alignTop
                            checked={t.enabledInChat && t.available}
                            disabled={props.unsupported || !t.available || t.schemaError !== null}
                            onChange={(checked) => toggle([t.exposed], checked)}
                            label={
                              <span className="block min-w-0">
                                <span className={`font-mono text-xs${server === REVERSE && !t.available ? " text-fg-muted" : ""}`}>
                                  {t.exposed}
                                </span>
                                {usable(t) && !props.unsupported && (
                                  <Tip content={(t.shown ? MARK.shown : MARK.onRequest).title}>
                                    <span
                                      tabIndex={0}
                                      className={`ml-1.5 rounded px-1 text-xs ${t.shown ? "bg-bg-muted text-fg-muted" : "text-fg-muted"}`}
                                    >
                                      {(t.shown ? MARK.shown : MARK.onRequest).text}
                                    </span>
                                  </Tip>
                                )}
                                {!t.ready && t.available && <span className="ml-1 text-xs text-warning">not running</span>}
                                {t.changed && (
                                  <span className="ml-1 text-xs text-warning">changed — review it in Settings → MCP servers</span>
                                )}
                                {!t.available && !t.changed && !t.builtin && (
                                  <span className="ml-1 text-xs text-fg-muted">off in Settings → MCP servers</span>
                                )}
                                {t.schemaError && !noBrowser && !saidByReverseNote(note, t) && (
                                  <span className="ml-1 text-xs text-danger">{t.schemaError}</span>
                                )}
                              </span>
                            }
                          />
                        </div>
                        {!props.unsupported && <span className="text-xs text-fg-muted">~{t.tokenEstimate}</span>}
                      </div>
                    </li>
                  ))}
                </ul>
                {server === "browser" && (
                  <div className="mt-2 ml-6 rounded-md bg-bg-subtle px-2.5 py-2">
                    <SwitchField
                      label={<span className="font-medium">{BROWSER_CHATS.keepLabel}</span>}
                      description={BROWSER_CHATS.keepHelp}
                      checked={keepSignins}
                      disabled={props.unsupported || noBrowser}
                      onChange={(checked) => void toggleKeepSignins(checked)}
                    />
                  </div>
                )}
              </section>
            );
          })}
          <section className="mb-3" aria-label="Coding apps">
            <SwitchField
              label={<span className="font-medium">Coding apps (experimental)</span>}
              description={CODING_NOTE}
              checked={codingOn}
              disabled={props.unsupported || finding}
              onChange={(checked) => void switchCodingApps(checked)}
            />
            {finding && <p className="mt-0.5 pl-6 text-xs text-fg-muted">Looking for Claude Code and Codex…</p>}
            {!finding && coding?.message && (
              <p className="mt-1 flex items-start gap-1 pl-6 text-xs text-warning">
                <AlertTriangle size={12} className="mt-0.5 shrink-0" aria-hidden />
                {coding.message}
              </p>
            )}
            {coding?.checked && !coding.message && (
              <ul className="mt-1 space-y-1 pl-6">
                {coding.apps.map((a) => {
                  const t = codingTools.find((x) => x.original === a.tool);
                  return (
                    <li key={a.app}>
                      <div className="flex items-start gap-2">
                        <div className="mt-0.5">
                          <CheckboxField
                            label={`Let the model ask ${a.label} in this chat`}
                            hideLabel
                            checked={!!t && t.enabledInChat && t.available}
                            disabled={props.unsupported || !t || !t.available || t.schemaError !== null}
                            onChange={(checked) => t && toggle([t.exposed], checked)}
                          />
                        </div>
                        <span className="min-w-0 flex-1">
                          <span>{a.label}</span>
                          {a.version && <span className="ml-1 text-xs text-fg-muted">{visiblePath(a.version)}</span>}
                          {a.path && (
                            <span className="block font-mono text-xs break-all text-fg-muted">
                              <bdi dir="ltr">{visiblePath(a.path)}</bdi>
                            </span>
                          )}
                          {a.problem && <span className="block text-xs text-warning">{a.problem}</span>}
                        </span>
                        {t && !props.unsupported && <span className="text-xs text-fg-muted">~{t.tokenEstimate}</span>}
                      </div>
                    </li>
                  );
                })}
              </ul>
            )}
          </section>
          {companions.length > 0 && !props.unsupported && (
            <p className="mb-3 text-xs text-fg-muted">
              Always included with the tools above:{" "}
              <span className="font-mono">{companions.map((t) => t.exposed).join(", ")}</span>
            </p>
          )}
          {loaded.length > 0 && (
            <section className="mb-3 border-t border-border pt-2" aria-labelledby={`loaded-skills-${props.chatId}`}>
              <h3 id={`loaded-skills-${props.chatId}`} className="font-medium">
                Skills loaded in this chat
              </h3>
              <p className="text-xs text-fg-muted">
                A loaded skill&apos;s full text is sent with every message. Unload the ones this chat no longer needs.
              </p>
              <ul className="mt-1 space-y-1">
                {loaded.map((name) => (
                  <li key={name} className="flex items-center gap-2">
                    <span
                      className="min-w-0 flex-1 truncate font-mono text-xs"
                      title={name} // title: shows the whole cut-off name
                    >
                      {name}
                    </span>
                    <button
                      type="button"
                      aria-label={`Unload ${name}`}
                      onClick={() => void unload(name)}
                      className="text-xs text-fg-muted underline hover:text-fg"
                    >
                      Unload
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          )}
          <section className="mb-3 border-t border-border pt-2" aria-labelledby={`chat-folders-${props.chatId}`}>
            <h3 id={`chat-folders-${props.chatId}`} className="font-medium">
              Folders for this chat
            </h3>
            <p className="text-xs text-fg-muted">{mode === "fullAccess" ? FOLDERS_NOTE_FULL_ACCESS : FOLDERS_NOTE}</p>
            {folders.length > 0 ? (
              <div className="mt-1">
                <RadioField
                  label="Working folder"
                  hideLabel
                  value={workingId === null ? "" : String(workingId)}
                  options={folders.map((f) => ({
                    value: String(f.id),
                    label: (
                      <span
                        className="flex min-w-0 items-center gap-2 font-normal"
                        title={visiblePath(f.path)} // title: shows the whole cut-off name
                      >
                        <bdi dir="ltr" className="min-w-0 flex-1 truncate font-mono text-xs">
                          {visiblePath(f.path)}
                        </bdi>
                        {f.projectId != null ? (
                          <span className="shrink-0 text-xs text-fg-muted">{PROJECT_WORDS.fromProject}</span>
                        ) : (
                          f.chatId === null && <span className="shrink-0 text-xs text-fg-muted">all chats</span>
                        )}
                      </span>
                    ),
                    trailing:
                      f.chatId === props.chatId && f.projectId == null ? (
                        <button
                          type="button"
                          aria-label={`Remove ${visiblePath(f.path)} from this chat`}
                          onClick={() => void removeFolder(f.id)}
                          className="text-fg-muted hover:text-danger"
                        >
                          <Trash2 size={13} aria-hidden />
                        </button>
                      ) : undefined,
                  }))}
                  onChange={(idStr) => {
                    const found = folders.find((f) => String(f.id) === idStr);
                    if (found) void chooseWorkingFolder(found.path);
                  }}
                />
              </div>
            ) : (
              <p className="mt-1 text-xs text-fg-muted">No folders approved yet.</p>
            )}
            <button
              type="button"
              onClick={() => void approveFolder()}
              className="mt-1 flex items-center gap-1 text-xs text-accent"
            >
              <FolderPlus size={13} aria-hidden /> Approve a folder for this chat…
            </button>
          </section>
          <button
            type="button"
            className="mt-1 text-xs text-fg-muted underline hover:text-fg"
            onClick={() =>
              void ipc
                .clearChatGrants(props.chatId)
                .then(() => setOpen(false))
                .catch((e) => showError(toErrorInfo(e)))
            }
          >
            Forget everything I allowed in this chat
          </button>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** [0.6.5 C3.4b] Project-mode tools list for ProjectDialog: switches tools for new chats in the
 *  project without chat-only controls (folders, skills, browser sign-ins, grants). */
export function ProjectToolsList(props: { projectId: number }) {
  const [tools, setTools] = useState<ToolDto[]>([]);
  // As in ToolsPanel: a switch starts from the list with the ones before it, saves go one after
  // the other, and a list read before the last change is not shown.
  const newest = useRef(tools);
  const changes = useRef(0);
  const saves = useRef<Promise<void>>(Promise.resolve());
  const [loading, setLoading] = useState(true);
  const showError = useApp((s) => s.showError);

  const refresh = useCallback(() => {
    let alive = true;
    const before = changes.current;
    ipc
      .listProjectTools(props.projectId)
      .then((list) => {
        if (alive && changes.current === before) {
          newest.current = list;
          setTools(list);
          setLoading(false);
        }
      })
      .catch((e) => {
        if (alive) {
          setLoading(false);
          showError(toErrorInfo(e));
        }
      });
    return () => {
      alive = false;
    };
  }, [props.projectId, showError]);

  useEffect(() => refresh(), [refresh]);

  const groups = useMemo(() => {
    const m = new Map<string, ToolDto[]>();
    for (const t of tools) {
      if (!t.companion) m.set(t.server, [...(m.get(t.server) ?? []), t]);
    }
    const all = [...m.entries()];
    return [...all.filter(([s]) => !LAST_GROUPS.includes(s)), ...all.filter(([s]) => LAST_GROUPS.includes(s))];
  }, [tools]);

  function toggle(names: string[], on: boolean) {
    const enabled = switched(newest.current, names, on);
    newest.current = withSwitched(newest.current, names, on);
    setTools(newest.current);
    const mine = ++changes.current;
    saves.current = saves.current
      .then(() => ipc.setProjectTools(props.projectId, enabled))
      .catch((e) => showError(toErrorInfo(e)))
      .then(() => {
        // What was stored, also after a save that failed.
        if (changes.current === mine) refresh();
      });
  }

  if (loading) {
    return (
      <div className="space-y-2.5 p-1">
        <p className="sr-only">Loading tools…</p>
        <SkeletonLines lines={4} />
      </div>
    );
  }
  if (groups.length === 0) {
    return <p className="text-xs text-fg-muted">No tools available.</p>;
  }

  return (
    <div className="niche max-h-56 space-y-2.5 overflow-y-auto rounded-lg p-3 text-sm">
      {groups.map(([server, list]) => {
        const names = list.filter((t) => t.available && !t.schemaError).map((t) => t.exposed);
        const allOn = names.length > 0 && names.every((n) => list.find((t) => t.exposed === n)?.enabledInChat);
        return (
          <section key={server}>
            <CheckboxField
              label={<span className="font-medium">{SERVER_LABEL[server] ?? server}</span>}
              checked={allOn}
              disabled={names.length === 0}
              onChange={(checked) => toggle(names, checked)}
            />
            <ul className="mt-1 space-y-1 pl-6">
              {list.map((t) => (
                <li key={t.exposed}>
                  <CheckboxField
                    label={<span className="truncate font-mono text-xs">{t.exposed}</span>}
                    checked={t.enabledInChat && t.available}
                    disabled={!t.available || t.schemaError !== null}
                    onChange={(checked) => toggle([t.exposed], checked)}
                  />
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}
