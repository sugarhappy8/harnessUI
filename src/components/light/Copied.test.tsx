import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { COPIED_MS, CopyMark, useCopied } from "./Copied";

function Two() {
  const [copied, flash] = useCopied();
  return (
    <>
      {["a", "b"].map((key) => (
        <button key={key} data-copied={copied === key} onClick={() => flash(key)}>
          {key}
          <CopyMark copied={copied === key} />
        </button>
      ))}
    </>
  );
}
const says = (name: string) => screen.getByRole("button", { name }).dataset.copied;
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const wait = (ms: number) => act(() => void vi.advanceTimersByTime(ms));

describe("useCopied", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("says so for a moment, for one button at a time", () => {
    render(<Two />);
    press("a");
    expect([says("a"), says("b")]).toEqual(["true", "false"]);
    press("b");
    expect([says("a"), says("b")]).toEqual(["false", "true"]);
    wait(COPIED_MS);
    expect([says("a"), says("b")]).toEqual(["false", "false"]);
  });

  it("starts the time again with a second press", () => {
    render(<Two />);
    press("a");
    wait(COPIED_MS - 100);
    press("a");
    wait(COPIED_MS - 100);
    expect(says("a")).toBe("true");
    wait(100);
    expect(says("a")).toBe("false");
  });

  it("leaves no timer running when the button goes", () => {
    const { unmount } = render(<Two />);
    press("a");
    unmount();
    expect(vi.getTimerCount()).toBe(0);
  });
});
