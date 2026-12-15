// [0.5.0 B1.1, B2.1] The chat header's More ("…") menu.
import { useEffect, useRef, type ReactNode } from "react";
import { DropdownMenu } from "radix-ui";
import { Brain, Check, Ellipsis, FileText, Folder, PanelRight, Wrench } from "lucide-react";
import { HEADER } from "../lib/words";
import { openToolsPanel, useHeader } from "../store/header";
import { setThinking } from "./chatThinking";
import { chooseFolder, useChatFolders, useWorkingFolderName } from "./FolderChip";
import { UsageText } from "./UsageLine";
import { HEADER_CONTROL } from "./ui/styles";

export type HeaderMoreItem = "tools" | "folder" | "thinking" | "systemPrompt" | "panel" | "usage";

const ALL_ITEMS: readonly HeaderMoreItem[] = ["tools", "folder", "thinking", "systemPrompt", "panel", "usage"];

export const MORE_MENU_ITEM =
  "flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted";
const ITEM = MORE_MENU_ITEM;

export function HeaderMoreMenu(props: {
  chatId: number;
  toolsUnsupported: boolean;
  fullAccess: boolean;
  thinking: { on: boolean; word: "on" | "off" | "low" } | null;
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
  const pending = useRef<"tools" | "prompt" | null>(null);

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
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          data-header-more
          aria-label={HEADER.more}
          title={HEADER.more}
          className={`${HEADER_CONTROL} w-7 justify-center`}
        >
          <Ellipsis size={16} aria-hidden />
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="end"
          sideOffset={4}
          onCloseAutoFocus={(e) => {
            const action = pending.current;
            if (action !== null) {
              pending.current = null;
              e.preventDefault();
              if (action === "tools") openToolsPanel();
              else if (action === "prompt") onSystemPrompt();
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
            <DropdownMenu.CheckboxItem
              className={ITEM}
              checked={thinking.on}
              onCheckedChange={() => setThinking(chatId, !thinking.on)}
            >
              <Brain size={14} aria-hidden className="shrink-0 text-fg-muted" />
              <span className="min-w-0 flex-1 truncate">{HEADER.thinking(thinking.word)}</span>
              <DropdownMenu.ItemIndicator>
                <Check size={14} aria-hidden className="text-accent" />
              </DropdownMenu.ItemIndicator>
            </DropdownMenu.CheckboxItem>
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
              onCheckedChange={(checked) => onPanel(checked === true)}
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
