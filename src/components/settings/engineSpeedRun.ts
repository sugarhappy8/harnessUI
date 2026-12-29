// "Measure each engine" in progress. It loads the model on every engine in turn, which takes
// minutes, and Settings → Local models unmounts when another tab is chosen or Settings closes:
// kept here, the page still shows the test, and its Stop button, when it is opened again.
import { create } from "zustand";
import * as ipc from "../../lib/ipc";
import type { EngineSpeedProgress, EngineSpeedReport, ErrorInfo } from "../../lib/types";
import { toErrorInfo } from "../../store/app";

interface EngineSpeedRun {
  /** The model being measured; `null` when no test runs. */
  path: string | null;
  progress: EngineSpeedProgress | null;
  /** The report of the test that has just ended, until the page has taken it. */
  report: EngineSpeedReport | null;
  /** Why the last test failed, until it is dismissed or another one starts. */
  error: ErrorInfo | null;
}

export const useEngineSpeedRun = create<EngineSpeedRun>(() => ({ path: null, progress: null, report: null, error: null }));

/** Measures `path` and follows the test to its end, whether or not the page is still open. */
export async function startEngineSpeedRun(path: string): Promise<void> {
  if (useEngineSpeedRun.getState().path !== null) return;
  useEngineSpeedRun.setState({ path, progress: null, report: null, error: null });
  let over = false;
  const listening = ipc
    .onEngineSpeedProgress((progress) => {
      if (!over) useEngineSpeedRun.setState({ progress });
    })
    .catch(() => undefined);
  let report: EngineSpeedReport | null = null;
  let error: ErrorInfo | null = null;
  try {
    report = await ipc.testEngineSpeeds(path);
  } catch (err) {
    error = toErrorInfo(err);
  }
  over = true;
  void listening.then((unlisten) => unlisten?.());
  useEngineSpeedRun.setState({ path: null, progress: null, report, error });
}
