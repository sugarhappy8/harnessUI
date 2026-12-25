// [0.8.5] Hands Free flagship floating pill (Skydive-inspired voice + text desktop control).
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowRight,
  ArrowUp,
  Check,
  Eye,
  Hand,
  Loader2,
  Mic,
  MicOff,
  Pause,
  Play,
  ShieldAlert,
  Sparkles,
  Square,
  X,
  Zap,
} from "lucide-react";
import * as ipc from "../lib/ipc";
import type {
  HandsFreeConfirmDecision,
  HandsFreeMode,
  HandsFreeSpeed,
  HandsFreeStatus,
  HandsFreeVisionModel,
} from "../lib/types";
import { HANDS_FREE } from "../lib/words";
import { formatBytes } from "../lib/format";
import { useWindowAppearance } from "../lib/useWindowAppearance";
import { DEFAULT_HANDSFREE_STATUS, isHandsFreeActive } from "../store/handsfree";
import { FOCUS_RING } from "../components/ui/styles";

const SPEEDS: readonly HandsFreeSpeed[] = ["turbo", "balanced", "sharp"];
const DOUBLE_ESC_MS = 1000;

function formatLatency(ms: number | null): string | null {
  if (ms === null || !Number.isFinite(ms)) return null;
  if (ms < 1000) return `${Math.round(ms)}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}

function nextSpeed(current: HandsFreeSpeed): HandsFreeSpeed {
  const idx = SPEEDS.indexOf(current);
  return SPEEDS[(idx + 1) % SPEEDS.length] ?? "turbo";
}

function StatusOrb(props: { phase: HandsFreeStatus["phase"]; listening: boolean; level: number }) {
  if (props.listening) {
    return (
      <span className="flex h-6 w-6 shrink-0 items-center justify-center gap-0.5" aria-hidden>
        {[0.5, 0.9, 1, 0.75, 0.45].map((mult, i) => {
          const h = Math.max(4, Math.min(18, 4 + props.level * 14 * mult));
          return (
            <span
              key={i}
              className="w-0.5 rounded-full bg-accent transition-[height] duration-75"
              style={{ height: `${h}px` }}
            />
          );
        })}
      </span>
    );
  }
  const color =
    props.phase === "acting"
      ? "bg-warning"
      : props.phase === "guiding" || props.phase === "thinking"
        ? "bg-accent"
        : props.phase === "confirming" || props.phase === "paused"
          ? "bg-warning"
          : props.phase === "done"
            ? "bg-success"
            : props.phase === "error"
              ? "bg-danger"
              : "bg-accent/70";
  const pulse =
    props.phase === "thinking" || props.phase === "acting" || props.phase === "guiding";

  return (
    <span className="relative flex h-6 w-6 shrink-0 items-center justify-center" aria-hidden>
      {pulse && (
        <span className={`absolute h-4 w-4 animate-ping rounded-full opacity-40 ${color}`} />
      )}
      <span className={`h-2.5 w-2.5 rounded-full ${color}`} />
    </span>
  );
}

/**
 * Floating top-center Hands Free capsule. Accepts optional `initialStatus` / `previewModels`
 * so the preview harness and Vitest tests can inspect every state deterministically.
 */
export function HandsFreePill(props: {
  initialStatus?: HandsFreeStatus;
  previewModels?: HandsFreeVisionModel[];
  embedded?: boolean;
}) {
  useWindowAppearance();
  const [status, setStatus] = useState<HandsFreeStatus>(
    props.initialStatus ?? DEFAULT_HANDSFREE_STATUS,
  );
  const [mode, setMode] = useState<HandsFreeMode>(props.initialStatus?.mode ?? "act");
  const [speed, setSpeed] = useState<HandsFreeSpeed>(props.initialStatus?.speed ?? "turbo");
  const [input, setInput] = useState("");
  const [listening, setListening] = useState(false);
  const [level, setLevel] = useState(0);
  const [liveWords, setLiveWords] = useState("");
  const [visionModels, setVisionModels] = useState<HandsFreeVisionModel[]>(
    props.previewModels ?? [],
  );
  const [loadingModelPath, setLoadingModelPath] = useState<string | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const lastEscRef = useRef<number>(0);
  const voiceIdRef = useRef<string | null>(null);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const procRef = useRef<ScriptProcessorNode | null>(null);
  const startingMicRef = useRef(false);
  const aliveRef = useRef(true);

  const active = isHandsFreeActive(status);
  const screenOk = status.screenRecordingGranted ?? true;
  const axOk = status.accessibilityGranted ?? true;
  const showMissingPermissions =
    status.computerAvailable && (!screenOk || (mode === "act" && !axOk));
  const showNoVision = !status.supportsVision && status.phase !== "acting" && status.phase !== "guiding";
  const showExpanded =
    showNoVision ||
    showMissingPermissions ||
    status.phase === "confirming" ||
    status.phase === "paused" ||
    status.phase === "error" ||
    Boolean(localError) ||
    !status.computerAvailable;

  // Keep native floating window height snug to content.
  useEffect(() => {
    if (props.embedded) return;
    const h = showMissingPermissions
      ? 272
      : showExpanded
        ? 248
        : status.caption || status.phase === "done"
          ? 124
          : 88;
    void ipc.handsfreeResize(h).catch(() => undefined);
  }, [props.embedded, showMissingPermissions, showExpanded, status.caption, status.phase]);

  // Poll permission grants while the macOS permissions drawer is visible so it clears automatically.
  useEffect(() => {
    if (!showMissingPermissions || props.initialStatus) return;
    let alive = true;
    const timer = window.setInterval(() => {
      void ipc
        .handsfreeStatus()
        .then((s) => {
          if (alive) setStatus(s);
        })
        .catch(() => undefined);
    }, 2000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [showMissingPermissions, props.initialStatus]);

  // Sync live status & open events from Rust backend.
  useEffect(() => {
    if (props.initialStatus) return;
    let alive = true;
    void ipc
      .handsfreeStatus()
      .then((s) => {
        if (!alive) return;
        setStatus(s);
        setMode(s.mode);
        setSpeed(s.speed);
        if (!s.supportsVision) {
          void ipc
            .handsfreeListVisionModels()
            .then((list) => alive && setVisionModels(list))
            .catch(() => undefined);
        }
      })
      .catch(() => undefined);

    const unsubState = ipc.onHandsFreeState((s) => {
      if (!alive) return;
      setStatus(s);
      setMode(s.mode);
      setSpeed(s.speed);
      if (!s.supportsVision) {
        void ipc
          .handsfreeListVisionModels()
          .then((list) => alive && setVisionModels(list))
          .catch(() => undefined);
      }
    });

    const unsubOpened = listen<{ status: HandsFreeStatus }>("handsfree-opened", (e) => {
      if (!alive) return;
      setStatus(e.payload.status);
      setMode(e.payload.status.mode);
      setSpeed(e.payload.status.speed);
      setLocalError(null);
      requestAnimationFrame(() => inputRef.current?.focus());
    });

    const unsubDelta = listen<{ id: string; text: string }>("dictate-live-delta", (e) => {
      if (!alive) return;
      if (voiceIdRef.current && e.payload.id === voiceIdRef.current) {
        setLiveWords(e.payload.text);
        setInput(e.payload.text);
      }
    });

    return () => {
      alive = false;
      void unsubState.then((u) => u());
      void unsubOpened.then((u) => u());
      void unsubDelta.then((u) => u());
    };
  }, [props.initialStatus]);

  function stopMicHardware() {
    procRef.current?.disconnect();
    procRef.current = null;
    if (audioCtxRef.current) {
      void audioCtxRef.current.close().catch(() => undefined);
      audioCtxRef.current = null;
    }
    if (streamRef.current) {
      for (const track of streamRef.current.getTracks()) track.stop();
      streamRef.current = null;
    }
    setLevel(0);
    setListening(false);
  }

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
      const id = voiceIdRef.current;
      voiceIdRef.current = null;
      stopMicHardware();
      if (id) {
        void ipc.handsfreeVoiceCancel(id).catch(() => undefined);
      }
    };
  }, []);

  async function submitText(textOverride?: string) {
    const text = (textOverride ?? input).trim();
    if (!text) return;
    setLocalError(null);
    setInput("");
    setLiveWords("");
    try {
      if (active) {
        const next = await ipc.handsfreeSteer(text);
        setStatus(next);
      } else {
        const next = await ipc.handsfreeStartTask(text, mode, speed);
        setStatus(next);
      }
    } catch (err) {
      const msg =
        err && typeof err === "object" && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err);
      setLocalError(msg);
    }
  }

  async function toggleMic() {
    if (listening) {
      const id = voiceIdRef.current;
      voiceIdRef.current = null;
      stopMicHardware();
      if (!id) return;
      try {
        const finalText = await ipc.handsfreeVoiceCommit(id);
        const chosen = finalText.trim() || liveWords.trim();
        if (chosen) {
          await submitText(chosen);
        }
      } catch (err) {
        const fallback = liveWords.trim();
        if (fallback) {
          await submitText(fallback);
        } else {
          setLocalError(
            err && typeof err === "object" && "message" in err
              ? String((err as { message: unknown }).message)
              : String(err),
          );
        }
      }
      return;
    }

    if (startingMicRef.current) return;
    startingMicRef.current = true;
    setLocalError(null);
    const id = `hf-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    let localStream: MediaStream | null = null;
    let voiceStarted = false;
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      localStream = stream;
      if (!aliveRef.current) {
        for (const track of stream.getTracks()) track.stop();
        return;
      }
      await ipc.handsfreeVoiceStart(id);
      voiceStarted = true;
      if (!aliveRef.current) {
        for (const track of stream.getTracks()) track.stop();
        void ipc.handsfreeVoiceCancel(id).catch(() => undefined);
        return;
      }
      voiceIdRef.current = id;
      streamRef.current = stream;
      const ctx = new AudioContext({ sampleRate: 16000 });
      audioCtxRef.current = ctx;
      const src = ctx.createMediaStreamSource(stream);
      const proc = ctx.createScriptProcessor(4096, 1, 1);
      procRef.current = proc;
      proc.onaudioprocess = (ev) => {
        if (voiceIdRef.current !== id) return;
        const ch = ev.inputBuffer.getChannelData(0);
        let sum = 0;
        const pcm = new Uint8Array(ch.length * 2);
        const view = new DataView(pcm.buffer);
        for (let i = 0; i < ch.length; i++) {
          const s = Math.max(-1, Math.min(1, ch[i] ?? 0));
          sum += s * s;
          view.setInt16(i * 2, s < 0 ? s * 0x8000 : s * 0x7fff, true);
        }
        const rms = Math.sqrt(sum / Math.max(1, ch.length));
        setLevel(Math.min(1, rms * 5));
        void ipc.handsfreeVoiceAppend(id, Array.from(pcm)).catch(() => undefined);
      };
      src.connect(proc);
      proc.connect(ctx.destination);
      setListening(true);
      setLiveWords("");
    } catch (err) {
      if (localStream) {
        for (const track of localStream.getTracks()) track.stop();
        if (streamRef.current === localStream) streamRef.current = null;
      }
      stopMicHardware();
      if (voiceStarted || voiceIdRef.current === id) {
        void ipc.handsfreeVoiceCancel(id).catch(() => undefined);
        if (voiceIdRef.current === id) voiceIdRef.current = null;
      }
      if (aliveRef.current) {
        setLocalError(
          err && typeof err === "object" && "message" in err
            ? String((err as { message: unknown }).message)
            : HANDS_FREE.micAccessFailed,
        );
      }
    } finally {
      startingMicRef.current = false;
    }
  }

  async function handleStop() {
    if (voiceIdRef.current) {
      const id = voiceIdRef.current;
      voiceIdRef.current = null;
      stopMicHardware();
      void ipc.handsfreeVoiceCancel(id).catch(() => undefined);
    }
    setLocalError(null);
    try {
      const next = await ipc.handsfreeStop();
      setStatus(next);
    } catch {
      // Ignore stop error in preview.
    }
  }

  async function handleConfirm(decision: HandsFreeConfirmDecision) {
    const pending = status.pendingConfirmation;
    if (!pending) return;
    try {
      const next = await ipc.handsfreeConfirmAction(pending.id, decision);
      setStatus(next);
    } catch (err) {
      setLocalError(String(err));
    }
  }

  async function handleLoadVisionModel(path: string) {
    setLoadingModelPath(path);
    setLocalError(null);
    try {
      const next = await ipc.handsfreeLoadVisionModel(path);
      setStatus(next);
    } catch (err) {
      setLocalError(
        err && typeof err === "object" && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err),
      );
    } finally {
      setLoadingModelPath(null);
    }
  }

  // Double-Esc brake: Esc twice within 1s stops immediately; single Esc when idle closes pill.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      const now = Date.now();
      if (now - lastEscRef.current < DOUBLE_ESC_MS) {
        lastEscRef.current = 0;
        e.preventDefault();
        void handleStop();
        return;
      }
      lastEscRef.current = now;
      if (!active && !listening && !props.embedded) {
        void ipc.handsfreeClose().catch(() => undefined);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  const latencyText = formatLatency(status.lastLatencyMs);
  const canSubmit = input.trim().length > 0;

  return (
    <div
      className="w-full max-w-[640px] rounded-2xl border border-border bg-surface/95 text-fg shadow-xl backdrop-blur-xl"
      data-testid="handsfree-pill"
      data-phase={status.phase}
      role="region"
      aria-label={HANDS_FREE.title}
    >
      {/* Primary compact capsule row */}
      <div className="flex items-center gap-2 px-3 py-2.5">
        <StatusOrb phase={status.phase} listening={listening} level={level} />

        {/* Live Voice toggle */}
        <button
          type="button"
          onClick={() => void toggleMic()}
          aria-label={listening ? HANDS_FREE.controls.micStop : HANDS_FREE.controls.micStart}
          aria-pressed={listening}
          className={
            `inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full transition-colors ${FOCUS_RING} ` +
            (listening
              ? "bg-danger text-danger-fg hover:bg-danger-hover"
              : "bg-bg-muted text-fg hover:bg-accent/15 hover:text-accent")
          }
        >
          {listening ? <MicOff size={15} aria-hidden /> : <Mic size={15} aria-hidden />}
        </button>

        {/* Text / steering input */}
        <form
          className="flex min-w-0 flex-1 items-center gap-1.5"
          onSubmit={(e) => {
            e.preventDefault();
            void submitText();
          }}
        >
          <input
            ref={inputRef}
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            placeholder={
              listening
                ? HANDS_FREE.listeningLine
                : active
                  ? HANDS_FREE.placeholderSteer
                  : HANDS_FREE.placeholderIdle
            }
            aria-label={active ? HANDS_FREE.placeholderSteer : HANDS_FREE.placeholderIdle}
            className={`min-w-0 flex-1 bg-transparent text-sm text-fg placeholder:text-fg-muted focus:outline-none`}
          />
          {canSubmit && (
            <button
              type="submit"
              aria-label={active ? HANDS_FREE.controls.steer : HANDS_FREE.controls.send}
              className={`inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-accent text-accent-fg transition-colors hover:opacity-90 ${FOCUS_RING}`}
            >
              <ArrowUp size={14} aria-hidden />
            </button>
          )}
        </form>

        {/* Compact mode switcher: Do it vs Guide me */}
        <div
          className="flex shrink-0 items-center rounded-full border border-border bg-bg-muted p-0.5"
          role="group"
          aria-label={HANDS_FREE.defaultModeLabel}
        >
          <button
            type="button"
            onClick={() => setMode("act")}
            aria-pressed={mode === "act"}
            className={`inline-flex items-center gap-1 rounded-full px-2 py-1 text-xs font-medium transition-colors ${FOCUS_RING} ${
              mode === "act"
                ? "bg-surface text-fg shadow-sm"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            <Hand size={12} aria-hidden />
            <span>{HANDS_FREE.modes.act}</span>
          </button>
          <button
            type="button"
            onClick={() => setMode("guide")}
            aria-pressed={mode === "guide"}
            className={`inline-flex items-center gap-1 rounded-full px-2 py-1 text-xs font-medium transition-colors ${FOCUS_RING} ${
              mode === "guide"
                ? "bg-surface text-fg shadow-sm"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            <Eye size={12} aria-hidden />
            <span>{HANDS_FREE.modes.guide}</span>
          </button>
        </div>

        {/* Speed cycle pill */}
        <button
          type="button"
          onClick={() => setSpeed(nextSpeed(speed))}
          aria-label={`${HANDS_FREE.speedLabel}: ${HANDS_FREE.speeds[speed]}`}
          className={`hidden shrink-0 items-center gap-1 rounded-full border border-border bg-bg-muted px-2 py-1 text-xs font-medium text-fg-muted transition-colors hover:text-fg sm:inline-flex ${FOCUS_RING}`}
        >
          <Zap size={12} aria-hidden className={speed === "turbo" ? "text-warning" : ""} />
          <span>{HANDS_FREE.speeds[speed]}</span>
        </button>

        {/* Close button */}
        {!props.embedded && (
          <button
            type="button"
            onClick={() => void ipc.handsfreeClose().catch(() => undefined)}
            aria-label={HANDS_FREE.controls.close}
            className={`inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-fg-muted transition-colors hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
          >
            <X size={14} aria-hidden />
          </button>
        )}
      </div>

      {/* Live status ticker while working / guiding / done */}
      {(active || status.phase === "done") && status.phase !== "confirming" && status.phase !== "paused" && (
        <div className="flex items-center justify-between gap-2 border-t border-border/70 px-3 py-2 text-xs">
          <div className="flex min-w-0 items-center gap-2 text-fg-muted">
            <span className="truncate font-medium text-fg">
              {status.caption || status.goal}
            </span>
            {status.stepIndex > 0 && (
              <span className="shrink-0 tabular-nums text-fg-muted">
                · {status.stepIndex}/{status.maxSteps}
              </span>
            )}
            {latencyText && (
              <span className="shrink-0 tabular-nums text-fg-muted">· {latencyText}</span>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            {status.phase === "guiding" && (
              <button
                type="button"
                onClick={() => void ipc.handsfreeNextGuide().catch(() => undefined)}
                className={`inline-flex items-center gap-1.5 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg hover:opacity-90 ${FOCUS_RING}`}
              >
                <span>{HANDS_FREE.controls.nextStep}</span>
                <ArrowRight size={12} aria-hidden />
              </button>
            )}
            {(status.phase === "thinking" || status.phase === "acting") && (
              <button
                type="button"
                onClick={() => void ipc.handsfreePause().then(setStatus).catch(() => undefined)}
                className={`inline-flex items-center gap-1.5 rounded-full border border-border bg-bg-muted px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg ${FOCUS_RING}`}
              >
                <Pause size={12} aria-hidden />
                <span>{HANDS_FREE.controls.pause}</span>
              </button>
            )}
            {active && (
              <button
                type="button"
                onClick={() => void handleStop()}
                className={`inline-flex items-center gap-1.5 rounded-full bg-danger px-2.5 py-1 text-xs font-medium text-danger-fg hover:bg-danger-hover ${FOCUS_RING}`}
              >
                <Square size={11} aria-hidden />
                <span>{HANDS_FREE.controls.stop}</span>
              </button>
            )}
            {status.phase === "done" && (
              <button
                type="button"
                onClick={() => void handleStop()}
                className={`inline-flex items-center gap-1.5 rounded-full border border-border bg-bg-muted px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg ${FOCUS_RING}`}
              >
                <Check size={12} aria-hidden />
                <span>{HANDS_FREE.controls.done}</span>
              </button>
            )}
          </div>
        </div>
      )}

      {/* Sensitive-action / always-ask confirmation drawer */}
      {status.phase === "confirming" && status.pendingConfirmation && (
        <div
          className="space-y-2 border-t border-warning/40 bg-warning/10 px-3 py-2.5 rounded-b-2xl"
          role="alertdialog"
          aria-label={HANDS_FREE.confirmHeading}
        >
          <div className="flex items-start gap-2">
            <ShieldAlert size={16} aria-hidden className="mt-0.5 shrink-0 text-warning" />
            <div className="min-w-0 flex-1 text-xs">
              <p className="font-semibold text-fg">{status.pendingConfirmation.summary}</p>
              <p className="text-fg-muted">{status.pendingConfirmation.reason}</p>
            </div>
          </div>
          <div className="flex items-center justify-end gap-1.5">
            <button
              type="button"
              onClick={() => void handleConfirm("stop")}
              className={`inline-flex items-center gap-1.5 rounded-full bg-danger px-2.5 py-1 text-xs font-medium text-danger-fg hover:bg-danger-hover ${FOCUS_RING}`}
            >
              <Square size={11} aria-hidden />
              <span>{HANDS_FREE.controls.stop}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleConfirm("skip")}
              className={`inline-flex items-center gap-1.5 rounded-full border border-border bg-surface px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg-muted ${FOCUS_RING}`}
            >
              <span>{HANDS_FREE.controls.skip}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleConfirm("allow")}
              className={`inline-flex items-center gap-1.5 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg hover:opacity-90 ${FOCUS_RING}`}
            >
              <Check size={12} aria-hidden />
              <span>{HANDS_FREE.controls.allowOnce}</span>
            </button>
          </div>
        </div>
      )}

      {/* Paused banner (manual pause or automatic mouse takeover) */}
      {status.phase === "paused" && (
        <div className="flex items-center justify-between gap-2 border-t border-warning/40 bg-warning/10 px-3 py-2.5 rounded-b-2xl text-xs">
          <div className="min-w-0">
            <p className="font-semibold text-fg">{HANDS_FREE.pausedHeading}</p>
            <p className="truncate text-fg-muted">{status.pausedReason}</p>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => void ipc.handsfreeResume().then(setStatus).catch(() => undefined)}
              className={`inline-flex items-center gap-1.5 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg hover:opacity-90 ${FOCUS_RING}`}
            >
              <Play size={12} aria-hidden />
              <span>{HANDS_FREE.controls.resume}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleStop()}
              className={`inline-flex items-center gap-1.5 rounded-full bg-danger px-2.5 py-1 text-xs font-medium text-danger-fg hover:bg-danger-hover ${FOCUS_RING}`}
            >
              <Square size={11} aria-hidden />
              <span>{HANDS_FREE.controls.stop}</span>
            </button>
          </div>
        </div>
      )}

      {/* No vision model loaded drawer with 1-click loader */}
      {showNoVision && (
        <div className="space-y-2 border-t border-border/70 px-3 py-2.5 text-xs">
          <div className="flex items-start justify-between gap-2">
            <div className="min-w-0">
              <p className="font-semibold text-fg">{HANDS_FREE.noVisionTitle}</p>
              <p className="text-fg-muted">{HANDS_FREE.noVisionBody}</p>
            </div>
            <button
              type="button"
              onClick={() => void ipc.handsfreeOpenMain("models").catch(() => undefined)}
              className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border border-border bg-bg-muted px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg ${FOCUS_RING}`}
            >
              <Sparkles size={12} aria-hidden />
              <span>{HANDS_FREE.noVisionBrowse}</span>
            </button>
          </div>
          {visionModels.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {visionModels.slice(0, 3).map((m) => (
                <button
                  key={m.path}
                  type="button"
                  disabled={loadingModelPath !== null}
                  onClick={() => void handleLoadVisionModel(m.path)}
                  className={`inline-flex items-center gap-1.5 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg hover:opacity-90 disabled:opacity-60 ${FOCUS_RING}`}
                >
                  {loadingModelPath === m.path ? (
                    <Loader2 size={12} aria-hidden className="animate-spin" />
                  ) : (
                    <Play size={11} aria-hidden />
                  )}
                  <span>
                    Load {m.name} ({formatBytes(m.sizeBytes)})
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Missing macOS Screen Recording / Accessibility permissions drawer */}
      {showMissingPermissions && !active && (
        <div
          className="space-y-2 border-t border-warning/40 bg-warning/10 px-3 py-2.5 text-xs rounded-b-2xl"
          role="region"
          aria-label={HANDS_FREE.permissionsTitle}
        >
          <div className="flex items-start gap-2">
            <ShieldAlert size={16} aria-hidden className="mt-0.5 shrink-0 text-warning" />
            <div className="min-w-0 flex-1 space-y-1">
              <p className="font-semibold text-fg">{HANDS_FREE.permissionsTitle}</p>
              <p className="text-fg-muted">{HANDS_FREE.permissionsBody}</p>
              <div className="flex flex-wrap gap-x-3 gap-y-1 pt-0.5">
                <span className={screenOk ? "text-success font-medium" : "text-warning font-medium"}>
                  {HANDS_FREE.permissionsScreen}:{" "}
                  {screenOk ? HANDS_FREE.permissionsGranted : HANDS_FREE.permissionsNeeded}
                </span>
                {(mode === "act" || !axOk) && (
                  <span className={axOk ? "text-success font-medium" : "text-warning font-medium"}>
                    {HANDS_FREE.permissionsAccessibility}:{" "}
                    {axOk
                      ? HANDS_FREE.permissionsGranted
                      : mode === "act"
                        ? HANDS_FREE.permissionsNeededAct
                        : HANDS_FREE.permissionsNeeded}
                  </span>
                )}
              </div>
              {!screenOk && (
                <p className="text-fg-muted">{HANDS_FREE.permissionsRestartHint}</p>
              )}
            </div>
          </div>
          <div className="flex flex-wrap items-center justify-end gap-1.5">
            <button
              type="button"
              onClick={() =>
                void ipc
                  .handsfreeStatus()
                  .then((next) => setStatus(next))
                  .catch(() => undefined)
              }
              className={`inline-flex items-center gap-1 rounded-full border border-border bg-surface px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg-muted ${FOCUS_RING}`}
            >
              {HANDS_FREE.permissionsCheckAgain}
            </button>
            {!screenOk && (
              <button
                type="button"
                onClick={() =>
                  void ipc
                    .handsfreeRequestPermissions("screen", true)
                    .then((next) => setStatus(next))
                    .catch((err) => setLocalError(String(err)))
                }
                className={`inline-flex items-center gap-1 rounded-full border border-border bg-surface px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg-muted ${FOCUS_RING}`}
              >
                {HANDS_FREE.permissionsOpenScreen}
              </button>
            )}
            {!axOk && (
              <button
                type="button"
                onClick={() =>
                  void ipc
                    .handsfreeRequestPermissions("accessibility", true)
                    .then((next) => setStatus(next))
                    .catch((err) => setLocalError(String(err)))
                }
                className={`inline-flex items-center gap-1 rounded-full border border-border bg-surface px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg-muted ${FOCUS_RING}`}
              >
                {HANDS_FREE.permissionsOpenAccessibility}
              </button>
            )}
            <button
              type="button"
              onClick={() =>
                void ipc
                  .handsfreeRequestPermissions(mode === "guide" ? "screen" : "all", false)
                  .then((next) => setStatus(next))
                  .catch((err) => setLocalError(String(err)))
              }
              className={`inline-flex items-center gap-1.5 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg hover:opacity-90 ${FOCUS_RING}`}
            >
              {HANDS_FREE.permissionsRequest}
            </button>
          </div>
        </div>
      )}

      {/* Unsupported OS notice */}
      {!status.computerAvailable && !showNoVision && (
        <div className="border-t border-border/70 px-3 py-2 text-xs text-fg-muted">
          <span className="font-medium text-fg">{HANDS_FREE.unsupportedOsTitle}.</span>{" "}
          {HANDS_FREE.unsupportedOsBody}
        </div>
      )}

      {/* Error banner */}
      {(status.phase === "error" || localError) && (
        <div className="flex items-center justify-between gap-2 border-t border-danger/30 bg-danger/10 px-3 py-2 rounded-b-2xl text-xs">
          <p className="min-w-0 break-words line-clamp-3 text-danger font-medium">
            {localError ?? status.error ?? HANDS_FREE.errorHeading}
          </p>
          <button
            type="button"
            onClick={() => {
              setLocalError(null);
              void handleStop();
            }}
            className={`inline-flex shrink-0 items-center gap-1 rounded-full border border-border bg-surface px-2 py-0.5 text-xs text-fg hover:bg-bg-muted ${FOCUS_RING}`}
          >
            Dismiss
          </button>
        </div>
      )}
    </div>
  );
}
