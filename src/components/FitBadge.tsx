import type { FitResult, Verdict } from "../lib/types";
import { FIT_WORDS, fitLine } from "../lib/words";

export const FIT_COLORS: Record<Verdict, string> = {
  green: "bg-success",
  yellow: "bg-warning",
  red: "bg-danger",
};

/** How many of the gauge's three bars are lit. */
const FIT_LEVEL: Record<Verdict, number> = { green: 3, yellow: 2, red: 1 };
const BAR_HEIGHT = ["h-[45%]", "h-[72%]", "h-full"];

/** How well a model fits, as the bars of a signal: three, two or one of them lit, in the verdict's
 *  colour, so its shape says it too. Only a picture: the word is always beside it. */
export function FitGauge(props: { verdict: Verdict; className?: string }) {
  return (
    <span
      aria-hidden
      data-fit-gauge={props.verdict}
      className={`inline-flex h-2.5 shrink-0 items-end gap-0.5 ${props.className ?? ""}`}
    >
      {BAR_HEIGHT.map((height, i) => (
        <span
          key={height}
          className={`w-[0.1875rem] rounded-full ${height} ${i < FIT_LEVEL[props.verdict] ? FIT_COLORS[props.verdict] : "bg-border-strong"}`}
        />
      ))}
    </span>
  );
}

/**
 * [0.6.0 B11] The fit gauge with an sr-only fit word (silent when the visible word sits beside it).
 */
export function FitPip(props: { verdict: Verdict; silent?: boolean }) {
  return (
    <span data-fit-pip={props.verdict} className="inline-flex items-center">
      <FitGauge verdict={props.verdict} />
      {!props.silent && <span className="sr-only">{FIT_WORDS[props.verdict]}</span>}
    </span>
  );
}

/**
 * A fit as a small gauge and a word (never colour alone), with one plain line after the word
 * when given: Compare's and the repository page's verdict, and Studio's local fit words.
 */
export function FitDot(props: { verdict: Verdict; word: string; line?: string }) {
  return (
    <p className="mt-0.5 flex items-start gap-1.5 text-xs text-fg-muted">
      <FitGauge verdict={props.verdict} className="mt-[0.1875rem]" />
      <span>
        {props.line === undefined ? (
          <span className="font-medium text-fg">{props.word}</span>
        ) : (
          <>
            <span className="font-medium text-fg">{props.word}.</span> {props.line}
          </>
        )}
      </span>
    </p>
  );
}

/**
 * The fit verdict as a small gauge, a word (never colour alone) and one plain line from
 * words.ts (compare-fit-words): the backend's 0.0.4 sentence is never shown.
 */
export function FitBadge(props: { fit: FitResult }) {
  return <FitDot verdict={props.fit.verdict} word={FIT_WORDS[props.fit.verdict]} line={fitLine(props.fit)} />;
}
