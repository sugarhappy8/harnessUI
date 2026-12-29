// [0.7.0 C10] State store for comparing 2–3 model answers side by side on a user message.
import { create } from "zustand";
import * as ipc from "../lib/ipc";
import type { ErrorInfo } from "../lib/types";
import { toErrorInfo, useApp } from "./app";
import { askBeforeChange, backendWhenIdle, isLoadedNow, runChange, type ChangeAnswer } from "./modelChange";

export type CompareColumnStatus = "idle" | "queued" | "loading" | "streaming" | "done" | "error";

export interface CompareColumn {
  modelRef: string;
  label: string;
  status: CompareColumnStatus;
  text: string;
  reasoning: string;
  messageId: number | null;
  error: ErrorInfo | null;
}

interface CompareAnswersState {
  open: boolean;
  chatId: number | null;
  userMessageId: number | null;
  userText: string;
  selectedRefs: string[];
  blind: boolean;
  revealed: boolean;
  running: boolean;
  columns: CompareColumn[];
  diffText: string;
  diffRunning: boolean;
  diffError: ErrorInfo | null;
  chosenMessageId: number | null;
  openFor: (chatId: number, userMessageId: number, userText: string, currentModelRef: string | null) => void;
  close: () => void;
  toggleModel: (modelRef: string) => void;
  setBlind: (blind: boolean) => void;
  reveal: () => void;
  run: () => Promise<void>;
  stop: () => Promise<void>;
  askDifferences: () => Promise<void>;
  useAnswer: (col: CompareColumn) => Promise<void>;
}

let activeRunToken = 0;

function labelForRef(modelRef: string): string {
  const opt = useApp.getState().modelOptions.find((o) => o.ref === modelRef);
  if (opt) return opt.label;
  if (modelRef.startsWith("local:")) {
    const file = modelRef.slice("local:".length).split(/[/\\]/).pop();
    return file ?? modelRef;
  }
  const parts = modelRef.split(":");
  return parts.length >= 3 ? parts.slice(2).join(":") : modelRef;
}

/** `list` in a random order (Fisher-Yates). */
function shuffled<T>(list: readonly T[]): T[] {
  const out = [...list];
  for (let i = out.length - 1; i > 0; i -= 1) {
    const j = Math.floor(Math.random() * (i + 1));
    [out[i], out[j]] = [out[j]!, out[i]!];
  }
  return out;
}

/** Drops this comparison's load when it still waits for the model to be free: left waiting, it
 *  would switch the model after the comparison had ended. */
function dropWaitingLoad(columns: CompareColumn[]) {
  if (columns.some((c) => c.status === "loading")) void ipc.cancelPendingReload().catch(() => undefined);
}

export const useCompareAnswers = create<CompareAnswersState>((set, get) => ({
  open: false,
  chatId: null,
  userMessageId: null,
  userText: "",
  selectedRefs: [],
  blind: false,
  revealed: false,
  running: false,
  columns: [],
  diffText: "",
  diffRunning: false,
  diffError: null,
  chosenMessageId: null,

  openFor(chatId, userMessageId, userText, currentModelRef) {
    activeRunToken += 1;
    // A model this version cannot open could only fail to load.
    const opts = useApp.getState().modelOptions.filter((o) => !o.cantOpen);
    const defaults: string[] = [];
    if (currentModelRef && opts.some((o) => o.ref === currentModelRef)) {
      defaults.push(currentModelRef);
    }
    for (const o of opts) {
      if (defaults.length >= 2) break;
      if (!defaults.includes(o.ref)) defaults.push(o.ref);
    }
    set({
      open: true,
      chatId,
      userMessageId,
      userText,
      selectedRefs: defaults,
      blind: false,
      revealed: false,
      running: false,
      columns: [],
      diffText: "",
      diffRunning: false,
      diffError: null,
      chosenMessageId: null,
    });
  },

  close() {
    activeRunToken += 1;
    if (get().running || get().diffRunning) {
      const chatId = get().chatId;
      dropWaitingLoad(get().columns);
      void ipc.stopGeneration(chatId).catch(() => undefined);
    }
    set({ open: false, running: false, diffRunning: false });
  },

  toggleModel(modelRef) {
    const cur = get().selectedRefs;
    if (cur.includes(modelRef)) {
      set({ selectedRefs: cur.filter((r) => r !== modelRef) });
    } else if (cur.length < 3) {
      set({ selectedRefs: [...cur, modelRef] });
    }
  },

  setBlind(blind) {
    set({ blind, revealed: !blind });
  },

  reveal() {
    set({ revealed: true });
  },

  async run() {
    const { chatId, userMessageId, blind } = get();
    if (chatId === null || userMessageId === null || get().selectedRefs.length < 2) return;
    // With the names hidden, the order the models were picked in would tell which is which.
    const selectedRefs = blind ? shuffled(get().selectedRefs) : get().selectedRefs;
    const token = ++activeRunToken;
    const initial: CompareColumn[] = selectedRefs.map((ref) => ({
      modelRef: ref,
      label: labelForRef(ref),
      status: "queued",
      text: "",
      reasoning: "",
      messageId: null,
      error: null,
    }));
    set({
      running: true,
      revealed: !blind,
      columns: initial,
      diffText: "",
      diffError: null,
      chosenMessageId: null,
    });

    const patchCol = (index: number, fn: (col: CompareColumn) => CompareColumn) => {
      if (token !== activeRunToken) return;
      set((s) => ({
        columns: s.columns.map((c, i) => (i === index ? fn(c) : c)),
      }));
    };

    // What the person answered about what uses the loaded model now, asked before the first load
    // only: a later load waits for whatever began meanwhile, and stops nothing.
    let answer: ChangeAnswer | null = null;

    // Run each model sequentially because the backend holds one TurnSlot at a time.
    for (let i = 0; i < selectedRefs.length; i += 1) {
      if (token !== activeRunToken) break;
      const ref = selectedRefs[i]!;
      try {
        if (ref.startsWith("local:")) {
          const path = ref.slice("local:".length);
          const rt = useApp.getState().runtime;
          if (rt?.state !== "ready" || rt.modelPath !== path) {
            patchCol(i, (c) => ({ ...c, status: "loading" }));
            const asked: ChangeAnswer | null =
              answer !== null || isLoadedNow(rt, path) ? {} : await askBeforeChange(rt);
            if (token !== activeRunToken) break;
            if (asked === null) {
              set((s) => ({
                columns: s.columns.map((c, idx) => (idx >= i && c.status !== "error" ? { ...c, status: "idle" } : c)),
              }));
              break;
            }
            answer = asked;
            const ok = await runChange(
              "switch",
              asked.whenIdle,
              () => ipc.loadLocalModel(path, null, backendWhenIdle(asked)),
              path,
            );
            if (token !== activeRunToken) break;
            if (!ok) {
              set((s) => ({
                columns: s.columns.map((c, idx) => {
                  if (idx === i) {
                    return {
                      ...c,
                      status: "error",
                      error: { code: "load_failed", message: "Could not load model.", nextStep: "", details: "" },
                    };
                  }
                  if (idx > i && (c.status === "queued" || c.status === "loading")) {
                    return { ...c, status: "idle" };
                  }
                  return c;
                }),
              }));
              break;
            }
          }
        }
        patchCol(i, (c) => ({ ...c, status: "streaming" }));
        await ipc.answerWith(chatId, userMessageId, ref, (ev) => {
          if (token !== activeRunToken) return;
          if (ev.type === "content") {
            patchCol(i, (c) => ({ ...c, text: c.text + ev.text }));
          } else if (ev.type === "reasoning") {
            patchCol(i, (c) => ({ ...c, reasoning: c.reasoning + ev.text }));
          } else if (ev.type === "discarded") {
            // This attempt is thrown away: it is written again, or must not be shown.
            patchCol(i, (c) => ({ ...c, text: "", reasoning: "" }));
          } else if (ev.type === "messageSaved" && ev.role === "assistant") {
            patchCol(i, (c) => ({ ...c, messageId: ev.messageId }));
          } else if (ev.type === "finished" && ev.status === "error" && ev.message) {
            patchCol(i, (c) => ({
              ...c,
              status: "error",
              error: { code: "error", message: ev.message ?? "Failed", nextStep: "", details: "" },
            }));
          }
        });
        if (token !== activeRunToken) break;
        patchCol(i, (c) => (c.status === "error" ? c : { ...c, status: "done" }));
      } catch (err) {
        if (token !== activeRunToken) break;
        patchCol(i, (c) => ({ ...c, status: "error", error: toErrorInfo(err) }));
      }
    }

    if (token === activeRunToken) {
      set({ running: false });
      // Refresh chat so siblingIds reflect the newly saved alternate answers.
      if (useApp.getState().activeChatId === chatId) {
        await useApp.getState().openChat(chatId).catch(() => undefined);
      }
    }
  },

  async stop() {
    activeRunToken += 1;
    const chatId = get().chatId;
    dropWaitingLoad(get().columns);
    await ipc.stopGeneration(chatId).catch(() => undefined);
    set((s) => ({
      running: false,
      diffRunning: false,
      columns: s.columns.map((c) =>
        c.status === "queued" || c.status === "loading" || c.status === "streaming"
          ? { ...c, status: "done" }
          : c,
      ),
    }));
  },

  async askDifferences() {
    const { chatId, userMessageId, columns, running, diffRunning } = get();
    if (chatId === null || userMessageId === null || running || diffRunning) return;
    const finished = columns.filter((c) => c.messageId !== null && c.text.trim() !== "");
    if (finished.length < 2) return;
    // Prefer the currently loaded local model or the first finished column's model.
    const rt = useApp.getState().runtime;
    const preferredRef =
      rt?.state === "ready" && rt.modelPath
        ? `local:${rt.modelPath}`
        : finished[0]!.modelRef;
    const token = ++activeRunToken;
    set({ diffRunning: true, diffText: "", diffError: null });
    try {
      await ipc.compareDifferences(
        chatId,
        userMessageId,
        finished.map((c) => c.messageId!),
        preferredRef,
        (ev) => {
          if (token !== activeRunToken) return;
          if (ev.type === "content") {
            set((s) => ({ diffText: s.diffText + ev.text }));
          } else if (ev.type === "discarded") {
            set({ diffText: "" });
          } else if (ev.type === "finished" && ev.status === "error" && ev.message) {
            set({
              diffError: { code: "error", message: ev.message, nextStep: "", details: "" },
            });
          }
        },
      );
    } catch (err) {
      if (token === activeRunToken) set({ diffError: toErrorInfo(err) });
    } finally {
      if (token === activeRunToken) set({ diffRunning: false });
    }
  },

  async useAnswer(col) {
    const { chatId } = get();
    if (chatId === null || col.messageId === null) return;
    try {
      // The differences still being written would hold the model this answer needs.
      if (get().diffRunning) await get().stop();
      await ipc.switchBranch(chatId, col.messageId);
      const app = useApp.getState();
      if (app.activeChatId !== chatId) {
        await ipc.setChatModel(chatId, col.modelRef);
        set({ revealed: true, chosenMessageId: col.messageId, open: false });
        return;
      }
      // Closed first: the pick can ask before it changes what is loaded, on the chat below.
      set({ revealed: true, chosenMessageId: col.messageId, open: false });
      await app.openChat(chatId);
      // As from the chat's own model list: the chat gets the model and a local one is loaded.
      await app.pickModel(col.modelRef);
    } catch (err) {
      useApp.getState().showError(toErrorInfo(err));
    }
  },
}));
