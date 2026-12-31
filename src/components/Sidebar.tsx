import { Fragment, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { Archive, ArchiveRestore, Boxes, Command, Eye, FolderPlus, Hand, Pin, PinOff, Plus, Search, Settings, Trash2, Pencil, X } from "lucide-react";
import { AlertDialog } from "radix-ui";
import { toErrorInfo, turnChatId, useApp } from "../store/app";
import { useDownloads } from "../store/downloads";
import { isHandsFreeActive, useHandsFree } from "../store/handsfree";
import { useProjects } from "../store/projects";
import { runningCount, useStudio } from "../store/studio";
import { APP_NAME } from "../lib/app";
import { chatGroup } from "../lib/format";
import * as ipc from "../lib/ipc";
import type { ChatSummary } from "../lib/types";
import { isMac } from "../lib/shortcut";
import {
  ARCHIVE_WORDS,
  CHAT_GROUP_WORDS,
  COMMAND_PALETTE,
  DELETE_CHAT,
  HANDS_FREE,
  PROJECT_WORDS,
  SECTION_TABS,
  SIDEBAR_WORDS,
  STUDIO_NAV,
  VOICE_NAV,
  backendWords,
  studioButtonLabel,
  studioTabTip,
} from "../lib/words";
import { localModelName, runtimeModelText } from "../lib/modelName";
import { BrandMark, StateWindow } from "./Brand";
import { visiblePath } from "./FolderChip";
import { ListMotion } from "./light/ListMotion";
import { MovingLight } from "./light/MovingLight";
import { Changing } from "./light/Changing";
import { Scene } from "./light/Scene";
import { MoveToProjectMenu } from "./MoveToProjectMenu";
import { ProjectList } from "./ProjectList";
import { UPDATE_BOX_SPACE } from "./UpdateBox";
import { ICON_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";
import { SwitchField } from "./ui/SwitchField";
import { Tip } from "./ui/Tip";

/** [0.3.0 C4] A button of the sidebar's top row (Models, Studio, Settings, and any section added
 *  beside them): Studio's small icon button. The section that is shown (`aria-current="page"`)
 *  takes the accent on its ground and icon, as a pressed toggle of Studio's top bar does, so it
 *  never looks like a button the pointer is merely over. One string for all of them: a new
 *  section's button takes it as it is and sets `aria-current`. */
export const SECTION_BUTTON = `relative ${ICON_BUTTON} aria-[current=page]:bg-accent/10 aria-[current=page]:text-accent`;

/** Arrow keys, Home and End move between the section tabs, and a tab that gets the focus is shown
 *  (the tabs follow the keyboard, as tabs do). Only the selected tab is in the Tab order. */
function moveAmongSections(e: KeyboardEvent<HTMLElement>) {
  if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
  const tabs = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('[role="tab"]'));
  const at = tabs.indexOf(document.activeElement as HTMLButtonElement);
  if (at < 0) return;
  const to =
    e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : (at + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
  e.preventDefault();
  const target = tabs[to];
  target?.focus();
  target?.click();
}

/** The section tabs (Chat, Studio, Voice): a labelled segmented row. The shown section is the
 *  selected tab (`aria-selected`), on the light that goes from tab to tab (MovingLight). */
const SECTION_TAB =
  "relative min-w-0 flex-1 whitespace-nowrap rounded-md px-2 py-1.5 text-center text-sm font-medium text-fg-muted " +
  "hover:text-fg aria-selected:text-fg " +
  "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring";

/** [0.3.0 C4] The open chat's row: a card in the light, with the lamp at its side (`.row-lit` in
 *  styles/light.css, which has its colours for both themes). */
const CURRENT_ROW = "row-lit";

/** A chat row's Rename and Delete, over the end of the row. See-through until wanted, never
 *  `display: none`, which takes a button out of the tab order: they show while the pointer is
 *  over the row or focus is in it (on the chat or on either of them), so the keyboard reaches
 *  them. Where nothing can hover (a touch screen) they are always shown. */
const ROW_ACTIONS =
  "pointer-events-none absolute inset-y-0 right-0 flex items-center opacity-0 group-hover:pointer-events-auto group-hover:opacity-100 group-focus-within:pointer-events-auto group-focus-within:opacity-100 [@media(hover:none)]:pointer-events-auto [@media(hover:none)]:opacity-100";
/** The room the chat's own button leaves for them, only while they show: at rest a title has
 *  the whole row. [1.1.0 V2] Four 28px icon buttons (Pin, Rename, Archive, Delete) take 7rem
 *  (`pr-28`). */
const ROW_ACTIONS_ROOM = "group-hover:pr-28 group-focus-within:pr-28 [@media(hover:none)]:pr-28";

/** [1.1.0 V2] The archived list before it is read. */
const NO_CHATS: ChatSummary[] = [];

/** [0.8.5] Compact 1-click launcher for the floating Hands Free pill with live active dot. */
function HandsFreeLaunchButton(props: { onError: (e: unknown) => void }) {
  const status = useHandsFree((s) => s.status);
  const open = useHandsFree((s) => s.open);
  const active = isHandsFreeActive(status);
  return (
    <button
      type="button"
      onClick={() => void open().catch(props.onError)}
      className={`inline-flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium transition-colors ${FOCUS_RING} ${
        active
          ? "bg-accent/15 text-accent"
          : "text-fg hover:bg-bg-muted"
      }`}
    >
      <Eye size={15} aria-hidden className="shrink-0 text-accent" />
      <span className="min-w-0 flex-1 truncate">{HANDS_FREE.sidebarButton}</span>
      {active && (
        <span
          aria-hidden
          className="pop-on h-2 w-2 shrink-0 rounded-full bg-lamp ring-3 ring-lamp/25"
        />
      )}
    </button>
  );
}

/** What is loaded right now, at the bottom of the list. Opens the model manager. */
function RuntimeChip(props: { onOpenModels: () => void }) {
  const runtime = useApp((s) => s.runtime);
  const options = useApp((s) => s.modelOptions);
  const state = runtime?.state;
  const loaded = state === "ready" || state === "starting";
  // Plain words (D4): "Graphics card (Vulkan)", never "vulkan · Vulkan0".
  const where = runtime?.backend ? backendWords(runtime.backend) : "";
  // File names and paths with their hidden and right-to-left characters as codes, like the
  // header's model menu (a GGUF named "X-\u{202E}fuug.gguf" must not read reversed).
  const unloaded =
    state === "stopped" && runtime?.unloadedPath ? visiblePath(runtime.unloadedPath.split(/[\\/]/).pop() ?? "") : null;
  // [0.4.0] A catalog model shows its catalog name; the tooltip then starts with the file name.
  const named = loaded ? localModelName(runtime?.modelPath ?? null, runtime?.modelName ?? null, options) : null;
  const chipTitle =
    runtime?.modelPath && named && named.text !== named.title
      ? `${visiblePath(named.title)} · ${visiblePath(runtime.modelPath)}`
      : runtime?.modelPath
        ? visiblePath(runtime.modelPath)
        : undefined;
  const tipText = loaded ? chipTitle : "Open the model manager";
  const btn = (
    <button
      type="button"
      onClick={props.onOpenModels}
      className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left hover:bg-bg-muted"
    >
      <StateWindow state={state === "ready" || state === "starting" || state === "failed" ? state : "off"} />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-xs font-medium">
          {loaded ? (
            <bdi dir="ltr">{visiblePath(runtimeModelText(runtime ?? null, options))}</bdi>
          ) : state === "failed" ? (
            "The model did not load"
          ) : unloaded ? (
            <bdi dir="ltr">{unloaded}</bdi>
          ) : (
            "No model loaded"
          )}
        </span>
        <span className="block truncate text-xs text-fg-muted">
          {state === "ready"
            ? runtime?.split?.state === "active"
              ? runtime.split.localPercent != null && runtime.split.remotePercent != null
                ? `Split · ${runtime.split.peerName} ${runtime.split.localPercent}/${runtime.split.remotePercent}%`
                : `Split · ${runtime.split.peerName}`
              : where || "Ready"
            : state === "starting"
              ? runtime?.split?.state === "connecting"
                ? `Connecting to ${runtime.split.peerName}…`
                : "Loading…"
              : unloaded
                ? "Unloaded to free memory"
                : "Runs on this computer"}
        </span>
      </span>
    </button>
  );
  return tipText ? <Tip content={tipText}>{btn}</Tip> : btn;
}

export function Sidebar(props: {
  onOpenSettings: () => void;
  onOpenModels: () => void;
}) {
  const {
    chats,
    chatLimit,
    chatTotal,
    showArchived,
    archivedChats,
    archivedLimit,
    archivedTotal,
    setShowArchived,
    setChatArchived,
    refreshArchivedTotal,
    activeChatId,
    search,
    setSearch,
    loadOlderChats,
    openChat,
    newChat,
    renameChat,
    setChatPinned,
    deleteChat,
    showError,
  } = useApp();
  // [1.1.0 V2] The chats of the side shown (the archived view is a list of its own), how many the
  // list asked for, and how many there are of that kind.
  const listed = showArchived ? (archivedChats ?? NO_CHATS) : chats;
  const limit = showArchived ? archivedLimit : chatLimit;
  const total = showArchived ? archivedTotal : chatTotal;
  // Read here, when the chats change: the switch is offered only while there are archived chats.
  useEffect(() => {
    void refreshArchivedTotal();
  }, [chats, showArchived, refreshArchivedTotal]);
  // [0.0.7 P6] Which chat's reply runs, and which chats wait for an approval: their cards are
  // drawn in their own chat only, so the list marks them.
  const turnChat = useApp(turnChatId);
  const waiting = useApp((s) => s.approvals);
  // 0.1.0 Studio: a chat (or a new one) is shown in the chat view, so going to one leaves
  // Studio; its button says how many runs are working.
  const showChat = useStudio((s) => s.showChat);
  const showStudio = useStudio((s) => s.showStudio);
  const chatShown = useStudio((s) => s.view === "chat");
  const studioShown = useStudio((s) => s.view === "studio");
  // 0.3.0 Voice: the third section; a chat (or a new one) leaves it too.
  const showVoice = useStudio((s) => s.showVoice);
  const voiceShown = useStudio((s) => s.view === "voice");
  const working = useStudio(runningCount);
  const activeDownloads = useDownloads(
    (s) => s.groups.filter((g) => g.status === "downloading" || g.status === "verifying").length,
  );
  // The row whose title is being changed, by its key: a pinned chat of a project is in the list
  // twice, and two boxes would take the focus from each other and close.
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<number | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [upgradeCopies, setUpgradeCopies] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  // What failed from this list (a chat opened, started, renamed or deleted) is said in the app's
  // error notice, never dropped. The list is as it was: the chat keeps its title, or stays.
  const fail = (e: unknown) => showError(toErrorInfo(e));

  // Where the focus goes when a title's box or a deleted chat's row goes away, so that it never
  // falls to the page (the next Tab would start again from the top of the window).
  const navRef = useRef<HTMLElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const tabsRef = useRef<HTMLDivElement>(null);
  /** The first match of `selector` among the chats: in the main list, else in a project. */
  function inChats(selector: string): HTMLElement | null {
    return listRef.current?.querySelector<HTMLElement>(selector) ?? navRef.current?.querySelector<HTMLElement>(selector) ?? null;
  }
  /** A chat's own button. */
  const rowButton = (chatId: number) => inChats(`[data-chat-row="${chatId}"]`);
  const newChatRef = useRef<HTMLButtonElement>(null);
  const archivedSwitch = useRef<HTMLDivElement>(null);
  /** [1.1.0 V2] Where the focus goes when no row is left to take it: New chat, or, in the archived
   *  view, the switch that goes back to the chats. */
  const emptyFocus = () =>
    (showArchived ? archivedSwitch.current?.querySelector<HTMLElement>('[role="switch"]') : null) ?? newChatRef.current;
  // [0.6.5 B13.4] Keep focus on a chat's Pin/Unpin button when pinning moves the row to/from Pinned.
  const focusPinId = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (focusPinId.current === null) return;
    const id = focusPinId.current;
    focusPinId.current = null;
    const pin = inChats(`[data-chat-pin="${id}"]`);
    if (pin) pin.focus();
    // Unpinned, a chat of a folded project is in no list.
    else if (!document.activeElement || document.activeElement === document.body) newChatRef.current?.focus();
  }, [chats, archivedChats]);
  // [1.1.0 V2] A row that was archived (or unarchived) goes when the lists are read: the focus then
  // goes to the row that followed it, else the one before it, never to the page. A project's full
  // list is kept apart (ProjectList), so its changes are watched too.
  useProjects((s) => s.allChatsByProject);
  const afterArchive = useRef<{ row: string; next: string[] } | null>(null);
  useLayoutEffect(() => {
    const pending = afterArchive.current;
    if (!pending || inChats(`[data-row-key="${pending.row}"]`)) return;
    afterArchive.current = null;
    // A person who went elsewhere meanwhile stays there.
    const on = document.activeElement;
    if (on && on !== document.body && on.isConnected) return;
    const next = pending.next.map((key) => inChats(`[data-row-key="${key}"]`)).find((el) => el !== null);
    (next ?? emptyFocus())?.focus();
  });
  /** [1.1.0 V2] Archives a row's chat, or brings it back. */
  function archiveChat(c: ChatSummary, rowKey: string) {
    const rows = Array.from(navRef.current?.querySelectorAll<HTMLElement>("[data-row-key]") ?? []).filter(
      (el) => !el.closest("[inert]"),
    );
    const at = rows.findIndex((el) => el.dataset.rowKey === rowKey);
    afterArchive.current = {
      row: rowKey,
      // The rows after it, then those before it, nearest first. A chat can have two rows.
      next: [...rows.slice(at + 1), ...rows.slice(0, Math.max(at, 0)).reverse()]
        .filter((el) => el.dataset.chatRow !== String(c.id))
        .map((el) => el.dataset.rowKey ?? ""),
    };
    setChatArchived(c.id, !showArchived).catch((e: unknown) => {
      afterArchive.current = null;
      fail(e);
    });
  }
  // [1.1.0 V2] When the list turns to the other side of the archive, what was on the side left goes
  // with it. A title box is dropped: its onBlur does not run for a box taken off the page, so it
  // would come back half typed. A row that has the focus when the view is left from elsewhere (New
  // chat by its key) hands it to the message box, never to the page. The store is heard before the
  // list is drawn again, while that row is still there.
  useEffect(
    () =>
      useApp.subscribe((s, before) => {
        if (s.showArchived === before.showArchived) return;
        const inList = navRef.current?.contains(document.activeElement);
        setEditing(null);
        if (s.showArchived || !inList) return;
        requestAnimationFrame(() => {
          if (!document.activeElement || document.activeElement === document.body) {
            window.dispatchEvent(new Event("app:focus-input"));
          }
        });
      }),
    [],
  );
  // [0.6.5 E2.5] Show the upgrade-copies line in the delete dialog only when upgrade copies exist.
  useEffect(() => {
    if (confirmDelete === null || typeof ipc.appInfo !== "function") return;
    let alive = true;
    ipc
      .appInfo()
      .then((info) => {
        if (alive) setUpgradeCopies(Boolean(info?.upgradeCopies));
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [confirmDelete]);
  // A rename started from the Rename button and ended with Enter or Esc gives the focus back to
  // its chat. One started with a double click on the title is the mouse's, and one ended by a
  // click elsewhere leaves the focus where that click put it.
  const renameFromButton = useRef(false);
  const backToRow = useRef<string | null>(null);
  function endRename(rowKey: string) {
    if (renameFromButton.current) backToRow.current = rowKey;
    setEditing(null);
  }
  useEffect(() => {
    if (editing !== null || backToRow.current === null) return;
    inChats(`[data-row-key="${backToRow.current}"]`)?.focus();
    backToRow.current = null;
  }, [editing]);
  // The Delete button that asked, and what has the focus after Delete in the question: a chat's
  // id, or null for New chat. Undefined: Delete was not chosen there.
  const deleteAsked = useRef<HTMLElement | null>(null);
  const afterDelete = useRef<number | null | undefined>(undefined);

  // [0.5.0 A6] *Show older chats* keeps the focus it was pressed with while the older chats load:
  // it stays on the page until they are in. When the chats that come are the last, the row goes
  // with the list whole, and the focus goes to the first of them, where the reading goes on; it
  // never falls to the page. `olderHadFocus`: the row had the focus when it was pressed, or when
  // the list was last drawn with it.
  const olderRow = useRef<HTMLButtonElement>(null);
  const olderHadFocus = useRef(false);
  const chatsDrawn = useRef(listed.length);
  useLayoutEffect(() => {
    const row = olderRow.current;
    if (row) {
      olderHadFocus.current = document.activeElement === row;
    } else if (olderHadFocus.current) {
      olderHadFocus.current = false;
      // Only when the focus fell to the page: a person who went elsewhere meanwhile stays there.
      const onPage = !document.activeElement || document.activeElement === document.body;
      const next = listed[chatsDrawn.current] ?? listed[listed.length - 1];
      if (onPage && next) rowButton(next.id)?.focus();
    }
    chatsDrawn.current = listed.length;
  });
  // [0.5.0 A6] Whether the list ends with *Show older chats*: it asked for `limit` chats and got
  // that many, so there may be older ones, unless the total (read with the list) says it holds
  // every chat. Not while searching (the list is then what the search found); a search of only
  // spaces is none, as the store reads it.
  const offerOlder = !search.trim() && listed.length === limit && (total === null || total > listed.length);

  useEffect(() => {
    function onFocusSearch() {
      searchRef.current?.focus();
    }
    window.addEventListener("app:focus-search", onFocusSearch);
    return () => window.removeEventListener("app:focus-search", onFocusSearch);
  }, []);

  const projects = useProjects((s) => s.projects);
  const openNewProject = useProjects((s) => s.openNewDialog);
  const projectNames = new Map(projects.map((p) => [p.id, visiblePath(p.name)]));
  const hasProjects = projects.length > 0;
  const actionsRoom = hasProjects
    ? "group-hover:pr-30 group-focus-within:pr-30 [@media(hover:none)]:pr-30"
    : ROW_ACTIONS_ROOM;

  const searching = search.trim().length > 0;
  // Outside search: Pinned holds every pinned chat (including project chats), while day/month
  // groups below hold only chats that do not belong to a project. Inside search, and among the
  // archived chats: one flat list.
  const flat = searching || showArchived;
  const listChats = flat ? listed : listed.filter((c) => c.pinnedAt != null || c.projectId == null);

  function renderChatRow(c: ChatSummary, keyPrefix = "") {
    // The open chat is the current page only while the chat is shown: while Studio is,
    // the Studio button is.
    const current = c.id === activeChatId && !studioShown && !voiceShown;
    const pinned = c.pinnedAt != null;
    const rowKey = `${keyPrefix}${c.id}`;
    const searchProjectName = flat && c.projectId != null ? projectNames.get(c.projectId) : undefined;
    return (
      <li key={rowKey} data-item={rowKey} className="group">
        {editing === rowKey ? (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              const title = draft.trim();
              if (title) renameChat(c.id, title).catch(fail);
              endRename(rowKey);
            }}
          >
            <input
              autoFocus
              aria-label="Chat title"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={() => setEditing(null)}
              onKeyDown={(e) => {
                if (e.key !== "Escape") return;
                // Esc here cancels the rename only. Marked as taken, as a dialog's
                // is, so the window's Esc leaves the reply being written alone.
                e.preventDefault();
                endRename(rowKey);
              }}
              className="w-full rounded-md border border-accent bg-bg px-2 py-1.5 text-sm"
            />
          </form>
        ) : (
          <div
            className={
              "relative flex items-center rounded-lg transition-colors duration-150 " +
              // [0.3.0 C4] The open chat is a card on the list (the surface, a soft
              // shadow and a hairline), with its accent bar.
              (current
                ? CURRENT_ROW
                : "hover:bg-bg-muted/70")
            }
          >
            <button
              type="button"
              data-chat-row={c.id}
              data-row-key={rowKey}
              onClick={() => {
                showChat();
                openChat(c.id).catch(fail);
              }}
              onDoubleClick={() => {
                renameFromButton.current = false;
                setEditing(rowKey);
                setDraft(c.title);
              }}
              className={`min-w-0 flex-1 px-2.5 py-1.5 text-left ${actionsRoom}`}
              aria-current={current ? "page" : undefined}
            >
              <span className="flex items-center gap-1.5">
                <span className="min-w-0 flex-1 truncate text-sm">{c.title}</span>
                {c.startedBy === "schedule" && (
                  <span
                    data-chat-origin="schedule"
                    className="shrink-0 rounded-full tint px-1.5 py-0.5 text-xs text-fg-muted"
                  >
                    Scheduled
                  </span>
                )}
                {c.startedBy === "quickAsk" && (
                  <span
                    data-chat-origin="quickAsk"
                    className="shrink-0 rounded-full tint px-1.5 py-0.5 text-xs text-fg-muted"
                  >
                    Quick ask
                  </span>
                )}
                {pinned && (
                  <span
                    data-chat-mark="pinned"
                    className="shrink-0 text-fg-muted group-hover:opacity-0 group-focus-within:opacity-0 [@media(hover:none)]:opacity-0"
                  >
                    <Pin size={12} aria-hidden />
                    <span className="sr-only">{CHAT_GROUP_WORDS.pinnedLabel}</span>
                  </span>
                )}
                {waiting.some((a) => a.chatId === c.id) ? (
                  <span data-chat-mark="waiting" className="shrink-0 text-warning">
                    <Hand size={12} aria-hidden />
                    <span className="sr-only">Waiting for your approval</span>
                  </span>
                ) : (
                  turnChat === c.id && (
                    <span
                      data-chat-mark="running"
                      className="h-2 w-2 shrink-0 rounded-full bg-lamp"
                    >
                      <span className="sr-only">A reply is running</span>
                    </span>
                  )
                )}
              </span>
              {searchProjectName && (
                <span className="block truncate text-xs text-fg-muted">{searchProjectName}</span>
              )}
              {c.snippet && <span className="block truncate text-xs text-fg-muted">{c.snippet}</span>}
            </button>
            <div className={hasProjects ? `${ROW_ACTIONS} [&>button]:w-6` : ROW_ACTIONS}>
              <button
                type="button"
                data-chat-pin={c.id}
                aria-label={pinned ? CHAT_GROUP_WORDS.unpin(c.title) : CHAT_GROUP_WORDS.pin(c.title)}
                className={ICON_BUTTON}
                onClick={() => {
                  focusPinId.current = c.id;
                  setChatPinned(c.id, !pinned).catch(fail);
                }}
              >
                {pinned ? <PinOff size={13} aria-hidden /> : <Pin size={13} aria-hidden />}
              </button>
              {hasProjects && <MoveToProjectMenu chat={c} />}
              <button
                type="button"
                aria-label={`Rename ${c.title}`}
                className={ICON_BUTTON}
                onClick={() => {
                  renameFromButton.current = true;
                  setEditing(rowKey);
                  setDraft(c.title);
                }}
              >
                <Pencil size={13} aria-hidden />
              </button>
              <button
                type="button"
                aria-label={showArchived ? ARCHIVE_WORDS.unarchiveChat(c.title) : ARCHIVE_WORDS.archiveChat(c.title)}
                className={ICON_BUTTON}
                onClick={(e) => {
                  // The next row moves up under the pointer, so the second press of a double press
                  // is on it: only the first counts (a key press counts none).
                  if (e.detail > 1) return;
                  archiveChat(c, rowKey);
                }}
              >
                {showArchived ? <ArchiveRestore size={13} aria-hidden /> : <Archive size={13} aria-hidden />}
              </button>
              <button
                type="button"
                aria-label={`Delete ${c.title}`}
                // Its icon takes the danger colour under the pointer (a colour on
                // the button itself would lose to the icon button's own).
                className={`group/delete ${ICON_BUTTON}`}
                onClick={(e) => {
                  deleteAsked.current = e.currentTarget;
                  afterDelete.current = undefined;
                  setConfirmDelete(c.id);
                }}
              >
                <Trash2 size={13} aria-hidden className="group-hover/delete:text-danger" />
              </button>
            </div>
          </div>
        )}
      </li>
    );
  }

  return (
    <aside
      className="flex w-64 shrink-0 flex-col side-wall relative z-10"
      aria-label="Chats"
    >
      <div className="flex items-center justify-between px-3 pt-3 pb-2.5">
        <span className="flex items-center gap-2 font-semibold tracking-tight">
          <BrandMark size={24} />
          {APP_NAME}
        </span>
        <div className="flex gap-0.5">
          <Tip content={COMMAND_PALETTE.sidebarTip(isMac)}>
            <button
              type="button"
              className={SECTION_BUTTON}
              aria-label={COMMAND_PALETTE.title}
              onClick={() => window.dispatchEvent(new Event("app:open-palette"))}
            >
              <Command size={16} aria-hidden />
            </button>
          </Tip>
          <Tip content={SIDEBAR_WORDS.models(isMac)}>
            <button
              type="button"
              className={SECTION_BUTTON}
              aria-label="Models"
              onClick={props.onOpenModels}
            >
              <Boxes size={16} aria-hidden />
              {activeDownloads > 0 && (
                <span
                  aria-hidden
                  className="absolute top-1 right-1 size-2 rounded-full bg-accent ring-2 ring-bg-subtle"
                />
              )}
            </button>
          </Tip>
          <Tip content={SIDEBAR_WORDS.settings(isMac)}>
            <button
              type="button"
              className={SECTION_BUTTON}
              aria-label="Settings"
              onClick={props.onOpenSettings}
            >
              <Settings size={16} aria-hidden />
            </button>
          </Tip>
        </div>
      </div>
      <div
        ref={tabsRef}
        role="tablist"
        aria-label={SECTION_TABS.label}
        onKeyDown={moveAmongSections}
        className="niche relative isolate mx-3 mb-2.5 flex rounded-[0.625rem] p-[0.125rem]"
      >
        <MovingLight within={tabsRef} watch={studioShown ? 1 : voiceShown ? 2 : 0} />
        <Tip content={SECTION_TABS.chatTitle}>
          <button
            type="button"
            role="tab"
            aria-selected={chatShown}
            tabIndex={chatShown ? 0 : -1}
            className={SECTION_TAB}
            onClick={() => showChat()}
          >
            {SECTION_TABS.chat}
          </button>
        </Tip>
        <Tip content={studioTabTip(working, isMac)}>
          <button
            type="button"
            role="tab"
            aria-selected={studioShown}
            tabIndex={studioShown ? 0 : -1}
            className={SECTION_TAB}
            aria-label={studioButtonLabel(working)}
            onClick={() => showStudio()}
          >
            {STUDIO_NAV.name}
            {working > 0 && (
              <span
                aria-hidden
                className="ml-1.5 inline-flex min-w-4 items-center justify-center rounded-full bg-accent/8 px-1 text-xs font-semibold text-accent"
              >
                <Changing value={working} />
              </span>
            )}
          </button>
        </Tip>
        <Tip content={VOICE_NAV.titleFor(isMac)}>
          <button
            type="button"
            role="tab"
            aria-selected={voiceShown}
            tabIndex={voiceShown ? 0 : -1}
            className={SECTION_TAB}
            onClick={() => showVoice()}
          >
            {VOICE_NAV.name}
          </button>
        </Tip>
      </div>
      <div className="space-y-2 px-3">
        <div className="flex items-center gap-1.5">
          <Tip content={SIDEBAR_WORDS.newChat(isMac)}>
            <button
              ref={newChatRef}
              type="button"
              onClick={() => {
                showChat();
                newChat().catch(fail);
              }}
              // Quiet in every section: what a person came for is in the middle of the window, and
              // that has the filled button. Only the press moves: its words would fade through its
              // ground.
              className={`raised flex h-9 min-w-0 flex-1 only-press items-center justify-center gap-1.5 rounded-lg px-3 text-sm font-medium ${FOCUS_RING}`}
            >
              <Plus size={16} aria-hidden />
              New chat
            </button>
          </Tip>
          <Tip content={PROJECT_WORDS.newProject}>
            <button
              type="button"
              aria-label={PROJECT_WORDS.newProject}
              onClick={openNewProject}
              className={`raised grid size-9 shrink-0 place-items-center rounded-lg text-fg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <FolderPlus size={15} aria-hidden />
            </button>
          </Tip>
        </div>
        <label className="flex items-center gap-2 niche rounded-lg px-2.5 py-1.5">
          <Search size={14} className="shrink-0 text-fg-muted" aria-hidden />
          <span className="sr-only">{showArchived ? ARCHIVE_WORDS.searchLabel : "Search chats"}</span>
          <input
            ref={searchRef}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape" && search !== "") {
                e.preventDefault();
                e.stopPropagation();
                setSearch("");
              }
            }}
            placeholder={showArchived ? ARCHIVE_WORDS.search(archivedTotal, isMac) : SIDEBAR_WORDS.search(chatTotal, isMac)}
            className="min-w-0 w-full bg-transparent text-sm outline-none placeholder:text-fg-muted"
          />
          {search !== "" && (
            <button
              type="button"
              aria-label="Clear chat search"
              onClick={() => {
                setSearch("");
                searchRef.current?.focus();
              }}
              className={`grid size-5 shrink-0 place-items-center rounded-md text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <X size={12} aria-hidden />
            </button>
          )}
        </label>
        {(showArchived || (archivedTotal ?? 0) > 0) && (
          <div ref={archivedSwitch} className="px-2.5">
            <SwitchField
              label={ARCHIVE_WORDS.switch}
              checked={showArchived}
              onChange={(on) => {
                // The other list is read from its top.
                if (navRef.current) navRef.current.scrollTop = 0;
                // With nothing archived the switch goes as the view does: the focus goes to New chat.
                if (!on && !archivedTotal) newChatRef.current?.focus();
                setShowArchived(on);
              }}
            />
          </div>
        )}
      </div>
      <nav
        ref={navRef}
        className="mt-2 flex-1 overflow-y-auto fade-foot px-2"
        // Room at the end for the update box that floats over the foot of the list, so the
        // last chats can be scrolled above it (UpdateBox.tsx).
        style={{ paddingBottom: `calc(0.75rem + var(${UPDATE_BOX_SPACE}, 0px))` }}
        aria-label="Chat history"
      >
        {!flat && <ProjectList chats={chats} renderChatRow={(c) => renderChatRow(c, "proj-")} />}
        {/* Not while the archived chats are still being read. */}
        {listed.length === 0 && (!showArchived || archivedChats !== null) && (
          <div className="flex flex-col items-center gap-2 px-2 py-6 text-center">
            <Scene name={search ? "search" : "chat"} size="sm" />
            <p className="text-xs text-fg-muted">
              {showArchived
                ? search
                  ? ARCHIVE_WORDS.noMatch
                  : ARCHIVE_WORDS.none
                : search
                  ? "No chats match."
                  : chatTotal === 0 && (archivedTotal ?? 0) > 0
                    ? ARCHIVE_WORDS.allArchived
                    : "No chats yet."}
            </p>
          </div>
        )}
        <ul ref={listRef} className="relative space-y-0.5">
          {listChats.map((c, index) => {
            // Headings by Pinned / day / month, except in search results, which are ordered by match,
            // and among the archived chats, which are one list.
            const group = flat ? null : chatGroup(c);
            const prev = index > 0 ? listChats[index - 1] : undefined;
            const heading = group !== null && (prev === undefined || chatGroup(prev) !== group);
            return (
              <Fragment key={c.id}>
                {heading && (
                  <li
                    aria-hidden
                    data-item={`group-${group}`}
                    className="px-2.5 pt-3 pb-1 text-meta font-medium first:pt-1"
                  >
                    {group}
                  </li>
                )}
                {renderChatRow(c)}
              </Fragment>
            );
          })}
        </ul>
        {/* A chat that is new, goes, is pinned or comes to the top is seen to do so. Not while a
            search is typed: that list is another one at every letter. */}
        <ListMotion list={listRef} items={listChats.map((c) => c.id)} still={searching} />
        {offerOlder && (
          <button
            ref={olderRow}
            type="button"
            data-show-older
            onClick={(e) => {
              olderHadFocus.current = document.activeElement === e.currentTarget;
              loadOlderChats().catch(fail);
            }}
            className={`mt-1 w-full rounded-lg px-2.5 py-1.5 text-left text-sm text-fg-muted hover:bg-bg-muted/70 hover:text-fg ${FOCUS_RING}`}
          >
            {SIDEBAR_WORDS.showOlder}
          </button>
        )}
      </nav>
      <div className="groove space-y-1 p-2">
        <HandsFreeLaunchButton onError={fail} />
        <RuntimeChip onOpenModels={props.onOpenModels} />
      </div>
      <AlertDialog.Root
        open={confirmDelete !== null}
        onOpenChange={(o) => {
          if (!o && !deleting) setConfirmDelete(null);
        }}
      >
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="dialog-overlay fixed inset-0" />
          <AlertDialog.Content
            className="fixed top-1/2 left-1/2 w-96 max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 text-sm shadow-pop"
            // The question has no trigger of its own to give the focus back to. After Cancel
            // it goes back to the Delete button that asked; after Delete, to the chat that
            // followed the deleted one (else the one before it, else New chat).
            onCloseAutoFocus={(e) => {
              e.preventDefault();
              const next = afterDelete.current;
              afterDelete.current = undefined;
              const to =
                next === undefined ? deleteAsked.current : next === null ? null : rowButton(next);
              (to ?? emptyFocus())?.focus();
            }}
          >
            <AlertDialog.Title className="mb-2 text-title">
              {DELETE_CHAT.title}
            </AlertDialog.Title>
            <AlertDialog.Description asChild>
              <div className="mb-4 max-h-[60vh] space-y-2 overflow-y-auto text-fg-muted">
                <p>{DELETE_CHAT.body}</p>
                <p>{DELETE_CHAT.audit}</p>
                {upgradeCopies && <p>{DELETE_CHAT.copies}</p>}
              </div>
            </AlertDialog.Description>
            <div className="flex justify-end gap-2">
              <AlertDialog.Cancel className={SECONDARY_BUTTON} disabled={deleting}>
                {DELETE_CHAT.cancel}
              </AlertDialog.Cancel>
              <AlertDialog.Action
                disabled={deleting}
                className={`rounded-lg bg-danger px-3 py-1.5 text-sm font-medium text-danger-fg hover:bg-danger-hover disabled:opacity-60 ${FOCUS_RING}`}
                onClick={(e) => {
                  e.preventDefault();
                  if (confirmDelete === null || deleting) return;
                  const id = confirmDelete;
                  const at = listed.findIndex((c) => c.id === id);
                  afterDelete.current = (listed[at + 1] ?? listed[at - 1])?.id ?? null;
                  setDeleting(true);
                  deleteChat(id)
                    .catch(fail)
                    .finally(() => {
                      setDeleting(false);
                      setConfirmDelete(null);
                    });
                }}
              >
                {deleting ? DELETE_CHAT.deleting : DELETE_CHAT.confirm}
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </aside>
  );
}
