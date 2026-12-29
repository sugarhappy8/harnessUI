import { useEffect, useRef, useSyncExternalStore } from "react";
import { Ellipsis, Hand, Mic, type LucideIcon } from "lucide-react";
import { EASE, move } from "../../lib/motion";
import { TALK } from "../../lib/words";
import { readAloudLevel } from "../../store/readAloud";
import { useTalk, type TalkPause, type TalkPhase } from "../../store/talk";
import { SoundBars } from "../light/Marks";
import { FOCUS_RING } from "../ui/styles";
import { scaleOf, smooth, speakingLevel, visualLevel } from "./motion";

// The talk panel's circle (0.4.1 T5, design section 2). One button: a tap interrupts the reply
// (thinking, speaking), or starts again (paused); in the other phases a tap does nothing, and the
// button says so (`aria-disabled`). It grows with the voice while listening and with the reply's
// sound while speaking (motion.ts), and its ring takes the phase's colour. With reduced motion
// asked for, it neither grows nor spins: the colour alone says what is happening.

/** The circle's look, by phase. */
export type CircleTone = "listen" | "hear" | "work" | "speak" | "wait" | "rest" | "failed";

/** What a tap does, else what is happening: the circle's name. */
export function circleLabel(phase: TalkPhase, line: string): string {
  if (phase === "speaking" || phase === "thinking") return TALK.interrupt;
  if (phase === "paused") return TALK.again;
  return line;
}

/** Whether a tap does something now: interrupts the reply, or starts again. */
export function circleActs(phase: TalkPhase): boolean {
  return phase === "speaking" || phase === "thinking" || phase === "paused" || phase === "needs";
}

/** The circle's look for `phase`; a pause is red only when something failed (not after 60 s of
 *  quiet, nor while another reply is still being written). */
export function circleTone(phase: TalkPhase, pausedBy: TalkPause | null): CircleTone {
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
      return pausedBy === "failure" || pausedBy === "timeout" ? "failed" : "rest";
    default:
      return "work";
  }
}

/** The phases the circle moves in: the rest of the time no frame is drawn. */
function moves(phase: TalkPhase): boolean {
  return phase === "listening" || phase === "hearing" || phase === "speaking";
}

/** The soft disc that grows (`halo`), the colour of what stands on the button (`ink`) and its icon,
 *  by tone. The button's own look is `.voice-orb` in styles.css, as Hands Free's. While a voice is
 *  heard or speaks, bars as high as its sound stand in the icon's place. */
const LOOK: Record<CircleTone, { halo: string; ink: string; icon: LucideIcon | null }> = {
  listen: { halo: "bg-accent/12", ink: "text-accent", icon: Mic },
  hear: { halo: "bg-accent/20", ink: "text-(--action-fg)", icon: null },
  work: { halo: "bg-fg-muted/10", ink: "text-accent", icon: Ellipsis },
  speak: { halo: "bg-lamp/25", ink: "text-lit-ink", icon: null },
  wait: { halo: "bg-lamp/15", ink: "text-lit-ink", icon: Hand },
  rest: { halo: "bg-fg-muted/8", ink: "text-fg-muted", icon: Mic },
  failed: { halo: "bg-danger/10", ink: "text-danger", icon: Mic },
};

const REDUCE = "(prefers-reduced-motion: reduce)";

function reduceQuery(): MediaQueryList | null {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" ? window.matchMedia(REDUCE) : null;
}

/** Follows the reduced-motion setting (one function, so React subscribes once). */
function subscribeReduce(change: () => void): () => void {
  const query = reduceQuery();
  query?.addEventListener?.("change", change);
  return () => query?.removeEventListener?.("change", change);
}

const reduceNow = () => reduceQuery()?.matches === true;
const reduceOnServer = () => false;

/** Whether the person asked for less motion (followed live). */
function useReducedMotion(): boolean {
  return useSyncExternalStore(subscribeReduce, reduceNow, reduceOnServer);
}

export function TalkCircle(props: { className?: string }) {
  const phase = useTalk((s) => s.phase);
  const line = useTalk((s) => s.line);
  const pausedBy = useTalk((s) => s.pausedBy);
  const tone = circleTone(phase, pausedBy);
  const look = LOOK[tone];
  const Icon = look.icon;
  const acts = circleActs(phase);
  const still = useReducedMotion();
  const moving = moves(phase);
  const disc = useRef<HTMLSpanElement>(null);
  const core = useRef<HTMLSpanElement>(null);
  const bars = useRef<HTMLSpanElement>(null);
  const ring = useRef<HTMLSpanElement>(null);
  /** The size shown now (0..1), kept from one run of the frames to the next. */
  const shown = useRef(0);

  // One frame at a time, the level the circle follows: the microphone's while listening or
  // hearing, the reply's sound while speaking (a pulse if it cannot be known). Out of those
  // phases the frames run only until the circle is back at rest, then stop. Set on the elements
  // directly: no render per frame.
  useEffect(() => {
    if (still) {
      // Asked for less motion: at rest, and it stays there.
      shown.current = 0;
      disc.current?.style.removeProperty("transform");
      core.current?.style.removeProperty("transform");
      return;
    }
    if (!moving && shown.current === 0) return;
    let alive = true;
    let last: number | null = null;
    const apply = (scale: number) => {
      if (disc.current) {
        disc.current.style.transform = `scale(${scale.toFixed(4)})`;
        disc.current.dataset.scale = scale.toFixed(4);
      }
      // The ring grows a little with it, so the circle reads as one.
      if (core.current) core.current.style.transform = `scale(${(1 + (scale - 1) * 0.3).toFixed(4)})`;
      bars.current?.style.setProperty("--level", shown.current.toFixed(3));
    };
    const frame = (t: number) => {
      if (!alive) return;
      const dt = last === null ? 16 : t - last;
      last = t;
      const { phase: now, level } = useTalk.getState();
      let target = 0;
      if (now === "listening" || now === "hearing") target = visualLevel(level);
      else if (now === "speaking") target = speakingLevel(readAloudLevel(), t);
      shown.current = smooth(shown.current, target, dt);
      if (!moving && shown.current < 0.002) {
        shown.current = 0;
        apply(1);
        return;
      }
      apply(scaleOf(shown.current));
      requestAnimationFrame(frame);
    };
    const first = requestAnimationFrame(frame);
    return () => {
      alive = false;
      cancelAnimationFrame(first);
    };
  }, [still, moving]);

  // It listens (again): one ring goes out. Not after each pause in what the person says.
  const was = useRef<TalkPhase | null>(null);
  useEffect(() => {
    const before = was.current;
    was.current = phase;
    if (phase !== "listening" || before === "hearing" || before === "listening") return;
    move(ring.current, [{ opacity: 0.8 }, { opacity: 0, transform: "scale(1.4)" }], { ms: 600, ease: EASE.out, name: "listen" });
  }, [phase]);

  return (
    <button
      type="button"
      data-talk-circle
      data-tone={tone}
      data-still={still || undefined}
      aria-label={circleLabel(phase, line)}
      aria-disabled={!acts || undefined}
      onClick={() => {
        if (acts) useTalk.getState().tap();
      }}
      className={`group relative grid size-24 shrink-0 place-items-center rounded-full aria-disabled:cursor-default aria-disabled:active:[transform:none] [@media(max-height:599px)]:size-16 ${look.ink} ${FOCUS_RING} focus-visible:ring-offset-4 focus-visible:ring-offset-surface ${props.className ?? ""}`}
    >
      <span
        ref={disc}
        data-talk-disc
        data-scale="1"
        aria-hidden
        className={`absolute inset-0 rounded-full transition-colors duration-300 will-change-transform ${look.halo}`}
      />
      <span ref={ring} aria-hidden className="absolute inset-2 rounded-full border-2 border-accent opacity-0" />
      <span
        ref={core}
        aria-hidden
        data-tone={tone}
        className="voice-orb absolute inset-2.5 rounded-full [@media(max-height:599px)]:inset-1.5"
      />
      {tone === "work" && (
        // Working: a slow arc around the ring (none with reduced motion, as styles.css stops it).
        <span
          aria-hidden
          className="absolute inset-1 rounded-full border-2 border-transparent border-t-accent motion-safe:animate-[spin_1.6s_linear_infinite]"
        />
      )}
      {Icon === null ? (
        <SoundBars key={tone} ref={bars} ink level={still ? 0.6 : 0} className="relative h-7! gap-[3px] [@media(max-height:599px)]:h-5!" />
      ) : (
        <Icon key={tone} size={26} strokeWidth={2} aria-hidden className="swap-in relative [@media(max-height:599px)]:size-5" />
      )}
    </button>
  );
}
