import { AudioLines } from "lucide-react";
import { TALK } from "../../lib/words";
import { turnChatId, useApp } from "../../store/app";
import { useDictate } from "../../store/dictate";
import { useTalk } from "../../store/talk";
import { COMPOSER_CHIP } from "../studio/styles";
import { primeTalkAudio } from "./motion";

// The chat box's Talk button (0.4.1 T5, design section 2), beside the microphone and drawn as it
// is. It is shown only while Talk is off (the talk panel takes the box's place while it is on),
// so a reply being written now is never Talk's: it is off then, while the mic button records or
// turns its words into text (one of the two at a time), and when the box says so (`disabled`:
// a message waits to be sent).

export function TalkButton(props: { disabled?: boolean }) {
  const replying = useApp((s) => turnChatId(s) !== null);
  const dictating = useDictate((s) => s.phase !== "idle");
  const off = props.disabled === true || replying || dictating;
  return (
    <button
      type="button"
      data-talk-button
      aria-label={TALK.button}
      title={TALK.button}
      disabled={off}
      onClick={() => {
        // From the press: a browser lets an audio context start only from something done.
        primeTalkAudio();
        void useTalk.getState().start();
      }}
      className={`${COMPOSER_CHIP} w-8 justify-center px-0 text-fg-muted hover:text-fg disabled:opacity-60`}
    >
      <AudioLines size={16} aria-hidden />
    </button>
  );
}
