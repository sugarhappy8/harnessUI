// [0.6.5 B7.1] Collapsible group row for 2+ consecutive tool calls in a reply.
import { useState } from "react";
import { ChevronRight, Loader2, Wrench } from "lucide-react";
import { TOOL_GROUP } from "../lib/words";
import { ToolCallCard, type ToolCallView } from "./ToolCallCard";
import { DoneMark, useJustHappened } from "./light/Marks";
import { Reveal } from "./light/Reveal";
import { FOCUS_RING } from "./ui/styles";

/**
 * Remembers explicit open/closed overrides keyed by the run's first call id so
 * redraws and newly appended steps never reset what the user chose.
 */
const userOpenChoice = new Map<string, boolean>();

/** Test helper: clears remembered open/closed choices between test runs. */
export function resetToolGroupChoices() {
  userOpenChoice.clear();
}

function isFailed(c: ToolCallView): boolean {
  return c.status === "error" || c.status === "refused";
}

/**
 * One collapsible row standing for two or more consecutive tool calls:
 * - While running, reads "Using N tools…" and stays open unless the user closed it.
 * - Once done, folds to "Used N tools" unless the user explicitly opened or closed it.
 * - Counts failed calls in red and calls waiting for an approval card in amber.
 * - Inside an open group, calls in `waitingIds` (other than `run_subagent`) stay hidden
 *   so the approval card remains the single place the pending action shows (B9.1).
 */
export function ToolGroup(props: {
  calls: ToolCallView[];
  running: boolean;
  waitingIds: ReadonlySet<string>;
}) {
  const { calls, running, waitingIds } = props;
  const firstId = calls[0]?.callId ?? "";
  const [, bump] = useState(0);
  // Only a run of calls that begins while it is watched comes in (ToolCallCard).
  const [begins] = useState(running);

  const chosen = userOpenChoice.has(firstId) ? userOpenChoice.get(firstId)! : null;
  const open = chosen !== null ? chosen : running;

  const failedCount = calls.filter(isFailed).length;
  const waitingCount = calls.filter((c) => waitingIds.has(c.callId)).length;
  // All went well: a tick on the row, drawn when it happens in front of the person. What did not is
  // said in its words.
  const allDone = !running && calls.length > 0 && calls.every((c) => c.status === "ok");
  const justDone = useJustHappened(allDone);
  const head = running ? TOOL_GROUP.using(calls.length) : TOOL_GROUP.used(calls.length);
  const countParts: string[] = [];
  if (failedCount > 0) countParts.push(TOOL_GROUP.failed(failedCount));
  if (waitingCount > 0) countParts.push(TOOL_GROUP.waiting(waitingCount));
  const accessibleName = TOOL_GROUP.name(head, countParts);

  function toggle() {
    if (firstId) userOpenChoice.set(firstId, !open);
    bump((n) => n + 1);
  }

  return (
    <div data-tool-group className={begins ? "enter" : undefined}>
      <button
        type="button"
        aria-expanded={open}
        aria-label={accessibleName}
        onClick={toggle}
        className={`flex w-full items-center gap-2 rounded-xl border border-border/70 bg-surface px-3 py-2 text-left text-sm hover:bg-bg-muted/60 ${FOCUS_RING}`}
      >
        <ChevronRight size={14} className={`shrink-0 text-fg-muted transition-transform duration-200 ${open ? "rotate-90" : ""}`} aria-hidden />
        <Wrench size={14} className="shrink-0 text-fg-muted" aria-hidden />
        <span className="min-w-0 truncate font-medium">{head}</span>
        {failedCount > 0 && (
          <span className="shrink-0 text-xs whitespace-nowrap text-danger">
            · {TOOL_GROUP.failed(failedCount)}
          </span>
        )}
        {waitingCount > 0 && (
          <span className="shrink-0 text-xs whitespace-nowrap text-warning">
            · {TOOL_GROUP.waiting(waitingCount)}
          </span>
        )}
        {/* Open, the card that runs says it by itself. */}
        {running && !open && waitingCount === 0 && <Loader2 size={14} className="ml-auto shrink-0 animate-spin text-fg-muted" aria-hidden />}
        {allDone && <DoneMark draw={justDone} className="ml-auto" />}
      </button>
      <Reveal open={open}>
        <div className="space-y-1.5 pt-1.5 pl-4">
          {calls.map((c) => {
            const waiting = waitingIds.has(c.callId);
            if (waiting && c.status === "running") {
              if (c.name !== "run_subagent") return null;
              return <ToolCallCard key={c.callId} call={{ ...c, status: "waiting" }} />;
            }
            return <ToolCallCard key={c.callId} call={c} />;
          })}
        </div>
      </Reveal>
    </div>
  );
}
