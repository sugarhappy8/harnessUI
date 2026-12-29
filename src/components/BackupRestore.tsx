import { useEffect, useState } from "react";
import { Dialog } from "radix-ui";
import * as ipc from "../lib/ipc";
import { formatBytes } from "../lib/format";
import { EXPORT_WORDS } from "../lib/words";
import type { BackupInfo, BackupOverview, BackupResult, ErrorInfo } from "../lib/types";
import { toErrorInfo } from "../store/app";
import { ErrorBanner } from "./ErrorBanner";
import { DoneMark } from "./light/Marks";
import { Progress } from "./light/Progress";
import { SwitchField } from "./ui/SwitchField";
import { SECONDARY_BUTTON } from "./studio/styles";

// [0.5.0 C2.6] Back up my data… and Restore from a backup… inside Settings -> General ->
// "Your chats and data". Dialogs open native file pickers in Rust; restore receives only
// an opaque inspect token and keeps the dialog locked while staging runs.

/** The local day, as in the backup's file name. */
function formatBackupDate(iso: string): string {
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return iso;
  return parsed.toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
}

function backupErrorText(err: ErrorInfo): string {
  switch (err.code) {
    case "backup_broken":
      return EXPORT_WORDS.restoreBroken;
    case "backup_too_new":
      return EXPORT_WORDS.restoreTooNew;
    case "backup_busy":
      return EXPORT_WORDS.backupBusy;
    case "backup_token":
      return EXPORT_WORDS.chooseAgain;
    case "restore_busy":
      return EXPORT_WORDS.restoreBusy;
    case "voice_folder_missing":
      return EXPORT_WORDS.voiceFolderMissing;
    default:
      return err.message;
  }
}

type RestoreView =
  | { kind: "closed" }
  | { kind: "broken" }
  | { kind: "tooNew"; info: BackupInfo }
  | { kind: "ready"; token: string; info: BackupInfo };

export function BackupRestore() {
  // ---- Backup dialog state ----
  const [backupOpen, setBackupOpen] = useState(false);
  const [includeGallery, setIncludeGallery] = useState(false);
  const [overview, setOverview] = useState<BackupOverview | null>(null);
  const [backingUp, setBackingUp] = useState(false);
  const [backupPct, setBackupPct] = useState(0);
  const [backupResult, setBackupResult] = useState<BackupResult | null>(null);
  const [backupError, setBackupError] = useState<ErrorInfo | null>(null);

  // ---- Restore dialog state ----
  const [restoreView, setRestoreView] = useState<RestoreView>({ kind: "closed" });
  const [inspecting, setInspecting] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [restorePct, setRestorePct] = useState(0);
  const [restoreError, setRestoreError] = useState<ErrorInfo | null>(null);

  // Reset gallery checkbox to OFF every time the backup dialog opens, and probe gallery size.
  const [prevBackupOpen, setPrevBackupOpen] = useState(false);
  if (backupOpen !== prevBackupOpen) {
    setPrevBackupOpen(backupOpen);
    if (backupOpen) {
      setIncludeGallery(false);
      setBackupResult(null);
      setBackupError(null);
      setBackupPct(0);
    }
  }

  useEffect(() => {
    if (!backupOpen) return;
    let alive = true;
    ipc
      .backupOverview()
      .then((ov) => {
        if (alive) setOverview(ov);
      })
      .catch(() => {
        if (alive) setOverview(null);
      });
    return () => {
      alive = false;
    };
  }, [backupOpen]);

  async function runBackup() {
    setBackingUp(true);
    setBackupError(null);
    setBackupResult(null);
    setBackupPct(0);
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await ipc.onBackupProgress((p) => {
        const pct = p.total > 0 ? Math.min(100, Math.round((p.done / p.total) * 100)) : 100;
        setBackupPct(pct);
      });
      const res = await ipc.backupCreate(includeGallery);
      if (res) setBackupResult(res);
    } catch (err) {
      const info = toErrorInfo(err);
      setBackupError({ ...info, message: backupErrorText(info) });
    } finally {
      unlisten?.();
      setBackingUp(false);
    }
  }

  async function startInspect() {
    setInspecting(true);
    setRestoreError(null);
    try {
      const res = await ipc.backupInspect();
      if (!res) return;
      if (res.info.tooNew) {
        setRestoreView({ kind: "tooNew", info: res.info });
      } else {
        setRestoreView({ kind: "ready", token: res.token, info: res.info });
      }
    } catch (err) {
      const info = toErrorInfo(err);
      if (info.code === "backup_broken") {
        setRestoreView({ kind: "broken" });
      } else if (info.code === "backup_too_new") {
        setRestoreView({
          kind: "tooNew",
          info: {
            createdAt: "",
            appVersion: "",
            chats: 0,
            voices: 0,
            bytes: 0,
            includesGallery: false,
            tooNew: true,
          },
        });
      } else {
        setRestoreError({ ...info, message: backupErrorText(info) });
      }
    } finally {
      setInspecting(false);
    }
  }

  async function confirmRestore() {
    if (restoreView.kind !== "ready") return;
    setRestoring(true);
    setRestoreError(null);
    setRestorePct(0);
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await ipc.onRestoreProgress((p) => {
        const pct = p.total > 0 ? Math.min(100, Math.round((p.done / p.total) * 100)) : 100;
        setRestorePct(pct);
      });
      await ipc.backupRestore(restoreView.token);
    } catch (err) {
      const info = toErrorInfo(err);
      setRestoreError({ ...info, message: backupErrorText(info) });
      setRestoring(false);
    } finally {
      unlisten?.();
    }
  }

  const showGalleryOption = overview === null || overview.galleryFiles > 0 || overview.galleryBytes === null;

  return (
    <div className="space-y-2 pt-1" data-backup-restore>
      <div className="flex flex-wrap items-center gap-3">
        <button
          type="button"
          onClick={() => setBackupOpen(true)}
          className={SECONDARY_BUTTON}
        >
          {EXPORT_WORDS.backup}
        </button>
        <span className="min-w-0 text-xs text-fg-muted">{EXPORT_WORDS.backupHint}</span>
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <button
          type="button"
          disabled={inspecting || restoring}
          onClick={() => void startInspect()}
          className={SECONDARY_BUTTON}
        >
          {EXPORT_WORDS.restore}
        </button>
      </div>
      {restoreError && restoreView.kind === "closed" && (
        <ErrorBanner error={restoreError} onDismiss={() => setRestoreError(null)} />
      )}

      {/* Back up dialog */}
      <Dialog.Root
        open={backupOpen}
        onOpenChange={(open) => {
          if (!backingUp) setBackupOpen(open);
        }}
      >
        <Dialog.Portal>
          <Dialog.Overlay className="dialog-overlay fixed inset-0" />
          <Dialog.Content
            className="fixed top-1/2 left-1/2 flex max-h-[calc(100vh-2rem)] w-[30rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface p-5 text-sm shadow-pop"
            onEscapeKeyDown={(e) => {
              if (backingUp) e.preventDefault();
            }}
            onPointerDownOutside={(e) => {
              if (backingUp) e.preventDefault();
            }}
          >
            <Dialog.Title className="shrink-0 text-title">
              {EXPORT_WORDS.backupTitle}
            </Dialog.Title>
            <div className="mt-3 min-h-0 flex-1 space-y-3 overflow-y-auto text-sm">
              <p>{EXPORT_WORDS.backupHint}</p>
              <p className="text-xs text-fg-muted">{EXPORT_WORDS.backupLeavesOut}</p>
              <p className="slab rounded-xl px-3 py-2 text-xs">
                {EXPORT_WORDS.backupNote}
              </p>
              {showGalleryOption && (
                <SwitchField
                  label={EXPORT_WORDS.includeGallery(
                    overview?.galleryBytes != null ? formatBytes(overview.galleryBytes) : null,
                  )}
                  checked={includeGallery}
                  disabled={backingUp}
                  onChange={setIncludeGallery}
                />
              )}
              {backingUp && (
                <div className="space-y-1.5">
                  <p role="status" className="text-xs text-fg-muted tabular-nums">
                    {EXPORT_WORDS.backingUp(backupPct)}
                  </p>
                  <Progress value={backupPct / 100} />
                </div>
              )}
              {backupResult && !backingUp && (
                <div role="status" className="space-y-1 text-xs text-fg-muted break-words">
                  <DoneMark size={16} draw className="text-success" />
                  <p>{EXPORT_WORDS.backedUp(backupResult.path, formatBytes(backupResult.bytes))}</p>
                  {backupResult.missing > 0 && <p>{EXPORT_WORDS.missing(backupResult.missing)}</p>}
                </div>
              )}
              {backupError && (
                <ErrorBanner error={backupError} onDismiss={() => setBackupError(null)} />
              )}
            </div>
            <div className="mt-4 flex shrink-0 flex-col-reverse gap-2 sm:flex-row sm:justify-end">
              <button
                type="button"
                disabled={backingUp}
                onClick={() => setBackupOpen(false)}
                className="raised rounded-lg px-3 py-1.5 disabled:opacity-60"
              >
                {backupResult ? EXPORT_WORDS.close : EXPORT_WORDS.cancel}
              </button>
              <button
                type="button"
                disabled={backingUp}
                onClick={() => void runBackup()}
                className="btn-primary rounded-lg px-3 py-1.5 font-medium"
              >
                {EXPORT_WORDS.save}
              </button>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>

      {/* Restore dialog */}
      <Dialog.Root
        open={restoreView.kind !== "closed"}
        onOpenChange={(open) => {
          if (!open && !restoring) {
            setRestoreView({ kind: "closed" });
            setRestoreError(null);
          }
        }}
      >
        <Dialog.Portal>
          <Dialog.Overlay className="dialog-overlay fixed inset-0" />
          <Dialog.Content
            className="fixed top-1/2 left-1/2 flex max-h-[calc(100vh-2rem)] w-[30rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface p-5 text-sm shadow-pop"
            onEscapeKeyDown={(e) => {
              if (restoring) e.preventDefault();
            }}
            onPointerDownOutside={(e) => {
              if (restoring) e.preventDefault();
            }}
          >
            <Dialog.Title className="shrink-0 text-title">
              {EXPORT_WORDS.restoreTitle}
            </Dialog.Title>
            <div className="mt-3 min-h-0 flex-1 space-y-3 overflow-y-auto text-sm">
              {restoreView.kind === "broken" && <p>{EXPORT_WORDS.restoreBroken}</p>}
              {restoreView.kind === "tooNew" && <p>{EXPORT_WORDS.restoreTooNew}</p>}
              {restoreView.kind === "ready" && (
                <>
                  <p className="font-medium">
                    {EXPORT_WORDS.restoreSummary(
                      formatBackupDate(restoreView.info.createdAt),
                      restoreView.info.appVersion,
                      restoreView.info.chats,
                      restoreView.info.voices,
                    )}
                  </p>
                  {restoreView.info.includesGallery && (
                    <p className="text-xs text-fg-muted">{EXPORT_WORDS.withGallery}</p>
                  )}
                  <p>{EXPORT_WORDS.restoreAsk}</p>
                  <p className="slab rounded-xl px-3 py-2 text-xs text-fg-muted">
                    {EXPORT_WORDS.restoreSafety}
                  </p>
                </>
              )}
              {restoring && (
                <div className="space-y-1.5">
                  <p role="status" className="text-xs text-fg-muted tabular-nums">
                    {EXPORT_WORDS.preparing(restorePct)}
                  </p>
                  <Progress value={restorePct / 100} />
                </div>
              )}
              {restoreError && (
                <ErrorBanner error={restoreError} onDismiss={() => setRestoreError(null)} />
              )}
            </div>
            <div className="mt-4 flex shrink-0 flex-col-reverse gap-2 sm:flex-row sm:justify-end">
              {!restoring && (
                <button
                  type="button"
                  onClick={() => {
                    setRestoreView({ kind: "closed" });
                    setRestoreError(null);
                  }}
                  className="raised rounded-lg px-3 py-1.5"
                >
                  {restoreView.kind === "ready" ? EXPORT_WORDS.cancel : EXPORT_WORDS.close}
                </button>
              )}
              {restoreView.kind === "ready" && (
                <button
                  type="button"
                  disabled={restoring}
                  onClick={() => void confirmRestore()}
                  className="btn-primary rounded-lg px-3 py-1.5 font-medium"
                >
                  {EXPORT_WORDS.restoreButton}
                </button>
              )}
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </div>
  );
}
