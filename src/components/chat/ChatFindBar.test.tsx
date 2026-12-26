import { useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { MessageDto } from "../../lib/types";
import { UiProviders } from "../ui/UiProviders";
import { ChatFindBar } from "./ChatFindBar";
import { findMatchingMessageIds, nextMatchIndex } from "./chatFind";

afterEach(cleanup);

function msg(id: number, role: "user" | "assistant" | "tool", text: string, reasoning: string | null = null): MessageDto {
  return {
    id,
    parentId: id > 1 ? id - 1 : null,
    role,
    text,
    reasoning,
    status: "complete",
    modelRef: null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: null,
    error: null,
    createdAt: 0,
    siblingIds: [id],
    imageIds: [],
    documents: [],
    toolCalls: [],
    toolResult: null,
  };
}

describe("chatFind helpers", () => {
  it("matches case-insensitively across user/assistant text and reasoning, skipping tool messages", () => {
    const messages = [
      msg(1, "user", "Check the ALPHA service"),
      msg(2, "tool", "alpha internal output"),
      msg(3, "assistant", "Done checking.", "Looking closely at alpha logs."),
      msg(4, "assistant", "Beta summary"),
    ];
    expect(findMatchingMessageIds(messages, "  alpha ")).toEqual([1, 3]);
    expect(findMatchingMessageIds(messages, "   ")).toEqual([]);
  });

  it("wraps match indices forward and backward cleanly", () => {
    expect(nextMatchIndex(0, 3, 1)).toBe(1);
    expect(nextMatchIndex(2, 3, 1)).toBe(0);
    expect(nextMatchIndex(0, 3, -1)).toBe(2);
    expect(nextMatchIndex(0, 0, 1)).toBe(0);
  });
});

describe("ChatFindBar", () => {
  function Harness(props: {
    open?: boolean;
    query?: string;
    matchCount?: number;
    activeIndex?: number;
    onQueryChange?: (q: string) => void;
    onStep?: (d: 1 | -1) => void;
    onClose?: () => void;
  }) {
    const ref = useRef<HTMLInputElement>(null);
    return (
      <UiProviders>
        <ChatFindBar
          open={props.open ?? true}
          query={props.query ?? ""}
          matchCount={props.matchCount ?? 0}
          activeIndex={props.activeIndex ?? 0}
          inputRef={ref}
          onQueryChange={props.onQueryChange ?? vi.fn()}
          onStep={props.onStep ?? vi.fn()}
          onClose={props.onClose ?? vi.fn()}
        />
      </UiProviders>
    );
  }

  it("shows live match count and disables arrows when no matches exist", () => {
    render(<Harness query="needle" matchCount={0} activeIndex={0} />);
    expect(screen.getByText("No matches")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Previous match" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Next match" }) as HTMLButtonElement).disabled).toBe(true);

    cleanup();
    render(<Harness query="needle" matchCount={4} activeIndex={1} />);
    expect(screen.getByText("2 of 4")).toBeTruthy();
  });

  it("steps on Enter/Shift+Enter and prevents default on Escape so running replies stay alive", () => {
    const onStep = vi.fn();
    const onClose = vi.fn();
    render(<Harness query="ok" matchCount={3} activeIndex={0} onStep={onStep} onClose={onClose} />);
    const input = screen.getByRole("searchbox", { name: "Find in this chat" });
    fireEvent.keyDown(input, { key: "Enter" });
    fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
    expect(onStep).toHaveBeenNthCalledWith(1, 1);
    expect(onStep).toHaveBeenNthCalledWith(2, -1);

    const windowEscape = vi.fn();
    window.addEventListener("keydown", windowEscape);
    try {
      const escEvent = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
      input.dispatchEvent(escEvent);
      expect(escEvent.defaultPrevented).toBe(true);
      expect(onClose).toHaveBeenCalledTimes(1);
      expect(windowEscape).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("keydown", windowEscape);
    }
  });
});
