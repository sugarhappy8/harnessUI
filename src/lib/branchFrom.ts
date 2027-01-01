// [1.1.0 V4] Where a chat can be branched into a new one: the button under a reply (MessageItem)
// and the command palette ask here, so both offer it on the same replies.
import { drawsMessage } from "./toolGroups";
import type { MessageDto } from "./types";

/** Whether a new chat can branch from `m`: a reply that is written to its end, while no reply is
 *  being written (`busy`). One that was stopped, or that failed, has its end too. */
export function canBranchFrom(m: MessageDto, busy: boolean): boolean {
  return m.role === "assistant" && m.status !== "streaming" && !busy;
}

/** The newest reply of `messages` (the branch that is shown) with that button under it, or null.
 *  A step that only calls tools draws no reply, and so has none. */
export function newestBranchPoint(messages: readonly MessageDto[], busy: boolean): number | null {
  for (let i = messages.length - 1; i >= 0; i--) {
    const m = messages[i]!;
    if (canBranchFrom(m, busy) && drawsMessage(m)) return m.id;
  }
  return null;
}
