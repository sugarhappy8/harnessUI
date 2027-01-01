// [1.1.0 V4] The command palette's search in every chat: the app's own search (`list_chats`), which
// also looks in the messages, asked a moment after the last key.
import { useEffect, useState } from "react";
import * as ipc from "../lib/ipc";
import type { ChatSummary } from "../lib/types";

/** How many characters a search takes, how many chats it lists, and how long after the last key it
 *  is asked for. */
const SEARCH_FROM = 2;
const SEARCH_LIMIT = 20;
const SEARCH_WAIT_MS = 200;

export interface ChatSearch {
  /** The chats found for what is typed now; null until they come, and when the search failed. */
  chats: ChatSummary[] | null;
  /** There may be more than those: a search lists the newest ones, and it listed all it can. */
  cut: boolean;
  /** The answer for what is typed now has not come yet. */
  pending: boolean;
  failed: boolean;
}

/** Searches the chats for `query` while the palette is open. It looks in every project. Archived
 *  chats are left out, as in the chat list: those are found in its Archived view only. An answer
 *  that comes after something else was typed, or after the palette closed, is dropped. */
export function useChatSearch(open: boolean, query: string): ChatSearch {
  const wanted = query.trim();
  const asks = open && [...wanted].length >= SEARCH_FROM;
  /** The last answer, with what it was asked for; `chats` is null for one that failed. */
  const [answer, setAnswer] = useState<{ query: string; chats: ChatSummary[] | null } | null>(null);
  // It goes with its search: the next one never starts with chats that were found long before.
  if (!asks && answer !== null) setAnswer(null);
  useEffect(() => {
    if (!asks) return;
    let current = true;
    const timer = setTimeout(() => {
      ipc
        .listChats(wanted, SEARCH_LIMIT)
        .catch(() => null)
        .then((chats) => {
          if (current) setAnswer({ query: wanted, chats });
        });
    }, SEARCH_WAIT_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [asks, wanted]);
  const here = asks && answer?.query === wanted ? answer : null;
  const chats = here?.chats ?? null;
  return {
    chats,
    cut: chats !== null && chats.length >= SEARCH_LIMIT,
    pending: asks && here === null,
    failed: here !== null && chats === null,
  };
}
