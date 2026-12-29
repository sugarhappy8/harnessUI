// The chat's system prompt, in a dialog from the header's System prompt button.
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { SystemPromptDialog } from "./SystemPromptDialog";

afterEach(cleanup);

const classes = (el: Element) => el.className.split(/\s+/);

function open(over: { initial?: string; onSave?: (text: string | null) => void; onOpenChange?: (open: boolean) => void } = {}) {
  return render(
    <SystemPromptDialog
      open
      initial={over.initial ?? ""}
      onOpenChange={over.onOpenChange ?? (() => undefined)}
      onSave={over.onSave ?? (() => undefined)}
    />,
  );
}

describe("System prompt for this chat", () => {
  it("shows the chat's prompt and saves what was typed, or nothing for an empty box", () => {
    const onSave = vi.fn();
    open({ initial: "Answer in French.", onSave });
    const box = screen.getByRole("textbox", { name: "System prompt" }) as HTMLTextAreaElement;
    expect(box.value).toBe("Answer in French.");
    fireEvent.change(box, { target: { value: "Answer in German." } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(onSave).toHaveBeenLastCalledWith("Answer in German.");
    fireEvent.change(box, { target: { value: "  \n " } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(onSave).toHaveBeenLastCalledWith(null);
  });

  // The header mounts the dialog once, closed, and opens it by its prop: the box was filled only as
  // the dialog mounted, so it showed no prompt, or another chat's, and Save stored that.
  it("starts from the open chat's prompt each time it is opened", () => {
    const onSave = vi.fn();
    const dialog = (isOpen: boolean, initial: string) => (
      <SystemPromptDialog open={isOpen} initial={initial} onOpenChange={() => undefined} onSave={onSave} />
    );
    const { rerender } = render(dialog(false, ""));
    const box = () => screen.getByRole("textbox", { name: "System prompt" }) as HTMLTextAreaElement;
    rerender(dialog(true, "Answer in French."));
    expect(box().value).toBe("Answer in French.");
    fireEvent.change(box(), { target: { value: "Typed and left." } });
    rerender(dialog(false, "Answer in French."));
    rerender(dialog(true, "Another chat's."));
    expect(box().value).toBe("Another chat's.");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(onSave).toHaveBeenCalledWith("Another chat's.");
  });

  it("saves nothing and closes on Cancel", () => {
    const onSave = vi.fn();
    const onOpenChange = vi.fn();
    open({ onSave, onOpenChange });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onSave).not.toHaveBeenCalled();
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  // [0.5.0 E1.1] At 150% in the smallest window the page is 320 px high; the box, 12 lines of text
  // and its two rows, was 434 px: its title and Close above the window, Cancel and Save below it,
  // out of reach of the mouse. The box is as tall as the window leaves it (1rem above and below), a
  // column whose title and buttons keep their height, and the text box takes what is left of it.
  it("is never taller than the window: the title and the buttons stay, the text box gives way", () => {
    open();
    const dialog = screen.getByRole("dialog");
    expect(classes(dialog)).toEqual(expect.arrayContaining(["flex", "flex-col", "max-h-[calc(100vh-2rem)]"]));
    const title = screen.getByText("System prompt for this chat");
    expect(classes(title.parentElement!)).toContain("shrink-0");
    expect(classes(screen.getByText(/Instructions the model sees/))).toContain("shrink-0");
    const buttons = screen.getByRole("button", { name: "Save" }).parentElement!;
    expect(classes(buttons)).toContain("shrink-0");
    const box = screen.getByRole("textbox", { name: "System prompt" });
    // It shrinks (a flex item's default) and has a floor of its own, so it never closes up.
    expect(classes(box)).toContain("min-h-20");
    expect(classes(box)).not.toContain("shrink-0");
    expect(classes(box)).not.toContain("flex-none");
  });
});
