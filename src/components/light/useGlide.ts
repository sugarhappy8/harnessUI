import { useLayoutEffect, type RefObject } from "react";
import { move } from "../../lib/motion";

/** Where a box named `key` last stood, and when it left. */
const left = new Map<string, { top: number; at: number }>();
/** A box that comes back later than this is a new one: it is simply there. */
const SAME_MOVE_MS = 400;

/** Carries a box from where it stood to where it stands now, when the page draws it anew in
 *  another place (the message box: the middle of the home page, then the foot of the chat its
 *  first message starts). Only its `transform` moves, once, and it can be used while it moves. */
export function useGlide(ref: RefObject<HTMLElement | null>, key: string): void {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const from = left.get(key);
    left.delete(key);
    if (from && performance.now() - from.at < SAME_MOVE_MS) {
      const by = from.top - el.getBoundingClientRect().top;
      // It crosses half the window: a little longer than anything else (MOTION.slow).
      if (Math.abs(by) > 24) move(el, [{ transform: `translateY(${by}px)` }, { transform: "none" }], { ms: 340, name: "glide" });
    }
    return () => {
      left.set(key, { top: el.getBoundingClientRect().top, at: performance.now() });
    };
  }, [ref, key]);
}
