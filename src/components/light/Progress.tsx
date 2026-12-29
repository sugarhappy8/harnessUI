import { useEffect, useRef, type CSSProperties } from "react";

/** How long after the last step forward the bar still says that something is coming in. */
const STILL_COMING_MS = 2500;

/** What a bar can say besides how far it is. */
export type ProgressState = "going" | "paused" | "failed" | "done";

/** The app's progress bar: a groove that fills with light. It says only what is known. `value` is
 *  0 to 1, or null while nobody can tell (a light then goes along it). A sheen passes over the lit
 *  part only while the value really moves: a download that stalls stands still by itself, and so
 *  does one that is `paused` (greyed), `failed` (the danger colour) or `done`.
 *
 *  `label` is its name for a screen reader; without one the bar is a picture beside words that say
 *  the same. `now` is the whole percentage it is read out with, if not the rounded value. */
export function Progress(props: {
  value: number | null;
  label?: string;
  state?: ProgressState;
  size?: "thin" | "base";
  className?: string;
  /** For a bar that a test or a script looks for. */
  mark?: Record<`data-${string}`, string>;
}) {
  const { value, label, state = "going" } = props;
  const bar = useRef<HTMLDivElement>(null);
  const seen = useRef(value);
  useEffect(() => {
    const el = bar.current;
    if (!el || seen.current === value) return;
    seen.current = value;
    el.dataset.coming = "";
    const timer = window.setTimeout(() => delete el.dataset.coming, STILL_COMING_MS);
    return () => window.clearTimeout(timer);
  }, [value]);
  const pct = value === null ? null : Math.round(Math.min(1, Math.max(0, value)) * 100);
  return (
    <div
      ref={bar}
      {...(label === undefined
        ? { "aria-hidden": true }
        : { role: "progressbar", "aria-label": label, "aria-valuemin": 0, "aria-valuemax": 100, "aria-valuenow": pct ?? undefined })}
      {...props.mark}
      data-progress={state}
      data-unknown={value === null ? "" : undefined}
      className={`light-bar ${props.size === "base" ? "h-2" : "h-1.5"} w-full ${props.className ?? ""}`}
      style={{ "--done": value === null ? 1 : Math.min(1, Math.max(0, value)) } as CSSProperties}
    >
      <i />
    </div>
  );
}
