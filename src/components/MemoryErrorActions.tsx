import { Settings2 } from "lucide-react";
import { toErrorInfo, useApp } from "../store/app";
import { CHAT_WORDS } from "../lib/words";
import { PANEL_BUTTON } from "./studio/styles";
import { openToolsPanel } from "./FolderChip";
import { openModelSettings } from "./ModelSettings";

/** Errors about the chat no longer fitting the model's memory (and what the buttons under them
 *  do): Model settings (a local model's) can help with each. */
export const MEMORY_ERRORS = new Set(["context_full", "context_overflow", "tools_do_not_fit", "pinned_do_not_fit"]);

/** [0.0.5 memory] The button under a "too long" error of a chat on a local model. */
export function ModelSettingsAction(props: { path: string }) {
  return (
    <button type="button" onClick={() => openModelSettings(props.path)} className={PANEL_BUTTON}>
      <Settings2 size={14} aria-hidden />
      Model settings
    </button>
  );
}

/**
 * [0.4.0 A3] The buttons under a memory error. Model settings stays for a chat on a local model;
 * what else is offered follows the error: a chat too long even after summarising can be carried
 * into a new chat (its summary, pinned instructions and task) or begun again; tools that do
 * not fit lead to the tool choice; pinned instructions that do not fit, to the pins. A chat on
 * an endpoint gets all but Model settings.
 */
export function MemoryErrorActions(props: {
  code: string;
  chatId: number;
  /** The chat's local model file, or null (an endpoint). */
  localPath: string | null;
  /** The chat's newest message with this error: an older one does not offer to carry on. */
  newest: boolean;
}) {
  const { code, chatId, localPath } = props;
  const carrying = useApp((s) => s.carrying);
  const continueInNewChat = useApp((s) => s.continueInNewChat);
  const newChat = useApp((s) => s.newChat);
  const openWorkbench = useApp((s) => s.openWorkbench);
  const showError = useApp((s) => s.showError);
  const w = CHAT_WORDS.tooLong;
  const tooLong = code === "context_full" || code === "context_overflow";
  const summarising = carrying === chatId;
  return (
    <div className="flex flex-wrap justify-start gap-2" data-memory-actions>
      {localPath !== null && <ModelSettingsAction path={localPath} />}
      {tooLong && props.newest && (
        <button
          type="button"
          title={w.summariseHint}
          disabled={carrying !== null}
          aria-busy={summarising}
          onClick={() => void continueInNewChat(chatId)}
          className={PANEL_BUTTON}
        >
          {summarising ? w.summarising : w.summarise}
        </button>
      )}
      {tooLong && (
        <button
          type="button"
          disabled={carrying !== null}
          onClick={() => void newChat().catch((e: unknown) => showError(toErrorInfo(e)))}
          className={PANEL_BUTTON}
        >
          {w.newChat}
        </button>
      )}
      {code === "tools_do_not_fit" && (
        <button type="button" onClick={() => openToolsPanel(null)} className={PANEL_BUTTON}>
          {w.chooseTools}
        </button>
      )}
      {code === "pinned_do_not_fit" && (
        <button type="button" onClick={() => openWorkbench("context")} className={PANEL_BUTTON}>
          {w.editPins}
        </button>
      )}
    </div>
  );
}
