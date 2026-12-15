// [0.5.0 B5.3] Last spoken exchange for Talk's compact short-window caption.
import type { MessageDto } from "../../lib/types";

export interface TalkCaption {
  said: string | null;
  reply: string | null;
}

function oneLine(text: string | null | undefined): string | null {
  if (!text) return null;
  const clean = text.replace(/\s+/g, " ").trim();
  return clean === "" ? null : clean;
}

/** What Talk last heard and how the reply begins, each collapsed to a single line for truncation. */
export function lastExchange(
  messages: readonly Pick<MessageDto, "role" | "text">[],
  generation: { chatId: number; text: string } | null,
  chatId: number | null,
): TalkCaption {
  let userIndex = -1;
  let said: string | null = null;
  for (let i = messages.length - 1; i >= 0; i--) {
    const m = messages[i]!;
    if (m.role === "user") {
      const line = oneLine(m.text);
      if (line !== null) {
        userIndex = i;
        said = line;
        break;
      }
    }
  }
  const live = generation && chatId !== null && generation.chatId === chatId ? oneLine(generation.text) : null;
  if (live !== null) return { said, reply: live };
  let reply: string | null = null;
  const start = userIndex >= 0 ? userIndex + 1 : 0;
  for (let i = messages.length - 1; i >= start; i--) {
    const m = messages[i]!;
    if (m.role === "assistant") {
      const line = oneLine(m.text);
      if (line !== null) {
        reply = line;
        break;
      }
    }
  }
  return { said, reply };
}
