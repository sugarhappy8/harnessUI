import { useEffect, useRef, useState, type ReactNode } from "react";
import { Download, ImagePlus } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { DownloadGroup, ErrorInfo, ImageFileOffer, InstalledModel } from "../../lib/types";
import { formatBytes } from "../../lib/format";
import { IMAGE_FILE_WORDS, imageFileProgress } from "../../lib/words";
import { toErrorInfo, useApp } from "../../store/app";
import { isLoadedNow, reloadModel } from "../../store/modelChange";
import { visiblePath } from "../FolderChip";
import { tokenAction } from "./gated";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";

/** Whether the model loads with an image file it can read (the "vision" badge). */
export function seesImages(m: InstalledModel): boolean {
  return !!m.projectorPath && !m.imageFileUnreadable;
}

/** Models whose repository was asked by itself this session (after their image file couldn't
 *  be read), so it happens once. */
const askedOnce = new Set<string>();

/**
 * [0.0.7 P2] An installed model's image file, on its row in Models → Installed: that it
 * couldn't be read (the model then loads without image input), with "Try it again"; and, for
 * a model with a Hugging Face repository and no image file it can read, what its repository
 * offers ("Download the image file"; another one, or the same one again, when it couldn't be
 * read), with the download's progress and what to do after it. Nothing shows for a model that
 * sees images, or one whose repository is known to have none.
 *
 * What the repository offers was saved on the model's row when it was downloaded, so the row
 * asks Hugging Face for nothing (P2 review M2). For a model downloaded before 0.0.7, "Add
 * picture reading" asks when clicked; the row asks by itself only once, for a model whose image
 * file couldn't be read.
 */
export function ImageFileLine(props: { model: InstalledModel; onChanged: () => void }) {
  const { model: m, onChanged } = props;
  const unreadable = !!m.imageFileUnreadable;
  const wanted = !!m.repo && !seesImages(m);
  // What was asked for on this row, over what was saved with the model.
  const [looked, setLooked] = useState<ImageFileOffer | null>(null);
  const offer = looked ?? m.imageFileOffer ?? null;
  const [looking, setLooking] = useState(false);
  const [download, setDownload] = useState<{ id: string; done: number; total: number } | null>(null);
  const [finished, setFinished] = useState(false);
  const [triedAgain, setTriedAgain] = useState(false);
  const [starting, setStarting] = useState(false);
  // What went wrong, whole: a gated repository's next step and its button need more than the message.
  const [error, setError] = useState<ErrorInfo | null>(null);
  const runtime = useApp((s) => s.runtime);

  async function look() {
    setError(null);
    setLooking(true);
    try {
      setLooked(await ipc.imageFileOffer(m.path));
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setLooking(false);
    }
  }

  // After its image file couldn't be read, another one is looked for once by itself, decided
  // when the row first shows; its answer is kept however often the row is drawn again until
  // it comes (offline, nothing is said: the link stays). P2 verification N4.
  const shown = useRef(true);
  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);
  const askOnce = useRef(wanted && unreadable && m.imageFileOffer == null && !askedOnce.has(m.path));
  useEffect(() => {
    if (!askOnce.current) return;
    askOnce.current = false;
    askedOnce.add(m.path);
    ipc
      .imageFileOffer(m.path)
      .then((o) => {
        if (shown.current) setLooked(o);
      })
      .catch(() => undefined);
  }, [m.path]);

  // The download's progress, until it is done or stops.
  const downloadId = download?.id ?? null;
  useEffect(() => {
    if (!downloadId) return;
    let alive = true;
    let stop: (() => void) | null = null;
    const onProgress = (g: DownloadGroup) => {
      if (!alive || g.id !== downloadId) return;
      if (g.status === "done") {
        setDownload(null);
        setFinished(true);
        onChanged();
      } else if (g.status === "error" || g.status === "cancelled") {
        setDownload(null);
        setError(g.error ?? { code: "download", message: "The download stopped. Try again.", nextStep: "", details: "" });
      } else {
        setDownload({ id: g.id, done: g.bytesDone, total: g.bytesTotal });
      }
    };
    void ipc
      .onDownloadProgress(onProgress)
      .then((unlisten) => {
        if (alive) stop = unlisten;
        else unlisten();
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      stop?.();
    };
  }, [downloadId, onChanged]);

  async function start(size: number) {
    setError(null);
    setStarting(true);
    try {
      const id = await ipc.downloadImageFile(m.path);
      setDownload({ id, done: 0, total: size });
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setStarting(false);
    }
  }

  async function tryAgain() {
    setError(null);
    try {
      await ipc.forgetUnreadableImageFile(m.path);
      setTriedAgain(true);
      onChanged();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  const loadedNow = isLoadedNow(runtime, m.path);
  async function reload() {
    try {
      if (!(await reloadModel(useApp.getState().runtime, true))) return;
      // Loaded with what was asked for: the row says how that went, not to reload again.
      setFinished(false);
      setTriedAgain(false);
      onChanged();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }
  const link = `inline-flex h-6 items-center gap-1 rounded-md px-1.5 hover:bg-bg-muted hover:text-fg disabled:opacity-60 ${FOCUS_RING}`;
  const reloadButton = loadedNow && (
    <button type="button" onClick={() => void reload()} className={link}>
      Reload
    </button>
  );

  const lines: ReactNode[] = [];
  if (unreadable && !finished && !triedAgain) {
    lines.push(
      <span key="unreadable" className="text-warning">
        {IMAGE_FILE_WORDS.unreadable}
      </span>,
      <button key="try" type="button" onClick={() => void tryAgain()} className={link}>
        {IMAGE_FILE_WORDS.tryAgain}
      </button>,
    );
  }
  if (finished) {
    lines.push(
      <span key="done" className="flex items-center gap-1.5">
        {loadedNow ? IMAGE_FILE_WORDS.done : IMAGE_FILE_WORDS.doneNextLoad}
        {reloadButton}
      </span>,
    );
  } else if (triedAgain) {
    lines.push(
      <span key="tried" className="flex items-center gap-1.5">
        {IMAGE_FILE_WORDS.triedAgain}
        {reloadButton}
      </span>,
    );
  } else if (download) {
    lines.push(
      <span key="progress" role="status">
        {imageFileProgress(download.done, download.total)}
      </span>,
    );
  } else if (wanted && (offer?.kind === "available" || offer?.kind === "again")) {
    const label =
      offer.kind === "again"
        ? IMAGE_FILE_WORDS.downloadAgain
        : unreadable
          ? IMAGE_FILE_WORDS.downloadAnother
          : IMAGE_FILE_WORDS.download;
    lines.push(
      <Tip key="download" content={visiblePath(offer.file)}>
        <button
          type="button"
          disabled={starting}
          onClick={() => void start(offer.sizeBytes)}
          className={link}
        >
          <Download size={12} aria-hidden /> {label} ({formatBytes(offer.sizeBytes)})
        </button>
      </Tip>,
    );
  } else if (wanted && offer?.kind === "noOther" && unreadable) {
    lines.push(<span key="none">{IMAGE_FILE_WORDS.noOther}</span>);
  } else if (wanted && offer?.kind === "none" && (unreadable || looked !== null)) {
    lines.push(<span key="none">{IMAGE_FILE_WORDS.none}</span>);
  } else if (wanted && offer === null) {
    lines.push(
      looking ? (
        <span key="looking" role="status">
          {IMAGE_FILE_WORDS.looking}
        </span>
      ) : (
        // [0.5.0 B18.2] The button; its tooltip says what it does.
        <Tip key="look" content={IMAGE_FILE_WORDS.lookWhy}>
          <button type="button" onClick={() => void look()} className={link}>
            <ImagePlus size={12} aria-hidden /> {IMAGE_FILE_WORDS.look}
          </button>
        </Tip>
      ),
    );
  }
  if (error) {
    // A gated repository: what to do about it, and the page the token goes on one click away.
    const toSettings = tokenAction(error);
    lines.push(
      <span key="error" className="text-danger" role="alert">
        {toSettings ? `${error.message} ${error.nextStep}` : error.message}
      </span>,
    );
    if (toSettings) {
      lines.push(
        <button key="settings" type="button" onClick={toSettings.onClick} className={link}>
          {toSettings.label}
        </button>,
      );
    }
  }
  if (lines.length === 0) return null;
  return <div className="flex flex-wrap items-center gap-x-1 [&>span]:mx-1.5">{lines}</div>;
}
