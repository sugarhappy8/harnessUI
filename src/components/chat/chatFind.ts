import type { MessageDto } from "../../lib/types";

/** Returns chronological message ids whose visible text or reasoning matches `query`. */
export function findMatchingMessageIds(
  messages: readonly MessageDto[],
  query: string,
): number[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const matches: number[] = [];
  for (const m of messages) {
    if (m.role !== "user" && m.role !== "assistant") continue;
    const textHit = m.text.toLowerCase().includes(needle);
    const reasoningHit = (m.reasoning ?? "").toLowerCase().includes(needle);
    if (textHit || reasoningHit) matches.push(m.id);
  }
  return matches;
}

/** Steps an index forward or backward across `[0, total - 1]`, wrapping around cleanly. */
export function nextMatchIndex(current: number, total: number, delta: 1 | -1): number {
  if (total <= 0) return 0;
  const normalized = ((current % total) + total) % total;
  return (normalized + delta + total) % total;
}
