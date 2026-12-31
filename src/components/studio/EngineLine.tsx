import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { ErrorInfo } from "../../lib/types";
import { formatBytes } from "../../lib/format";
import { engineDownloadWords, engineSizeWords, ENGINE_LINE } from "../../lib/words";
import { listenInEffect } from "../../lib/listen";
import { toErrorInfo } from "../../store/app";
import { useStudio } from "../../store/studio";
import { ErrorBanner } from "../ErrorBanner";
import * as api from "./api";
import { FOCUS_RING } from "../ui/styles";
import { ConfirmDialog } from "./ConfirmDialog";
import type { EngineProgress, EngineStatus } from "./types";

// [0.1.0 Studio, Task B10] The Studio engine's line, in Settings → Studio and in Get models'
// header (Task B13; since Task U5 a quiet line beside this computer's chips): built in on a Mac; on Windows the pack that comes with the first
// local model, the pack missing or partly there (*Download the Studio engine (30 MB, MIT)* once
// a local model is installed: antivirus quarantine, *Remove*, or a failed engine download while
// the model finished), its download as `studio-engine-progress` says it goes, with *Cancel*
// until it unpacks ([1.1.0 V8]; what is downloaded stays, and no error), or installed with
// *Remove* (which asks first). Cancel and Download stand in one place, so they are two buttons
// (keys) and neither takes the second click of a double-click. While one waits it is off by
// `aria-disabled`, which keeps the keyboard on it; when it goes, the keyboard goes to the line
// itself, so a second Enter presses nothing and Tab goes on from there. Every download goes
// through the store's `downloadEngine`. The
// engine is read again after a removal (no `finished` event follows one), when a download
// finishes, and when one could not start.

const LINK = "underline hover:text-fg disabled:opacity-60";

/** Whether the pack is being unpacked: as the last event says, else the whole of it is on disk
 *  (the state does not say it, and a line first drawn after that event has no other to go by). */
function isUnpacking(engine: EngineStatus, progress: EngineProgress | null): boolean {
  if (progress) return progress.unpacking;
  return engine.downloadBytes > 0 && (engine.bytesDone ?? 0) >= engine.downloadBytes;
}

/** What the line says while the pack downloads: how far `progress` got, else what the engine's
 *  state says is on disk. */
function downloadingWords(engine: EngineStatus, progress: EngineProgress | null): string {
  if (isUnpacking(engine, progress)) return ENGINE_LINE.unpacking;
  const done = progress ? progress.done : (engine.bytesDone ?? 0);
  const total = progress ? progress.total : engine.downloadBytes;
  return done > 0 && total > 0
    ? ENGINE_LINE.downloading(formatBytes(done), formatBytes(total))
    : ENGINE_LINE.downloading(null, null);
}

/** The Studio engine on this computer. `hasModel`: a local model is installed (a missing pack
 *  is then offered for download, as is a part-downloaded or cancelled one; else it comes with
 *  the first model). `removable`: an
 *  installed pack offers *Remove*. `compact`: the quiet line of Get models' header, muted, its
 *  download a small pill. */
export function EngineLine(props: { engine: EngineStatus; hasModel: boolean; removable: boolean; compact?: boolean }) {
  const { engine, hasModel, removable, compact = false } = props;
  const link = `${LINK} text-sm ${FOCUS_RING}`;
  const [progress, setProgress] = useState<EngineProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // [1.1.0 V8] A removal reads as downloading too, and is not to be cancelled.
  const [removing, setRemoving] = useState(false);
  // Asked to stop: the button is off until the download ends.
  const [stopping, setStopping] = useState(false);
  // This line stopped one: it is offered again, also before any model is installed.
  const [stopped, setStopped] = useState(false);
  const lineRef = useRef<HTMLDivElement>(null);
  // The last of the line's controls that had the keyboard, until something else takes it.
  const focused = useRef<HTMLElement | null>(null);

  // A control that had the keyboard and is gone leaves it on the page: the line takes it.
  useLayoutEffect(() => {
    const was = focused.current;
    if (was === null || was.isConnected) return;
    focused.current = null;
    const at = document.activeElement;
    if (at === null || at === document.body) lineRef.current?.focus({ preventScroll: true });
  });

  // How the pack's download goes, whoever started it (this line, or the first local model).
  useEffect(
    () =>
      listenInEffect(() =>
        api.onEngineProgress((p) => {
          if (!p.finished) {
            setProgress(p);
            return;
          }
          setProgress(null);
          setStopping(false);
          if (p.error) setError(p.error);
          void useStudio.getState().refreshEngine();
        }),
      ),
    [],
  );

  async function download() {
    setBusy(true);
    setError(null);
    setStopping(false);
    setStopped(false);
    try {
      await useStudio.getState().downloadEngine();
    } catch (e) {
      setError(toErrorInfo(e));
      // It never started, so no `finished` event comes.
      await useStudio.getState().refreshEngine();
    } finally {
      setBusy(false);
    }
  }

  async function cancel() {
    setStopping(true);
    setStopped(true);
    setError(null);
    try {
      await api.studioEngineCancel();
    } catch (e) {
      setStopping(false);
      setStopped(false);
      setError(toErrorInfo(e));
    }
    // It may have ended already, and then no `finished` event is coming.
    await useStudio.getState().refreshEngine();
    if (useStudio.getState().local?.engine.state !== "downloading") setStopping(false);
  }

  async function remove() {
    setBusy(true);
    setRemoving(true);
    setError(null);
    try {
      await api.studioEngineRemove();
    } catch (e) {
      setError(toErrorInfo(e));
    } finally {
      // No `finished` event follows a removal, and while one runs the state reads downloading.
      await useStudio.getState().refreshEngine();
      setRemoving(false);
      setBusy(false);
    }
  }

  const missing = engine.state === "notInstalled" || engine.state === "partial";
  const size = engineSizeWords(engine.downloadBytes, engine.licenseName);
  const button = compact
    ? "rounded-full border border-border bg-surface px-2.5 py-0.5 text-sm text-fg hover:bg-bg-muted aria-disabled:opacity-60"
    : "rounded-md border border-border px-3 py-1 text-sm hover:bg-bg-muted aria-disabled:opacity-60";
  let line: ReactNode;
  if (progress !== null || engine.state === "downloading") {
    line = (
      <>
        <span>{downloadingWords(engine, progress)}</span>
        {!isUnpacking(engine, progress) && !removing && (
          <button
            key="cancel"
            type="button"
            aria-label={ENGINE_LINE.cancelDownload}
            aria-disabled={stopping}
            onClick={(e) => {
              if (e.detail <= 1 && !stopping) void cancel();
            }}
            className={`${button} ${FOCUS_RING}`}
          >
            {ENGINE_LINE.cancel}
          </button>
        )}
      </>
    );
  } else if (engine.state === "builtIn") {
    line = <span>{ENGINE_LINE.builtIn}</span>;
  } else if (engine.state === "installed") {
    line = (
      <>
        <span>{ENGINE_LINE.installed(engine.build)}</span>
        {removable && (
          <>
            <span aria-hidden>{ENGINE_LINE.separator}</span>
            <button type="button" className={link} disabled={busy} onClick={() => setAsking(true)}>
              {ENGINE_LINE.remove}
            </button>
          </>
        )}
      </>
    );
  } else if (missing && (hasModel || engine.state === "partial" || stopped)) {
    line = (
      <>
        <span>{engine.state === "partial" ? ENGINE_LINE.partial : ENGINE_LINE.missing}</span>
        <button
          key="download"
          type="button"
          title={engine.licenseName}
          aria-disabled={busy}
          onClick={(e) => {
            if (e.detail <= 1 && !busy) void download();
          }}
          className={`${button} ${FOCUS_RING}`}
        >
          {engineDownloadWords(engine.downloadBytes, engine.licenseName)}
        </button>
      </>
    );
  } else if (missing) {
    line = <span title={engine.licenseName}>{ENGINE_LINE.withFirstModel(size)}</span>;
  } else {
    line = <span>{ENGINE_LINE.unavailable}</span>;
  }

  return (
    <div className="space-y-2">
      <div
        ref={lineRef}
        tabIndex={-1}
        onFocus={(e) => {
          focused.current = e.target === e.currentTarget ? null : e.target;
        }}
        onBlur={(e) => {
          // Only when something else took it: a control that goes may say so with a blur too.
          if (e.relatedTarget !== null) focused.current = null;
        }}
        className={`${compact ? "flex flex-wrap items-center gap-1.5 text-sm text-fg-muted" : "flex flex-wrap items-center gap-2 text-sm"} rounded-md ${FOCUS_RING}`}
      >
        {line}
      </div>
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <ConfirmDialog
        open={asking}
        onOpenChange={setAsking}
        title={ENGINE_LINE.removeTitle}
        body={ENGINE_LINE.removeBody(formatBytes(engine.downloadBytes))}
        cancelLabel={ENGINE_LINE.cancel}
        actionLabel={ENGINE_LINE.remove}
        destructive
        onConfirm={() => void remove()}
      />
    </div>
  );
}
