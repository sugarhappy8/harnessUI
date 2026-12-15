import { useState } from "react";
import { Dialog } from "radix-ui";
import { X } from "lucide-react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { exportWords } from "../lib/chatExport";
import * as ipc from "../lib/ipc";
import { printHtml } from "../lib/printPage";
import { isMacNow } from "../lib/shortcut";
import type { ErrorInfo, ExportFormat, ExportOptions } from "../lib/types";
import { EXPORT_WORDS } from "../lib/words";
import { toErrorInfo } from "../store/app";
import { fileName } from "./artifacts/when";
import { ErrorBanner } from "./ErrorBanner";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";

type SingleFormat = "markdown" | "html" | "pdf";

export type ExportChatDialogProps =
  | {
      mode: "single";
      open: boolean;
      onOpenChange: (open: boolean) => void;
      chatId: number;
      chatTitle: string;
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

  async function onExport() {
    setError(null);
    if (props.mode === "all") {
      const picked = await openDialog({ directory: true, multiple: false });
      if (typeof picked !== "string") return;
      const fmt: ExportFormat = format === "html" ? "html" : "markdown";
      props.onStartAll(fmt, options, picked);
      props.onOpenChange(false);
      return;
    }

    const { chatId, chatTitle } = props;
    if (format === "pdf") {
      setBusy(true);
      try {
        const words = exportWords();
        if (isMacNow()) {
          await ipc.openExportInBrowser(chatId, options, words);
          setStatus(EXPORT_WORDS.browserOpened);
          return;
        }
        const html = await ipc.exportChatHtml(chatId, options, words);
        const result = await printHtml(html);
        if (result === "printed") {
          props.onOpenChange(false);
        } else {
          await ipc.openExportInBrowser(chatId, options, words);
          setStatus(EXPORT_WORDS.browserOpened);
        }
      } catch (err) {
        setError(toErrorInfo(err));
      } finally {
        setBusy(false);
      }
      return;
    }

    const ext = format === "html" ? "html" : "md";
    const filterName = format === "html" ? EXPORT_WORDS.webPage : EXPORT_WORDS.markdown;
    const defaultPath = fileName(chatTitle || EXPORT_WORDS.file.untitled, ext);
    const chosen = await saveDialog({
      defaultPath,
      filters: [{ name: filterName, extensions: [ext] }],
    });
    if (typeof chosen !== "string") return;

    setBusy(true);
    try {
      const saved = await ipc.exportChat(chatId, format, options, exportWords(), chosen);
      setStatus(EXPORT_WORDS.saved(saved));
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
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
        <Dialog.Content className="enter fixed top-1/2 left-1/2 z-50 w-[30rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-pop">
          <div className="mb-4 flex items-center justify-between gap-2">
            <Dialog.Title className="text-base font-semibold">{title}</Dialog.Title>
            <Dialog.Close
              aria-label={EXPORT_WORDS.close}
              className={`rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>

          <div className="space-y-4">
            <fieldset disabled={busy || status !== null} className="space-y-2">
              <legend className="mb-1.5 text-sm font-medium">{EXPORT_WORDS.format}</legend>
              {formats.map((f) => (
                <label
                  key={f.value}
                  className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border px-3 py-2 text-sm hover:bg-bg-subtle"
                >
                  <input
                    type="radio"
                    name="export-format"
                    value={f.value}
                    checked={format === f.value}
                    onChange={() => setFormat(f.value)}
                    className="mt-0.5 accent-[var(--accent)]"
                  />
                  <span className="min-w-0 flex-1">
                    <span className="block font-medium">{f.label}</span>
                    <span className="block text-xs text-fg-muted">{f.hint}</span>
                  </span>
                </label>
              ))}
            </fieldset>

            <div className="space-y-2">
              <label className="flex cursor-pointer items-start gap-2.5 text-sm">
                <input
                  type="checkbox"
                  checked={attachments}
                  disabled={busy || status !== null}
                  onChange={(e) => setAttachments(e.target.checked)}
                  className="mt-0.5 accent-[var(--accent)]"
                />
                <span>{EXPORT_WORDS.attachments}</span>
              </label>
              <label className="flex cursor-pointer items-start gap-2.5 text-sm">
                <input
                  type="checkbox"
                  checked={reasoning}
                  disabled={busy || status !== null}
                  onChange={(e) => setReasoning(e.target.checked)}
                  className="mt-0.5 accent-[var(--accent)]"
                />
                <span>{EXPORT_WORDS.reasoning}</span>
              </label>
              <label className="flex cursor-pointer items-start gap-2.5 text-sm">
                <input
                  type="checkbox"
                  checked={tools}
                  disabled={busy || status !== null}
                  onChange={(e) => setTools(e.target.checked)}
                  className="mt-0.5 accent-[var(--accent)]"
                />
                <span>
                  <span className="block">{EXPORT_WORDS.tools}</span>
                  <span className="block text-xs text-fg-muted">{EXPORT_WORDS.toolsHint}</span>
                </span>
              </label>
            </div>

            {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

            {status && (
              <p role="status" className="rounded-lg border border-border bg-bg-subtle px-3 py-2 text-sm break-words">
                {status}
              </p>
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
