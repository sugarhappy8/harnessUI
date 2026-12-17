import { useState, type ReactNode } from "react";
import { killCommand } from "../lib/ipc";
import { useApp } from "../store/app";
import { COMMAND_WORDS } from "../lib/words";
import { CARD_BUTTON } from "./studio/styles";
import type { ToolCallView } from "./ToolCallCard";
import { calledTool } from "./CalledTool";
import { Tip } from "./ui/Tip";

/**
 * [0.4.0 A6] The button on a running terminal card. It ends that one command (and the
 * programs it started); the reply goes on and the model is told the command was stopped.
 * The Stop button of the message box still ends the whole reply.
 */
function KillButton(props: { callId: string }) {
  const chatId = useApp((s) => s.activeChatId);
  const [stopping, setStopping] = useState(false);
  const onClick = () => {
    if (chatId === null) return;
    setStopping(true);
    // True: the command is ending and the card flips to finished by itself. False: nothing
    // ran under that id any more, so the button works again.
    void killCommand(chatId, props.callId)
      .then((found) => {
        if (!found) setStopping(false);
      })
      .catch(() => setStopping(false));
  };
  return (
    <Tip content={COMMAND_WORDS.killTip}>
      <button
        type="button"
        className={CARD_BUTTON}
        disabled={stopping || chatId === null}
        onClick={onClick}
      >
        {stopping ? COMMAND_WORDS.stopping : COMMAND_WORDS.kill}
      </button>
    </Tip>
  );
}

/** Under a running command's card: the button. A card waiting for approval has none. */
export function terminalCardExtra(call: ToolCallView): ReactNode {
  return call.status === "running" ? <KillButton callId={call.callId} /> : null;
}

/** The first line of a command the person ended (crates/tools/src/terminal.rs). */
const STOPPED_HEADER = "Stopped by the user";

/** A command that ended because the person pressed Stop or the command's own button. It
 *  reads "Stopped by you", not "Failed". Only the app's own first line counts. */
export function stoppedByUser(call: ToolCallView): boolean {
  // A command run through `call_tool` is the same command (A2 names its card by the tool it ran).
  const name = calledTool(call)?.name ?? call.name;
  return name === "run_command" && call.text.startsWith(STOPPED_HEADER);
}
