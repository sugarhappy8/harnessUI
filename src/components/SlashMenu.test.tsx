// The lists above the message box, "/" and "@": the box keeps the focus whatever part of a list is
// pressed (losing it closes them), and the row the arrow keys reach is brought into sight.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, createEvent, fireEvent, render, screen } from "@testing-library/react";
import type { MentionHit } from "../lib/types";
import { MentionPicker } from "./MentionPicker";
import { SlashMenu } from "./SlashMenu";
import { composerActions } from "./composerActions";

const onHover = vi.fn();
const rows = composerActions({ skills: [], skillsOn: false });
const hits: MentionHit[] = ["a.ts", "b.ts", "c.ts"].map((name) => ({ label: name, path: `/w/${name}`, kind: "file" }) as MentionHit);
const lists = {
  "/": (active: number) => <SlashMenu id="l" rows={rows} active={active} onChoose={() => undefined} onHover={onHover} />,
  "@": (active: number) => (
    <MentionPicker id="l" hits={hits} active={active} indexing={false} onChoose={() => undefined} onHover={onHover} />
  ),
};

const shown: (string | null)[] = [];
beforeEach(() => {
  vi.clearAllMocks();
  shown.length = 0;
  // jsdom does no layout and has no scrollIntoView: what is brought into sight is recorded.
  Element.prototype.scrollIntoView = function (this: Element) {
    shown.push(this.textContent);
  };
});
afterEach(() => {
  cleanup();
  delete (Element.prototype as Partial<Element>).scrollIntoView;
});

describe.each(["/", "@"] as const)("the %s list", (kind) => {
  it("leaves the focus in the message box when its scrollbar is pressed", () => {
    render(lists[kind](0));
    // A press on the scrollbar is one on the list itself.
    expect(fireEvent.mouseDown(screen.getByRole("listbox"))).toBe(false);
    expect(fireEvent.mouseDown(screen.getAllByRole("option")[1]!)).toBe(false);
  });

  it("brings the row the arrow keys reach into sight", () => {
    const { rerender } = render(lists[kind](0));
    rerender(lists[kind](2));
    expect(shown.at(-1)).toBe(screen.getAllByRole("option")[2]!.textContent);
  });

  it("takes the row under a pointer that moved, not one that scrolled under it", () => {
    render(lists[kind](0));
    const row = screen.getAllByRole("option")[1]!;
    fireEvent.mouseOver(row);
    fireEvent.mouseMove(row);
    expect(onHover).not.toHaveBeenCalled();
    const e = createEvent.mouseMove(row);
    Object.defineProperty(e, "movementY", { value: 3 });
    fireEvent(row, e);
    expect(onHover).toHaveBeenCalledWith(1);
  });
});
