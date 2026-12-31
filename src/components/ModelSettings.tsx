import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { AlertDialog, Dialog } from "radix-ui";
import { ChevronRight, X } from "lucide-react";
import * as ipc from "../lib/ipc";
import { SplitLoadSettingsCard } from "./connect/SplitLoadControl";
import type {
  ChatFormat,
  ContextChoice,
  ContextSize,
  DeviceChoice,
  ErrorInfo,
  FineControl as FineSettings,
  GpuChoice,
  GpuUse,
  ModelLoadInfo,
  ModelLoadSettings,
  OffloadPreview,
  SamplingChoice,
  ThinkingChoice,
  Toggle,
  Verdict,
} from "../lib/types";
import { formatBytes } from "../lib/format";
import {
  ANSWER_STYLE,
  automaticResult,
  busyQuestion,
  CHAT_FORMAT,
  customPlacementWords,
  CUSTOM_PLACEMENT_HELP,
  deviceLabel,
  FASTER_REPLIES_LABEL,
  FIT_WORDS,
  gpuHelp,
  gpuLabel,
  GPU_USE_WORDS,
  HELP,
  isAppleComputer,
  pictureWarning,
  SPEEDUP_WORDS,
  THINKING_WORDS,
  TOO_LARGE_LINE,
  tokensWithWords,
  upgradeNoteWords,
  wontFitQuestion,
} from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import {
  answerQuestion,
  ask,
  askTooLarge,
  reloadModel,
  registerQuestionHost,
  updateQuestionText,
  useQuestion,
} from "../store/modelChange";
import { ErrorBanner } from "./ErrorBanner";
import { FINE_AUTO, FineControl, fineIsAuto, hasCustomPlacement } from "./FineControl";
import { visiblePath } from "./FolderChip";
import { OffloadPicture } from "./OffloadPicture";
import { Skeleton } from "./light/Skeleton";
import { CantOpenBox } from "./models/CantOpen";
import { clearModelFitCache } from "./models/fitCache";
import { CARD_BUTTON, DIALOG_CLOSE, LINK_BUTTON, PRIMARY_BUTTON } from "./studio/styles";
import { SelectField } from "./ui/SelectField";
import { SwitchField } from "./ui/SwitchField";
import { FOCUS_RING } from "./ui/styles";
import { focusQuietly } from "./ui/quietFocus";
import { Tip } from "./ui/Tip";

// ---- Shared controls (also used by Settings → Local models) ------------------------------

export interface Option {
  value: string;
  label: string;
  disabled?: boolean;
}

/** A setting: label, a choice from a fixed list, and its help line. */
export function Field(props: {
  id: string;
  label: string;
  value: string;
  options: Option[];
  onChange: (value: string) => void;
  help?: ReactNode;
  disabled?: boolean;
}) {
  const EMPTY = "__empty__";
  const mapped = props.options.map((o) => ({
    value: o.value === "" ? EMPTY : o.value,
    label: o.label,
    disabled: o.disabled,
  }));
  return (
    <div className="space-y-1">
      <SelectField
        id={props.id}
        label={props.label}
        value={props.value === "" ? EMPTY : props.value}
        disabled={props.disabled}
        options={mapped}
        onChange={(v) => props.onChange(v === EMPTY ? "" : v)}
      />
      {props.help && <div className="space-y-1 text-xs text-fg-muted">{props.help}</div>}
    </div>
  );
}

// Choices as SelectField values. Every value comes from a fixed list; nothing is free text.

function contextValue(c: ContextChoice): string {
  return typeof c === "string" ? c : `fixed:${c.fixed}`;
}

function contextChoice(v: string): ContextChoice {
  if (v === "default" || v === "auto") return v;
  return { fixed: Number(v.slice("fixed:".length)) };
}

function deviceValue(d: DeviceChoice): string {
  return typeof d === "string" ? d : `named:${d.named}`;
}

function deviceChoice(v: string): DeviceChoice {
  if (v === "default" || v === "auto") return v;
  return { named: v.slice("named:".length) };
}

function chatFormatValue(c: ChatFormat | undefined): string {
  return !c || c === "automatic" ? "automatic" : `builtin:${c.builtin}`;
}

function chatFormatChoice(v: string): ChatFormat | undefined {
  if (v === "automatic") return undefined;
  return { builtin: v.slice("builtin:".length) };
}

function sameAs(words: string): string {
  return `Same as default (${words})`;
}

function onOff(on: boolean): string {
  return on ? "On" : "Off";
}

function samplingIsDefault(s: SamplingChoice | undefined): boolean {
  return !s || (s.temperature === undefined && s.avoidRepeating === undefined);
}

/** The choices without empty Fine control, empty sampling, or automatic chat format (absent means default). */
function tidy(s: ModelLoadSettings): ModelLoadSettings {
  const dropFine = s.fine !== undefined && fineIsAuto(s.fine);
  const dropSampling = s.sampling !== undefined && samplingIsDefault(s.sampling);
  const dropChatFormat = s.chatFormat === "automatic";
  if (!dropFine && !dropSampling && !dropChatFormat) return s;
  const next = { ...s };
  if (dropFine) delete next.fine;
  if (dropSampling) delete next.sampling;
  if (dropChatFormat) delete next.chatFormat;
  return next;
}

/** JSON with the keys of every object in order, so two equal choices always compare equal. */
function canonical(value: unknown): string {
  if (value === null || typeof value !== "object") return JSON.stringify(value) ?? "null";
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  const entries = Object.entries(value as Record<string, unknown>)
    .filter(([, v]) => v !== undefined)
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
  return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${canonical(v)}`).join(",")}}`;
}

/** Whether two sets of choices are the same; Fine control absent and all Automatic are the same. */
function same(a: ModelLoadSettings, b: ModelLoadSettings): boolean {
  return canonical(tidy(a)) === canonical(tidy(b));
}

function sameSize(a: ContextSize, b: ContextSize): boolean {
  return typeof a === "string" || typeof b === "string" ? a === b : a.fixed === b.fixed;
}

/** What an on/off choice of one model comes to with the defaults for all models. */
function toggleOn(t: Toggle, fallback: boolean): boolean {
  return t === "default" ? fallback : t === "on";
}

/** What "Use the graphics card" comes to with the defaults for all models. */
function gpuOf(g: GpuChoice, fallback: GpuUse): GpuUse {
  return g === "default" ? fallback : g;
}

/** Whether a setting the model is launched with differs (How long it may think and How it answers are per-request). */
function launchChanged(a: ModelLoadSettings, b: ModelLoadSettings): boolean {
  return !same(
    { ...a, thinkingLimit: "default", sampling: undefined },
    { ...b, thinkingLimit: "default", sampling: undefined },
  );
}

const ALL_DEFAULT: ModelLoadSettings = {
  context: "default",
  gpu: "default",
  saveMemory: "default",
  keepInMemory: "default",
  device: "default",
  thinkingLimit: "default",
  fasterReplies: "default",
};

/** Whether the defaults for all models say Automatic for this model. */
function defaultIsAuto(info: ModelLoadInfo): boolean {
  return info.defaults.contextAuto || (info.overrides.context === "default" && info.resolved.ctxChoice === "auto");
}

// ---- The panel ----------------------------------------------------------------------------

/**
 * Settings for one model file (D1, D4): each setting starts as "Same as default (…)", with
 * its help line and a fit mark per choice. Save keeps them for every later load; Apply and
 * restart (the loaded model) or Load with these settings (another model) uses them now.
 */
export function ModelSettings(props: {
  path: string;
  onClose: () => void;
  onSaved?: (info: ModelLoadInfo) => void;
  /** Endpoint models do not get "How it answers" (C17). */
  endpoint?: boolean;
}) {
  const { path, onClose, onSaved, endpoint = false } = props;
  const isLocal = !endpoint && !path.startsWith("remote:");
  const [info, setInfo] = useState<ModelLoadInfo | null>(null);
  const [draft, setDraft] = useState<ModelLoadSettings | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // The first read failed: nothing is on its way then, also once its message is dismissed.
  const [unread, setUnread] = useState(false);
  // What the panel is doing while a command runs (they can take a while on a busy computer).
  const [working, setWorking] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  // The facts for the unsaved choices (`draftKey`), so the fit marks follow them.
  const [preview, setPreview] = useState<{ key: string; info: ModelLoadInfo } | null>(null);
  // Item 6: Fine control is open (exact figures are worked out only then), and llama.cpp's
  // measurement for the choices `key` (`picture` null when it could not be asked).
  const [fineOpen, setFineOpen] = useState(false);
  const [measured, setMeasured] = useState<{ key: string; picture: OffloadPreview | null } | null>(null);
  const runtime = useApp((s) => s.runtime);
  const apple = isAppleComputer();

  useEffect(() => {
    let alive = true;
    ipc
      .modelLoadInfo(path)
      .then((i) => {
        if (!alive) return;
        setInfo(i);
        setDraft(i.overrides);
      })
      .catch((err) => {
        if (!alive) return;
        setError(toErrorInfo(err));
        setUnread(true);
      });
    return () => {
      alive = false;
    };
  }, [path]);

  // [0.6.5 D3.2] An open Model settings dialog for a local model counts as use so idle unload
  // does not stop the model underneath the user.
  useEffect(() => {
    if (!isLocal) return;
    const ping = () => {
      try {
        const fn = ipc.keepChatModelAwake;
        if (typeof fn === "function") void fn().catch(() => undefined);
      } catch {
        // Partial ipc mock in unrelated tests.
      }
    };
    ping();
    const timer = setInterval(ping, 60_000);
    return () => clearInterval(timer);
  }, [isLocal, path]);

  const name = info?.fileName ?? path.split(/[\\/]/).pop() ?? path;
  const loaded = !!info && (info.loaded || (runtime?.state === "ready" && runtime.modelPath === path));
  // A model this version cannot open gets no memory verdict and nothing to load with (the
  // estimate has no rule for its kind); its reason instead. A loaded one opens, whatever the list
  // says (a development engine).
  const cantOpen = !!info && !loaded && info.architectureSupported === false;
  const dirty = !!info && !!draft && !same(draft, info.overrides);
  const draftKey = draft ? JSON.stringify(draft) : null;
  const savedKey = info ? JSON.stringify(info.overrides) : null;

  // Unsaved choices: ask for their fit (nothing is saved), a moment after the last change.
  // An answer for choices changed since is dropped; without an answer the saved marks stay,
  // and Save says what is wrong with the choices, if anything.
  useEffect(() => {
    if (draftKey === null || draftKey === savedKey) return;
    const choices = JSON.parse(draftKey) as ModelLoadSettings;
    let alive = true;
    const timer = window.setTimeout(() => {
      void (async () => {
        try {
          const next = await ipc.previewModelLoadSettings(path, choices);
          if (alive) setPreview({ key: draftKey, info: next });
        } catch {
          // The saved marks stay.
        }
      })();
    }, 150);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
    // `info` too: read again while there are unsaved choices, their answer is out of date with it.
  }, [path, draftKey, savedKey, info]);
  // What the controls show: the facts for the choices on screen when known, else the saved ones.
  const previewNow = info && dirty && preview && preview.key === draftKey ? preview.info : null;
  const facts = previewNow ?? info;

  // Item 6: while Fine control is open, llama.cpp works out the exact figures for the choices
  // on screen, a moment after the last change. An answer is used only while the choices it
  // was asked for are still on screen; a newer request replaces an older one.
  const canMeasure = !!info?.picture && !!info.fineFacts;
  useEffect(() => {
    if (!fineOpen || !canMeasure || draftKey === null) return;
    const choices = JSON.parse(draftKey) as ModelLoadSettings;
    let alive = true;
    const timer = window.setTimeout(() => {
      ipc.offloadMeasure(path, choices).then(
        (picture) => alive && setMeasured({ key: draftKey, picture }),
        () => alive && setMeasured({ key: draftKey, picture: null }),
      );
    }, 600);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [path, fineOpen, canMeasure, draftKey]);
  // The backend keys both answers by the draft they answer (`OffloadPreview.key`): when the
  // instant estimate on screen is for these choices, a measurement with another key is old.
  const estimateNow = previewNow ?? (!dirty ? info : null);
  const measuredNow =
    measured &&
    measured.key === draftKey &&
    (!measured.picture || !estimateNow?.picture || measured.picture.key === estimateNow.picture.key)
      ? measured
      : null;
  const measuring = fineOpen && canMeasure && !measuredNow;
  // The latest answer for the choices on screen: the measurement, else the instant estimate
  // (which says why exact figures could not be worked out when the request failed).
  const estimate: OffloadPreview | null = facts?.picture ?? null;
  const picture: OffloadPreview | null =
    measuredNow?.picture ??
    (measuredNow && estimate ? { ...estimate, source: { kind: "estimate", why: "failed" } } : estimate);
  const measuredMark: Verdict | null = measuredNow?.picture?.source.kind === "measured" ? measuredNow.picture.mark : null;
  // Whether loading with the choices on screen would launch the model differently from the
  // copy that is loaded (the backend's own rule, `olderSettingsLoaded`): only then does
  // Apply and restart have something to restart. How long it may think is a per-request
  // limit; a change to it alone, or to a choice that comes to the same, restarts nothing.
  const needsRestart = !info
    ? false
    : !dirty
      ? info.olderSettingsLoaded
      : previewNow
        ? previewNow.olderSettingsLoaded
        : info.olderSettingsLoaded || (!!draft && launchChanged(draft, info.overrides));

  function change(patch: Partial<ModelLoadSettings>) {
    setSaved(false);
    setDraft((d) => (d ? tidy({ ...d, ...patch }) : d));
  }

  /**
   * The facts for the choices on screen: the saved ones, or the draft's answer. When the
   * draft's answer has not come yet (or could not be had), it is asked for now, so a quick
   * Load never goes by the saved choices' answer. Throws when it cannot be had.
   */
  async function factsForLoad(): Promise<ModelLoadInfo | null> {
    if (!info || !draft || !dirty) return info;
    if (previewNow) return previewNow;
    setWorking("Working out whether it fits…");
    try {
      return await ipc.previewModelLoadSettings(path, draft);
    } finally {
      setWorking(null);
    }
  }

  /**
   * Before a load with these choices: the latest answer may say it probably won't fit
   * (item 6, 6.2): the measurement when there is one for the choices on screen, else the
   * estimate. Too large or not at all: WP2's question; not on the graphics card: the same
   * dialog with its own question (Cancel has the focus). Resolves true to go on; when the
   * answer cannot be had, nothing loads and the panel says why.
   */
  async function loadAnyway(): Promise<boolean> {
    let now: ModelLoadInfo | null;
    try {
      now = await factsForLoad();
    } catch (err) {
      setError(toErrorInfo(err));
      return false;
    }
    const exact =
      measured && measured.key === draftKey && measured.picture && (!now?.picture || measured.picture.key === now.picture.key)
        ? measured.picture
        : null;
    const answer = exact ?? now?.picture ?? null;
    if (now?.tooLarge || answer?.fits === "wontFitAtAll") return askTooLarge();
    if (answer?.fits === "wontFitGraphics") {
      const choice = await ask({
        text: wontFitQuestion(now?.fineFacts?.apple ?? apple),
        cancel: "Cancel",
        choices: [{ label: "Load anyway", value: "load", tone: "primary" }],
        busy: false,
      });
      return choice === "load";
    }
    return true;
  }

  function took(next: ModelLoadInfo) {
    setInfo(next);
    setDraft(next.overrides);
    clearModelFitCache();
    onSaved?.(next);
  }

  /** Saves the draft when it changed; resolves with the model's info, or null after an error. */
  async function save(): Promise<ModelLoadInfo | null> {
    if (!info || !draft) return null;
    if (!dirty) return info;
    const prevFasterOn = toggleOn(info.overrides.fasterReplies, info.defaults.fasterReplies);
    const nextFasterOn = toggleOn(draft.fasterReplies, info.defaults.fasterReplies);
    try {
      const next = await ipc.setModelLoadSettings(path, draft);
      took(next);
      if (
        !prevFasterOn &&
        nextFasterOn &&
        next.speedupOffer &&
        !next.speedupPath &&
        !next.speedupUnreadable &&
        next.modelId != null
      ) {
        try {
          await ipc.downloadSpeedupFile(next.modelId);
        } catch (err) {
          setError(toErrorInfo(err));
        }
      }
      return next;
    } catch (err) {
      setError(toErrorInfo(err));
      return null;
    }
  }

  async function run(doing: string, action: () => Promise<void>) {
    setWorking(doing);
    setError(null);
    try {
      await action();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setWorking(null);
    }
  }

  const onSave = () =>
    run("Saving…", async () => {
      if (await save()) setSaved(true);
    });

  const onReset = () =>
    run("Going back to the defaults…", async () => {
      took(await ipc.resetModelLoadSettings(path));
      setSaved(false);
    });

  const onForgetSpeedup = () =>
    run("Updating speed-up file…", async () => {
      if (!info || info.modelId == null) return;
      await ipc.forgetUnreadableSpeedupFile(info.modelId);
      const refreshed = await ipc.modelLoadInfo(path);
      if (dirty) {
        // Unsaved choices stay; their preview was read with the old speed-up state.
        setInfo(refreshed);
        setPreview(null);
        clearModelFitCache();
        onSaved?.(refreshed);
      } else {
        took(refreshed);
      }
      if (loaded && toggleOn(refreshed.overrides.fasterReplies, refreshed.defaults.fasterReplies)) {
        const state = useApp.getState();
        void reloadModel(state.runtime, false).catch((err) => state.showError(toErrorInfo(err)));
      }
    });

  const onApply = async () => {
    if (needsRestart && !(await loadAnyway())) return;
    await run(dirty ? "Saving…" : "Restarting the model…", async () => {
      const next = await save();
      if (!next) return;
      // The backend says whether the loaded copy now differs from these settings; when it
      // does not, a restart would change nothing (and must not say it did).
      if (!next.olderSettingsLoaded) {
        setSaved(true);
        return;
      }
      const state = useApp.getState();
      // The question (when the model is busy) shows over the panel; the panel closes once
      // it is answered, and stays open after Cancel.
      void reloadModel(state.runtime, false, onClose).catch((err) => state.showError(toErrorInfo(err)));
    });
  };

  const onLoad = async () => {
    if (!(await loadAnyway())) return;
    await run(dirty ? "Saving…" : "Loading the model…", async () => {
      if (!(await save())) return;
      // pickModel asks first when the loaded model is busy, and closes the panel once the
      // chat has the model.
      await useApp.getState().pickModel(`local:${path}`, { onChatSet: onClose });
    });
  };

  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content className="fixed top-1/2 left-1/2 flex max-h-[88vh] w-[34rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface shadow-pop">
          <div className="dialog-bar flex items-start justify-between gap-3 rounded-t-2xl px-5 py-3">
            <div className="min-w-0">
              <Dialog.Title className="text-title">Settings for this model</Dialog.Title>
              <Dialog.Description
                className="truncate text-xs text-fg-muted"
                title={visiblePath(path)} // title: shows the whole cut-off name
              >
                <bdi dir="ltr">{visiblePath(name)}</bdi>
              </Dialog.Description>
            </div>
            <Dialog.Close aria-label="Close" className={`-mr-1.5 ${DIALOG_CLOSE}`}>
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <div className="min-h-0 flex-1 space-y-4 overflow-y-auto fade-foot px-5 pt-4 pb-7">
            {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
            {!info && !unread && (
              <div className="space-y-5">
                <p className="text-sm text-fg-muted">Reading the model file…</p>
                {[0, 1, 2].map((k) => (
                  <div key={k} aria-hidden className="space-y-2">
                    <Skeleton className="h-3.5 w-40" />
                    <Skeleton className="h-8 w-full" />
                    <Skeleton className="h-3 w-4/5" />
                  </div>
                ))}
              </div>
            )}
            {cantOpen && info && <CantOpenBox architecture={info.architecture ?? null} why={info.cantOpenWhy} />}
            {facts && draft && !cantOpen && (
              <Controls
                info={facts}
                draft={draft}
                dirty={dirty}
                apple={apple}
                local={isLocal}
                disabled={working !== null}
                onChange={change}
                onForgetSpeedup={() => void onForgetSpeedup()}
                picture={picture}
                measuring={measuring}
                measuredMark={measuredMark}
                fineOpen={fineOpen}
                onFineToggle={setFineOpen}
              />
            )}
          </div>
          {info && draft && !cantOpen && (
            <div className="groove space-y-2 px-5 py-3">
              {loaded && info.olderSettingsLoaded && (
                <p className="text-xs text-warning">Settings changed. Restart the model to use them.</p>
              )}
              {working !== null && (
                <p className="text-xs text-fg-muted" role="status">
                  {working}
                </p>
              )}
              {working === null && saved && !dirty && (
                <p className="text-xs text-fg-muted" role="status">
                  Saved.{" "}
                  {!loaded
                    ? "They are used every time this model loads."
                    : info.olderSettingsLoaded
                      ? "They are used from the next restart."
                      : "They are used from the next reply."}
                </p>
              )}
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => void onReset()}
                  disabled={working !== null || (same(info.overrides, ALL_DEFAULT) && same(draft, ALL_DEFAULT))}
                  className={`${LINK_BUTTON} -ml-2 disabled:no-underline`}
                >
                  Reset to defaults
                </button>
                <div className="flex-1" />
                <button
                  type="button"
                  onClick={() => void onSave()}
                  disabled={working !== null || !dirty}
                  className={`${CARD_BUTTON} py-1.5`}
                >
                  Save
                </button>
                {loaded ? (
                  <Tip
                    content={
                      needsRestart
                        ? undefined
                        : dirty
                          ? "This change needs no restart. Save keeps it."
                          : "The model already uses these settings."
                    }
                  >
                    <button
                      type="button"
                      onClick={() => void onApply()}
                      disabled={working !== null || !needsRestart}
                      className={`${PRIMARY_BUTTON} py-1.5`}
                    >
                      Apply and restart
                    </button>
                  </Tip>
                ) : (
                  <button
                    type="button"
                    onClick={() => void onLoad()}
                    disabled={working !== null}
                    className={`${PRIMARY_BUTTON} py-1.5`}
                  >
                    Load with these settings
                  </button>
                )}
              </div>
            </div>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/**
 * The panel's settings, in plain words, each "Same as default (…)" until changed. `info`
 * holds the facts for the choices on screen (`model_load_info` with the unsaved choices
 * once it answered), so the fit marks, the too-large line and what Automatic would pick
 * follow a change before it is saved.
 */
function Controls(props: {
  info: ModelLoadInfo;
  draft: ModelLoadSettings;
  /** The choices on screen are not saved yet. */
  dirty: boolean;
  apple: boolean;
  /** Local model file (endpoint models do not get "How it answers"). */
  local: boolean;
  /** While a command runs, nothing can be changed. */
  disabled: boolean;
  onChange: (patch: Partial<ModelLoadSettings>) => void;
  /** [0.6.0 D1.5] Forgets an unreadable speed-up file stamp and reloads if needed. */
  onForgetSpeedup: () => void;
  /** Item 6: the latest picture for the choices on screen (the measurement when there is one). */
  picture: OffloadPreview | null;
  /** Exact figures are being worked out for the choices on screen. */
  measuring: boolean;
  /** The measurement's mark for the selected choices, which replaces their estimated marks. */
  measuredMark: Verdict | null;
  fineOpen: boolean;
  onFineToggle: (open: boolean) => void;
}) {
  const {
    info,
    draft,
    dirty,
    apple,
    local,
    disabled,
    onChange,
    onForgetSpeedup,
    picture,
    measuring,
    measuredMark,
    fineOpen,
    onFineToggle,
  } = props;
  const d = info.defaults;
  const runtimeSplit = useApp((s) => s.runtime?.split ?? null);
  // A backend without item 6 sends no `fineFacts`; Fine control then stays hidden.
  const fineFacts = info.fineFacts ?? null;
  const appleGraphics = fineFacts?.apple ?? apple;
  const fine: FineSettings = draft.fine ?? FINE_AUTO;
  const gpuNow = gpuOf(draft.gpu, d.gpu);
  const gpuOff = gpuNow === "off";
  const saveMemoryOn = toggleOn(draft.saveMemory, d.saveMemory);
  // The measurement's mark replaces the estimated marks of the selected choices (4.1).
  const markOf = (fit: Verdict, selected: boolean): Verdict => (selected && measuredMark !== null ? measuredMark : fit);

  // How much it can remember.
  const autoDefault = defaultIsAuto(info);
  const contextOptions: Option[] = [
    { value: "default", label: sameAs(autoDefault ? "Automatic" : tokensWithWords(d.ctx)) },
    ...info.contextOptions.map((o) => {
      const fit = markOf(o.fit, sameSize(o.choice, info.resolved.ctxChoice));
      return o.choice === "auto"
        ? {
            value: "auto",
            label: o.tokens > 0 ? `Automatic: ${tokensWithWords(o.tokens)} · ${FIT_WORDS[fit]}` : "Automatic: too large for this computer",
          }
        : { value: `fixed:${o.choice.fixed}`, label: `${tokensWithWords(o.choice.fixed)} · ${FIT_WORDS[fit]}` };
    }),
  ];
  const contextNow = contextValue(draft.context);
  if (!contextOptions.some((o) => o.value === contextNow) && typeof draft.context === "object") {
    contextOptions.push({ value: contextNow, label: tokensWithWords(draft.context.fixed) });
  }
  if (!contextOptions.some((o) => o.value === "auto")) contextOptions.splice(1, 0, { value: "auto", label: "Automatic" });
  const usesAuto = draft.context === "auto" || (draft.context === "default" && autoDefault);
  const autoOption = info.contextOptions.find((o) => o.choice === "auto");
  // What Automatic chose for the loaded copy while it uses the settings on screen (D2b),
  // else what it would choose with them now.
  const autoTokens =
    !dirty && info.loaded && !info.olderSettingsLoaded && info.autoCtx ? info.autoCtx : (autoOption?.tokens ?? 0);

  // Use the graphics card: only when there is one. A placement chosen in Fine control is
  // one more, selected option ("Custom: …"), unless the graphics card is not used at all
  // (item 6, 6.3); choosing any other option goes back to the plain placement.
  const showGpu = info.devices.length > 0;
  const custom = hasCustomPlacement(draft.fine) && !gpuOff;
  const gpuOptions: Option[] = [
    { value: "default", label: sameAs(GPU_USE_WORDS[d.gpu]) },
    ...info.gpuOptions.map((o) => ({
      value: o.gpu,
      label: `${GPU_USE_WORDS[o.gpu]} · ${FIT_WORDS[markOf(o.fit, !custom && o.gpu === info.resolved.gpu)]}`,
    })),
  ];
  if (custom) {
    gpuOptions.push({
      value: "custom",
      label: customPlacementWords(typeof fine.layers === "object" ? fine.layers.count : null, fineFacts?.units ?? null),
      disabled: true,
    });
  }
  const pickGpu = (v: string) =>
    onChange(
      hasCustomPlacement(draft.fine)
        ? { gpu: v as GpuChoice, fine: { ...fine, layers: "auto", experts: "auto" } }
        : { gpu: v as GpuChoice },
    );
  // The one warning line (4.1): too large first, then the picture's own warning.
  const warning = info.tooLarge
    ? TOO_LARGE_LINE
    : picture
      ? pictureWarning(picture, { apple: appleGraphics, saveMemory: saveMemoryOn })
      : null;

  const toggle = (on: boolean): Option[] => [
    { value: "default", label: sameAs(onOff(on)) },
    { value: "on", label: "On" },
    { value: "off", label: "Off" },
  ];

  // [0.6.0 D1.5] Faster replies with an `mtp-*.gguf` speed-up file.
  const hasUsableSpeedup = Boolean(info.speedupPath && !info.speedupUnreadable);
  const hasOfferedSpeedup = Boolean(info.speedupOffer && !info.speedupPath && !info.speedupUnreadable);
  const fasterHelp = hasUsableSpeedup || hasOfferedSpeedup ? SPEEDUP_WORDS.helpWithFile : HELP.fasterReplies;
  const speedupBytes = info.speedupBytes ?? 0;
  const fasterWith = info.measuredSpeed?.fasterRepliesWith ?? null;
  const fasterWithout = info.measuredSpeed?.fasterRepliesWithout ?? null;

  // More options: which graphics card (more than one, or one chosen that is gone now), how long it may think (thinking models).
  const gone = (c: DeviceChoice) => typeof c === "object" && !info.devices.some((x) => x.name === c.named);
  const showDevice = info.devices.length > 1 || gone(draft.device) || gone(info.overrides.device);
  const defaultDevice =
    d.device === null
      ? "Automatic"
      : (() => {
          const found = info.devices.find((x) => x.name === d.device);
          return found ? visiblePath(deviceLabel({ ...found, recommended: false })) : "a graphics card that is not connected now";
        })();
  const deviceOptions: Option[] = [
    { value: "default", label: sameAs(defaultDevice) },
    { value: "auto", label: "Automatic" },
    ...info.devices.map((x) => ({ value: `named:${x.name}`, label: visiblePath(deviceLabel(x)) })),
  ];
  const deviceNow = deviceValue(draft.device);
  if (!deviceOptions.some((o) => o.value === deviceNow)) {
    deviceOptions.push({ value: deviceNow, label: "A graphics card that is not connected now" });
  }
  const thinkingOptions: Option[] = [
    { value: "default", label: sameAs(d.thinkingLimit === "noLimit" ? "no limit" : THINKING_WORDS[d.thinkingLimit]) },
    ...(["noLimit", "short", "medium", "long"] as const).map((t) => ({ value: t, label: THINKING_WORDS[t] })),
  ];
  const more = showDevice || info.thinking || local;
  const sampling = draft.sampling;
  const sliderTemp =
    sampling?.temperature ?? info.inEffect?.temperature ?? info.recommended?.temperature ?? 0.8;
  const hasSamplingChoice = !samplingIsDefault(sampling);
  const inUseLine =
    sampling?.temperature !== undefined
      ? ANSWER_STYLE.yourChoice(sampling.temperature)
      : info.inEffect?.from === "profile"
        ? ANSWER_STYLE.fromProfile(info.inEffect.temperature)
        : info.inEffect?.from === "model"
          ? ANSWER_STYLE.fromModel(info.inEffect.temperature)
          : ANSWER_STYLE.notSet;

  return (
    <div className="space-y-4">
      {warning && (
        <p
          className={
            "enter rounded-xl border px-3.5 py-2.5 text-sm " +
            (info.tooLarge || picture?.fits === "wontFitAtAll"
              ? "border-danger/40 bg-danger/5 text-danger"
              : "border-warning/40 bg-warning/5 text-warning")
          }
          role="alert"
        >
          {warning}
        </p>
      )}
      <Field
        id="model-context"
        label="How much it can remember"
        value={contextNow}
        options={contextOptions}
        disabled={disabled}
        onChange={(v) => onChange({ context: contextChoice(v) })}
        help={
          <>
            <p>{HELP.context}</p>
            {usesAuto && !info.tooLarge && autoTokens > 0 && <p className="text-fg">{automaticResult(autoTokens)}</p>}
            {info.trainedCtx !== null && <p>The most this model can remember is {tokensWithWords(info.trainedCtx)}.</p>}
            {d.upgradeNote !== undefined && draft.context === "default" && <p className="text-fg">{upgradeNoteWords(d.upgradeNote)}</p>}
          </>
        }
      />
      {showGpu && (
        <Field
          id="model-gpu"
          label={gpuLabel(apple)}
          value={custom ? "custom" : draft.gpu}
          options={gpuOptions}
          disabled={disabled}
          onChange={pickGpu}
          help={<p>{custom ? CUSTOM_PLACEMENT_HELP : gpuHelp(apple)}</p>}
        />
      )}
      {local && (
        <SplitLoadSettingsCard
          loaded={info.loaded}
          split={runtimeSplit}
          onRestart={() => {
            const state = useApp.getState();
            void reloadModel(state.runtime, false).catch((err) => state.showError(toErrorInfo(err)));
          }}
        />
      )}
      <Field
        id="model-save-memory"
        label="Save memory"
        value={draft.saveMemory}
        options={toggle(d.saveMemory)}
        disabled={disabled}
        onChange={(v) => onChange({ saveMemory: v as Toggle })}
        help={<p>{HELP.saveMemory}</p>}
      />
      <Field
        id="model-keep-in-memory"
        label="Keep the model in memory"
        value={draft.keepInMemory}
        options={toggle(d.keepInMemory)}
        disabled={disabled}
        onChange={(v) => onChange({ keepInMemory: v as Toggle })}
        help={<p>{HELP.keepInMemory}</p>}
      />
      <Field
        id="model-faster-replies"
        label={FASTER_REPLIES_LABEL}
        value={draft.fasterReplies}
        options={toggle(d.fasterReplies)}
        disabled={disabled}
        onChange={(v) => onChange({ fasterReplies: v as Toggle })}
        help={
          <>
            <p>{fasterHelp}</p>
            {hasOfferedSpeedup && info.speedupOffer && (
              <p data-speedup-download-size>{SPEEDUP_WORDS.downloadSize(formatBytes(info.speedupOffer.size))}</p>
            )}
            {hasUsableSpeedup && speedupBytes > 0 && (
              <p data-speedup-memory-size>{SPEEDUP_WORDS.memorySize(formatBytes(speedupBytes))}</p>
            )}
            {fasterWith !== null && fasterWithout !== null && (
              <p data-speedup-compare className="text-fg">
                {SPEEDUP_WORDS.speedCompare(fasterWith, fasterWithout)}
              </p>
            )}
            {info.speedupUnreadable && (
              <div
                data-speedup-unreadable
                className="mt-1.5 flex flex-wrap items-center justify-between gap-2 rounded-md border border-warning/40 bg-warning/5 px-2.5 py-1.5 text-warning"
              >
                <span>{SPEEDUP_WORDS.unreadableNotice}</span>
                {info.modelId != null && (
                  <button
                    type="button"
                    disabled={disabled}
                    onClick={onForgetSpeedup}
                    className="shrink-0 font-medium underline hover:opacity-80 disabled:opacity-40"
                  >
                    {SPEEDUP_WORDS.useAgain}
                  </button>
                )}
              </div>
            )}
          </>
        }
      />
      {picture && (
        <OffloadPicture
          picture={picture}
          measuring={measuring}
          fineOpen={fineOpen}
          apple={appleGraphics}
          mac={apple || appleGraphics}
        />
      )}
      {more && (
        <details className="group/fold slab rounded-xl px-4 py-3">
          <summary className={`flex w-fit cursor-pointer list-none items-center gap-1.5 rounded-md text-sm font-medium select-none [&::-webkit-details-marker]:hidden ${FOCUS_RING}`}>
            <ChevronRight size={14} aria-hidden className="shrink-0 text-fg-muted transition-transform group-open/fold:rotate-90" />
            More options
          </summary>
          <div className="mt-3 space-y-4">
            {showDevice && (
              <Field
                id="model-device"
                label="Which graphics card"
                value={deviceNow}
                options={deviceOptions}
                disabled={disabled}
                onChange={(v) => onChange({ device: deviceChoice(v) })}
              />
            )}
            {info.thinking && (
              <Field
                id="model-thinking"
                label="How long it may think"
                value={draft.thinkingLimit}
                options={thinkingOptions}
                disabled={disabled}
                onChange={(v) => onChange({ thinkingLimit: v as ThinkingChoice })}
                help={<p>{HELP.thinking}</p>}
              />
            )}
            {local && (
              <Field
                id="model-chat-format"
                label={CHAT_FORMAT.label}
                value={chatFormatValue(draft.chatFormat)}
                options={[
                  { value: "automatic", label: CHAT_FORMAT.automatic },
                  ...(info.chatFormats ?? []).map((name) => ({ value: `builtin:${name}`, label: name })),
                ]}
                disabled={disabled}
                onChange={(v) => onChange({ chatFormat: chatFormatChoice(v) })}
                help={<p>{CHAT_FORMAT.hint}</p>}
              />
            )}
            {local && (
              <div className="space-y-3 border-t border-border pt-3">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-sm font-medium">{ANSWER_STYLE.heading}</span>
                  <button
                    type="button"
                    disabled={disabled || !hasSamplingChoice}
                    onClick={() => onChange({ sampling: undefined })}
                    className={`${LINK_BUTTON} -ml-2 disabled:no-underline`}
                  >
                    {ANSWER_STYLE.reset}
                  </button>
                </div>
                <div className="space-y-1">
                  <label htmlFor="model-answer-style" className="sr-only">
                    {ANSWER_STYLE.sliderLabel}
                  </label>
                  <input
                    id="model-answer-style"
                    type="range"
                    min={0}
                    max={1.5}
                    step={0.1}
                    value={sliderTemp}
                    disabled={disabled}
                    onChange={(e) => {
                      const next = Math.round(Number(e.target.value) * 10) / 10;
                      onChange({ sampling: { ...sampling, temperature: next } });
                    }}
                    className="w-full accent-accent disabled:opacity-60"
                  />
                  <div className="flex justify-between text-xs text-fg-muted">
                    <span>{ANSWER_STYLE.precise}</span>
                    <span>{ANSWER_STYLE.creative}</span>
                  </div>
                  <div className="space-y-0.5 text-xs text-fg-muted">
                    <p>{inUseLine}</p>
                    {info.recommended?.from === "maker" && (
                      <p>{ANSWER_STYLE.fromMaker(info.recommended.temperature)}</p>
                    )}
                  </div>
                </div>
                <SwitchField
                  label={ANSWER_STYLE.avoidRepeating}
                  description={ANSWER_STYLE.avoidRepeatingHint}
                  checked={sampling?.avoidRepeating === true}
                  disabled={disabled}
                  onChange={(v) => onChange({ sampling: { ...sampling, avoidRepeating: v } })}
                />
              </div>
            )}
          </div>
        </details>
      )}
      {fineFacts && (
        <FineControl
          facts={fineFacts}
          fine={fine}
          gpuOff={gpuOff}
          gpu={gpuNow}
          saveMemory={saveMemoryOn}
          picture={picture}
          open={fineOpen}
          onToggle={onFineToggle}
          disabled={disabled}
          onChange={(next) => onChange({ fine: next })}
        />
      )}
    </div>
  );
}

// ---- Hosts ----------------------------------------------------------------------------------

const OPEN_EVENT = "app:open-model-settings";

/** Opens the settings panel of a model file (the chat's model list, the runtime indicator, a chat error). */
export function openModelSettings(path: string): void {
  window.dispatchEvent(new CustomEvent(OPEN_EVENT, { detail: path }));
}

/** Shows the panel asked for with `openModelSettings`. Mounted once, with the chat. */
export function ModelSettingsHost() {
  const [path, setPath] = useState<string | null>(null);
  useEffect(() => {
    const onOpen = (event: Event) => {
      const detail: unknown = (event as CustomEvent<unknown>).detail;
      if (typeof detail === "string" && detail.length > 0) setPath(detail);
    };
    window.addEventListener(OPEN_EVENT, onOpen);
    return () => window.removeEventListener(OPEN_EVENT, onOpen);
  }, []);
  return path ? <ModelSettings key={path} path={path} onClose={() => setPath(null)} /> : null;
}

/**
 * [1.1.0 V5] The focus goes back while the Enter that answered can still be held, and its repeats
 * would press the button that asked again. Repeats of Enter and Space press nothing until the key
 * is let go, a new press of one of them (which works), or the window losing the focus (no keyup
 * comes then). Returns what ends it early.
 */
function ignoreHeldKeys(): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    if (e.type === "keydown" && e.repeat) e.preventDefault();
    else end();
  };
  const end = () => {
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("keyup", onKey, true);
    window.removeEventListener("blur", end);
  };
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("keyup", onKey, true);
  window.addEventListener("blur", end);
  return end;
}

/**
 * [1.1.0 V5] A question has no button of its own that opened it, so the focus fell to the page
 * as it closed. Gives it back to what had it when the question opened, or to the button of the
 * menu it was asked from (the menu hands the focus back a moment after it closes, which can be
 * once the question is open), unless the answer itself put the focus somewhere.
 */
function useFocusBack(): (e: Event) => void {
  const back = useRef<HTMLElement | null>(null);
  /** A question was answered and its dialog has not handed the focus on yet. */
  const closing = useRef(false);
  /** Ends `ignoreHeldKeys` while it is on. */
  const stopIgnoring = useRef<(() => void) | null>(null);
  useEffect(() => {
    const unsubscribe = useQuestion.subscribe((now, before) => {
      if (before.question && !now.question) closing.current = true;
      // A question that follows straight on another keeps the first one's place to go back to.
      if (!now.question || before.question || closing.current) return;
      const at = document.activeElement;
      back.current = at instanceof HTMLElement && at !== document.body && !at.closest('[role="menu"]') ? at : null;
    });
    // The menu's hand-back while the question is open is turned away by the question's focus
    // trap before the button has the focus, so it is read where the focus was going.
    const note = (at: EventTarget | null) => {
      if (useQuestion.getState().question && at instanceof HTMLElement && at.getAttribute("aria-haspopup") === "menu") {
        back.current = at;
      }
    };
    const going = (e: FocusEvent) => note(e.relatedTarget);
    const came = (e: FocusEvent) => note(e.target);
    document.addEventListener("focusout", going, true);
    document.addEventListener("focusin", came, true);
    return () => {
      unsubscribe();
      document.removeEventListener("focusout", going, true);
      document.removeEventListener("focusin", came, true);
      stopIgnoring.current?.();
    };
  }, []);
  return useCallback((e: Event) => {
    closing.current = false;
    const to = back.current;
    if (to?.isConnected && (!document.activeElement || document.activeElement === document.body)) {
      e.preventDefault();
      focusQuietly(to);
      stopIgnoring.current?.();
      stopIgnoring.current = ignoreHeldKeys();
    }
  }, []);
}

/**
 * Shows the questions of `store/modelChange` (D3, Too large). Mounted once with the chat,
 * and on the first-run screen. While the D3 question is open it re-asks what uses the
 * model every 1.5 seconds, so the question names what is running now.
 */
export function QuestionHost() {
  const question = useQuestion((s) => s.question);
  useEffect(() => registerQuestionHost(), []);
  const focusBack = useFocusBack();
  const id = question?.id ?? null;
  const watch = question?.busy ?? false;
  const change = question?.change;
  useEffect(() => {
    if (id === null || !watch) return;
    const timer = window.setInterval(() => {
      if (document.visibilityState !== "visible") return;
      ipc
        .modelBusy()
        .then((busy) => {
          const text = busyQuestion(busy, change);
          if (text) updateQuestionText(id, text);
        })
        .catch(() => undefined);
    }, 1500);
    return () => window.clearInterval(timer);
  }, [id, watch, change]);
  if (!question) return null;
  const last = question.choices.length - 1;
  return (
    <AlertDialog.Root open onOpenChange={(o) => !o && answerQuestion(question.id, null)}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="dialog-overlay fixed inset-0" />
        <AlertDialog.Content
          aria-describedby={undefined}
          onCloseAutoFocus={focusBack}
          // [1.1.0 V5] A key still held from what asked the question (Enter on a row of the model
          // menu) would answer it with its repeats.
          onKeyDown={(e) => {
            if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
          }}
          className="fixed top-1/2 left-1/2 w-[28rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-pop"
        >
          <AlertDialog.Title className="mb-4 text-sm font-medium">{question.text}</AlertDialog.Title>
          <div className="flex flex-wrap justify-end gap-2">
            <AlertDialog.Cancel className={`${CARD_BUTTON} py-1.5`}>
              {question.cancel}
            </AlertDialog.Cancel>
            {question.choices.map((c, i) => (
              <button
                key={c.value}
                type="button"
                onClick={() => answerQuestion(question.id, c.value)}
                className={
                  "rounded-lg px-3 py-1.5 text-sm " +
                  (c.tone === "danger"
                    ? "bg-danger text-danger-fg hover:bg-danger-hover"
                    : c.tone === "primary" || i === last
                      ? "btn-primary font-medium"
                      : "raised")
                }
              >
                {c.label}
              </button>
            ))}
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
