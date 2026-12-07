import type { RepoView } from "../../lib/types";

/** Above this many bits per weight a file is the original or close to it (Q8_0 is 8.5): never the
 *  pick unless nothing else is green, so a roomy computer is not sent to a 16 GB original. */
export const BEST_MAX_BITS = 8.5;

/**
 * The file a repository's page marks "Best for this computer": the largest file that fits
 * comfortably (green) at or under 8.5 bits per weight, ties by the smaller file. Only a file
 * the page shows a verdict for counts (installed, or read and opens), as the row's verdict
 * does; a file whose bits are not known is skipped. Nothing is marked when no file qualifies
 * (no false promise), or when this version cannot open the model. Returns the file's label.
 */
export function bestFile(view: RepoView): string | null {
  if (view.architectureSupported === false) return null;
  let best: { label: string; bits: number; size: number } | null = null;
  for (const v of view.variants) {
    if (v.bits === null || v.bits > BEST_MAX_BITS) continue;
    if (!(v.installed || v.check === "opens")) continue;
    if (v.fit?.verdict !== "green") continue;
    if (best === null || v.bits > best.bits || (v.bits === best.bits && v.totalSize < best.size)) {
      best = { label: v.label, bits: v.bits, size: v.totalSize };
    }
  }
  return best?.label ?? null;
}
