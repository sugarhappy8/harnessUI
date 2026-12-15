import { AudioLines } from "lucide-react";
import { TALK } from "../../lib/words";
import { turnChatId, useApp } from "../../store/app";
import { useDictate } from "../../store/dictate";
import { useTalk } from "../../store/talk";
import { BOX_CHIP, BOX_CHIP_WORD } from "../chatStyles";
import { Tip } from "../ui/Tip";

// The chat box's Talk button (0.4.1 T5, design section 2), beside the microphone and drawn as it
// is. It is shown only while Talk is off (the talk panel takes the box's place while it is on),
// so a reply being written now is never Talk's: it is off then, while the mic button records or
// turns its words into text (one of the two at a time), and when the box says so (`disabled`:
// a message waits to be sent, or the box's own send is on its way).

export function TalkButton(props: { disabled?: boolean }) {
  const replying = useApp((s) => turnChatId(s) !== null);
  const dictating = useDictate((s) => s.phase !== "idle");
  const off = props.disabled === true || replying || dictating;
  return (
    <Tip content={TALK.button}>
      <button
        type="button"
        data-talk-button
        aria-label={TALK.button}
        disabled={off}
        onClick={() => void useTalk.getState().start()}
        className={`${BOX_CHIP} text-fg-muted hover:text-fg disabled:opacity-60`}
      >
        <AudioLines size={16} aria-hidden />
        <span className={BOX_CHIP_WORD}>{TALK.word}</span>
      </button>
    </Tip>
  );
}
