// [0.7.0 C15.3] Quick ask floating window: asks the loaded local model with no tools.
import { useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ArrowUp, ExternalLink, Square } from "lucide-react";
import type { ErrorInfo, TurnStreamEvent } from "../lib/types";
import { QUICK_ASK } from "../lib/words";
import { Markdown } from "../components/Markdown";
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
      message: e.message ?? "Quick ask could not answer.",
      nextStep: e.nextStep ?? "",
      details: e.details ?? "",
    };
  }
  return { code: "error", message: String(err), nextStep: "", details: "" };
}

/** Floating Quick ask box (560x380) shown over any app. */
export function QuickAsk() {
  const [question, setQuestion] = useState("");
  const [includeCopied, setIncludeCopied] = useState(false);
  const [copied, setCopied] = useState<ClipboardPeek | null>(null);
  const [modelReady, setModelReady] = useState(true);
  const [modelName, setModelName] = useState<string | null>(null);
  const [answer, setAnswer] = useState("");
  const [running, setRunning] = useState(false);
  const [chatId, setChatId] = useState<number | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  async function refreshClipboard() {
    try {
      const peek = await invoke<ClipboardPeek>("quickask_peek");
      setCopied(peek);
    } catch {
      setCopied(null);
    }
  }

  useEffect(() => {
    let alive = true;
    const unlistenPromise = listen<QuickAskOpenedPayload>("quickask-opened", (e) => {
      if (!alive) return;
      const p = e.payload;
      setQuestion("");
      setAnswer("");
      setChatId(null);
      setError(null);
      setRunning(false);
      setModelReady(p.modelReady);
      setModelName(p.modelName);
      setIncludeCopied(p.includeCopied);
      if (p.includeCopied) {
        void refreshClipboard();
      } else {
        setCopied(null);
      }
      requestAnimationFrame(() => inputRef.current?.focus());
    });

    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        void invoke("quickask_hide", { openMain: false });
      }
    };
    const onBlur = () => {
      void invoke("quickask_hide", { openMain: false });
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("blur", onBlur);

    return () => {
      alive = false;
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
    setRunning(true);
    setAnswer("");
    setChatId(null);
    setError(null);

    const ch = new Channel<TurnStreamEvent>();
    ch.onmessage = (ev) => {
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
      setChatId(res.chatId);
    } catch (err) {
      setError(toQuickError(err));
    } finally {
      setRunning(false);
    }
  }

  async function stop() {
    try {
      await invoke("quickask_stop");
    } catch {
      // ignore
    }
  }

  async function continueInChat() {
    if (chatId == null) return;
    try {
      await invoke("quickask_continue", { chatId });
    } catch (err) {
      setError(toQuickError(err));
    }
  }

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden rounded-2xl border border-border bg-surface p-3.5 text-sm text-fg">
      {!modelReady ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 text-center">
          <p className="font-medium">{QUICK_ASK.noModel}</p>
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
          <form
            className="flex items-center gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              void submit();
            }}
          >
            <input
              ref={inputRef}
              value={question}
              onChange={(e) => setQuestion(e.target.value)}
              placeholder={QUICK_ASK.placeholder}
              aria-label={QUICK_ASK.placeholder}
              className="min-w-0 flex-1 rounded-xl border border-border bg-bg px-3 py-2 text-sm focus:border-accent focus:outline-none"
            />
            {running ? (
              <button
                type="button"
                onClick={() => void stop()}
                aria-label="Stop"
                className={SECONDARY_BUTTON}
              >
                <Square size={14} aria-hidden />
              </button>
            ) : (
              <button
                type="submit"
                disabled={!question.trim()}
                aria-label="Send"
                className={`${PRIMARY_BUTTON} disabled:opacity-50`}
              >
                <ArrowUp size={15} aria-hidden />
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

          {includeCopied && copied && copied.chars > 0 && (
            <div
              data-copied-preview
              className="mt-1.5 rounded-lg border border-border bg-bg-subtle/70 px-2.5 py-1.5 text-xs text-fg-muted"
            >
              <span className="font-medium text-fg">{QUICK_ASK.copiedChip(copied.chars)}</span>{" "}
              <span>
                {QUICK_ASK.startsWith} {copied.preview}
              </span>
            </div>
          )}

          {error && (
            <p role="alert" className="mt-2 rounded-lg border border-danger/40 bg-danger/10 px-2.5 py-1.5 text-xs text-danger">
              {error.message}
            </p>
          )}

          <div className="mt-2 min-h-0 flex-1 overflow-y-auto rounded-xl border border-border/70 bg-bg/60 p-3">
            {answer ? (
              <Markdown text={answer} />
            ) : (
              <p className="text-xs text-fg-muted">{running ? QUICK_ASK.answering : QUICK_ASK.hint}</p>
            )}
          </div>

          <div className="mt-2 flex items-center justify-between gap-2 text-xs text-fg-muted">
            <span>{QUICK_ASK.noTools}</span>
            {chatId !== null && !running && (
              <button
                type="button"
                onClick={() => void continueInChat()}
                className={`${SECONDARY_BUTTON} flex items-center gap-1`}
              >
                <ExternalLink size={12} aria-hidden />
                {QUICK_ASK.continueInChat}
              </button>
            )}
          </div>
        </>
      )}
    </div>
  );
}
