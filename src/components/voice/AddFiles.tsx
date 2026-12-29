import { useCallback, useEffect, useId, useRef, useState } from "react";
import { Dialog } from "radix-ui";
import { ArrowRight, CheckCircle2, X } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { formatBytes } from "../../lib/format";
import type { ErrorInfo } from "../../lib/types";
import { UI, VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useVoice } from "../../store/voice";
import { visiblePath } from "../FolderChip";
import { FileHead, ModeQuestion, Problem, Working } from "../studio/ImportDialog";
import { DIALOG_CLOSE, DIALOG_OVERLAY, DIALOG_PANEL, DIALOG_PRIMARY, SECONDARY_BUTTON } from "../studio/styles";
import { VerdictBadge, reasonWords } from "./ModelCard";
import { pickModelAndFocus } from "./SuggestedModels";
import type { VoiceFilesInspection, VoiceModel } from "./types";

// *Add a model file* in Voice (0.3.0 Task W5, design 6.3), drawn as Studio's is
// (studio/ImportDialog.tsx: its dialog, file head, working line, problem box and copy-or-in-place
// question, imported, not copied). It is open while the store's `addFilesOpen` is, from Get
// models' header and the model sheet's foot. Its steps:
// 1. the app's file chooser opens at once, for one or two .gguf files (a voice model is a model
//    file and its speech part); the dialog opens only once files are chosen (0.3.0 VP2: closed
//    without a file, nothing of the app's showed behind it);
// 2. the files are read (`voice_inspect_files`; with one file, the backend looks beside it for the
//    other half), and what was found is said: the model's name and size, its verdict in the
//    design's words, and the two files (or "Not found");
// 3. for files that can run and are outside the models folder: "Copy into the models folder" or
//    "Use it where it is"; inside it, they are used where they are, without asking;
// 4. *Add* (`voice_add_files`), then "Added", with *Use it* once the model is listed.
// Files that cannot run say why and offer other files, never *Add*. A refusal is said in the
// backend's words, and *Add* stays. While the files are being added, the dialog stays open. Focus
// goes back to what opened it, else to the composer's model chip.
//
// Studio's own dialog is not used as it is: it reads one file, plans a picture model's parts and
// shows Studio's labels, where a voice model is two files with Voice's verdict.

/** Where the dialog is. */
type Step =
  /** The file chooser is open, the first time: the dialog is not shown yet. */
  | { at: "choosing" }
  /** More than two files were chosen: none is read. */
  | { at: "tooMany" }
  /** The files are being read. */
  | { at: "reading"; paths: string[] }
  /** Read: what was found, and (after a refused *Add*) why it was not added. */
  | { at: "read"; files: VoiceFilesInspection; problem: ErrorInfo | null }
  | { at: "adding"; files: VoiceFilesInspection; mode: "copy" | "inPlace" }
  | { at: "done"; files: VoiceFilesInspection; model: VoiceModel }
  /** The chooser or the files could not be read. */
  | { at: "failed"; paths: string[]; error: ErrorInfo };

/** A file's name from its path, on any system. */
function nameOf(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** A line said as a problem, in the dialog's own words. */
function said(message: string): ErrorInfo {
  return { code: "add_files_problem", message, nextStep: "", details: "" };
}

/** The dialog; VoiceView draws it while `addFilesOpen`. */
export function AddFiles() {
  const showAddFiles = useVoice((s) => s.showAddFiles);
  const [step, setStep] = useState<Step>({ at: "choosing" });
  const [mode, setMode] = useState<"copy" | "inPlace">("copy");
  // Counts the files chosen, and the closing, so a late answer for files chosen before is dropped.
  const run = useRef(0);
  const opener = useRef<Element | null>(null);
  // The chooser opens once per opening (React's development mode runs an effect twice).
  const started = useRef(false);

  /** The file chooser, then the files read. Closed without a file, the dialog closes too the
   *  first time (`first`), and stays as it was after *Choose other files*. */
  const choose = useCallback(async (first: boolean) => {
    const mine = ++run.current;
    let chosen: string | string[] | null;
    try {
      chosen = await open({ multiple: true, directory: false, filters: [{ name: VOICE.add.fileType, extensions: ["gguf"] }] });
    } catch (e: unknown) {
      if (mine === run.current) setStep({ at: "failed", paths: [], error: toErrorInfo(e) });
      return;
    }
    if (mine !== run.current) return;
    const paths = chosen === null ? [] : Array.isArray(chosen) ? chosen : [chosen];
    if (paths.length === 0) {
      if (first) useVoice.getState().showAddFiles(false);
      return;
    }
    if (paths.length > 2) {
      setStep({ at: "tooMany" });
      return;
    }
    setStep({ at: "reading", paths });
    try {
      const files = await useVoice.getState().inspectFiles(paths);
      if (mine !== run.current) return;
      setMode("copy");
      setStep({ at: "read", files, problem: null });
    } catch (e: unknown) {
      if (mine === run.current) setStep({ at: "failed", paths, error: toErrorInfo(e) });
    }
  }, []);

  useEffect(() => {
    if (started.current) return;
    started.current = true;
    opener.current = document.activeElement;
    void choose(true);
  }, [choose]);

  const adding = step.at === "adding";
  const close = () => {
    run.current++;
    showAddFiles(false);
  };

  /** Adds the model from the two files read: copied, or used where they are. */
  const add = async (files: VoiceFilesInspection) => {
    if (files.backbone === null || files.mmproj === null) return;
    const how = files.insideModels ? "inPlace" : mode;
    const mine = run.current;
    setStep({ at: "adding", files, mode: how });
    try {
      const model = await useVoice.getState().addFiles(files.backbone, files.mmproj, how);
      if (mine === run.current) setStep({ at: "done", files, model });
    } catch (e: unknown) {
      if (mine === run.current) setStep({ at: "read", files, problem: toErrorInfo(e) });
    }
  };

  const files = step.at === "read" || step.at === "adding" || step.at === "done" ? step.files : null;
  const works = files !== null && files.verdict.kind === "works" && files.backbone !== null && files.mmproj !== null;
  const canAdd = step.at === "read" && works;
  if (step.at === "choosing") return null;

  return (
    <Dialog.Root open onOpenChange={(o) => !o && !adding && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className={DIALOG_OVERLAY} />
        <Dialog.Content
          aria-describedby={undefined}
          data-voice-add-files
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            const back =
              opener.current instanceof HTMLElement && opener.current.isConnected && opener.current !== document.body
                ? opener.current
                : document.querySelector<HTMLElement>("[data-voice-model-chip] button");
            back?.focus();
          }}
          className={DIALOG_PANEL}
        >
          <div className="dialog-bar mb-3 flex items-center justify-between gap-3 rounded-t-2xl px-5 py-2.5">
            <Dialog.Title className="text-title">{VOICE.add.title}</Dialog.Title>
            <Dialog.Close aria-label={UI.close} disabled={adding} className={DIALOG_CLOSE}>
              <X className="size-4" aria-hidden />
            </Dialog.Close>
          </div>
          {/* Spaced tighter than Studio's (0.3.0 VP2), so a model's two files and both ways to add
              it fit a 720x480 window without scrolling. */}
          <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-5 pb-2">
            {step.at === "tooMany" && <Problem error={said(VOICE.add.tooMany)} />}
            {(step.at === "reading" || step.at === "failed") &&
              step.paths.map((p) => <FileHead key={p} name={visiblePath(nameOf(p))} meta={null} tone="muted" />)}
            {step.at === "reading" && <Working words={VOICE.add.reading} />}
            {step.at === "failed" && <Problem error={step.error} />}
            {files !== null && (
              <>
                <FileHead name={visiblePath(files.name)} meta={formatBytes(files.sizeBytes)} tone={works ? "works" : "cannot"} />
                <div className="self-start">
                  <VerdictBadge verdict={files.verdict} />
                </div>
                <Found files={files} />
              </>
            )}
            {step.at === "read" && files?.verdict.kind === "cantRun" && <Problem error={said(reasonWords(files.verdict.reason))} />}
            {step.at === "read" && works && !files.insideModels && (
              <ModeQuestion mode={mode} onMode={setMode} labels={{ mode: VOICE.add.mode, copy: VOICE.add.copy, inPlace: VOICE.add.inPlace }} />
            )}
            {step.at === "read" && step.problem && <Problem error={step.problem} />}
            {step.at === "adding" && <Working words={step.mode === "copy" ? VOICE.add.copying : VOICE.add.adding} />}
            {step.at === "done" && (
              <p role="status" className="flex items-center gap-2 text-sm font-medium text-success">
                <CheckCircle2 size={16} aria-hidden />
                {VOICE.add.done}
              </p>
            )}
          </div>
          <div className="flex flex-wrap items-center justify-end gap-2 border-t border-border px-5 py-2.5">
            {(step.at === "failed" || step.at === "tooMany" || (step.at === "read" && !canAdd)) && (
              <button type="button" onClick={() => void choose(false)} className={`${SECONDARY_BUTTON} mr-auto`}>
                {VOICE.add.chooseOther}
              </button>
            )}
            {step.at === "done" ? (
              <>
                <UseIt model={step.model} />
                <button type="button" onClick={close} className={DIALOG_PRIMARY}>
                  {VOICE.add.finish}
                </button>
              </>
            ) : (
              <>
                <button type="button" disabled={adding} onClick={close} className={SECONDARY_BUTTON}>
                  {VOICE.add.cancel}
                </button>
                {(canAdd || adding) && (
                  <button type="button" disabled={!canAdd} onClick={() => files && void add(files)} className={DIALOG_PRIMARY}>
                    {VOICE.add.add}
                  </button>
                )}
              </>
            )}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** *What was found*: the model file and the speech part, by name, or "Not found". */
function Found(props: { files: VoiceFilesInspection }) {
  const id = useId();
  const rows: [string, string | null][] = [
    [VOICE.detail.model, props.files.backbone],
    [VOICE.detail.speech, props.files.mmproj],
  ];
  return (
    <section aria-labelledby={id} className="flex flex-col gap-1">
      <h3 id={id} className="text-section">
        {VOICE.add.found}
      </h3>
      <dl className="flex flex-col divide-y divide-border rounded-xl border border-border">
        {rows.map(([label, path]) => (
          <div key={label} className="flex items-center justify-between gap-3 px-3 py-1 text-sm">
            <dt className="shrink-0 text-fg-muted">{label}</dt>
            <dd className={path === null ? "text-warning" : "min-w-0 truncate"} title={path === null ? undefined : visiblePath(path)}>
              {path === null ? VOICE.add.notFound : <bdi dir="ltr">{visiblePath(nameOf(path))}</bdi>}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** *Use it*, once the model added is listed: it is the one Voice speaks with, and the dialog and
 *  Get models close. */
function UseIt(props: { model: VoiceModel }) {
  const listed = useVoice((s) => s.models?.installed.some((m) => m.id === props.model.id) ?? false);
  if (!listed) return null;
  return (
    <button
      type="button"
      onClick={() => {
        useVoice.getState().showAddFiles(false);
        pickModelAndFocus(props.model.id);
      }}
      className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
    >
      {VOICE.add.useIt}
      <ArrowRight size={14} aria-hidden />
    </button>
  );
}
