import { useEffect, useState, type RefObject } from "react";
import { wavPeaks } from "../../lib/wavPeaks";
import { useVoice } from "../../store/voice";

// The shape of a clip's sound for its seek bar (ClipWave.tsx). It is a nicety, so it is kept cheap:
// only for a clip that is on screen and stays there, one clip at a time, never for a long clip, and
// once for each clip: what is kept is two hundred numbers, the sound is let go at once.

/** Past this a clip keeps the plain bar: its file would be read whole for a picture. */
export const LONGEST_SECONDS = 180;
/** How many heights are kept for a clip; a narrow card draws fewer. */
const KEPT = 200;
/** How long a clip must stay on screen first, so scrolling past reads nothing. */
const SETTLE_MS = 250;
const MOST_CLIPS = 80;

/** What was worked out, newest last; null for a clip whose sound could not be drawn. */
const known = new Map<string, number[] | null>();
/** One after the other. */
let queue: Promise<unknown> = Promise.resolve();

/** For tests: forget every clip. */
export function forgetPeaks(): void {
  known.clear();
  queue = Promise.resolve();
}

function read(key: string, id: string, stillWanted: () => boolean): Promise<void> {
  const next = queue.then(async () => {
    if (known.has(key) || !stillWanted()) return;
    let peaks: number[] | null = null;
    try {
      peaks = wavPeaks(await useVoice.getState().clipBytes(id), KEPT);
    } catch {
      // The player says why a clip has no sound, once it is asked to play it.
    }
    known.set(key, peaks);
    if (known.size > MOST_CLIPS) known.delete(known.keys().next().value!);
  });
  queue = next;
  return next;
}

/** The heights of clip `id`'s sound along its length, or null until they are known, and for good
 *  where they are not worth having. `seconds` is part of what it is: a clip read
 *  before it was whole is not the same sound. `place` is where it will be drawn. */
export function useClipPeaks(place: RefObject<HTMLElement | null>, id: string, seconds: number): number[] | null {
  const key = `${id}|${seconds}`;
  const [, seen] = useState(0);
  const done = known.has(key);
  useEffect(() => {
    const el = place.current;
    if (done || seconds > LONGEST_SECONDS || !el || typeof IntersectionObserver === "undefined") return;
    let live = true;
    let timer = 0;
    const watch = new IntersectionObserver((entries) => {
      window.clearTimeout(timer);
      if (!entries.some((e) => e.isIntersecting)) return;
      timer = window.setTimeout(() => {
        watch.disconnect();
        void read(key, id, () => live).then(() => live && seen((n) => n + 1));
      }, SETTLE_MS);
    });
    watch.observe(el);
    return () => {
      live = false;
      window.clearTimeout(timer);
      watch.disconnect();
    };
  }, [place, key, id, seconds, done]);
  return known.get(key) ?? null;
}
