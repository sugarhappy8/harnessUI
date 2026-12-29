import { useEffect, useMemo, useRef, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { AudioLines, Clapperboard, Image, MessageSquare, Pause, Play, X, type LucideIcon } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import { formatBytes } from "../../lib/format";
import { BROWSE, DOWNLOAD_KIND_WORDS, DOWNLOAD_VOICE_KIND, LOCAL_MODELS, downloadProgressWords } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useStudio } from "../../store/studio";
import { ErrorBanner } from "../ErrorBanner";
import { IconTile } from "../light/IconTile";
import { ListMotion } from "../light/ListMotion";
import { DoneMark, FailedMark, useJustHappened } from "../light/Marks";
import { Progress, type ProgressState } from "../light/Progress";
import { EmptyPanel } from "../light/Scene";
import { visiblePath } from "../FolderChip";
import { ApartWords } from "../studio/ApartWords";
import { CutName, useCutNames } from "../studio/CutName";
import { ICON_BUTTON, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { Tip } from "../ui/Tip";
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

/** What the download brings: a chat model, a voice, a picture or a video model. */
function kindIcon(g: DownloadGroup): LucideIcon {
  if (g.voiceModelId) return AudioLines;
  if (g.generatorKind) return g.generatorKind === "video" ? Clapperboard : Image;
  return MessageSquare;
}

const BAR: Partial<Record<DownloadGroup["status"], ProgressState>> = {
  done: "done",
  error: "failed",
  paused: "paused",
  cancelled: "paused",
};

/** Its figures in words, led by a mark once it ended: drawn when that happens on screen. */
function StateLine(props: { group: DownloadGroup }) {
  const { status } = props.group;
  const justDone = useJustHappened(status === "done");
  const justFailed = useJustHappened(status === "error");
  return (
    <div className="mt-0.5 flex items-center gap-1.5 text-xs text-fg-muted">
      {status === "done" && <DoneMark size={14} draw={justDone} />}
      {status === "error" && <FailedMark size={14} draw={justFailed} />}
      {/* 0.1.0 Studio: a picture or video model's row in Get models says it too. */}
      <p className="min-w-0 tabular-nums">{downloadProgressWords(props.group, formatBytes)}</p>
    </div>
  );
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
        <EmptyPanel
          scene="downloads"
          title="No downloads."
          className="py-14"
          actions={
            props.onBrowse && (
              <button type="button" onClick={props.onBrowse} className={PRIMARY_BUTTON}>
                {BROWSE.browseCta}
              </button>
            )
          }
        />
      )}
      {/* From the first list on: what was there when the page opened is simply there. */}
      {read && <ListMotion list={list} items={groups.map((g) => g.id)} />}
      <ul ref={list} className="relative space-y-2.5">
        {groups.map((g, i) => {
          const savedPath = g.savedFile?.path;
          const said = apart[i];
          const toSettings = tokenAction(g.error);
          const canPause = g.status === "downloading" || g.status === "queued";
          const canResume = g.status === "paused" || g.status === "error";
          return (
            <li key={g.id} data-item={g.id} className="slab rounded-xl px-4 py-3 text-sm">
              <div className="flex items-center gap-3">
                <IconTile icon={kindIcon(g)} tone="plain" size="sm" />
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
                  <StateLine group={g} />
                </div>
                {g.status === "done" && savedPath && (
                  <button type="button" className={`enter-fade shrink-0 ${SECONDARY_BUTTON} py-1`} onClick={() => void act(() => revealItemInDir(savedPath))}>
                    {LOCAL_MODELS.showInFolder}
                  </button>
                )}
                {g.status !== "done" && g.status !== "cancelled" && (
                  <div className="-mr-1 flex shrink-0 items-center gap-0.5">
                    {/* One button for both, so it keeps the keyboard when it is pressed. */}
                    {(canPause || canResume) && (
                      <Tip content={canPause ? "Pause" : "Resume"}>
                        <button
                          type="button"
                          aria-label={canPause ? "Pause" : "Resume"}
                          onClick={() => void act(() => (canPause ? ipc.pauseDownload(g.id) : ipc.resumeDownload(g.id)))}
                          className={ICON_BUTTON}
                        >
                          {canPause ? (
                            <Pause key="pause" size={15} className="swap-in" aria-hidden />
                          ) : (
                            <Play key="play" size={15} className="swap-in" aria-hidden />
                          )}
                        </button>
                      </Tip>
                    )}
                    <Tip content="Cancel">
                      <button
                        type="button"
                        aria-label="Cancel"
                        onClick={() => void act(() => ipc.cancelDownload(g.id))}
                        className={`${ICON_BUTTON} hover:text-danger`}
                      >
                        <X size={15} aria-hidden />
                      </button>
                    </Tip>
                  </div>
                )}
              </div>
              <Progress
                className="mt-2.5"
                value={g.bytesTotal > 0 ? g.bytesDone / g.bytesTotal : 0}
                label={names[i] ?? ""}
                state={BAR[g.status] ?? "going"}
              />
              {g.error && (
                <p className="mt-2 text-xs text-danger">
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
