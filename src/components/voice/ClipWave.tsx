import { useEffect, useMemo, useState, type CSSProperties, type RefObject } from "react";
import { resample } from "../../lib/wavPeaks";

/** From one bar to the next, in pixels at 100 % text. */
const PITCH = 4;

/** How many bars fit in `el`, counted again when its width changes. */
function useBars(el: RefObject<HTMLElement | null>): number {
  const [bars, setBars] = useState(0);
  useEffect(() => {
    const at = el.current;
    if (!at || typeof ResizeObserver === "undefined") return;
    const count = () => setBars(Math.max(0, Math.floor(at.clientWidth / PITCH)));
    const sized = new ResizeObserver(count);
    sized.observe(at);
    count();
    return () => sized.disconnect();
  }, [el]);
  return bars;
}

/** A clip's sound as bars, the part that was played lit: the picture inside the seek bar's track.
 *  The slider over it is what is moved and read out. */
export function ClipWave(props: { peaks: readonly number[]; at: number; playing: boolean; within: RefObject<HTMLElement | null> }) {
  const bars = useBars(props.within);
  const drawing = useMemo(() => {
    const heights = bars === 0 ? props.peaks : resample(props.peaks, bars);
    const n = heights.length;
    const d = heights
      .map((h, i) => {
        // Never nothing: a pause in the words is a row of dots.
        const half = Math.max(0.05, h * 0.46);
        return `M${i + 0.5} ${(0.5 - half).toFixed(3)}V${(0.5 + half).toFixed(3)}`;
      })
      .join("");
    return (
      <svg viewBox={`0 0 ${n} 1`} preserveAspectRatio="none">
        <path d={d} />
      </svg>
    );
  }, [props.peaks, bars]);
  return (
    <span aria-hidden data-clip-wave data-playing={props.playing ? "" : undefined} className="wave" style={{ "--at": props.at } as CSSProperties}>
      {drawing}
      <span className="wave-lit">
        <span>{drawing}</span>
      </span>
    </span>
  );
}
