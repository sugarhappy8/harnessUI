// [0.7.0 B10] Starter chips shown under the message box on the welcome / empty-chat page.
import { FileText, FolderSearch, Globe, TerminalSquare, type LucideIcon } from "lucide-react";
import * as ipc from "../lib/ipc";
import { STARTERS } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import { useChatFolders } from "./FolderChip";
import { FOCUS_RING } from "./ui/styles";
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
    <div data-starters className="@container/starters mt-5">
      {/* Four across or two by two, never three and one. */}
      <div className="grid grid-cols-2 gap-2.5 @min-[40rem]/starters:grid-cols-4">
        {STARTERS.map((idea) => {
          const Icon = ICONS[idea.id];
          return (
            <Tip key={idea.id} content={idea.text}>
              <button
                type="button"
                onClick={() => void start(idea)}
                className={`slab lift flex min-w-0 flex-col items-start rounded-xl p-3 text-left text-sm ${FOCUS_RING}`}
              >
                <Icon size={18} className="icon-glass mb-2.5 shrink-0 text-accent" aria-hidden />
                <span className="font-medium">{idea.title}</span>
                <span className="mt-0.5 text-meta">{idea.caption}</span>
              </button>
            </Tip>
          );
        })}
      </div>
    </div>
  );
}
