// [0.8.7] Interactive living orb button for the Hands Free floating capsule.
import { Check, Loader2, Mic } from "lucide-react";
import type { HandsFreeStatus } from "../lib/types";
import { HANDS_FREE } from "../lib/words";
import { SoundBars } from "../components/light/Marks";
import { FOCUS_RING } from "../components/ui/styles";

/** What the button shows now, as Talk's circle does (`.voice-orb` in styles.css). */
type OrbTone = "ready" | "listen" | "hear" | "work" | "speak" | "act" | "done" | "failed";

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
  const tone: OrbTone =
    phase === "done"
      ? "done"
      : phase === "error"
        ? "failed"
        : phase === "acting" || phase === "confirming" || phase === "paused"
          ? "act"
          : hearing
            ? "hear"
            : listening
              ? "listen"
              : speaking
                ? "speak"
                : phase === "thinking" || phase === "guiding" || transcribing
                  ? "work"
                  : "ready";

  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={listening ? HANDS_FREE.controls.micStop : HANDS_FREE.controls.micStart}
      aria-pressed={listening}
      data-tone={tone}
      className={`voice-orb relative flex size-10 shrink-0 items-center justify-center rounded-full ${FOCUS_RING}`}
    >
      {listening ? (
        // As high as the voice it hears: flat in a quiet room.
        <SoundBars ink level={Math.min(1, level * 1.15 + (hearing ? 0.15 : 0))} />
      ) : speaking ? (
        <SoundBars ink />
      ) : transcribing ? (
        <Loader2 size={17} className="animate-spin" aria-hidden />
      ) : phase === "done" ? (
        <Check key="done" size={18} strokeWidth={2.5} className="swap-in" aria-hidden />
      ) : (
        <Mic key="mic" size={17} strokeWidth={2} className="swap-in" aria-hidden />
      )}
    </button>
  );
}
