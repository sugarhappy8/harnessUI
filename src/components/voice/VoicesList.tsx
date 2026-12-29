import { useCallback, useId, useRef, useState } from "react";
import { Dialog } from "radix-ui";
import clsx from "clsx";
import { AudioLines, Pencil, Plus, Trash2, X } from "lucide-react";
import { confirmBox } from "../../lib/confirm";
import type { ErrorInfo } from "../../lib/types";
import { UI, VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { nameProblem, useVoice } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { GHOST_BUTTON, PANEL_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { IconTile } from "../light/IconTile";
import { ListMotion } from "../light/ListMotion";
import { SoundBars } from "../light/Marks";
import { Scene } from "../light/Scene";
import { FOCUS_RING } from "../ui/styles";
import { lengthWords } from "./Player";
import { ProblemNote, SoundToggle, useSound } from "./Sound";
import type { Voice } from "./types";

// The person's voices (0.3.0 Task W3): a list of the voices they made, each with its length and
// language, *Play* (its own recording, `voice_voice_reference`), *Rename* (in place, with the
// name's rules said as it is typed; Enter saves, Escape leaves it) and *Delete* (asked first,
// with what deleting does). What the backend refuses is said in the voice's row. `VoicesList`
// is the list alone, for Settings → Voice to hold too (Task W4); `VoicesDialog` is the list as
// Voice opens it from the voice picker's *Manage voices*, with *Make a voice from your audio*.

/** A language's name, from its code: "English" for "en"; the code itself when there is none. */
export function languageName(code: string): string {
  try {
    return new Intl.DisplayNames(["en"], { type: "language" }).of(code) ?? code;
  } catch {
    return code;
  }
}

/** The person's voices, or a line saying there are none yet. Task WW1 (R2-34): what the backend
 *  said of a voice that is gone all the same (deleted, but its recording could not be removed)
 *  is said over the list, since its row went with it, until it is dismissed or another delete. */
export function VoicesList() {
  const voices = useVoice((s) => s.voices);
  const [gone, setGone] = useState<ErrorInfo | null>(null);
  const list = useRef<HTMLUListElement>(null);
  const note = gone && (
    <ErrorBanner error={gone} onDismiss={() => setGone(null)} />
  );
  if (voices.length === 0) {
    return (
      <div className="flex flex-col gap-2">
        {note}
        <NoVoices />
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-2">
      {note}
      <ListMotion list={list} items={voices.map((v) => v.id)} />
      <ul ref={list} aria-label={VOICE.voices.title} className="relative flex flex-col gap-2">
        {voices.map((voice) => (
          <VoiceRow
            key={voice.id}
            voice={voice}
            onDeleting={() => setGone(null)}
            onGone={setGone}
          />
        ))}
      </ul>
    </div>
  );
}

/** No voice of the person's yet. */
function NoVoices() {
  return (
    <div className="niche flex items-center gap-4 rounded-xl p-4">
      <Scene name="voice" size="sm" />
      <div className="flex min-w-0 flex-col gap-0.5">
        <p className="text-sm font-medium">{VOICE.voices.none}</p>
        <p className="text-sm text-fg-muted">{VOICE.voices.noneHint}</p>
      </div>
    </div>
  );
}

/** One voice: its name and what it is, then Play, Rename and Delete. `onGone`: what the backend
 *  said when the voice is gone though its delete was refused (the row goes with the voice). */
function VoiceRow(props: {
  voice: Voice;
  onDeleting(): void;
  onGone(error: ErrorInfo): void;
}) {
  const { voice } = props;
  const nameId = useId();
  const problemId = useId();
  const voices = useVoice((s) => s.voices);
  const read = useCallback(
    () => useVoice.getState().voiceReference(voice.id),
    [voice.id],
  );
  const sound = useSound(read, voice.id);
  // The new name while the voice is renamed; `null` otherwise.
  const [renaming, setRenaming] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);

  const problem =
    renaming === null ? null : nameProblem(renaming, voices, voice.id);
  const problemWords =
    problem === null || problem.kind === "empty"
      ? null
      : problem.kind === "colon"
        ? VOICE.make.nameColon
        : problem.kind === "long"
          ? VOICE.make.nameLong(problem.length)
          : VOICE.make.nameTaken(problem.name);

  const startRename = () => {
    setError(null);
    setRenaming(voice.name);
  };

  const saveName = () => {
    if (renaming === null || problem !== null || busy) return;
    const name = renaming.trim();
    if (name === voice.name) {
      setRenaming(null);
      return;
    }
    setBusy(true);
    setError(null);
    useVoice
      .getState()
      .renameVoice(voice.id, name)
      .then(() => setRenaming(null))
      .catch((e: unknown) => setError(toErrorInfo(e)))
      .finally(() => setBusy(false));
  };

  const remove = async () => {
    setError(null);
    if (!(await confirmBox(VOICE.voices.confirmDelete(voice.name)))) return;
    setBusy(true);
    props.onDeleting();
    try {
      await useVoice.getState().deleteVoice(voice.id);
    } catch (e: unknown) {
      // Gone all the same: said over the list. Still there: said in the row.
      if (useVoice.getState().voices.some((v) => v.id === voice.id)) {
        setError(toErrorInfo(e));
        setBusy(false);
      } else {
        props.onGone(toErrorInfo(e));
      }
    }
  };

  const meta = voice.language
    ? `${lengthWords(voice.seconds)} · ${languageName(voice.language)}`
    : lengthWords(voice.seconds);

  return (
    <li
      data-item={voice.id}
      className="slab flex min-w-0 flex-col gap-2 rounded-xl px-3.5 py-3"
    >
      {sound.element}
      {renaming === null ? (
        <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2">
          {sound.playing ? (
            <span aria-hidden className="icon-tile icon-tile-sm" data-tone="lamp">
              <SoundBars />
            </span>
          ) : (
            <IconTile icon={AudioLines} size="sm" tone="plain" />
          )}
          <div className="flex min-w-0 flex-1 flex-col">
            <span
              id={nameId}
              data-voice-name
              className="truncate text-sm font-medium"
            >
              {voice.name}
            </span>
            <span className="text-xs text-fg-muted tabular-nums">{meta}</span>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <SoundToggle
              sound={sound}
              label={VOICE.voices.play}
              bars={false}
              describedBy={nameId}
            />
            <button
              type="button"
              aria-describedby={nameId}
              disabled={busy}
              onClick={startRename}
              className={GHOST_BUTTON}
            >
              <Pencil size={14} aria-hidden />
              {VOICE.voices.rename}
            </button>
            <button
              type="button"
              aria-describedby={nameId}
              disabled={busy}
              onClick={() => void remove()}
              className={clsx(GHOST_BUTTON, "hover:text-danger")}
            >
              <Trash2 size={14} aria-hidden />
              {VOICE.voices.delete}
            </button>
          </div>
        </div>
      ) : (
        <div data-voice-rename className="flex min-w-0 flex-col gap-1">
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <input
              type="text"
              value={renaming}
              autoFocus
              autoComplete="off"
              spellCheck={false}
              aria-label={VOICE.voices.newName(voice.name)}
              aria-invalid={problemWords !== null || undefined}
              aria-describedby={problemWords !== null ? problemId : undefined}
              onChange={(e) => setRenaming(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  saveName();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  setRenaming(null);
                  setError(null);
                }
              }}
              className={clsx(
                "h-8 min-w-40 flex-1 rounded-lg border bg-bg px-2.5 text-sm hover:border-border-strong",
                problemWords !== null ? "border-danger/60" : "border-border",
                FOCUS_RING,
              )}
            />
            <button
              type="button"
              disabled={problem !== null || busy}
              onClick={saveName}
              className={`btn-primary h-8 rounded-lg px-3.5 text-sm font-medium disabled:opacity-60 ${FOCUS_RING}`}
            >
              {VOICE.voices.save}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setRenaming(null);
                setError(null);
              }}
              className={SECONDARY_BUTTON}
            >
              {VOICE.voices.cancel}
            </button>
          </div>
          {problemWords !== null && (
            <p id={problemId} className="text-xs font-medium text-danger">
              {problemWords}
            </p>
          )}
        </div>
      )}
      {error && <ProblemNote error={error} />}
      {sound.error && <ProblemNote error={sound.error} />}
    </li>
  );
}

/** The person's voices as a dialog over Voice, while the store's `voicesOpen` is on. */
export function VoicesDialog() {
  const close = () => useVoice.getState().showVoices(false);
  return (
    <Dialog.Root open onOpenChange={(o) => !o && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content
          aria-describedby={undefined}
          data-voices-dialog
          // Escape in a name's box leaves the name as it was; it does not close the list.
          onEscapeKeyDown={(e) => {
            if (
              e.target instanceof Element &&
              e.target.closest("[data-voice-rename]")
            )
              e.preventDefault();
          }}
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            if (!useVoice.getState().makeVoiceOpen)
              document
                .querySelector<HTMLElement>("[data-voice-picker]")
                ?.focus();
          }}
          className="fixed top-1/2 left-1/2 flex max-h-[min(40rem,92vh)] w-[34rem] max-w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface text-fg shadow-pop"
        >
          <div className="dialog-bar mb-4 flex items-center justify-between gap-3 rounded-t-2xl px-5 py-3">
            <Dialog.Title className="text-title">
              {VOICE.voices.title}
            </Dialog.Title>
            <Dialog.Close
              aria-label={UI.close}
              className={`rounded-lg p-1.5 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-5 pb-4">
            <VoicesList />
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border px-5 py-3">
            <button
              type="button"
              className={PANEL_BUTTON}
              onClick={() => useVoice.getState().showMakeVoice(true)}
            >
              <Plus size={14} aria-hidden className="text-accent" />
              {VOICE.picker.make}
            </button>
            <button type="button" className={SECONDARY_BUTTON} onClick={close}>
              {VOICE.make.done}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
