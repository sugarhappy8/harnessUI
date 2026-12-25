// [0.8.7] Interactive living orb button for the Hands Free floating capsule.
import { Check, Loader2, Mic } from "lucide-react";
import type { HandsFreeStatus } from "../lib/types";
import { HANDS_FREE } from "../lib/words";
import { FOCUS_RING } from "../components/ui/styles";

const BAR_WEIGHTS = [0.45, 0.85, 1, 0.78, 0.5] as const;

export function HandsFreeOrb(props: {
  phase: HandsFreeStatus["phase"];
  listening: boolean;
  hearing: boolean;
  transcribing: boolean;
  speaking: boolean;
  level: number;
  onClick: () => void;
}) {
  const { phase, listening, hearing, transcribing, speaking, level, onClick } = props;
  const activeColor =
    phase === "done"
      ? "hf-orb-done"
      : phase === "error"
        ? "hf-orb-error"
        : phase === "acting" || phase === "confirming" || phase === "paused"
          ? "hf-orb-act"
          : listening || hearing
            ? "hf-orb-listen"
            : speaking
              ? "hf-orb-speak"
              : phase === "thinking" || phase === "guiding" || transcribing
                ? "hf-orb-think"
                : "hf-orb-idle";

  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={listening ? HANDS_FREE.controls.micStop : HANDS_FREE.controls.micStart}
      aria-pressed={listening}
      className={`hf-orb group relative flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-white transition-transform duration-200 hover:scale-105 active:scale-95 ${activeColor} ${FOCUS_RING}`}
    >
      {(listening || speaking || phase === "thinking" || phase === "acting" || phase === "guiding") && (
        <span className="hf-orb-halo pointer-events-none absolute -inset-1 rounded-full" aria-hidden />
      )}
      {listening || speaking ? (
        <span className="relative flex items-center justify-center gap-[3px]" aria-hidden>
          {BAR_WEIGHTS.map((weight, i) => {
            const dynamic = listening ? Math.max(0.2, Math.min(1, level * 1.15 + (hearing ? 0.15 : 0))) : 0.7;
            const px = Math.round(5 + dynamic * 13 * weight);
            return (
              <span
                key={i}
                className={`w-[2.5px] rounded-full bg-white/95 transition-[height] duration-75 ${
                  speaking || (listening && !hearing) ? "hf-eq-bar" : ""
                }`}
                style={{
                  height: `${px}px`,
                  animationDelay: `${i * 90}ms`,
                }}
              />
            );
          })}
        </span>
      ) : transcribing ? (
        <Loader2 size={17} className="relative animate-spin text-white" aria-hidden />
      ) : phase === "done" ? (
        <Check size={18} strokeWidth={2.5} className="relative text-white" aria-hidden />
      ) : (
        <Mic size={17} strokeWidth={2} className="relative text-white drop-shadow-sm" aria-hidden />
      )}
    </button>
  );
}
