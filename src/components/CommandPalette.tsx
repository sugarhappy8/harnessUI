import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Dialog } from "radix-ui";
import {
  ArrowLeftRight,
  Boxes,
  Check,
  Cloud,
  Download,
  Eye,
  Film,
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
  X,
} from "lucide-react";
import { formatBytes } from "../lib/format";
import { loadTheme, type ThemeChoice } from "../lib/theme";
import { switchTheme } from "../lib/themeSwitch";
import type { ModelOption } from "../lib/types";
import { COMMAND_PALETTE, HANDS_FREE, SETTINGS_PLAIN_WORDS } from "../lib/words";
import { useApp } from "../store/app";
import { useConnect } from "../store/connect";
import { useHandsFree } from "../store/handsfree";
import { useStudio } from "../store/studio";
import { setActiveSplitPeer } from "./connect/SplitLoadControl";
import { visiblePath } from "./FolderChip";
import { SETTINGS_SECTIONS } from "./settings/sections";
import { MovingLight } from "./light/MovingLight";
import { FOCUS_RING } from "./ui/styles";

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
  onSelect: () => void;
}

const GROUP_ORDER: readonly GroupKey[] = ["actions", "models", "chats", "settings"];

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
  if (!q) return true;
  const hay = `${item.label} ${item.detail ?? ""} ${item.badge ?? ""} ${item.keywords}`.toLowerCase();
  return q.split(/\s+/).every((part) => hay.includes(part));
}

/** Universal Mod+P command palette for instant model switching, chat jumping, settings, and actions. */
export function CommandPalette(props: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const [theme, setTheme] = useState<ThemeChoice>(() => loadTheme());
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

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

  const showChat = useStudio((s) => s.showChat);
  const showStudio = useStudio((s) => s.showStudio);
  const showRemix = useStudio((s) => s.showRemix);
  const showVoice = useStudio((s) => s.showVoice);

  const connectStatus = useConnect((s) => s.status);

  // Reset search and theme snapshot each time the dialog opens.
  const [wasOpen, setWasOpen] = useState(props.open);
  if (props.open !== wasOpen) {
    setWasOpen(props.open);
    if (props.open) {
      setQuery("");
      setActiveIndex(0);
      setTheme(loadTheme());
    }
  }

  const close = () => props.onOpenChange(false);

  const items = useMemo<PaletteItem[]>(() => {
    const run = (fn: () => unknown) => () => {
      close();
      void fn();
    };

    const actions: PaletteItem[] = [
      {
        id: "action:new-chat",
        group: "actions",
        label: "New chat",
        detail: "Start a fresh conversation",
        keywords: "new chat conversation start",
        icon: <Plus size={14} aria-hidden className="shrink-0 text-accent" />,
        onSelect: run(() => {
          showChat();
          return newChat();
        }),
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

    if (activeChatId !== null && (detail?.messages.length ?? 0) > 0) {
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

    const recentChats: PaletteItem[] = chats.slice(0, 8).map((c) => ({
      id: `chat:${c.id}`,
      group: "chats",
      label: c.title,
      detail: c.snippet ?? undefined,
      badge: c.id === activeChatId ? COMMAND_PALETTE.active : undefined,
      keywords: `chat conversation ${c.title} ${c.snippet ?? ""}`,
      icon: <MessageSquare size={14} aria-hidden className="shrink-0 text-fg-muted" />,
      active: c.id === activeChatId,
      onSelect: run(() => {
        showChat();
        return openChat(c.id);
      }),
    }));

    const settings: PaletteItem[] = SETTINGS_SECTIONS.map((s) => ({
      id: `settings:${s.value}`,
      group: "settings",
      label: s.label,
      detail: SETTINGS_PLAIN_WORDS.leads[s.value],
      keywords: `settings ${s.label} ${s.keywords.join(" ")}`,
      icon: <Settings size={14} aria-hidden className="shrink-0 text-fg-muted" />,
      onSelect: run(() => window.dispatchEvent(new CustomEvent("app:open-settings", { detail: s.value }))),
    }));

    return [...actions, ...models, ...recentChats, ...settings];
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    activeChatId,
    chats,
    closeWorkbench,
    connectStatus,
    detail?.chat.modelRef,
    modelOptions,
    newChat,
    openChat,
    openWorkbench,
    pickModel,
    runtime?.modelPath,
    runtime?.state,
    showChat,
    showRemix,
    showStudio,
    showVoice,
    theme,
    workbenchOpen,
  ]);

  const filtered = useMemo(() => items.filter((item) => matches(item, query)), [items, query]);
  const clampedActive = filtered.length === 0 ? 0 : Math.min(activeIndex, filtered.length - 1);

  useEffect(() => {
    if (!props.open) return;
    const el = listRef.current?.querySelector<HTMLElement>(`[data-palette-index="${clampedActive}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [props.open, clampedActive]);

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
    // Enter that accepts an input method's word (229: WebKit ends the composition first).
    if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
    if (e.key === "ArrowDown") {
      if (filtered.length === 0) return;
      e.preventDefault();
      setActiveIndex((i) => (i + 1) % filtered.length);
    } else if (e.key === "ArrowUp") {
      if (filtered.length === 0) return;
      e.preventDefault();
      setActiveIndex((i) => (i - 1 + filtered.length) % filtered.length);
    } else if (e.key === "Enter") {
      const chosen = filtered[clampedActive];
      if (!chosen) return;
      e.preventDefault();
      chosen.onSelect();
    }
  }

  return (
    <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content
          data-command-palette
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            inputRef.current?.focus();
          }}
          onEscapeKeyDown={(e) => {
            if (query.trim() !== "") {
              e.preventDefault();
              setQuery("");
              setActiveIndex(0);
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
              aria-activedescendant={filtered.length > 0 ? optionId(clampedActive) : undefined}
              aria-label={COMMAND_PALETTE.placeholder}
              data-palette-input
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setActiveIndex(0);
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
                  setActiveIndex(0);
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
            <MovingLight within={listRef} watch={`${clampedActive} ${query}`} className="lit-row" />
            {grouped.length === 0 ? (
              <p role="status" className="px-3 py-8 text-center text-sm text-fg-muted">
                {COMMAND_PALETTE.empty}
              </p>
            ) : (
              grouped.map(({ group, rows }) => (
                <div key={group} className="mb-2 last:mb-0">
                  <p className="px-2.5 pt-1.5 pb-1 text-xs font-medium text-fg-muted">
                    {COMMAND_PALETTE.groups[group]}
                  </p>
                  {rows.map(({ item, index }) => {
                    const selected = index === clampedActive;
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
                          if (e.movementX !== 0 || e.movementY !== 0) setActiveIndex(index);
                        }}
                        onClick={item.onSelect}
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

          <div className="flex items-center justify-between groove px-4 py-2 text-xs text-fg-muted">
            <span>{COMMAND_PALETTE.hint}</span>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
