// [0.8.7] Hands Free flagship floating capsule: voice-first AudioWorklet + VAD control,
// live local TTS playback, zero permission nags, and calm obsidian/frosted glass UI.
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowRight,
  ArrowUp,
  Check,
  Eye,
  Hand,
  Loader2,
  Pause,
  Play,
  ShieldAlert,
  SlidersHorizontal,
  Square,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import * as ipc from "../lib/ipc";
import {
  HANDSFREE_MIC_EVENT,
  HANDSFREE_MIC_STORAGE_KEY,
  loadHandsFreeMicId,
  saveHandsFreeMicId,
} from "../lib/dictate/devices";
import type {
  HandsFreeConfirmDecision,
  HandsFreeMode,
  HandsFreeSpeed,
  HandsFreeStatus,
  HandsFreeVisionModel,
} from "../lib/types";
import { HANDS_FREE } from "../lib/words";
import { useWindowAppearance } from "../lib/useWindowAppearance";
import { DEFAULT_HANDSFREE_STATUS, isHandsFreeActive } from "../store/handsfree";
import { FOCUS_RING } from "../components/ui/styles";
import { HandsFreeOrb } from "./HandsFreeOrb";
import { HandsFreeModelsTray } from "./HandsFreeModelsTray";
import { clearRecentGoals, loadRecentGoals, pushRecentGoal } from "./recentGoals";
import { matchVoiceControlCommand } from "./voiceCommands";
import { useHandsFreeVoice } from "./useHandsFreeVoice";
import { useHandsFreeSpeech } from "./useHandsFreeSpeech";

const DOUBLE_ESC_MS = 1000;

function formatLatency(ms: number | null): string | null {
  if (ms === null || !Number.isFinite(ms)) return null;
  if (ms < 1000) return `${Math.round(ms)}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}

function capsuleModifier(
  phase: HandsFreeStatus["phase"],
  listening: boolean,
  speaking: boolean,
  hasError: boolean,
): string {
  if (hasError || phase === "error") return "hf-capsule--error";
  if (listening) return "hf-capsule--listening";
  if (speaking) return "hf-capsule--speaking";
  if (phase === "acting" || phase === "confirming" || phase === "paused") return "hf-capsule--acting";
  if (phase === "thinking") return "hf-capsule--thinking";
  if (phase === "guiding") return "hf-capsule--guiding";
  if (phase === "done") return "hf-capsule--done";
  return "";
}

/**
 * Floating bottom-center Hands Free capsule. Accepts optional `initialStatus` / `previewModels` /
 * `previewListening` / `previewTrayOpen` so preview and Vitest tests render every state cleanly.
 */
export function HandsFreePill(props: {
  initialStatus?: HandsFreeStatus;
  previewModels?: HandsFreeVisionModel[];
  previewListening?: boolean;
  previewTrayOpen?: boolean;
  embedded?: boolean;
}) {
  useWindowAppearance();
  const [status, setStatus] = useState<HandsFreeStatus>(
    props.initialStatus ?? DEFAULT_HANDSFREE_STATUS,
  );
  const [mode, setMode] = useState<HandsFreeMode>(props.initialStatus?.mode ?? "act");
  const [speed, setSpeed] = useState<HandsFreeSpeed>(props.initialStatus?.speed ?? "balanced");
  const [selectedMicId, setSelectedMicId] = useState<string | null>(() => loadHandsFreeMicId());
  const [recentGoals, setRecentGoals] = useState<string[]>(() => loadRecentGoals());
  const [input, setInput] = useState("");
  const [trayOpen, setTrayOpen] = useState(Boolean(props.previewTrayOpen));
  const [visionModels, setVisionModels] = useState<HandsFreeVisionModel[]>(
    props.previewModels ?? [],
  );
  const [loadingModelPath, setLoadingModelPath] = useState<string | null>(null);
  const [installingKind, setInstallingKind] = useState<"speech" | "voice" | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);

  const rootRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const lastEscRef = useRef<number>(0);

  const active = isHandsFreeActive(status);
  const showNoVision =
    !status.supportsVision && status.phase !== "acting" && status.phase !== "guiding";
  const showTray = trayOpen || showNoVision;
  const hasEngineGap =
    !status.supportsVision || !status.voiceReady || !status.speechReady;
  const voiceWarming = Boolean(status.voiceLoading || status.speechLoading);

  const speech = useHandsFreeSpeech(status, Boolean(props.initialStatus));

  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === HANDSFREE_MIC_STORAGE_KEY || e.key === null) {
        setSelectedMicId(loadHandsFreeMicId());
      }
    };
    const onMicChanged = (e: Event) => {
      const detail = (e as CustomEvent<string | null>).detail;
      setSelectedMicId(detail ?? loadHandsFreeMicId());
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(HANDSFREE_MIC_EVENT, onMicChanged);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(HANDSFREE_MIC_EVENT, onMicChanged);
    };
  }, []);

  /** Tasks sent and not answered yet: the first word of one comes only once its model loads. */
  const startingRef = useRef(0);
  const voiceActionRef = useRef<(action: "stop" | "pause" | "resume" | "next" | "skip") => Promise<void>>(
    async () => undefined,
  );

  const submitText = useCallback(
    async (textOverride?: string, fromVoice = false) => {
      const text = (textOverride ?? input).trim();
      if (!text) return;
      setLocalError(null);
      // Spoken words never were in the box: what is typed there stays.
      if (!fromVoice) setInput("");
      if (active && fromVoice) {
        const cmd = matchVoiceControlCommand(text, status.phase);
        if (cmd) {
          await voiceActionRef.current(cmd);
          return;
        }
      }
      speech.stopSpeaking();
      const forgetSpokenBefore = speech.markSpoken();
      try {
        let next: HandsFreeStatus;
        if (active) {
          next = await ipc.handsfreeSteer(text);
        } else {
          setRecentGoals(pushRecentGoal(text));
          startingRef.current += 1;
          try {
            next = await ipc.handsfreeStartTask(text, mode, speed);
          } finally {
            startingRef.current -= 1;
          }
        }
        // Only once it was taken: refused, the task before is still on screen, and was read out.
        // What its own state event had read aloud meanwhile is not read again.
        forgetSpokenBefore();
        setStatus(next);
      } catch (err) {
        const msg =
          err && typeof err === "object" && "message" in err
            ? String((err as { message: unknown }).message)
            : String(err);
        setLocalError(msg);
      }
    },
    [active, input, mode, speech, speed, status.phase],
  );

  const voice = useHandsFreeVoice({
    deviceId: selectedMicId,
    embedded: props.embedded,
    onTranscript: (text) => submitText(text, true),
    onError: (msg) => setLocalError(msg),
  });

  // Pause VAD hearing (with a 400ms tail guard) while local TTS speaks so speaker output
  // never feeds back into the microphone as a false user command.
  const { setSpeaking } = voice;
  useEffect(() => {
    setSpeaking(speech.speaking);
  }, [speech.speaking, setSpeaking]);

  // Measure rendered capsule height (plus shadow padding) and grow upward cleanly.
  useLayoutEffect(() => {
    if (props.embedded || !rootRef.current) return;
    const node = rootRef.current;
    const sendSize = () => {
      const h = Math.ceil(node.getBoundingClientRect().height + 32);
      void ipc.handsfreeResize(h).catch(() => undefined);
    };
    sendSize();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(sendSize);
    ro.observe(node);
    return () => ro.disconnect();
  }, [
    props.embedded,
    showTray,
    status.phase,
    status.caption,
    status.pendingConfirmation,
    status.error,
    localError,
  ]);

  // Sync live status, warm installed voice/speech models, and listen for backend updates.
  const stopListeningRef = useRef(voice.stopListening);
  const stopSpeakingRef = useRef(speech.stopSpeaking);
  useEffect(() => {
    stopListeningRef.current = voice.stopListening;
    stopSpeakingRef.current = speech.stopSpeaking;
  }, [voice.stopListening, speech.stopSpeaking]);

  useEffect(() => {
    if (props.initialStatus) return;
    let alive = true;
    const syncModels = (s: HandsFreeStatus) => {
      if (!s.supportsVision) {
        void ipc
          .handsfreeListVisionModels()
          .then((list) => alive && setVisionModels(list))
          .catch(() => undefined);
      }
    };

    void ipc
      .handsfreeStatus()
      .then((s) => {
        if (!alive) return;
        setStatus(s);
        setMode(s.mode);
        setSpeed(s.speed);
        syncModels(s);
      })
      .catch(() => undefined);

    // A model loaded or unloaded in the main window reaches the still open pill here.
    const onFocus = () => {
      void ipc
        .handsfreeStatus()
        .then((s) => {
          if (!alive) return;
          setStatus(s);
          syncModels(s);
        })
        .catch(() => undefined);
    };
    window.addEventListener("focus", onFocus);

    void ipc.handsfreePrepareVoice?.().catch(() => undefined);

    const unsubState = ipc.onHandsFreeState((s) => {
      if (!alive) return;
      setStatus(s);
      if (isHandsFreeActive(s)) {
        setMode(s.mode);
        setSpeed(s.speed);
      }
      syncModels(s);
    });

    const unsubOpened = listen<{ status: HandsFreeStatus }>("handsfree-opened", (e) => {
      if (!alive) return;
      setStatus(e.payload.status);
      setMode(e.payload.status.mode);
      setSpeed(e.payload.status.speed);
      setLocalError(null);
      syncModels(e.payload.status);
      void ipc.handsfreePrepareVoice?.().catch(() => undefined);
      requestAnimationFrame(() => inputRef.current?.focus());
    });

    const unsubClosed = listen("handsfree-closed", () => {
      if (!alive) return;
      stopListeningRef.current();
      stopSpeakingRef.current();
    });

    return () => {
      alive = false;
      window.removeEventListener("focus", onFocus);
      void unsubState.then((u) => u());
      void unsubOpened.then((u) => u());
      void unsubClosed.then((u) => u());
    };
  }, [props.initialStatus]);

  // Poll while a voice/speech download is running so readiness chips stay fresh, and
  // automatically warm newly installed voice or speech models without reopening.
  const prevVoiceReadyRef = useRef(status.voiceReady);
  const prevSpeechReadyRef = useRef(status.speechReady);
  useEffect(() => {
    if (props.initialStatus) return;
    const justBecameReady =
      (!prevVoiceReadyRef.current && status.voiceReady) ||
      (!prevSpeechReadyRef.current && status.speechReady);
    prevVoiceReadyRef.current = status.voiceReady;
    prevSpeechReadyRef.current = status.speechReady;
    if (justBecameReady) {
      void ipc.handsfreePrepareVoice?.().catch(() => undefined);
    }
  }, [props.initialStatus, status.speechReady, status.voiceReady]);

  useEffect(() => {
    if (props.initialStatus) return;
    if (!status.voiceDownloading && !status.speechDownloading) return;
    let alive = true;
    const timer = window.setInterval(() => {
      void ipc
        .handsfreeStatus()
        .then((next) => {
          if (!alive) return;
          setStatus(next);
        })
        .catch(() => undefined);
    }, 2500);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [props.initialStatus, status.speechDownloading, status.voiceDownloading]);

  // When a vision model finishes loading while no-vision forced the tray open, close cleanly.
  const prevVisionRef = useRef(status.supportsVision);
  useEffect(() => {
    if (!prevVisionRef.current && status.supportsVision && !props.previewTrayOpen) {
      setTrayOpen(false);
    }
    prevVisionRef.current = status.supportsVision;
  }, [props.previewTrayOpen, status.supportsVision]);

  async function handleStop() {
    voice.stopListening();
    speech.stopSpeaking();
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

  async function handleInstallVoice(kind: "speech" | "voice") {
    setInstallingKind(kind);
    setLocalError(null);
    try {
      const next = await ipc.handsfreeInstallVoice(kind);
      setStatus(next);
    } catch (err) {
      setLocalError(
        err && typeof err === "object" && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err),
      );
    } finally {
      setInstallingKind(null);
    }
  }

  const handleClose = useCallback(() => {
    voice.stopListening();
    speech.stopSpeaking();
    // A run must not go on, or wait for an answer, with its Stop button out of sight.
    if (active || startingRef.current > 0) {
      void ipc
        .handsfreeStop()
        .then(setStatus)
        .catch(() => undefined);
    }
    void ipc.handsfreeClose().catch(() => undefined);
  }, [active, speech, voice]);

  useEffect(() => {
    voiceActionRef.current = async (action) => {
      switch (action) {
        case "stop":
          await handleStop();
          break;
        case "pause":
          await ipc.handsfreePause().then(setStatus).catch(() => undefined);
          break;
        case "resume":
          await ipc.handsfreeResume().then(setStatus).catch(() => undefined);
          break;
        case "next":
          await ipc.handsfreeNextGuide().catch(() => undefined);
          break;
        case "skip":
          await handleConfirm("skip");
          break;
      }
    };
  });

  // Double-Esc emergency brake; single Esc when idle closes capsule cleanly; Mod+Shift+M toggles mic.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase() === "m") {
        e.preventDefault();
        voice.toggleListening();
        return;
      }
      if (e.key !== "Escape") return;
      const now = Date.now();
      if (now - lastEscRef.current < DOUBLE_ESC_MS) {
        lastEscRef.current = 0;
        e.preventDefault();
        void handleStop();
        return;
      }
      lastEscRef.current = now;
      if (!active && !voice.listening && !props.embedded) {
        handleClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  const isListeningUI = Boolean(props.previewListening) || voice.listening;
  const hasError = status.phase === "error" || Boolean(localError);
  const latencyText = formatLatency(status.lastLatencyMs);
  const canSubmit = input.trim().length > 0;
  const showTicker =
    (active || status.phase === "done") &&
    status.phase !== "confirming" &&
    status.phase !== "paused";
  const progressPct =
    status.maxSteps > 0 ? Math.min(100, Math.round((status.stepIndex / status.maxSteps) * 100)) : 0;

  return (
    <div
      ref={rootRef}
      className={`hf-capsule w-full max-w-[580px] overflow-hidden rounded-[26px] text-fg ${capsuleModifier(
        status.phase,
        isListeningUI,
        speech.speaking,
        hasError,
      )}`}
      data-testid="handsfree-pill"
      data-phase={status.phase}
      data-tauri-drag-region
      role="region"
      aria-label={HANDS_FREE.title}
    >
      {/* Subtle luminous progress bar while working */}
      {(status.phase === "thinking" || status.phase === "acting" || status.phase === "guiding") && (
        <div className="relative h-[2px] w-full overflow-hidden bg-border/30" aria-hidden>
          <div className="hf-aurora-bar absolute inset-y-0 left-0 w-full" />
          <div
            className="h-full bg-accent/70 transition-[width] duration-300"
            style={{ width: `${progressPct}%` }}
          />
        </div>
      )}

      {/* Primary sleek capsule row */}
      <div className="flex min-h-[58px] items-center gap-2.5 px-2.5 py-2" data-tauri-drag-region>
        <HandsFreeOrb
          phase={status.phase}
          listening={isListeningUI}
          hearing={voice.hearing || Boolean(props.previewListening)}
          transcribing={voice.transcribing}
          speaking={speech.speaking}
          level={props.previewListening ? 0.68 : voice.level}
          onClick={voice.toggleListening}
        />

        <form
          className="flex min-w-0 flex-1 items-center gap-2"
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
              voice.transcribing
                ? voice.liveWords || HANDS_FREE.thinkingVoiceLine
                : voice.hearing
                  ? voice.liveWords || HANDS_FREE.hearingLine
                  : isListeningUI
                    ? HANDS_FREE.listeningLine
                    : active
                      ? HANDS_FREE.placeholderSteer
                      : HANDS_FREE.placeholderIdle
            }
            aria-label={active ? HANDS_FREE.placeholderSteer : HANDS_FREE.placeholderIdle}
            className="min-w-0 flex-1 bg-transparent text-sm leading-snug text-fg placeholder:text-fg-muted/85 focus:outline-none"
          />
          {canSubmit && (
            <button
              type="submit"
              aria-label={active ? HANDS_FREE.controls.steer : HANDS_FREE.controls.send}
              className={`inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-accent text-accent-fg shadow-sm transition-transform hover:scale-105 active:scale-95 ${FOCUS_RING}`}
            >
              <ArrowUp size={15} strokeWidth={2.2} aria-hidden />
            </button>
          )}
        </form>

        {/* Compact right-hand control cluster */}
        <div className="flex shrink-0 items-center gap-1">
          {!active && !canSubmit && (
            <button
              type="button"
              onClick={() => setMode((m) => (m === "act" ? "guide" : "act"))}
              aria-label={`${HANDS_FREE.defaultModeLabel}: ${HANDS_FREE.modes[mode]}`}
              className={`inline-flex h-7 items-center gap-1 rounded-full border border-border/70 bg-bg-muted/75 px-2.5 text-xs font-medium text-fg transition-colors hover:bg-surface ${FOCUS_RING}`}
            >
              {mode === "act" ? (
                <Hand size={11} className="text-warning" aria-hidden />
              ) : (
                <Eye size={11} className="text-accent" aria-hidden />
              )}
              <span>{HANDS_FREE.modeShort[mode]}</span>
            </button>
          )}

          {active && (
            <button
              type="button"
              onClick={() => void handleStop()}
              aria-label={HANDS_FREE.controls.stop}
              className={`inline-flex h-7 items-center gap-1 rounded-full bg-danger px-2.5 text-xs font-semibold text-danger-fg transition-colors hover:bg-danger-hover ${FOCUS_RING}`}
            >
              <Square size={10} fill="currentColor" aria-hidden />
              <span>{HANDS_FREE.controls.stop}</span>
            </button>
          )}

          <button
            type="button"
            onClick={speech.toggleMute}
            aria-label={speech.muted ? HANDS_FREE.controls.unmute : HANDS_FREE.controls.mute}
            aria-pressed={speech.muted}
            className={`relative inline-flex h-8 w-8 items-center justify-center rounded-full text-fg-muted transition-colors hover:bg-bg-muted/80 hover:text-fg ${FOCUS_RING}`}
          >
            {voiceWarming ? (
              <Loader2 size={14} className="animate-spin text-accent" aria-hidden />
            ) : speech.muted ? (
              <VolumeX size={15} aria-hidden />
            ) : (
              <Volume2
                size={15}
                className={speech.speaking ? "text-teal-500" : status.voiceReady ? "text-fg" : ""}
                aria-hidden
              />
            )}
          </button>

          <button
            type="button"
            onClick={() => setTrayOpen((v) => !v)}
            aria-label={showTray ? HANDS_FREE.controls.trayClose : HANDS_FREE.controls.trayOpen}
            aria-expanded={showTray}
            className={`relative inline-flex h-8 w-8 items-center justify-center rounded-full transition-colors hover:bg-bg-muted/80 hover:text-fg ${FOCUS_RING} ${
              showTray ? "bg-bg-muted text-fg" : "text-fg-muted"
            }`}
          >
            <SlidersHorizontal size={14} aria-hidden />
            {hasEngineGap && !showTray && (
              <span
                className="absolute top-1.5 right-1.5 h-1.5 w-1.5 rounded-full bg-warning"
                aria-hidden
              />
            )}
          </button>

          {!props.embedded && (
            <button
              type="button"
              onClick={handleClose}
              aria-label={HANDS_FREE.controls.close}
              className={`inline-flex h-8 w-8 items-center justify-center rounded-full text-fg-muted transition-colors hover:bg-bg-muted/80 hover:text-fg ${FOCUS_RING}`}
            >
              <X size={14} aria-hidden />
            </button>
          )}
        </div>
      </div>

      {/* Live status ticker */}
      {showTicker && (
        <div className="hf-drawer flex items-center justify-between gap-2 border-t px-3.5 py-2 text-xs">
          <div className="flex min-w-0 items-center gap-2">
            <span className="truncate font-medium text-fg">
              {status.caption || status.goal}
            </span>
            {status.stepIndex > 0 && (
              <span className="shrink-0 tabular-nums text-xs text-fg-muted">
                {status.stepIndex}/{status.maxSteps}
              </span>
            )}
            {latencyText && (
              <span className="shrink-0 rounded-full bg-bg-muted/80 px-1.5 py-0.5 tabular-nums text-xs font-medium text-fg-muted">
                {latencyText}
              </span>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            {status.phase === "guiding" && (
              <button
                type="button"
                onClick={() => void ipc.handsfreeNextGuide().catch(() => undefined)}
                className={`inline-flex items-center gap-1 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg hover:opacity-90 ${FOCUS_RING}`}
              >
                <span>{HANDS_FREE.controls.nextStep}</span>
                <ArrowRight size={11} aria-hidden />
              </button>
            )}
            {(status.phase === "thinking" || status.phase === "acting") && (
              <button
                type="button"
                onClick={() => void ipc.handsfreePause().then(setStatus).catch(() => undefined)}
                className={`inline-flex items-center gap-1 rounded-full border border-border/80 bg-bg-muted/80 px-2.5 py-1 text-xs font-medium text-fg hover:bg-surface ${FOCUS_RING}`}
              >
                <Pause size={11} aria-hidden />
                <span>{HANDS_FREE.controls.pause}</span>
              </button>
            )}
            {status.phase === "done" && (
              <button
                type="button"
                onClick={() => void handleStop()}
                className={`inline-flex items-center gap-1 rounded-full border border-border/80 bg-bg-muted/80 px-2.5 py-1 text-xs font-medium text-fg hover:bg-surface ${FOCUS_RING}`}
              >
                <Check size={11} className="text-success" aria-hidden />
                <span>{HANDS_FREE.controls.done}</span>
              </button>
            )}
          </div>
        </div>
      )}

      {/* Opt-in confirmation bar (only shown if user enables confirmSensitive in Settings) */}
      {status.phase === "confirming" && status.pendingConfirmation && (
        <div
          className="hf-drawer space-y-2 border-t bg-warning/10 px-3.5 py-2.5"
          role="alertdialog"
          aria-label={HANDS_FREE.confirmHeading}
        >
          <div className="flex items-start gap-2">
            <ShieldAlert size={15} aria-hidden className="mt-0.5 shrink-0 text-warning" />
            <div className="min-w-0 flex-1 text-xs">
              <p className="font-semibold text-fg">{status.pendingConfirmation.summary}</p>
              <p className="text-fg-muted">{status.pendingConfirmation.reason}</p>
            </div>
          </div>
          <div className="flex items-center justify-end gap-1.5">
            <button
              type="button"
              onClick={() => void handleConfirm("stop")}
              className={`inline-flex items-center gap-1 rounded-full bg-danger px-2.5 py-1 text-xs font-medium text-danger-fg transition-colors hover:bg-danger-hover ${FOCUS_RING}`}
            >
              <Square size={10} aria-hidden />
              <span>{HANDS_FREE.controls.stop}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleConfirm("skip")}
              className={`inline-flex items-center gap-1 rounded-full border border-border bg-surface px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg-muted ${FOCUS_RING}`}
            >
              <span>{HANDS_FREE.controls.skip}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleConfirm("allow")}
              className={`inline-flex items-center gap-1 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg hover:opacity-90 ${FOCUS_RING}`}
            >
              <Check size={11} aria-hidden />
              <span>{HANDS_FREE.controls.allowOnce}</span>
            </button>
          </div>
        </div>
      )}

      {/* Paused bar */}
      {status.phase === "paused" && (
        <div className="hf-drawer flex items-center justify-between gap-2 border-t bg-warning/10 px-3.5 py-2.5 text-xs">
          <div className="min-w-0">
            <p className="font-semibold text-fg">{HANDS_FREE.pausedHeading}</p>
            <p className="truncate text-fg-muted">{status.pausedReason}</p>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => void ipc.handsfreeResume().then(setStatus).catch(() => undefined)}
              className={`inline-flex items-center gap-1 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg hover:opacity-90 ${FOCUS_RING}`}
            >
              <Play size={11} aria-hidden />
              <span>{HANDS_FREE.controls.resume}</span>
            </button>
          </div>
        </div>
      )}

      {/* Collapsible models / voice / speech / mode / speed tray */}
      {showTray && (
        <HandsFreeModelsTray
          status={status}
          mode={mode}
          speed={speed}
          visionModels={visionModels}
          loadingModelPath={loadingModelPath}
          installingKind={installingKind}
          microphones={voice.microphones}
          selectedMicId={selectedMicId}
          activeMicLabel={voice.activeMicLabel}
          skippedLoopback={voice.skippedLoopback}
          recentGoals={active ? [] : recentGoals}
          onRunGoal={(goal) => void submitText(goal)}
          onClearRecentGoals={() => {
            clearRecentGoals();
            setRecentGoals([]);
          }}
          onSelectMic={(id) => {
            setSelectedMicId(id);
            saveHandsFreeMicId(id);
          }}
          onModeChange={setMode}
          onSpeedChange={setSpeed}
          onLoadVision={(path) => void handleLoadVisionModel(path)}
          onBrowseModels={() => void ipc.handsfreeOpenMain("models").catch(() => undefined)}
          onInstallVoice={(kind) => void handleInstallVoice(kind)}
          onOpenVoiceSettings={() => void ipc.handsfreeOpenMain("voice").catch(() => undefined)}
        />
      )}

      {/* Unsupported OS subtle note */}
      {!status.computerAvailable && !showNoVision && (
        <div className="hf-drawer border-t px-3.5 py-2 text-xs text-fg-muted">
          <span className="font-medium text-fg">{HANDS_FREE.unsupportedOsTitle}.</span>{" "}
          {HANDS_FREE.unsupportedOsBody}
        </div>
      )}

      {/* Slim error strip (with optional 1-tap OS settings link only when OS denied access) */}
      {hasError && (
        <div className="hf-drawer flex items-center justify-between gap-2 border-t bg-danger/10 px-3.5 py-2 text-xs">
          <p className="min-w-0 flex-1 break-words line-clamp-2 font-medium text-danger">
            {localError ?? status.error ?? status.caption ?? HANDS_FREE.errorHeading}
          </p>
          <div className="flex shrink-0 items-center gap-1.5">
            {status.errorCode === "permissions_required" && (
              <button
                type="button"
                onClick={() =>
                  void ipc
                    .handsfreeRequestPermissions("all", true)
                    .then(setStatus)
                    .catch(() => undefined)
                }
                className={`rounded-full border border-border bg-surface px-2.5 py-0.5 text-xs font-medium text-fg hover:bg-bg-muted ${FOCUS_RING}`}
              >
                {HANDS_FREE.controls.openMacSettings}
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                setLocalError(null);
                // Only a run that failed is cleared away: one still working goes on.
                if (status.phase === "error") void handleStop();
              }}
              className={`rounded-full border border-border bg-surface px-2.5 py-0.5 text-xs font-medium text-fg hover:bg-bg-muted ${FOCUS_RING}`}
            >
              Dismiss
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
