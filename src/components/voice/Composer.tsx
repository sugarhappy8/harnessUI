import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { ErrorInfo } from "../../lib/types";
import { VOICE, VOICE_POLISH } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useDictate } from "../../store/dictate";
import { CLIP_MAX_CHARS, useVoice, voiceProblem, voicesUnsure, voiceToUse } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { DictateLine, MicButton, useDictateKeys } from "../MicButton";
import { ModelChip } from "./ModelChip";
import { chosenModel, VoicePicker } from "./VoicePicker";

// Voice's composer (0.3.0 Task W2, design 6.1 and 6.5), drawn as Studio's is
// (studio/Composer.tsx): one raised card at the foot of the clips. The text box (15 px; it
// grows to ten lines, then scrolls) keeps what is typed in the store; under it, what holds
// Create back for the voice or the model chosen, the hint about lines that start with a voice's
// name, and why the last press was refused; then a toolbar: the voice picker (VoicePicker.tsx),
// the model chip (ModelChip.tsx), and at its end the character count beside Create. Under the
// card, one quiet line says where the text goes.
//
// It is drawn only once a model is chosen (VoiceView.tsx): the first run has no text box.
// Create is always there, and off with its reason said when it cannot work:
// - nothing typed (said in the count's place beside it, so the card keeps its height as typing
//   starts);
// - no model;
// - a voice of the person's with a model that does not clone;
// - a model that clones and has no voice of its own, with none of the person's picked (the
//   store's `voiceProblem`; while the person has no voice either, a line says what such a
//   model needs);
// - a model that clones and was never loaded, while its voices are got: it may turn out to have
//   none of its own. The view has them got as it shows such a model (VoiceView.tsx). Should
//   that have failed, Create is on and asks again itself (which starts the engine, as Create
//   would), and makes the clip only if the model can speak with the voice chosen.
// Ctrl+Enter (Cmd+Enter) creates; Enter alone is a new line, as this is a box for long text.
// The text stays after Create, as Studio's prompt does, so the same words can be made again
// with another voice. One clip is made of at most `CLIP_MAX_CHARS` characters, counted as the
// backend counts them; over that Create is off and says so (the backend would refuse it with
// voice_text_too_long).
//
// The hint (design 6.5, "Character lines"): with two or more voices of the person's and a model
// that clones, it says how a line is given to a voice. With a model that does not clone, once
// the text has such a line, it says those are read as plain text. The text is looked at for
// that only once typing has rested (`REST_MS`), never on each key, however long it is.

/** How long typing rests before the text's lines are looked at. */
const REST_MS = 250;

/** How many characters `text` has, as a person counts them: a pair of surrogates is one. */
function characters(text: string): number {
  let pairs = 0;
  for (let i = 1; i < text.length; i++) {
    const low = text.charCodeAt(i);
    const high = text.charCodeAt(i - 1);
    if (low >= 0xdc00 && low <= 0xdfff && high >= 0xd800 && high <= 0xdbff) pairs += 1;
  }
  return text.length - pairs;
}

/** The first of `names` that starts a line of `text` as "Name:"; `null` when no line does. The
 *  backend's rule for a character line (`after_name` in `crates/voice/src/text.rs`), so the hint
 *  and the clip agree (Task WW3): lines are cut at a line feed and trimmed; the name is matched
 *  whatever its case, a character at a time; whitespace may come before the colon (as French
 *  writes it); and the colon is `:` or the full-width `：`. */
export function namedLine(text: string, names: readonly string[]): string | null {
  const wanted = names.filter((n) => n.trim() !== "");
  if (wanted.length === 0) return null;
  for (const line of text.split("\n")) {
    const trimmed = line.trim();
    const found = wanted.find((n) => opensWith(trimmed, n.trim()));
    if (found !== undefined) return found;
  }
  return null;
}

/** A character at a time in small letters, as Rust's `char::to_lowercase` makes them. */
function small(text: string): string {
  return Array.from(text, (c) => c.toLowerCase()).join("");
}

/** Whether `line` starts with `name`, whatever its case, then any whitespace and a colon. */
function opensWith(line: string, name: string): boolean {
  const wanted = small(name);
  let got = "";
  let at = 0;
  for (const c of line) {
    if (got.length >= wanted.length) break;
    got += c.toLowerCase();
    at += c.length;
  }
  if (got !== wanted) return false;
  const rest = line.slice(at).trimStart();
  return rest.startsWith(":") || rest.startsWith("\uFF1A");
}

/** The voice of `names` whose name starts a line of `text`, looked for once typing has rested;
 *  `null` while there is none, and always while not `wanted` (the text is then never read).
 *  What was found is let go as it stops being wanted, so a model that does not clone, chosen
 *  again, never shows a line found in text that has changed since. */
function useNamedLine(text: string, names: readonly string[], wanted: boolean): string | null {
  const [found, setFound] = useState<string | null>(null);
  const [wasWanted, setWasWanted] = useState(wanted);
  if (wanted !== wasWanted) {
    setWasWanted(wanted);
    if (!wanted) setFound(null);
  }
  const key = names.join("\n");
  useEffect(() => {
    if (!wanted) return;
    const timer = window.setTimeout(() => setFound(namedLine(text, key === "" ? [] : key.split("\n"))), REST_MS);
    return () => window.clearTimeout(timer);
  }, [text, key, wanted]);
  return wanted ? found : null;
}

/** The arrow keys move along a toolbar's controls; Tab still reaches each of them (as in
 *  Studio's composer). */
function toolbarArrows(e: KeyboardEvent<HTMLDivElement>) {
  if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
  // Not out of a menu opened from it.
  if (!(e.target instanceof HTMLElement) || e.target.closest("input, textarea, [role=menu]")) return;
  const controls = Array.from(e.currentTarget.querySelectorAll<HTMLElement>("button:not(:disabled), [tabindex='0']"));
  const at = controls.indexOf(e.target);
  if (at < 0) return;
  const next = controls[at + (e.key === "ArrowRight" ? 1 : -1)];
  if (next) {
    e.preventDefault();
    next.focus();
  }
}

/** The composer. `onMakeVoice` and `onManageVoices` are handed to the voice picker: they open
 *  the dialog that makes a voice from audio and the person's voices (Task W3); without one the
 *  picker has no such entry. */
export function Composer(props: { onMakeVoice?: () => void; onManageVoices?: () => void }) {
  const text = useVoice((s) => s.text);
  const setText = useVoice((s) => s.setText);
  const voice = useVoice((s) => s.voice);
  const voices = useVoice((s) => s.voices);
  const prefs = useVoice((s) => s.prefs);
  const model = useVoice(chosenModel);
  const gettingVoices = useVoice((s) => s.gettingVoices);
  const box = useRef<HTMLTextAreaElement>(null);
  // [0.4.0 B2] Speaking instead of typing: the words heard go in at the caret.
  useDictateKeys("voice", box, setText);
  const dictateShown = useDictate((s) => s.where === "voice" || s.notice?.where === "voice");
  const aboutId = useId();
  const whyId = useId();
  // A start on its way (Create waits; the ref for two presses before it is drawn again), and
  // why the last one was refused.
  const [starting, setStarting] = useState(false);
  const asked = useRef(false);
  const [refusal, setRefusal] = useState<ErrorInfo | null>(null);

  // Voice opened by its key, *Use it* and *Make again* put the cursor here.
  useEffect(() => {
    const focus = () => box.current?.focus();
    window.addEventListener("app:focus-voice-text", focus);
    return () => window.removeEventListener("app:focus-voice-text", focus);
  }, []);

  const names = useMemo(() => voices.map((v) => v.name), [voices]);
  const clones = model?.clones ?? false;
  // Only a model that does not clone has lines to warn of, and only when there are names.
  const plainLine = useNamedLine(text, names, model !== null && !clones && names.length > 0);
  const count = useMemo(() => characters(text), [text]);

  // Spaces and empty lines are not text. (It stops at the first character that is.)
  const empty = !/\S/.test(text);
  // What holds Create back for the model or the voice chosen, said above the toolbar.
  const problem = model === null ? null : voiceProblem(voice, voices, model);
  // A model that clones, never loaded, with no voice of the person's chosen: while its voices
  // are got, what it would speak with cannot be told.
  const unsure = voicesUnsure(voice, voices, model);
  const getting = unsure && model !== null && gettingVoices.includes(model.id);
  const why =
    model === null
      ? VOICE.composer.noModel
      : count > CLIP_MAX_CHARS
        ? VOICE.composer.tooLong(count, CLIP_MAX_CHARS)
        : problem === "notCloning"
        ? VOICE.composer.notCloning
        : problem === "pickVoice"
          ? VOICE.composer.pickVoice
          : getting
            ? VOICE.picker.getting
            : null;
  const disabled = empty || why !== null || starting;
  const hint =
    clones && names.length >= 2
      ? VOICE.composer.namesHint(names[0]!, names[1]!)
      : plainLine !== null
        ? VOICE.composer.namesPlain(plainLine)
        : problem === "pickVoice" && names.length === 0
          ? // Nothing to pick yet: what the model needs (it names the way to make a voice only
            // once that is there).
            props.onMakeVoice
            ? VOICE.picker.noVoices
            : VOICE.picker.noVoicesYet
          : null;
  const showNamesTip = clones && names.length < 2 && prefs !== null && !prefs.voiceNamesHintClosed;

  const create = () => {
    if (disabled || model === null || asked.current) return;
    asked.current = true;
    setStarting(true);
    setRefusal(null);
    const store = useVoice.getState();
    // Still not known what the model would speak with (its voices could not be got before):
    // they are got first, and nothing is made in a voice nobody chose.
    (unsure ? store.prepareModel(model.id) : Promise.resolve(model))
      .then((ready) => {
        if (voiceProblem(voice, voices, ready) !== null) return undefined;
        return store.startClip(text, ready.id, voiceToUse(voice, voices, ready));
      })
      .catch((e: unknown) => setRefusal(toErrorInfo(e)))
      .finally(() => {
        asked.current = false;
        setStarting(false);
      });
  };

  return (
    <div className="mx-auto w-full max-w-4xl">
      <section
        aria-label={VOICE.composer.region}
        data-voice-composer
        className="composer @container flex flex-col gap-2 rounded-2xl p-2.5"
      >
        <textarea
          ref={box}
          aria-label={VOICE.composer.text}
          placeholder={VOICE.composer.placeholder}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || !(e.ctrlKey || e.metaKey)) return;
            // The Enter that accepts an input method's word. On macOS the composition has ended by
            // then, and only the key's code (229) tells.
            if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
            e.preventDefault();
            // Held down, it repeats: one press is one clip.
            if (!e.repeat) create();
          }}
          rows={2}
          // Ten lines of 15 px text, then it scrolls; on a low window, no more than two fifths of it.
          className="field-sizing-content max-h-[min(15.75rem,40vh)] min-h-14 w-full resize-none bg-transparent px-1.5 py-1 text-[0.9375rem] leading-relaxed outline-none placeholder:text-fg-muted"
        />
        <div className="flex flex-col gap-1.5 px-1.5 empty:hidden">
          {why !== null && (
            <p id={whyId} className="text-xs text-warning">
              {why}
            </p>
          )}
          {hint !== null && <p className="text-xs text-fg-muted">{hint}</p>}
          {showNamesTip && (
            <p className="flex flex-wrap items-center gap-2 text-xs text-fg-muted">
              <span>{VOICE_POLISH.namesTip}</span>
              <button
                type="button"
                onClick={() => void useVoice.getState().setPrefs({ voiceNamesHintClosed: true }).catch(() => undefined)}
                className="font-medium text-accent hover:underline"
              >
                {VOICE_POLISH.dismissTip}
              </button>
            </p>
          )}
          {refusal && <ErrorBanner error={refusal} onDismiss={() => setRefusal(null)} />}
          {dictateShown && (
            <p aria-live="polite" className="text-xs">
              <DictateLine where="voice" />
            </p>
          )}
        </div>
        <div
          role="toolbar"
          aria-label={VOICE.composer.toolbar}
          onKeyDown={toolbarArrows}
          className="flex flex-wrap items-center gap-1.5 @max-2xl:gap-1"
        >
          <VoicePicker onMakeVoice={props.onMakeVoice} onManageVoices={props.onManageVoices} />
          <ModelChip />
          <MicButton where="voice" box={box} setText={setText} />
          <div className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-x-3 gap-y-1.5 pl-1">
            {/* The count, or why Create is off while nothing is typed: one place, so the card
                keeps its height as typing starts. */}
            <span id={aboutId} className="min-w-[8.5rem] text-right text-sm whitespace-nowrap text-fg-muted tabular-nums">
              {empty ? VOICE.composer.noText : VOICE.composer.count(count)}
            </span>
            <button
              type="button"
              aria-describedby={why !== null ? `${aboutId} ${whyId}` : aboutId}
              disabled={disabled}
              onClick={create}
              className="btn-primary h-9 rounded-full px-5 text-sm font-semibold"
            >
              {VOICE.composer.create}
            </button>
          </div>
        </div>
      </section>
      <p className="mt-1.5 truncate px-3 text-center text-meta">{VOICE.composer.privacy}</p>
    </div>
  );
}
