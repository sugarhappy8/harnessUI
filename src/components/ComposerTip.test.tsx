import { useRef, type ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { COMPOSER_TIP } from "../lib/words";
import { useDictate } from "../store/dictate";
import { useTalk } from "../store/talk";
import { COMPOSER_TIP_KEY, ComposerTip } from "./ComposerTip";

// Precaution for Radix popovers in jsdom.
if (typeof globalThis.ResizeObserver === "undefined") {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}

function Harness(props: { quiet?: boolean }) {
  const target = useRef<HTMLButtonElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  return (
    <div>
      <textarea ref={box} aria-label="Message" autoFocus />
      <button ref={target} type="button">
        Dictate
      </button>
      <button type="button">Other action</button>
      <ComposerTip target={target} box={box} quiet={props.quiet ?? false} />
    </div>
  );
}

beforeEach(() => {
  window.localStorage.removeItem(COMPOSER_TIP_KEY);
  useTalk.setState({ phase: "off" });
  useDictate.setState({ phase: "idle", where: null });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

/** Drawn, and the person presses in the box: that is when the tip may come. */
function go(ui: ReactElement) {
  const drawn = render(ui);
  fireEvent.click(screen.getByRole("textbox", { name: "Message" }));
  return drawn;
}

describe("ComposerTip (0.5.0 B4.2)", () => {
  it("B4.2: opens once by the Dictate button as the person goes to the box, and not on the next mount", () => {
    const first = render(<Harness />);
    // Drawn, with the keyboard in the box: nobody has seen the page yet.
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    fireEvent.click(screen.getByRole("textbox", { name: "Message" }));
    expect(screen.getByRole("dialog", { name: COMPOSER_TIP.label })).toBeTruthy();
    expect(window.localStorage.getItem(COMPOSER_TIP_KEY)).toBe("1");
    first.unmount();

    go(<Harness />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
  });

  it("B4.2: says what Dictate and Talk do, and offers Got it", () => {
    go(<Harness />);
    const dialog = screen.getByRole("dialog", { name: COMPOSER_TIP.label });
    expect(dialog.textContent).toContain(COMPOSER_TIP.dictate);
    expect(dialog.textContent).toContain(COMPOSER_TIP.talk);
    expect(screen.getByRole("button", { name: COMPOSER_TIP.ok })).toBeTruthy();
  });

  it("B4.2: Got it closes it and gives the keyboard back to the box", () => {
    go(<Harness />);
    const box = screen.getByRole("textbox", { name: "Message" });
    const gotIt = screen.getByRole("button", { name: COMPOSER_TIP.ok });
    gotIt.focus();
    expect(document.activeElement).toBe(gotIt);
    fireEvent.click(gotIt);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    expect(document.activeElement).toBe(box);
  });

  it("B4.2: Esc closes it, and the box has the keyboard", () => {
    const first = go(<Harness />);
    const box = screen.getByRole("textbox", { name: "Message" });
    expect(document.activeElement).toBe(box);
    fireEvent.keyDown(box, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    expect(document.activeElement).toBe(box);
    first.unmount();

    window.localStorage.removeItem(COMPOSER_TIP_KEY);
    go(<Harness />);
    const box2 = screen.getByRole("textbox", { name: "Message" });
    const gotIt = screen.getByRole("button", { name: COMPOSER_TIP.ok });
    gotIt.focus();
    fireEvent.keyDown(gotIt, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    expect(document.activeElement).toBe(box2);
  });

  it("B4.2: a press elsewhere closes it and leaves the keyboard where it went", async () => {
    go(<Harness />);
    expect(screen.getByRole("dialog", { name: COMPOSER_TIP.label })).toBeTruthy();
    await act(async () => {
      await new Promise((r) => setTimeout(r, 0));
    });
    const other = screen.getByRole("button", { name: "Other action" });
    fireEvent.pointerDown(other, { button: 0, ctrlKey: false });
    other.focus();
    fireEvent.click(other);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    expect(document.activeElement).toBe(other);
  });

  it("B4.2: is not shown when storage cannot be read, or cannot keep the mark", () => {
    const proto = Object.getPrototypeOf(window.localStorage) as Storage;

    vi.spyOn(proto, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    const r1 = go(<Harness />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    r1.unmount();
    vi.restoreAllMocks();

    vi.spyOn(proto, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });
    const r2 = go(<Harness />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    r2.unmount();
    vi.restoreAllMocks();

    vi.spyOn(proto, "setItem").mockImplementation(() => {});
    const r3 = go(<Harness />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    r3.unmount();
  });

  it("B4.2: is not shown while Talk is on or a recording runs, and closes for good if one starts", () => {
    useTalk.setState({ phase: "listening" });
    const r1 = go(<Harness />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    expect(window.localStorage.getItem(COMPOSER_TIP_KEY)).toBeNull();
    r1.unmount();

    useTalk.setState({ phase: "off" });
    useDictate.setState({ phase: "recording", where: "chat" });
    const r2 = go(<Harness />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    expect(window.localStorage.getItem(COMPOSER_TIP_KEY)).toBeNull();
    r2.unmount();

    useDictate.setState({ phase: "idle", where: null });
    go(<Harness />);
    expect(screen.getByRole("dialog", { name: COMPOSER_TIP.label })).toBeTruthy();

    act(() => {
      useTalk.setState({ phase: "listening" });
    });
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();

    act(() => {
      useTalk.setState({ phase: "off" });
    });
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
  });

  it("B4.2: is not shown over a box with text in it, and closes for good when text is typed", () => {
    const r1 = go(<Harness quiet />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    expect(window.localStorage.getItem(COMPOSER_TIP_KEY)).toBeNull();
    r1.unmount();

    const r2 = go(<Harness quiet={false} />);
    expect(screen.getByRole("dialog", { name: COMPOSER_TIP.label })).toBeTruthy();
    r2.rerender(<Harness quiet />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
    r2.rerender(<Harness quiet={false} />);
    expect(screen.queryByRole("dialog", { name: COMPOSER_TIP.label })).toBeNull();
  });
});
