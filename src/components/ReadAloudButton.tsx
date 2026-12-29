import { useEffect, useRef, useState } from "react";
import { AudioLines, Cpu, Hourglass, Info, Loader2, Square, Volume2 } from "lucide-react";
import { speechText } from "../lib/speech";
import { READ_ALOUD, VOICE_POLISH } from "../lib/words";
import { toErrorInfo } from "../store/app";
import { LIVE, openVoice, openVoiceForModel, readState, retryLive, useReadAloud, type ReadKey, type ReadState } from "../store/readAloud";
import { CLIP_MAX_CHARS, processorNote, useVoice } from "../store/voice";
import { ErrorBanner } from "./ErrorBanner";
import { SoundBars } from "./light/Marks";
import { ICON_BUTTON } from "./studio/styles";
import { Tip } from "./ui/Tip";

// Read aloud in the chat (0.3.0 Task W4, design 6.6): the speaker button after Copy on a finished
// reply, and what is said under the reply about it (store/readAloud.ts does the reading). The
// button shows its state: Read aloud (a speaker), "Getting the voice ready…" (a spinner) while
// the engine starts and the first sentence is made, then Stop reading (a square); pressed while
// reading, it stops. Under the reply: that it waits for the clip being made in Voice with
// another voice model (Task RW1), else the processor note while it is read on the processor
// (design 6.2), or why it could not be read, in the engine's words, with Try again (or Open
// Voice, for a reply being written while no voice model is installed). Task WW1: a fault whose
// fix is in Voice also offers Open Voice, beside Try again. A reply with no words to read says so
// in a plain note (0.3.0 VP2): nothing failed, and reading it again finds nothing.

/** The code of a reply that has no words to read (store/readAloud.ts `read`). */
const NOTHING = "read_aloud_nothing";

/** The contract's codes of the faults whose fix is in Voice (src-tauri/src/voice/errors.rs): the
 *  engine's (a model whose files are gone or whose speech part did not load, or a smaller model
 *  to pick), a model that can't use the voice asked for or has none of its own, a voice whose
 *  recording can't be read, and a model Voice can't run. */
const FIXED_IN_VOICE = new Set(["voice_engine_failed", "voice_not_cloning", "voice_needs_voice", "voice_audio_unreadable", "voice_cant_run"]);

/** The button's words, which are its name and its tooltip. */
function label(state: ReadState): string {
  return state === "loading" ? READ_ALOUD.starting : state === "playing" ? READ_ALOUD.stop : READ_ALOUD.read;
}

function Icon(props: { state: ReadState }) {
  if (props.state === "loading") return <Loader2 size={14} className="animate-spin" aria-hidden />;
  if (props.state === "playing") return <Square size={12} fill="currentColor" className="swap-in" aria-hidden />;
  return <Volume2 size={14} aria-hidden />;
}

/** The speaker button of stored reply `messageId`, whose markdown is `text`; `className` is the
 *  look of the reply's other small buttons. */
export function ReadAloudButton(props: { messageId: number; text: string; className: string }) {
  const state = useReadAloud((s) => readState(s, props.messageId));
  const reading = state === "loading" || state === "playing";
  return (
    <Tip content={label(state)}>
      <button
        type="button"
        aria-label={label(state)}
        data-read-aloud={state}
        onClick={() => {
          const store = useReadAloud.getState();
          if (reading) store.stop();
          else store.play(props.messageId, props.text);
        }}
        className={props.className}
      >
        <Icon state={state} />
      </button>
    </Tip>
  );
}

/** [0.7.0 C11] Saves a chat reply directly as a Voice clip using the default voice model and voice. */
export function SaveAsClipButton(props: { text: string; className: string; onResult?: (note: { ok: boolean; message: string }) => void }) {
  const [busy, setBusy] = useState(false);

  async function saveClip() {
    if (busy) return;
    const plain = speechText(props.text).trim();
    if (!plain) {
      props.onResult?.({ ok: false, message: READ_ALOUD.nothing });
      return;
    }
    if ([...plain].length > CLIP_MAX_CHARS) {
      props.onResult?.({ ok: false, message: VOICE_POLISH.clipTooLong });
      return;
    }
    setBusy(true);
    try {
      const voice = useVoice.getState();
      if (voice.models === null) await voice.refreshModels();
      if (voice.prefs === null) await voice.refreshPrefs();
      const s = useVoice.getState();
      const installed = s.models?.installed ?? [];
      if (installed.length === 0) {
        openVoiceForModel();
        return;
      }
      const modelId =
        (s.prefs?.defaultModelId && installed.some((m) => m.id === s.prefs?.defaultModelId) ? s.prefs.defaultModelId : null) ??
        s.modelId ??
        installed[0]!.id;
      const choice = s.prefs?.defaultVoice ?? { kind: "default" as const };
      await s.startClip(plain, modelId, choice);
      props.onResult?.({ ok: true, message: VOICE_POLISH.savedAsClip });
    } catch (e) {
      const err = toErrorInfo(e);
      props.onResult?.({ ok: false, message: err.message });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Tip content={VOICE_POLISH.saveAsClip}>
      <button
        type="button"
        aria-label={VOICE_POLISH.saveAsClip}
        disabled={busy}
        onClick={() => void saveClip()}
        className={props.className}
      >
        {busy ? <Loader2 size={14} className="animate-spin" aria-hidden /> : <AudioLines size={14} aria-hidden />}
      </button>
    </Tip>
  );
}

/** What is said under a reply about reading it aloud: that it waits behind a clip while it
 *  gets ready (not once it plays: a later part that waits then is not what is heard, Task RW3),
 *  or the processor note while it is read, or why it could not be read, with what to do
 *  (`onRetry` reads it again). */
export function ReadAloudNote(props: { readKey: ReadKey; onRetry: () => void }) {
  const state = useReadAloud((s) => readState(s, props.readKey));
  const error = useReadAloud((s) => s.failed[String(props.readKey)] ?? null);
  const note = useVoice((s) => processorNote(s.engine));
  const behindClip = useVoice((s) => s.engine?.behindClip === true);
  const failure = useRef<HTMLDivElement>(null);
  const failed = state === "error" && error !== null;
  // A failure is brought into sight: under the newest reply it would else sit below the chat's
  // edge, where nothing says the reading stopped.
  useEffect(() => {
    if (failed) failure.current?.scrollIntoView?.({ block: "nearest" });
  }, [failed, error]);
  if (failed && error.code === NOTHING) {
    return (
      <div ref={failure}>
        <p role="status" data-read-aloud-nothing className="mt-1 flex items-start gap-1.5 text-meta">
          <Info size={13} aria-hidden className="mt-0.5 shrink-0" />
          <span className="min-w-0">{error.message}</span>
        </p>
      </div>
    );
  }
  if (failed) {
    const noModel = error.code === "voice_no_model";
    return (
      <div ref={failure} className="mt-2">
        <ErrorBanner
          error={error}
          onDismiss={() => useReadAloud.getState().dismiss(props.readKey)}
          action={
            noModel
              ? { label: READ_ALOUD.openVoice, onClick: openVoiceForModel }
              : { label: READ_ALOUD.tryAgain, onClick: props.onRetry }
          }
          also={!noModel && FIXED_IN_VOICE.has(error.code) ? { label: READ_ALOUD.openVoice, onClick: openVoice } : undefined}
        />
      </div>
    );
  }
  if (state === "loading" && behindClip) {
    return (
      <p role="status" data-behind-clip className="mt-1 flex items-start gap-1.5 text-meta">
        <Hourglass size={13} aria-hidden className="mt-0.5 shrink-0" />
        <span className="min-w-0">{READ_ALOUD.behindClip}</span>
      </p>
    );
  }
  if ((state === "loading" || state === "playing") && note !== null) {
    return (
      <p role="status" data-processor-note className="mt-1 flex items-start gap-1.5 text-meta">
        <Cpu size={13} aria-hidden className="mt-0.5 shrink-0" />
        <span className="min-w-0">{note}</span>
      </p>
    );
  }
  return null;
}

/** Under the reply being written, while it is read aloud (*Read replies aloud*): its button,
 *  getting ready or Stop reading, with its words beside it; and what is said about it. Task FW1:
 *  given `ended` (the chat draws it so once the reply ended with nothing stored for it), only its
 *  button, while what was queued of it is read: a failure is not said under a reply that is gone. */
export function LiveReadAloud(props: { ended?: boolean }) {
  const state = useReadAloud((s) => readState(s, LIVE));
  if (state === "idle" || (props.ended && state === "error")) return null;
  return (
    // Kept a little further from the message box below it (0.3.0 VP2: at 720x480 the row sat
    // close on top of it).
    <div data-read-aloud-live className="mb-3">
      {state !== "error" && (
        <div className="flex items-center gap-1.5 text-meta">
          <Tip content={label(state)}>
            <button
              type="button"
              aria-label={label(state)}
              data-read-aloud={state}
              onClick={() => useReadAloud.getState().stop()}
              className={ICON_BUTTON}
            >
              <Icon state={state} />
            </button>
          </Tip>
          <span aria-hidden>{label(state)}</span>
          {state === "playing" && <SoundBars />}
        </div>
      )}
      <ReadAloudNote readKey={LIVE} onRetry={retryLive} />
    </div>
  );
}
