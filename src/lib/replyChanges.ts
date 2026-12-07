import type { ChangedFile, MessageDto, OtherChange } from "./types";

/** [0.4.0 B1] What a reply that is about to be replaced did to this computer: the files it
 *  changed (and that "Undo file changes" has not put back), and how many commands it ran
 *  (which cannot be undone). */
export interface Replaced {
  files: ChangedFile[];
  /** Folders it deleted and things it moved: "Undo file changes" does not undo these. */
  others: OtherChange[];
  commands: number;
}

function commandsIn(messages: MessageDto[]): number {
  let n = 0;
  for (const m of messages) for (const c of m.toolCalls) if (c.name === "run_command") n += 1;
  return n;
}

function liveFiles(m: MessageDto): ChangedFile[] {
  const changes = m.changes;
  if (!changes || changes.undone) return [];
  return changes.files.filter((f) => !f.undone);
}

/** What running again would leave behind. `regenerate`: the reply that ends at the assistant
 *  message `fromIndex` (a reply is a run of assistant messages, one for each step). `edit`: every
 *  reply after the user message `fromIndex` on the shown branch. Nothing to ask about gives
 *  `{ files: [], others: [], commands: 0 }`. */
export function changesToReplace(
  messages: MessageDto[],
  fromIndex: number,
  mode: "regenerate" | "edit",
): Replaced {
  const from = messages[fromIndex];
  if (!from) return { files: [], others: [], commands: 0 };
  let steps: MessageDto[];
  if (mode === "regenerate") {
    if (from.role !== "assistant") return { files: [], others: [], commands: 0 };
    let first = fromIndex;
    while (first > 0 && messages[first - 1]?.role === "assistant") first -= 1;
    steps = messages.slice(first, fromIndex + 1);
  } else {
    steps = messages.slice(fromIndex + 1).filter((m) => m.role === "assistant");
  }
  const byPath = new Map<string, ChangedFile>();
  for (const m of steps) for (const f of liveFiles(m)) if (!byPath.has(f.path)) byPath.set(f.path, f);
  const others = new Map<string, OtherChange>();
  for (const m of steps) for (const o of m.changes?.others ?? []) others.set(`${o.kind}:${o.path}`, o);
  return { files: [...byPath.values()], others: [...others.values()], commands: commandsIn(steps) };
}
