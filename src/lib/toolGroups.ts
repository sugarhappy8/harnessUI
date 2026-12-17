// [0.6.5 B7.1] Pure grouping helpers for consecutive tool-only steps in ChatView.
import type { MessageDto } from "./types";

export interface ToolRun {
  /** Message id of the first stored step in this run, or `null` for a live-only run. */
  firstMessageId: number | null;
  /** Ordered tool call ids covered by this run (stored steps plus trailing live calls). */
  callIds: string[];
}

/**
 * Whether ChatView draws a step's `MessageItem` (text, thinking, error, user message,
 * empty non-tool assistant message, or a branch with siblings). Carried-over notes draw
 * their own divider rather than a `MessageItem`.
 */
export function drawsMessage(m: MessageDto): boolean {
  if (m.carriedFrom != null) return false;
  return Boolean(
    m.text ||
      m.reasoning ||
      m.role === "user" ||
      m.error ||
      m.toolCalls.length === 0 ||
      m.siblingIds.length > 1,
  );
}

/**
 * Finds runs of 2 or more tool calls with no drawn message between them across `steps`.
 * A run breaks at any user message, any carried-over note, or any step that draws a
 * message (`drawsMessage`). A step that both draws a message AND makes tool calls ends
 * any prior run before it and starts a fresh run with its own tool calls (which can
 * continue into subsequent tool-only steps). Live calls not yet stored (`liveCallIds`)
 * extend the trailing run if it reaches the end of `steps`, or form a live-only run
 * (`firstMessageId: null`) when there are 2 or more live calls on their own.
 */
export function toolRuns(steps: readonly MessageDto[], liveCallIds: readonly string[]): ToolRun[] {
  const runs: ToolRun[] = [];
  let current: { firstMessageId: number | null; callIds: string[] } | null = null;
  let openAtEnd = false;

  const flush = () => {
    if (current && current.callIds.length >= 2) {
      runs.push(current);
    }
    current = null;
    openAtEnd = false;
  };

  for (const m of steps) {
    if (m.role === "tool") continue;
    if (m.role === "user" || m.carriedFrom != null) {
      flush();
      continue;
    }
    const draws = drawsMessage(m);
    if (draws) {
      flush();
    }
    if (m.toolCalls.length > 0) {
      const ids = m.toolCalls.map((c) => c.id);
      if (current) {
        current.callIds.push(...ids);
      } else {
        current = { firstMessageId: m.id, callIds: ids };
      }
      openAtEnd = true;
    } else if (draws) {
      openAtEnd = false;
    }
  }

  if (liveCallIds.length > 0) {
    if (openAtEnd && current) {
      for (const id of liveCallIds) {
        if (!current.callIds.includes(id)) current.callIds.push(id);
      }
    } else {
      flush();
      current = { firstMessageId: null, callIds: [...liveCallIds] };
    }
  }

  flush();
  return runs;
}

/**
 * Tells ChatView how to render one stored step's tool calls given the computed `runs`:
 * - `"start"`: this step is the first step of `run` -> draw `<ToolGroup>` here;
 * - `"inRun"`: this step's calls belong to a run started earlier -> draw nothing;
 * - `"own"`: not part of any grouped run (e.g., a single call) -> draw individual cards.
 */
export function stepPart(
  runs: readonly ToolRun[],
  message: MessageDto,
): { kind: "own" } | { kind: "start"; run: ToolRun } | { kind: "inRun" } {
  if (message.toolCalls.length === 0) return { kind: "own" };
  for (const run of runs) {
    if (run.firstMessageId === message.id) return { kind: "start", run };
    if (message.toolCalls.some((c) => run.callIds.includes(c.id))) return { kind: "inRun" };
  }
  return { kind: "own" };
}
