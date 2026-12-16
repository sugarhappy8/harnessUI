// [0.6.0 B6] Pure helpers for what the model is doing while waiting and load time estimates.
import type { MessageDto } from "./types";
import type { LiveTool } from "../store/app";
import { CHAT_WORDS } from "./words";

export interface WaitState {
  loading: boolean;
  secondsLeft: number | null;
  reasoning: boolean;
  toolsDone: number;
}

/** The line beside the dots, or under the box while a message waits for a load. */
export function waitLine(s: WaitState): string {
  if (s.loading) return CHAT_WORDS.wait.loading;
  if (s.reasoning) return CHAT_WORDS.wait.thinking;
  if (s.toolsDone === 1) return CHAT_WORDS.wait.toolOne;
  if (s.toolsDone > 1) return CHAT_WORDS.wait.toolMany(s.toolsDone);
  return CHAT_WORDS.wait.reading;
}

/**
 * Seconds left from samples `[ms, progress 0..1]`; `null` until progress >= 0.10 and 2 s since
 * the first sample at or over 0.01; `null` when the new value is 1.5x the last one shown or more.
 * Rounded to 5 s under a minute and whole minutes from 60 s on.
 */
export function secondsLeft(
  samples: readonly (readonly [number, number])[],
  lastShown: number | null,
): number | null {
  if (samples.length < 2) return null;
  const first = samples.find(([, p]) => p >= 0.01);
  if (!first) return null;
  const last = samples[samples.length - 1]!;
  const [tStart, pStart] = first;
  const [tEnd, pEnd] = last;
  if (pEnd < 0.1 || pEnd >= 1) return null;
  const elapsedMs = tEnd - tStart;
  if (elapsedMs < 2000) return null;
  const deltaP = pEnd - pStart;
  if (deltaP <= 0) return null;

  const ratePerSec = deltaP / (elapsedMs / 1000);
  const raw = (1 - pEnd) / ratePerSec;
  if (!Number.isFinite(raw) || raw <= 0) return null;

  const rounded = raw < 60 ? Math.max(5, Math.round(raw / 5) * 5) : Math.round(raw / 60) * 60;
  if (lastShown !== null && lastShown > 0 && rounded >= lastShown * 1.5) return null;
  return rounded;
}

/**
 * Tool results the reply is reading now: the stored results of this turn's newest assistant
 * step, plus its live tools that finished but are not stored yet.
 */
export function toolsJustRun(
  messages: readonly MessageDto[],
  since: number | null,
  live: readonly LiveTool[],
): number {
  let turnMsgs: readonly MessageDto[];
  if (since !== null) {
    turnMsgs = messages.filter((m) => m.id > since);
  } else {
    let lastUserIdx = -1;
    for (let i = messages.length - 1; i >= 0; i--) {
      if (messages[i]!.role === "user") {
        lastUserIdx = i;
        break;
      }
    }
    turnMsgs = lastUserIdx >= 0 ? messages.slice(lastUserIdx + 1) : messages;
  }

  const storedResults = new Set<string>();
  for (const m of turnMsgs) {
    if (m.toolResult) storedResults.add(m.toolResult.callId);
  }

  let newestAssistant: MessageDto | undefined;
  for (let i = turnMsgs.length - 1; i >= 0; i--) {
    if (turnMsgs[i]!.role === "assistant") {
      newestAssistant = turnMsgs[i];
      break;
    }
  }

  const counted = new Set<string>();
  if (newestAssistant) {
    for (const c of newestAssistant.toolCalls) {
      if (storedResults.has(c.id)) counted.add(c.id);
    }
  }
  for (const t of live) {
    if (t.status !== "running") counted.add(t.callId);
  }
  return counted.size;
}
