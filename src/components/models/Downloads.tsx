import { useEffect, useMemo, useRef, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Pause, Play, X } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import { formatBytes } from "../../lib/format";
import { BROWSE, DOWNLOAD_KIND_WORDS, DOWNLOAD_VOICE_KIND, LOCAL_MODELS, downloadProgressWords } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useStudio } from "../../store/studio";
import { ErrorBanner } from "../ErrorBanner";
import { Scene } from "../light/Scene";
import { visiblePath } from "../FolderChip";
import { ApartWords } from "../studio/ApartWords";
import { CutName, useCutNames } from "../studio/CutName";
import { PRIMARY_BUTTON } from "../studio/styles";
import { apartWords, downloadsApart, installedApart } from "../studio/sameName";
import { Badge } from "./Badge";
import { tokenAction } from "./gated";

/** [Task M1] The room, in characters, a download's name has where nothing is laid out. */
const NAME_ROOM = 80;

/** The id a download is told apart by: the model's or the LoRA's it adds. Task X1: a voice model
 *  from a search has an id that names no file (`repo:<hash>`), so its group's pair of files
 *  stands for it, as a searched file's id would (`hf:<repo>:<path>`): its backbone's place, or
 *  its speech part's when another download of the repository has that backbone with another
 *  speech part. One pair downloaded twice is one model. */
function apartId(g: DownloadGroup, groups: readonly DownloadGroup[]): string | null | undefined {
  const { voiceModelId: id, voiceBackbone: backbone, voiceMmproj: mmproj } = g;
  if (!id?.startsWith("repo:") || !backbone || !mmproj) return g.genModelId ?? g.loraId ?? id;
  const shared = groups.some((o) => o.repo === g.repo && o.voiceBackbone === backbone && o.voiceMmproj !== mmproj);
  return `hf:${g.repo}:${shared ? mmproj : backbone}`;
}

/** Models → Downloads: progress, pause, resume and cancel; a picture or video model's
 *  download (0.1.0 Studio) says which it is, and so does a voice model's (0.3.0). */
export function Downloads(props: { onBrowse?: () => void } = {}) {
  const [groups, setGroups] = useState<DownloadGroup[]>([]);
  // The list was read: before that, that there are none is not known.
  const [read, setRead] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    const readList = () =>
      ipc
        .listDownloads()
        .then((listed) => {
          if (!alive) return;
          setRead(true);
          // A group heard of while the list was on its way keeps what was heard: it is newer.
          setGroups((heard) => [
            ...heard.filter((h) => !listed.some((g) => g.id === h.id)),
            ...listed.map((g) => heard.find((h) => h.id === g.id) ?? g),
          ]);
        })
        .catch((err) => alive && setError(toErrorInfo(err)));
    void ipc
      .onDownloadProgress((g) => {
        setGroups((old) => {
          const i = old.findIndex((x) => x.id === g.id);
          if (i < 0) return [g, ...old];
          const copy = old.slice();
          copy[i] = g;
          return copy;
        });
      })
      .then((u) => {
        if (alive) unlisten = u;
        else u();
      })
      .catch(() => undefined)
      // Asked once listening has started, so a download that ends in between is not missed.
      .then(() => {
        if (alive) void readList();
      });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  // 0.3.0: two picture or video models' downloads of one name each say what tells them apart
  // (a voice model's too: one model downloaded twice is one model); Task M1: a download of an
  // installed Studio model says what tells that model from another installed one of its name
  // (known once Studio has read its models). Task FW1: on a first open, before Studio was
  // opened, nothing has read them yet, so this screen asks.
  const installed = useStudio((s) => s.local?.installed);
  useEffect(() => {
    useStudio
      .getState()
      .readLocalIfUnread()
      .catch((e: unknown) => console.warn("Models → Downloads: Studio's local models could not be read", e));
  }, []);
  const apart = useMemo(
    () =>
      downloadsApart(
        groups.map((g) => ({ name: `${g.repo} · ${g.label}`, id: apartId(g, groups) })),
        installedApart(installed ?? []),
      ),
    [groups, installed],
  );

  // [Task M1] Each name cut in its middle where it has no room, the list's together.
  const list = useRef<HTMLUListElement>(null);
  const names = groups.map((g) => (g.repo ? `${visiblePath(g.repo)} · ${visiblePath(g.label)}` : visiblePath(g.label)));
  const shown = useCutNames(list, "download-name", names, NAME_ROOM);

  async function act(f: () => Promise<void>) {
    try {
      await f();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  return (
    <div className="space-y-2">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      {read && groups.length === 0 && (
        <div className="enter flex flex-col items-center gap-3 px-5 py-14 text-center">
          <Scene name="downloads" />
          <p className="text-sm text-fg-muted">No downloads.</p>
          {props.onBrowse && (
            <button type="button" onClick={props.onBrowse} className={PRIMARY_BUTTON}>
              {BROWSE.browseCta}
            </button>
          )}
        </div>
      )}
      <ul ref={list} className="space-y-2">
        {groups.map((g, i) => {
          const savedPath = g.savedFile?.path;
          const said = apart[i];
          const toSettings = tokenAction(g.error);
          const pct = g.bytesTotal > 0 ? Math.min(100, (g.bytesDone / g.bytesTotal) * 100) : 0;
          return (
            <li key={g.id} className="rounded-md border border-border px-3 py-2 text-sm">
              <div className="flex items-center gap-2">
                <div className="min-w-0 flex-1">
                  <div className="flex min-w-0 items-center gap-2">
                    {/* 0.2.0 Studio: a model file added from this computer has no repository (its
                        group fetches the extra files): its name alone, as a downloaded model's
                        after its repository. [Task M1] A long one is cut in its middle, its
                        whole name its tooltip. */}
                    <CutName as="p" mark="download-name" full={names[i] ?? ""} shown={shown[i] ?? names[i] ?? ""} className="font-medium" />
                    {/* 0.1.0 Studio: a picture or video model's download says so. */}
                    {g.generatorKind && <Badge>{DOWNLOAD_KIND_WORDS[g.generatorKind]}</Badge>}
                    {/* 0.3.0 Voice: so does a voice model's. */}
                    {g.voiceModelId && <Badge>{DOWNLOAD_VOICE_KIND}</Badge>}
                  </div>
                  {said && <ApartWords apart={apartWords(said)} className="block text-xs break-words" />}
                  {/* 0.1.0 Studio: a picture or video model's row in Get models says it too. */}
                  <p className="text-xs text-fg-muted">{downloadProgressWords(g, formatBytes)}</p>
                </div>
                {g.status === "done" && savedPath && (
                  <button type="button" className="text-accent underline" onClick={() => void act(() => revealItemInDir(savedPath))}>
                    {LOCAL_MODELS.showInFolder}
                  </button>
                )}
                {g.status === "downloading" || g.status === "queued" ? (
                  <button type="button" aria-label="Pause" onClick={() => void act(() => ipc.pauseDownload(g.id))}>
                    <Pause size={14} aria-hidden />
                  </button>
                ) : null}
                {g.status === "paused" || g.status === "error" ? (
                  <button type="button" aria-label="Resume" onClick={() => void act(() => ipc.resumeDownload(g.id))}>
                    <Play size={14} aria-hidden />
                  </button>
                ) : null}
                {g.status !== "done" && g.status !== "cancelled" ? (
                  <button
                    type="button"
                    aria-label="Cancel"
                    onClick={() => void act(() => ipc.cancelDownload(g.id))}
                    className="text-fg-muted hover:text-danger"
                  >
                    <X size={14} aria-hidden />
                  </button>
                ) : null}
              </div>
              <div
                className="mt-2 h-1.5 overflow-hidden rounded bg-bg-muted"
                role="progressbar"
                aria-valuenow={Math.round(pct)}
                aria-valuemin={0}
                aria-valuemax={100}
              >
                <div className="h-full bg-accent" style={{ width: `${pct}%` }} />
              </div>
              {g.error && (
                <p className="mt-1 text-xs text-danger">
                  {g.error.message} {g.error.nextStep}
                  {/* A gated model: the page the token goes on, one click away. */}
                  {toSettings && (
                    <>
                      {" "}
                      <button type="button" className="text-accent underline" onClick={toSettings.onClick}>
                        {toSettings.label}
                      </button>
                    </>
                  )}
                </p>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
