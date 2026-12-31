import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Dialog } from "radix-ui";
import {
  Archive,
  ArchiveRestore,
  ArrowLeftRight,
  Boxes,
  CalendarClock,
  Check,
  Cloud,
  Download,
  Eye,
  Film,
  GitBranch,
  HardDrive,
  Keyboard,
  MessageSquare,
  Mic,
  Monitor,
  Moon,
  Network,
  Palette,
  PanelsTopLeft,
  Plus,
  Scale,
  Search,
  Settings,
  Sun,
  SunMoon,
  UserRound,
  X,
} from "lucide-react";
import { newestBranchPoint } from "../lib/branchFrom";
import { focusInputIfLost, isFocusLost } from "../lib/focusInput";
import { formatBytes } from "../lib/format";
import { loadTheme, type ThemeChoice } from "../lib/theme";
import { switchTheme } from "../lib/themeSwitch";
import * as ipc from "../lib/ipc";
import type { ChatSummary, ModelOption, SavedPrompt } from "../lib/types";
import {
  CHAT_WORDS,
  COMMAND_PALETTE,
  EXPORT_WORDS,
  HANDS_FREE,
  SAVED_PROMPT_WORDS,
  SCHEDULES,
  SETTINGS_PLAIN_WORDS,
} from "../lib/words";
import { toErrorInfo, turnChatId, useApp } from "../store/app";
import { useConnect } from "../store/connect";
import { useHandsFree } from "../store/handsfree";
import { startPersona } from "../store/startPersona";
import { useStudio } from "../store/studio";
import { composerActions } from "./composerActions";
import { setActiveSplitPeer } from "./connect/SplitLoadControl";
import { FillBlanks } from "./FillBlanks";
import { visiblePath } from "./FolderChip";
import { fillBlanks, parseBlanks } from "./settings/blanks";
import { SETTINGS_SECTIONS } from "./settings/sections";
import { MovingLight } from "./light/MovingLight";
import { FOCUS_RING } from "./ui/styles";
import { useChatSearch } from "./useChatSearch";

type GroupKey = keyof typeof COMMAND_PALETTE.groups;

interface PaletteItem {
  id: string;
  group: GroupKey;
  label: string;
  detail?: string;
  badge?: string;
  keywords: string;
  icon: ReactNode;
  active?: boolean;
  /** [1.1.0 V4] The app's search found it for what is typed. */
  found?: boolean;
  /** [1.1.0 V4] It opens a chat, so the keyboard ends in it or where it was, never on the page. */
  opensChat?: boolean;
  onSelect: () => void;
}

const GROUP_ORDER: readonly GroupKey[] = ["actions", "models", "personas", "chats", "settings"];

/** The row that is selected: which one, and its place in the list. */
interface Selected {
  id: string | null;
  index: number;
}
/** The first row, whichever it is. */
const FIRST: Selected = { id: null, index: 0 };

/** What the list shows: its rows, and how the search in the chats stands. */
interface Shown {
  rows: PaletteItem[];
  found: boolean;
  pending: boolean;
  failed: boolean;
}

function modelSourceKind(option: ModelOption): "local" | "computer" | "network" | "online" {
  if (option.source === "local") return "local";
  if (option.source === "computer" || option.deviceId) return "computer";
  if (option.place === "localNetwork" || option.place === "thisComputer") return "network";
  return "online";
}

function modelIcon(kind: ReturnType<typeof modelSourceKind>): ReactNode {
  switch (kind) {
    case "local":
      return <HardDrive size={14} aria-hidden className="shrink-0 text-fg-muted" />;
    case "computer":
      return <Monitor size={14} aria-hidden className="shrink-0 text-fg-muted" />;
    case "network":
      return <Network size={14} aria-hidden className="shrink-0 text-fg-muted" />;
    case "online":
      return <Cloud size={14} aria-hidden className="shrink-0 text-fg-muted" />;
  }
}

function themeLabel(theme: ThemeChoice): string {
  switch (theme) {
    case "dark":
      return "Switch to dark mode";
    case "light":
      return "Switch to light mode";
    case "system":
      return "Match system theme";
  }
}

/** The id of the row at `index`, for the search box to name the one selected. */
const optionId = (index: number) => `command-palette-option-${index}`;

function matches(item: PaletteItem, query: string): boolean {
  const q = query.trim().toLowerCase();
  // The app looked in the messages too, which are not here to look in.
  if (!q || item.found) return true;
  // [1.1.0 V4] A recent chat by its title alone, as the app's search will find it: no row shows
  // that the answer then takes away.
  const words = item.group === "chats" ? "" : `${item.detail ?? ""} ${item.badge ?? ""} ${item.keywords}`;
  const hay = `${item.label} ${words}`.toLowerCase();
  return q.split(/\s+/).every((part) => hay.includes(part));
}

/** Whether a key press belongs to an input method: the Enter or Esc that ends its word (229: WebKit
 *  ends the composition before it sends the key). */
const isInputMethods = (e: KeyboardEvent) => e.isComposing || e.keyCode === 229;

/** An Enter that ran something may still be held down. Until it is let go it presses nothing more:
 *  not Close in the dialog the row opened, and not Send in the message box. */
function dropHeldEnter() {
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Enter" || !e.repeat) return done();
    e.preventDefault();
    e.stopPropagation();
  };
  const done = () => {
    window.removeEventListener("keydown", onKeyDown, true);
    window.removeEventListener("keyup", done, true);
  };
  window.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("keyup", done, true);
}

/** The keyboard to the message box of the chat on screen, when nothing has it. */
function toMessageBox() {
  if (useStudio.getState().view === "chat") focusInputIfLost();
}

/** Universal Mod+P command palette for instant model switching, searching every chat, acting on the
 *  open one, starting a persona, settings, and actions. */
export function CommandPalette(props: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState<Selected>(FIRST);
  const [theme, setTheme] = useState<ThemeChoice>(() => loadTheme());
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  /** What had the keyboard when the palette opened: the page when nothing had it. Null when it goes
   *  to the message box instead. */
  const cameFrom = useRef<HTMLElement | null>(null);
  const [savedPrompts, setSavedPrompts] = useState<SavedPrompt[]>([]);
  /** A persona whose blanks are being asked for. */
  const [filling, setFilling] = useState<{ persona: SavedPrompt; blanks: string[] } | null>(null);

  const chats = useApp((s) => s.chats);
  const activeChatId = useApp((s) => s.activeChatId);
  const detail = useApp((s) => s.detail);
  const runtime = useApp((s) => s.runtime);
  const modelOptions = useApp((s) => s.modelOptions);
  const workbenchOpen = useApp((s) => s.workbench.open);
  const newChat = useApp((s) => s.newChat);
  const openChat = useApp((s) => s.openChat);
  const pickModel = useApp((s) => s.pickModel);
  const openWorkbench = useApp((s) => s.openWorkbench);
  const closeWorkbench = useApp((s) => s.closeWorkbench);
  const forkChat = useApp((s) => s.forkChat);
  const setChatArchived = useApp((s) => s.setChatArchived);
  const showError = useApp((s) => s.showError);
  // While a reply is written, in any chat, or a chat is carried over, no chat can be branched
  // (`forkChat` does nothing then).
  const cannotBranch = useApp((s) => turnChatId(s) !== null || s.carrying !== null);

  const chatShown = useStudio((s) => s.view === "chat");
  const showChat = useStudio((s) => s.showChat);
  const showStudio = useStudio((s) => s.showStudio);
  const showRemix = useStudio((s) => s.showRemix);
  const showVoice = useStudio((s) => s.showVoice);

  const connectStatus = useConnect((s) => s.status);

  // Reset search and theme snapshot each time the dialog opens.
  const [wasOpen, setWasOpen] = useState(props.open);
  const turned = props.open !== wasOpen;
  if (turned) {
    setWasOpen(props.open);
    if (props.open) {
      setQuery("");
      setActive(FIRST);
      setTheme(loadTheme());
    }
  }
  const { open } = props;
  const search = useChatSearch(open, query);
  // The saved prompts, read each time it opens; the last ones show until they come.
  useEffect(() => {
    if (!open) return;
    let current = true;
    ipc
      .listSavedPrompts()
      .then((list) => {
        if (current) setSavedPrompts(list);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [open]);

  const close = () => props.onOpenChange(false);

  /** The keyboard goes back to where it was, unless what was chosen has it by now (a dialog, the
   *  message box of another chat). What had it may be gone, as the message box of the chat that was
   *  left is: then the one on screen has it. */
  const giveBack = () => {
    const from = cameFrom.current;
    if (!isFocusLost()) return;
    from?.focus();
    if (from !== document.body && isFocusLost()) toMessageBox();
  };

  const hasMessages = (detail?.messages.length ?? 0) > 0;
  /** The chat that is on screen, for the actions on it: none in Studio or Voice. */
  const chatHere = chatShown && detail !== null && detail.chat.id === activeChatId ? activeChatId : null;
  const archived = detail?.chat.archived ?? false;
  const branchAt = useMemo(
    () => (detail === null ? null : newestBranchPoint(detail.messages, cannotBranch)),
    [detail, cannotBranch],
  );

  const items = useMemo<PaletteItem[]>(() => {
    const run = (fn: () => unknown) => () => {
      close();
      void Promise.resolve(fn()).catch((e: unknown) => showError(toErrorInfo(e)));
    };
    /** Shows the chat that `go` opens. It may come after the palette is gone, and takes the message
     *  box the keyboard was given back to with the chat that was left. */
    const runToChat = (go: () => Promise<void>) =>
      run(() => {
        showChat();
        return go().finally(toMessageBox);
      });

    const actions: PaletteItem[] = [
      {
        id: "action:new-chat",
        group: "actions",
        label: "New chat",
        detail: "Start a fresh conversation",
        keywords: "new chat conversation start",
        icon: <Plus size={14} aria-hidden className="shrink-0 text-accent" />,
        opensChat: true,
        onSelect: runToChat(newChat),
      },
      {
        id: "action:hands-free-act",
        group: "actions",
        label: HANDS_FREE.openDoIt,
        detail: HANDS_FREE.modeHelp.act,
        keywords: "hands free skydive autopilot voice vision screen do it",
        icon: <Eye size={14} aria-hidden className="shrink-0 text-accent" />,
        onSelect: run(() => useHandsFree.getState().open("act")),
      },
      {
        id: "action:hands-free-guide",
        group: "actions",
        label: HANDS_FREE.openGuide,
        detail: HANDS_FREE.modeHelp.guide,
        keywords: "hands free skydive guide me show me highlight screen",
        icon: <Eye size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => useHandsFree.getState().open("guide")),
      },
      {
        id: "action:browse-models",
        group: "actions",
        label: "Find and download models",
        detail: "Browse models that fit this computer",
        keywords: "browse download hugging face recommended models",
        icon: <Download size={14} aria-hidden className="shrink-0 text-accent" />,
        onSelect: run(() => window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }))),
      },
      {
        id: "action:installed-models",
        group: "actions",
        label: "Installed models",
        detail: "Manage, unload, or configure downloaded models",
        keywords: "installed local models manage unload gguf",
        icon: <Boxes size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => window.dispatchEvent(new CustomEvent("app:open-models", { detail: "installed" }))),
      },
      {
        id: "action:compare-models",
        group: "actions",
        label: "Compare models",
        detail: "Compare speed, fit, and features side by side",
        keywords: "compare benchmark models side by side",
        icon: <Scale size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => window.dispatchEvent(new CustomEvent("app:open-models", { detail: "compare" }))),
      },
      {
        id: "action:studio",
        group: "actions",
        label: "Open Studio",
        detail: "Generate pictures and video locally or in the cloud",
        keywords: "studio image picture video generate create",
        icon: <Palette size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => {
          showStudio("image");
          showRemix(false);
        }),
      },
      {
        id: "action:remix",
        group: "actions",
        label: "Open Studio Remix",
        detail: "Multi-shot storyboard, ingredients, and timeline",
        keywords: "studio remix flow video storyboard timeline",
        icon: <Film size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => {
          showStudio("image");
          showRemix(true);
        }),
      },
      {
        id: "action:voice",
        group: "actions",
        label: "Open Voice",
        detail: "Text to speech, voice cloning, books, and transcripts",
        keywords: "voice speech tts audio transcribe books",
        icon: <Mic size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => showVoice()),
      },
    ];

    if (activeChatId !== null && hasMessages) {
      actions.push({
        id: "action:find-in-chat",
        group: "actions",
        label: "Find in this chat",
        detail: "Search messages in the open conversation",
        keywords: "find search in chat messages ctrl f",
        icon: <Search size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => {
          showChat();
          window.dispatchEvent(new Event("app:find-in-chat"));
        }),
      });
    }

    // [1.1.0 V4] What the chat's More menu and the button under its newest reply do.
    if (chatHere !== null) {
      const id = chatHere;
      actions.push(
        {
          id: "action:export-chat",
          group: "actions",
          label: EXPORT_WORDS.menuItem,
          detail: COMMAND_PALETTE.chat.exportDetail,
          keywords: "export save this chat markdown html web page pdf print file",
          icon: <Download size={14} aria-hidden className="shrink-0 text-fg-muted" />,
          onSelect: run(() => window.dispatchEvent(new CustomEvent("app:export-chat", { detail: id }))),
        },
        {
          id: "action:repeat-chat",
          group: "actions",
          label: SCHEDULES.menuItem,
          detail: COMMAND_PALETTE.chat.repeatDetail,
          keywords: "repeat schedule scheduled task this chat daily weekly automate",
          icon: <CalendarClock size={14} aria-hidden className="shrink-0 text-fg-muted" />,
          onSelect: run(() => window.dispatchEvent(new CustomEvent("app:repeat-chat", { detail: id }))),
        },
      );
      if (branchAt !== null) {
        actions.push({
          id: "action:branch-chat",
          group: "actions",
          label: CHAT_WORDS.fork,
          detail: COMMAND_PALETTE.chat.branchDetail,
          keywords: "branch fork copy this chat new",
          icon: <GitBranch size={14} aria-hidden className="shrink-0 text-fg-muted" />,
          onSelect: run(() => forkChat(id, branchAt)),
        });
      }
      actions.push({
        id: "action:archive-chat",
        group: "actions",
        label: archived ? COMMAND_PALETTE.chat.unarchive : COMMAND_PALETTE.chat.archive,
        detail: archived ? COMMAND_PALETTE.chat.unarchiveDetail : COMMAND_PALETTE.chat.archiveDetail,
        keywords: "archive unarchive archived hide put away restore",
        icon: archived ? (
          <ArchiveRestore size={14} aria-hidden className="shrink-0 text-fg-muted" />
        ) : (
          <Archive size={14} aria-hidden className="shrink-0 text-fg-muted" />
        ),
        onSelect: run(() => setChatArchived(id, !archived)),
      });
    }

    if (activeChatId !== null) {
      actions.push({
        id: "action:toggle-workbench",
        group: "actions",
        label: workbenchOpen ? "Hide side panel" : "Show side panel",
        detail: "Artifacts, task list, sources, and context",
        keywords: "workbench panel artifacts sources context side",
        icon: <PanelsTopLeft size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => (workbenchOpen ? closeWorkbench() : openWorkbench())),
      });
    }

    const devices = connectStatus?.devices ?? [];
    if (devices.length > 0) {
      const peer = devices.find((d) => d.borrowMemory) ?? devices[0]!;
      const splitOn = Boolean(peer.borrowMemory);
      actions.push({
        id: "action:toggle-split",
        group: "actions",
        label: splitOn ? `Turn off split load with ${peer.name}` : `Share model load with ${peer.name}`,
        detail: "Auto-balance memory across both computers on your home network",
        keywords: `split share load memory computers ${peer.name}`,
        icon: <ArrowLeftRight size={14} aria-hidden className="shrink-0 text-accent" />,
        onSelect: run(() => setActiveSplitPeer(devices, peer.id, !splitOn)),
      });
    }

    const themeOptions: ThemeChoice[] = ["dark", "light", "system"];
    for (const nextTheme of themeOptions) {
      const icon =
        nextTheme === "dark" ? (
          <Moon size={14} aria-hidden className="shrink-0 text-fg-muted" />
        ) : nextTheme === "light" ? (
          <Sun size={14} aria-hidden className="shrink-0 text-fg-muted" />
        ) : (
          <SunMoon size={14} aria-hidden className="shrink-0 text-fg-muted" />
        );
      actions.push({
        id: `action:theme-${nextTheme}`,
        group: "actions",
        label: themeLabel(nextTheme),
        badge: theme === nextTheme ? COMMAND_PALETTE.active : undefined,
        keywords: `theme appearance color mode ${nextTheme}`,
        icon,
        active: theme === nextTheme,
        onSelect: run(() => {
          switchTheme(nextTheme);
          setTheme(nextTheme);
        }),
      });
    }

    actions.push(
      {
        id: "action:shortcuts",
        group: "actions",
        label: "Keyboard shortcuts",
        detail: "View every keyboard shortcut in the app",
        keywords: "keyboard shortcuts hotkeys keys help",
        icon: <Keyboard size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => window.dispatchEvent(new Event("app:open-shortcuts"))),
      },
      {
        id: "action:settings",
        group: "actions",
        label: "Open Settings",
        detail: "Preferences, models, permissions, and computers",
        keywords: "settings preferences options configure",
        icon: <Settings size={14} aria-hidden className="shrink-0 text-fg-muted" />,
        onSelect: run(() => window.dispatchEvent(new Event("app:open-settings"))),
      },
    );

    const activeRef =
      detail?.chat.modelRef ??
      (runtime?.state === "ready" || runtime?.state === "starting"
        ? runtime.modelPath
          ? `local:${runtime.modelPath}`
          : null
        : null);

    const models: PaletteItem[] = modelOptions
      .filter((o) => !o.cantOpen)
      .map((o) => {
        const kind = modelSourceKind(o);
        const name = visiblePath(o.friendlyName || o.label);
        const facts = [
          COMMAND_PALETTE.sources[kind],
          o.quant,
          o.sizeBytes != null ? formatBytes(o.sizeBytes) : null,
        ].filter((part): part is string => Boolean(part));
        const selected = activeRef === o.ref;
        return {
          id: `model:${o.ref}`,
          group: "models",
          label: name,
          detail: facts.join(" · "),
          badge: selected ? COMMAND_PALETTE.active : undefined,
          keywords: `${o.label} ${o.friendlyName ?? ""} ${o.quant ?? ""} ${o.computerName ?? ""} model switch`,
          icon: modelIcon(kind),
          active: selected,
          onSelect: run(() => pickModel(o.ref)),
        };
      });

    // [1.1.0 V4] The saved prompts that start a chat, as the "/" list of the message box has them.
    const modelLabels = new Map(modelOptions.map((o) => [o.ref, visiblePath(o.friendlyName || o.label)]));
    const personas: PaletteItem[] = composerActions({ skills: [], skillsOn: false, savedPrompts, modelLabels }).flatMap(
      ({ id, label, hint, keywords, action }) => {
        if (action.kind !== "prompt" || !action.isPersona) return [];
        const persona = action.prompt;
        return {
          id,
          group: "personas" as const,
          label,
          detail: hint,
          keywords: `persona ${keywords.join(" ")}`,
          icon: <UserRound size={14} aria-hidden className="shrink-0 text-fg-muted" />,
          onSelect: run(() => {
            // Its blanks are asked for first, as there.
            const parsed = parseBlanks(persona.text);
            if (parsed.ok && parsed.blanks.length > 0) setFilling({ persona, blanks: parsed.blanks });
            else return startPersona(persona, fillBlanks(persona.text, {}));
          }),
        };
      },
    );

    const chatRow = (c: ChatSummary, isFound: boolean): PaletteItem => ({
      id: `chat:${c.id}`,
      group: "chats",
      label: c.title,
      detail: c.snippet ?? undefined,
      badge: c.id === activeChatId ? COMMAND_PALETTE.active : undefined,
      keywords: "",
      icon: <MessageSquare size={14} aria-hidden className="shrink-0 text-fg-muted" />,
      active: c.id === activeChatId,
      found: isFound,
      opensChat: true,
      onSelect: runToChat(() => openChat(c.id)),
    });
    // [1.1.0 V4] The chats a search found take the place of the recent ones. An answer that was cut
    // has only the newest: a recent chat it leaves out (pinned chats are among those however old
    // they are) stays where it was, above them, while its title matches.
    const recent = chats.slice(0, 8);
    const hits = search.chats;
    const left = hits === null ? recent : search.cut ? recent.filter((c) => !hits.some((hit) => hit.id === c.id)) : [];
    const listedChats = [...left.map((c) => chatRow(c, false)), ...(hits ?? []).map((c) => chatRow(c, true))];

    const settings: PaletteItem[] = SETTINGS_SECTIONS.map((s) => ({
      id: `settings:${s.value}`,
      group: "settings",
      label: s.label,
      detail: SETTINGS_PLAIN_WORDS.leads[s.value],
      keywords: `settings ${s.label} ${s.keywords.join(" ")}`,
      icon: <Settings size={14} aria-hidden className="shrink-0 text-fg-muted" />,
      onSelect: run(() => window.dispatchEvent(new CustomEvent("app:open-settings", { detail: s.value }))),
    }));

    return [...actions, ...models, ...personas, ...listedChats, ...settings];
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    activeChatId,
    archived,
    branchAt,
    chatHere,
    chats,
    closeWorkbench,
    connectStatus,
    detail?.chat.modelRef,
    forkChat,
    hasMessages,
    modelOptions,
    newChat,
    openChat,
    openWorkbench,
    pickModel,
    runtime?.modelPath,
    runtime?.state,
    savedPrompts,
    search.chats,
    search.cut,
    setChatArchived,
    showChat,
    showError,
    showRemix,
    showStudio,
    showVoice,
    theme,
    workbenchOpen,
  ]);

  const found = search.chats !== null;
  const now = useMemo<Shown>(
    () => ({
      rows: items.filter((item) => matches(item, query)),
      found,
      pending: search.pending,
      failed: search.failed,
    }),
    [items, found, search.pending, search.failed, query],
  );
  // [1.1.0 V4] A palette that closed stays on screen while it fades out (styles.css, 130 ms), as it
  // was: neither the search that ends with it nor the chat it opened changes a row meanwhile.
  const [last, setLast] = useState(now);
  if (open && last !== now) setLast(now);
  const shown = open ? now : last;
  const filtered = shown.rows;
  // The selection is a row, not a place: rows that come above it (the chats a search finds, the
  // personas) do not move it to another one. When its row is gone, the one in its place has it.
  const at = active.id === null ? -1 : filtered.findIndex((item) => item.id === active.id);
  const activeIndex = at >= 0 ? at : Math.max(0, Math.min(active.index, filtered.length - 1));
  const chosen = filtered[activeIndex];
  // The first row, too, is held on to from the moment it shows. (Not in the drawing that opens the
  // palette, which still has the last search's rows.)
  if (!turned && chosen && (chosen.id !== active.id || activeIndex !== active.index)) {
    setActive({ id: chosen.id, index: activeIndex });
  }
  const select = (index: number) => {
    if (open) setActive({ id: filtered[index]?.id ?? null, index });
  };
  /** Runs a row, once: a second press (a double click's) while the palette fades out runs nothing. */
  const choose = (item: PaletteItem) => {
    if (!open) return;
    // From the page there is nowhere to go back to, and what is typed next is for that chat.
    if (item.opensChat && cameFrom.current === document.body) cameFrom.current = null;
    item.onSelect();
  };

  useEffect(() => {
    if (!props.open) return;
    const el = listRef.current?.querySelector<HTMLElement>(`[data-palette-index="${activeIndex}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [props.open, activeIndex, search.chats]);

  const grouped = useMemo(() => {
    const map = new Map<GroupKey, { item: PaletteItem; index: number }[]>();
    filtered.forEach((item, index) => {
      const list = map.get(item.group) ?? [];
      list.push({ item, index });
      map.set(item.group, list);
    });
    return GROUP_ORDER.filter((g) => map.has(g)).map((group) => ({
      group,
      rows: map.get(group)!,
    }));
  }, [filtered]);

  function onKeyDown(e: React.KeyboardEvent) {
    if (isInputMethods(e.nativeEvent)) return;
    if (e.key === "ArrowDown") {
      if (filtered.length === 0) return;
      e.preventDefault();
      select((activeIndex + 1) % filtered.length);
    } else if (e.key === "ArrowUp") {
      if (filtered.length === 0) return;
      e.preventDefault();
      select((activeIndex - 1 + filtered.length) % filtered.length);
    } else if (e.key === "Enter") {
      if (!chosen) return;
      e.preventDefault();
      choose(chosen);
    }
  }

  return (
    <>
      <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
        <Dialog.Portal>
          <Dialog.Overlay className="dialog-overlay fixed inset-0" />
          <Dialog.Content
            data-command-palette
            onOpenAutoFocus={(e) => {
              e.preventDefault();
              cameFrom.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
              inputRef.current?.focus();
            }}
            onCloseAutoFocus={(e) => {
              e.preventDefault();
              giveBack();
            }}
            onKeyDownCapture={(e) => {
              if (e.key !== "Enter" || isInputMethods(e.nativeEvent)) return;
              if (e.repeat) {
                // Held down since before the palette opened, or since its last press: not a press.
                e.preventDefault();
                e.stopPropagation();
              } else dropHeldEnter();
            }}
            onEscapeKeyDown={(e) => {
              if (isInputMethods(e)) e.preventDefault();
              else if (query.trim() !== "") {
                e.preventDefault();
                setQuery("");
                setActive(FIRST);
              }
            }}
            className="fixed top-[14%] left-1/2 flex max-h-[min(34rem,calc(100vh-8rem))] w-[36rem] max-w-[92vw] -translate-x-1/2 flex-col overflow-hidden rounded-2xl border border-border bg-surface shadow-pop"
          >
            <Dialog.Title className="sr-only">{COMMAND_PALETTE.title}</Dialog.Title>
            <Dialog.Description className="sr-only">{COMMAND_PALETTE.description}</Dialog.Description>
            <div className="flex items-center gap-2.5 border-b border-border px-4 py-3">
              <Search size={16} aria-hidden className="shrink-0 text-fg-muted" />
              <input
                ref={inputRef}
                type="text"
                role="combobox"
                aria-expanded="true"
                aria-controls="command-palette-list"
                aria-activedescendant={filtered.length > 0 ? optionId(activeIndex) : undefined}
                aria-label={COMMAND_PALETTE.placeholder}
                data-palette-input
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setActive(FIRST);
                }}
                onKeyDown={onKeyDown}
                placeholder={COMMAND_PALETTE.placeholder}
                className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-fg-muted"
              />
              {query !== "" && (
                <button
                  type="button"
                  aria-label={COMMAND_PALETTE.clear}
                  onClick={() => {
                    setQuery("");
                    setActive(FIRST);
                    inputRef.current?.focus();
                  }}
                  className={`grid size-6 shrink-0 place-items-center rounded-md text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
                >
                  <X size={13} aria-hidden />
                </button>
              )}
              <kbd className="hidden shrink-0 rounded-md tint px-1.5 py-0.5 font-mono text-xs text-fg-muted sm:inline-block">
                Esc
              </kbd>
            </div>

            <div
              ref={listRef}
              id="command-palette-list"
              role="listbox"
              aria-label={COMMAND_PALETTE.title}
              className="relative isolate min-h-0 flex-1 scroll-py-6 overflow-y-auto fade-foot p-2 pb-6"
            >
              <MovingLight within={listRef} watch={`${activeIndex} ${query} ${filtered.map((item) => item.id).join()}`} className="lit-row" />
              {grouped.length === 0 ? (
                <p role="status" className="px-3 py-8 text-center text-sm text-fg-muted">
                  {shown.pending ? COMMAND_PALETTE.searching : COMMAND_PALETTE.empty}
                </p>
              ) : (
                grouped.map(({ group, rows }) => (
                  <div key={group} className="mb-2 last:mb-0">
                    <p className="px-2.5 pt-1.5 pb-1 text-xs font-medium text-fg-muted">
                      {group === "chats" && shown.found ? COMMAND_PALETTE.foundChats : COMMAND_PALETTE.groups[group]}
                    </p>
                    {rows.map(({ item, index }) => {
                      const selected = index === activeIndex;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          id={optionId(index)}
                          role="option"
                          aria-selected={selected}
                          data-palette-index={index}
                          data-palette-item={item.id}
                          // Only a pointer that moved: rows that move under a still one are not chosen.
                          onMouseMove={(e) => {
                            if (e.movementX !== 0 || e.movementY !== 0) select(index);
                          }}
                          onClick={() => choose(item)}
                          className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm text-fg ${selected ? "" : "hover:bg-bg-muted/70"} ${FOCUS_RING}`}
                        >
                          {item.icon}
                          <span className="min-w-0 flex-1">
                            <span className="block truncate font-medium">{item.label}</span>
                            {item.detail && (
                              <span className="block truncate text-xs text-fg-muted">{item.detail}</span>
                            )}
                          </span>
                          {item.badge && (
                            <span className="inline-flex shrink-0 items-center gap-1 rounded-full tint px-2 py-0.5 text-xs text-fg-muted">
                              {item.active && <Check size={11} aria-hidden className="text-accent" />}
                              {item.badge}
                            </span>
                          )}
                        </button>
                      );
                    })}
                  </div>
                ))
              )}
            </div>

            {shown.failed && (
              <p role="status" className="px-4 py-1.5 text-xs text-warning">
                {COMMAND_PALETTE.searchFailed}
              </p>
            )}
            <div className="flex items-center justify-between groove px-4 py-2 text-xs text-fg-muted">
              <span>{COMMAND_PALETTE.hint}</span>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
      {filling && (
        <FillBlanks
          open
          title={filling.persona.name}
          subtitle={SAVED_PROMPT_WORDS.startsNewChat}
          fields={filling.blanks.map((name) => ({ name, required: true }))}
          submitLabel={SAVED_PROMPT_WORDS.fillStartChat}
          onCancel={() => {
            setFilling(null);
            requestAnimationFrame(giveBack);
          }}
          onSubmit={(values) => {
            setFilling(null);
            void startPersona(filling.persona, fillBlanks(filling.persona.text, values));
          }}
        />
      )}
    </>
  );
}
