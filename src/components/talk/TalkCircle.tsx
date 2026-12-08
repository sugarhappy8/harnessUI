import { useEffect, useRef, useSyncExternalStore } from "react";
import { AudioLines, Ellipsis, Hand, Mic, type LucideIcon } from "lucide-react";
import { TALK } from "../../lib/words";
import { readAloudAudio } from "../../store/readAloud";
import { useTalk, type TalkPhase } from "../../store/talk";
import { FOCUS_RING } from "../ui/styles";
import { analyserLevel, pulse, replyAnalyser, scaleOf, smooth, visualLevel } from "./motion";

// The talk panel's circle (0.4.1 T5, design section 2). One button: a tap interrupts the reply
// (thinking, speaking), or starts again (paused); otherwise it only shows what is happening. It
// grows with the voice while listening and with the reply's sound while speaking (motion.ts),
// and its ring takes the phase's colour. With reduced motion asked for, it neither grows nor
// spins: the colour alone says what is happening.

/** The circle's look, by phase. */
export type CircleTone = "listen" | "hear" | "work" | "speak" | "wait" | "rest" | "failed";

/** What a tap does, else what is happening: the circle's name. */
export function circleLabel(phase: TalkPhase, line: string): string {
  if (phase === "speaking" || phase === "thinking") return TALK.interrupt;
  if (phase === "paused") return TALK.again;
  return line;
}

/** The circle's look for `phase`; a pause with a reason (anything but the idle pause) fails. */
export function circleTone(phase: TalkPhase, line: string): CircleTone {
  switch (phase) {
    case "listening":
      return "listen";
    case "hearing":
      return "hear";
    case "speaking":
      return "speak";
    case "waiting":
      return "wait";
    case "paused":
      return line === TALK.paused || line === TALK.pausedIdle ? "rest" : "failed";
    default:
      return "work";
  }
}

/** The soft disc that grows (`halo`), the ring and its middle (`core`) and the icon's colour
 *  (`ink`), by tone. */
const LOOK: Record<CircleTone, { halo: string; core: string; ink: string; icon: LucideIcon }> = {
  listen: { halo: "bg-accent/12", core: "border-accent/70 bg-surface", ink: "text-accent", icon: Mic },
  hear: {
    halo: "bg-accent/20",
    core: "border-transparent bg-linear-to-br from-accent to-accent-2 shadow-float",
    ink: "text-accent-fg",
    icon: Mic,
  },
  work: { halo: "bg-fg-muted/10", core: "border-border-strong bg-bg-muted", ink: "text-fg-muted", icon: Ellipsis },
  speak: { halo: "bg-success/15", core: "border-success/70 bg-surface", ink: "text-success", icon: AudioLines },
  wait: { halo: "bg-warning/15", core: "border-warning/70 bg-surface", ink: "text-warning", icon: Hand },
  rest: { halo: "bg-fg-muted/8", core: "border-border-strong bg-surface", ink: "text-fg-muted", icon: Mic },
  failed: { halo: "bg-danger/10", core: "border-danger/60 bg-surface", ink: "text-danger", icon: Mic },
};

const REDUCE = "(prefers-reduced-motion: reduce)";

function reduceQuery(): MediaQueryList | null {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" ? window.matchMedia(REDUCE) : null;
}

/** Whether the person asked for less motion (followed live). */
function useReducedMotion(): boolean {
  return useSyncExternalStore(
    (change) => {
      const query = reduceQuery();
      query?.addEventListener?.("change", change);
      return () => query?.removeEventListener?.("change", change);
    },
    () => reduceQuery()?.matches === true,
    () => false,
  );
}

export function TalkCircle(props: { className?: string }) {
  const phase = useTalk((s) => s.phase);
  const line = useTalk((s) => s.line);
  const tone = circleTone(phase, line);
  const look = LOOK[tone];
  const Icon = look.icon;
  const still = useReducedMotion();
  const disc = useRef<HTMLSpanElement>(null);
  const core = useRef<HTMLSpanElement>(null);

  // One frame at a time, the level the circle follows: the microphone's while listening or
  // hearing, the reply's sound while speaking (a pulse if it cannot be read), else nothing. Set
  // on the elements directly: no render per frame.
  useEffect(() => {
    if (still) return;
    let alive = true;
    let last: number | null = null;
    let shown = 0;
    const frame = (t: number) => {
      if (!alive) return;
      const dt = last === null ? 16 : t - last;
      last = t;
      const { phase: now, level } = useTalk.getState();
      let target = 0;
      if (now === "listening" || now === "hearing") target = visualLevel(level);
      else if (now === "speaking") {
        const el = readAloudAudio();
        const analyser = el ? replyAnalyser(el) : null;
        target = analyser ? visualLevel(analyserLevel(analyser)) : pulse(t);
      }
      shown = smooth(shown, target, dt);
      const scale = scaleOf(shown);
      if (disc.current) {
        disc.current.style.transform = `scale(${scale.toFixed(4)})`;
        disc.current.dataset.scale = scale.toFixed(4);
      }
      // The ring grows a little with it, so the circle reads as one.
      if (core.current) core.current.style.transform = `scale(${(1 + (scale - 1) * 0.3).toFixed(4)})`;
      requestAnimationFrame(frame);
    };
    const first = requestAnimationFrame(frame);
    return () => {
      alive = false;
      cancelAnimationFrame(first);
    };
  }, [still]);

  return (
    <button
      type="button"
      data-talk-circle
      data-tone={tone}
      data-still={still || undefined}
      aria-label={circleLabel(phase, line)}
      onClick={() => useTalk.getState().tap()}
      className={`group relative grid size-24 shrink-0 place-items-center rounded-full transition-colors duration-300 ${look.ink} ${FOCUS_RING} focus-visible:ring-offset-4 focus-visible:ring-offset-surface ${props.className ?? ""}`}
    >
      <span
        ref={disc}
        data-talk-disc
        data-scale="1"
        aria-hidden
        className={`absolute inset-0 rounded-full transition-colors duration-300 will-change-transform ${look.halo}`}
      />
      <span
        ref={core}
        aria-hidden
        className={`absolute inset-2.5 rounded-full border-2 transition-colors duration-300 group-hover:brightness-105 group-active:brightness-95 ${look.core}`}
      />
      {tone === "work" && (
        // Working: a slow arc around the ring (none with reduced motion, as styles.css stops it).
        <span
          aria-hidden
          className="absolute inset-1 rounded-full border-2 border-transparent border-t-fg-muted/70 motion-safe:animate-[spin_1.6s_linear_infinite]"
        />
      )}
      <Icon size={26} strokeWidth={2} aria-hidden className="relative" />
    </button>
  );
}
