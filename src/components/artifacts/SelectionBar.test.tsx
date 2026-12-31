import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { SelectionBar } from "./SelectionBar";
import { RECENT_LANGUAGES_KEY } from "./selectionEdit";

const ARTIFACT = { id: 3, title: "Launch plan" };
const SOURCE = "Intro line.\nRewrite this paragraph cleanly.\nOutro line.";
const RANGE = {
  start: SOURCE.indexOf("Rewrite this paragraph cleanly."),
  end: SOURCE.indexOf("Rewrite this paragraph cleanly.") + "Rewrite this paragraph cleanly.".length,
};

describe("SelectionBar (0.6.0 C16)", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });
  afterEach(cleanup);

  it("is disabled with unsaved changes", () => {
    const onSend = vi.fn();
    render(
      <SelectionBar
        artifact={ARTIFACT}
        source={SOURCE}
        selection={RANGE}
        unsaved={true}
        noTools={false}
        busy={false}
        onSend={onSend}
      />,
    );
    expect(screen.getByText("Save or discard your edits first.")).toBeTruthy();
    for (const label of ["Change this…", "Shorter", "Simpler", "Fix mistakes", "Translate to…"]) {
      const btn = screen.getByRole("button", { name: label }) as HTMLButtonElement;
      expect(btn.disabled).toBe(true);
      fireEvent.click(btn);
    }
    expect(onSend).not.toHaveBeenCalled();
  });

  it("is disabled when the model can't use tools", () => {
    const onSend = vi.fn();
    render(
      <SelectionBar
        artifact={ARTIFACT}
        source={SOURCE}
        selection={RANGE}
        unsaved={false}
        noTools={true}
        busy={false}
        onSend={onSend}
      />,
    );
    expect(screen.getByText("This model can't change artifacts.")).toBeTruthy();
    for (const label of ["Change this…", "Shorter", "Simpler", "Fix mistakes", "Translate to…"]) {
      const btn = screen.getByRole("button", { name: label }) as HTMLButtonElement;
      expect(btn.disabled).toBe(true);
    }
    expect(onSend).not.toHaveBeenCalled();
  });

  it("Enter in Change this sends", () => {
    const onSend = vi.fn();
    render(
      <SelectionBar
        artifact={ARTIFACT}
        source={SOURCE}
        selection={RANGE}
        unsaved={false}
        noTools={false}
        busy={false}
        onSend={onSend}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Change this…" }));
    const input = screen.getByLabelText("What should change?");
    fireEvent.change(input, { target: { value: "Make it friendlier" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(onSend).toHaveBeenCalledTimes(1);
    const sent = onSend.mock.calls[0]?.[0] as string;
    expect(sent).toContain("Launch plan");
    expect(sent).toContain("Rewrite this paragraph cleanly.");
    expect(sent).toContain("Make it friendlier");
    expect(sent).toContain("update_artifact");
  });

  // [1.1.0 V7] The panel closes on an Escape nothing took, and what was typed would go with it.
  it("Escape leaves Change this, in its field and on its buttons, but not an input method's Escape", () => {
    render(
      <SelectionBar
        artifact={ARTIFACT}
        source={SOURCE}
        selection={RANGE}
        unsaved={false}
        noTools={false}
        busy={false}
        onSend={vi.fn()}
      />,
    );
    const field = () => screen.queryByRole("textbox", { name: "What should change?" });
    for (const at of ["field", "Send", "Cancel"]) {
      fireEvent.click(screen.getByRole("button", { name: "Change this…" }));
      fireEvent.change(field()!, { target: { value: "Make it formal" } });
      fireEvent.keyDown(field()!, { key: "Escape", isComposing: true });
      fireEvent.keyDown(field()!, { key: "Escape", keyCode: 229 });
      expect(field(), at).not.toBeNull();
      const control = at === "field" ? field()! : screen.getByRole("button", { name: at });
      expect(fireEvent.keyDown(control, { key: "Escape" }), at).toBe(false);
      expect(field(), at).toBeNull();
    }
  });

  it("Translate to offers the languages used before and sends the one typed", async () => {
    window.localStorage.setItem(
      RECENT_LANGUAGES_KEY,
      JSON.stringify(["French", "Japanese", "German", "Italian", "Portuguese", "ExtraIgnored"]),
    );
    const onSend = vi.fn();
    render(
      <SelectionBar
        artifact={ARTIFACT}
        source={SOURCE}
        selection={RANGE}
        unsaved={false}
        noTools={false}
        busy={false}
        onSend={onSend}
      />,
    );
    const trigger = screen.getByRole("button", { name: "Translate to…" });
    await act(async () => {
      fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
      fireEvent.click(trigger);
    });
    expect(await screen.findByRole("menuitem", { name: "French" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Japanese" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "ExtraIgnored" })).toBeNull();

    const longName = "Arabic with a very long description that exceeds forty characters easily";
    const field = screen.getByLabelText("Another language");
    fireEvent.change(field, { target: { value: longName } });
    fireEvent.keyDown(field, { key: "Enter" });

    expect(onSend).toHaveBeenCalledTimes(1);
    const sent = onSend.mock.calls[0]?.[0] as string;
    expect(sent).toContain(longName.slice(0, 40));
    const saved = JSON.parse(window.localStorage.getItem(RECENT_LANGUAGES_KEY) ?? "[]") as string[];
    expect(saved).toHaveLength(5);
    expect(saved[0]).toBe(longName.slice(0, 40));
    expect(saved[0]?.length).toBeLessThanOrEqual(40);
  });

  function bar(onSend = vi.fn()) {
    render(
      <SelectionBar artifact={ARTIFACT} source={SOURCE} selection={RANGE} unsaved={false} noTools={false} busy={false} onSend={onSend} />,
    );
    return onSend;
  }

  const later = () => act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)));

  /** Opens Translate to with Enter, as the keyboard does. */
  async function openTranslate() {
    const trigger = screen.getByRole("button", { name: "Translate to…" });
    trigger.focus();
    await act(async () => {
      fireEvent.keyDown(trigger, { key: "Enter" });
    });
    await later();
    return screen.getByLabelText("Another language");
  }

  it("puts the keyboard in the language field when no language was used before", async () => {
    bar();
    const field = await openTranslate();
    expect(document.activeElement).toBe(field);
  });

  it("reaches the language field with Tab, or Down from the last language, and goes back with Up", async () => {
    window.localStorage.setItem(RECENT_LANGUAGES_KEY, JSON.stringify(["French", "German"]));
    bar();
    const field = await openTranslate();
    const last = screen.getByRole("menuitem", { name: "German" });
    act(() => last.focus());
    fireEvent.keyDown(last, { key: "ArrowDown" });
    await later();
    expect(document.activeElement).toBe(field);
    fireEvent.keyDown(field, { key: "ArrowUp" });
    expect(document.activeElement).toBe(last);
    const first = screen.getByRole("menuitem", { name: "French" });
    act(() => first.focus());
    fireEvent.keyDown(first, { key: "Tab" });
    expect(document.activeElement).toBe(field);
    // From the field, Tab is the browser's own: on to Send.
    expect(fireEvent.keyDown(field, { key: "Tab" })).toBe(true);
  });

  it("does not send with the Enter that accepts an input method's word", async () => {
    const onSend = bar();
    fireEvent.click(screen.getByRole("button", { name: "Change this…" }));
    const change = screen.getByLabelText("What should change?");
    fireEvent.change(change, { target: { value: "短く" } });
    fireEvent.keyDown(change, { key: "Enter", isComposing: true });
    fireEvent.keyDown(change, { key: "Enter", keyCode: 229 });
    const language = await openTranslate();
    fireEvent.change(language, { target: { value: "日本語" } });
    fireEvent.keyDown(language, { key: "Enter", isComposing: true });
    fireEvent.keyDown(language, { key: "Enter", keyCode: 229 });
    expect(onSend).not.toHaveBeenCalled();
    fireEvent.keyDown(language, { key: "Enter" });
    expect(onSend).toHaveBeenCalledTimes(1);
  });
});
