import type { CSSProperties, ReactNode } from "react";
import { STUDIO_CARD } from "../../lib/words";
import { frameStyle, sidesOfRun } from "./results";
import type { Run } from "./types";

/** The most frames drawn: a run of more pictures says which one it is at in its line. */
const MOST_FRAMES = 4;

/** The frames of a run that is being made, one for each picture asked for, each where its picture
 *  will hang and as large: nothing moves when it comes. The light rises in the one being drawn as
 *  its steps go; a finished one is full of it, a later one is still dark. It is the run's progress
 *  bar too. `forming`: the picture so far, which lies under the light. */
export function Developing(props: { run: Run; pct: number | null; forming?: ReactNode }) {
  const { run, pct } = props;
  const style = frameStyle(sidesOfRun(run));
  const count = Math.min(MOST_FRAMES, Math.max(1, run.local?.pictures ?? 1));
  const now = Math.min(count, run.local?.picture ?? 1);
  // The share is of the whole run: this picture's own part of it.
  const own = Math.min(1, Math.max(0.06, ((pct ?? 0) / 100) * count - (now - 1)));
  return (
    <div
      {...(pct === null
        ? { "aria-hidden": true }
        : { role: "progressbar", "aria-label": STUDIO_CARD.progress, "aria-valuemin": 0, "aria-valuemax": 100, "aria-valuenow": pct })}
      data-developing
      className="flex flex-wrap gap-2"
    >
      {Array.from({ length: count }, (_, i) => (
        <span
          key={i}
          className="niche developing block max-w-full rounded-xl"
          style={{ ...style, "--done": i + 1 < now ? 1 : i + 1 === now ? own : 0 } as CSSProperties}
        >
          {i + 1 === now && props.forming}
          <i />
        </span>
      ))}
    </div>
  );
}
