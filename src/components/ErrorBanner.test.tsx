import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

// [0.0.7] The app's "main window shown" event, sent by hand here.
const shown = vi.hoisted(() => ({ handlers: new Set<() => void>() }));
vi.mock("../lib/windowShown", () => ({
  MAIN_WINDOW_SHOWN: "main-window-shown",
  onMainWindowShown: (handler: () => void) => {
    shown.handlers.add(handler);
    return () => shown.handlers.delete(handler);
  },
}));

const { ErrorBanner } = await import("./ErrorBanner");

const error = { code: "stepCap", message: "The model reached the step limit for one turn.", nextStep: "Choose Continue.", details: "" };

describe("ErrorBanner", () => {
  afterEach(cleanup);

  // [0.5.0 E10.1] Copy details and Copied come from the words shared with the crash box. The banner
  // is drawn again from a fresh copy of its module, with other words in words.ts, so a banner that
  // keeps words of its own shows the old ones and fails this test.
  it("Copy details uses the shared words", async () => {
    const writeText = vi.fn<(text: string) => Promise<void>>(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    vi.resetModules();
    vi.doMock("../lib/words", async (importOriginal) => ({
      ...(await importOriginal<typeof import("../lib/words")>()),
      COPY_DETAILS: { label: "Copy it (test words)", done: "Done (test words)" },
    }));
    try {
      const { ErrorBanner: FreshBanner } = await import("./ErrorBanner");
      render(<FreshBanner error={{ ...error, details: "code 42" }} />);
      expect(screen.getByRole("button", { name: "Copy it (test words)" })).toBeTruthy();
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Copy it (test words)" }));
      });
      expect(screen.getByRole("button", { name: "Done (test words)" })).toBeTruthy();
    } finally {
      vi.doUnmock("../lib/words");
      vi.resetModules();
    }
  });

  it("is an alert by default, with no action", () => {
    render(<ErrorBanner error={{ ...error, code: "http_500" }} />);
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
  });

  // A stop at the step limit is not a failure: it is a notice with the way forward.
  it("shows a notice with its action", () => {
    const onClick = vi.fn();
    render(<ErrorBanner error={error} tone="notice" action={{ label: "Continue", onClick }} />);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("status").textContent).toContain("step limit");
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  // [0.5.0 B3] A too-long chat's notice holds its own buttons (MemoryErrorActions): they are drawn
  // as the row's first part, ahead of the action, the second action and Copy details.
  it("B3: children are drawn first in the buttons row", () => {
    render(
      <ErrorBanner
        error={{ ...error, details: "the technical details" }}
        tone="notice"
        action={{ label: "Continue", onClick: () => undefined }}
        also={{ label: "Regenerate", onClick: () => undefined }}
      >
        <button type="button">Mine</button>
      </ErrorBanner>,
    );
    const row = screen.getByRole("button", { name: "Mine" }).parentElement as HTMLElement;
    expect([...row.children].map((b) => b.textContent)).toEqual(["Mine", "Continue", "Regenerate", "Copy details"]);
    // Inside the notice, under its two lines.
    expect(screen.getByRole("status").contains(row)).toBe(true);
    cleanup();
    // The row shows for children alone, with no action and no details.
    render(
      <ErrorBanner error={error} tone="notice">
        <button type="button">Mine</button>
      </ErrorBanner>,
    );
    expect(screen.getByRole("button", { name: "Mine" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Copy details" })).toBeNull();
    cleanup();
    // And not for nothing: no children, no action, no details, no row.
    render(<ErrorBanner error={error} tone="notice" />);
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });

  // [0.0.7] Continue appears as a step-capped turn ends, when the app may bring its window
  // back after stepping aside for computer use: a stray click must not set the agent going.
  it("with a delay, ignores clicks at first and again when the app brings its window back", () => {
    vi.useFakeTimers();
    try {
      const onClick = vi.fn();
      render(<ErrorBanner error={error} tone="notice" action={{ label: "Continue", onClick, delayMs: 700 }} />);
      const button = screen.getByRole("button", { name: "Continue" });
      fireEvent.click(button);
      expect(onClick).not.toHaveBeenCalled();
      expect(button.getAttribute("aria-disabled")).toBe("true");
      act(() => {
        vi.advanceTimersByTime(710);
      });
      act(() => {
        for (const h of [...shown.handlers]) h();
        button.click();
      });
      expect(onClick).not.toHaveBeenCalled();
      act(() => {
        vi.advanceTimersByTime(710);
      });
      fireEvent.click(button);
      expect(onClick).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("B3: a secondary action is drawn as a secondary button, with its delay", () => {
    vi.useFakeTimers();
    try {
      const onClick = vi.fn();
      render(<ErrorBanner error={error} tone="notice" action={{ label: "Continue", onClick, delayMs: 700, secondary: true }} />);
      const button = screen.getByRole("button", { name: "Continue" });
      expect(button.classList.contains("btn-primary")).toBe(false);
      expect(button.classList.contains("border")).toBe(true);
      expect(button.getAttribute("aria-disabled")).toBe("true");
      fireEvent.click(button);
      expect(onClick).not.toHaveBeenCalled();
      act(() => {
        vi.advanceTimersByTime(710);
      });
      fireEvent.click(button);
      expect(onClick).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });
});
