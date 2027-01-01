// The task's editors: Enter applies a one-line edit, Escape cancels it, and Escape is the
// editor's own key (0.4.1 T5 N1): Talk stays on, and the window's Esc does not stop the reply.
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useTalk } from "../../store/talk";
import { TalkPanel } from "../talk/TalkPanel";
import { ConstraintsEditor, StepsEditor, TextEditor } from "./TaskEditors";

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

it("does not apply on the Enter that takes an input method's word", () => {
  const onApply = vi.fn();
  render(<TextEditor label="Next action" value="ほん" busy={false} onApply={onApply} onCancel={vi.fn()} />);
  const field = screen.getByRole("textbox", { name: "Next action" });
  fireEvent.keyDown(field, { key: "Enter", isComposing: true });
  fireEvent.keyDown(field, { key: "Enter", keyCode: 229 });
  expect(onApply).not.toHaveBeenCalled();
  fireEvent.keyDown(field, { key: "Enter" });
  expect(onApply).toHaveBeenCalledWith("ほん");
});

// [1.1.0 V7] Every control of an editor takes Escape as its field does: the edit is left, and the window's
// Esc (which closes the panel, or stops the reply) does not see the key. The panel would drop the edit.
it("leaves the edit on Escape with the focus on any of its buttons, in each editor", () => {
  const onCancel = vi.fn();
  const shared = { busy: false, onApply: vi.fn(), onCancel };
  render(
    <>
      <TextEditor label="Goal" value="Ship it" {...shared} />
      <ConstraintsEditor value={["No new dependencies"]} {...shared} />
      <StepsEditor value={[{ text: "Read it", status: "todo", byUser: false }]} {...shared} />
    </>,
  );
  const buttons = screen.getAllByRole("button");
  // Apply and Cancel of the three, and the steps' own: the step's mark, Remove step 1 and Add a step.
  expect(buttons).toHaveLength(9);
  buttons.forEach((button, i) => {
    button.focus();
    expect(fireEvent.keyDown(button, { key: "Escape" }), button.textContent ?? String(i)).toBe(false);
    expect(onCancel).toHaveBeenCalledTimes(i + 1);
  });
});

// [1.1.0 V7] An Escape that ends an input method's word is the method's: the edit and its words stay.
it("keeps the edit on the Escape that ends an input method's word", () => {
  const onCancel = vi.fn();
  const shared = { busy: false, onApply: vi.fn(), onCancel };
  render(
    <>
      <TextEditor label="Next action" value="ほん" {...shared} />
      <TextEditor label="Goal" value="ほん" multiline {...shared} />
      <ConstraintsEditor value={["ほん"]} {...shared} />
      <StepsEditor value={[{ text: "ほん", status: "todo", byUser: false }]} {...shared} />
    </>,
  );
  for (const field of screen.getAllByRole("textbox")) {
    fireEvent.keyDown(field, { key: "Escape", isComposing: true });
    fireEvent.keyDown(field, { key: "Escape", keyCode: 229 });
  }
  expect(onCancel).not.toHaveBeenCalled();
});

// The window's Esc stops the reply being written unless the field took the key.
it("takes Escape in the editors of more than one line too", () => {
  const onCancel = vi.fn();
  const shared = { busy: false, onApply: vi.fn(), onCancel };
  render(
    <>
      <TextEditor label="Goal" value="Ship it" multiline {...shared} />
      <ConstraintsEditor value={["No new dependencies"]} {...shared} />
      <StepsEditor value={[{ text: "Read it", status: "todo", byUser: false }]} {...shared} />
    </>,
  );
  ["Goal", "Constraints, one per line", "Step 1"].forEach((name, i) => {
    expect(fireEvent.keyDown(screen.getByRole("textbox", { name }), { key: "Escape" }), name).toBe(false);
    expect(onCancel).toHaveBeenCalledTimes(i + 1);
  });
});
