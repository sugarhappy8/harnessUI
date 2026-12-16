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
});
