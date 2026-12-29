// [0.6.5 C1.7] Settings → Library page and reusable folder list (also used by ProjectDialog in C3.10).
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { AlertTriangle, FolderOpen, Pause, Play, Plus, RefreshCw, Trash2 } from "lucide-react";
import * as ipc from "../../lib/ipc";
import { formatBytes } from "../../lib/format";
import { listenInEffect } from "../../lib/listen";
import type { ErrorInfo, FolderRow, LibraryFile, LibraryModel, LibraryStatus } from "../../lib/types";
import { LIBRARY_WORDS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";
import { visiblePath } from "../FolderChip";
import { SECONDARY_BUTTON } from "../studio/styles";
import { SettingsCard } from "./SettingsPage";
import { Progress } from "../light/Progress";
import { EmptyPanel } from "../light/Scene";
import { SkeletonLines } from "../light/Skeleton";
import { IconTile } from "../light/IconTile";
import { FOCUS_RING } from "../ui/styles";
import { DANGER_BUTTON, LINE_BUTTON } from "./styles";

const SKIPPED_PAGE_SIZE = 200;

/** How often the page asks how far a library model's download is, and at most how seldom. */
const DOWNLOAD_POLL_MS = 2500;
const DOWNLOAD_POLL_MAX_MS = 20_000;

/** How many of the skipped, or of the failed, files are listed, and whether there are more. */
interface Listed {
  count: number;
  more: boolean;
}
const NOT_LISTED: Listed = { count: 0, more: false };

/** Cuts a long path in the middle while keeping both the start and the folder's own name readable. */
function cutMiddle(text: string, max = 52): string {
  if (text.length <= max) return text;
  const keep = Math.floor((max - 1) / 2);
  return `${text.slice(0, keep)}…${text.slice(text.length - keep)}`;
}

function relativeChecked(ms: number): string {
  const diffSec = Math.max(0, Math.round((Date.now() - ms) / 1000));
  if (diffSec < 60) return "just now";
  const mins = Math.round(diffSec / 60);
  if (mins < 60) return mins === 1 ? "1 minute ago" : `${mins} minutes ago`;
  const hrs = Math.round(mins / 60);
  if (hrs < 24) return hrs === 1 ? "1 hour ago" : `${hrs} hours ago`;
  const days = Math.round(hrs / 24);
  return days === 1 ? "1 day ago" : `${days} days ago`;
}

function skipReasonText(file: LibraryFile): string {
  if (file.state === "failed" && !file.reason) return LIBRARY_WORDS.reason.failed;
  const key = file.reason as keyof typeof LIBRARY_WORDS.reason | null;
  if (key && key in LIBRARY_WORDS.reason) return LIBRARY_WORDS.reason[key];
  return LIBRARY_WORDS.reason.unreadable;
}

/**
 * Reusable folder list for a single library (`libraryId`): **Add a folder…**, folder rows with
 * middle-cut path, ready counts, missing-folder notice, and confirmed **Remove**.
 * Used both on Settings → Library (library 1) and inside `ProjectDialog` (C3.10).
 */
export function LibraryFolderList(props: {
  libraryId: number;
  folders: FolderRow[];
  onChanged: () => void | Promise<void>;
  disabled?: boolean;
  /** Another button beside *Add a folder…*. */
  action?: ReactNode;
}) {
  const { libraryId, folders, onChanged, disabled } = props;
  const [busy, setBusy] = useState(false);
  const [refusedMsg, setRefusedMsg] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState<FolderRow | null>(null);

  async function handleAddFolder() {
    if (busy || disabled) return;
    setBusy(true);
    setRefusedMsg(null);
    try {
      const res = await ipc.libraryAddFolder(libraryId);
      if (res?.refused) {
        setRefusedMsg(LIBRARY_WORDS.refused[res.refused]);
      } else if (res?.added) {
        await onChanged();
      }
    } catch (err) {
      const info = toErrorInfo(err);
      setRefusedMsg(info.message);
    } finally {
      setBusy(false);
    }
  }

  async function handleRemoveFolder(folder: FolderRow) {
    if (busy || disabled) return;
    setBusy(true);
    setRefusedMsg(null);
    try {
      await ipc.libraryRemoveFolder(folder.id);
      setConfirmRemove(null);
      await onChanged();
    } catch (err) {
      setRefusedMsg(toErrorInfo(err).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-2.5" data-library-folders={libraryId}>
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={busy || disabled}
          onClick={() => void handleAddFolder()}
          className={LINE_BUTTON}
        >
          <Plus size={14} aria-hidden className="text-accent" />
          {LIBRARY_WORDS.addFolder}
        </button>
        {props.action}
      </div>

      {refusedMsg && (
        <p role="status" className="text-xs text-warning">
          {refusedMsg}
        </p>
      )}

      {folders.length === 0 ? (
        <EmptyPanel scene="library" row className="py-2">{LIBRARY_WORDS.emptyFolders}</EmptyPanel>
      ) : (
        <ul className="slab divide-y divide-border rounded-xl">
          {folders.map((folder) => {
            const shownPath = visiblePath(folder.path);
            const asking = confirmRemove?.id === folder.id;
            return (
              <li key={folder.id} className="p-2.5 text-sm">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="min-w-0 flex-1 space-y-0.5">
                    <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                      <span className="inline-flex items-center gap-1.5 font-medium">
                        <FolderOpen size={14} className="shrink-0 text-fg-muted" aria-hidden />
                        {visiblePath(folder.name)}
                      </span>
                      <span className="text-xs text-fg-muted tabular-nums">
                        {LIBRARY_WORDS.ready(folder.ready)}
                      </span>
                    </div>
                    <p
                      className="truncate font-mono text-xs text-fg-muted"
                      title={shownPath} // title: shows the whole cut-off name
                    >
                      <bdi dir="ltr">{cutMiddle(shownPath)}</bdi>
                    </p>
                    {folder.missing && (
                      <p className="flex items-center gap-1 text-xs text-warning">
                        <AlertTriangle size={12} className="shrink-0" aria-hidden />
                        {LIBRARY_WORDS.folderMissing}
                      </p>
                    )}
                  </div>
                  <button
                    type="button"
                    disabled={busy || disabled}
                    onClick={() => setConfirmRemove(asking ? null : folder)}
                    className={`${SECONDARY_BUTTON} min-h-7 shrink-0 text-xs`}
                  >
                    {LIBRARY_WORDS.remove}
                  </button>
                </div>

                {asking && (
                  <div className="enter-fade mt-2 flex flex-wrap items-center justify-between gap-2 rounded-lg bg-danger/10 p-2 text-xs">
                    <p className="min-w-0 flex-1 text-fg">{LIBRARY_WORDS.removeAsk(visiblePath(folder.name))}</p>
                    <div className="flex shrink-0 gap-1.5">
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => setConfirmRemove(null)}
                        className={`${SECONDARY_BUTTON} min-h-7 text-xs`}
                      >
                        {LIBRARY_WORDS.cancel}
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void handleRemoveFolder(folder)}
                        className={`btn-primary min-h-7 rounded-lg px-2.5 py-1.5 text-xs font-medium ${FOCUS_RING}`}
                      >
                        {LIBRARY_WORDS.remove}
                      </button>
                    </div>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function ModelSection(props: {
  model: LibraryModel;
  reranker: LibraryModel;
  busy: boolean;
  onDownload: (which: "embed" | "rerank") => void;
  onRemove: (which: "embed" | "rerank") => void;
}) {
  const { model, reranker, busy, onDownload, onRemove } = props;
  return (
    <section className="slab space-y-2 rounded-xl p-3 text-sm" aria-label="Library model">
      {model.state === "notOffered" && (
        <p className="text-xs text-fg-muted">{LIBRARY_WORDS.noOffer}</p>
      )}
      {model.state === "offered" && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <p className="text-xs text-fg-muted">{LIBRARY_WORDS.needsModel}</p>
          <button
            type="button"
            disabled={busy}
            onClick={() => onDownload("embed")}
            className={`btn-primary min-h-7 rounded-lg px-2.5 py-1.5 text-xs font-medium ${FOCUS_RING}`}
          >
            {LIBRARY_WORDS.getModel(formatBytes(model.size))}
          </button>
        </div>
      )}
      {model.state === "downloading" && (
        <div className="space-y-2">
          <p className="text-xs text-fg-muted tabular-nums">{LIBRARY_WORDS.gettingModel(model.pct)}</p>
          <Progress value={model.pct / 100} />
        </div>
      )}
      {model.state === "ready" && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <p className="text-xs text-fg">
            <span className="font-medium">{model.dev ? LIBRARY_WORDS.devModel : model.name}</span>
            {model.size > 0 && <span className="ml-1.5 text-fg-muted">({formatBytes(model.size)})</span>}
          </p>
          {!model.dev && (
            <button
              type="button"
              disabled={busy}
              onClick={() => onRemove("embed")}
              className={`${SECONDARY_BUTTON} min-h-7 text-xs`}
            >
              {LIBRARY_WORDS.removeModel}
            </button>
          )}
        </div>
      )}

      {reranker.state === "offered" && (
        <div className="flex flex-wrap items-center justify-between gap-2 groove pt-2">
          <p className="text-xs text-fg-muted">{LIBRARY_WORDS.rerankOffer(formatBytes(reranker.size))}</p>
          <button
            type="button"
            disabled={busy}
            onClick={() => onDownload("rerank")}
            className={`${SECONDARY_BUTTON} min-h-7 text-xs`}
          >
            {LIBRARY_WORDS.getModel(formatBytes(reranker.size))}
          </button>
        </div>
      )}
      {reranker.state === "downloading" && (
        <div className="space-y-2 groove pt-2">
          <p className="text-xs text-fg-muted tabular-nums">{LIBRARY_WORDS.gettingModel(reranker.pct)}</p>
          <Progress value={reranker.pct / 100} />
        </div>
      )}
      {reranker.state === "ready" && (
        <div className="flex flex-wrap items-center justify-between gap-2 groove pt-2">
          <p className="text-xs text-fg-muted">{LIBRARY_WORDS.rerankReady}</p>
          {!reranker.dev && (
            <button
              type="button"
              disabled={busy}
              onClick={() => onRemove("rerank")}
              className={`${SECONDARY_BUTTON} min-h-7 text-xs`}
            >
              {LIBRARY_WORDS.removeModel}
            </button>
          )}
        </div>
      )}
    </section>
  );
}

/** Settings → Library page (0.6.5 C1.7). */
export function LibrarySettings() {
  const [status, setStatus] = useState<LibraryStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // The first read failed: nothing is on its way then, also once its message is dismissed.
  const [unread, setUnread] = useState(false);
  const [skippedOpen, setSkippedOpen] = useState(false);
  const [skippedFiles, setSkippedFiles] = useState<LibraryFile[]>([]);
  const [skippedListed, setSkippedListed] = useState<Listed>(NOT_LISTED);
  const [failedListed, setFailedListed] = useState<Listed>(NOT_LISTED);
  const hasMoreSkipped = skippedListed.more || failedListed.more;
  const [confirmClear, setConfirmClear] = useState(false);

  /** `rescan` false: without having the folders looked through again when the last look is old. */
  const loadStatus = useCallback(async (rescan = true) => {
    try {
      const next = await ipc.libraryStatus(undefined, rescan);
      setStatus(next);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }, []);

  useEffect(() => {
    let alive = true;
    ipc
      .libraryStatus()
      .then((next) => {
        if (alive) setStatus(next);
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setError(toErrorInfo(err));
        setUnread(true);
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    return listenInEffect(() =>
      ipc.onLibraryChanged((ev) => {
        setStatus((prev) =>
          prev
            ? {
                ...prev,
                state: ev.state,
                done: ev.done,
                total: ev.total,
                cannotStart: ev.cannotStart ?? false,
              }
            : prev,
        );
        // The end of a check asks for no other one: files that take long to read and stay
        // unread would be read over and over while the page is open.
        if (ev.state === "idle") {
          void loadStatus(false);
        }
      }),
    );
  }, [loadStatus]);

  // The library says nothing of its models' downloads: how far one is, and its end, are asked for.
  // Less and less often while it does not move (paused, or waiting its turn).
  const downloading = status?.model.state === "downloading" || status?.reranker.state === "downloading";
  useEffect(() => {
    if (!downloading) return;
    // `rescan` false: opening the page has the folders looked through again when the last look is a
    // minute old; asking how far a download is does not.
    let alive = true;
    let timer = 0;
    let wait = DOWNLOAD_POLL_MS;
    let before = "";
    const ask = () => {
      ipc
        .libraryStatus(undefined, false)
        .then((next) => {
          if (!alive) return;
          setStatus(next);
          const far = JSON.stringify([next.model, next.reranker]);
          wait = far === before ? Math.min(wait * 2, DOWNLOAD_POLL_MAX_MS) : DOWNLOAD_POLL_MS;
          before = far;
        })
        .catch(() => undefined)
        .finally(() => {
          if (alive) timer = window.setTimeout(ask, wait);
        });
    };
    timer = window.setTimeout(ask, wait);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [downloading]);

  // Reading stopped for want of the model, and the model is here now: it goes on at once, not at
  // the next check half an hour later. Asked once for each time the model comes.
  const modelState = status?.model.state;
  const readingWaits = status?.state === "needsModel";
  const askedToRead = useRef(false);
  useEffect(() => {
    if (modelState !== "ready") {
      askedToRead.current = false;
      return;
    }
    if (!readingWaits || askedToRead.current) return;
    askedToRead.current = true;
    ipc
      .libraryRescan()
      .then(setStatus)
      .catch((err: unknown) => setError(toErrorInfo(err)));
  }, [modelState, readingWaits]);

  async function handlePauseToggle(paused: boolean) {
    setBusy(true);
    setError(null);
    try {
      const next = await ipc.librarySetPaused(paused);
      setStatus(next);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleRescan() {
    setBusy(true);
    setError(null);
    try {
      const next = await ipc.libraryRescan();
      setStatus(next);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleToggleSkipped() {
    if (!status) return;
    if (skippedOpen) {
      setSkippedOpen(false);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const [skipped, failed] = await Promise.all([
        ipc.libraryFiles("skipped", 0, SKIPPED_PAGE_SIZE, status.libraryId),
        ipc.libraryFiles("failed", 0, SKIPPED_PAGE_SIZE, status.libraryId),
      ]);
      const combined = [...skipped, ...failed];
      setSkippedFiles(combined);
      setSkippedListed({ count: skipped.length, more: skipped.length === SKIPPED_PAGE_SIZE });
      setFailedListed({ count: failed.length, more: failed.length === SKIPPED_PAGE_SIZE });
      setSkippedOpen(true);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleMoreSkipped() {
    if (!status || busy) return;
    setBusy(true);
    try {
      // The skipped files first, then the failed ones.
      const [filter, listed, setListed] = skippedListed.more
        ? (["skipped", skippedListed, setSkippedListed] as const)
        : (["failed", failedListed, setFailedListed] as const);
      const page = await ipc.libraryFiles(filter, listed.count, SKIPPED_PAGE_SIZE, status.libraryId);
      setSkippedFiles((prev) => [...prev, ...page]);
      setListed({ count: listed.count + page.length, more: page.length === SKIPPED_PAGE_SIZE });
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleClear() {
    if (!status) return;
    setBusy(true);
    setError(null);
    try {
      await ipc.libraryDeleteIndex();
      await loadStatus();
      setConfirmClear(false);
      setSkippedOpen(false);
      setSkippedFiles([]);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleModelDownload(which: "embed" | "rerank") {
    setBusy(true);
    setError(null);
    try {
      await ipc.libraryModelDownload(which);
      await loadStatus();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleModelRemove(which: "embed" | "rerank") {
    setBusy(true);
    setError(null);
    try {
      await ipc.libraryModelRemove(which);
      await loadStatus();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  const totalReady = status ? status.folders.reduce((acc, f) => acc + f.ready, 0) : 0;
  const totalSkipped = status ? status.folders.reduce((acc, f) => acc + f.skipped + f.failed, 0) : 0;

  return (
    <div className="space-y-4 text-sm" data-library-settings>
      <div className="groove space-y-1 pt-5">
        <h3 className="text-section">{LIBRARY_WORDS.navName}</h3>
        <p className="text-xs text-fg-muted">{LIBRARY_WORDS.intro}</p>
        <p className="text-xs text-fg-muted">{LIBRARY_WORDS.privacy}</p>
        <p className="text-xs text-fg-muted">{LIBRARY_WORDS.kinds}</p>
      </div>

      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

      {!status && !unread && <SkeletonLines lines={5} />}
      {status && (
        <>
          <SettingsCard title="Library model">
            <ModelSection
              model={status.model}
              reranker={status.reranker}
              busy={busy}
              onDownload={(w) => void handleModelDownload(w)}
              onRemove={(w) => void handleModelRemove(w)}
            />
          </SettingsCard>

          <SettingsCard title="Watched folders">
            <LibraryFolderList
              libraryId={status.libraryId}
              folders={status.folders}
              onChanged={() => loadStatus()}
              disabled={busy}
              action={
                <button type="button" disabled={busy} onClick={() => void handleRescan()} className={LINE_BUTTON}>
                  <RefreshCw size={14} aria-hidden />
                  {LIBRARY_WORDS.rescan}
                </button>
              }
            />

            {/* Reading / paused progress */}
            {(status.state === "reading" || status.state === "waitingForReply" || status.state === "paused") && (
              <div className="slab flex flex-wrap items-center justify-between gap-2 rounded-xl px-3 py-2.5 text-xs">
                <span className="tabular-nums">
                  {status.state === "reading"
                    ? LIBRARY_WORDS.reading(status.done, status.total)
                    : status.state === "waitingForReply"
                      ? LIBRARY_WORDS.waitingForReply
                      : LIBRARY_WORDS.paused}
                </span>
                {status.state === "paused" ? (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handlePauseToggle(false)}
                    className={`${SECONDARY_BUTTON} inline-flex min-h-7 items-center gap-1 text-xs`}
                  >
                    <Play size={12} aria-hidden />
                    {LIBRARY_WORDS.resume}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handlePauseToggle(true)}
                    className={`${SECONDARY_BUTTON} inline-flex min-h-7 items-center gap-1 text-xs`}
                  >
                    <Pause size={12} aria-hidden />
                    {LIBRARY_WORDS.pause}
                  </button>
                )}
                {status.total > 0 && (
                  <Progress value={status.done / status.total} state={status.state === "reading" ? "going" : "paused"} />
                )}
              </div>
            )}

            {status.state === "needsModel" && status.cannotStart && (
              <p role="status" className="flex items-start gap-1 text-xs text-warning">
                <AlertTriangle size={12} className="mt-0.5 shrink-0" aria-hidden />
                {LIBRARY_WORDS.cannotStart(Math.max(0, status.total - status.done))}
              </p>
            )}

            {/* Skipped & failed files */}
            {totalSkipped > 0 && (
              <div className="space-y-2 text-xs">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-fg-muted tabular-nums">{LIBRARY_WORDS.skipped(totalSkipped)}</span>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleToggleSkipped()}
                    className="min-h-7 rounded px-1.5 text-accent hover:underline"
                  >
                    {skippedOpen ? LIBRARY_WORDS.hideSkipped : LIBRARY_WORDS.showWhich}
                  </button>
                </div>
                {skippedOpen && (
                  <div className="enter-fade slab max-h-56 overflow-y-auto rounded-lg p-2">
                    <ul className="divide-y divide-border">
                      {skippedFiles.map((f) => (
                        <li key={f.docId} className="py-1.5">
                          <p className="font-mono text-xs break-all">
                            {visiblePath(f.folderName)}/{visiblePath(f.relPath)}
                          </p>
                          <p className="text-xs text-fg-muted">{skipReasonText(f)}</p>
                        </li>
                      ))}
                    </ul>
                    {hasMoreSkipped && (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void handleMoreSkipped()}
                        className={`${SECONDARY_BUTTON} mt-2 min-h-7 text-xs`}
                      >
                        Show more
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}

            <p className="text-xs text-fg-muted tabular-nums">
              {status.lastCheckedAt !== null
                ? LIBRARY_WORDS.upToDate(totalReady, relativeChecked(status.lastCheckedAt))
                : LIBRARY_WORDS.ready(totalReady)}
            </p>
          </SettingsCard>

          {/* Index location + Delete the index */}
          <SettingsCard title="Search index">
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <p className="min-w-0 flex-1 text-fg-muted">{LIBRARY_WORDS.where}</p>
              <button
                type="button"
                disabled={busy}
                onClick={() => setConfirmClear((v) => !v)}
                className={`${SECONDARY_BUTTON} inline-flex min-h-7 shrink-0 items-center gap-1.5 text-xs`}
              >
                <Trash2 size={12} aria-hidden />
                {LIBRARY_WORDS.deleteIndex}
              </button>
            </div>
            {confirmClear && (
              <div className="slab enter flex flex-wrap items-center justify-between gap-3 rounded-xl p-3 text-xs">
                <IconTile icon={Trash2} tone="danger" size="sm" />
                <p className="min-w-48 flex-1 text-fg">{LIBRARY_WORDS.deleteIndexAsk}</p>
                <div className="flex shrink-0 gap-1.5">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => setConfirmClear(false)}
                    className={`${SECONDARY_BUTTON} min-h-7 text-xs`}
                  >
                    {LIBRARY_WORDS.cancel}
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleClear()}
                    className={`${DANGER_BUTTON} text-xs`}
                  >
                    {LIBRARY_WORDS.deleteIndex}
                  </button>
                </div>
              </div>
            )}
          </SettingsCard>
        </>
      )}
    </div>
  );
}
