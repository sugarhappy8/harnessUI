import { memo, useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { ArrowDownToLine, Check, ChevronDown, CircleAlert, Copy, Hourglass, Info, Loader2, Play, RotateCcw, Square, Trash2 } from "lucide-react";
import clsx from "clsx";
import { confirmBox } from "../../lib/confirm";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo } from "../../lib/types";
import { VOICE, VOICE_POLISH } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { noModelLeft, playbackEnded, playbackStarted, useVoice, waitsItsTurn } from "../../store/voice";
import { units } from "../studio/middleCut";
import { SavedTo } from "../studio/results";
import { CARD_BUTTON, GHOST_BUTTON, RUN_CARD } from "../studio/styles";
import { clock } from "../studio/Working";
import { lengthWords, Player } from "./Player";
import type { VoiceClip } from "./types";
import { chosenModel, voiceName, voiceWords } from "./VoicePicker";

// A clip's card (0.3.0 Task W2, design 6.1 and 6.5), drawn as a run's card in Studio is
// (studio/RunCard.tsx): the text's first line as its heading with the clip's length at its
// right, and the voice and the model as one quiet line under it; the backend's notes ("No voice
// called 'Bob'"); then, by state:
// - made while an older clip is being made, "Waiting for the clip before it…", with no time and
//   the bar at its start (Task WW1: the backend makes one clip at a time, first in first out);
// - while it is spoken, a thin progress bar over one status line ("Speaking 3 of 12…": the piece
//   being spoken, of all the text's pieces) with Cancel, which keeps what was made as a shorter
//   clip. A cloning model on an ordinary processor can be several times slower than real time,
//   so one piece can take a minute: a small spinner turns, the time so far counts up each
//   second, and Cancel is there throughout, so the card never looks stuck between pieces;
// - once done, the player (Player.tsx);
// - stopped, a label that says how far it got, and the player for what was made;
// - failed, the player for what was made, and the error in an inline alert with its next step
//   and its details when asked for (a failure the backend gave no reason for still says so).
// At its foot, a clip's actions, always in one order: *Save as…* (the app's save dialog, then
// the backend copies the file), *Copy text* (the whole text), *Make again* (puts the text, the
// voice and the model back in the composer, with the cursor there; it starts nothing; with no
// model left there is no composer, and no Make again: Task WW1) and
// *Delete* (asked first, through the app's confirm box). Each button says which clip it acts
// on (the card's heading, read out with its name). An action that fails is said on the card
// with its next step, never only on the section's banner. Task WW1 (R1-3): once a clip is
// deleted, focus goes to the next card's Delete, else the card before's, else the text box.

/** A finished card's action: quiet, its icon and words (as a run card's). */
const CARD_ACTION = `${GHOST_BUTTON} first:-ml-2`;

/** The longest a clip is taken to have been spoken for: past it, its time is not this
 *  computer's to tell (a clock set since), and no time is said. */
const SO_FAR_MAX_MS = 6 * 60 * 60 * 1000;

/** The time now, again each second while `active` (as a run's card counts). */
function useNow(active: boolean): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [active]);
  return now;
}

/** How long a clip being made has been spoken for, counted up each second: from when it was
 *  made, or (`fromNow`: it waited its turn while shown, Task WW1) from when this is first drawn,
 *  the moment its turn came. Nothing when the time cannot be told from this computer's clock. */
function SoFar(props: { createdAt: string; fromNow: boolean }) {
  const [since] = useState(() => (props.fromNow ? Date.now() : Date.parse(props.createdAt)));
  const now = useNow(true);
  if (!(now >= since && now - since < SO_FAR_MAX_MS)) return null;
  return (
    <span className="text-fg-muted">
      {VOICE.clip.joiner}
      <span data-clip-so-far>{VOICE.clip.soFar(clock(now - since))}</span>
    </span>
  );
}

/** The voice and the model a clip was made with, as one line: "Mira, Tom · Qwen3-TTS 1.7B Base".
 *  A model's voice called "default" is "Default voice". A clip named by its model alone, or by
 *  nothing (a model whose one voice has no name), names the model once. */
function madeWith(clip: VoiceClip): string {
  const voices = clip.voiceLabel
    .split(",")
    .map((name) => voiceWords(name.trim()))
    .filter((name) => name !== "")
    .join(", ");
  if (voices === "" || voices.toLowerCase() === clip.modelName.trim().toLowerCase()) return clip.modelName;
  return `${voices}${VOICE.clip.joiner}${clip.modelName}`;
}

/** The most characters of a clip's first line its file's name holds. */
const FILE_NAME_CHARS = 60;

/** The name *Save as…* offers for a clip's file: its first line without the marks a file name
 *  cannot hold, at most 60 characters a person sees, or "Voice clip" when nothing is left. The
 *  cut never lands inside one of them (Task WW3): half an emoji is a lone surrogate, which the
 *  save dialog's call refuses. */
export function fileNameOf(firstLine: string): string {
  const kept = Array.from(firstLine.replace(/[\\/]+/g, " "))
    .filter((c) => c.charCodeAt(0) >= 32 && !'<>:"|?*'.includes(c))
    .join("")
    .replace(/\s+/g, " ")
    .trim();
  const name = units(kept).slice(0, FILE_NAME_CHARS).join("").replace(/[. ]+$/, "");
  return `${name || VOICE.clip.fileName}.wav`;
}

/** Where focus goes once the clip of `card` is deleted (Task WW1, R1-3): the card after it,
 *  else the one before it (its Delete, else its Cancel, else its first button), as their clip ids; with neither
 *  left, the composer's text box. Worked out before the delete: the card is gone after it. */
function neighbours(card: HTMLElement | null): string[] {
  const ids: string[] = [];
  for (const way of ["nextElementSibling", "previousElementSibling"] as const) {
    let at = card?.[way] ?? null;
    while (at !== null && !at.hasAttribute("data-voice-clip")) at = at[way];
    const id = at?.getAttribute("data-voice-clip");
    if (id) ids.push(id);
  }
  return ids;
}

/** Whether the keyboard has no place: the control that had it went, and nothing took it. */
function keyboardLost(): boolean {
  const now = document.activeElement;
  return now === null || now === document.body;
}

/** Focus to the first of the cards `ids` still drawn, else to the composer's text box, else
 *  (no composer: no model left) to the top bar's Get models. */
function focusAfterDelete(ids: string[]) {
  const cards = Array.from(document.querySelectorAll<HTMLElement>("[data-voice-clip]"));
  for (const id of ids) {
    const card = cards.find((c) => c.getAttribute("data-voice-clip") === id);
    if (!card) continue;
    const target =
      card.querySelector<HTMLElement>("[data-clip-delete]") ??
      card.querySelector<HTMLElement>("[data-clip-cancel]:not(:disabled)") ??
      card.querySelector<HTMLElement>("button:not(:disabled)");
    if (target) {
      target.focus();
      return;
    }
  }
  window.dispatchEvent(new Event("app:focus-voice-text"));
  if (keyboardLost()) document.querySelector<HTMLElement>("[data-voice-get-models-button]")?.focus();
}

/** One clip's card. Drawn again only when its own clip changes (Task WW3): a clip's event,
 *  one each piece spoken, leaves every other card as it is. */
export const ClipCard = memo(function ClipCard(props: { clip: VoiceClip }) {
  const { clip } = props;
  const headingId = useId();
  const cardRef = useRef<HTMLElement>(null);
  // While the engine starts, a clip's first piece is not being spoken yet.
  const engineStarting = useVoice((s) => s.engine?.state === "starting");
  // Make again fills the composer, which is not there with no model left (Task WW1).
  const composing = !useVoice(noModelLeft);
  // Made while an older clip is being made: it waits its turn (Task WW1, R2-09). Its time is
  // counted from when its turn came, not from when it was made.
  const waiting = useVoice((s) => waitsItsTurn(s.clips, clip));
  const [sawWait, setSawWait] = useState(waiting);
  if (waiting && !sawWait) setSawWait(true);
  // An action on its way (the card's buttons wait), why the last one failed, and what the last
  // one has to say (where the file was saved; what Make again could not put back).
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ErrorInfo | null>(null);
  const [said, setSaid] = useState<ReactNode>(null);
  const [copied, setCopied] = useState(false);
  const [detailsOpen, setDetailsOpen] = useState(false);
  // [0.7.0 C11] Play finished pieces while the clip is still working.
  const [livePlaying, setLivePlaying] = useState(false);
  const liveActive = useRef(false);
  const liveAudio = useRef<HTMLAudioElement | null>(null);
  const liveUrl = useRef<string | null>(null);
  const piecesDoneRef = useRef(clip.piecesDone);
  useEffect(() => {
    piecesDoneRef.current = clip.piecesDone;
  }, [clip.piecesDone]);

  const haltLivePlay = useCallback(() => {
    liveActive.current = false;
    if (liveAudio.current) {
      liveAudio.current.pause();
      liveAudio.current = null;
    }
    if (liveUrl.current) {
      URL.revokeObjectURL(liveUrl.current);
      liveUrl.current = null;
    }
    setLivePlaying(false);
  }, []);

  const stopLivePlay = useCallback(() => {
    haltLivePlay();
    playbackEnded(haltLivePlay);
  }, [haltLivePlay]);

  // What turns "Copied" back to "Copy text"; cleared as the card goes (a clip deleted).
  const copiedTimer = useRef<number | null>(null);
  useEffect(
    () => () => {
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
      stopLivePlay();
    },
    [stopLivePlay],
  );

  // Stop live-piece preview once the clip finishes and swaps to the full player.
  useEffect(() => {
    if (clip.state !== "working" && liveActive.current) stopLivePlay();
  }, [clip.state, stopLivePlay]);

  async function toggleLivePlay() {
    if (liveActive.current) {
      stopLivePlay();
      return;
    }
    liveActive.current = true;
    setLivePlaying(true);
    playbackStarted(haltLivePlay);
    let idx = 0;
    try {
      while (liveActive.current && idx < piecesDoneRef.current) {
        const bytes = await store().clipPieceBytes(clip.id, idx);
        if (!liveActive.current) break;
        const url = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
        liveUrl.current = url;
        const audio = new Audio(url);
        audio.playbackRate = store().speed;
        liveAudio.current = audio;
        await new Promise<void>((resolve) => {
          audio.addEventListener("ended", () => resolve(), { once: true });
          audio.addEventListener("error", () => resolve(), { once: true });
          audio.play().catch(() => resolve());
        });
        URL.revokeObjectURL(url);
        if (liveUrl.current === url) liveUrl.current = null;
        if (liveAudio.current === audio) liveAudio.current = null;
        idx += 1;
      }
    } catch {
      // Piece not ready or clip finished; end cleanly.
    } finally {
      stopLivePlay();
    }
  }

  const store = useVoice.getState;
  const perform = (action: () => Promise<void>) => {
    setBusy(true);
    setFailure(null);
    setSaid(null);
    action().then(
      () => setBusy(false),
      (e: unknown) => {
        setBusy(false);
        setFailure(toErrorInfo(e));
      },
    );
  };

  // Cancel was pressed and the clip has not stopped yet (Task WW3, R3-21): the Cancel that had the
  // keyboard goes with the working block, so the keyboard is put back on what stays.
  const cancelAsked = useRef(false);
  const cancel = () => {
    cancelAsked.current = true;
    perform(() =>
      store()
        .cancelClip(clip.id)
        .catch((e: unknown) => {
          cancelAsked.current = false;
          throw e;
        }),
    );
  };
  const saveAs = () =>
    perform(async () => {
      const path = await saveDialog({
        defaultPath: fileNameOf(clip.firstLine),
        filters: [{ name: VOICE.clip.fileType, extensions: ["wav"] }],
      });
      if (typeof path !== "string") return;
      await store().saveClipAs(clip.id, path);
      setSaid(
        <span className="break-words">
          <SavedTo path={path} />
        </span>,
      );
    });
  const copy = () => {
    setFailure(null);
    setSaid(null);
    Promise.resolve()
      .then(() => (ipc.isTauri() ? writeText(clip.text) : navigator.clipboard.writeText(clip.text)))
      .then(
        () => {
          setCopied(true);
          if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
          copiedTimer.current = window.setTimeout(() => {
            copiedTimer.current = null;
            setCopied(false);
          }, 1500);
        },
        () => setFailure({ code: "clip_copy_failed", message: VOICE.clip.noCopy, nextStep: "", details: "" }),
      );
  };
  const makeAgain = () => {
    const back = store().makeAgain(clip);
    setFailure(null);
    const missing: string[] = [];
    if (!back.model) missing.push(VOICE.clip.modelGone);
    if (!back.voice) {
      // What stands in the voice's place: the model's default voice, or none to fall back on.
      const now = store();
      const fallsBack = voiceName(now.voice, now.voices, chosenModel(now)) !== null;
      missing.push(fallsBack ? VOICE.clip.voiceGone : VOICE.clip.voiceGonePick);
    }
    setSaid(missing.length > 0 ? missing.map((line) => <span key={line}>{line}</span>) : null);
    requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-voice-text")));
  };
  const remove = () =>
    perform(async () => {
      if (!(await confirmBox(VOICE.clip.confirmDelete))) return;
      const next = neighbours(cardRef.current);
      await store().deleteClip(clip.id);
      requestAnimationFrame(() => focusAfterDelete(next));
    });

  const working = clip.state === "working";
  // The clip stopped after Cancel: with what was made kept, the keyboard goes to its Play (else the
  // card's first action), unless it went somewhere else since. A clip stopped before any piece was
  // made has no card, so it goes to the composer's text box as the card goes.
  useLayoutEffect(() => {
    if (working || !cancelAsked.current) return;
    cancelAsked.current = false;
    if (!keyboardLost()) return;
    const card = cardRef.current;
    (card?.querySelector<HTMLElement>("[data-voice-player] button") ?? card?.querySelector<HTMLElement>("button:not(:disabled)"))?.focus();
  }, [working]);
  useEffect(
    () => () => {
      if (cancelAsked.current) requestAnimationFrame(() => keyboardLost() && focusAfterDelete([]));
    },
    [],
  );
  // What was made can be played: a finished clip, or the pieces made before it stopped or failed.
  const hasSound = clip.state === "done" || (!working && clip.piecesDone > 0);
  const pct = clip.piecesTotal > 0 ? Math.round((Math.min(clip.piecesDone, clip.piecesTotal) / clip.piecesTotal) * 100) : null;
  // The piece being spoken is the one after those made.
  const status = waiting
    ? VOICE.clip.waiting
    : clip.piecesTotal === 0 || (clip.piecesDone === 0 && engineStarting)
      ? VOICE.clip.starting
      : VOICE.clip.speaking(Math.min(clip.piecesDone + 1, clip.piecesTotal), clip.piecesTotal);
  // Why it failed, in the backend's words; with none given, that it did.
  const error =
    clip.state === "failed"
      ? (clip.error ?? { code: "clip_failed", message: VOICE.clip.failed, nextStep: VOICE.clip.failedNext, details: "" })
      : null;

  return (
    <article ref={cardRef} data-voice-clip={clip.id} data-state={clip.state} aria-labelledby={headingId} className={RUN_CARD}>
      <div className="flex min-w-0 flex-col gap-0.5">
        {/* The first line, and at its right the clip's length. */}
        <div className="flex items-baseline gap-3">
          <h3 id={headingId} className="line-clamp-2 min-w-0 flex-1 text-section break-words">
            {clip.firstLine}
          </h3>
          {clip.seconds > 0 && (
            <span data-clip-length className="ml-auto shrink-0 text-sm text-fg-muted tabular-nums">
              {lengthWords(clip.seconds)}
            </span>
          )}
        </div>
        <p className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-meta">
          <span data-clip-made-with className="min-w-0 break-words">
            {madeWith(clip)}
          </span>
          {/* A clip stopped before any piece was made has no card (Clips.tsx `forgotten`). */}
          {clip.state === "stopped" && (
            <span className="rounded-full bg-bg-muted px-2 py-px text-xs font-medium text-fg-muted">
              {VOICE.clip.stopped(clip.piecesDone, clip.piecesTotal)}
            </span>
          )}
        </p>
      </div>

      {clip.notes.length > 0 && (
        <div className="flex flex-col gap-0.5">
          {clip.notes.map((note) => (
            <p key={note} className="flex items-start gap-1.5 text-xs text-warning">
              <Info size={13} aria-hidden className="mt-px shrink-0" />
              <span className="min-w-0 break-words">{note}</span>
            </p>
          ))}
        </div>
      )}

      {working && (
        <>
          <div
            role="progressbar"
            aria-label={VOICE.clip.progress}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={pct ?? undefined}
            className="h-1 w-full overflow-hidden rounded-full bg-bg-muted"
          >
            <div className="h-full rounded-full bg-accent transition-[width] duration-300 ease-out" style={{ width: `${pct ?? 0}%` }} />
          </div>
          <div data-clip-working className="flex flex-wrap items-center gap-2 text-sm">
            {waiting ? (
              <Hourglass size={14} aria-hidden className="shrink-0 text-fg-muted" />
            ) : (
              <Loader2 size={14} aria-hidden className="shrink-0 animate-spin text-fg-muted" />
            )}
            <p className="min-w-0 flex-1 tabular-nums">
              <span>{status}</span>
              {/* How long it has been spoken for, counted up each second while it is. */}
              {!waiting && <SoFar createdAt={clip.createdAt} fromNow={sawWait} />}
            </p>
            {clip.piecesDone > 0 && (
              <button
                type="button"
                className={`${CARD_BUTTON} inline-flex items-center gap-1`}
                aria-describedby={headingId}
                onClick={() => void toggleLivePlay()}
              >
                {livePlaying ? <Square size={11} aria-hidden /> : <Play size={12} aria-hidden />}
                {livePlaying ? VOICE_POLISH.stopPlaying : VOICE_POLISH.playWhileMaking}
              </button>
            )}
            <button type="button" data-clip-cancel className={CARD_BUTTON} aria-describedby={headingId} disabled={busy} onClick={cancel}>
              {VOICE.clip.cancel}
            </button>
          </div>
        </>
      )}

      {hasSound && <Player clip={clip} describedBy={headingId} />}

      {error && (
        <div role="alert" className="flex gap-2.5 rounded-xl border border-danger/25 bg-danger/[0.06] p-3">
          <CircleAlert size={16} aria-hidden className="mt-0.5 shrink-0 text-danger" />
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <p className="text-sm font-medium break-words">{error.message}</p>
            {error.nextStep && <p className="text-sm break-words text-fg-muted">{error.nextStep}</p>}
            {/* The engine's own last lines, under their button, which stays where it is. */}
            {error.details && (
              <div className="flex">
                <button
                  type="button"
                  className={`${GHOST_BUTTON} -ml-2 aria-expanded:text-fg`}
                  aria-expanded={detailsOpen}
                  onClick={() => setDetailsOpen((open) => !open)}
                >
                  {VOICE.clip.details}
                  <ChevronDown size={14} aria-hidden className={clsx("transition-transform", detailsOpen && "rotate-180")} />
                </button>
              </div>
            )}
            {detailsOpen && error.details && (
              <pre className="max-h-40 overflow-y-auto rounded-md border border-border bg-surface p-2 text-xs break-words whitespace-pre-wrap text-fg-muted">
                {error.details}
              </pre>
            )}
          </div>
        </div>
      )}

      {!working && (
        // Close together, so the four fit one row on a card of the window's smallest width.
        <div className="flex flex-wrap items-center gap-1">
          {hasSound && (
            <button type="button" className={CARD_ACTION} aria-describedby={headingId} disabled={busy} onClick={saveAs}>
              <ArrowDownToLine size={14} aria-hidden />
              {VOICE.clip.saveAs}
            </button>
          )}
          <button type="button" className={CARD_ACTION} aria-describedby={headingId} onClick={copy}>
            {copied ? <Check size={14} aria-hidden className="text-success" /> : <Copy size={14} aria-hidden />}
            {copied ? VOICE.clip.copied : VOICE.clip.copyText}
          </button>
          {composing && (
            <button type="button" className={CARD_ACTION} aria-describedby={headingId} onClick={makeAgain}>
              <RotateCcw size={14} aria-hidden />
              {VOICE.clip.makeAgain}
            </button>
          )}
          <button type="button" data-clip-delete className={CARD_ACTION} aria-describedby={headingId} disabled={busy} onClick={remove}>
            <Trash2 size={14} aria-hidden />
            {VOICE.clip.delete}
          </button>
        </div>
      )}

      {/* "Copied" for a screen reader (Task WW3, R3-22): a label changing on the focused button is
          not heard. Always here, so it is a live region before the word comes. */}
      <span aria-live="polite" className="sr-only">
        {copied ? VOICE.clip.copied : ""}
      </span>
      {said && (
        <p role="status" className="flex flex-col gap-0.5 text-xs text-fg-muted">
          {said}
        </p>
      )}
      {failure && (
        <div className="text-xs" role="alert">
          <p className="text-danger">{failure.message}</p>
          {failure.nextStep && <p className="text-fg-muted">{failure.nextStep}</p>}
        </div>
      )}
    </article>
  );
});
