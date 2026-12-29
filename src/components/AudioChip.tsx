import { useState } from "react";
import { FileAudio, Loader2, X } from "lucide-react";
import { DICTATE } from "../lib/words";
import type { AudioAttachment, Draft } from "../store/drafts";
import { useDictate } from "../store/dictate";
import { ATTACHMENT_CHIP, CHIP_REMOVE } from "./chatStyles";
import { FOCUS_RING } from "./ui/styles";

// [0.4.0 B2] An audio file attached in the chat box: its name, *Turn into text* and remove. The
// file is not sent with the message; *Turn into text* sends its bytes to the app's own speech
// engine, puts the words in the box at the caret, and the chip goes.

/** Audio files the chat box takes (what `voice::decode::decode_bytes` reads). */
export const AUDIO_EXTENSIONS = [".wav", ".mp3", ".flac", ".ogg"];
/** Audio files in one box at most. */
export const MAX_AUDIOS = 4;
/** The largest audio file (`MAX_FILE_BYTES` in src-tauri/src/dictate/transcribe.rs). */
export const MAX_AUDIO_BYTES = 32 * 1024 * 1024;

/** Whether `file` is an audio file the box takes. */
export function isAudioFile(file: File): boolean {
  const name = file.name.toLowerCase();
  return file.type.startsWith("audio/") || AUDIO_EXTENSIONS.some((ext) => name.endsWith(ext));
}

let lastAudioId = 0;

/** `draft` with the audio `files` after its own, up to `MAX_AUDIOS`; one too large, or past the
 *  limit, is said in `problem`. */
export function withAudios(draft: Draft, files: readonly File[]): Draft {
  const problems: string[] = [];
  const fits = files.filter((f) => {
    if (f.size <= MAX_AUDIO_BYTES) return true;
    problems.push(DICTATE.file.tooBig(f.name));
    return false;
  });
  const all = [...draft.audios, ...fits.map((file) => ({ id: ++lastAudioId, fileName: file.name || "audio", file }))];
  if (all.length > MAX_AUDIOS) problems.push(DICTATE.file.tooMany(MAX_AUDIOS));
  const audios = all.slice(0, MAX_AUDIOS);
  const problem = problems.length > 0 ? [draft.problem, ...problems].filter(Boolean).join(" ") : draft.problem;
  return { ...draft, audios, problem };
}

/** One attached audio file. `onText` gets its words; `onProblem` why it could not be read. */
export function AudioChip(props: {
  audio: AudioAttachment;
  onText(text: string): void;
  onProblem(message: string): void;
  onRemove(): void;
}) {
  const { audio } = props;
  const [working, setWorking] = useState(false);

  function turn() {
    setWorking(true);
    useDictate
      .getState()
      .transcribeFile(audio.file)
      .then(props.onText, (e: unknown) => props.onProblem(e instanceof Error ? e.message : String(e)))
      .finally(() => setWorking(false));
  }

  return (
    <span data-audio-chip data-item={`audio-${audio.id}`} className={ATTACHMENT_CHIP}>
      <FileAudio size={12} className="shrink-0 text-fg-muted" aria-hidden />
      <span className="truncate">{audio.fileName}</span>
      <button
        type="button"
        onClick={turn}
        disabled={working}
        aria-busy={working || undefined}
        className={`inline-flex shrink-0 items-center gap-1 rounded-md px-1 text-accent underline disabled:no-underline disabled:opacity-70 ${FOCUS_RING}`}
      >
        {working && <Loader2 size={11} className="animate-spin" aria-hidden />}
        {working ? DICTATE.file.working : DICTATE.file.turnIntoText}
      </button>
      <button
        type="button"
        aria-label={DICTATE.file.remove(audio.fileName)}
        onClick={props.onRemove}
        disabled={working}
        className={CHIP_REMOVE}
      >
        <X size={11} aria-hidden />
      </button>
    </span>
  );
}
