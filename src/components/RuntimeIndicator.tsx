import { useEffect, useRef, type KeyboardEvent, type ReactNode } from "react";
import { DropdownMenu, Popover } from "radix-ui";
import { Ellipsis, Gauge, Loader2, RotateCcw, Settings2, PowerOff } from "lucide-react";
import * as ipc from "../lib/ipc";
import type { LoadStage, ModelBusy, ModelOption, RuntimeStatus, ShareStatus } from "../lib/types";
import {
  adjustmentWords,
  backendWords,
  CANT_OPEN,
  cantOpenReason,
  CONNECT,
  HEADER,
  IDLE_UNLOAD_WORDS,
  loadStageWords,
  readyLineParts,
  retryCanWork,
  SLOW_WORDS,
  slowSpeedWords,
  STUDIO_CHAT_WAIT,
  stepDownAction,
  waitingWords,
} from "../lib/words";
import { usePageVisible, usePoll } from "../lib/usePoll";
import { formatBytes } from "../lib/format";
import { toErrorInfo, useApp } from "../store/app";
import { useConnect } from "../store/connect";
import { runtimeModelText } from "../lib/modelName";
import {
  changeWaits,
  holdsModel,
  reloadModel,
  switchingTo,
  switchModel,
  unloadModel,
  useRestartNote,
  useWaiting,
} from "../store/modelChange";
import { useStudio } from "../store/studio";
import { openVoiceModels } from "../lib/openVoice";
import { visiblePath } from "./FolderChip";
import { ModelSettingsHost, openModelSettings, QuestionHost } from "./ModelSettings";
import { FOCUS_RING, HEADER_CONTROL } from "./ui/styles";
import { Meter } from "./light/Meter";
import { Progress } from "./light/Progress";
import { Tip } from "./ui/Tip";

/** What a note's one button does ([0.0.7 P2] "installed": Models → Installed, for the image file). */
export type NoteAction = "reload" | "apply" | "settings" | "installed";

export interface RuntimeNote {
  text: string;
  action: NoteAction | null;
}

const ACTION_LABEL: Record<NoteAction, string> = {
  reload: "Reload",
  apply: "Apply and restart",
  settings: "Model settings…",
  installed: "Learn more",
};

/**
 * What the loaded model's state needs to say (D1, D2c, D4 slow states), most important
 * first, each with its reason and at most one action.
 */
export function runtimeNotes(rt: RuntimeStatus, opts: { restarted: boolean; hasMessages: boolean }): RuntimeNote[] {
  const notes: RuntimeNote[] = [];
  const add = (text: string | null, action: NoteAction | null) => {
    if (text && !notes.some((n) => n.text === text)) notes.push({ text, action });
  };
  if (rt.settingsChanged) add("Settings changed. Restart the model to use them.", "apply");
  const adjustments = currentAdjustments(rt.adjustments);
  for (const a of adjustments) {
    add(adjustmentWords(a), adjustmentAction(a));
  }
  const gpu = rt.backend !== null && rt.backend !== "cpu";
  const partial = gpu && partOnProcessor(rt);
  if (partial && !adjustments.some((a) => a.kind === "retryingWithLessGpu")) add(SLOW_WORDS.partial, "settings");
  if (rt.slow && rt.speedTps !== null) add(slowSpeedWords(rt.speedTps), "settings");
  if (opts.restarted && opts.hasMessages) add(SLOW_WORDS.afterRestart, null);
  return notes;
}

/** The one action of an adjustment's note: what can help after it. */
function adjustmentAction(a: LoadStage): NoteAction | null {
  switch (a.kind) {
    case "steppingDown":
      return stepDownAction(a.reason);
    case "restarting":
      return null;
    // [0.0.7 P2] Models → Installed says why and offers another image file. Left out for
    // memory (the file is fine), Model settings can make room for it.
    case "retryingWithoutImageFile":
      return a.memory ? "settings" : "installed";
    default:
      return "settings";
  }
}

/** [0.0.7 P2] Opens Models on its Installed tab (App opens the dialog; ModelsDialog picks the tab). */
export function openInstalledModels() {
  window.dispatchEvent(new CustomEvent("app:open-models", { detail: "installed" }));
}

/** [0.3.0 F7] Opens the chat's model list (ModelPicker listens): the way out after a load that
 *  no second try can pass. */
export function chooseAnotherModel() {
  window.dispatchEvent(new Event("app:choose-model"));
}

/** Why a model did not load, as visible text, and whether a second try can pass. [0.3.0 F7] A file
 *  this version cannot open, or one the runner could not read, fails the same way every time
 *  (`dead`): no Try again. The reason is the sentence of the model's own page when the file's kind
 *  is the cause, else the error, else what the load had to change before it gave up. */
export function loadFailureOf(
  runtime: RuntimeStatus,
  cantOpen: Pick<ModelOption, "cantOpenWhy"> | null,
): { dead: boolean; unreadable: boolean; why: string | null } {
  const dead = cantOpen !== null || !retryCanWork(runtime.loadFailure);
  const unreadable = !cantOpen && runtime.loadFailure?.code === "model_file_invalid";
  const pageWords = cantOpen
    ? cantOpenReason(cantOpen.cantOpenWhy)
    : runtime.loadFailure?.code === "unknown_architecture"
      ? CANT_OPEN.title
      : unreadable
        ? CANT_OPEN.unreadable
        : null;
  const why =
    pageWords ||
    runtime.error?.message ||
    runtime.adjustments.map(adjustmentWords).find((t): t is string => t !== null) ||
    null;
  return { dead, unreadable, why };
}

/**
 * Whether part of the loaded model runs on the processor and the rest on the graphics card
 * (the "part on the processor" slow state). From where the model went (0.0.6 item 6, the
 * ready line's memory report) when it is known: fewer than all layers, or any expert parts,
 * on the processor, but never for a placement the user chose in Fine control (they chose
 * it) and never with nothing on the graphics card. Else from the layer counts.
 */
export function partOnProcessor(rt: RuntimeStatus): boolean {
  // A backend without item 6 sends no `placement` at all.
  const p = rt.placement ?? null;
  if (p) {
    if (p.custom || p.graphics === null) return false;
    // Only amounts known (`layersOnGraphics` null): part is on the processor after As much
    // as fits (the menu says "…, the rest on the processor"); All of it put every layer on the card.
    const fewer = p.layersOnGraphics === null ? p.layersAbout : p.units !== null && p.layersOnGraphics < p.units;
    return fewer || (p.expertLayersOnProcessor ?? 0) > 0;
  }
  return rt.offloadedLayers !== null && rt.totalLayers !== null && rt.offloadedLayers < rt.totalLayers;
}

/**
 * The adjustments of this load that still describe the running model, the step-down first:
 * after the whole chain (Save memory off, As much as fits, the processor) the header says
 * "Running on the processor because…", not the first retry. Only the last step-down says
 * where it runs now, and "part of the model runs on the processor" is dropped for a
 * backend the model has left. Save memory stays off for the rest of the load, so that note
 * stays.
 */
function currentAdjustments(adjustments: LoadStage[]): LoadStage[] {
  let last = -1;
  adjustments.forEach((a, i) => {
    if (a.kind === "steppingDown") last = i;
  });
  if (last < 0) return adjustments;
  const left = new Set(adjustments.flatMap((a) => (a.kind === "steppingDown" ? [a.from] : [])));
  const rest = adjustments.filter(
    (a, i) => i !== last && a.kind !== "steppingDown" && !(a.kind === "retryingWithLessGpu" && left.has(a.backend)),
  );
  return [adjustments[last] as LoadStage, ...rest];
}

/** The busy counts behind the waiting line: every 1.5 seconds. */
const busyDelay = () => 1500;
/** Sharing (for "Used by another app"): every 2 seconds while it is on, else every 10. */
const shareDelay = (last: ShareStatus | null) => (last && !last.enabled ? 10_000 : 2000);

const MENU_ITEM =
  "flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted";
/** The Model menu's button (the state's own words) and its list, wherever the menu is. */
const MENU_BUTTON =
  "flex max-w-full min-w-0 items-center gap-1 overflow-hidden rounded hover:text-fg hover:underline focus-visible:underline";
/** [0.3.0 C4] The Model menu's button in a chat whose own model is not loaded: a menu button at
 *  every width. The app's "more" mark (three dots, as Studio's menu) before the state's words, in
 *  a box 24 pixels high and at least as wide for the pointer, with a ground under the pointer
 *  and the one focus ring. In the narrowest header the words go and the mark stays, 24 by 24. */
const MORE_BUTTON =
  "flex h-6 max-w-full min-w-6 items-center gap-1 overflow-hidden rounded-md px-1 hover:bg-bg-muted hover:text-fg " +
  "@max-xl:size-6 @max-xl:justify-center @max-xl:px-0 " +
  FOCUS_RING;
/** The mark alone, in a box a pointer can hit. */
const QUIET_MORE_BUTTON =
  "flex h-6 min-w-6 shrink-0 items-center justify-center gap-1 overflow-hidden rounded-md hover:bg-bg-muted hover:text-fg " + FOCUS_RING;
/** [0.5.0 B2] The not-loaded line's one step, Load (or Choose another model): a real button
 *  in the header's control height, with a border and the surface, as Thinking's box. */
const LOAD_BUTTON = `${HEADER_CONTROL} border border-border bg-surface px-2.5`;
const MENU_LIST = "z-50 max-w-sm min-w-64 rounded-xl border border-border bg-surface p-1.5 shadow-pop";
/** [1.1.0 V5] An Enter or Space held down presses nothing on a Model menu's button or rows, or in
 *  the narrow header's popover: the press that opens the menu repeats on its first row (Reload, or
 *  Unload), one that picks a row repeats on the button the focus goes back to, and one on the status
 *  chip repeats on Load, which the popover gives the focus. A new press works at once. */
function ignoreRepeats(e: KeyboardEvent) {
  if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
}

/** [0.5.0 B1.1] What the compact status chip shows for the open chat's model. */
export type CompactStatusKind =
  | "ready"
  | "readyNote"
  | "loading"
  | "failed"
  | "cantOpen"
  | "notLoaded"
  | "unloading"
  | "waiting"
  | "endpoint";

export type CompactStatusDot = "amber" | "red" | "spinner" | null;

export interface CompactStatus {
  kind: CompactStatusKind;
  dot: CompactStatusDot;
  word: string | null;
  label: string;
}

/** [0.5.0 B1.1] Pure mapping from runtime/chat state to the compact status chip's dot, word and
 *  accessible name (`docs/dev/0.5.0/chat-design.md`, B1.1). */
export function compactStatus(input: {
  runtime: RuntimeStatus | null;
  modelRef: string | null;
  waiting: boolean;
  switchPath: string | null;
  cantOpen: boolean;
  hasNotes: boolean;
  hasExtra: boolean;
}): CompactStatus | null {
  const { runtime, modelRef, waiting, switchPath, cantOpen, hasNotes, hasExtra } = input;
  if (modelRef === null) return null;
  const s = HEADER.status;
  if (!modelRef.startsWith("local:")) {
    return hasExtra ? { kind: "endpoint", dot: null, word: null, label: s.memory } : null;
  }
  if (!runtime) return null;
  const chatPath = modelRef.slice(6);
  const mine = holdsModel(runtime, chatPath);
  const ready = mine && runtime.state === "ready";
  const switching = switchingTo(runtime, chatPath, switchPath);
  if (runtime.waitingForStudio === true && !ready) {
    return { kind: "waiting", dot: "amber", word: s.waiting, label: s.waiting };
  }
  const loading = mine ? runtime.state === "starting" : switching && !waiting;
  if (loading) {
    const pct = mine && runtime.progress !== null ? Math.round(runtime.progress * 100) : null;
    return { kind: "loading", dot: "spinner", word: s.loading(pct), label: s.loadingName(pct) };
  }
  if (mine && runtime.state === "failed") {
    return { kind: "failed", dot: "red", word: s.failed, label: s.failed };
  }
  if (mine && runtime.state === "stopping") {
    return { kind: "unloading", dot: "spinner", word: s.unloading, label: s.unloading };
  }
  // Waiting wins over ready, ready with a note, and not loaded.
  if (waiting) {
    return { kind: "waiting", dot: "amber", word: s.waiting, label: s.waiting };
  }
  if (ready) {
    return hasNotes
      ? { kind: "readyNote", dot: "amber", word: null, label: s.readyNote }
      : { kind: "ready", dot: null, word: null, label: s.ready };
  }
  if (cantOpen) {
    return { kind: "cantOpen", dot: "red", word: s.cantOpen, label: s.cantOpen };
  }
  return { kind: "notLoaded", dot: null, word: s.notLoaded, label: s.notLoaded };
}

/** [0.5.0 B1.1] What meter graphic the compact status chip draws from `used` and `nCtx`. */
export type ChipMeter =
  | { kind: "bar"; pct: number; tone: "bg-danger" | "bg-warning" | "bg-accent" }
  | { kind: "empty" }
  | { kind: "gauge" };

export function chipMeter(used: number | null, nCtx: number | null): ChipMeter {
  if (nCtx !== null && nCtx > 0) {
    if (used === null) return { kind: "empty" };
    const pct = Math.min(100, Math.round((used / nCtx) * 100));
    const tone = pct >= 90 ? "bg-danger" : pct >= 75 ? "bg-warning" : "bg-accent";
    return { kind: "bar", pct, tone };
  }
  return { kind: "gauge" };
}

/** [0.5.0 B1.1] Clears the post-restart note once a reply ends, even while the compact status
 *  popover (which mounts `Status`) is closed. */
function useClearRestartNoteAfterReply(): void {
  const generating = useApp((s) => s.generation !== null);
  const wasGenerating = useRef(generating);
  useEffect(() => {
    if (wasGenerating.current && !generating) useRestartNote.setState({ shown: false });
    wasGenerating.current = generating;
  }, [generating]);
}

/**
 * The local model's state in the chat header (0.0.6 D1, D3, D4): loading in plain words,
 * the ready line with a menu (Reload, Model settings…, Unload to free memory), the slow
 * states and step-downs as visible text with one action, and the D3 waiting line. It also
 * hosts the model settings panel and the D3 question for the whole chat window.
 * [0.3.0 F2] One local model is loaded at a time, and each chat remembers its own: loading,
 * ready and failed are shown only in a chat on that model. Any other local chat says
 * "Not loaded · Load", and Load loads its own; while another model is ready, the state's
 * words are a Model menu that can unload that model. A chat says its model loads from the
 * moment a switch to it is asked for, before the runtime does.
 */
export function RuntimeIndicator(props: {
  /** [0.5.0 B1.1] Compact header: renders one slim chip opening the full status in a popover. */
  compact?: boolean;
  /** [0.5.0 B3.1] Quiet not-loaded line while the ModelGate card shows above the message box. */
  quiet?: boolean;
  /** [0.5.0 B1.1] Extra content drawn inside the compact popover (context meter and speed). */
  extra?: ReactNode;
  /** [0.5.0 B1.1] Used tokens for the compact chip's meter bar. */
  used?: number | null;
  /** [0.5.0 B1.1] Context size for the compact chip's meter bar. */
  nCtx?: number | null;
  /** [0.5.0 B1.1] Tooltip for the chip's meter/gauge when `used` is known. */
  meterTitle?: string | null;
}) {
  useClearRestartNoteAfterReply();
  return (
    <>
      {props.compact ? (
        <StatusChip
          quiet={props.quiet}
          extra={props.extra}
          used={props.used ?? null}
          nCtx={props.nCtx ?? null}
          meterTitle={props.meterTitle ?? null}
        />
      ) : (
        <Status quiet={props.quiet} inBar />
      )}
      <ModelSettingsHost />
      <QuestionHost />
    </>
  );
}

/** [0.5.0 B1.1] Compact status chip: dot, optional short word, and mini bar or Gauge icon; opens a
 *  popover containing the full `Status` line plus `extra` (meter and speed). */
function StatusChip(props: {
  quiet?: boolean;
  extra?: ReactNode;
  used: number | null;
  nCtx: number | null;
  meterTitle: string | null;
}) {
  const runtime = useApp((s) => s.runtime);
  const detail = useApp((s) => s.detail);
  const waiting = useWaiting((s) => s.change);
  const switchPath = useWaiting((s) => s.path);
  const restarted = useRestartNote((s) => s.shown);
  const modelRef = detail?.chat.modelRef ?? null;
  const cantOpen = useApp((s) => s.modelOptions.some((o) => o.ref === modelRef && o.cantOpen === true));
  const isLocal = modelRef?.startsWith("local:") ?? false;
  const chatPath = isLocal && modelRef ? modelRef.slice(6) : null;
  const mine = chatPath !== null && holdsModel(runtime, chatPath);
  const ready = mine && runtime?.state === "ready";
  const hasNotes =
    ready && runtime !== null && runtimeNotes(runtime, { restarted, hasMessages: (detail?.messages.length ?? 0) > 0 }).length > 0;
  const status = compactStatus({
    runtime,
    modelRef,
    waiting: isLocal && changeWaits(runtime, waiting),
    switchPath,
    cantOpen,
    hasNotes,
    hasExtra: Boolean(props.extra),
  });
  if (!status) return null;
  // [0.5.0 B3.1] When quiet and not loaded, draw the quiet line (just the 24x24 Model menu dots
  // or nothing visible) inline in place of the "Not loaded" status chip; a waiting change keeps
  // the Waiting chip and passes `quiet` to its popover's Status.
  if (props.quiet && status.kind === "notLoaded") {
    return <Status quiet />;
  }
  const meter = chipMeter(props.used, props.nCtx);
  const showMeter = status.word === null || meter.kind === "bar";
  const tipTitle = props.meterTitle ?? status.label;

  return (
    <Popover.Root>
      <Tip content={tipTitle}>
        <Popover.Trigger asChild>
          <button
            type="button"
            data-header-status={status.kind}
            aria-label={status.label}
            className={`${HEADER_CONTROL} min-w-7 justify-center px-2`}
          >
            {status.dot === "amber" && <span aria-hidden className="size-2 shrink-0 rounded-full bg-warning" />}
            {/* Where the word just fits beside the model's name, the word alone. */}
            {status.dot === "red" && <span aria-hidden className="size-2 shrink-0 rounded-full bg-danger @min-[24rem]/header:@max-[30rem]/header:hidden" />}
            {status.dot === "spinner" && <Loader2 size={13} aria-hidden className="shrink-0 animate-spin text-fg-muted" />}
            {status.word !== null && (
              // The dot, its name and its tip say it in the narrowest chat beside the Panel, where a
              // percentage has room: the model's name needs the rest.
              <span className={`whitespace-nowrap ${status.word.endsWith("%") ? "" : "@max-[24rem]/header:hidden"}`}>{status.word}</span>
            )}
            {showMeter &&
              (meter.kind === "bar" ? (
                <span
                  data-chip-meter="bar"
                  data-known=""
                  aria-hidden
                  className={`meter w-12! ${status.word === null ? "" : "@max-[38rem]/header:hidden!"}`}
                >
                  <span className={`block h-full rounded-full ${meter.tone}`} style={{ width: `${meter.pct}%` }} />
                </span>
              ) : meter.kind === "empty" ? (
                // Nothing to show yet: a gauge before the bar says that it is one.
                <span data-chip-meter="empty" aria-hidden className="flex shrink-0 items-center gap-1.5 text-fg-muted">
                  <Gauge size={14} />
                  <Meter value={null} />
                </span>
              ) : (
                <Gauge data-chip-meter="gauge" size={14} aria-hidden className="shrink-0 text-fg-muted" />
              ))}
          </button>
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content
          align="start"
          sideOffset={6}
          aria-label={HEADER.status.title}
          className="enter z-50 rounded-xl border border-border bg-surface p-2 text-sm shadow-pop"
          onKeyDownCapture={ignoreRepeats}
        >
          <div className="@container w-[36rem] max-w-[calc(100vw-2rem)] space-y-2">
            {isLocal && <Status quiet={props.quiet} />}
            {props.extra}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

/**
 * 0.1.0 Studio: a chat model's load waits while a local Studio job holds the graphics card
 * (`waitingForStudio`), with *Stop Studio job* for the local run holding it when it is known.
 * [0.3.0 P1] Under the ready line it is one line, like the waiting line (`under`); in place of
 * the state it has two lines 16 pixels high, and *Stop Studio job* stays on the first, as a
 * note's action does. The sentence is whole in its tooltip.
 * [Task M1] Wrapped whole it would make the header 150 pixels high at 720 pixels wide, past the
 * one row of 52 it has, so it stays cut, and the keyboard reaches it: its tooltip is the app's own
 * (shown on hover and on focus, as PlaceMark's), which also describes it to a screen reader, and
 * its words are the whole sentence (the page only hides its end).
 */
function StudioWait(props: { onError: (err: unknown) => void; under: boolean }) {
  const holding = useStudio(
    (s) => Object.values(s.live).find((r) => r.runsOn === "local" && r.status === "running")?.id ?? null,
  );
  return (
    <div
      className={`flex max-w-[34rem] min-w-0 items-start gap-1.5 text-xs text-warning${props.under ? "" : " leading-4"}`}
      role="status"
    >
      <Tip content={STUDIO_CHAT_WAIT.waiting} side="bottom">
        <span tabIndex={0} className={`${props.under ? "truncate" : "line-clamp-2"} min-w-0 rounded-sm ${FOCUS_RING}`}>
          {STUDIO_CHAT_WAIT.waiting}
        </span>
      </Tip>
      {holding !== null && (
        <>
          <span aria-hidden>·</span>
          <button
            type="button"
            onClick={() => void useStudio.getState().cancel(holding).catch(props.onError)}
            className="shrink-0 underline hover:text-fg"
          >
            {STUDIO_CHAT_WAIT.stop}
          </button>
        </>
      )}
    </div>
  );
}

/** The least room of a state with a second line under it. In a header short of room the model's name
 *  keeps its 12 characters, and the line's end goes (its tooltip has it whole), never its button. */
const BAR_LINES = "min-w-[15rem] @max-[67rem]/header:min-w-[10.75rem] @max-[57rem]/header:min-w-[9.5rem]";

/** The D3 waiting line: a change waits for the loaded model to be free, and Cancel drops it. */
function WaitingLine(props: { words: string; onError: (err: unknown) => void }) {
  return (
    <div className="flex max-w-[34rem] min-w-0 items-center gap-1.5 text-xs text-warning" role="status">
      <Tip content={props.words} side="bottom">
        <span tabIndex={0} className={`truncate rounded-sm ${FOCUS_RING}`}>
          {props.words}
        </span>
      </Tip>
      <span aria-hidden>·</span>
      <button
        type="button"
        onClick={() => void ipc.cancelPendingReload().catch(props.onError)}
        className="shrink-0 underline hover:text-fg"
      >
        Cancel
      </button>
    </div>
  );
}

/** `inBar`: in the wide header itself, whose one row it may not make higher or push over: words
 *  over their one line are cut there (their tooltip has them whole), and the ready line is a menu
 *  button until the header has room for its words. Otherwise it stands in a popover of its own. */
function Status(props: { quiet?: boolean; inBar?: boolean } = {}) {
  const runtime = useApp((s) => s.runtime);
  const modelOptions = useApp((s) => s.modelOptions);
  const detail = useApp((s) => s.detail);
  const showError = useApp((s) => s.showError);
  const waiting = useWaiting((s) => s.change);
  const running = useWaiting((s) => s.kind);
  const switchPath = useWaiting((s) => s.path);
  const restarted = useRestartNote((s) => s.shown);
  const visible = usePageVisible();
  const modelRef = detail?.chat.modelRef ?? null;
  // [0.3.0 F7] This chat's model as the model list has it: dimmed there when this version
  // cannot open the file (its kind, a speech or picture model, an early layout).
  const cantOpen = useApp((s) => s.modelOptions.find((o) => o.ref === modelRef && o.cantOpen) ?? null);
  const isLocal = modelRef?.startsWith("local:") ?? false;
  const chatPath = isLocal && modelRef ? modelRef.slice(6) : null;
  // [0.3.0 F2] The state is the loaded model's: it is this chat's only when the model is.
  const mine = chatPath !== null && holdsModel(runtime, chatPath);
  const ready = mine && runtime?.state === "ready";
  // A change waits for the loaded model to be free: said in every local chat, with its Cancel.
  const waitingLine = isLocal && changeWaits(runtime, waiting);
  // A switch to this chat's model is on its way (a pick gives the chat its model, then asks
  // for the load): the runtime still holds another model, or none.
  const switching = chatPath !== null && switchingTo(runtime, chatPath, switchPath);

  // Polled only while a line needs them (no push event for these counts).
  const busy = usePoll<ModelBusy>(waitingLine && visible, ipc.modelBusy, busyDelay);
  const share = usePoll<ShareStatus>(ready && visible, ipc.shareStatus, shareDelay);
  const connectStatus = useConnect((s) => s.status);
  const usingComputers = connectStatus?.usingNow ?? [];

  if (!runtime || !isLocal) return null;
  const fail = (err: unknown) => showError(toErrorInfo(err));
  const reload = (force: boolean) => void reloadModel(useApp.getState().runtime, force).catch(fail);
  const settings = () => runtime.modelPath && openModelSettings(runtime.modelPath);
  const unload = () => void unloadModel(useApp.getState().runtime).catch(fail);
  // A load waits for a local Studio job: the line says so in place of the state of the model
  // loaded now, except this chat's own ready model's line (it still writes replies), which it
  // goes under.
  const studioWait = runtime.waitingForStudio === true;
  if (studioWait && !ready) {
    // [0.3.0 P1] The sentence's first line on the chip's centre line, as a failed load's (below).
    return (
      <div
        data-header-state="waiting-for-studio"
        data-lines-below
        className={`flex ${BAR_LINES} flex-1 flex-col justify-center text-xs`}
      >
        <StudioWait onError={fail} under={false} />
      </div>
    );
  }

  // This chat's model loads. [0.3.0 F2] Also from the moment a switch to it is asked for
  // until the app starts the load, with no stage or percentage yet. A switch that waits for
  // a reply says so instead (below); one to another chat's model changes nothing here.
  const loading = mine ? runtime.state === "starting" : switching && !waitingLine;
  if (loading) {
    const pct = mine && runtime.progress !== null ? Math.round(runtime.progress * 100) : null;
    const split = mine ? runtime.split ?? null : null;
    const splitLoadingText =
      split?.state === "connecting"
        ? CONNECT.splitConnecting(split.peerName)
        : split?.state === "active"
          ? CONNECT.splitLoading(split.localPercent ?? null, split.peerName, split.remotePercent ?? null)
          : null;
    const splitDetail =
      split?.state === "active" && split.localPercent != null && split.remotePercent != null
        ? CONNECT.splitActiveDetail(
            split.localPercent,
            split.localFreeBytes ? formatBytes(split.localFreeBytes) : null,
            split.peerName,
            split.remotePercent,
            split.remoteFreeBytes ? formatBytes(split.remoteFreeBytes) : null,
          )
        : split?.state === "active"
          ? CONNECT.splitActiveFitted(split.peerName)
          : null;
    const stage = splitLoadingText
      ? ` · ${splitLoadingText}`
      : mine && runtime.loadStage
        ? ` · ${loadStageWords(runtime.loadStage)}`
        : "";
    const end = pct !== null ? ` ${pct}%` : "…";
    const loadingTip = [`Loading model${stage}${end}`, splitDetail].filter(Boolean).join("\n");
    // [0.0.6 header-layout] The bar first, then the words on a row one line high: what does not
    // fit moves onto its hidden second line whole (the percentage, which the bar also shows,
    // then the stage), so "Loading model" is never cut.
    // The whole line is the tooltip. The line asks the header for the bar and "Loading model…"
    // only (`min-w`, a size container), and takes what the row has left.
    return (
      <Tip content={loadingTip}>
        <div
          data-header-state="loading"
          data-loading-line
          data-split-state={split?.state}
          tabIndex={0}
          className={`@container/loading enter-fade flex min-w-[10rem] flex-1 items-center gap-2 rounded-sm text-xs whitespace-nowrap text-fg-muted @max-[62rem]/header:min-w-[8rem] ${FOCUS_RING}`}
          aria-live="polite"
        >
          <span className="w-12 shrink-0 @max-[62rem]/header:w-6">
            <Progress value={pct === null ? null : pct / 100} />
          </span>
          <span className="flex h-4 min-w-0 flex-wrap items-center overflow-hidden leading-4">
            <span data-loading="start" className="shrink-0">
              Loading model
            </span>
            {stage && (
              <span data-loading="stage" className="whitespace-pre">
                {stage}
              </span>
            )}
            <span data-loading="progress" className="whitespace-pre">
              {end}
            </span>
          </span>
        </div>
      </Tip>
    );
  }

  if (mine && runtime.state === "ready") {
    const notes = runtimeNotes(runtime, { restarted, hasMessages: (detail?.messages.length ?? 0) > 0 });
    const top = notes[0] ?? null;
    const run = (action: NoteAction) =>
      action === "reload"
        ? reload(true)
        : action === "apply"
          ? reload(false)
          : action === "installed"
            ? openInstalledModels()
            : settings();
    // The ready line (D1) in a header that other parts crowd ([0.0.6 header-layout]). The
    // indicator is a size container that asks the header only for "About N words" (`min-w`;
    // the number alone in the narrowest header, more with a note under it) and takes what the
    // row has left; the header moves its buttons to a second row before it gives less. What it shows follows the room it gets,
    // in whole phrases, never cut inside a word: "Remembers about N words" with its reason, then
    // without the reason, then "About N words", then "N words". The reason, "· Used by another
    // app" and "· Change" sit on rows one line high that move what does not fit whole onto a
    // hidden second line ("· Change" goes first, then the reason). The whole line is always in
    // the menu and the tooltip, and "Change" is the menu's Model settings….
    const parts = runtime.nCtx ? readyLineParts(runtime.nCtx, runtime.ctxSource) : null;
    const full = parts ? parts.remembers + parts.reason : "Ready";
    const shared = share?.inUse ?? false;
    const usedByLines = usingComputers.map((u) => CONNECT.usedBy(u.name));
    const split = runtime.split ?? null;
    const splitActiveChip =
      split?.state === "active"
        ? CONNECT.splitActiveChip(split.peerName, split.localPercent ?? null, split.remotePercent ?? null)
        : null;
    const splitActiveDetail =
      split?.state === "active" && split.localPercent != null && split.remotePercent != null
        ? CONNECT.splitActiveDetail(
            split.localPercent,
            split.localFreeBytes ? formatBytes(split.localFreeBytes) : null,
            split.peerName,
            split.remotePercent,
            split.remoteFreeBytes ? formatBytes(split.remoteFreeBytes) : null,
          )
        : split?.state === "active"
          ? CONNECT.splitActiveFitted(split.peerName)
          : null;
    const splitFallbackLine =
      split?.state === "fallback" ? CONNECT.splitFallback(split.peerName, split.fallbackReason) : null;
    // [0.3.0 P1] The waiting line and Studio's wait are one line each.
    const waitLine = waitingLine || studioWait;
    const hasSplitRow = !studioWait && !waitingLine && !top && (splitActiveChip !== null || splitFallbackLine !== null);
    // Alone in the header it is its menu's button; in the widest ones with what it remembers.
    const menuOnly = props.inBar === true && !waitLine && !top && !hasSplitRow;
    const menuTip = [
      full,
      splitActiveDetail,
      splitFallbackLine,
      shared ? "Used by another app" : null,
      ...usedByLines,
      runtime.modelPath && visiblePath(runtime.modelPath),
    ]
      .filter(Boolean)
      .join("\n");
    const openMyComputers = () =>
      window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "myComputers" }));
    return (
      <div
        data-header-state="ready"
        // Two lines of small words at most: the name, the figures and the buttons beside it are
        // centred against them, and the header is as high with them as without.
        data-lines-below={top || waitLine || hasSplitRow ? true : undefined}
        className={
          "@container/ready enter-fade flex flex-col justify-center gap-0.5 text-xs leading-tight " +
          (waitLine || top || hasSplitRow
            ? // In the bar its width, not a basis: a size container has none of its own to count.
              props.inBar
                ? `${BAR_LINES} w-[19rem] shrink-[3] @min-[96rem]/header:w-[27rem]`
                : "min-w-[12rem]"
            : props.inBar
              ? "w-6 shrink-0 @min-[78rem]/header:w-[13.75rem] @min-[104rem]/header:w-[19rem]"
              : "min-w-[6.25rem] flex-1 @md:min-w-[9.5rem]")
        }
      >
        <div
          data-ready-line
          className={`flex ${menuOnly ? "h-6" : "h-4"} min-w-0 flex-wrap content-start items-center gap-x-1.5 overflow-hidden leading-4 whitespace-nowrap text-fg-muted`}
        >
          <DropdownMenu.Root>
            <Tip content={menuTip}>
              <DropdownMenu.Trigger asChild>
                <button type="button" aria-label="Model menu" onKeyDown={ignoreRepeats} className={menuOnly ? QUIET_MORE_BUTTON : MENU_BUTTON}>
                {menuOnly && <Ellipsis size={14} className="shrink-0 @min-[78rem]/header:hidden" aria-hidden />}
                {/* [0.3.0 C4] No dot of its own: the model chip beside the line has the green dot
                    while its model is ready, and two side by side said one thing twice. */}
                {menuOnly && <span className="hidden @min-[78rem]/header:inline">{parts?.remembers ?? full}</span>}
                {menuOnly ? null : parts ? (
                  <>
                    <span className="hidden h-4 min-w-0 flex-wrap items-center overflow-hidden leading-4 @min-[13.5rem]/ready:flex">
                      <span className="shrink-0" data-ready="remembers">
                        {parts.remembers}
                      </span>
                      {parts.reason && (
                        <span className="whitespace-pre" data-ready="reason">
                          {parts.reason}
                        </span>
                      )}
                    </span>
                    <span className="hidden @min-[9.5rem]/ready:inline @min-[13.5rem]/ready:hidden" data-ready="about">
                      {parts.about}
                    </span>
                    <span className="@min-[9.5rem]/ready:hidden" data-ready="words">
                      {parts.words}
                    </span>
                  </>
                ) : (
                  <span>{full}</span>
                )}
              </button>
              </DropdownMenu.Trigger>
            </Tip>
            <DropdownMenu.Portal>
              <DropdownMenu.Content align="start" sideOffset={4} className={MENU_LIST} onKeyDownCapture={ignoreRepeats}>
                <DropdownMenu.Label className="px-2.5 py-1 text-xs text-fg-muted">
                  <bdi dir="ltr">{visiblePath(runtimeModelText(runtime, modelOptions))}</bdi> · runs on{" "}
                  {backendWords(runtime.backend)}
                  <span className="block">{full}</span>
                  {splitActiveDetail && <span className="block text-accent">{splitActiveDetail}</span>}
                  {splitFallbackLine && <span className="block text-warning">{splitFallbackLine}</span>}
                  {shared && <span className="block text-accent">Used by another app</span>}
                  {usedByLines.map((line) => (
                    <span key={line} className="block text-accent">
                      {line}
                    </span>
                  ))}
                </DropdownMenu.Label>
                {notes.map((n) => (
                  <p key={n.text} className="px-2.5 py-1 text-xs text-warning">
                    {n.text}
                  </p>
                ))}
                <DropdownMenu.Separator className="my-1 h-px bg-border" />
                <DropdownMenu.Item className={MENU_ITEM} onSelect={() => reload(true)}>
                  <RotateCcw size={14} aria-hidden /> Reload
                </DropdownMenu.Item>
                <DropdownMenu.Item className={MENU_ITEM} onSelect={settings}>
                  <Settings2 size={14} aria-hidden /> Model settings…
                </DropdownMenu.Item>
                {(splitActiveChip || splitFallbackLine) && (
                  <DropdownMenu.Item className={MENU_ITEM} onSelect={openMyComputers}>
                    <Settings2 size={14} aria-hidden /> {CONNECT.splitOpenMyComputers}
                  </DropdownMenu.Item>
                )}
                <DropdownMenu.Item className={MENU_ITEM} onSelect={unload}>
                  <PowerOff size={14} aria-hidden /> Unload to free memory
                </DropdownMenu.Item>
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
          {shared && (
            <span className="flex items-center gap-1.5 text-accent">
              <span aria-hidden>·</span>Used by another app
            </span>
          )}
          {usedByLines.map((line) => (
            <span key={line} data-used-by-computer className="flex items-center gap-1.5 text-accent">
              <span aria-hidden>·</span>
              {line}
            </span>
          ))}
          {/* A pointer shortcut for the menu's Model settings…, which the keyboard and
              screen readers use (this one may sit on the clipped row). */}
          <span className={`items-center gap-1.5 ${menuOnly ? "hidden @min-[104rem]/header:flex" : "flex"}`} aria-hidden>
            <span>·</span>
            <button type="button" tabIndex={-1} onClick={settings} className="underline hover:text-fg">
              Change
            </button>
          </span>
        </div>
        {studioWait ? (
          <StudioWait onError={fail} under />
        ) : waitingLine ? (
          <WaitingLine words={waitingWords(waiting ?? running ?? "reload", busy)} onError={fail} />
        ) : top ? (
          <div className="flex max-w-[34rem] min-w-0 items-start gap-1.5 text-xs text-warning" role="status">
            <span
              className={`${props.inBar ? "line-clamp-1" : "line-clamp-2"} min-w-0`}
              title={top.text} // title: shows the whole cut-off name
            >
              {top.text}
            </span>
            {top.action && (
              <button type="button" onClick={() => run(top.action as NoteAction)} className="shrink-0 underline hover:text-fg">
                {ACTION_LABEL[top.action]}
              </button>
            )}
          </div>
        ) : splitActiveChip ? (
          <div className="flex min-w-0 items-center gap-1.5 text-xs text-accent">
            <Tip content={splitActiveDetail ?? splitActiveChip}>
              <span
                data-split-active-chip
                className="inline-flex shrink-0 items-center rounded-full border border-accent/25 bg-accent/10 px-2 py-0.5 font-medium"
              >
                {splitActiveChip}
              </span>
            </Tip>
            <button type="button" onClick={openMyComputers} className="shrink-0 text-fg-muted underline hover:text-fg">
              {CONNECT.splitPickerSetup}
            </button>
          </div>
        ) : (
          splitFallbackLine && (
            <div data-split-fallback className="flex max-w-[34rem] min-w-0 items-start gap-1.5 text-xs text-warning" role="status">
              <Tip content={splitFallbackLine}>
                <span className="line-clamp-1 min-w-0">
                  {splitFallbackLine}
                </span>
              </Tip>
              <button type="button" onClick={openMyComputers} className="shrink-0 underline hover:text-fg">
                {CONNECT.splitPickerSetup}
              </button>
            </div>
          )
        )}
      </div>
    );
  }

  if (mine && runtime.state === "failed") {
    if (props.quiet) {
      // The card above the message box says why and what to do (ModelGate.tsx).
      return (
        <span data-header-state="failed" className="shrink-0 text-xs whitespace-nowrap text-danger">
          Didn't load
        </span>
      );
    }
    const { dead, unreadable, why } = loadFailureOf(runtime, cantOpen);
    // [0.0.6 header-layout r2] Both actions always show, so the keyboard never lands on one that
    // cannot be seen: "Didn't load · Model settings…" on the first line (the line asks the header
    // for that much, `min-w`), and "Try again" after the reason on the second, the way a note's
    // action follows its words. The reason shows in two lines at most; its tooltip has it whole.
    // Two lines of small words at most (`data-lines-below`), centred in the bar beside the name.
    return (
      <div
        data-header-state="failed"
        data-lines-below
        className="flex min-w-[10.5rem] flex-1 flex-col justify-center gap-0.5 text-xs leading-tight"
      >
        <span data-failed-line className="flex min-h-4 min-w-0 items-center gap-x-1.5 whitespace-nowrap">
          <span className="shrink-0 text-danger">Didn't load</span>
          <span aria-hidden className="text-fg-muted">
            ·
          </span>
          <button type="button" onClick={settings} className="shrink-0 text-fg-muted underline hover:text-fg">
            Model settings…
          </button>
        </span>
        {(why || runtime.modelPath) && (
          <span className="flex max-w-[34rem] min-w-0 items-start gap-1.5 text-xs text-fg-muted">
            {why && (
              <span
                className={`${props.inBar ? "line-clamp-1" : "line-clamp-2"} min-w-0 wrap-anywhere`}
                role="status"
                // The short words stand for the failure's own long sentence: that is the tooltip.
                title={(unreadable && runtime.error?.message) || why} // title: shows the whole cut-off name
              >
                {why}
              </span>
            )}
            {runtime.modelPath && dead && cantOpen?.cantOpenWhy === "voice" && (
              <button type="button" onClick={openVoiceModels} className="shrink-0 underline hover:text-fg">
                {CANT_OPEN.openVoice}
              </button>
            )}
            {runtime.modelPath && dead && (
              <button type="button" onClick={chooseAnotherModel} className="shrink-0 underline hover:text-fg">
                {CANT_OPEN.chooseAnother}
              </button>
            )}
            {runtime.modelPath && !dead && (
              <button
                type="button"
                onClick={() => runtime.modelPath && void switchModel(runtime, runtime.modelPath).catch(fail)}
                className="shrink-0 underline hover:text-fg"
              >
                Try again
              </button>
            )}
          </span>
        )}
      </div>
    );
  }

  if (runtime.state === "stopping") {
    return <span className="text-xs whitespace-nowrap text-fg-muted">Unloading…</span>;
  }

  // Stopped: unloaded by the user, or never loaded since the app started. [0.3.0 F2] Or the
  // model that is loaded, is loading or failed to load is another chat's: this chat's own is
  // not loaded, and Load loads it. In the narrowest header, where the usage line's icons keep
  // their room (0.0.6 item 6), only "Load" shows, whole; the state is its tooltip (and the
  // message box's placeholder says it too).
  // [0.3.0 F7] A chat on a file the app refuses to load (the list dims it) says why in place of
  // the state, and Choose another model in place of Load, which could only be refused again.
  const unloaded = runtime.unloadedPath !== null;
  const idleMinutes =
    unloaded && runtime.unloadReason?.kind === "idle" ? runtime.unloadReason.minutes : null;
  const stateWords = cantOpen
    ? cantOpenReason(cantOpen.cantOpenWhy)
    : idleMinutes !== null
      ? IDLE_UNLOAD_WORDS.headerIdle(idleMinutes)
      : unloaded
        ? "Unloaded to free memory"
        : "Not loaded";
  const words =
    idleMinutes !== null && !cantOpen ? (
      <>
        <span className="truncate @max-xl:hidden">{stateWords}</span>
        <span className="hidden truncate @max-xl:inline">{IDLE_UNLOAD_WORDS.headerIdleShort(idleMinutes)}</span>
      </>
    ) : (
      <span className="truncate @max-xl:hidden">{stateWords}</span>
    );
  const quiet = props.quiet === true && !cantOpen;
  const modelState = cantOpen ? "cant-open" : "unloaded";
  const notLoaded = quiet ? (
    // [0.5.0 B3.1] While the not-loaded card shows above the box, the header goes quiet: keep
    // the data-model-state hook and sr-only words for screen readers and probes, and keep the 24x24 Model menu
    // dots when another model is ready so its memory can still be freed from here.
    <span
      data-header-quiet
      data-model-state={modelState}
      className="flex min-h-6 shrink-0 items-center gap-1.5 text-xs whitespace-nowrap text-fg-muted"
    >
      <span className="sr-only">{stateWords}</span>
      {runtime.state === "ready" && (
        <DropdownMenu.Root>
          <DropdownMenu.Trigger asChild>
            <button type="button" aria-label="Model menu" onKeyDown={ignoreRepeats} className={QUIET_MORE_BUTTON}>
              <Ellipsis size={14} className="shrink-0" aria-hidden />
            </button>
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content align="start" sideOffset={4} className={MENU_LIST} onKeyDownCapture={ignoreRepeats}>
              <DropdownMenu.Item className={MENU_ITEM} onSelect={unload}>
                <PowerOff size={14} aria-hidden />
                <span className="min-w-0 wrap-anywhere">
                  Unload <bdi dir="ltr">{visiblePath(runtimeModelText(runtime, modelOptions))}</bdi> to free memory
                </span>
              </DropdownMenu.Item>
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
      )}
    </span>
  ) : (
    // [0.3.0 C4] Never squeezed (`shrink-0`): the model's name beside it gives way first, so
    // the menu's button keeps its box and Load stays inside the header. [0.3.0 P1] As high as
    // the menu's button (`min-h-6`) with or without it, so a waiting line under it can put
    // this line's centre on the chip's.
    <span
      data-model-state={modelState}
      className="flex min-h-6 shrink-0 items-center gap-1.5 text-xs whitespace-nowrap text-fg-muted"
    >
      {runtime.state === "ready" ? (
        // Another chat's model is loaded and ready: its memory can be freed from here, as from
        // its own chat. The state's words are the Model menu's button, as on the ready line,
        // after the "more" mark that says it opens a menu. In the narrowest header the words go
        // and the mark stays, in a box a pointer can hit, so the menu can be reached at every
        // width. Reload and Model settings… are that model's, and stay in a chat on it.
        <DropdownMenu.Root>
          <DropdownMenu.Trigger asChild>
            <button type="button" aria-label="Model menu" onKeyDown={ignoreRepeats} className={MORE_BUTTON}>
              <Ellipsis size={14} className="shrink-0" aria-hidden />
              {words}
            </button>
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content align="start" sideOffset={4} className={MENU_LIST} onKeyDownCapture={ignoreRepeats}>
              <DropdownMenu.Item className={MENU_ITEM} onSelect={unload}>
                <PowerOff size={14} aria-hidden />
                <span className="min-w-0 wrap-anywhere">
                  Unload <bdi dir="ltr">{visiblePath(runtimeModelText(runtime, modelOptions))}</bdi> to free memory
                </span>
              </DropdownMenu.Item>
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
      ) : (
        words
      )}
      <span aria-hidden className={idleMinutes !== null && !cantOpen ? undefined : "@max-xl:hidden"}>
        ·
      </span>
      {/* 0.3.0 Voice: a voice model is got in Voice; the way there comes first. */}
      {cantOpen?.cantOpenWhy === "voice" && (
        <>
          <button type="button" onClick={openVoiceModels} className="underline hover:text-fg">
            {CANT_OPEN.openVoice}
          </button>
          <span aria-hidden>·</span>
        </>
      )}
      <button
        type="button"
        onClick={() => (cantOpen ? chooseAnotherModel() : chatPath && void useApp.getState().pickModel(`local:${chatPath}`))}
        className={LOAD_BUTTON}
      >
        {cantOpen ? CANT_OPEN.chooseAnother : "Load"}
      </button>
    </span>
  );
  if (!waitingLine) return notLoaded;
  // A change still waits for the model that is loaded (this chat picked its own while a reply
  // was being written): the waiting line and its Cancel stay in sight under the state.
  return (
    <div
      data-lines-below
      className={`flex ${BAR_LINES} flex-1 flex-col justify-center text-xs leading-tight`}
    >
      {notLoaded}
      <WaitingLine words={waitingWords(waiting ?? running ?? "reload", busy)} onError={fail} />
    </div>
  );
}
