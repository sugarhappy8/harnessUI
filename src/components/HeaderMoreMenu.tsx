// [0.5.0 B1.1, B2.1] The chat header's More ("…") menu.
import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { DropdownMenu } from "radix-ui";
import { Brain, Check, ChevronRight, Ellipsis, FileText, Folder, PanelRight, Wrench } from "lucide-react";
import type { ChatThinkingLevel } from "../lib/types";
import { HEADER, THINKING_HEADER } from "../lib/words";
import { openToolsPanel, useHeader } from "../store/header";
import { setThinkingLevel, thinkingLevelWord, type ThinkingMenuKey } from "./chatThinking";
import { chooseFolder, useChatFolders, useWorkingFolderName } from "./FolderChip";
import { UsageText } from "./UsageLine";
import { ignoreHeldKeys } from "./ui/heldKeys";
import { focusQuietly } from "./ui/quietFocus";
import { HEADER_CONTROL } from "./ui/styles";
import { Tip } from "./ui/Tip";
import { openWithFocus } from "./workbench/usePanelFocus";

export type HeaderMoreItem = "tools" | "folder" | "thinking" | "systemPrompt" | "panel" | "usage";

const ALL_ITEMS: readonly HeaderMoreItem[] = ["tools", "folder", "thinking", "systemPrompt", "panel", "usage"];

export const MORE_MENU_ITEM =
  "flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted";
const ITEM = MORE_MENU_ITEM;

export const THINKING_MENU_OPTIONS: readonly { key: ThinkingMenuKey; level: ChatThinkingLevel }[] = [
  { key: "off", level: "off" },
  { key: "short", level: "short" },
  { key: "medium", level: "medium" },
  { key: "long", level: "long" },
  { key: "model", level: null },
];

export function HeaderMoreMenu(props: {
  chatId: number;
  toolsUnsupported: boolean;
  fullAccess: boolean;
  thinking: { key: ThinkingMenuKey; lowForOff: boolean } | null;
  onSystemPrompt: () => void;
  panelOpen: boolean;
  onPanel: (open: boolean) => void;
  /** The B1 items drawn, in fixed order; defaults to all six (the compact header). [0.5.0 B2] */
  items?: readonly HeaderMoreItem[];
  /** Items another task adds (such as C2.2's Export chat…), drawn after Panel beside the chat. */
  children?: ReactNode;
}) {
  const { chatId, toolsUnsupported, fullAccess, thinking, onSystemPrompt, panelOpen, onPanel, children } = props;
  const shown = new Set(props.items ?? ALL_ITEMS);
  const toolCount = useHeader((s) => s.toolCount);
  const folderName = useWorkingFolderName(chatId);
  const pending = useRef<"tools" | "prompt" | "panel" | null>(null);
  const trigger = useRef<HTMLButtonElement>(null);

  // [1.1.0 V7] The panel that opens or closes beside the chat can draw the header in its other form,
  // with a More button of its own: the message box takes the focus this one had, not the page.
  useLayoutEffect(() => {
    const button = trigger.current;
    return () => {
      if (button === null || document.activeElement !== button) return;
      queueMicrotask(() => {
        if (document.activeElement === document.body) window.dispatchEvent(new Event("app:focus-input"));
      });
    };
  }, []);

  const showFolder = shown.has("folder") && !fullAccess;

  // Load the chat's folders when mounted or chatId changes, because in compact Ask first / Allow all
  // no FolderChip is mounted to load them.
  useEffect(() => {
    if (!showFolder) return;
    void useChatFolders
      .getState()
      .load(chatId)
      .catch(() => undefined);
  }, [chatId, showFolder]);

  return (
    <DropdownMenu.Root
      onOpenChange={(open) => {
        if (open && showFolder) {
          void useChatFolders
            .getState()
            .load(chatId)
            .catch(() => undefined);
        }
      }}
    >
      <Tip content={HEADER.more}>
        <DropdownMenu.Trigger asChild>
          <button
            ref={trigger}
            type="button"
            data-header-more
            aria-label={HEADER.more}
            className={`${HEADER_CONTROL} w-7 justify-center`}
          >
            <Ellipsis size={16} aria-hidden />
          </button>
        </DropdownMenu.Trigger>
      </Tip>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="end"
          sideOffset={4}
          onCloseAutoFocus={(e) => {
            // The Enter that chose a row can still be held: it presses nothing in what the row opened.
            ignoreHeldKeys();
            const action = pending.current;
            if (action !== null) {
              pending.current = null;
              e.preventDefault();
              if (action === "tools") openToolsPanel();
              else if (action === "prompt") onSystemPrompt();
              else {
                // [1.1.0 V7] The panel takes the focus from here as it opens, and gives it back here.
                // Opened sooner, the menu would pull the focus back out of it.
                if (trigger.current) focusQuietly(trigger.current);
                openWithFocus(() => onPanel(true));
              }
              return;
            }
            if (document.querySelector('[role="dialog"]')) e.preventDefault();
          }}
          className="z-50 w-72 max-w-[92vw] rounded-xl border border-border bg-surface p-1.5 text-sm shadow-pop"
        >
          {shown.has("tools") && (
            <DropdownMenu.Item
              className={ITEM}
              onSelect={() => {
                pending.current = "tools";
              }}
            >
              <Wrench size={14} aria-hidden className="shrink-0 text-fg-muted" />
              <span className="min-w-0 truncate">
                {toolsUnsupported ? HEADER.toolsUnavailable : HEADER.tools(toolCount)}
              </span>
            </DropdownMenu.Item>
          )}
          {showFolder && (
            <DropdownMenu.Item
              className={ITEM}
              onSelect={() => {
                if (folderName !== null) pending.current = "tools";
                else chooseFolder(chatId);
              }}
            >
              <Folder size={14} aria-hidden className="shrink-0 text-fg-muted" />
              <span className="min-w-0 truncate">
                {folderName !== null ? HEADER.folder(folderName) : HEADER.chooseFolder}
              </span>
            </DropdownMenu.Item>
          )}
          {shown.has("thinking") && thinking !== null && (
            <DropdownMenu.Sub>
              <DropdownMenu.SubTrigger className={ITEM}>
                <Brain size={14} aria-hidden className="shrink-0 text-fg-muted" />
                <span className="min-w-0 flex-1 truncate">
                  {THINKING_HEADER.button(thinkingLevelWord(thinking.key, thinking.lowForOff))}
                </span>
                <ChevronRight size={14} aria-hidden className="shrink-0 text-fg-muted" />
              </DropdownMenu.SubTrigger>
              <DropdownMenu.Portal>
                <DropdownMenu.SubContent
                  sideOffset={4}
                  className="z-50 min-w-44 rounded-xl border border-border bg-surface p-1.5 text-sm shadow-pop"
                >
                  <DropdownMenu.RadioGroup
                    value={thinking.key}
                    onValueChange={(val) => {
                      const opt = THINKING_MENU_OPTIONS.find((o) => o.key === val);
                      if (opt) setThinkingLevel(chatId, opt.level);
                    }}
                  >
                    {THINKING_MENU_OPTIONS.map((opt) => (
                      <DropdownMenu.RadioItem key={opt.key} value={opt.key} className={ITEM}>
                        <span className="min-w-0 flex-1 truncate">
                          {thinkingLevelWord(opt.key, thinking.lowForOff)}
                        </span>
                        <DropdownMenu.ItemIndicator>
                          <Check size={14} aria-hidden className="text-accent" />
                        </DropdownMenu.ItemIndicator>
                      </DropdownMenu.RadioItem>
                    ))}
                  </DropdownMenu.RadioGroup>
                </DropdownMenu.SubContent>
              </DropdownMenu.Portal>
            </DropdownMenu.Sub>
          )}
          {shown.has("systemPrompt") && (
            <DropdownMenu.Item
              className={ITEM}
              onSelect={() => {
                pending.current = "prompt";
              }}
            >
              <FileText size={14} aria-hidden className="shrink-0 text-fg-muted" />
              <span className="min-w-0 truncate">{HEADER.systemPrompt}</span>
            </DropdownMenu.Item>
          )}
          {shown.has("panel") && (
            <DropdownMenu.CheckboxItem
              className={ITEM}
              checked={panelOpen}
              onCheckedChange={(checked) => {
                if (checked === true) pending.current = "panel";
                else onPanel(false);
              }}
            >
              <PanelRight size={14} aria-hidden className="shrink-0 text-fg-muted" />
              <span className="min-w-0 flex-1 truncate">{HEADER.panel}</span>
              <DropdownMenu.ItemIndicator>
                <Check size={14} aria-hidden className="text-accent" />
              </DropdownMenu.ItemIndicator>
            </DropdownMenu.CheckboxItem>
          )}
          {children}
          {shown.has("usage") && (
            <>
              <DropdownMenu.Separator className="my-1 h-px bg-border" />
              <DropdownMenu.Label className="px-2.5 py-1">
                <UsageText />
              </DropdownMenu.Label>
            </>
          )}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
