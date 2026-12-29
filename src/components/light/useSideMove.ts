import { useLayoutEffect, type RefObject } from "react";
import { MOTION, move } from "../../lib/motion";

const listIn = (row: HTMLElement | null) => row?.querySelector<HTMLElement>(":scope > aside") ?? null;

/** How wide the list in `row` stands there, 0 while it is folded. Read as the person asks: once
 *  folded it can no longer be measured. */
export function sideWidth(row: HTMLElement | null): number {
  return listIn(row)?.offsetWidth ?? 0;
}

/** The chat list slides in and out as the person shows or folds it, and the rest goes along with
 *  it. The page has its new shape at once: only where things are drawn moves. `row` holds the list
 *  (its `aside`) and `stage` what stands beside it. `askedRef` is set to `sideWidth` as the person
 *  asks for it: a list the app moves by itself (a narrow window, the Panel) is simply there or gone. */
export function useSideMove(
  row: RefObject<HTMLElement | null>,
  stage: RefObject<HTMLElement | null>,
  open: boolean,
  askedRef: RefObject<number | null>,
): void {
  useLayoutEffect(() => {
    const before = askedRef.current;
    if (before === null) return;
    askedRef.current = null;
    if (open) {
      move(listIn(row.current), [{ opacity: 0, transform: "translateX(-1.5rem)" }, { opacity: 1, transform: "none" }], { name: "side" });
    }
    const from = open ? -sideWidth(row.current) : before;
    move(stage.current, [{ transform: `translateX(${from}px)` }, { transform: "none" }], {
      ms: open ? MOTION.base : 180,
      name: "side",
    });
  }, [open, row, stage, askedRef]);
}
