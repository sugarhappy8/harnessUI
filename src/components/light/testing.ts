import { vi } from "vitest";

/** jsdom moves nothing: gives elements an `animate` that only notes what was asked, for the tests
 *  of what moves. `restore` puts everything back. */
export function fakeMotion(still = false) {
  const moves: { el: Element; frames: Keyframe[]; ms: number; animation: { id: string; onfinish: (() => void) | null } }[] = [];
  const proto = Element.prototype as unknown as { animate?: unknown; getAnimations?: unknown };
  const before = { animate: proto.animate, getAnimations: proto.getAnimations, matchMedia: window.matchMedia };
  proto.animate = function (this: Element, frames: Keyframe[], how: KeyframeAnimationOptions) {
    const animation = { id: "", onfinish: null, oncancel: null, cancel: vi.fn() };
    moves.push({ el: this, frames, ms: Number(how.duration), animation });
    return animation;
  };
  proto.getAnimations = function (this: Element) {
    return moves.filter((m) => m.el === this).map((m) => m.animation);
  };
  window.matchMedia = ((query: string) => ({ matches: still && query.includes("reduce"), media: query })) as unknown as typeof window.matchMedia;
  return {
    moves,
    restore() {
      proto.animate = before.animate;
      proto.getAnimations = before.getAnimations;
      window.matchMedia = before.matchMedia;
    },
  };
}
