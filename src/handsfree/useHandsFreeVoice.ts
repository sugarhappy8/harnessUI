// [0.8.7] Hands-free voice listener hook reusing the app's AudioWorklet + VAD engine
// (src/lib/talk/listener.ts) with live WebSocket streaming AND automatic batch transcription
// fallback (`handsfree_voice_transcribe`).
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import * as ipc from "../lib/ipc";
import { RecorderError } from "../lib/dictate/recorder";
import { makeListener, type Listener } from "../lib/talk/listener";
import { talkPauseVad, type VadEvent } from "../lib/talk/vad";
import { cleanWords, dropWords } from "../store/talk";
import { HANDS_FREE } from "../lib/words";

const SAMPLE_RATE = 16_000;

function int16ToBytes(pcm: Int16Array): number[] {
  const bytes = new Uint8Array(pcm.buffer, pcm.byteOffset, pcm.byteLength);
  return Array.from(bytes);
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

interface LiveUtterance {
  id: string;
  ready: Promise<boolean>;
  failed: boolean;
  ended: boolean;
  cancelled: boolean;
}

export interface UseHandsFreeVoiceOptions {
  onTranscript: (text: string) => void | Promise<void>;
  onPartial?: (text: string) => void;
  onError?: (msg: string) => void;
  embedded?: boolean;
}

export function useHandsFreeVoice(opts: UseHandsFreeVoiceOptions) {
  const [listening, setListening] = useState(false);
  const [hearing, setHearing] = useState(false);
  const [transcribing, setTranscribing] = useState(false);
  const [level, setLevel] = useState(0);
  const [liveWords, setLiveWords] = useState("");

  const listenerRef = useRef<Listener | null>(null);
  const liveRef = useRef<LiveUtterance | null>(null);
  const abortRef = useRef<AbortController | null>(null);
  const strictRef = useRef(false);
  const utteranceStartStrictRef = useRef(false);
  const startingRef = useRef(false);
  const aliveRef = useRef(true);
  const optsRef = useRef(opts);
  const liveWordsRef = useRef("");

  useEffect(() => {
    optsRef.current = opts;
  }, [opts]);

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
    liveWordsRef.current = "";
  }, [stopLiveSession]);

  const setStrict = useCallback((on: boolean) => {
    strictRef.current = on;
    listenerRef.current?.setStrict(on);
  }, []);

  // Subscribe to partial transcripts from the local speech engine WebSocket.
  useEffect(() => {
    if (opts.embedded) return;
    let mounted = true;
    const unsub = listen<{ id: string; text: string }>("dictate-live-delta", (e) => {
      if (!mounted) return;
      const cur = liveRef.current;
      if (cur && e.payload.id === cur.id) {
        liveWordsRef.current = e.payload.text;
        setLiveWords(e.payload.text);
        optsRef.current.onPartial?.(e.payload.text);
      }
    });
    return () => {
      mounted = false;
      void unsub.then((fn) => fn());
    };
  }, [opts.embedded]);

  const finalizeUtterance = useCallback(
    async (audio: Int16Array) => {
      const live = liveRef.current;
      liveRef.current = null;
      const startedStrict = utteranceStartStrictRef.current;
      const ms = (audio.length / SAMPLE_RATE) * 1000;
      const fallbackPartial = liveWordsRef.current;
      liveWordsRef.current = "";
      setHearing(false);
      setTranscribing(true);
      listenerRef.current?.pauseHearing(true);

      const id =
        live?.id ?? `hf-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
      let text = "";
      try {
        if (live) {
          live.ended = true;
          const ok = await live.ready;
          if (ok && !live.failed && !live.cancelled) {
            text = (await ipc.handsfreeVoiceCommit(live.id)).trim();
          }
        }
      } catch {
        text = "";
      }

      if (!text && audio.length > 0) {
        try {
          text = (await ipc.handsfreeVoiceTranscribe(id, int16ToBytes(audio))).trim();
        } catch (err) {
          if (!fallbackPartial.trim() && aliveRef.current) {
            optsRef.current.onError?.(errorMessage(err));
          }
        }
      }

      if (!aliveRef.current) return;
      const candidate = text || fallbackPartial;
      const cleaned = cleanWords(candidate);
      setTranscribing(false);
      setLiveWords("");
      if (listenerRef.current) {
        listenerRef.current.pauseHearing(false);
      }

      if (cleaned && !dropWords(cleaned, ms, startedStrict)) {
        await optsRef.current.onTranscript(cleaned);
      }
    },
    [],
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
    if (listening || startingRef.current) return;
    startingRef.current = true;
    const ctrl = new AbortController();
    abortRef.current = ctrl;
    try {
      const listener = await makeListener(handleVadEvent, {
        vad: talkPauseVad("normal"),
        signal: ctrl.signal,
        onSpeechChunk: (pcm) => {
          const cur = liveRef.current;
          if (!cur || cur.failed || cur.ended || cur.cancelled) return;
          void cur.ready.then((ok) => {
            if (!ok || cur.failed || cur.ended || cur.cancelled) return;
            void ipc.handsfreeVoiceAppend(cur.id, int16ToBytes(pcm)).catch(() => {
              cur.failed = true;
            });
          });
        },
        onLost: (err) => {
          if (!aliveRef.current) return;
          stopListening();
          optsRef.current.onError?.(errorMessage(err));
        },
      });
      if (ctrl.signal.aborted || !aliveRef.current) {
        listener.close();
        return;
      }
      listener.setStrict(strictRef.current);
      listenerRef.current = listener;
      setListening(true);
    } catch (err) {
      if (ctrl.signal.aborted || !aliveRef.current) return;
      stopListening();
      optsRef.current.onError?.(errorMessage(err));
    } finally {
      startingRef.current = false;
    }
  }, [handleVadEvent, listening, stopListening]);

  const toggleListening = useCallback(() => {
    if (listening) {
      stopListening();
    } else {
      void startListening();
    }
  }, [listening, startListening, stopListening]);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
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
  }, []);

  return {
    listening,
    hearing,
    transcribing,
    level,
    liveWords,
    startListening,
    stopListening,
    toggleListening,
    setStrict,
  };
}
