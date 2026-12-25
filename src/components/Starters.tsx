// [0.7.0 B10] Starter chips shown under the message box on the welcome / empty-chat page.
import { FileText, FolderSearch, Globe, TerminalSquare, type LucideIcon } from "lucide-react";
import * as ipc from "../lib/ipc";
import { EMPTY, STARTERS } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import { useChatFolders } from "./FolderChip";
import { COMPOSER_CHIP } from "./studio/styles";
import { Tip } from "./ui/Tip";

type Starter = (typeof STARTERS)[number];

const ICONS: Record<Starter["id"], LucideIcon> = {
  "understand-project": FolderSearch,
  "run-and-fix": TerminalSquare,
  "research-web": Globe,
  "summarise-doc": FileText,
};

/** Puts `text` into the message box without sending. */
export function composeStarter(text: string) {
  window.dispatchEvent(new CustomEvent("app:compose", { detail: text }));
}

/** Starter prompt chips rendered below the message box on the unified empty page. */
export function Starters() {
  async function start(idea: Starter) {
    if (!idea.needsFolder) {
      composeStarter(idea.text);
      return;
    }
    try {
      let s = useApp.getState();
      if (s.activeChatId === null) {
        await s.newChat();
        s = useApp.getState();
      }
      const id = s.activeChatId;
      if (id === null) return;
      const folders = await ipc.listApprovedFolders(id);
      if (folders.length > 0 || s.detail?.chat.workingFolder) {
        composeStarter(idea.text);
        return;
      }
      // Approve strictly for this chat (never null, which would approve for every chat).
      const folder = await ipc.approveFolder(id);
      if (!folder) return;
      await useChatFolders.getState().load(id);
      await s.openChat(id);
      composeStarter(idea.text);
    } catch (e) {
      useApp.getState().showError(toErrorInfo(e));
    }
  }

  return (
    <div data-starters className="mt-2.5 flex flex-wrap items-center justify-center gap-2">
      {STARTERS.map((idea) => {
        const Icon = ICONS[idea.id];
        return (
          <Tip key={idea.id} content={idea.text}>
            <button
              type="button"
              onClick={() => void start(idea)}
              className={`${COMPOSER_CHIP} shadow-soft transition-all duration-150 hover:-translate-y-0.5 hover:border-accent/40 hover:bg-surface-hover hover:shadow-float`}
            >
              <Icon size={14} className="shrink-0 text-accent" aria-hidden />
              <span>{idea.title}</span>
              {idea.needsFolder && (
                <span className="rounded-full bg-bg-muted px-1.5 py-0.5 text-meta text-fg-muted">
                  {EMPTY.needsFolder}
                </span>
              )}
            </button>
          </Tip>
        );
      })}
    </div>
  );
}
