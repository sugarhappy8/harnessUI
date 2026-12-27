import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import clsx from "clsx";
import { Check, FolderOpen, Plus, Search, Settings2, Sparkles, Trash2, X } from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { confirmBox } from "../../lib/confirm";
import * as ipc from "../../lib/ipc";
import { localModelName } from "../../lib/modelName";
import type { DiskUsage, ErrorInfo, InstalledModel, ModelLoadInfo, Verdict } from "../../lib/types";
import { formatBytes } from "../../lib/format";
import {
  BROWSE,
  CANT_OPEN,
  DISK_WORDS,
  FIT_WORDS,
  INSTALLED_STUDIO_LINE,
  INSTALLED_WORDS,
  MODEL_SPEED,
  SPEEDUP_WORDS,
  measuredSpeedLine,
  tokensWithWords,
} from "../../lib/words";
import { toErrorInfo, useApp } from "../../store/app";
import { COMPARE_FULL, COMPARE_LIMIT, sameEntry, useAddToComparison, useCompare } from "../../store/compare";
import { askTooLarge, isLoadedNow, unloadModel } from "../../store/modelChange";
import { ErrorBanner } from "../ErrorBanner";
import { visiblePath } from "../FolderChip";
import { ModelSettings } from "../ModelSettings";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";
import { Badge } from "./Badge";
import { CantOpenLine } from "./CantOpen";
import { tokenAction } from "./gated";
import { ImageFileLine, seesImages } from "./ImageFile";
import * as studioApi from "../studio/api";

const DOT: Record<Verdict, string> = { green: "bg-success", yellow: "bg-warning", red: "bg-danger" };

/** [0.7.0 B19] Shared chat-model removal flow used by both Installed and Settings -> Models and disk. */
export async function askAndRemoveChatModel(
  m: InstalledModel,
): Promise<{ removed: boolean; note: string | null }> {
  const files = m.source === "download";
  const shown = visiblePath(m.fileName);
  const question = files
    ? deleteQuestion(m, shown)
    : `Remove ${shown} from the list? The file itself stays where it is.`;
  if (!(await confirmBox(question))) return { removed: false, note: null };
  const runtime = useApp.getState().runtime;
  const loaded = isLoadedNow(runtime, m.path) || (!!m.loadedAs && isLoadedNow(runtime, m.loadedAs));
  if (loaded && !(await unloadModel(runtime))) return { removed: false, note: null };
  const note = (await ipc.deleteModel(m.id, files)) ?? null;
  return { removed: true, note };
}

/** Whether Use should ask "Load it anyway?" first. */
function markedTooLarge(info: ModelLoadInfo | undefined): boolean {
  return !!info && (info.tooLarge || info.fit === "red");
}

/** [0.0.7 P6b] Delete's question for a download: what really goes from disk (every part and the
 *  image file the app downloaded, inside the models folder), and what stays outside it. */
function deleteQuestion(m: InstalledModel, shown: string): string {
  const bytes = m.deleteBytes ?? m.sizeBytes;
  const outside = m.keptOutside ?? 0;
  if (bytes > 0) {
    const kept = outside > 0 ? " Files outside the models folder stay where they are." : "";
    return `Delete ${shown}? This removes ${formatBytes(bytes)} from disk.${kept}`;
  }
  if (outside > 1) {
    return `Remove ${shown} from the list? Its files are outside the models folder, so they stay where they are.`;
  }
  if (outside === 1) {
    const what = m.onlyImageOutside ? "Its image file" : "Its file";
    return `Remove ${shown} from the list? ${what} is outside the models folder, so it stays where it is.`;
  }
  // Round 2: a file another model on the list uses is on disk, and stays.
  const inUse = m.keptInUse ?? 0;
  if (inUse > 1) {
    return `Remove ${shown} from the list? Another model on the list uses its files, so they stay where they are.`;
  }
  if (inUse === 1) {
    return `Remove ${shown} from the list? Another model on the list uses its file, so it stays where it is.`;
  }
  return `Remove ${shown} from the list? Its file is no longer on disk.`;
}

/** Models → Installed: the models on this computer, with Use, their settings, Add to comparison and Delete.
 *  0.1.0 Studio: picture and video models are not on this list (nothing here can Use them); one
 *  line counts them and opens Studio's Get models. */
export function Installed(props: { onClose: () => void; onBrowse?: () => void }) {
  const [models, setModels] = useState<InstalledModel[] | null>(null);
  const [filter, setFilter] = useState("");
  // How many picture and video models are installed, and the disk they take; `null` until read,
  // or when Studio's list could not be read (the line is left out).
  const [pictureModels, setPictureModels] = useState<{ count: number; bytes: number } | null>(null);
  const [usage, setUsage] = useState<DiskUsage | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // [0.0.7 P6] What the last Delete left in place (files outside the models folder).
  const [note, setNote] = useState<string | null>(null);
  // Each model's fit at its own settings (`model_load_info`), by path.
  const [infos, setInfos] = useState<Record<string, ModelLoadInfo>>({});
  const [settingsFor, setSettingsFor] = useState<string | null>(null);
  const pickModel = useApp((s) => s.pickModel);
  const modelOptions = useApp((s) => s.modelOptions);
  const compared = useCompare((s) => s.entries);
  // The comparison is full while a model here is not in it: said once, as visible text.
  const compareFull =
    compared.length >= COMPARE_LIMIT &&
    (models ?? []).some((m) => !compared.some((e) => sameEntry(e, { installedPath: m.path })));
  const visibleModels = useMemo(() => {
    const list = models ?? [];
    const terms = filter.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (terms.length === 0) return list;
    return list.filter((m) => {
      const friendly = localModelName(m.path, m.fileName, modelOptions)?.text ?? m.fileName;
      const hay = [friendly, m.fileName, m.summary?.architecture, m.repo, m.path].filter(Boolean).join(" ").toLowerCase();
      return terms.every((t) => hay.includes(t));
    });
  }, [models, filter, modelOptions]);

  async function use(m: InstalledModel) {
    if (markedTooLarge(infos[m.path]) && !(await askTooLarge())) return;
    // No settings: the model loads with its own. The chat gets the model first, so the
    // header shows it loading; pickModel asks first when the loaded model is busy (D3).
    await pickModel(`local:${m.path}`, { onChatSet: props.onClose });
  }

  // Of two reads of the list that cross, only the newest one's answers are kept.
  const reads = useRef(0);
  // What the settings panel saved while the fits were being read: newer than what they then say.
  const savedInfos = useRef<Record<string, ModelLoadInfo>>({});
  const readInfos = useCallback((list: InstalledModel[], current: () => boolean) => {
    savedInfos.current = {};
    void Promise.all(
      list.map((m) =>
        ipc
          .modelLoadInfo(m.path)
          .then((i): [string, ModelLoadInfo] => [m.path, i])
          .catch(() => null),
      ),
    ).then((pairs) => {
      if (!current()) return;
      const next: Record<string, ModelLoadInfo> = {};
      for (const p of pairs) if (p) next[p[0]] = p[1];
      setInfos({ ...next, ...savedInfos.current });
    });
  }, []);

  const load = useCallback(() => {
    // [0.0.6 item 8, WP8] An import or a delete changes "On this computer" in the chat's model list.
    useApp.getState().refreshModelOptions().catch(() => undefined);
    const mine = ++reads.current;
    const current = () => mine === reads.current;
    return Promise.all([ipc.listInstalledModels(), ipc.diskUsage()])
      .then(([m, u]) => {
        if (!current()) return;
        setModels(m);
        setUsage(u);
        readInfos(m, current);
      })
      .catch((err) => current() && setError(toErrorInfo(err)));
  }, [readInfos]);
  useEffect(() => {
    let alive = true;
    const mine = ++reads.current;
    const current = () => alive && mine === reads.current;
    Promise.all([ipc.listInstalledModels(), ipc.diskUsage()])
      .then(([m, u]) => {
        if (!current()) return;
        setModels(m);
        setUsage(u);
        readInfos(m, current);
      })
      .catch((err) => current() && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, [readInfos]);

  // Studio's installed models: a read of what is saved, nothing is fetched.
  useEffect(() => {
    let alive = true;
    Promise.resolve()
      .then(() => studioApi.studioLocalModels())
      .then(
        (local) => alive && setPictureModels({ count: local.installed.length, bytes: local.installedBytes }),
        // Left out without a word: Studio's own read of its models reports the error, and this
        // dialog has nowhere to put it.
        () => undefined,
      );
    return () => {
      alive = false;
    };
  }, []);

  /** *Manage in Studio*: Studio opens on Get models, and this dialog closes as Use closes it. */
  function manageInStudio() {
    window.dispatchEvent(new CustomEvent("app:open-studio", { detail: "local" }));
    props.onClose();
  }

  async function importFile() {
    const picked = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "GGUF model", extensions: ["gguf"] }],
    });
    if (typeof picked !== "string") return;
    try {
      await ipc.importModel(picked);
      await load();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function remove(m: InstalledModel) {
    setNote(null);
    try {
      const result = await askAndRemoveChatModel(m);
      if (!result.removed) return;
      setNote(result.note);
      await load();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function chooseFolder() {
    const picked = await openDialog({ directory: true, multiple: false });
    if (typeof picked !== "string") return;
    try {
      await ipc.setModelsDir(picked);
      await load();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  function openDiskSettings() {
    window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "disk" }));
    props.onClose();
  }

  return (
    <div className="space-y-3">
      {error && <ErrorBanner error={error} action={tokenAction(error)} onDismiss={() => setError(null)} />}
      {note && (
        <p className="text-xs text-fg-muted" role="status">
          {note}
        </p>
      )}
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-fg-muted">
        <span
          className="truncate"
          title={usage ? visiblePath(usage.modelsDir) : undefined} // title: shows the whole cut-off name
        >
          {usage && (
            <>
              {formatBytes(usage.totalBytes)} in <bdi dir="ltr">{visiblePath(usage.modelsDir)}</bdi>
            </>
          )}
        </span>
        <div className="flex shrink-0 flex-wrap gap-3">
          <button type="button" className="underline hover:text-fg" onClick={openDiskSettings}>
            {DISK_WORDS.seeAll}
          </button>
          <button type="button" className="flex items-center gap-1 underline" onClick={() => void chooseFolder()}>
            <FolderOpen size={12} aria-hidden /> Change folder
          </button>
          <button type="button" className="underline" onClick={() => void importFile()}>
            {INSTALLED_WORDS.addFile}
          </button>
        </div>
      </div>
      {compareFull && <p className="text-xs text-fg-muted">{COMPARE_FULL}</p>}
      {(models?.length ?? 0) >= 5 && (
        <label className="flex h-9 items-center gap-2 rounded-xl border border-border bg-bg px-3 focus-within:border-accent/60 focus-within:bg-surface focus-within:ring-2 focus-within:ring-focus-ring">
          <Search size={14} className="shrink-0 text-fg-muted" aria-hidden />
          <span className="sr-only">{BROWSE.filterInstalledLabel}</span>
          <input
            type="text"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape" && filter !== "") {
                e.preventDefault();
                e.stopPropagation();
                setFilter("");
              }
            }}
            placeholder={BROWSE.filterInstalledPlaceholder}
            className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-fg-muted"
          />
          {filter !== "" && (
            <button
              type="button"
              aria-label={BROWSE.clearSearch}
              onClick={() => setFilter("")}
              className={`grid size-5 shrink-0 place-items-center rounded-md text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
            >
              <X size={12} aria-hidden />
            </button>
          )}
        </label>
      )}
      <ul className="space-y-2">
        {visibleModels.map((m) => (
          <Row
            key={m.id}
            model={m}
            info={infos[m.path]}
            onUse={() => void use(m)}
            onSettings={() => setSettingsFor(m.path)}
            onRemove={() => void remove(m)}
            onChanged={load}
          />
        ))}
        {models !== null && models.length > 0 && visibleModels.length === 0 && (
          <li className="rounded-xl border border-border bg-bg-subtle/60 px-4 py-5 text-center text-sm text-fg-muted">
            No installed models match “{filter.trim()}”.
          </li>
        )}
        {models?.length === 0 && (
          <li className="enter flex flex-col items-center gap-3 rounded-2xl border border-border bg-bg-subtle/60 px-5 py-7 text-center">
            <span className="grid size-10 place-items-center rounded-xl bg-accent/10 text-accent" aria-hidden>
              <Sparkles size={20} />
            </span>
            <div className="space-y-1">
              <p className="text-sm font-semibold text-fg">{BROWSE.emptyInstalledTitle}</p>
              <p className="text-xs text-fg-muted">
                No models yet. Find one under Browse, or import a GGUF file you already have.
              </p>
            </div>
            <div className="flex flex-wrap items-center justify-center gap-2 pt-0.5">
              {props.onBrowse && (
                <button
                  type="button"
                  onClick={props.onBrowse}
                  className={`${PRIMARY_BUTTON} inline-flex items-center gap-1.5`}
                >
                  <Search size={14} aria-hidden />
                  {BROWSE.browseCta}
                </button>
              )}
              <button
                type="button"
                onClick={() => void importFile()}
                className={`inline-flex items-center gap-1.5 ${SECONDARY_BUTTON}`}
              >
                <FolderOpen size={14} aria-hidden />
                {INSTALLED_WORDS.addFile}
              </button>
            </div>
          </li>
        )}
      </ul>
      {/* With none yet ("Picture and video models: none yet") it still leads to Get models. */}
      {pictureModels !== null && (
        <p className="text-xs text-fg-muted">
          {INSTALLED_STUDIO_LINE.lead(pictureModels.count, pictureModels.bytes)}
          <button type="button" className="underline hover:text-fg" onClick={manageInStudio}>
            {INSTALLED_STUDIO_LINE.manage}
          </button>
        </p>
      )}
      {settingsFor && (
        <ModelSettings
          key={settingsFor}
          path={settingsFor}
          onClose={() => setSettingsFor(null)}
          onSaved={(info) => {
            savedInfos.current[info.path] = info;
            setInfos((all) => ({ ...all, [info.path]: info }));
          }}
        />
      )}
    </div>
  );
}

function Row(props: {
  model: InstalledModel;
  info: ModelLoadInfo | undefined;
  onUse: () => void;
  onSettings: () => void;
  onRemove: () => void;
  /** [0.0.7 P2] The row changed (its image file was downloaded): read the list again. */
  onChanged: () => void;
}) {
  const { model: m, info } = props;
  const compare = useAddToComparison({ installedPath: m.path });
  // This version's model runner cannot open the file: it does not know its kind (the list is of
  // the pinned build), or the file is a speech or picture model or in an early layout
  // (`cantOpenWhy`). Judged from the file's own header; nothing that says it could run is shown
  // with it.
  const cantOpen = m.architectureSupported === false;
  const whyId = useId();
  const verdict: Verdict | null = info && !cantOpen ? (info.tooLarge ? "red" : info.fit) : null;
  // File names, folders and what the file says about itself can hold any character: shown
  // with invisible and direction-changing characters as codes, so one file cannot pose as another.
  const name = visiblePath(m.fileName);
  // [0.5.0 B18.1] The title is the model's name, as the header, the sidebar and the chat's model
  // list say it: its catalog name when the list gives one that no other file shares, else the file
  // name. The file name itself is under Details.
  const options = useApp((s) => s.modelOptions);
  const runtime = useApp((s) => s.runtime);
  const isLoaded = isLoadedNow(runtime, m.path) || (!!m.loadedAs && isLoadedNow(runtime, m.loadedAs));
  const title = visiblePath(localModelName(m.path, m.fileName, options)?.text ?? m.fileName);
  const contextLength = m.summary?.contextLength || null;
  return (
    <li
      className={clsx(
        "flex items-center gap-3 rounded-xl border px-3.5 py-2.5 text-sm shadow-soft transition-colors",
        isLoaded
          ? "border-accent/40 bg-accent/[0.04]"
          : "border-border bg-surface hover:border-border-strong",
      )}
    >
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <p data-model-name className="truncate font-medium">
            <bdi dir="ltr">{title}</bdi>
          </p>
          {isLoaded && (
            <span
              data-model-loaded
              className="inline-flex shrink-0 items-center gap-1 rounded-full bg-success/15 px-2 py-0.5 text-xs font-medium text-success"
            >
              <span className="size-1.5 rounded-full bg-success" aria-hidden />
              Loaded
            </span>
          )}
        </div>
        {/* Beside the size, only what the model can do. */}
        <div data-model-badges className="mt-1 flex flex-wrap items-center gap-1">
          <Badge>{formatBytes(m.sizeBytes)}</Badge>
          {m.summary?.templateTools && <Badge>tools</Badge>}
          {m.summary?.templateThinking && <Badge>thinking</Badge>}
          {seesImages(m) && <Badge>vision</Badge>}
          {contextLength !== null && <Badge title="The most this model can remember">{INSTALLED_WORDS.remembers(contextLength)}</Badge>}
        </div>
        {cantOpen && <CantOpenLine id={whyId} architecture={m.summary?.architecture} why={m.cantOpenWhy} />}
        {!cantOpen && <ImageFileLine model={m} onChanged={props.onChanged} />}
        {!cantOpen && m.speedupOffer && !m.speedupPath && !m.speedupUnreadable && (
          <p data-speedup-available className="mt-1 text-xs text-fg-muted">
            {SPEEDUP_WORDS.installedAvailable}
          </p>
        )}
        {!cantOpen &&
          (() => {
            const measured = measuredSpeedLine(m.measuredSpeed);
            if (!measured) return null;
            return (
              <p data-measured-speed className="mt-1 text-xs text-fg-muted">
                {measured.text}
                {measured.stale && <> · {MODEL_SPEED.stale}</>}
              </p>
            );
          })()}
        <div className="mt-1 flex flex-wrap items-center gap-3 text-xs text-fg-muted">
          {info && verdict && (
            <Tip content={`With this model's settings: remembers ${tokensWithWords(info.resolved.ctx)}`}>
              <span tabIndex={0} className="flex items-center gap-1.5 rounded-sm">
                <span className={`inline-block h-2 w-2 rounded-full ${DOT[verdict]}`} aria-hidden />
                {FIT_WORDS[verdict]}
              </span>
            </Tip>
          )}
          {compare.added ? (
            <button
              type="button"
              onClick={compare.remove}
              aria-label={`Remove from comparison: ${name}`}
              className="flex items-center gap-1 underline hover:text-fg"
            >
              <Check size={12} aria-hidden /> Remove from comparison
            </button>
          ) : (
            <Tip content={compare.full ? "You can compare up to 4 models. Remove one first." : undefined}>
              <button
                type="button"
                onClick={() => void compare.add()}
                disabled={compare.full}
                aria-label={`Add to comparison: ${name}`}
                className="flex items-center gap-1 underline hover:text-fg disabled:no-underline disabled:opacity-50"
              >
                <Plus size={12} aria-hidden /> Add to comparison
              </button>
            </Tip>
          )}
        </div>
        {/* [0.5.0 B18.1] The file's own facts, shut until asked for. */}
        <details data-model-details className="mt-1 text-xs text-fg-muted">
          <summary className={clsx("w-fit cursor-pointer rounded select-none hover:text-fg", FOCUS_RING)}>
            {INSTALLED_WORDS.details}
          </summary>
          <div className="mt-1.5 space-y-1.5">
            <p className="break-all text-fg">
              <bdi dir="ltr">{name}</bdi>
            </p>
            <div className="flex flex-wrap items-center gap-1">
              {m.repo && <Badge>{visiblePath(m.repo)}</Badge>}
              {m.summary?.quantization && <Badge>{visiblePath(m.summary.quantization)}</Badge>}
              {contextLength !== null && <Badge>{tokensWithWords(contextLength)}</Badge>}
              {m.summary?.isMoe && (
                <Badge title="It uses only part of itself at a time, so it runs faster than its size suggests.">
                  uses part of itself at a time
                </Badge>
              )}
              {m.source === "import" && <Badge>imported</Badge>}
            </div>
          </div>
        </details>
      </div>
      <Tip content="Settings for this model">
        <button
          type="button"
          onClick={props.onSettings}
          aria-label={`Settings for this model: ${name}`}
          className="text-fg-muted hover:text-fg"
        >
          <Settings2 size={15} aria-hidden />
        </button>
      </Tip>
      {isLoaded && (
        <button
          type="button"
          onClick={() => void unloadModel(runtime)}
          aria-label={`Unload ${name}`}
          className={`${SECONDARY_BUTTON} inline-flex h-7 items-center px-2.5 text-xs`}
        >
          Unload
        </button>
      )}
      <Tip content={cantOpen ? (m.cantOpenWhy ? CANT_OPEN[m.cantOpenWhy].title : CANT_OPEN.title) : undefined}>
        <button
          type="button"
          onClick={props.onUse}
          disabled={cantOpen}
          aria-describedby={cantOpen ? whyId : undefined}
          className="inline-flex h-7 items-center rounded-md bg-accent px-3 text-xs text-accent-fg disabled:opacity-40"
        >
          Use
        </button>
      </Tip>
      <button
        type="button"
        aria-label={`Delete ${name}`}
        onClick={props.onRemove}
        className="text-fg-muted hover:text-danger"
      >
        <Trash2 size={14} aria-hidden />
      </button>
    </li>
  );
}
