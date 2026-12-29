import { useLayoutEffect, useRef, type RefObject } from "react";
import { EASE, MOTION, move } from "../../lib/motion";

/** The part of the app that is shown comes in from the side it is on (Chat, Studio, Voice from left
 *  to right), 200 ms. The one that goes is gone at once. Only a picture of moving: the section can
 *  be typed in from its first frame. `order` is where the shown one stands. */
export function useSectionArrival(stage: RefObject<HTMLElement | null>, order: number): void {
  const last = useRef(order);
  useLayoutEffect(() => {
    const from = last.current;
    last.current = order;
    if (from === order) return;
    const shown = [...(stage.current?.children ?? [])].find((el) => el instanceof HTMLElement && !el.hidden);
    // It comes in as one piece: what is in it does not come in by itself as well.
    for (const el of shown?.querySelectorAll<HTMLElement>(".enter, .enter-fade, .tab-enter") ?? []) el.dataset.entered = "";
    move(shown ?? null, [{ opacity: 0, transform: `translateX(${order > from ? 14 : -14}px)` }, { opacity: 1, transform: "none" }], {
      ms: MOTION.base,
      ease: EASE.out,
      name: "arrive",
    });
  }, [stage, order]);
}
