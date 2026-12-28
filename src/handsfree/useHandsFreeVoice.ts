// [0.8.8] Hands-free voice listener hook reusing the app's AudioWorklet + VAD engine
// (src/lib/talk/listener.ts) with live WebSocket streaming, batch transcription fallback,
// loopback/system-audio avoidance, disabled AGC, and echo-proof TTS pause with 400ms tail guard.
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import * as ipc from "../lib/ipc";
import { listMicrophones, type MicrophoneDevice } from "../lib/dictate/devices";
import { concat, RecorderError } from "../lib/dictate/recorder";
import { makeListener, type Listener } from "../lib/talk/listener";
import { talkPauseVad, type VadEvent } from "../lib/talk/vad";
import { cleanWords, dropWords } from "../store/talk";
import { HANDS_FREE } from "../lib/words";

const SAMPLE_RATE = 16_000;
const ECHO_TAIL_MS = 400;
/** The samples of one live append (64 KiB of them), as Talk's. */
const APPEND_MAX_SAMPLES = 32 * 1024;
/** The backend's answer to a sound with no words in it (a cough, a door): no failure. */
const NOTHING_HEARD = "dictate_nothing_heard";

function int16ToBytes(pcm: Int16Array): number[] {
  const bytes = new Uint8Array(pcm.buffer, pcm.byteOffset, pcm.byteLength);
  return Array.from(bytes);
}

/** Takes the oldest of the chunks waiting off their list, joined, as many as one append holds. */
function takeWaiting(waiting: Int16Array[]): Int16Array {
  let n = 0;
  let samples = 0;
  while (n < waiting.length && (n === 0 || samples + waiting[n]!.length <= APPEND_MAX_SAMPLES)) samples += waiting[n++]!.length;
  return concat(waiting.splice(0, n));
}

function errorMessage(err: unknown): string {
  if (err instanceof RecorderError) {
    switch (err.kind) {
      case "denied":
        return "Microphone access is blocked. Allow microphone access in your OS settings.";
      case "none":
        return "No microphone was detected.";
      case "busy":
        return "The microphone is currently busy in another app.";
      default:
        return HANDS_FREE.micAccessFailed;
    }
  }
  if (err && typeof err === "object" && "message" in err) {
    return String((err as { message: unknown }).message);
  }
  return String(err || HANDS_FREE.micAccessFailed);
}

function isNothingHeard(err: unknown): boolean {
  return !!err && typeof err === "object" && (err as { code?: unknown }).code === NOTHING_HEARD;
}

interface LiveUtterance {
  id: string;
  ready: Promise<boolean>;
  failed: boolean;
  ended: boolean;
  cancelled: boolean;
  /** Sound heard and not sent yet, in order. */
  waiting: Int16Array[];
  /** Done when every append asked for so far is. */
  tail: Promise<void>;
}

export interface UseHandsFreeVoiceOptions {
  deviceId?: string | null;
  onTranscript: (text: string) => void | Promise<void>;
  onError?: (msg: string) => void;
  embedded?: boolean;
}

export function useHandsFreeVoice(opts: UseHandsFreeVoiceOptions) {
  const [listening, setListening] = useState(false);
  const [hearing, setHearing] = useState(false);
  const [transcribing, setTranscribing] = useState(false);
  const [level, setLevel] = useState(0);
  const [liveWords, setLiveWords] = useState("");
  const [microphones, setMicrophones] = useState<MicrophoneDevice[]>([]);
  const [activeMicLabel, setActiveMicLabel] = useState<string | null>(null);
  const [skippedLoopback, setSkippedLoopback] = useState<string | null>(null);

  const listenerRef = useRef<Listener | null>(null);
  const liveRef = useRef<LiveUtterance | null>(null);
  const abortRef = useRef<AbortController | null>(null);
  const strictRef = useRef(false);
  const transcribingPausedRef = useRef(false);
  const speakingPausedRef = useRef(false);
  const isSpeakingRef = useRef(false);
  const echoTailTimerRef = useRef<number | null>(null);
  const utteranceStartStrictRef = useRef(false);
  const startingRef = useRef(false);
  const sessionGenRef = useRef(0);
  const aliveRef = useRef(true);
  const optsRef = useRef(opts);
  const liveWordsRef = useRef("");
  const prevDeviceIdRef = useRef<string | null | undefined>(opts.deviceId);
  const listeningRef = useRef(false);

  useEffect(() => {
    optsRef.current = opts;
  }, [opts]);

  useEffect(() => {
    listeningRef.current = listening;
  }, [listening]);

  const refreshMicrophones = useCallback(async () => {
    const list = await listMicrophones();
    if (aliveRef.current) {
      setMicrophones(list);
    }
  }, []);

  useEffect(() => {
    void refreshMicrophones();
    const media = typeof navigator !== "undefined" ? navigator.mediaDevices : undefined;
    if (!media?.addEventListener) return;
    const onChange = () => {
      void refreshMicrophones();
    };
    media.addEventListener("devicechange", onChange);
    return () => {
      media.removeEventListener("devicechange", onChange);
    };
  }, [refreshMicrophones]);

  const syncHearingPause = useCallback(() => {
    listenerRef.current?.pauseHearing(
      transcribingPausedRef.current || speakingPausedRef.current,
    );
  }, []);

  const clearEchoTailTimer = useCallback(() => {
    if (echoTailTimerRef.current !== null) {
      window.clearTimeout(echoTailTimerRef.current);
      echoTailTimerRef.current = null;
    }
  }, []);

  const stopLiveSession = useCallback(() => {
    const cur = liveRef.current;
    liveRef.current = null;
    if (cur) {
      cur.ended = true;
      cur.cancelled = true;
      if (!cur.failed) {
        void ipc.handsfreeVoiceCancel(cur.id).catch(() => undefined);
      }
    }
  }, []);

  const stopListening = useCallback(() => {
    sessionGenRef.current += 1;
    listeningRef.current = false;
    startingRef.current = false;
    clearEchoTailTimer();
    transcribingPausedRef.current = false;
    speakingPausedRef.current = isSpeakingRef.current;
    abortRef.current?.abort();
    abortRef.current = null;
    listenerRef.current?.close();
    listenerRef.current = null;
    stopLiveSession();
    setListening(false);
    setHearing(false);
    setTranscribing(false);
    setLevel(0);
    setLiveWords("");
    setActiveMicLabel(null);
    setSkippedLoopback(null);
    liveWordsRef.current = "";
  }, [clearEchoTailTimer, stopLiveSession]);

  const setStrict = useCallback((on: boolean) => {
    strictRef.current = on;
    listenerRef.current?.setStrict(on);
  }, []);

  const setSpeaking = useCallback(
    (isSpeaking: boolean) => {
      isSpeakingRef.current = isSpeaking;
      clearEchoTailTimer();
      strictRef.current = isSpeaking;
      listenerRef.current?.setStrict(isSpeaking);
      if (isSpeaking) {
        speakingPausedRef.current = true;
        syncHearingPause();
      } else {
        if (!speakingPausedRef.current) return;
        echoTailTimerRef.current = window.setTimeout(() => {
          echoTailTimerRef.current = null;
          speakingPausedRef.current = false;
          syncHearingPause();
        }, ECHO_TAIL_MS);
      }
    },
    [clearEchoTailTimer, syncHearingPause],
  );

  // Subscribe to partial transcripts from the local speech engine WebSocket.
  useEffect(() => {
    if (opts.embedded) return;
    let mounted = true;
    const unsub = listen<{ id: string; text: string }>("dictate-live-delta", (e) => {
      if (!mounted) return;
      const cur = liveRef.current;
      if (cur && e.payload.id === cur.id) {
        // Each event carries only the words that are new.
        liveWordsRef.current += e.payload.text;
        setLiveWords(liveWordsRef.current);
      }
    });
    return () => {
      mounted = false;
      void unsub.then((fn) => fn());
    };
  }, [opts.embedded]);

  const finalizeUtterance = useCallback(
    async (audio: Int16Array) => {
      // Stop, closing the pill or another microphone ends the session: words still being written
      // down then are thrown away, and the state belongs to the next session.
      const gen = sessionGenRef.current;
      const ended = () => !aliveRef.current || sessionGenRef.current !== gen;
      const live = liveRef.current;
      liveRef.current = null;
      const startedStrict = utteranceStartStrictRef.current;
      const ms = (audio.length / SAMPLE_RATE) * 1000;
      const fallbackPartial = liveWordsRef.current;
      liveWordsRef.current = "";
      setHearing(false);
      setTranscribing(true);
      transcribingPausedRef.current = true;
      syncHearingPause();

      const id =
        live?.id ?? `hf-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
      let text = "";
      try {
        if (live) {
          live.ended = true;
          const ok = await live.ready;
          // The last sound comes just before the end: all of it is sent before the commit.
          await live.tail;
          if (ended()) {
            if (ok) void ipc.handsfreeVoiceCancel(live.id).catch(() => undefined);
            return;
          }
          if (ok && !live.failed && !live.cancelled) {
            text = (await ipc.handsfreeVoiceCommit(live.id)).trim();
          }
        }
      } catch {
        text = "";
      }
      if (ended()) return;

      if (!text && audio.length > 0) {
        try {
          text = (await ipc.handsfreeVoiceTranscribe(id, int16ToBytes(audio))).trim();
        } catch (err) {
          if (!fallbackPartial.trim() && !ended() && !isNothingHeard(err)) {
            optsRef.current.onError?.(errorMessage(err));
          }
        }
      }

      if (ended()) return;
      const candidate = text || fallbackPartial;
      const cleaned = cleanWords(candidate);
      setTranscribing(false);
      setLiveWords("");
      transcribingPausedRef.current = false;
      syncHearingPause();

      if (cleaned && !dropWords(cleaned, ms, startedStrict)) {
        await optsRef.current.onTranscript(cleaned);
      }
    },
    [syncHearingPause],
  );

  const handleVadEvent = useCallback(
    (event: VadEvent) => {
      if (!aliveRef.current) return;
      switch (event.type) {
        case "level":
          setLevel(event.level);
          break;
        case "start": {
          setHearing(true);
          utteranceStartStrictRef.current = strictRef.current;
          liveWordsRef.current = "";
          setLiveWords("");
          const id = `hf-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
          const utt: LiveUtterance = {
            id,
            ready: Promise.resolve(false),
            failed: false,
            ended: false,
            cancelled: false,
            waiting: [],
            tail: Promise.resolve(),
          };
          utt.ready = ipc
            .handsfreeVoiceStart(id)
            .then(() => {
              if (utt.cancelled) {
                void ipc.handsfreeVoiceCancel(id).catch(() => undefined);
                return false;
              }
              return true;
            })
            .catch(() => {
              utt.failed = true;
              return false;
            });
          liveRef.current = utt;
          break;
        }
        case "cancel":
          setHearing(false);
          setLiveWords("");
          liveWordsRef.current = "";
          stopLiveSession();
          break;
        case "end":
        case "limit":
          void finalizeUtterance(event.audio);
          break;
      }
    },
    [finalizeUtterance, stopLiveSession],
  );

  const startListening = useCallback(async () => {
    if (listeningRef.current || startingRef.current) return;
    const gen = ++sessionGenRef.current;
    startingRef.current = true;
    const ctrl = new AbortController();
    abortRef.current = ctrl;
    try {
      const listener = await makeListener(handleVadEvent, {
        vad: {
          ...talkPauseVad("normal"),
          minThreshold: 0.018,
          continueMinThreshold: 0.01,
          startMs: 200,
          minSpeechMs: 220,
        },
        autoGainControl: false,
        avoidLoopback: true,
        deviceId: optsRef.current.deviceId ?? null,
        onDeviceResolved: (info) => {
          if (!aliveRef.current || sessionGenRef.current !== gen) return;
          setActiveMicLabel(info.label || null);
          setSkippedLoopback(info.skippedLoopbackLabel ?? null);
          void refreshMicrophones();
        },
        signal: ctrl.signal,
        onSpeechChunk: (pcm) => {
          const cur = liveRef.current;
          if (!cur || cur.failed || cur.ended || cur.cancelled) return;
          cur.waiting.push(pcm.slice());
          // One append at a time, in the order heard, and on past the utterance's end. What waited
          // behind an append goes together in the next, so a slow one is caught up with.
          cur.tail = cur.tail.then(async () => {
            if (!(await cur.ready) || cur.failed || cur.cancelled) return;
            const samples = takeWaiting(cur.waiting);
            if (samples.length === 0) return;
            try {
              await ipc.handsfreeVoiceAppend(cur.id, int16ToBytes(samples));
            } catch {
              cur.failed = true;
            }
          });
        },
        onLost: (err) => {
          if (!aliveRef.current || sessionGenRef.current !== gen) return;
          stopListening();
          optsRef.current.onError?.(errorMessage(err));
        },
      });
      if (ctrl.signal.aborted || !aliveRef.current || sessionGenRef.current !== gen) {
        listener.close();
        return;
      }
      listener.setStrict(strictRef.current);
      listener.pauseHearing(transcribingPausedRef.current || speakingPausedRef.current);
      listenerRef.current = listener;
      listeningRef.current = true;
      setListening(true);
    } catch (err) {
      if (ctrl.signal.aborted || !aliveRef.current || sessionGenRef.current !== gen) return;
      stopListening();
      optsRef.current.onError?.(errorMessage(err));
    } finally {
      if (sessionGenRef.current === gen) {
        startingRef.current = false;
      }
    }
  }, [handleVadEvent, refreshMicrophones, stopListening]);

  // Restart cleanly if the user switches microphone while actively listening or starting.
  useEffect(() => {
    const prev = prevDeviceIdRef.current;
    prevDeviceIdRef.current = opts.deviceId;
    if (prev !== opts.deviceId && (listeningRef.current || startingRef.current)) {
      optsRef.current = opts;
      stopListening();
      void startListening();
    }
  }, [opts, startListening, stopListening]);

  const toggleListening = useCallback(() => {
    if (listeningRef.current) {
      stopListening();
    } else {
      void startListening();
    }
  }, [startListening, stopListening]);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
      clearEchoTailTimer();
      abortRef.current?.abort();
      listenerRef.current?.close();
      listenerRef.current = null;
      const cur = liveRef.current;
      liveRef.current = null;
      if (cur) {
        cur.ended = true;
        cur.cancelled = true;
        if (!cur.failed) {
          void ipc.handsfreeVoiceCancel(cur.id).catch(() => undefined);
        }
      }
    };
  }, [clearEchoTailTimer]);

  return {
    listening,
    hearing,
    transcribing,
    level,
    liveWords,
    microphones,
    activeMicLabel,
    skippedLoopback,
    refreshMicrophones,
    startListening,
    stopListening,
    toggleListening,
    setStrict,
    setSpeaking,
  };
}
