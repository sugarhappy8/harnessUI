import { useState } from "react";

/** Whether `flag` turned true while this was on screen: what is new to the person is drawn, what
 *  was so all along (an old chat's finished tool, a model that was ready) is simply there. */
export function useJustHappened(flag: boolean): boolean {
  const [seen, setSeen] = useState(flag);
  const [now, setNow] = useState(false);
  if (seen !== flag) {
    setSeen(flag);
    setNow(flag);
  }
  return flag && now;
}

/** Done: a tick in a ring of light. `draw`, it is drawn once, stroke by stroke. A picture: the word
 *  beside it says it. */
export function DoneMark(props: { size?: number; draw?: boolean; className?: string }) {
  const size = props.size ?? 16;
  return (
    <svg
      aria-hidden
      data-mark="done"
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      className={`mark mark-done shrink-0 ${props.draw ? "mark-draw" : ""} ${props.className ?? ""}`}
    >
      <circle className="mark-ring" cx="8" cy="8" r="7" />
      <path className="mark-tick" d="M4.8 8.4 7 10.5l4.2-4.8" />
    </svg>
  );
}

/** Failed: a cross in a ring, with one small shake as it comes. */
export function FailedMark(props: { size?: number; draw?: boolean; className?: string }) {
  const size = props.size ?? 16;
  return (
    <svg
      aria-hidden
      data-mark="failed"
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      className={`mark mark-failed shrink-0 ${props.draw ? "mark-draw" : ""} ${props.className ?? ""}`}
    >
      <circle className="mark-ring" cx="8" cy="8" r="7" />
      <path className="mark-stroke" d="m5.6 5.6 4.8 4.8" />
      <path className="mark-stroke mark-stroke-2" d="m10.4 5.6-4.8 4.8" />
    </svg>
  );
}

/** The lamp's ring round a round button that can stop what is at work. Still: the thing it stops is
 *  what moves. The button is `relative`. */
export function WorkingRing() {
  return <span aria-hidden className="work-ring" />;
}

/** Sound being made or played: four bars that move while it is. Beside words that say so. */
export function SoundBars(props: { className?: string }) {
  return (
    <span aria-hidden className={`voice-bars shrink-0 ${props.className ?? ""}`}>
      <i />
      <i />
      <i />
      <i />
    </span>
  );
}
