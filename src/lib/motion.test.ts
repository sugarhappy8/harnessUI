import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { fakeMotion } from "../components/light/testing";
import { canMove, installMotion, MOTION, move } from "./motion";

const css = readFileSync(resolve(__dirname, "../styles.css"), "utf8");

function setHidden(hidden: boolean) {
  Object.defineProperty(document, "visibilityState", { value: hidden ? "hidden" : "visible", configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
}

let motion: ReturnType<typeof fakeMotion> | undefined;
afterEach(() => {
  motion?.restore();
  motion = undefined;
  setHidden(false);
  document.body.replaceChildren();
});

describe("motion", () => {
  it("has the same lengths in the stylesheet and in the code", () => {
    for (const [name, ms] of Object.entries(MOTION)) expect(css).toContain(`--t-${name}: ${ms}ms;`);
  });

  it("keeps still where the webview cannot move, the person asked for less motion, or nobody sees it", () => {
    const el = document.createElement("div");
    expect(canMove(el)).toBe(false);
    motion = fakeMotion(true);
    expect(canMove(el)).toBe(false);
    motion.restore();
    motion = fakeMotion();
    expect(canMove(el)).toBe(true);
    setHidden(true);
    expect(canMove(el)).toBe(false);
    expect(move(el, [{}])).toBeNull();
    expect(motion.moves).toHaveLength(0);
  });

  it("ends a movement of the same name before it starts the next", () => {
    motion = fakeMotion();
    const el = document.createElement("div");
    const first = move(el, [{ opacity: 0 }], { name: "x" });
    move(el, [{ opacity: 0 }], { name: "x" });
    expect(vi.mocked(first!.cancel)).toHaveBeenCalledTimes(1);
  });

  it("plays an entrance once, and says when the window is not seen", () => {
    const stop = installMotion();
    const el = document.body.appendChild(document.createElement("div"));
    const ended = (animationName: string) => el.dispatchEvent(Object.assign(new Event("animationend", { bubbles: true }), { animationName }));
    ended("spin");
    expect(el.dataset.entered).toBeUndefined();
    ended("rise-in");
    expect(el.dataset.entered).toBe("");
    // One-off marks too: a tick or a star does not come on again when its section is shown again.
    const mark = document.body.appendChild(document.createElement("i"));
    mark.dispatchEvent(Object.assign(new Event("animationend", { bubbles: true }), { animationName: "swap-in" }));
    expect(mark.dataset.entered).toBe("");
    setHidden(true);
    expect(document.documentElement.hasAttribute("data-window-hidden")).toBe(true);
    setHidden(false);
    expect(document.documentElement.hasAttribute("data-window-hidden")).toBe(false);
    stop();
    setHidden(true);
    expect(document.documentElement.hasAttribute("data-window-hidden")).toBe(false);
  });
});
