import { type Ref, type RefObject, useEffect, useRef } from "react";
import { Loader2, Mic, Square, X } from "lucide-react";
import { isMac } from "../lib/shortcut";
import { DICTATE } from "../lib/words";
import { type DictateNotice, type DictateWhere, useDictate } from "../store/dictate";
import { BOX_CHIP, BOX_CHIP_ICON, BOX_CHIP_WORD } from "./chatStyles";
import { FOCUS_RING } from "./ui/styles";
import { Tip } from "./ui/Tip";

// Speaking instead of typing (0.4.0, roadmap B2 step 1), for a text box: the microphone button,
// the line under the box while it listens or after, and the hold-to-talk keys (Ctrl+Shift+Space,
// ⌘+Shift+Space on a Mac, held while the box has the keyboard). The words heard go into the box
// at the caret, for the person to check; nothing is ever sent by itself.

/** "0:07" for 7.4 seconds. */
export function clock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

/** `value` with `words` put in place of its selection `start`..`end`, a space either side
 *  where the neighbour is not one already; and where the caret goes after them. */
export function insertSpoken(value: string, start: number, end: number, words: string): { value: string; caret: number } {
  const text = words.trim();
  if (text === "") return { value, caret: end };
  const before = value.slice(0, start);
  const after = value.slice(end);
  const lead = before !== "" && !/\s$/.test(before) ? " " : "";
  const tail = after !== "" && !/^\s/.test(after) ? " " : "";
  const inserted = `${lead}${text}${tail}`;
  return { value: before + inserted + after, caret: before.length + lead.length + text.length };
}

/** Puts `words` into `box` at its caret through `set` (the box's own state), then gives the
 *  box the keyboard back with the caret after them. */
export function placeSpoken(box: HTMLTextAreaElement | null, words: string, set: (value: string) => void): void {
  const value = box?.value ?? "";
  const start = box?.selectionStart ?? value.length;
  const end = box?.selectionEnd ?? value.length;
  const next = insertSpoken(value, start, end, words);
  set(next.value);
  requestAnimationFrame(() => {
    if (!box) return;
    box.focus();
    box.setSelectionRange(next.caret, next.caret);
  });
}

/** What the box does with the words heard: puts them in, then says to check them. */
function useDeliver(where: DictateWhere, box: RefObject<HTMLTextAreaElement | null>, set: (value: string) => void) {
  const latest = useRef(set);
  useEffect(() => {
    latest.current = set;
  }, [set]);
  return (text: string) => {
    placeSpoken(box.current, text, (v) => latest.current(v));
    useDictate.getState().say(where, DICTATE.checkIt);
  };
}

/** The microphone button. */
export function MicButton({
  ref,
  where,
  box,
  setText,
  disabled,
}: {
  ref?: Ref<HTMLButtonElement>;
  where: DictateWhere;
  box: RefObject<HTMLTextAreaElement | null>;
  /** Writes the box's new text (the words put in at the caret). */
  setText: (value: string) => void;
  /** No new recording now (a message in this box waits to be sent). A recording already
   *  running can still be stopped. */
  disabled?: boolean;
}) {
  const phase = useDictate((s) => s.phase);
  const mine = useDictate((s) => s.where === where);
  const deliver = useDeliver(where, box, setText);
  const status = useDictate((s) => s.status);

  // Knows on its first showing whether a speech model is here, so the first press is quick.
  useEffect(() => {
    if (useDictate.getState().status === null) void useDictate.getState().refresh();
  }, []);

  const recording = phase === "recording" && mine;
  const working = phase === "working" && mine;
  // Another box is recording, or turning its words into text: one at a time.
  const elsewhere = phase !== "idle" && !mine;
  const label = recording ? DICTATE.button.stop : working ? DICTATE.button.working : DICTATE.button.speak;
  const name = recording ? DICTATE.button.nameStop : working ? DICTATE.button.nameWorking : DICTATE.button.name;

  function press() {
    const store = useDictate.getState();
    if (recording) void store.finish();
    else if (phase === "idle" && !disabled) void store.start(where, deliver);
  }

  const tipText = recording || working ? label : `${label} (${DICTATE.shortcut(isMac)})`;
  return (
    <Tip content={tipText}>
      <button
        ref={ref}
        type="button"
        data-dictate-button={where}
        aria-label={name}
        aria-pressed={recording}
        aria-busy={working || undefined}
        data-dictate-ready={status === null ? undefined : status.installed !== null}
        disabled={working || elsewhere || (disabled === true && !recording)}
        onClick={press}
        className={`${BOX_CHIP} disabled:opacity-60 ${recording ? "text-danger" : "text-fg-muted hover:text-fg"}`}
      >
        <span className={BOX_CHIP_ICON}>
          {working ? (
            <Loader2 size={16} className="animate-spin" aria-hidden />
          ) : recording ? (
            <Square size={13} fill="currentColor" aria-hidden />
          ) : (
            <Mic size={16} aria-hidden />
          )}
        </span>
        <span className={BOX_CHIP_WORD}>{DICTATE.button.word}</span>
      </button>
    </Tip>
  );
}

/** The button a line offers, by its kind: each gets the speech model (`getModel`). */
const ACTION: Partial<Record<DictateNotice["kind"], string>> = {
  needModel: DICTATE.getModel,
  paused: DICTATE.resume,
  downloadFailed: DICTATE.tryAgain,
};

/** The line under a box: "Listening... 0:07" while it records, "Turning your speech into
 *  text..." after, else what happened last (with *Get the speech model* when it is missing,
 *  *Resume* when its download is paused, *Try again* when it failed). */
export function DictateLine(props: { where: DictateWhere }) {
  const { where } = props;
  const phase = useDictate((s) => (s.where === where ? s.phase : "idle"));
  const seconds = useDictate((s) => s.seconds);
  const notice = useDictate((s) => (s.notice?.where === where ? s.notice : null));
  if (phase === "recording") {
    return (
      <span data-dictate-line="listening" className="text-fg-muted">
        <span className="font-medium text-danger">{DICTATE.listening(clock(seconds))}</span> {DICTATE.listeningHint}
      </span>
    );
  }
  if (phase === "working") {
    return (
      <span data-dictate-line="working" className="text-fg-muted">
        {DICTATE.turning}
      </span>
    );
  }
  if (notice === null) return null;
  const tone =
    notice.kind === "error" || notice.kind === "downloadFailed" ? "text-danger" : notice.kind === "needModel" ? "text-warning" : "text-fg-muted";
  return (
    <span data-dictate-line={notice.kind} className="flex flex-wrap items-center gap-x-2 gap-y-1">
      <span className={tone}>{notice.text}</span>
      {ACTION[notice.kind] !== undefined && (
        <button
          type="button"
          onClick={() => {
            void useDictate.getState().getModel(where);
          }}
          className={`-mx-1 rounded-md px-1 text-accent underline ${FOCUS_RING}`}
        >
          {ACTION[notice.kind]}
        </button>
      )}
      <button
        type="button"
        aria-label={DICTATE.dismiss}
        onClick={() => useDictate.getState().dismissNotice()}
        className={`grid size-5 shrink-0 place-items-center rounded-md text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
      >
        <X size={12} aria-hidden />
      </button>
    </span>
  );
}

/** Whether `e` is the hold-to-talk chord: Ctrl (⌘) + Shift + Space. */
export function isDictateChord(e: Pick<KeyboardEvent, "ctrlKey" | "metaKey" | "shiftKey" | "code" | "key">): boolean {
  return (e.ctrlKey || e.metaKey) && e.shiftKey && (e.code === "Space" || e.key === " ");
}

/** The hold-to-talk keys on `box`: the chord held starts a recording for it, letting go of any
 *  of its keys (or the window losing the keyboard) finishes it, and Esc throws it away. */
export function useDictateKeys(
  where: DictateWhere,
  box: RefObject<HTMLTextAreaElement | null>,
  setText: (value: string) => void,
  /** No new recording now (see MicButton's `disabled`). */
  off = false,
): void {
  const deliver = useDeliver(where, box, setText);
  const latest = useRef(deliver);
  const isOff = useRef(off);
  useEffect(() => {
    latest.current = deliver;
    isOff.current = off;
  });
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    // Started by the keys (a click's recording is not finished by a key going up).
    let held = false;
    const finish = () => {
      if (!held) return;
      held = false;
      void useDictate.getState().finish();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      const store = useDictate.getState();
      if (e.key === "Escape" && store.phase !== "idle" && store.where === where) {
        e.preventDefault();
        e.stopPropagation();
        held = false;
        store.cancel();
        return;
      }
      if (!isDictateChord(e)) return;
      e.preventDefault();
      if (e.repeat || store.phase !== "idle" || isOff.current) return;
      held = true;
      void store.start(where, (text) => latest.current(text));
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (held && (e.code === "Space" || e.key === " " || e.key === "Control" || e.key === "Meta" || e.key === "Shift")) finish();
    };
    el.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", finish);
    return () => {
      el.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", finish);
    };
  }, [box, where]);
}
