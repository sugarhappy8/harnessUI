import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Slider } from "radix-ui";
import { ChevronDown, CircleAlert, Loader2, Pause, Play, RotateCcw } from "lucide-react";
import { VOICE } from "../../lib/words";
import { playbackEnded, playbackStarted, useVoice } from "../../store/voice";
import { PANEL_BUTTON } from "../studio/styles";
import { clock } from "../studio/Working";
import { MenuButton, MenuRadio } from "../ui/MenuButton";
import { FOCUS_RING } from "../ui/styles";
import { ClipWave } from "./ClipWave";
import type { VoiceClip } from "./types";
import { useClipPeaks } from "./useClipPeaks";
import { useClipUrl } from "./useClipUrl";

// A clip's player (0.3.0 Task W2, design 6.1 and 6.5): a plain `<audio>` on a `blob:` URL read
// by the clip's id (useClipUrl.ts), driven through its element and drawn by the app, so it
// matches Studio's look in every webview (it never has `controls`): a round play and pause
// button, a seek bar that is a real slider (the arrow keys, Home and End), the time, and the
// speed (0.75× to 1.5×, kept for the session in the store, for every clip). The sound is read
// when Play is first pressed (or the bar first moved), not when the card is drawn. Only one
// clip plays at a time: a sound that starts pauses the one playing (the store's
// `playbackStarted`). A clip whose sound cannot be read, or that the webview cannot play, says
// why in the player's place with *Try again*. When the card goes the sound stops and its URL
// is let go. Task WW3: so is the sound of a clip that has stopped playing (paused, played to its
// end, or paused by another clip) for `RELEASE_MS`, as Voice stays mounted while the app runs
// and a long clip is tens of megabytes; its next Play reads it again and goes on from where it
// was. Task WW4: the element, told to drop the sound, goes back to 0 and says so; the card keeps
// where it was, and the next Play plays the sound read again once the element has read it (a
// browser loads a new address a moment after it is set, and refuses a play asked for before then).
// Task WW5: so does any sound given to an element that held one before, also one read again after
// a read that failed; and Try again always reads the sound again, also one let go meanwhile.
//
// Living Light: the seek bar of a short clip is its sound, drawn (ClipWave.tsx), the part that was
// played lit; for that alone the sound of a clip on screen is looked through once (useClipPeaks.ts).
// The slider is the same, and a clip whose shape is not known keeps the plain bar.

/** How long a clip that stopped playing keeps its sound before it is let go. */
const RELEASE_MS = 30_000;

/** The speeds offered (design 6.1). */
const SPEEDS = [0.75, 1, 1.25, 1.5] as const;

/** A length on a clock, to the nearest second: "0:07", "1:02". */
export function lengthWords(seconds: number): string {
  return clock(Math.round(Math.max(0, seconds)) * 1000);
}

/** How far an arrow key moves through a clip of `total` seconds. */
function stepOf(total: number): number {
  return total <= 10 ? 0.5 : total <= 120 ? 1 : 5;
}

/** The player of `clip`. `describedBy` is what its buttons act on (the card's heading). */
export function Player(props: { clip: VoiceClip; describedBy?: string }) {
  const { clip } = props;
  const speed = useVoice((s) => s.speed);
  const setSpeed = useVoice((s) => s.setSpeed);
  const audio = useRef<HTMLAudioElement>(null);
  // Whether the sound was asked for: on the first Play, or the first move of the bar.
  const [wanted, setWanted] = useState(false);
  const { url, error, retry } = useClipUrl(clip.id, wanted);
  const [playing, setPlaying] = useState(false);
  const [time, setTime] = useState(0);
  // The sound's own length, once the webview has read it; the clip's record until then.
  const [length, setLength] = useState<number | null>(null);
  // The webview could not play what was read.
  const [broken, setBroken] = useState(false);
  // What waits for the sound to be read: Play was pressed; the bar was moved to a time.
  const playWhenRead = useRef(false);
  const seekWhenRead = useRef<number | null>(null);
  // Whether the element has been given a sound before (Task WW5). It is never fresh again: a
  // sound given to it later is played once it has read it (`onLoadedMetadata`). A fact about the
  // element, so no failure or Try again can leave it out of step.
  const hadSound = useRef(false);

  const total = Math.max(length ?? clip.seconds, 0.1);
  const loading = wanted && url === null && error === null;
  const problem = error ?? (broken ? { message: VOICE.player.cantPlay, nextStep: "" } : null);

  /** What pauses this player, for the one sound that plays at a time. */
  const pause = useCallback(() => audio.current?.pause(), []);

  /** Plays from where it is, at the speed chosen. A play the webview refuses for want of a
   *  press leaves the player ready, to be pressed again; any other refusal is said. */
  const play = useCallback(
    (el: HTMLAudioElement) => {
      el.playbackRate = speed;
      el.play().catch((e: unknown) => {
        const name = e instanceof DOMException ? e.name : "";
        if (name === "AbortError") return;
        console.warn("Voice: a clip could not be played", e);
        if (name !== "NotAllowedError") setBroken(true);
      });
    },
    [speed],
  );

  // Once the sound is read: Play, pressed before, plays it. A sound given to an element that held
  // one before (read again after it was let go, or after a read that failed) plays once the
  // element has read it (`onLoadedMetadata`, Tasks WW4 and WW5): Chromium loads a new address on
  // such an element a moment after it is set, and that load refuses a play asked for before it
  // (AbortError, even after a `load()`), so the Play would do nothing.
  useEffect(() => {
    const el = audio.current;
    if (url === null || !el) return;
    const first = !hadSound.current;
    hadSound.current = true;
    if (!first || !playWhenRead.current) return;
    playWhenRead.current = false;
    play(el);
  }, [url, play]);

  // The speed chosen, on any card, is this sound's too.
  useEffect(() => {
    const el = audio.current;
    if (!el) return;
    el.defaultPlaybackRate = speed;
    el.playbackRate = speed;
  }, [speed, url]);

  // Stopped playing a while: the sound is let go, and the element drops what it read of it.
  useEffect(() => {
    if (playing || url === null) return;
    const timer = window.setTimeout(() => setWanted(false), RELEASE_MS);
    return () => window.clearTimeout(timer);
  }, [playing, url]);
  const held = useRef(false);
  useEffect(() => {
    const el = audio.current;
    if (url === null && held.current && el) el.load();
    held.current = url !== null;
  }, [url]);

  // The keyboard's place (Task WW3): the player's buttons give way to the alert's Try again, and
  // back, so focus that was on one goes to the other, never to the page. Focus that went
  // elsewhere stays there.
  const group = useRef<HTMLDivElement>(null);
  const playButton = useRef<HTMLButtonElement>(null);
  const againButton = useRef<HTMLButtonElement>(null);
  const hadFocus = useRef(false);
  const failed = problem !== null;
  useLayoutEffect(() => {
    if (!hadFocus.current) return;
    const now = document.activeElement;
    if (now !== null && now !== document.body && !group.current?.contains(now)) return;
    (failed ? againButton : playButton).current?.focus();
  }, [failed]);

  // When the card goes, the sound stops. (A layout effect: the element is still held.)
  useLayoutEffect(() => {
    const el = audio.current;
    return () => {
      if (el && !el.paused) el.pause();
      playbackEnded(pause);
    };
  }, [pause]);

  const toggle = () => {
    const el = audio.current;
    if (!el) return;
    if (url === null) {
      // Read it first; it plays once read. Pressed again meanwhile, it is still that one ask.
      // A sound let go goes on from where it was paused.
      playWhenRead.current = true;
      if (seekWhenRead.current === null && time > 0 && time < total - 0.05) seekWhenRead.current = time;
      setWanted(true);
    } else if (el.paused) play(el);
    else el.pause();
  };

  const seek = (to: number) => {
    setTime(to);
    const el = audio.current;
    if (url === null || length === null || !el) {
      // Not read yet: it waits at that time once read.
      seekWhenRead.current = to;
      setWanted(true);
    } else el.currentTime = to;
  };

  /** Try again: reads the sound afresh, and plays it when it was Play that failed, from where it
   *  was. It asks for the sound again (Task WW5): a sound the webview could not play is let go
   *  like any other while the alert stays, and the Play would be lost. */
  const again = () => {
    if (broken) playWhenRead.current = true;
    if (seekWhenRead.current === null && time > 0 && time < total - 0.05) seekWhenRead.current = time;
    setBroken(false);
    setLength(null);
    setWanted(true);
    retry();
  };

  const shownNow = time >= total ? Math.round(total) : Math.floor(time);
  const now = clock(shownNow * 1000);
  const whole = lengthWords(total);
  const track = useRef<HTMLSpanElement>(null);
  const peaks = useClipPeaks(track, clip.id, clip.seconds);
  const label = loading ? VOICE.player.loading : playing ? VOICE.player.pause : VOICE.player.play;

  return (
    <div
      ref={group}
      role="group"
      aria-label={VOICE.player.name}
      data-voice-player
      className="flex min-w-0 flex-col"
      onFocus={() => (hadFocus.current = true)}
      onBlur={(e) => {
        // Gone to another control: not ours any more. (A button that is taken away leaves focus
        // nowhere, with no control to go to: still ours.)
        if (e.relatedTarget instanceof Node && !e.currentTarget.contains(e.relatedTarget)) hadFocus.current = false;
      }}
    >
      {/* The app draws the player: no `controls`. */}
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
        onTimeUpdate={(e) => {
          // Task WW4: the element goes back to 0 as it drops the sound, and starts at 0 while a
          // sound read again waits for its seek: the card keeps where it was meanwhile.
          if (url === null || seekWhenRead.current !== null) return;
          setTime(e.currentTarget.currentTime);
        }}
        onLoadedMetadata={(e) => {
          const el = e.currentTarget;
          if (Number.isFinite(el.duration) && el.duration > 0) setLength(el.duration);
          el.playbackRate = speed;
          if (seekWhenRead.current !== null) {
            el.currentTime = seekWhenRead.current;
            seekWhenRead.current = null;
          }
          // A sound given to an element that held one before: the Play that waits for it plays it
          // now. (The element's first sound played as soon as it was read.)
          if (playWhenRead.current) {
            playWhenRead.current = false;
            play(el);
          }
        }}
        onError={() => {
          if (url !== null) setBroken(true);
        }}
      />
      {problem ? (
        <div role="alert" className="flex gap-2.5 rounded-xl border border-danger/25 bg-danger/[0.06] p-3">
          <CircleAlert size={16} aria-hidden className="mt-0.5 shrink-0 text-danger" />
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <p className="text-sm font-medium break-words">{problem.message}</p>
            {problem.nextStep && <p className="text-sm break-words text-fg-muted">{problem.nextStep}</p>}
            <div className="mt-1.5 flex">
              <button ref={againButton} type="button" className={PANEL_BUTTON} aria-describedby={props.describedBy} onClick={again}>
                <RotateCcw size={14} aria-hidden />
                {VOICE.player.tryAgain}
              </button>
            </div>
          </div>
        </div>
      ) : (
        <div className="flex min-w-0 items-center gap-3">
          <button
            ref={playButton}
            type="button"
            aria-label={label}
            aria-busy={loading || undefined}
            aria-describedby={props.describedBy}
            onClick={toggle}
            className={`btn-primary grid size-9 shrink-0 place-items-center rounded-full ${FOCUS_RING}`}
          >
            {loading ? (
              <Loader2 size={16} aria-hidden className="animate-spin" />
            ) : playing ? (
              <Pause key="pause" size={16} aria-hidden fill="currentColor" className="swap-in" />
            ) : (
              <Play key="play" size={16} aria-hidden fill="currentColor" className="ml-0.5" />
            )}
          </button>
          <Slider.Root
            min={0}
            max={total}
            step={stepOf(total)}
            value={[Math.min(time, total)]}
            onValueChange={(v) => seek(v[0] ?? 0)}
            className={`group/seek relative flex min-w-16 flex-1 touch-none items-center select-none ${peaks ? "h-8" : "h-5"}`}
          >
            <Slider.Track
              ref={track}
              className={peaks ? "relative h-full grow" : "relative h-1.5 grow rounded-full bg-border-strong/80"}
            >
              {peaks ? (
                <ClipWave peaks={peaks} at={Math.min(1, time / total)} playing={playing} within={track} />
              ) : (
                <Slider.Range className="absolute h-full rounded-full bg-lit-ink" />
              )}
            </Slider.Track>
            {/* Over a drawn sound the lit edge says where it is, and moves evenly; the handle comes
                for the pointer and the keyboard, and while it rests. */}
            <Slider.Thumb
              aria-label={VOICE.player.position}
              aria-valuetext={VOICE.player.at(now, whole)}
              className={`block size-3.5 rounded-full border-2 border-lit-ink bg-surface shadow-soft transition-opacity ${
                peaks && playing ? "opacity-0 group-hover/seek:opacity-100 focus-visible:opacity-100" : ""
              } ${FOCUS_RING}`}
            />
          </Slider.Root>
          <span data-player-time className="shrink-0 text-sm text-fg-muted tabular-nums">
            {VOICE.player.shown(now, whole)}
          </span>
          <MenuButton
            label={VOICE.player.speed(VOICE.player.times(speed))}
            align="end"
            className={`inline-flex h-7 shrink-0 items-center gap-0.5 rounded-full chip pr-1.5 pl-2.5 text-xs font-medium text-fg tabular-nums ${FOCUS_RING}`}
            contentClassName="min-w-24"
            trigger={
              <>
                {VOICE.player.times(speed)}
                <ChevronDown size={12} aria-hidden className="text-fg-muted" />
              </>
            }
          >
            <MenuRadio
              value={String(speed)}
              options={SPEEDS.map((s) => ({ value: String(s), label: VOICE.player.times(s) }))}
              onChange={(v) => setSpeed(Number(v))}
            />
          </MenuButton>
        </div>
      )}
    </div>
  );
}
