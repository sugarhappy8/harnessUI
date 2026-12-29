import { useState } from "react";
import { Pin } from "lucide-react";
import { toErrorInfo, useApp } from "../../store/app";
import { DoneMark } from "../light/Marks";
import { ICON_BUTTON } from "../studio/styles";
import { Tip } from "../ui/Tip";
import { pinMessage } from "./api";

/** The "Pin" action on one of the user's own messages: pins its text for the open chat.
 *  Only the message's id goes to the app, which reads the text from the database and
 *  refuses anything that is not the user's own message in this chat. */
export function PinMessageButton(props: { messageId: number }) {
  const [done, setDone] = useState(false);
  const [busy, setBusy] = useState(false);
  async function pin() {
    const chatId = useApp.getState().activeChatId;
    if (chatId === null) return;
    setBusy(true);
    try {
      await pinMessage(chatId, props.messageId);
      setDone(true);
      setTimeout(() => setDone(false), 1500);
      useApp.getState().openWorkbench("context");
    } catch (err) {
      useApp.getState().showError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }
  const label = done ? "Pinned for this chat" : "Pin for this chat";
  return (
    <Tip content={label}>
      <button
        type="button"
        aria-label={label}
        disabled={busy}
        onClick={() => void pin()}
        // One of a message's small buttons: the same box as the others beside it (MessageItem.tsx).
        className={`${ICON_BUTTON} disabled:pointer-events-none`}
        data-pin-message={props.messageId}
      >
        {done ? <DoneMark size={14} draw /> : <Pin size={14} aria-hidden />}
      </button>
    </Tip>
  );
}
