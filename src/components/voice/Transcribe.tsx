import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { useRef } from "react";
import { ArrowDownToLine, FileAudio, MessageSquare, RotateCcw, Square } from "lucide-react";
import type { TranscriptFormat } from "../../lib/dictate/types";
import { confirmBox } from "../../lib/confirm";
import { TRANSCRIBE_WORDS } from "../../lib/words";
import { useApp } from "../../store/app";
import { editDraft } from "../../store/drafts";
import { useStudio } from "../../store/studio";
import { useTranscribe } from "../../store/transcribe";
import { ErrorBanner } from "../ErrorBanner";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { isAudio, KINDS, notReadWhy } from "./MakeVoice";
import { DropVeil, useFilesOver } from "../light/DropVeil";
import { Progress } from "../light/Progress";
import { EmptyPanel } from "../light/Scene";
import { useDroppedFiles } from "./useDroppedFiles";

function formatStamp(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  const h = Math.floor(whole / 3600);
  const m = Math.floor((whole % 3600) / 60);
  const s = whole % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

function baseName(path: string | null): string {
  if (!path) return "";
  return path.split(/[\\/]/).pop() ?? path;
}

function defaultSaveName(filePath: string | null, ext: TranscriptFormat): string {
  const base = baseName(filePath).replace(/\.[^.]+$/, "") || "transcript";
  return `${base}.${ext}`;
}

/** Whether the transcript on screen may go: saved, or the person said so. */
async function mayDiscard(): Promise<boolean> {
  return !useTranscribe.getState().unsaved || (await confirmBox(TRANSCRIBE_WORDS.confirmDiscard));
}

/** Transcribes `path` in place of what is on screen. */
async function transcribe(path: string) {
  if (useTranscribe.getState().working || !(await mayDiscard())) return;
  // Another recording may have been started while the question was open.
  if (!useTranscribe.getState().working) await useTranscribe.getState().start(path);
}

async function startOver() {
  if (await mayDiscard()) useTranscribe.getState().clear();
}

/** [0.7.0 C12] Full-page *Transcribe a recording* view inside Voice. */
export function TranscribeView() {
  const filePath = useTranscribe((s) => s.filePath);
  const working = useTranscribe((s) => s.working);
  const doneSeconds = useTranscribe((s) => s.doneSeconds);
  const segments = useTranscribe((s) => s.segments);
  const text = useTranscribe((s) => s.text);
  const partial = useTranscribe((s) => s.partial);
  const unsaved = useTranscribe((s) => s.unsaved);
  const error = useTranscribe((s) => s.error);
  const notice = useTranscribe((s) => s.notice);

  async function chooseFile() {
    const selected = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "Audio", extensions: KINDS }],
    });
    if (typeof selected === "string") {
      await transcribe(selected);
    }
  }

  useDroppedFiles((paths) => {
    if (useTranscribe.getState().working) return;
    const path = paths.find(isAudio);
    if (path !== undefined) void transcribe(path);
    else useTranscribe.setState({ error: { code: "bad_audio", message: notReadWhy(paths[0]!), nextStep: "", details: "" } });
  });

  async function saveAs(format: TranscriptFormat) {
    const path = await saveDialog({
      defaultPath: defaultSaveName(filePath, format),
      filters: [{ name: format.toUpperCase(), extensions: [format] }],
    });
    if (typeof path === "string") {
      await useTranscribe.getState().save(format, path);
    }
  }

  async function summariseInChat() {
    if (!text.trim()) return;
    const prompt = TRANSCRIBE_WORDS.summarisePrompt(text);
    // On the first screen, for a chat of its own: that is where the draft is, so it is shown. What
    // was written there already stays.
    await useApp.getState().openChat(null);
    editDraft(null, (d) => ({ ...d, text: d.text.trim() === "" ? prompt : `${d.text.trimEnd()}\n\n${prompt}` }));
    useStudio.getState().showChat();
    requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-input")));
  }

  const view = useRef<HTMLDivElement>(null);
  const filesOver = useFilesOver(view, working);
  const hasTranscript = segments.length > 0;

  return (
    <div ref={view} data-transcribe-view className="relative mx-auto flex w-full max-w-5xl flex-col gap-4 px-6 pt-5 pb-8 max-sm:px-4">
      <DropVeil over={filesOver} label={TRANSCRIBE_WORDS.dropHere} className="rounded-2xl" />
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-72 flex-1">
          <h2 className="text-view-title">{TRANSCRIBE_WORDS.title}</h2>
          <p className="mt-0.5 text-sm text-fg-muted">{TRANSCRIBE_WORDS.subtitle}</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button type="button" disabled={working} onClick={() => void chooseFile()} className={`${PRIMARY_BUTTON} inline-flex items-center gap-1.5`}>
            <FileAudio size={15} aria-hidden />
            {TRANSCRIBE_WORDS.chooseFile}
          </button>
          {working && (
            <button
              type="button"
              onClick={() => void useTranscribe.getState().cancel()}
              className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
            >
              <Square size={13} aria-hidden />
              {TRANSCRIBE_WORDS.cancel}
            </button>
          )}
          {!working && (hasTranscript || filePath) && (
            <button
              type="button"
              onClick={() => void startOver()}
              className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
            >
              <RotateCcw size={14} aria-hidden />
              {TRANSCRIBE_WORDS.clear}
            </button>
          )}
        </div>
      </div>

      {error && <ErrorBanner error={error} onDismiss={() => useTranscribe.getState().dismissError()} />}

      {working && (
        <div role="status" className="slab enter flex flex-col gap-2.5 rounded-xl p-4 text-sm">
          <span className="min-w-0 truncate tabular-nums">
            {baseName(filePath)} · {TRANSCRIBE_WORDS.progress(doneSeconds)}
          </span>
          {/* How long the recording is, is only known at its end. */}
          <Progress value={null} />
        </div>
      )}

      {!working && !hasTranscript && (
        <EmptyPanel scene="voice" className="niche rounded-2xl py-12!">
          <p>{TRANSCRIBE_WORDS.dropHint}</p>
        </EmptyPanel>
      )}

      {hasTranscript && (
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-xs text-fg-muted">
              {filePath && <span className="font-medium text-fg">{baseName(filePath)}</span>}
              {unsaved && <span className="tint rounded-full px-2 py-0.5 font-medium text-warning">{TRANSCRIBE_WORDS.unsavedNote}</span>}
              {notice === "saved" && <span className="text-success">{TRANSCRIBE_WORDS.saved}</span>}
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              <button type="button" disabled={working} onClick={() => void saveAs("txt")} className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}>
                <ArrowDownToLine size={13} aria-hidden />
                {TRANSCRIBE_WORDS.saveText}
              </button>
              <button type="button" disabled={working} onClick={() => void saveAs("srt")} className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}>
                <ArrowDownToLine size={13} aria-hidden />
                {TRANSCRIBE_WORDS.saveSrt}
              </button>
              <button type="button" disabled={working} onClick={() => void saveAs("vtt")} className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}>
                <ArrowDownToLine size={13} aria-hidden />
                {TRANSCRIBE_WORDS.saveVtt}
              </button>
              <button type="button" disabled={working} onClick={() => void summariseInChat()} className={`${PRIMARY_BUTTON} inline-flex items-center gap-1.5`}>
                <MessageSquare size={13} aria-hidden />
                {TRANSCRIBE_WORDS.summariseInChat}
              </button>
            </div>
          </div>

          {partial && (
            <p role="status" className="text-xs text-warning">
              {TRANSCRIBE_WORDS.partial}
            </p>
          )}

          <div className="slab flex flex-col gap-2 rounded-2xl p-4">
            {segments.map((seg, i) => (
              <div
                key={`${seg.startS}-${i}`}
                // Only the line that was just heard comes in, however many there are.
                className={`flex items-baseline gap-3 text-sm ${working && i === segments.length - 1 ? "enter-fade" : ""}`}
              >
                <span className="w-16 shrink-0 font-mono text-xs text-fg-muted tabular-nums">{formatStamp(seg.startS)}</span>
                <p className="min-w-0 flex-1 leading-relaxed break-words whitespace-pre-wrap">{seg.text}</p>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
