import { useLayoutEffect, useRef, type ReactNode } from "react";
import { EASE, MOTION, move } from "../../lib/motion";

/** A figure that changes faster than this is only written anew: it would never come to rest. */
const REST_MS = 500;

/** A number or a few words that change in place (a percentage, a count on a tab, the line that says
 *  what is being waited for): the new ones settle in over 140 ms. One text, changed where it
 *  stands, so a screen reader and a test read it as before. `value` is what counts as a change. */
export function Changing(props: { value: string | number; children?: ReactNode; className?: string }) {
  const { value } = props;
  const el = useRef<HTMLSpanElement>(null);
  const last = useRef({ value, at: -REST_MS });
  useLayoutEffect(() => {
    if (last.current.value === value) return;
    const now = performance.now();
    const rested = now - last.current.at >= REST_MS;
    last.current = { value, at: now };
    if (rested) {
      move(el.current, [{ opacity: 0.2, transform: "translateY(0.22em)" }, { opacity: 1, transform: "none" }], {
        ms: MOTION.quick,
        ease: EASE.out,
        name: "change",
      });
    }
  }, [value]);
  return (
    <span ref={el} className={`inline-block ${props.className ?? ""}`}>
      {props.children ?? value}
    </span>
  );
}
