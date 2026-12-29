// [0.7.0 C15.3] Quick ask floating window: asks the loaded local model with no tools.
import { useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { ArrowUp, Check, Copy, ExternalLink, Square } from "lucide-react";
import { isTauri } from "../lib/ipc";
import type { ErrorInfo, TurnStreamEvent } from "../lib/types";
import { useWindowAppearance } from "../lib/useWindowAppearance";
import { QUICK_ASK } from "../lib/words";
import { Markdown } from "../components/Markdown";
import { Changing } from "../components/light/Changing";
import { WorkingRing } from "../components/light/Marks";
import { RoomLight } from "../components/light/RoomLight";
import { Scene } from "../components/light/Scene";
import { SwitchField } from "../components/ui/SwitchField";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "../components/studio/styles";

interface QuickAskOpenedPayload {
  includeCopied: boolean;
  modelReady: boolean;
  modelName: string | null;
}

interface ClipboardPeek {
  chars: number;
  preview: string;
}

function toQuickError(err: unknown): ErrorInfo {
  if (err && typeof err === "object" && "message" in err) {
    const e = err as Partial<ErrorInfo>;
    return {
      code: e.code ?? "error",
      message: e.message ?? QUICK_ASK.errorFallback,
      nextStep: e.nextStep ?? "",
      details: e.details ?? "",
    };
  }
  return { code: "error", message: String(err), nextStep: "", details: "" };
}

/** Send and Stop: as high as the box beside them. */
const SEND_SIZE = "grid size-[38px] shrink-0 place-items-center rounded-full! p-0!";

/** Floating Quick ask box (560x380) shown over any app. */
export function QuickAsk() {
  useWindowAppearance();
  const [question, setQuestion] = useState("");
  const [includeCopied, setIncludeCopied] = useState(false);
  const [copied, setCopied] = useState<ClipboardPeek | null>(null);
  const [modelReady, setModelReady] = useState(true);
  const [modelName, setModelName] = useState<string | null>(null);
  const [answer, setAnswer] = useState("");
  const [running, setRunning] = useState(false);
  const [chatId, setChatId] = useState<number | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [copiedAnswer, setCopiedAnswer] = useState(false);

  const inputRef = useRef<HTMLTextAreaElement | null>(null);
  const runTokenRef = useRef(0);
  const clipTokenRef = useRef(0);
  const runningRef = useRef(false);
  const chatIdRef = useRef<number | null>(null);
  const copiedTimerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    runningRef.current = running;
  }, [running]);

  useEffect(() => {
    chatIdRef.current = chatId;
  }, [chatId]);

  useEffect(() => () => window.clearTimeout(copiedTimerRef.current), []);

  // Auto-size textarea cleanly up to a compact cap.
  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(120, Math.max(38, el.scrollHeight))}px`;
  }, [question]);

  async function refreshClipboard() {
    const token = ++clipTokenRef.current;
    try {
      const peek = await invoke<ClipboardPeek>("quickask_peek");
      if (token === clipTokenRef.current) setCopied(peek);
    } catch {
      if (token === clipTokenRef.current) setCopied(null);
    }
  }

  useEffect(() => {
    let alive = true;
    let opened = false;
    const focusBox = () => requestAnimationFrame(() => inputRef.current?.focus());
    const applyDefaults = (p: QuickAskOpenedPayload) => {
      setModelReady(p.modelReady);
      setModelName(p.modelName);
      setIncludeCopied(p.includeCopied);
      if (p.includeCopied) {
        void refreshClipboard();
      } else {
        setCopied(null);
      }
    };
    const unlistenPromise = listen<QuickAskOpenedPayload>("quickask-opened", (e) => {
      if (!alive) return;
      opened = true;
      // An answer still being written stays, with its Stop button.
      if (runningRef.current) {
        focusBox();
        return;
      }
      runTokenRef.current += 1;
      clipTokenRef.current += 1;
      const p = e.payload;
      setQuestion("");
      setAnswer("");
      setChatId(null);
      setError(null);
      setRunning(false);
      setCopiedAnswer(false);
      window.clearTimeout(copiedTimerRef.current);
      applyDefaults(p);
      focusBox();
    });

    // The box is made on its first use, and its first `quickask-opened` is sent before this page
    // listens: it takes the focus by itself and asks for what that event said.
    focusBox();
    void (async () => {
      try {
        await unlistenPromise;
        if (!alive || opened) return;
        const p = await invoke<QuickAskOpenedPayload | undefined>("quickask_opened_state");
        if (alive && !opened && p) applyDefaults(p);
      } catch {
        // The box still works with its own defaults.
      }
    })();

    const onKeyDown = (ev: KeyboardEvent) => {
      // Escape that drops an unfinished word of an input method is not for the box.
      if (ev.isComposing || ev.keyCode === 229) return;
      if (ev.key === "Escape") {
        ev.preventDefault();
        if (runningRef.current) {
          void stop();
        } else {
          void invoke("quickask_hide", { openMain: false });
        }
      }
    };
    const onBlur = () => {
      if (runningRef.current) return;
      void invoke("quickask_hide", { openMain: false });
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("blur", onBlur);

    return () => {
      alive = false;
      runTokenRef.current += 1;
      clipTokenRef.current += 1;
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("blur", onBlur);
      void unlistenPromise.then((u) => u());
    };
  }, []);

  async function toggleIncludeCopied(next: boolean) {
    setIncludeCopied(next);
    if (next) {
      await refreshClipboard();
    } else {
      clipTokenRef.current += 1;
      setCopied(null);
    }
  }

  async function submit() {
    const trimmed = question.trim();
    if (!trimmed || running) return;
    if (trimmed.length > 20_000) {
      setError({ code: "too_long", message: QUICK_ASK.tooLong, nextStep: "", details: "" });
      return;
    }
    const token = ++runTokenRef.current;
    setRunning(true);
    setAnswer("");
    setChatId(null);
    setError(null);
    setCopiedAnswer(false);
    window.clearTimeout(copiedTimerRef.current);

    const ch = new Channel<TurnStreamEvent>();
    ch.onmessage = (ev) => {
      if (token !== runTokenRef.current) return;
      if (ev.type === "content") {
        setAnswer((prev) => prev + ev.text);
      } else if (ev.type === "finished" && ev.status === "error" && ev.message) {
        setError({ code: "error", message: ev.message, nextStep: "", details: "" });
      }
    };
    try {
      const res = await invoke<{ chatId: number }>("quickask_ask", {
        question: trimmed,
        includeCopied,
        onEvent: ch,
      });
      if (token !== runTokenRef.current) return;
      setChatId(res.chatId);
    } catch (err) {
      if (token !== runTokenRef.current) return;
      setError(toQuickError(err));
    } finally {
      if (token === runTokenRef.current) {
        setRunning(false);
      }
    }
  }

  async function stop() {
    try {
      await invoke("quickask_stop");
    } catch {
      // ignore
    }
  }

  async function continueInChat(id = chatIdRef.current) {
    if (id == null) return;
    try {
      await invoke("quickask_continue", { chatId: id });
    } catch (err) {
      setError(toQuickError(err));
    }
  }

  async function copyAnswer() {
    if (!answer) return;
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(answer);
      } else if (isTauri()) {
        await writeText(answer);
      } else {
        throw new Error("Clipboard unavailable.");
      }
      window.clearTimeout(copiedTimerRef.current);
      setCopiedAnswer(true);
      copiedTimerRef.current = window.setTimeout(() => setCopiedAnswer(false), 1500);
    } catch {
      if (isTauri()) {
        try {
          await writeText(answer);
          window.clearTimeout(copiedTimerRef.current);
          setCopiedAnswer(true);
          copiedTimerRef.current = window.setTimeout(() => setCopiedAnswer(false), 1500);
          return;
        } catch {
          // ignore
        }
      }
      window.clearTimeout(copiedTimerRef.current);
      setCopiedAnswer(false);
    }
  }

  // The app's own light, for the model this box asks.
  const light = !modelReady ? "asleep" : !running ? "awake" : answer ? "speaking" : "thinking";

  return (
    <div
      data-light={light}
      className="stage flex h-screen w-screen flex-col overflow-hidden rounded-2xl border border-border p-3.5 text-sm text-fg"
    >
      <RoomLight room="chat" />
      {!modelReady ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 text-center">
          <Scene name="chat" size="md" />
          <p className="text-title">{QUICK_ASK.noModel}</p>
          <button
            type="button"
            onClick={() => void invoke("quickask_hide", { openMain: true })}
            className={PRIMARY_BUTTON}
          >
            {QUICK_ASK.openApp}
          </button>
        </div>
      ) : (
        <>
          <div className="sill -mx-3.5 px-3.5 pb-2.5">
            <form
              className="flex items-end gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                void submit();
              }}
            >
              <textarea
                ref={inputRef}
                rows={1}
                value={question}
                onChange={(e) => setQuestion(e.target.value)}
                onKeyDown={(e) => {
                  // Enter that takes an input method's word does not send.
                  if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
                  if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                    if (chatIdRef.current !== null && !runningRef.current) {
                      e.preventDefault();
                      void continueInChat(chatIdRef.current);
                    }
                    return;
                  }
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    void submit();
                  }
                }}
                placeholder={QUICK_ASK.placeholder}
                aria-label={QUICK_ASK.placeholder}
                className="max-h-[120px] min-h-[38px] min-w-0 flex-1 resize-none niche rounded-xl px-3 py-2 text-sm"
              />
              {running ? (
                <button
                  type="button"
                  onClick={() => void stop()}
                  aria-label={QUICK_ASK.stop}
                  className={`${SECONDARY_BUTTON} ${SEND_SIZE} relative`}
                >
                  <WorkingRing />
                  <Square size={14} aria-hidden className="swap-in" />
                </button>
              ) : (
                <button
                  type="submit"
                  disabled={!question.trim()}
                  aria-label={QUICK_ASK.send}
                  className={`${PRIMARY_BUTTON} ${SEND_SIZE} disabled:opacity-50`}
                >
                  <ArrowUp size={16} aria-hidden className="swap-in" />
                </button>
              )}
            </form>

            <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-xs">
              <SwitchField
                checked={includeCopied}
                onChange={(next) => void toggleIncludeCopied(next)}
                label={QUICK_ASK.includeCopied}
              />
              {modelName && <span className="truncate text-fg-muted">{modelName}</span>}
            </div>
          </div>

          {includeCopied && copied && copied.chars > 0 && (
            <div
              data-copied-preview
              className="enter-fade niche mt-2 rounded-lg px-2.5 py-1.5 text-xs text-fg-muted"
            >
              <span className="font-medium text-fg">{QUICK_ASK.copiedChip(copied.chars)}</span>{" "}
              <span>
                {QUICK_ASK.startsWith} {copied.preview}
              </span>
            </div>
          )}

          {error && (
            <p role="alert" className="enter mt-2 rounded-lg border border-danger/40 bg-danger/10 px-2.5 py-1.5 text-xs text-danger">
              {error.nextStep ? `${error.message} ${error.nextStep}` : error.message}
            </p>
          )}

          <div className="slab mt-2 min-h-0 flex-1 overflow-y-auto rounded-xl p-3">
            {answer ? (
              <div className={running ? "chat-live" : undefined}>
                <Markdown text={answer} />
              </div>
            ) : (
              <p className="text-xs text-fg-muted">
                <Changing value={running ? QUICK_ASK.answering : QUICK_ASK.hint} />
              </p>
            )}
          </div>

          <div className="mt-2 flex items-center justify-between gap-2 text-xs text-fg-muted">
            <span>{QUICK_ASK.noTools}</span>
            <div className="flex items-center gap-1.5">
              {answer && (
                <button
                  type="button"
                  onClick={() => void copyAnswer()}
                  aria-label={copiedAnswer ? QUICK_ASK.copied : QUICK_ASK.copy}
                  className={`${SECONDARY_BUTTON} enter-fade flex items-center gap-1`}
                >
                  {copiedAnswer ? <Check size={12} aria-hidden className="swap-in text-success" /> : <Copy size={12} aria-hidden />}
                  {copiedAnswer ? QUICK_ASK.copied : QUICK_ASK.copy}
                </button>
              )}
              {chatId !== null && !running && (
                <button
                  type="button"
                  onClick={() => void continueInChat(chatId)}
                  className={`${SECONDARY_BUTTON} enter-fade flex items-center gap-1`}
                >
                  <ExternalLink size={12} aria-hidden />
                  {QUICK_ASK.continueInChat}
                </button>
              )}
            </div>
          </div>
        </>
      )}
    </div>
  );
}
