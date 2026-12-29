import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { CircleAlert, Loader2, Play, RotateCcw, Square } from "lucide-react";
import type { ErrorInfo } from "../../lib/types";
import { VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { playbackEnded, playbackStarted } from "../../store/voice";
import { IconTile } from "../light/IconTile";
import { SoundBars } from "../light/Marks";
import { PANEL_BUTTON } from "../studio/styles";

// A short sound with one button (0.3.0 Task W3): the reference in *Make a voice*, a voice in
// the person's voices, the sample after Save. The sound is read when the button is first
// pressed (or at once, for the sample), played from a `blob:` URL in a plain `<audio>` the app
// drives (never `controls`), and let go when what it is changes, or the button goes. While it
// plays the button says Stop. One sound plays at a time in the app (the store's
// `playbackStarted`). A sound that could not be read says why (the backend's words), and
// pressing the button again asks again; one the webview cannot play says so. A play refused
// for want of a press leaves the button ready to be pressed.

/** What went wrong, in the app's alert box: the words, the next step, and an action. */
export function ProblemNote(props: {
  error: Pick<ErrorInfo, "message" | "nextStep">;
  /** A line above the error's own words ("The voice was made, but…"). */
  title?: string;
  onRetry?: () => void;
  retryLabel?: string;
  children?: ReactNode;
}) {
  const { error } = props;
  return (
    <div role="alert" className="flex items-start gap-3">
      <IconTile icon={CircleAlert} size="sm" tone="danger" />
      <div className="flex min-w-0 flex-1 flex-col gap-1 pt-1.5">
        {props.title && <p className="text-sm font-medium break-words">{props.title}</p>}
        <p className={props.title ? "text-sm break-words text-fg-muted" : "text-sm font-medium break-words"}>{error.message}</p>
        {error.nextStep && <p className="text-sm break-words text-fg-muted">{error.nextStep}</p>}
        {props.onRetry && (
          <div className="mt-1.5 flex">
            <button type="button" className={PANEL_BUTTON} onClick={props.onRetry}>
              <RotateCcw size={14} aria-hidden />
              {props.retryLabel ?? VOICE.make.tryAgain}
            </button>
          </div>
        )}
        {props.children}
      </div>
    </div>
  );
}

/** A sound read by `read` (a WAV's bytes). `source` says what the sound is: when it changes,
 *  the sound read before stops and is let go, and the next press reads it afresh. `autoPlay`
 *  reads and plays it as soon as it is drawn. */
export function useSound(read: () => Promise<ArrayBuffer>, source: string, autoPlay = false) {
  const audio = useRef<HTMLAudioElement>(null);
  const [held, setHeld] = useState<{ source: string; url: string } | null>(null);
  const [reading, setReading] = useState<string | null>(null);
  const [failed, setFailed] = useState<{ source: string; error: Pick<ErrorInfo, "message" | "nextStep"> } | null>(null);
  const [playing, setPlaying] = useState(false);
  // Counts the reads, so one asked for an older sound never takes the newer one's place.
  const asked = useRef(0);
  const playWhenRead = useRef(false);
  const readNow = useRef(read);
  useEffect(() => {
    readNow.current = read;
  }, [read]);

  const url = held?.source === source ? held.url : null;
  const error = failed?.source === source ? failed.error : null;

  /** What pauses this sound, for the one sound that plays at a time. */
  const pause = useCallback(() => audio.current?.pause(), []);

  const play = useCallback((el: HTMLAudioElement) => {
    el.play().catch((e: unknown) => {
      const name = e instanceof DOMException ? e.name : "";
      if (name === "AbortError" || name === "NotAllowedError") return;
      console.warn("Voice: a sound could not be played", e);
      setFailed({ source, error: { message: VOICE.sound.cantPlay, nextStep: "" } });
    });
  }, [source]);

  // A sound read before is let go once it is no longer the one held.
  useEffect(() => {
    if (!held) return;
    return () => URL.revokeObjectURL(held.url);
  }, [held]);

  // What the sound is changed: the one playing stops, and a read on its way is not used.
  useEffect(() => {
    const el = audio.current;
    return () => {
      asked.current += 1;
      playWhenRead.current = false;
      if (el && !el.paused) el.pause();
      setHeld(null);
      setReading(null);
    };
  }, [source]);

  // Once read, it plays when it was asked to.
  useEffect(() => {
    const el = audio.current;
    if (url === null || !el || !playWhenRead.current) return;
    playWhenRead.current = false;
    play(el);
  }, [url, play]);

  // When the button goes, the sound stops. (A layout effect: the element is still held.)
  useLayoutEffect(() => {
    const el = audio.current;
    return () => {
      if (el && !el.paused) el.pause();
      playbackEnded(pause);
    };
  }, [pause]);

  /** Reads the sound, then plays it. */
  const fetchAndPlay = useCallback(() => {
    const mine = ++asked.current;
    playWhenRead.current = true;
    setReading(source);
    setFailed(null);
    Promise.resolve()
      .then(() => readNow.current())
      .then((bytes) => {
        if (mine !== asked.current) return;
        setHeld({ source, url: URL.createObjectURL(new Blob([bytes], { type: "audio/wav" })) });
      })
      .catch((e: unknown) => {
        if (mine !== asked.current) return;
        playWhenRead.current = false;
        setFailed({ source, error: toErrorInfo(e) });
      })
      .finally(() => {
        if (mine === asked.current) setReading(null);
      });
  }, [source]);

  /** The button: reads and plays, pauses, or plays again. */
  const toggle = useCallback(() => {
    const el = audio.current;
    if (!el || reading === source) return;
    if (url === null) fetchAndPlay();
    else if (el.paused) play(el);
    else el.pause();
  }, [fetchAndPlay, play, reading, source, url]);

  // Played as soon as it is drawn (and again for each new sound), when asked to.
  useEffect(() => {
    if (!autoPlay) return;
    let alive = true;
    void Promise.resolve().then(() => {
      if (alive) fetchAndPlay();
    });
    return () => {
      alive = false;
    };
  }, [autoPlay, fetchAndPlay]);

  const element = (
    <audio
      ref={audio}
      src={url ?? undefined}
      preload="auto"
      onPlay={() => {
        playbackStarted(pause);
        setPlaying(true);
      }}
      onPause={() => {
        playbackEnded(pause);
        setPlaying(false);
      }}
      onEnded={() => {
        playbackEnded(pause);
        setPlaying(false);
      }}
      onError={() => {
        if (url !== null) setFailed({ source, error: { message: VOICE.sound.cantPlay, nextStep: "" } });
      }}
    />
  );
  return { element, toggle, playing: playing && url !== null, reading: reading === source, error };
}

/** A sound's own button, with why it could not be played under it. */
export function SoundButton(props: {
  read: () => Promise<ArrayBuffer>;
  source: string;
  label: string;
  disabled?: boolean;
  describedBy?: string;
  autoPlay?: boolean;
}) {
  const sound = useSound(props.read, props.source, props.autoPlay);
  return (
    <div className="flex min-w-0 flex-col gap-2">
      {sound.element}
      <div className="flex">
        <SoundToggle sound={sound} label={props.label} disabled={props.disabled} describedBy={props.describedBy} />
      </div>
      {sound.error && <ProblemNote error={sound.error} />}
    </div>
  );
}

/** The button of a sound from `useSound`. */
export function SoundToggle(props: {
  sound: ReturnType<typeof useSound>;
  label: string;
  disabled?: boolean;
  describedBy?: string;
  /** Not on the button when what plays shows its sound itself (the list of voices). */
  bars?: boolean;
}) {
  const { sound } = props;
  return (
    <button
      type="button"
      disabled={props.disabled}
      aria-busy={sound.reading || undefined}
      aria-describedby={props.describedBy}
      onClick={sound.toggle}
      className={PANEL_BUTTON}
    >
      {sound.reading ? (
        <Loader2 size={14} aria-hidden className="animate-spin" />
      ) : sound.playing ? (
        <Square key="stop" size={13} aria-hidden fill="currentColor" className="swap-in" />
      ) : (
        <Play key="play" size={14} aria-hidden fill="currentColor" className="swap-in" />
      )}
      {sound.playing ? VOICE.sound.stop : props.label}
      {sound.playing && props.bars !== false && <SoundBars className="h-3!" />}
    </button>
  );
}
