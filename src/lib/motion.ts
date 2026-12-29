// How everything in the app moves (docs/architecture/DESIGN.md). The same lengths and curves are
// in styles.css as --t-* and --ease-*; code that moves something itself takes them from here, so
// a list, a tab and a dialog never move at speeds of their own.
//
// Two rules hold for all of it: only `transform` and `opacity` move (a one-off reveal may open a
// grid row or a clip), and nothing waits for a movement: what the person did has happened by the
// time it is drawn.

/** Milliseconds. `press` answers a touch, `quick` swaps a small thing, `base` brings something in
 *  or moves it, `slow` is for what crosses the window. */
export const MOTION = { press: 90, quick: 140, base: 200, slow: 280 } as const;

export const EASE = {
  /** Arrives: quick at first, then settles. */
  out: "cubic-bezier(0.16, 1, 0.3, 1)",
  /** From place to place. */
  inOut: "cubic-bezier(0.6, 0, 0.3, 1)",
  /** Goes a hair past its place: marks and small toggles only. */
  spring: "cubic-bezier(0.34, 1.35, 0.64, 1)",
  /** Light crossing a wall. */
  light: "cubic-bezier(0.22, 0.7, 0.2, 1)",
} as const;

/** Whether the person asked their system for less motion (also where it cannot be asked). */
export function wantsStill(): boolean {
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? true;
}

/** Whether `el` may be moved now: the webview can, the person wants it, and the window is seen. */
export function canMove(el: Element | null): el is Element {
  return el !== null && typeof el.animate === "function" && document.visibilityState !== "hidden" && !wantsStill();
}

/** Moves `el` once, or does nothing where it should keep still. It starts from what is drawn
 *  now, and takes the place of a movement of the same `name` that is still going. */
export function move(
  el: Element | null,
  frames: Keyframe[],
  how: { ms?: number; ease?: string; delay?: number; name?: string } = {},
): Animation | null {
  if (!canMove(el)) return null;
  if (how.name) {
    for (const going of el.getAnimations?.() ?? []) if (going.id === how.name) going.cancel();
  }
  const animation = el.animate(frames, {
    duration: how.ms ?? MOTION.base,
    easing: how.ease ?? EASE.out,
    delay: how.delay ?? 0,
    // Waiting for its turn, it already stands where it starts from.
    fill: how.delay ? "backwards" : "none",
  });
  if (how.name) animation.id = how.name;
  return animation;
}

/** Entrance classes play once for each element, however often what holds it is hidden and shown:
 *  a section that comes back (`hidden`, so its boxes are made anew) would else bring in every card
 *  again. Marks an element whose entrance ended; styles/motion.css takes it from there. */
function entered(e: AnimationEvent): void {
  if ((e.target instanceof HTMLElement || e.target instanceof SVGElement) && ENTRANCES.has(e.animationName)) e.target.dataset.entered = "";
}
const ENTRANCES = new Set([
  "rise-in",
  "fade-in",
  "tab-in",
  "toast-in",
  "pane-in-near",
  "pane-in-far",
  "swap-in",
  "ring-in",
  "draw-over",
  "shake-once",
  "ring-out",
  "exposed",
]);

/** `data-window-hidden` on the page while the window is not seen: everything that keeps moving
 *  stops (styles/motion.css), whatever the webview does by itself. */
function seen(): void {
  document.documentElement.toggleAttribute("data-window-hidden", document.visibilityState === "hidden");
}

/** Once, as a window starts. Answers what takes it back. */
export function installMotion(): () => void {
  document.addEventListener("animationend", entered);
  document.addEventListener("visibilitychange", seen);
  seen();
  return () => {
    document.removeEventListener("animationend", entered);
    document.removeEventListener("visibilitychange", seen);
  };
}
