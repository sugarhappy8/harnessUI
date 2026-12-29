// State for *Read a document* / Audiobooks (0.7.0 C21): manages opened documents, chapter edits,
// pronunciation rules, background synthesis progress via `voice-book`, and streaming WAV export.
import { create } from "zustand";
import * as voiceApi from "../components/voice/api";
import type { VoiceBook, VoiceBookUpdatePatch } from "../components/voice/types";
import * as ipc from "../lib/ipc";
import type { ErrorInfo } from "../lib/types";
import { toErrorInfo } from "./app";

export interface BooksState {
  loaded: boolean;
  books: VoiceBook[];
  selectedId: string | null;
  busy: boolean;
  error: ErrorInfo | null;
  notice: string | null;
  load(): Promise<void>;
  select(id: string | null): void;
  open(path: string): Promise<VoiceBook | null>;
  update(id: string, patch: VoiceBookUpdatePatch): Promise<VoiceBook | null>;
  start(id: string): Promise<void>;
  pause(id: string): Promise<void>;
  resume(id: string): Promise<void>;
  remove(id: string): Promise<void>;
  exportTo(id: string, folder: string): Promise<number | null>;
  applyUpdate(book: VoiceBook): void;
  dismissError(): void;
  dismissNotice(): void;
}

function upsertBook(list: VoiceBook[], book: VoiceBook): VoiceBook[] {
  const idx = list.findIndex((b) => b.id === book.id);
  if (idx < 0) return [book, ...list];
  const next = list.slice();
  next[idx] = book;
  return next;
}

export const useBooks = create<BooksState>()((set) => ({
  loaded: false,
  books: [],
  selectedId: null,
  busy: false,
  error: null,
  notice: null,

  load: async () => {
    if (!ipc.isTauri()) return;
    try {
      const books = await voiceApi.voiceBooks();
      set((s) => ({
        loaded: true,
        error: null,
        books,
        selectedId: s.selectedId && books.some((b) => b.id === s.selectedId) ? s.selectedId : (books[0]?.id ?? null),
      }));
    } catch (e) {
      // Not loaded: read again on Try again, or the next time the view opens.
      set({ error: toErrorInfo(e) });
    }
  },

  select: (id) => set({ selectedId: id, notice: null }),

  open: async (path) => {
    set({ busy: true, error: null, notice: null });
    try {
      const book = await voiceApi.voiceBookOpen(path);
      set((s) => ({
        busy: false,
        books: upsertBook(s.books, book),
        selectedId: book.id,
      }));
      return book;
    } catch (e) {
      set({ busy: false, error: toErrorInfo(e) });
      return null;
    }
  },

  update: async (id, patch) => {
    set({ error: null });
    try {
      const book = await voiceApi.voiceBookUpdate(id, patch);
      set((s) => ({ books: upsertBook(s.books, book) }));
      return book;
    } catch (e) {
      set({ error: toErrorInfo(e) });
      return null;
    }
  },

  start: async (id) => {
    set({ error: null, notice: null });
    try {
      const book = await voiceApi.voiceBookStart(id);
      set((s) => ({ books: upsertBook(s.books, book) }));
    } catch (e) {
      set({ error: toErrorInfo(e) });
    }
  },

  pause: async (id) => {
    set({ error: null });
    try {
      const book = await voiceApi.voiceBookPause(id);
      set((s) => ({ books: upsertBook(s.books, book) }));
    } catch (e) {
      set({ error: toErrorInfo(e) });
    }
  },

  resume: async (id) => {
    set({ error: null, notice: null });
    try {
      const book = await voiceApi.voiceBookResume(id);
      set((s) => ({ books: upsertBook(s.books, book) }));
    } catch (e) {
      set({ error: toErrorInfo(e) });
    }
  },

  remove: async (id) => {
    set({ error: null, notice: null });
    try {
      await voiceApi.voiceBookDelete(id);
      set((s) => {
        const books = s.books.filter((b) => b.id !== id);
        return {
          books,
          selectedId: s.selectedId === id ? (books[0]?.id ?? null) : s.selectedId,
        };
      });
    } catch (e) {
      set({ error: toErrorInfo(e) });
    }
  },

  exportTo: async (id, folder) => {
    set({ busy: true, error: null, notice: null });
    try {
      const count = await voiceApi.voiceBookExport(id, folder);
      set({ busy: false, notice: String(count) });
      return count;
    } catch (e) {
      set({ busy: false, error: toErrorInfo(e) });
      return null;
    }
  },

  applyUpdate: (book) => {
    set((s) => ({ books: upsertBook(s.books, book) }));
  },

  dismissError: () => set({ error: null }),
  dismissNotice: () => set({ notice: null }),
}));

/** Subscribes to `voice-book` events while the app runs. */
export function followVoiceBooks(): () => void {
  if (!ipc.isTauri()) return () => undefined;
  let alive = true;
  let stop: (() => void) | null = null;
  void voiceApi
    .onVoiceBook((book) => {
      if (alive) useBooks.getState().applyUpdate(book);
    })
    .then((unlisten) => {
      if (alive) stop = unlisten;
      else unlisten();
    })
    .catch(() => undefined);
  return () => {
    alive = false;
    stop?.();
  };
}
