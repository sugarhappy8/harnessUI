// [0.8.8] Non-preempting local TTS playback queue for Hands Free using the loaded VoiceEngine
// (`handsfree_speak` / `handsfree_speak_cancel`).
import { useCallback, useEffect, useRef, useState } from "react";
import * as ipc from "../lib/ipc";
import type { HandsFreeStatus } from "../lib/types";

export type SpeechPriority = "normal" | "important";

interface SpeechItem {
  text: string;
  priority: SpeechPriority;
}

interface InFlightSpeech {
  id: string;
  priority: SpeechPriority;
  playing: boolean;
}

const DEFAULT_MAX_SPEECH_CHARS = 600;

/**
 * Normalizes whitespace and clips long text cleanly at a sentence boundary (falling back to a
 * word boundary) so spoken TTS updates never cut off mid-word.
 */
export function clipForSpeech(text: string, maxChars = DEFAULT_MAX_SPEECH_CHARS): string {
  const collapsed = text.replace(/\s+/g, " ").trim();
  if (collapsed.length <= maxChars) return collapsed;

  const window = collapsed.slice(0, maxChars);
  const minSentenceCut = Math.floor(maxChars * 0.4);
  let lastSentenceEnd = -1;
  for (let i = 0; i < window.length; i++) {
    const ch = window[i];
    if ((ch === "." || ch === "!" || ch === "?") && i + 1 >= minSentenceCut) {
      const next = window[i + 1];
      if (next === undefined || next === " ") {
        lastSentenceEnd = i + 1;
      }
    }
  }
  if (lastSentenceEnd > 0) {
    return window.slice(0, lastSentenceEnd).trim();
  }

  const lastSpace = window.lastIndexOf(" ");
  if (lastSpace > 0) {
    return window.slice(0, lastSpace).trim();
  }
  return window;
}

function speechSpec(status: HandsFreeStatus): SpeechItem | null {
  if (!status.speakStatus || !status.voiceReady) return null;
  switch (status.phase) {
    case "guiding": {
      const text = status.guideMessage?.trim() || status.caption.trim();
      return text ? { text: clipForSpeech(text), priority: "important" } : null;
    }
    case "acting": {
      const text = status.caption.trim();
      return text ? { text: clipForSpeech(text), priority: "normal" } : null;
    }
    case "done": {
      const text = status.caption.trim() || "All done.";
      return { text: clipForSpeech(text), priority: "important" };
    }
    case "paused": {
      const text = status.pausedReason?.trim() || status.caption.trim() || "Paused.";
      return { text: clipForSpeech(text), priority: "important" };
    }
    default:
      return null;
  }
}

export function useHandsFreeSpeech(status: HandsFreeStatus, disabled?: boolean) {
  const [speaking, setSpeaking] = useState(false);
  const [muted, setMuted] = useState(false);

  const lastSpokenKeyRef = useRef<string>("");
  const inFlightRef = useRef<InFlightSpeech | null>(null);
  const pendingRef = useRef<SpeechItem | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const urlRef = useRef<string | null>(null);
  const aliveRef = useRef(true);
  const mutedRef = useRef(false);

  useEffect(() => {
    mutedRef.current = muted;
  }, [muted]);

  const releaseAudioUrl = useCallback(() => {
    if (audioRef.current) {
      audioRef.current.onended = null;
      audioRef.current.onerror = null;
      audioRef.current.pause();
      audioRef.current.src = "";
    }
    if (urlRef.current) {
      URL.revokeObjectURL(urlRef.current);
      urlRef.current = null;
    }
  }, []);

  /** Lets the text on screen be read aloud once more: a new goal, or the voice back on. */
  const forgetSpoken = useCallback(() => {
    lastSpokenKeyRef.current = "";
  }, []);

  /**
   * Notes what was read aloud last. The function it gives back forgets that text, but nothing
   * read aloud since: a state event can come before the answer to the call it belongs to.
   */
  const markSpoken = useCallback(() => {
    const before = lastSpokenKeyRef.current;
    return () => {
      if (lastSpokenKeyRef.current === before) lastSpokenKeyRef.current = "";
    };
  }, []);

  /** Silence now. What was spoken stays known, so a reopened pill does not read it out again. */
  const stopSpeaking = useCallback(() => {
    pendingRef.current = null;
    const active = inFlightRef.current;
    inFlightRef.current = null;
    if (active) {
      void ipc.handsfreeSpeakCancel(active.id).catch(() => undefined);
    }
    releaseAudioUrl();
    if (aliveRef.current) setSpeaking(false);
  }, [releaseAudioUrl]);

  const startItemRef = useRef<(item: SpeechItem) => void>(() => undefined);

  const finishCurrent = useCallback(
    (id: string) => {
      if (inFlightRef.current?.id !== id) return;
      inFlightRef.current = null;
      releaseAudioUrl();
      const next = pendingRef.current;
      pendingRef.current = null;
      if (next && aliveRef.current && !mutedRef.current) {
        startItemRef.current(next);
        return;
      }
      if (aliveRef.current) setSpeaking(false);
    },
    [releaseAudioUrl],
  );

  const startItem = useCallback(
    (item: SpeechItem) => {
      const id = `hfs-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      const entry: InFlightSpeech = { id, priority: item.priority, playing: false };
      inFlightRef.current = entry;

      void (async () => {
        try {
          const bytes = await ipc.handsfreeSpeak(id, item.text);
          if (!aliveRef.current || mutedRef.current || inFlightRef.current?.id !== id) return;
          if (!(bytes instanceof ArrayBuffer) || bytes.byteLength < 44) {
            finishCurrent(id);
            return;
          }
          const blob = new Blob([bytes], { type: "audio/wav" });
          const url = URL.createObjectURL(blob);
          urlRef.current = url;

          const audio = (audioRef.current ??= new Audio());
          audio.onended = () => finishCurrent(id);
          audio.onerror = () => finishCurrent(id);
          audio.src = url;
          entry.playing = true;
          if (aliveRef.current) setSpeaking(true);
          await audio.play();
        } catch {
          finishCurrent(id);
        }
      })();
    },
    [finishCurrent],
  );

  useEffect(() => {
    startItemRef.current = startItem;
  }, [startItem]);

  const enqueue = useCallback(
    (item: SpeechItem) => {
      const cur = inFlightRef.current;
      if (!cur) {
        startItem(item);
        return;
      }
      // If a normal utterance is still synthesizing (audio has not started yet) and an
      // important milestone arrives (done/paused/guiding), cancel the unplayed request so
      // nothing gets cut off mid-sentence and the milestone plays immediately.
      if (!cur.playing && cur.priority === "normal" && item.priority === "important") {
        void ipc.handsfreeSpeakCancel(cur.id).catch(() => undefined);
        inFlightRef.current = null;
        pendingRef.current = null;
        startItem(item);
        return;
      }
      // Otherwise keep the current utterance playing cleanly and remember only the latest
      // pending update (without letting a normal update overwrite an important milestone).
      if (pendingRef.current?.priority === "important" && item.priority === "normal") {
        return;
      }
      pendingRef.current = item;
    },
    [startItem],
  );

  useEffect(() => {
    if (disabled) return;
    if (muted || !status.speakStatus) {
      forgetSpoken();
      stopSpeaking();
      return;
    }
    const spec = speechSpec(status);
    if (!spec) {
      if (status.phase === "idle" || status.phase === "error") {
        forgetSpoken();
        stopSpeaking();
      }
      return;
    }
    const key = `${status.goal}|${status.phase}|${spec.text}`;
    if (key === lastSpokenKeyRef.current) return;
    lastSpokenKeyRef.current = key;
    enqueue(spec);
  }, [disabled, enqueue, forgetSpoken, muted, status, stopSpeaking]);

  const toggleMute = useCallback(() => {
    setMuted((prev) => {
      const next = !prev;
      mutedRef.current = next;
      if (next) stopSpeaking();
      return next;
    });
  }, [stopSpeaking]);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
      forgetSpoken();
      stopSpeaking();
    };
  }, [forgetSpoken, stopSpeaking]);

  return { speaking, muted, toggleMute, stopSpeaking, forgetSpoken, markSpoken };
}
