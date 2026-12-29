import { type Ref, type RefObject, useEffect, useRef } from "react";
import { Loader2, Mic, Square, X } from "lucide-react";
import { isMac } from "../lib/shortcut";
import { DICTATE } from "../lib/words";
import { useApp } from "../store/app";
import { draftOf, editDraftById, holdDraft, releaseDraft } from "../store/drafts";
import { type DictateNotice, type DictateWhere, useDictate } from "../store/dictate";
import { useVoice } from "../store/voice";
import { chipsInText } from "./MentionPicker";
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
export function placeSpoken(box: HTMLTextAreaElement, words: string, set: (value: string) => void): void {
  const next = insertSpoken(box.value, box.selectionStart, box.selectionEnd, words);
  set(next.value);
  requestAnimationFrame(() => {
    box.focus();
    box.setSelectionRange(next.caret, next.caret);
  });
}

/** The box shown now for each place, with what writes its text. The box a recording was started
 *  in can be gone when its words come (the chat draws another one once it has messages). */
const shownBoxes: Partial<Record<DictateWhere, { box: RefObject<HTMLTextAreaElement | null>; set: (value: string) => void }>> = {};

/** Keeps `box` in `shownBoxes` while it is drawn. */
function useShownBox(where: DictateWhere, box: RefObject<HTMLTextAreaElement | null>, set: (value: string) => void): void {
  useEffect(() => {
    const me = { box, set };
    shownBoxes[where] = me;
    return () => {
      if (shownBoxes[where] === me) delete shownBoxes[where];
    };
  }, [where, box, set]);
}

/** The chat whose draft the chat box shows; `null` on the first screen. */
const openChatId = () => useApp.getState().detail?.chat.id ?? null;

/** Puts the words heard for `where` into its box, then says to check them. `spokenIn`: the box
 *  they were spoken for, and `draftId` the chat draft it showed. Another chat may be open by now,
 *  or no box be shown: then they go after what that draft (Voice's text) holds, and nothing
 *  written is replaced. */
function deliver(where: DictateWhere, spokenIn: HTMLTextAreaElement | null, draftId: number | null, words: string): void {
  const inView = draftId === null || draftOf(openChatId()).id === draftId;
  const shown = shownBoxes[where];
  const box = shown?.box.current;
  if (inView && shown && box) {
    // A box that took the other's place, and nobody has been in yet, has no caret to go by.
    if (box !== spokenIn && box !== document.activeElement) box.setSelectionRange(box.value.length, box.value.length);
    placeSpoken(box, words, shown.set);
  } else if (draftId !== null) {
    editDraftById(draftId, (d) => {
      const text = insertSpoken(d.text, d.text.length, d.text.length, words).value;
      return { ...d, text, chips: chipsInText(d.chips, text) };
    });
  } else {
    const { text, setText } = useVoice.getState();
    setText(insertSpoken(text, text.length, text.length, words).value);
  }
  if (inView) useDictate.getState().say(where, DICTATE.checkIt);
}

/** Starts a recording for `where`. In the chat its words are for the draft written now: that one
 *  is kept, even empty, until the recording is over. */
function startSpeaking(where: DictateWhere): void {
  const draftId = where === "chat" ? holdDraft(openChatId()) : null;
  const spokenIn = shownBoxes[where]?.box.current ?? null;
  void useDictate.getState().start(where, (words) => deliver(where, spokenIn, draftId, words));
  if (draftId === null) return;
  if (useDictate.getState().phase === "idle") {
    releaseDraft(draftId);
    return;
  }
  const stop = useDictate.subscribe((s) => {
    if (s.phase !== "idle") return;
    stop();
    releaseDraft(draftId);
  });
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
  const status = useDictate((s) => s.status);
  useShownBox(where, box, setText);

  // Knows on its first showing whether a speech model is here, so the first press is quick.
  useEffect(() => {
    if (useDictate.getState().status === null) void useDictate.getState().refresh();
  }, []);

  // The box goes (another view, or another box in its place): the microphone does not listen on
  // for it. What was said so far is turned into text and kept (`deliver`).
  useEffect(
    () => () => {
      const store = useDictate.getState();
      if (store.phase === "recording" && store.where === where) void store.finish();
    },
    [where],
  );

  const recording = phase === "recording" && mine;
  const working = phase === "working" && mine;
  // Another box is recording, or turning its words into text: one at a time.
  const elsewhere = phase !== "idle" && !mine;
  const label = recording ? DICTATE.button.stop : working ? DICTATE.button.working : DICTATE.button.speak;
  const name = recording ? DICTATE.button.nameStop : working ? DICTATE.button.nameWorking : DICTATE.button.name;

  function press() {
    const store = useDictate.getState();
    if (recording) void store.finish();
    else if (phase === "idle" && !disabled) startSpeaking(where);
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
            <Square key="stop" size={13} fill="currentColor" className="swap-in" aria-hidden />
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
  useShownBox(where, box, setText);
  const isOff = useRef(off);
  useEffect(() => {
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
      startSpeaking(where);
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
