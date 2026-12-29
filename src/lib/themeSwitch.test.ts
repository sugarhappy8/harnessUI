import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { switchTheme } from "./themeSwitch";

const root = document.documentElement;
const before = window.matchMedia;
const shades = () => document.querySelectorAll("[data-theme-shade]");
const motion = (reduce: boolean) => (window.matchMedia = ((q: string) => ({ matches: reduce && q.includes("reduce") })) as never);
const animate = vi.fn();

beforeEach(() => {
  const sheet = document.createElement("style");
  sheet.textContent = ':root{--bg:#fff}:root[data-theme="dark"]{--bg:#000}';
  sheet.dataset.test = "";
  document.head.append(sheet);
  animate.mockImplementation(() => ({ cancel: vi.fn() }));
  Element.prototype.animate = animate as never;
});
afterEach(() => {
  document.querySelector("style[data-test]")?.remove();
  shades().forEach((s) => s.remove());
  delete (Element.prototype as { animate?: unknown }).animate;
  animate.mockReset();
  window.matchMedia = before;
  delete root.dataset.theme;
});

it("changes the theme at once, and moves nothing for less motion", () => {
  motion(true);
  switchTheme("dark");
  expect(root.dataset.theme).toBe("dark");
  expect(animate).not.toHaveBeenCalled();
  expect(shades()).toHaveLength(0);
});

it("changes it before anything moves, with the page's own transitions off meanwhile", async () => {
  motion(false);
  switchTheme("dark");
  expect(root.dataset.theme).toBe("dark");
  expect(root.dataset.switching).toBe("");
  await vi.waitFor(() => expect(root.dataset.switching).toBeUndefined());
});

it("lays one shade over the page that takes no press and goes by itself, however fast the next choice comes", () => {
  motion(false);
  switchTheme("dark");
  switchTheme("light");
  expect(root.dataset.theme).toBe("light");
  expect(shades()).toHaveLength(1);
  expect(shades()[0]!.getAttribute("aria-hidden")).toBe("true");
  (animate.mock.results.at(-1)!.value as Animation).onfinish!(new Event("finish") as never);
  expect(shades()).toHaveLength(0);
});
