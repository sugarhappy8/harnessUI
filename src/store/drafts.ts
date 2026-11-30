// [0.3.0 F3] What is written in the chat's message box and attached to it, not sent yet: one
// draft for each chat, kept while the app runs (not across a restart). The box used to hold
// one draft for the whole app, so half a message and its `@` mentions followed into whichever
// chat was opened next.
//
// The first screen (no chat open) has a draft of its own, for the new chat that has no id
// yet: the chat made from there (the first Send, a model picked, New chat) takes it
// (`adoptNewChatDraft`, called by the store that makes the chat, src/store/app.ts).
//
// Some changes arrive late: a dropped file is still being read, or the app has not said yet
// whether it takes a message, while another chat is opened or the new chat gets its id. Those
// name the draft by its `id` (`editDraftById`), which stays the same wherever the draft is.
//
// Pictures and files are kept as the box read them (their bytes as text, no object URL), so
// there is nothing to release when a draft goes.
//
// A store of its own, so that typing draws the message box again and nothing else.
import { create } from "zustand";
import type { MentionChip } from "../components/MentionPicker";
import type { DocumentInput, ImageInput } from "../lib/types";

export interface Draft {
  /** Which draft this is: the same through every change, and when it moves to its chat. */
  id: number;
  text: string;
  images: ImageInput[];
  /** The last pictures added went past the limit (some were left out). */
  cut: boolean;
  documents: DocumentInput[];
  /** The last files added went past the limit (some were left out). */
  filesCut: boolean;
  /** The mentions chosen so far. */
  chips: MentionChip[];
  /** Why a file or a mention was not taken. */
  problem: string | null;
}

/** The draft of a chat nobody wrote in: nothing. Never stored, never changed. */
export const NO_DRAFT: Draft = Object.freeze({
  id: 0,
  text: "",
  images: [],
  cut: false,
  documents: [],
  filesCut: false,
  chips: [],
  problem: null,
});

/** The key of the first screen's draft: the new chat that has no id yet. */
const NEW_CHAT = "new";
const keyOf = (chatId: number | null): string => (chatId === null ? NEW_CHAT : String(chatId));

interface DraftsState {
  /** The drafts by chat id (`NEW_CHAT` for the chat that has no id yet). */
  byChat: Record<string, Draft>;
}

export const useDrafts = create<DraftsState>(() => ({ byChat: {} }));

let lastId = 0;

/** The draft of chat `chatId` (null: the new chat that has no id yet). */
export function draftOf(chatId: number | null): Draft {
  return useDrafts.getState().byChat[keyOf(chatId)] ?? NO_DRAFT;
}

/** The same, for a component: drawn again when that draft changes. */
export function useDraft(chatId: number | null): Draft {
  return useDrafts((s) => s.byChat[keyOf(chatId)] ?? NO_DRAFT);
}

function put(key: string, old: Draft, stored: Draft | undefined, change: (draft: Draft) => Draft) {
  const next = change(old);
  if (next === stored) return;
  useDrafts.setState({ byChat: { ...useDrafts.getState().byChat, [key]: { ...next, id: old.id } } });
}

/**
 * Changes the draft of chat `chatId` (null: the new chat that has no id yet), starting one when
 * the chat has none. Returns the draft's `id`, for a change that comes later (`editDraftById`).
 */
export function editDraft(chatId: number | null, change: (draft: Draft) => Draft): number {
  const key = keyOf(chatId);
  const stored = useDrafts.getState().byChat[key];
  const old = stored ?? { ...NO_DRAFT, id: ++lastId };
  put(key, old, stored, change);
  return old.id;
}

/**
 * Changes the draft `id`, in whichever chat it is now (the new chat's draft may have moved to
 * its chat since). Does nothing when it is gone: its chat was deleted.
 */
export function editDraftById(id: number, change: (draft: Draft) => Draft): void {
  const { byChat } = useDrafts.getState();
  const key = Object.keys(byChat).find((k) => byChat[k]?.id === id);
  const stored = key === undefined ? undefined : byChat[key];
  if (key !== undefined && stored) put(key, stored, stored, change);
}

/** Chat `chatId` was just made while no chat was open: what was written for it is its draft. */
export function adoptNewChatDraft(chatId: number): void {
  const { [NEW_CHAT]: written, ...rest } = useDrafts.getState().byChat;
  if (written) useDrafts.setState({ byChat: { ...rest, [keyOf(chatId)]: written } });
}

/** Forgets the draft of chat `chatId` (the chat was deleted). */
export function dropDraft(chatId: number): void {
  const { [keyOf(chatId)]: gone, ...rest } = useDrafts.getState().byChat;
  if (gone) useDrafts.setState({ byChat: rest });
}
