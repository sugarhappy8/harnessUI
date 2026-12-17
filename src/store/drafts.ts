// [0.3.0 F3] What is written in the chat's message box and attached to it, not sent yet: one
// draft for each chat. The box used to hold one draft for the whole app, so half a message and
// its `@` mentions followed into whichever chat was opened next.
//
// Drafts live only in memory: they are there while the app runs and gone after a restart.
// A draft's text weighs nothing; what it has attached can. Pictures and files are kept as
// the box read them, as base64 text (a third more than the file): a screenshot or two is a
// few megabytes, and a draft at the box's limits (8 pictures of 20 MB, 8 files of 32 MB) is
// about 550 MB. That stays until the message is sent, the attachments are removed, the chat
// is deleted or the app is closed. A chat with nothing written and nothing attached has no
// entry here at all: its entry goes when its box is empty again.
//
// The first screen (no chat open) has a draft of its own, for the new chat that has no id
// yet: the chat made from there (the first Send, a model picked, New chat) takes it
// (`adoptNewChatDraft`, called by the store that makes the chat, src/store/app.ts).
//
// Some changes arrive late: a dropped file is still being read, or the app has not said yet
// whether it takes a message, while another chat is opened or the new chat gets its id. Those
// name the draft by its `id` (`editDraftById`), which stays the same wherever the draft is.
//
// A file being read is on its way to a draft that may still be empty: the box holds that
// draft until the file is read (`holdDraft`, `releaseDraft`), so it is not forgotten meanwhile.
//
// No object URL is made for a picture or a file, so there is nothing to revoke when a draft
// goes.
//
// [0.4.0 B2] An audio file attached to the box is kept as the browser's `File` (`audios`), never
// read until *Turn into text* asks for it, and never sent with the message: its words go into the
// text, and the file leaves the draft.
//
// A store of its own, so that typing draws the message box again and nothing else.
import { create } from "zustand";
import type { MentionChip } from "../components/MentionPicker";
import type { DocumentInput, ImageInput } from "../lib/types";

/** [0.4.0 B2] An audio file attached to the box, waiting for *Turn into text*. */
export interface AudioAttachment {
  /** Which attachment this is in its draft. */
  id: number;
  fileName: string;
  file: File;
}

/** [0.6.5 C5.3c] A previewed MCP prompt or resource attached to the message box. */
export interface AttachedMcpItem {
  previewId: string;
  server: string;
  kind: "prompt" | "resource";
  name: string;
}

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
  /** [0.6.5 C5.3c] Previewed MCP prompts or resources attached to this message. */
  mcpItems: AttachedMcpItem[];
  /** Why a file or a mention was not taken. */
  problem: string | null;
  /** [0.4.0 B2] Audio files attached, to be turned into text; never sent. */
  audios: AudioAttachment[];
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
  mcpItems: [],
  problem: null,
  audios: [],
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

/** Whether nothing is written or attached, and there is nothing to say about a file. */
function isEmpty(draft: Draft): boolean {
  return (
    draft.text === "" &&
    draft.images.length === 0 &&
    draft.documents.length === 0 &&
    draft.chips.length === 0 &&
    draft.mcpItems.length === 0 &&
    draft.audios.length === 0 &&
    draft.problem === null &&
    !draft.cut &&
    !draft.filesCut
  );
}

/** How many files are on their way to each draft (by draft `id`): such a draft is kept while
 *  it is empty. */
const held = new Map<number, number>();

/** `byChat` without the entry `key`. */
function without(byChat: Record<string, Draft>, key: string): Record<string, Draft> {
  const rest = { ...byChat };
  delete rest[key];
  return rest;
}

/** Stores `draft` at `key`, or forgets the entry when the draft is empty and nothing is on its
 *  way to it: only chats with something in their box have an entry. */
function keep(key: string, draft: Draft) {
  const { byChat } = useDrafts.getState();
  if (!isEmpty(draft) || held.has(draft.id)) useDrafts.setState({ byChat: { ...byChat, [key]: draft } });
  else if (key in byChat) useDrafts.setState({ byChat: without(byChat, key) });
}

/** The key the draft `id` is stored at now (undefined: it is gone). */
function keyOfDraft(id: number): string | undefined {
  const { byChat } = useDrafts.getState();
  return Object.keys(byChat).find((k) => byChat[k]?.id === id);
}

function put(key: string, old: Draft, stored: Draft | undefined, change: (draft: Draft) => Draft) {
  const next = change(old);
  if (next !== stored) keep(key, { ...next, id: old.id });
}

/**
 * Changes the draft of chat `chatId` (null: the new chat that has no id yet), starting one when
 * the chat has none. Returns the draft's `id`.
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
 * its chat since). Does nothing when it is gone: its chat was deleted, or its box was emptied.
 */
export function editDraftById(id: number, change: (draft: Draft) => Draft): void {
  const key = keyOfDraft(id);
  const stored = key === undefined ? undefined : useDrafts.getState().byChat[key];
  if (key !== undefined && stored) put(key, stored, stored, change);
}

/**
 * Something is on its way to the draft of chat `chatId` (a dropped file is being read): the
 * draft is started if the chat has none and kept, even empty, until `releaseDraft`. Returns its
 * `id`, which names it when the file is read (`editDraftById`), whichever chat is open then.
 */
export function holdDraft(chatId: number | null): number {
  const key = keyOf(chatId);
  const { byChat } = useDrafts.getState();
  const draft = byChat[key] ?? { ...NO_DRAFT, id: ++lastId };
  held.set(draft.id, (held.get(draft.id) ?? 0) + 1);
  if (!byChat[key]) useDrafts.setState({ byChat: { ...byChat, [key]: draft } });
  return draft.id;
}

/** What was on its way to the draft `id` has arrived (or will not): once nothing else is, an
 *  empty draft is forgotten. */
export function releaseDraft(id: number): void {
  const left = (held.get(id) ?? 0) - 1;
  if (left > 0) {
    held.set(id, left);
    return;
  }
  held.delete(id);
  const key = keyOfDraft(id);
  const { byChat } = useDrafts.getState();
  const draft = key === undefined ? undefined : byChat[key];
  if (key !== undefined && draft && isEmpty(draft)) useDrafts.setState({ byChat: without(byChat, key) });
}

/** Chat `chatId` was just made while no chat was open: what was written for it is its draft. */
export function adoptNewChatDraft(chatId: number): void {
  const { byChat } = useDrafts.getState();
  const written = byChat[NEW_CHAT];
  if (written) useDrafts.setState({ byChat: { ...without(byChat, NEW_CHAT), [keyOf(chatId)]: written } });
}

/** Forgets the draft of chat `chatId` (the chat was deleted). */
export function dropDraft(chatId: number): void {
  const { byChat } = useDrafts.getState();
  if (keyOf(chatId) in byChat) useDrafts.setState({ byChat: without(byChat, keyOf(chatId)) });
}
