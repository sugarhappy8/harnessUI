import type { CSSProperties } from "react";

/** The least of a meter that is lit for anything that is not nothing: one or two percent of a bar
 *  this small would not be seen. */
const SHOWN_LEAST = 0.04;

const part = (v: number) => Math.min(1, Math.max(0, v));

/** A light meter: how much of something is taken (`value`, 0 to 1), and which part of that is the
 *  model's own, lit by the lamp. Only a picture of the figure beside it, always of the same figure.
 *  `value` null: not known, and the meter stays dark. */
export function Meter(props: { value: number | null; model?: number | null; className?: string }) {
  const all = props.value === null ? 0 : part(props.value);
  const model = Math.min(all, part(props.model ?? 0));
  return (
    <span
      aria-hidden
      data-meter-bar
      data-known={props.value === null ? undefined : ""}
      className={`meter ${props.className ?? ""}`}
      style={{ "--all": all === 0 ? 0 : Math.max(SHOWN_LEAST, all), "--model": model } as CSSProperties}
    >
      <i className="meter-all" />
      {model > 0 && <i className="meter-model" />}
    </span>
  );
}
