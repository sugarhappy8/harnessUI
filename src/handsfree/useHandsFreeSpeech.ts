// [0.8.7] Real local TTS playback hook for Hands Free using the loaded VoiceEngine
// (`handsfree_speak` / `handsfree_speak_cancel`).
import { useCallback, useEffect, useRef, useState } from "react";
import * as ipc from "../lib/ipc";
import type { HandsFreeStatus } from "../lib/types";

function textToSpeak(status: HandsFreeStatus): string | null {
  if (!status.speakStatus || !status.voiceReady) return null;
  switch (status.phase) {
    case "guiding":
      return status.guideMessage?.trim() || status.caption.trim() || null;
    case "acting":
      return status.caption.trim() || null;
    case "done":
      return status.caption.trim() || "All done.";
    case "paused":
      return status.pausedReason?.trim() || status.caption.trim() || "Paused.";
    default:
      return null;
  }
}

export function useHandsFreeSpeech(status: HandsFreeStatus, disabled?: boolean) {
  const [speaking, setSpeaking] = useState(false);
  const [muted, setMuted] = useState(false);
  const lastSpokenRef = useRef<string>("");
  const reqIdRef = useRef<string | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const urlRef = useRef<string | null>(null);
  const aliveRef = useRef(true);

  const stopSpeaking = useCallback(() => {
    const activeId = reqIdRef.current;
    reqIdRef.current = null;
    if (activeId) {
      void ipc.handsfreeSpeakCancel(activeId).catch(() => undefined);
    }
    if (audioRef.current) {
      audioRef.current.pause();
      audioRef.current.src = "";
      audioRef.current = null;
    }
    if (urlRef.current) {
      URL.revokeObjectURL(urlRef.current);
      urlRef.current = null;
    }
    if (aliveRef.current) setSpeaking(false);
  }, []);

  const speakNow = useCallback(
    async (text: string) => {
      stopSpeaking();
      const id = `hfs-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      reqIdRef.current = id;
      try {
        const bytes = await ipc.handsfreeSpeak(id, text.slice(0, 320));
        if (!aliveRef.current || reqIdRef.current !== id) return;
        if (!(bytes instanceof ArrayBuffer) || bytes.byteLength < 44) return;
        const blob = new Blob([bytes], { type: "audio/wav" });
        const url = URL.createObjectURL(blob);
        urlRef.current = url;
        const audio = new Audio(url);
        audioRef.current = audio;
        audio.onended = () => {
          if (reqIdRef.current === id) stopSpeaking();
        };
        audio.onerror = () => {
          if (reqIdRef.current === id) stopSpeaking();
        };
        setSpeaking(true);
        await audio.play();
      } catch {
        if (reqIdRef.current === id) stopSpeaking();
      }
    },
    [stopSpeaking],
  );

  useEffect(() => {
    if (disabled || muted) {
      if (muted) stopSpeaking();
      return;
    }
    const nextText = textToSpeak(status);
    if (!nextText) {
      if (status.phase === "idle" || status.phase === "error") {
        lastSpokenRef.current = "";
        stopSpeaking();
      }
      return;
    }
    const key = `${status.phase}:${nextText}`;
    if (key === lastSpokenRef.current) return;
    lastSpokenRef.current = key;
    void speakNow(nextText);
  }, [disabled, muted, speakNow, status, stopSpeaking]);

  const toggleMute = useCallback(() => {
    setMuted((prev) => {
      const next = !prev;
      if (next) stopSpeaking();
      return next;
    });
  }, [stopSpeaking]);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
      stopSpeaking();
    };
  }, [stopSpeaking]);

  return { speaking, muted, toggleMute, stopSpeaking };
}
