import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { EASE, move } from "../../lib/motion";

/** What a chosen one is marked with, by whoever draws it. */
const CHOSEN =
  '[aria-selected="true"],[aria-pressed="true"],[aria-current="page"],[data-state="active"],[data-state="on"],[data-state="checked"]';

interface Spot {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Where `el` stands in `box`. Layout offsets, not screen rectangles: a dialog is scaled while it
 *  opens. */
function spotOf(el: HTMLElement, box: HTMLElement): Spot {
  let x = 0;
  let y = 0;
  let at: HTMLElement | null = el;
  while (at && at !== box) {
    x += at.offsetLeft;
    y += at.offsetTop;
    at = at.offsetParent as HTMLElement | null;
  }
  return { x, y, w: el.offsetWidth, h: el.offsetHeight };
}

/** The light on the chosen one of a row or a list (tabs, chips, a segmented control, a dialog's
 *  pages): one light that goes from the old choice to the new. Put it first inside the box that
 *  holds the choices; the box is `relative isolate`, and the choices need no ground of their own.
 *
 *      <div ref={box} role="tablist" className="niche relative isolate flex p-0.5">
 *        <MovingLight within={box} watch={tab} />
 *        {tabs.map(…)}
 *
 *  `watch` is the choice. The chosen one is found by its own state (`aria-selected`,
 *  `aria-pressed`, `aria-current`, Radix's `data-state`), which is also what says it: this is only
 *  a picture. `className` is how it looks: `lit-slab` (a raised slab, the default), `lit-row` (a
 *  row of a list with the lamp at its side) or `lit-chip` (the accent's edge and tint). */
export function MovingLight(props: { within: RefObject<HTMLElement | null>; watch: unknown; className?: string }) {
  const { within, watch } = props;
  const light = useRef<HTMLSpanElement>(null);
  const last = useRef<Spot | null>(null);

  const place = (glide: boolean) => {
    const el = light.current;
    // As it is first drawn, the box's own ref is not set yet.
    const box = within.current ?? el?.parentElement;
    if (!box || !el) return;
    const chosen = box.querySelector<HTMLElement>(CHOSEN);
    const to = chosen ? spotOf(chosen, box) : null;
    if (!to || to.w === 0) {
      delete el.dataset.on;
      last.current = null;
      return;
    }
    el.dataset.on = "";
    el.style.cssText = `left:${to.x}px;top:${to.y}px;width:${to.w}px;height:${to.h}px`;
    const from = last.current;
    last.current = to;
    if (!glide || !from || (from.x === to.x && from.y === to.y)) return;
    move(
      el,
      [{ transform: `translate(${from.x - to.x}px, ${from.y - to.y}px) scale(${from.w / to.w}, ${from.h / to.h})` }, { transform: "none" }],
      { ms: 240, ease: EASE.out, name: "light" },
    );
  };
  const placeNow = useRef(place);
  useLayoutEffect(() => {
    placeNow.current = place;
  });
  useLayoutEffect(() => placeNow.current(true), [watch]);
  // The text size, the language or the window changed the row: the light is simply there.
  useEffect(() => {
    const box = within.current;
    if (!box || typeof ResizeObserver === "undefined") return;
    const sized = new ResizeObserver(() => placeNow.current(false));
    sized.observe(box);
    for (const child of box.children) if (child !== light.current) sized.observe(child);
    return () => sized.disconnect();
  }, [within, watch]);

  return <span ref={light} aria-hidden className={`moving-light ${props.className ?? "lit-slab"}`} />;
}
