import { Settings2 } from "lucide-react";
import { toErrorInfo, useApp } from "../store/app";
import { CHAT_WORDS } from "../lib/words";
import { LINK_BUTTON, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { openToolsPanel } from "./FolderChip";
import { openModelSettings } from "./ModelSettings";
import { Tip } from "./ui/Tip";

/** Errors about the chat no longer fitting the model's memory (and what the buttons under them
 *  do): Model settings (a local model's) can help with each. */
export const MEMORY_ERRORS = new Set(["context_full", "context_overflow", "tools_do_not_fit", "pinned_do_not_fit"]);

/** [0.0.5 memory] The button under a "too long" error of a chat on a local model. [0.5.0 B3] Drawn
 *  as a link: the main step is Summarise, and this is one of the choices beside it. */
export function ModelSettingsAction(props: { path: string }) {
  return (
    <button type="button" onClick={() => openModelSettings(props.path)} className={LINK_BUTTON}>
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
 *
 * [0.5.0 B3] They are drawn inside the error's notice (ChatView hands them to the message), the
 * step that keeps the work going first and as the one main button, then the other choices as
 * links, Model settings last.
 */
export function MemoryErrorActions(props: {
  code: string;
  chatId: number;
  /** The chat's local model file, or null (an endpoint). */
  localPath: string | null;
  /** The chat's newest message with this error: an older one does not offer to carry on. */
  newest: boolean;
  /** [0.5.0 B3] Whether Summarise is the main button (default). Off, it is a secondary one with
   *  the same place, words and click, for when another main button is on the screen. */
  main?: boolean;
}) {
  const { code, chatId, localPath, main = true } = props;
  const carrying = useApp((s) => s.carrying);
  const continueInNewChat = useApp((s) => s.continueInNewChat);
  const newChat = useApp((s) => s.newChat);
  const openWorkbench = useApp((s) => s.openWorkbench);
  const showError = useApp((s) => s.showError);
  const w = CHAT_WORDS.tooLong;
  const tooLong = code === "context_full" || code === "context_overflow";
  const summarising = carrying === chatId;
  const offersSummary = tooLong && props.newest;
  return (
    // With no button first, the links' own padding would set their words in from the notice's text:
    // the row is pulled back by it, so the first link's words line up with the lines above.
    <div className={"flex flex-wrap items-center gap-2" + (offersSummary ? "" : " -ml-2")} data-memory-actions>
      {offersSummary && (
        <Tip content={w.summariseHint}>
          <button
            type="button"
            disabled={carrying !== null}
            aria-busy={summarising}
            onClick={() => void continueInNewChat(chatId)}
            className={main ? PRIMARY_BUTTON : SECONDARY_BUTTON}
          >
            {summarising ? w.summarising : w.summarise}
          </button>
        </Tip>
      )}
      {tooLong && (
        <button
          type="button"
          disabled={carrying !== null}
          onClick={() => void newChat().catch((e: unknown) => showError(toErrorInfo(e)))}
          className={LINK_BUTTON}
        >
          {w.newChat}
        </button>
      )}
      {code === "tools_do_not_fit" && (
        <button type="button" onClick={() => openToolsPanel(null)} className={LINK_BUTTON}>
          {w.chooseTools}
        </button>
      )}
      {code === "pinned_do_not_fit" && (
        <button type="button" onClick={() => openWorkbench("context")} className={LINK_BUTTON}>
          {w.editPins}
        </button>
      )}
      {localPath !== null && <ModelSettingsAction path={localPath} />}
    </div>
  );
}
