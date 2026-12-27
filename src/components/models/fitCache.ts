import type { Verdict } from "../../lib/types";

// [0.6.0 B11.2] The fits the chat's model menu has read, so reopening it within 60 s reuses them.
// In a file of its own: the pages that save load settings clear it, and the menu imports one of them.

export const FIT_CACHE_MS = 60_000;
export const fitCache = new Map<string, { verdict: Verdict; at: number }>();

/** Forgets the fits read so far: load settings were saved, which can change any of them. */
export function clearModelFitCache(): void {
  fitCache.clear();
}
