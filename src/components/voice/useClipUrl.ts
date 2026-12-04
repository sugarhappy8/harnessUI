import { useCallback, useEffect, useState } from "react";
import type { ErrorInfo } from "../../lib/types";
import { toErrorInfo } from "../../store/app";
import { useVoice } from "../../store/voice";

/**
 * Clip `clipId`'s sound as a `blob:` URL of a WAV (0.3.0 Task W2, design 6.5: the webview plays
 * clips from blob URLs read by clip id, as Studio's results are, `useOutputUrl`; it never sends
 * a path to play). The sound is read only once `wanted`: a clip can be many megabytes, and a
 * page of thirty cards must not read thirty files, so a player asks when Play is first pressed.
 * The URL is let go when the component unmounts, the clip changes, `retry` reads it afresh, or
 * it is no longer `wanted` (Task WW3: a clip that stopped playing a while).
 * `error` says why the sound could not be read; `retry` asks again.
 */
export function useClipUrl(
  clipId: string,
  wanted: boolean,
): { url: string | null; error: ErrorInfo | null; retry(): void } {
  const [attempt, setAttempt] = useState(0);
  const key = `${clipId}|${attempt}`;
  const [read, setRead] = useState<{ key: string; url: string | null; error: ErrorInfo | null } | null>(null);
  useEffect(() => {
    if (!wanted) return;
    let alive = true;
    let url: string | null = null;
    Promise.resolve()
      .then(() => useVoice.getState().clipBytes(clipId))
      .then((bytes) => {
        if (!alive) return;
        url = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
        setRead({ key, url, error: null });
      })
      .catch((e: unknown) => {
        if (alive) setRead({ key, url: null, error: toErrorInfo(e) });
      });
    return () => {
      alive = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [clipId, key, wanted]);
  const retry = useCallback(() => setAttempt((n) => n + 1), []);
  const now = wanted && read?.key === key ? read : null;
  return { url: now?.url ?? null, error: now?.error ?? null, retry };
}
