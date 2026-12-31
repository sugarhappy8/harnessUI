import { useEffect, useRef, useState } from "react";
import { Dialog } from "radix-ui";
import { X } from "lucide-react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { exportWords } from "../lib/chatExport";
import * as ipc from "../lib/ipc";
import { printHtml } from "../lib/printPage";
import { isMacNow } from "../lib/shortcut";
import type { ErrorInfo, ExportFormat, ExportOptions } from "../lib/types";
import { EXPORT_WORDS } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import { fileName } from "./artifacts/when";
import { ErrorBanner } from "./ErrorBanner";
import { DoneMark } from "./light/Marks";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { CheckboxField } from "./ui/CheckboxField";
import { RadioField } from "./ui/RadioField";
import { FOCUS_RING } from "./ui/styles";

type SingleFormat = "markdown" | "html" | "pdf";

export type ExportChatDialogProps =
  | {
      mode: "single";
      open: boolean;
      onOpenChange: (open: boolean) => void;
      chatId: number;
      chatTitle: string;
      /** Where the keyboard goes as it closes: no button opened it that Radix could give it back to. */
      onCloseAutoFocus?: () => void;
    }
  | {
      mode: "all";
      open: boolean;
      onOpenChange: (open: boolean) => void;
      onStartAll: (format: ExportFormat, options: ExportOptions, folder: string) => void;
    };

/**
 * [0.5.0 C2.2] Export one chat (Markdown, Web page, or PDF) or configure Export all chats
 * (Markdown or Web page into a chosen folder).
 */
export function ExportChatDialog(props: ExportChatDialogProps) {
  const [format, setFormat] = useState<SingleFormat>("markdown");
  const [attachments, setAttachments] = useState(true);
  const [reasoning, setReasoning] = useState(false);
  const [tools, setTools] = useState(false);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);

  // Reset transient status/error when reopening the dialog.
  const [wasOpen, setWasOpen] = useState(props.open);
  if (props.open !== wasOpen) {
    setWasOpen(props.open);
    if (props.open) {
      setFormat("markdown");
      setAttachments(true);
      setReasoning(false);
      setTools(false);
      setBusy(false);
      setStatus(null);
      setError(null);
    }
  }

  const options: ExportOptions = { attachments, reasoning, tools };
  const title = props.mode === "single" ? EXPORT_WORDS.title : EXPORT_WORDS.titleAll;

  // Which showing of the dialog this is: an export it started can end after it was closed, or
  // closed and opened again, and must not speak in the new one.
  const showing = useRef(0);
  // Whether this showing's export runs, also while the computer's own save dialog is open: a
  // second press, before the button is drawn off, starts nothing.
  const running = useRef(false);
  useEffect(() => {
    running.current = false;
    return () => {
      showing.current += 1;
    };
  }, [props.open]);

  async function onExport() {
    if (running.current) return;
    running.current = true;
    const mine = showing.current;
    const here = () => showing.current === mine;
    setError(null);
    setBusy(true);
    try {
      const done = await exportNow();
      if (!here()) return;
      if (done === "close") props.onOpenChange(false);
      else if (done !== null) setStatus(done);
    } catch (err) {
      // With the dialog gone, the app's own error line says why nothing was saved.
      if (here()) setError(toErrorInfo(err));
      else useApp.getState().showError(toErrorInfo(err));
    } finally {
      if (here()) {
        running.current = false;
        setBusy(false);
      }
    }
  }

  /** Exports what is chosen. Answers what the dialog says then, "close" when it has nothing left
   *  to say, or null when no place was chosen. */
  async function exportNow(): Promise<string | null> {
    if (props.mode === "all") {
      const picked = await openDialog({ directory: true, multiple: false });
      if (typeof picked !== "string") return null;
      props.onStartAll(format === "html" ? "html" : "markdown", options, picked);
      return "close";
    }

    const { chatId, chatTitle } = props;
    if (format === "pdf") {
      const words = exportWords();
      if (!isMacNow()) {
        const html = await ipc.exportChatHtml(chatId, options, words);
        if ((await printHtml(html)) === "printed") return "close";
      }
      await ipc.openExportInBrowser(chatId, options, words);
      return EXPORT_WORDS.browserOpened;
    }

    const ext = format === "html" ? "html" : "md";
    const filterName = format === "html" ? EXPORT_WORDS.webPage : EXPORT_WORDS.markdown;
    const defaultPath = fileName(chatTitle || EXPORT_WORDS.file.untitled, ext);
    const chosen = await saveDialog({
      defaultPath,
      filters: [{ name: filterName, extensions: [ext] }],
    });
    if (typeof chosen !== "string") return null;
    return EXPORT_WORDS.saved(await ipc.exportChat(chatId, format, options, exportWords(), chosen));
  }

  const formats: { value: SingleFormat; label: string; hint: string }[] = [
    { value: "markdown", label: EXPORT_WORDS.markdown, hint: EXPORT_WORDS.markdownHint },
    { value: "html", label: EXPORT_WORDS.webPage, hint: EXPORT_WORDS.webPageHint },
    ...(props.mode === "single"
      ? [{ value: "pdf" as const, label: EXPORT_WORDS.pdf, hint: EXPORT_WORDS.pdfHint }]
      : []),
  ];

  return (
    <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0 z-40" />
        <Dialog.Content
          onCloseAutoFocus={props.mode === "single" ? props.onCloseAutoFocus : undefined}
          className="enter fixed top-1/2 left-1/2 z-50 w-[30rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-pop"
        >
          <div className="dialog-bar -mx-5 -mt-5 mb-4 flex items-center justify-between gap-2 rounded-t-2xl px-5 py-3">
            <Dialog.Title className="text-title">{title}</Dialog.Title>
            <Dialog.Close
              aria-label={EXPORT_WORDS.close}
              className={`rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>

          <div className="space-y-4">
            <RadioField
              label={EXPORT_WORDS.format}
              card
              disabled={busy || status !== null}
              value={format}
              options={formats.map((f) => ({ value: f.value, label: f.label, description: f.hint }))}
              onChange={setFormat}
            />

            <div className="space-y-2">
              <CheckboxField
                label={EXPORT_WORDS.attachments}
                checked={attachments}
                disabled={busy || status !== null}
                onChange={setAttachments}
              />
              <CheckboxField
                label={EXPORT_WORDS.reasoning}
                checked={reasoning}
                disabled={busy || status !== null}
                onChange={setReasoning}
              />
              <CheckboxField
                alignTop
                label={
                  <span>
                    <span className="block">{EXPORT_WORDS.tools}</span>
                    <span className="block text-xs text-fg-muted">{EXPORT_WORDS.toolsHint}</span>
                  </span>
                }
                checked={tools}
                disabled={busy || status !== null}
                onChange={setTools}
              />
            </div>

            {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

            {status && (
              <div className="niche enter-fade flex items-start gap-2 rounded-lg px-3 py-2 text-sm">
                <DoneMark draw className="mt-0.5" />
                <p role="status" className="min-w-0 break-words">
                  {status}
                </p>
              </div>
            )}

            <div className="flex justify-end gap-2 pt-1">
              {status !== null ? (
                <button type="button" onClick={() => props.onOpenChange(false)} className={PRIMARY_BUTTON}>
                  {EXPORT_WORDS.close}
                </button>
              ) : (
                <>
                  <Dialog.Close className={SECONDARY_BUTTON} disabled={busy}>
                    {EXPORT_WORDS.cancel}
                  </Dialog.Close>
                  <button type="button" disabled={busy} onClick={() => void onExport()} className={PRIMARY_BUTTON}>
                    {props.mode === "single" ? EXPORT_WORDS.export : EXPORT_WORDS.chooseFolder}
                  </button>
                </>
              )}
            </div>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
