import type { HandsFreeStatus } from "../lib/types";

export type HandsFreeVoiceAction = "stop" | "pause" | "resume" | "next" | "skip";

const STOP_COMMANDS = new Set(["stop", "stop now", "cancel", "abort", "hands off"]);
const PAUSE_COMMANDS = new Set(["pause", "wait", "hold on"]);
const RESUME_COMMANDS = new Set(["resume", "continue", "go on"]);
const NEXT_COMMANDS = new Set(["next", "next step", "done"]);
const SKIP_COMMANDS = new Set(["skip"]);

function normalizeCommand(text: string): string {
  return text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
}

/**
 * Matches exact short voice control commands while Hands Free is active so urgent actions
 * (`stop`, `pause`, `resume`, `next`, `skip`) execute locally without calling the vision model.
 * Intentionally never auto-approves confirmation prompts (`allow`) by voice.
 */
export function matchVoiceControlCommand(
  text: string,
  phase: HandsFreeStatus["phase"],
): HandsFreeVoiceAction | null {
  const isActive =
    phase === "thinking" ||
    phase === "acting" ||
    phase === "guiding" ||
    phase === "paused" ||
    phase === "confirming";
  if (!isActive) return null;

  const normalized = normalizeCommand(text);
  if (!normalized) return null;

  if (STOP_COMMANDS.has(normalized)) return "stop";
  if ((phase === "thinking" || phase === "acting") && PAUSE_COMMANDS.has(normalized)) {
    return "pause";
  }
  if (phase === "paused" && RESUME_COMMANDS.has(normalized)) return "resume";
  if (phase === "guiding" && NEXT_COMMANDS.has(normalized)) return "next";
  if (phase === "confirming" && SKIP_COMMANDS.has(normalized)) return "skip";
  return null;
}
