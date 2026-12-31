import { useRef, useState } from "react";

// [1.1.0 V8] A name typed where it stands (an ingredient's, the project's): Enter or leaving the
// box saves it, Esc gives up, and an empty or unchanged name keeps the old one. The box takes no
// more letters than the app keeps (MAX_REMIX_PROJECT_NAME and MAX_REMIX_INGREDIENT_NAME).

export function RenameBox(props: {
  name: string;
  label: string;
  className: string;
  maxLength: number;
  /** The new name: never empty, never the old one. */
  onSave(name: string): void;
  /** The box is done with; `byKey` when Enter or Esc ended it, so the focus can be taken back. */
  onClose(byKey: boolean): void;
}) {
  const [text, setText] = useState(props.name);
  // Closing takes the box away, which leaves it a second time: only the first counts.
  const done = useRef(false);

  function finish(keep: boolean, byKey: boolean) {
    if (done.current) return;
    done.current = true;
    const next = text.trim();
    props.onClose(byKey);
    if (keep && next && next !== props.name) props.onSave(next);
  }

  return (
    <input
      type="text"
      autoFocus
      aria-label={props.label}
      maxLength={props.maxLength}
      value={text}
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => finish(true, false)}
      onKeyDown={(e) => {
        // The keys of an input method that is still composing are not ours.
        if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
        if (e.key === "Enter") {
          e.preventDefault();
          finish(true, true);
        } else if (e.key === "Escape") {
          // Claimed: nothing behind the box acts on this Esc.
          e.preventDefault();
          e.stopPropagation();
          finish(false, true);
        }
      }}
      className={props.className}
    />
  );
}
