// The task's editors: Enter applies a one-line edit, Escape cancels it, and Escape is the
// editor's own key (0.4.1 T5 N1): Talk stays on, and the window's Esc does not stop the reply.
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useTalk } from "../../store/talk";
import { TalkPanel } from "../talk/TalkPanel";
import { TextEditor } from "./TaskEditors";

const INITIAL = useTalk.getState();

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  useTalk.setState(INITIAL, true);
});

describe("TextEditor", () => {
  it("applies with Enter and cancels with Escape", () => {
    const onApply = vi.fn();
    const onCancel = vi.fn();
    render(<TextEditor label="Goal" value="Ship it" busy={false} onApply={onApply} onCancel={onCancel} />);
    const field = screen.getByRole("textbox", { name: "Goal" });
    fireEvent.change(field, { target: { value: "Ship it today" } });
    fireEvent.keyDown(field, { key: "Enter" });
    expect(onApply).toHaveBeenCalledWith("Ship it today");
    fireEvent.keyDown(field, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("takes Escape as its own: Talk stays on and the key is marked taken", () => {
    const end = vi.fn();
    const onCancel = vi.fn();
    vi.stubGlobal("requestAnimationFrame", () => 0);
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    act(() => useTalk.setState({ phase: "listening", line: "Listening", end }));
    render(
      <>
        <TalkPanel />
        <TextEditor label="Goal" value="Ship it" busy={false} onApply={vi.fn()} onCancel={onCancel} />
      </>,
    );
    const field = screen.getByRole("textbox", { name: "Goal" });
    field.focus();
    expect(fireEvent.keyDown(field, { key: "Escape" })).toBe(false);
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(end).not.toHaveBeenCalled();
  });
});
