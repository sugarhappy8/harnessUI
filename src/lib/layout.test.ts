// Task WW4 (P-5): whether the chat list stays beside the Panel, from the window's width, and the
// classes of the two that the numbers follow.
import { describe, expect, it } from "vitest";
import sidebar from "../components/Sidebar.tsx?raw";
import workbench from "../components/Workbench.tsx?raw";
import { CHAT_LIST_WIDTH, listFitsBesidePanel, MIN_CHAT_COLUMN, panelWidth } from "./layout";

describe("the chat's column beside the chat list and the Panel", () => {
  it("has room for a 360 px column in a 1200 px window, and not in a 720 px one (about 130 px)", () => {
    expect(MIN_CHAT_COLUMN).toBe(360);
    expect(panelWidth(1200)).toBeCloseTo(552);
    expect(listFitsBesidePanel(1200)).toBe(true);
    expect(panelWidth(720)).toBeCloseTo(331.2);
    expect(720 - CHAT_LIST_WIDTH - panelWidth(720)).toBeLessThan(140);
    expect(listFitsBesidePanel(720)).toBe(false);
    // The Panel is never narrower than 20rem, nor wider than 44rem.
    expect(panelWidth(500)).toBe(320);
    expect(panelWidth(2400)).toBe(704);
    expect(listFitsBesidePanel(2400)).toBe(true);
  });

  it("follows the classes that size the chat list and the Panel", () => {
    expect(sidebar).toMatch(/<aside\s+className="flex w-64 shrink-0/);
    expect(CHAT_LIST_WIDTH).toBe(64 * 4);
    expect(workbench).toContain("w-[min(46vw,44rem)] min-w-80");
  });
});
