// [0.5.0 E1.1, review] Whether the Panel covers the chat: the page is under 42.5rem (680 px) wide,
// read from the same media query as the Panel's classes, and followed as it changes.
import { afterEach, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";
import { usePanelCovers } from "./usePanelCovers";

/** A `matchMedia` whose answer for the Panel's query the test changes. */
function media(matches: boolean) {
  const listeners = new Set<() => void>();
  const list = {
    matches,
    media: "",
    addEventListener: (_: string, fn: () => void) => listeners.add(fn),
    removeEventListener: (_: string, fn: () => void) => listeners.delete(fn),
  };
  const asked: string[] = [];
  vi.stubGlobal(
    "matchMedia",
    vi.fn((query: string) => {
      asked.push(query);
      return list;
    }),
  );
  return {
    asked,
    listeners,
    set(now: boolean) {
      list.matches = now;
      for (const fn of listeners) fn();
    },
  };
}

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it("answers the Panel's media query, and follows it as the window changes", () => {
  const m = media(true);
  const { result, unmount } = renderHook(() => usePanelCovers());
  expect(m.asked).toContain("(width < 42.5rem)");
  expect(result.current).toBe(true);
  act(() => m.set(false));
  expect(result.current).toBe(false);
  act(() => m.set(true));
  expect(result.current).toBe(true);
  unmount();
  expect(m.listeners.size).toBe(0);
});

it("is false where the page has no media queries", () => {
  vi.stubGlobal("matchMedia", undefined);
  const { result } = renderHook(() => usePanelCovers());
  expect(result.current).toBe(false);
});

it("asks about a wider page when the Text size grows", () => {
  const m = media(false);
  const { unmount } = renderHook(() => usePanelCovers());
  try {
    document.documentElement.style.fontSize = "24px";
    act(() => void window.dispatchEvent(new Event("resize")));
    expect(m.asked[m.asked.length - 1]).toBe("(width < 63.75rem)");
    expect(m.listeners.size).toBe(1);
  } finally {
    document.documentElement.style.fontSize = "";
  }
  unmount();
  expect(m.listeners.size).toBe(0);
});
