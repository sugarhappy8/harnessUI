import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { ArrowDownToLine, ChevronDown, CircleAlert, Clapperboard, Info, MessageSquare, RotateCcw } from "lucide-react";
import clsx from "clsx";
import type { ErrorInfo } from "../../lib/types";
import {
  engineDownloadWords,
  MAKE_BIGGER,
  SETUP,
  STUDIO_ACTIONS,
  STUDIO_CARD,
  STUDIO_CHAT_LINK,
  STUDIO_DOCK,
  STUDIO_FORMING,
  STUDIO_PRICE,
  STUDIO_QUEUE,
  STUDIO_REMIX,
} from "../../lib/words";
import { toErrorInfo, useApp } from "../../store/app";
import { switchModel } from "../../store/modelChange";
import { useRemix } from "../../store/remix";
import { isUpscaleRun, listedModel, useStudio, type StudioState } from "../../store/studio";
import { IconTile } from "../light/IconTile";
import { Reveal } from "../light/Reveal";
import * as api from "./api";
import { COST_TONE_CLASS, costTone, formatUsd } from "./cost";
import { etaText, timeWords } from "./eta";
import { cardTileStyle, ResultTile, resultsOf } from "./results";
import { settingsParts } from "./settingsLine";
import { CARD_BUTTON, GHOST_BUTTON, PANEL_BUTTON, HUNG_CARD, RUN_CARD } from "./styles";
import { Developing } from "./Developing";
import type { Run, RunError } from "./types";
import { Working } from "./Working";

export { localLine } from "./Working";

// A run's card in Studio's stream (0.1.0 Task B8; design Wireframe 3, local addendum Wireframe
// L4): the prompt; the settings line (model, where it ran, its settings, then the estimate and
// the cost for a cloud run, or "free" and the time for a local one); the status line with a
// timer and the progress (for a local run its stage, step and time left, `localLine`); what a
// local run waits for or how it runs (beside the chat model, on the processor, the chat model
// unloaded to make room, an out-of-memory retry, no progress for 10 minutes); why it ended, with
// the charge line the backend recorded for a cloud run; and the card's buttons: Cancel, Stop or
// Stop watching while it works, *Get it anyway* and *Check again* for a video (never a create),
// the engine's or a damaged model's download, Edit prompt after a refusal (which is never
// retried), and Again. Task B9: its results as tiles (each opens the viewer, each with its
// star) and Reuse, which fills the prompt box from the run and never starts it. Task B11: Send to
// chat on a finished card with one picture (with several, the viewer sends the one wanted; a
// video is never sent). Esc never cancels a card. The card follows the run's newest state in
// the store. The settings line is built in settingsLine.ts, the status line of a run still
// working in Working.tsx. Since 0.2.0 Task U9 (design 10.4) the card leads with its pictures,
// each at its own shape up to 320 px; the prompt is its heading, with the cost or time at its
// right, and the model and settings one quiet line under it; progress is a thin bar over one
// status line; and a run that failed says so in an inline alert holding its message, next step
// and actions (a run stopped on purpose, quietly, in the same place).

/** The parts of the queue strip, in its order. */
const QUEUE_ORDER = ["making", "waiting", "done", "stopped", "failed"] as const;
type QueueState = (typeof QUEUE_ORDER)[number];

/** The finished runs the usual time is taken from. */
const USUAL_OF_LAST = 10;

/** Where a run stands in the queue strip; a refused run counts as failed, a video no longer
 *  checked as waiting. */
function queueState(run: Run): QueueState {
  switch (run.status) {
    case "queued":
      return "waiting";
    case "waiting":
      return run.watching ? "making" : "waiting";
    case "sending":
    case "running":
    case "downloading":
      return "making";
    case "done":
      return "done";
    case "cancelled":
    case "interrupted":
      return "stopped";
    case "failed":
    case "blocked":
      return "failed";
  }
}

/** The queue strip: `runs` by state, "1 making · 1 waiting · 3 done · 1 stopped"; a state with
 *  none is left out (an empty string for none at all). */
export function queueSummary(runs: Run[]): string {
  const counts: Record<QueueState, number> = { making: 0, waiting: 0, done: 0, stopped: 0, failed: 0 };
  for (const run of runs) counts[queueState(run)] += 1;
  return QUEUE_ORDER.filter((state) => counts[state] > 0)
    .map((state) => STUDIO_QUEUE[state](counts[state]))
    .join(STUDIO_CARD.joiner);
}

/** A finished run's time, in seconds, with when it finished; `null` for a run not finished. */
function finishedTime(run: Run): { at: number; seconds: number } | null {
  return run.status === "done" && run.startedAt !== null && run.finishedAt !== null
    ? { at: run.finishedAt, seconds: (run.finishedAt - run.startedAt) / 1000 }
    : null;
}

/** The median, in seconds, of the last 10 of `finished` (by when they finished); `null` for
 *  none. */
function usualOf(finished: { at: number; seconds: number }[]): number | null {
  const times = [...finished]
    .sort((a, b) => b.at - a.at)
    .slice(0, USUAL_OF_LAST)
    .map((f) => f.seconds)
    .sort((a, b) => a - b);
  if (times.length === 0) return null;
  const mid = Math.floor(times.length / 2);
  return times.length % 2 === 1 ? (times[mid] ?? null) : ((times[mid - 1] ?? 0) + (times[mid] ?? 0)) / 2;
}

/** How long model `model`'s runs usually take, in seconds: the median of its last 10 finished
 *  runs (by when they finished); `null` before one finished. */
export function usualSeconds(runs: Run[], model: string): number | null {
  return usualOf(runs.flatMap((r) => (r.model === model ? (finishedTime(r) ?? []) : [])));
}

/** `usualSeconds` of every model with a finished run among `runs`, worked out in one pass. */
function usualTimes(runs: Run[]): Map<string, number> {
  const byModel = new Map<string, { at: number; seconds: number }[]>();
  for (const run of runs) {
    const time = finishedTime(run);
    if (!time) continue;
    const finished = byModel.get(run.model);
    if (finished) finished.push(time);
    else byModel.set(run.model, [time]);
  }
  const times = new Map<string, number>();
  for (const [model, finished] of byModel) {
    const usual = usualOf(finished);
    if (usual !== null) times.set(model, usual);
  }
  return times;
}

/** Whether `run` is still working: queued, sending, running, downloading, or a video Studio is
 *  still following. */
function isWorking(run: Run): boolean {
  return (
    run.status === "queued" ||
    run.status === "sending" ||
    run.status === "running" ||
    run.status === "downloading" ||
    (run.status === "waiting" && run.watching)
  );
}

/** *Get it anyway*: only for a cloud video whose company job is known, stopped or failed (a
 *  picture, or a video stopped before it got a job id, has nothing to get). */
function canGetAnyway(run: Run): boolean {
  return (
    run.runsOn === "cloud" &&
    run.kind === "video" &&
    run.remoteId !== null &&
    (run.status === "cancelled" || run.status === "failed")
  );
}

/** Each run the store knows of once, at its newest state: the live runs, then the newest runs
 *  and the gallery's. */
function knownRuns(s: Pick<StudioState, "live" | "recentRuns" | "runs">): Run[] {
  const byId = new Map<string, Run>();
  for (const run of [...Object.values(s.live), ...s.recentRuns, ...s.runs]) if (!byId.has(run.id)) byId.set(run.id, run);
  return [...byId.values()];
}

/** The store's runs `usualTimesOf` last worked from, and what it found. */
let usualMemo: {
  live: StudioState["live"];
  recentRuns: Run[];
  runs: Run[];
  times: ReadonlyMap<string, number>;
} | null = null;

/** How long each model's runs usually take, in seconds, from every run the store knows of. A
 *  selector every video card shares: it is worked out again only when the store's runs change
 *  (not on each card, nor on an update of something else), however many cards ask. */
export function usualTimesOf(s: Pick<StudioState, "live" | "recentRuns" | "runs">): ReadonlyMap<string, number> {
  const memo = usualMemo;
  if (memo && memo.live === s.live && memo.recentRuns === s.recentRuns && memo.runs === s.runs) return memo.times;
  const times = usualTimes(knownRuns(s));
  usualMemo = { live: s.live, recentRuns: s.recentRuns, runs: s.runs, times };
  return times;
}

/** The figure at the end of the settings line: a cloud run's estimate, then what it cost; a
 *  local run's time here while it waits, then how long it took. */
function figureOf(run: Run): { text: string; tone: string } | null {
  if (run.runsOn === "local") {
    if (run.status === "queued") {
      const time = etaText(run.eta);
      return time ? { text: time, tone: "text-fg-muted" } : null;
    }
    if (run.status !== "done") return null;
    const took =
      run.local?.elapsedMs ?? (run.finishedAt !== null && run.startedAt !== null ? run.finishedAt - run.startedAt : null);
    return took === null ? null : { text: STUDIO_CARD.took(timeWords(took)), tone: "text-fg-muted" };
  }
  if (run.status === "done") {
    return run.costUsd === null
      ? { text: STUDIO_PRICE.unknown, tone: COST_TONE_CLASS.unknown }
      : { text: formatUsd(run.costUsd), tone: COST_TONE_CLASS[costTone(run.costUsd)] };
  }
  if (isWorking(run) && run.estimateUsd !== null) {
    return { text: STUDIO_DOCK.estimate(formatUsd(run.estimateUsd)), tone: COST_TONE_CLASS[costTone(run.estimateUsd)] };
  }
  return null;
}

/** Whether an ended cloud run was charged, as the backend recorded it, with the company's
 *  request id: "Not charged · request req_8f2". `null` for a local run, which is free. */
function chargeLine(run: Run): string | null {
  const error = run.error;
  if (run.runsOn !== "cloud" || !error) return null;
  const charged =
    error.charged === false
      ? STUDIO_CARD.notCharged
      : error.charged === true
        ? STUDIO_CARD.charged(run.costUsd === null ? null : formatUsd(run.costUsd))
        : STUDIO_CARD.mayBeCharged;
  return error.requestId ? `${charged}${STUDIO_CARD.joiner}${STUDIO_CARD.request(error.requestId)}` : charged;
}

/** The time now, again each second while `active`. */
function useNow(active: boolean): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [active]);
  return now;
}

const LINK = "shrink-0 text-xs underline hover:text-fg disabled:opacity-60";

/** A finished card's action, under its caption: quiet, its icon and words. */
const CARD_ACTION = `${GHOST_BUTTON} first:-ml-2`;

/** Why a run ended, with its next step, the charge line and its details when asked for, then
 *  the card's actions (`children`): an alert when it failed or was refused, else said quietly
 *  (stopped, or cut off by the app closing). */
function EndNote(props: {
  failed: boolean;
  /** It ended while the card was watched. */
  now: boolean;
  error: RunError;
  charge: string | null;
  detailsOpen: boolean;
  children: ReactNode;
}) {
  const { failed, error } = props;
  return (
    <div
      role={failed ? "alert" : "status"}
      className="flex items-start gap-3"
    >
      <IconTile
        icon={failed ? CircleAlert : Info}
        size="sm"
        tone={failed ? "danger" : "plain"}
        className={props.now ? "pop-on" : ""}
      />
      <div className="flex min-w-0 flex-1 flex-col gap-1 pt-1.5">
        <p className="text-sm font-medium break-words">{error.message}</p>
        {error.nextStep && <p className="text-sm break-words text-fg-muted">{error.nextStep}</p>}
        {props.charge && <p className="text-meta">{props.charge}</p>}
        {error.details && (
          <Reveal open={props.detailsOpen}>
            <pre className="mt-1 max-h-40 overflow-y-auto rounded-md border border-border bg-surface p-2 text-xs break-words whitespace-pre-wrap text-fg-muted">
              {error.details}
            </pre>
          </Reveal>
        )}
        {props.children}
      </div>
    </div>
  );
}

/** [0.7.0 C9] Shows the picture forming while a local run runs (`previewVersion > 0`).
 *  Fetches at most once every 500 ms; holds two frames at most and revokes every older one. */
function FormingPreview(props: { runId: string; version: number }) {
  const { runId, version } = props;
  // The newest frame, and the one it comes in over, so the picture never blinks between two.
  const [frames, setFrames] = useState<readonly string[]>([]);
  const lastAt = useRef(0);
  const held = useRef<string[]>([]);

  useEffect(() => {
    let alive = true;
    const wait = Math.max(0, 500 - (Date.now() - lastAt.current));
    const timer = window.setTimeout(() => {
      if (!alive) return;
      lastAt.current = Date.now();
      api
        .studioRunPreview(runId)
        .then((buf) => {
          if (!alive) return;
          const next = URL.createObjectURL(new Blob([buf], { type: "image/png" }));
          held.current.push(next);
          while (held.current.length > 2) URL.revokeObjectURL(held.current.shift() ?? "");
          setFrames([...held.current]);
        })
        .catch(() => {
          // Preview disappears once the run ends or if a frame is mid-write; ignore quietly.
        });
    }, wait);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [runId, version]);

  useEffect(() => {
    return () => {
      for (const url of held.current) URL.revokeObjectURL(url);
      held.current = [];
    };
  }, []);

  return frames.map((url, i) => {
    const newest = i === frames.length - 1;
    return (
      <img
        key={url}
        data-forming-preview={newest || undefined}
        src={url}
        alt={newest ? STUDIO_FORMING.alt : ""}
        className="enter-fade absolute inset-0 size-full object-cover"
      />
    );
  });
}

/** One run's card. */
export function RunCard(props: { run: Run }) {
  const run = useStudio((s) => s.live[props.run.id] ?? s.runs.find((r) => r.id === props.run.id)) ?? props.run;
  const local = run.runsOn === "local";
  const model = useStudio((s) =>
    listedModel(local ? "thisComputer" : { endpoint: run.providerId ?? -1 }, run.model, s.local, s.endpoints),
  );
  const engine = useStudio((s) => s.local?.engine ?? null);
  const loras = useStudio((s) => s.loras);
  // A set-up the person chose, which Studio never matched to the model.
  const untested = useStudio(
    (s) => local && (s.local?.installed.find((m) => m.model.id === run.model)?.untested ?? false),
  );
  const headingId = useId();
  const usual = useStudio((s) =>
    run.kind === "video" && !local ? (usualTimesOf(s).get(run.model) ?? null) : null,
  );
  const unloaded = run.local?.unloadedChat ?? null;
  const chatLoaded = useApp(
    (s) =>
      unloaded !== null &&
      s.runtime?.modelPath === unloaded &&
      (s.runtime.state === "ready" || s.runtime.state === "starting"),
  );
  const working = isWorking(run);
  const [sawWork] = useState(working);
  const now = useNow(working && run.status !== "queued");
  // An action on its way (its buttons wait), and why the last one failed: every action on the
  // card, the status line's (Working's answer to "Unload the chat model?") too, runs through
  // `perform` and is said at the card's foot with its next step.
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ErrorInfo | null>(null);
  // *Download again* on its way: its download started, or the files were checked at once.
  const [repairing, setRepairing] = useState<"downloading" | "checked" | null>(null);
  // *Load it again* on its way.
  const [loadingChat, setLoadingChat] = useState(false);
  const [detailsOpen, setDetailsOpen] = useState(false);
  // *Keep waiting* puts the stall line away until the run stalls again.
  const stalled = run.local?.stalled ?? false;
  const [keepWaiting, setKeepWaiting] = useState(false);
  const [wasStalled, setWasStalled] = useState(stalled);
  if (stalled !== wasStalled) {
    setWasStalled(stalled);
    if (!stalled) setKeepWaiting(false);
  }

  const perform = (action: () => Promise<void>) => {
    setBusy(true);
    setFailure(null);
    action().then(
      () => setBusy(false),
      (e: unknown) => {
        setBusy(false);
        setFailure(toErrorInfo(e));
      },
    );
  };
  const store = useStudio.getState;
  // *Load it again*: the chat model loads as it was (the open chat keeps its own model); a
  // failure is said on the card with its next step.
  const loadAgain = (path: string) => {
    setLoadingChat(true);
    perform(async () => {
      try {
        await switchModel(useApp.getState().runtime, path);
      } finally {
        setLoadingChat(false);
      }
    });
  };
  const cancel = () => perform(() => store().cancel(run.id));
  const fetchAnyway = () => perform(() => store().fetchAnyway(run.id));
  const again = () => perform(() => store().again(run));
  const reuse = () => {
    const refused = store().reuse(run, true);
    setFailure(refused === null ? null : { code: "studio_reuse", message: refused, nextStep: "", details: "" });
    if (refused === null) window.dispatchEvent(new Event("app:focus-studio-prompt"));
  };
  const editPrompt = () => {
    store().setPrompt(run.kind, run.prompt);
    window.dispatchEvent(new Event("app:focus-studio-prompt"));
  };

  const isUpscale = isUpscaleRun(run);
  const upscaleScale = typeof run.params.scale === "number" ? run.params.scale : 2;
  const settings = isUpscale
    ? MAKE_BIGGER.runLine(run.modelLabel, upscaleScale)
    : [run.modelLabel, local ? STUDIO_CARD.here : run.providerName, ...settingsParts(run, model, loras)].join(
        STUDIO_CARD.joiner,
      );
  const figure = figureOf(run);
  const error = run.error;
  // A waiting video has not ended: Studio follows it, will follow it again, or stopped checking
  // after its 30 minutes (stale).
  const ended = !working && run.status !== "done" && run.status !== "waiting";
  const charge = chargeLine(run);
  const pct = run.progress === null ? null : Math.round(Math.min(1, Math.max(0, run.progress)) * 100);
  const engineMissing = local && run.status === "failed" && error?.code === "studio_engine_missing";
  const offerEngine = engineMissing && (engine?.state === "notInstalled" || engine?.state === "partial");
  const fileBad = local && run.status === "failed" && error?.code === "studio_model_file_bad";
  // Send to chat: the card's one picture; Add to Remix: one picture or video output.
  const forChat = run.kind === "image" && run.status === "done" && run.outputs.length === 1 ? run.outputs[0] : null;
  const forRemix = run.status === "done" && run.outputs.length === 1 ? run.outputs[0] : null;
  const previewVersion = run.status === "running" ? (run.local?.previewVersion ?? 0) : 0;

  // Being made: its frames hang where the pictures will.
  const making = working && run.status !== "queued" && run.outputs.length === 0;

  const failed = run.status === "failed" || run.status === "blocked";
  // The card's actions once it is done or has ended: in the alert that says why it ended, else
  // under the caption.
  const inNote = ended && error !== null;
  const actionClass = inNote ? PANEL_BUTTON : CARD_ACTION;
  const actions = !working && run.status !== "waiting" && (
    <div className={clsx("flex flex-wrap items-center gap-2", inNote && "mt-1.5")}>
      {offerEngine && engine && (
        <button
          type="button"
          className={actionClass}
          title={engine.licenseName}
          disabled={busy}
          onClick={() => perform(() => store().downloadEngine())}
        >
          {engineDownloadWords(engine.downloadBytes, engine.licenseName)}
        </button>
      )}
      {fileBad && repairing === null && (
        <button
          type="button"
          className={actionClass}
          disabled={busy}
          onClick={() =>
            perform(async () => {
              const group = await store().repairLocal(run.model);
              setRepairing(group === null ? "checked" : "downloading");
            })
          }
        >
          {STUDIO_ACTIONS.downloadAgain}
        </button>
      )}
      {canGetAnyway(run) && (
        <button type="button" className={actionClass} disabled={busy} onClick={fetchAnyway}>
          {STUDIO_CARD.getAnyway}
        </button>
      )}
      {run.status === "blocked" ? (
        <button type="button" className={actionClass} onClick={editPrompt}>
          {STUDIO_CARD.editPrompt}
        </button>
      ) : (
        <button type="button" className={actionClass} disabled={busy} onClick={again}>
          <RotateCcw size={14} aria-hidden />
          {local && ended ? STUDIO_CARD.runAgain : STUDIO_CARD.again}
        </button>
      )}
      {/* A Make bigger run was made by an upscaler, from no prompt or settings of the composer's. */}
      {!isUpscale && (
        <button type="button" className={actionClass} onClick={reuse}>
          <ArrowDownToLine size={14} aria-hidden />
          {STUDIO_CARD.reuse}
        </button>
      )}
      {forChat && (
        <button
          type="button"
          className={actionClass}
          disabled={busy}
          onClick={() => perform(() => store().sendToChat(forChat))}
        >
          <MessageSquare size={14} aria-hidden />
          {STUDIO_CHAT_LINK.sendToChat}
        </button>
      )}
      {forRemix && (
        <button
          type="button"
          className={actionClass}
          disabled={busy}
          onClick={() => perform(() => useRemix.getState().addStudioOutputToRemix(run, forRemix))}
        >
          <Clapperboard size={14} aria-hidden />
          {STUDIO_REMIX.addToRemix}
        </button>
      )}
      {ended && error?.details && (
        <button
          type="button"
          className={`${GHOST_BUTTON} aria-expanded:text-fg`}
          aria-expanded={detailsOpen}
          onClick={() => setDetailsOpen((open) => !open)}
        >
          {STUDIO_CARD.details}
          <ChevronDown size={14} aria-hidden className={clsx("transition-transform", detailsOpen && "rotate-180")} />
        </button>
      )}
    </div>
  );

  return (
    <article data-run-card={run.id} aria-labelledby={run.prompt ? headingId : undefined} className={(run.outputs.length > 0 || making) && !inNote ? HUNG_CARD : RUN_CARD}>
      {run.outputs.length > 0 ? (
        <div data-run-pictures className="flex flex-wrap gap-2">
          {resultsOf(run).map((output) => (
            <ResultTile
              key={output.id}
              run={run}
              output={output}
              onOpen={(id) => store().openViewer(id)}
              onStar={() => perform(() => store().star(output.id, !output.starred))}
              style={cardTileStyle(run, output)}
              // Made while the card was watched: it arrives out of the light.
              className={sawWork ? "exposed max-w-full" : "max-w-full"}
            />
          ))}
        </div>
      ) : making ? (
        <Developing
          run={run}
          pct={pct}
          forming={previewVersion > 0 && <FormingPreview runId={run.id} version={previewVersion} />}
        />
      ) : null}
      <div className="flex min-w-0 flex-col gap-0.5">
        {/* The prompt, and at its right what the run cost or how long it took. */}
        <div className="flex items-baseline gap-3">
          {run.prompt && (
            <h3 id={headingId} className="line-clamp-3 min-w-0 flex-1 text-section break-words">
              {run.prompt}
            </h3>
          )}
          {figure && (
            <span data-run-figure className={`ml-auto shrink-0 text-sm tabular-nums ${figure.tone}`}>
              {figure.text}
            </span>
          )}
        </div>
        <p data-settings-line className="text-meta break-words">
          <span>{settings}</span>
          {untested && (
            <>
              {STUDIO_CARD.joiner}
              <span className="text-warning">{SETUP.untested}</span>
            </>
          )}
          {local && (
            <>
              {STUDIO_CARD.joiner}
              <span>{STUDIO_PRICE.free}</span>
            </>
          )}
        </p>
      </div>

      {working && <Working run={run} now={now} usual={usual} busy={busy} perform={perform} onCancel={cancel} />}
      {run.status === "waiting" &&
        !run.watching &&
        (run.stale ? (
          <div className="flex flex-wrap items-center gap-2 text-sm">
            <p>{STUDIO_CARD.stillNotReady}</p>
            <button type="button" className={CARD_BUTTON} disabled={busy} onClick={fetchAnyway}>
              {STUDIO_CARD.checkAgain}
            </button>
          </div>
        ) : (
          // Not followed yet (read from the saved runs before its watch resumes): it just waits.
          <p className="text-sm text-fg-muted">{STUDIO_CARD.queued(null)}</p>
        ))}

      {local && working && (
        <>
          {run.local?.alongside && <p className="text-meta">{STUDIO_CARD.alongside}</p>}
          {run.local?.onProcessor && <p className="text-meta">{STUDIO_CARD.onProcessor}</p>}
          {run.local?.retrying && <p className="text-xs text-warning">{STUDIO_CARD.retrying}</p>}
          {stalled && !keepWaiting && (
            <div className="flex flex-wrap items-center gap-2 text-xs text-warning">
              <p>{STUDIO_CARD.stalled}</p>
              <button type="button" className={LINK} onClick={() => setKeepWaiting(true)}>
                {STUDIO_CARD.keepWaiting}
              </button>
            </div>
          )}
        </>
      )}
      {unloaded !== null && !chatLoaded && (
        <div className="flex flex-wrap items-center gap-2 text-xs text-fg-muted">
          <p>{STUDIO_CARD.unloaded}</p>
          {loadingChat ? (
            <p role="status">{STUDIO_CARD.loadingChat}</p>
          ) : (
            <button type="button" className={LINK} disabled={busy} onClick={() => loadAgain(unloaded)}>
              {STUDIO_CARD.loadAgain}
            </button>
          )}
        </div>
      )}

      {inNote ? (
        <EndNote failed={failed} now={sawWork} error={error} charge={charge} detailsOpen={detailsOpen}>
          {actions}
        </EndNote>
      ) : (
        actions
      )}
      {engineMissing && engine?.state === "downloading" && <p className="text-meta">{STUDIO_CARD.engineDownloading}</p>}
      {fileBad && repairing !== null && (
        <p className="text-meta">{repairing === "downloading" ? STUDIO_CARD.repairing : STUDIO_CARD.repairedNow}</p>
      )}
      {failure && (
        <div className="text-xs" role="alert">
          <p className="text-danger">{failure.message}</p>
          {failure.nextStep && <p className="text-fg-muted">{failure.nextStep}</p>}
        </div>
      )}
    </article>
  );
}
