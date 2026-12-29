import { type RefObject, useEffect, useRef, useState } from "react";
import { AudioLines, Mic } from "lucide-react";
import { Popover } from "radix-ui";
import { COMPOSER_TIP } from "../lib/words";
import { useDictate } from "../store/dictate";
import { useTalk } from "../store/talk";
import { SECONDARY_BUTTON } from "./studio/styles";

/** [0.5.0 B4.2] Stored once the first-use tip has opened on this computer. */
export const COMPOSER_TIP_KEY = "harnessui.composerTipSeen";

function takeTip(): boolean {
  try {
    if (window.localStorage.getItem(COMPOSER_TIP_KEY) === "1") return false;
    window.localStorage.setItem(COMPOSER_TIP_KEY, "1");
    return window.localStorage.getItem(COMPOSER_TIP_KEY) === "1";
  } catch {
    return false;
  }
}

/**
 * [0.5.0 B4.2] Shown once under the Dictate button the first time the person goes to an empty chat box on
 * this computer, saying what Dictate and Talk do. Never takes focus from the box, and gives focus
 * back to the box when closed from inside (Got it or Esc).
 */
export function ComposerTip(props: {
  target: RefObject<HTMLButtonElement | null>;
  box: RefObject<HTMLTextAreaElement | null>;
  quiet: boolean;
}) {
  const talking = useTalk((s) => s.phase !== "off");
  const dictating = useDictate((s) => s.phase !== "idle");
  const away = props.quiet || talking || dictating;
  const [open, setOpen] = useState(false);

  // Not when the box is drawn: the tip would lie over a page nobody has seen yet. It comes as the
  // person goes to the empty box, by a press in it or by Tab through it.
  const awayNow = useRef(away);
  useEffect(() => {
    awayNow.current = away;
  });
  const { box } = props;
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const come = (e: Event) => {
      if (e.type === "keydown" && (e as KeyboardEvent).key !== "Tab") return;
      if (!awayNow.current && takeTip()) setOpen(true);
    };
    el.addEventListener("click", come);
    el.addEventListener("keydown", come);
    return () => {
      el.removeEventListener("click", come);
      el.removeEventListener("keydown", come);
    };
  }, [box]);

  // Adjusting state when a prop/store value changes: close for good if text is typed, a file is
  // attached, or Talk/Dictate starts.
  if (away && open) setOpen(false);

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Anchor virtualRef={props.target} />
      <Popover.Portal>
        <Popover.Content
          side="bottom"
          align="start"
          sideOffset={6}
          collisionPadding={12}
          aria-label={COMPOSER_TIP.label}
          onOpenAutoFocus={(e) => e.preventDefault()}
          onEscapeKeyDown={() => props.box.current?.focus()}
          className="enter z-50 w-80 max-w-[calc(100vw-2rem)] rounded-xl border border-border bg-surface p-3 text-sm shadow-pop"
        >
          <ul className="space-y-2 text-fg">
            <li className="flex items-start gap-2.5">
              <Mic size={16} className="mt-0.5 shrink-0 text-fg-muted" aria-hidden />
              <span>{COMPOSER_TIP.dictate}</span>
            </li>
            <li className="flex items-start gap-2.5">
              <AudioLines size={16} className="mt-0.5 shrink-0 text-fg-muted" aria-hidden />
              <span>{COMPOSER_TIP.talk}</span>
            </li>
          </ul>
          <div className="mt-3 flex justify-end">
            <button
              type="button"
              onClick={() => {
                props.box.current?.focus();
                setOpen(false);
              }}
              className={SECONDARY_BUTTON}
            >
              {COMPOSER_TIP.ok}
            </button>
          </div>
          <Popover.Arrow width={14} height={7} className="fill-(--pop)" />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
