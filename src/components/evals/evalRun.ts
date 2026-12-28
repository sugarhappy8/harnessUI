// The model check and the benchmark in progress. A run can take many minutes, and the Settings
// page that started it unmounts when another tab is chosen or Settings closes: kept here, the
// page still shows the run, and its End button, when it is opened again.
import { create } from "zustand";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo } from "../../lib/types";
import { BENCHMARK_NOT_SAVED } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import type { BenchRun, EvalProgress } from "./types";

type Kind = EvalProgress["kind"];

export interface EvalRun {
  /** The model of the run in progress; `null` when none of this kind runs. */
  modelRef: string | null;
  progress: EvalProgress | null;
  /** How many runs of this kind have ended: what is saved is read again after each. */
  ended: number;
  /** Why the last run failed, until it is dismissed or another one starts. */
  error: ErrorInfo | null;
  /** The benchmark that has just ended, until the page has shown it. */
  result: BenchRun | null;
}

const NONE: EvalRun = { modelRef: null, progress: null, ended: 0, error: null, result: null };

export const useEvalRuns = create<Record<Kind, EvalRun>>(() => ({ check: NONE, bench: NONE }));

export function patchEvalRun(kind: Kind, patch: Partial<EvalRun>): void {
  useEvalRuns.setState((s) => ({ [kind]: { ...s[kind], ...patch } }));
}

/** Starts a check or a benchmark on `modelRef` and follows it to its end, whether or not the
 *  page that started it is still open. */
export async function startEvalRun(kind: Kind, modelRef: string): Promise<void> {
  if (useEvalRuns.getState()[kind].modelRef !== null) return;
  patchEvalRun(kind, { modelRef, progress: null, error: null, result: null });
  let over = false;
  const listening = ipc
    .onEvalProgress((p) => {
      if (!over && p.kind === kind) patchEvalRun(kind, { progress: p });
    })
    .catch(() => undefined);
  let error: ErrorInfo | null = null;
  let result: BenchRun | null = null;
  try {
    if (kind === "bench") result = await ipc.startBenchmark(modelRef);
    else await ipc.startCapabilityCheck(modelRef);
    if (result?.notSaved) error = { code: "bench_not_saved", ...BENCHMARK_NOT_SAVED, details: "" };
  } catch (err) {
    error = toErrorInfo(err);
  }
  over = true;
  void listening.then((unlisten) => unlisten?.());
  patchEvalRun(kind, { modelRef: null, progress: null, error, result, ended: useEvalRuns.getState()[kind].ended + 1 });
}
