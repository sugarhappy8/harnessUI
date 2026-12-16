import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useTalk } from "../../store/talk";
import { TalkPanel } from "../talk/TalkPanel";
import { SourceEditor } from "./SourceEditor";

function Editor(props: { initial: string }) {
  const [text, setText] = useState(props.initial);
  return <SourceEditor label="Source" value={text} onChange={setText} />;
}

const INITIAL_TALK = useTalk.getState();

describe("SourceEditor", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    useTalk.setState(INITIAL_TALK, true);
  });

  it("Tab puts two spaces where the caret is, and the caret after them", () => {
    render(<Editor initial={"ab\ncd"} />);
    const box = screen.getByLabelText("Source") as HTMLTextAreaElement;
    box.setSelectionRange(1, 1);
    const typed = fireEvent.keyDown(box, { key: "Tab" });
    expect(typed).toBe(false); // the key did not move the focus on
    expect(box.value).toBe("a  b\ncd");
    expect(box.selectionStart).toBe(3);
    expect(box.selectionEnd).toBe(3);
  });

  it("Tab replaces what is selected", () => {
    render(<Editor initial={"abcdef"} />);
    const box = screen.getByLabelText("Source") as HTMLTextAreaElement;
    box.setSelectionRange(2, 4);
    fireEvent.keyDown(box, { key: "Tab" });
    expect(box.value).toBe("ab  ef");
  });

  it("leaves Shift+Tab alone, and Tab after Escape, so the keyboard can leave the box", () => {
    render(<Editor initial={"ab"} />);
    const box = screen.getByLabelText("Source") as HTMLTextAreaElement;
    expect(fireEvent.keyDown(box, { key: "Tab", shiftKey: true })).toBe(true);
    fireEvent.keyDown(box, { key: "Escape" });
    expect(fireEvent.keyDown(box, { key: "Tab" })).toBe(true);
    expect(box.value).toBe("ab");
    // Back in the box, Tab indents again.
    fireEvent.blur(box);
    expect(fireEvent.keyDown(box, { key: "Tab" })).toBe(false);
  });

  it("takes Escape as its own, so Talk stays on and the reply is not stopped (0.4.1 T5 N1)", () => {
    const end = vi.fn();
    vi.stubGlobal("requestAnimationFrame", () => 0);
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    act(() => useTalk.setState({ phase: "listening", line: "Listening", end }));
    render(
      <>
        <TalkPanel />
        <Editor initial={"ab"} />
      </>,
    );
    const box = screen.getByLabelText("Source") as HTMLTextAreaElement;
    box.focus();
    expect(fireEvent.keyDown(box, { key: "Escape" })).toBe(false);
    expect(end).not.toHaveBeenCalled();
    // Escape still lets the next Tab leave the box.
    expect(fireEvent.keyDown(box, { key: "Tab" })).toBe(true);
  });

  it("passes on what is typed", () => {
    render(<Editor initial={"a"} />);
    const box = screen.getByLabelText("Source") as HTMLTextAreaElement;
    fireEvent.change(box, { target: { value: "a<b>" } });
    expect(box.value).toBe("a<b>");
  });

  it("reports the selection and null when it is empty", () => {
    const onSelectionChange = vi.fn();
    render(<SourceEditor label="Source" value="hello world" onChange={() => undefined} onSelectionChange={onSelectionChange} />);
    const box = screen.getByLabelText("Source") as HTMLTextAreaElement;
    box.setSelectionRange(0, 5);
    fireEvent.select(box);
    expect(onSelectionChange).toHaveBeenLastCalledWith({ start: 0, end: 5 });

    box.setSelectionRange(6, 11);
    fireEvent.mouseUp(box);
    expect(onSelectionChange).toHaveBeenLastCalledWith({ start: 6, end: 11 });

    box.setSelectionRange(3, 3);
    fireEvent.keyUp(box);
    expect(onSelectionChange).toHaveBeenLastCalledWith(null);
  });
});
