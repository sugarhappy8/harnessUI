// [0.6.0 B6] Tracks model load progress samples and estimates remaining seconds.
import { useEffect, useState } from "react";
import type { RuntimeStatus } from "./types";
import { useApp } from "../store/app";
import { secondsLeft } from "./waitWords";

/**
 * Keeps `[Date.now(), progress]` samples while `runtime.state === "starting"` for one model,
 * clears them when the state or model changes, and returns the rounded seconds left (or `null`
 * until the pace is steady).
 */
export function useLoadEta(): number | null {
  const starting = useApp((s) => s.runtime?.state === "starting");
  const [eta, setEta] = useState<number | null>(null);

  useEffect(() => {
    let samples: [number, number][] = [];
    let lastShown: number | null = null;
    let currentPath: string | null = null;

    const onRuntime = (rt: RuntimeStatus | null) => {
      if (rt?.state !== "starting") {
        samples = [];
        lastShown = null;
        currentPath = null;
        setEta(null);
        return;
      }
      if (rt.modelPath !== currentPath) {
        samples = [];
        lastShown = null;
        currentPath = rt.modelPath;
        setEta(null);
      }
      if (rt.progress === null) return;
      samples.push([Date.now(), rt.progress]);
      const next = secondsLeft(samples, lastShown);
      if (next !== null) lastShown = next;
      setEta(next);
    };

    const initial = useApp.getState().runtime;
    if (initial?.state === "starting") {
      currentPath = initial.modelPath;
      if (initial.progress !== null) {
        samples.push([Date.now(), initial.progress]);
      }
    }

    return useApp.subscribe((state, prev) => {
      if (state.runtime !== prev.runtime) onRuntime(state.runtime);
    });
  }, []);

  return starting ? eta : null;
}
