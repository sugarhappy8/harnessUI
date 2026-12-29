import { useCallback, useEffect, useRef, useState } from "react";
import { AlertDialog } from "radix-ui";
import { Download, ExternalLink, Trash2, X } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { confirmBox } from "../lib/confirm";
import * as ipc from "../lib/ipc";
import type { ErrorInfo, PackInfo, PackProgress } from "../lib/types";
import { formatBytes } from "../lib/format";
import { PACK_OLDER, PACKS } from "../lib/words";
import { toErrorInfo } from "../store/app";
import { ErrorBanner } from "./ErrorBanner";
import { DoneMark, useJustHappened } from "./light/Marks";
import { Progress } from "./light/Progress";
import { SettingsCard } from "./settings/SettingsPage";
import { CARD_BUTTON, GHOST_BUTTON, LINK_BUTTON } from "./studio/styles";

/** A pack that is here: its tick is drawn when that happens on screen. */
function Installed(props: { done: boolean }) {
  const draw = useJustHappened(props.done);
  return props.done && <DoneMark size={15} draw={draw} />;
}

/**
 * CUDA and ROCm as optional, verified downloads (decisions D1, D2, D4). Each file is
 * pinned by SHA-256 in the app and checked before the backend is used.
 */
export function BackendDownloads(props: { onChanged: () => void }) {
  const [packs, setPacks] = useState<PackInfo[]>([]);
  const [progress, setProgress] = useState<Record<string, PackProgress>>({});
  const [confirm, setConfirm] = useState<PackInfo | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const { onChanged } = props;
  // Of two reads of the list that cross, only the newest one's answer is kept.
  const reads = useRef(0);

  const load = useCallback(() => {
    const mine = ++reads.current;
    return ipc
      .listPacks()
      .then((list) => {
        if (mine === reads.current) setPacks(list);
      })
      .catch((err) => setError(toErrorInfo(err)));
  }, []);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    void load();
    void ipc
      .onPackProgress((p) => {
        setProgress((old) => ({ ...old, [p.id]: p }));
        if (p.finished) {
          if (p.error) setError(p.error);
          if (alive) void load();
          onChanged();
        }
      })
      .then((u) => {
        if (alive) unlisten = u;
        else u();
      });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, [onChanged, load]);

  async function start(p: PackInfo) {
    setConfirm(null);
    // Before the command is sent: a download that ends at once says so (`finished`) before the
    // command's own answer is handled, and nothing may take that back.
    setProgress((old) => ({ ...old, [p.id]: { id: p.id, done: p.bytesDone, total: p.downloadBytes, unpacking: false, finished: false, error: null } }));
    try {
      await ipc.downloadPack(p.id, true);
      await load();
    } catch (err) {
      setProgress((old) => {
        const rest = { ...old };
        delete rest[p.id];
        return rest;
      });
      setError(toErrorInfo(err));
    }
  }

  async function remove(p: PackInfo) {
    if (!(await confirmBox(`Remove the ${p.title} backend? You can download it again later.`))) return;
    try {
      await ipc.removePack(p.id);
      await load();
      onChanged();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function removeOlder(p: PackInfo) {
    try {
      await ipc.removePack(p.id, true);
      await load();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  if (packs.length === 0) return null;
  return (
    <SettingsCard
      title="Backend downloads"
      description="Optional GPU backends, downloaded from llama.cpp's GitHub releases and checked against checksums built into the app before they are used."
    >
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <ul className="space-y-2">
        {packs.map((p) => {
          const pr = progress[p.id];
          const running = p.state === "downloading" || (pr && !pr.finished);
          return (
            <li key={p.id} className="slab rounded-xl px-4 py-3 text-sm">
              <div className="flex items-center gap-3">
                <div className="min-w-0 flex-1">
                  <p className="flex items-center gap-1.5 font-medium">
                    {p.title}
                    <Installed done={p.state === "installed"} />
                  </p>
                  <p className="text-xs text-fg-muted">
                    {p.requirements} · {formatBytes(p.downloadBytes)}
                  </p>
                  {p.reason && <p className="text-xs text-fg-muted">{p.reason}</p>}
                  {p.id === "rocm" && <p className="text-meta">{PACKS.rocmVsVulkan}</p>}
                  {p.olderBytes > 0 && (
                    <p className="text-xs text-fg-muted">
                      {p.state === "installed" ? PACK_OLDER.leftover(formatBytes(p.olderBytes)) : PACK_OLDER.stale}{" "}
                      <button
                        type="button"
                        aria-label={PACK_OLDER.removeLabel(p.title)}
                        onClick={() => void removeOlder(p)}
                        className="underline hover:text-fg"
                      >
                        {PACK_OLDER.remove}
                      </button>
                    </p>
                  )}
                </div>
                {p.state === "installed" ? (
                  <button
                    type="button"
                    aria-label={`Remove ${p.title}`}
                    onClick={() => void remove(p)}
                    className={`${GHOST_BUTTON} shrink-0 hover:text-danger`}
                  >
                    <Trash2 size={13} aria-hidden /> Remove
                  </button>
                ) : running ? (
                  <button
                    type="button"
                    onClick={() => void ipc.cancelPackDownload(p.id).catch((err) => setError(toErrorInfo(err)))}
                    className={`${GHOST_BUTTON} shrink-0 hover:text-danger`}
                  >
                    <X size={13} aria-hidden /> Cancel
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={!p.available}
                    onClick={() => setConfirm(p)}
                    className={`${CARD_BUTTON} font-medium inline-flex shrink-0 items-center gap-1.5`}
                  >
                    <Download size={14} aria-hidden /> {p.state === "partial" ? "Resume" : "Download"}
                  </button>
                )}
              </div>
              {running && (
                <div className="mt-2">
                  {/* How far the unpacking is, nobody can say. */}
                  <Progress value={pr?.unpacking ? null : pr && pr.total > 0 ? pr.done / pr.total : 0} label={p.title} />
                  <p className="mt-1.5 text-xs text-fg-muted tabular-nums">
                    {pr?.unpacking ? "Verifying and unpacking…" : `${formatBytes(pr?.done ?? 0)} of ${formatBytes(p.downloadBytes)}`}
                  </p>
                </div>
              )}
            </li>
          );
        })}
      </ul>
      <AlertDialog.Root open={confirm !== null} onOpenChange={(o) => !o && setConfirm(null)}>
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="dialog-overlay fixed inset-0" />
          <AlertDialog.Content className="fixed top-1/2 left-1/2 w-[30rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-pop">
            <AlertDialog.Title className="text-title">Download {confirm?.title}?</AlertDialog.Title>
            <AlertDialog.Description className="mt-2 text-sm text-fg-muted">
              {formatBytes(confirm?.downloadBytes)} from GitHub. This backend includes software under:{" "}
              <span className="text-fg">{confirm?.licenseName}</span>. Downloading means you accept these terms.
            </AlertDialog.Description>
            {confirm && (
              <button
                type="button"
                className={`${LINK_BUTTON} mt-1 -ml-2`}
                onClick={() => void openUrl(confirm.licenseUrl)}
              >
                Read the license <ExternalLink size={11} aria-hidden />
              </button>
            )}
            <div className="mt-4 flex justify-end gap-2 text-sm">
              <AlertDialog.Cancel className={`${CARD_BUTTON} py-1.5`}>Cancel</AlertDialog.Cancel>
              <AlertDialog.Action
                className="rounded-lg btn-primary px-3 py-1.5 font-medium"
                onClick={() => confirm && void start(confirm)}
              >
                Accept and download
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </SettingsCard>
  );
}
