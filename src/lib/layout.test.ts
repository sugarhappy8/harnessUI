// Task WW4 (P-5): whether the chat list stays beside the Panel, from the window's width, and the
// classes of the two that the numbers follow.
import { afterEach, describe, expect, it } from "vitest";
import sidebar from "../components/Sidebar.tsx?raw";
import app from "../App.tsx?raw";
import workbench from "../components/Workbench.tsx?raw";
import {
  CHAT_LIST_WIDTH,
  LIST_FOLD_WIDTH,
  listFitsAlone,
  listFitsBesidePanel,
  listFitsWindow,
  MIN_CHAT_COLUMN,
  PANEL_COVERS_BELOW,
  pageWidth,
  panelCoversQuery,
  panelWidth,
  tooNarrowForList,
} from "./layout";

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

// [0.5.0 E1.1] The window's width, in the page's own pixels, shrinks as the page is zoomed: a 720
// px window at 150% is 480 px wide. Where the chat list leaves the chat's column under 360 px, the
// list folds (App.tsx), as it does beside the Panel.
describe("the chat list alone, in a window made narrow by a zoom (E1.1)", () => {
  it("fits from 616 px: the list and a 360 px column", () => {
    expect(CHAT_LIST_WIDTH + MIN_CHAT_COLUMN).toBe(616);
    expect(listFitsAlone(616)).toBe(true);
    expect(listFitsAlone(615)).toBe(false);
    // The smallest window at 100% (720 px), at 110% (655 px), 125% (576), 150% (480) and 200% (360).
    expect(listFitsAlone(720)).toBe(true);
    expect(listFitsAlone(720 / 1.1)).toBe(true);
    expect(listFitsAlone(720 / 1.25)).toBe(false);
    expect(listFitsAlone(720 / 1.5)).toBe(false);
    expect(listFitsAlone(720 / 2)).toBe(false);
    // A 1024 px window at 150% (683 px) still holds it, and a 1200 px one at 150% (800 px).
    expect(listFitsAlone(1024 / 1.5)).toBe(true);
    expect(listFitsAlone(1200 / 1.5)).toBe(true);
  });

  it("fits alone wherever it fits beside the Panel", () => {
    for (let width = 300; width <= 2600; width += 7) {
      if (listFitsBesidePanel(width)) expect(listFitsAlone(width), `${width}`).toBe(true);
    }
  });
});

describe("the Panel in a window too narrow for it and a 360 px column (E1.1)", () => {
  it("covers the chat from under 680 px, where its 20rem and the column no longer fit side by side", () => {
    expect(PANEL_COVERS_BELOW).toBe(680);
    expect(panelWidth(PANEL_COVERS_BELOW)).toBe(320);
    expect(PANEL_COVERS_BELOW - panelWidth(PANEL_COVERS_BELOW)).toBe(MIN_CHAT_COLUMN);
    // The Panel's classes follow `usePanelCovers`, not a media query of their own: its rem is 16 px
    // whatever the Text size, so it covered the chat from a width where the larger text needed it.
    expect(workbench).toContain("data-covers={covers || undefined}");
    expect(workbench).toContain("data-covers:absolute data-covers:inset-0 data-covers:w-auto data-covers:min-w-0");
    expect(workbench).not.toContain("max-[42.5rem]");
    // Beside the chat everywhere else: the size the classes above still say.
    expect(workbench).toContain("w-[min(46vw,44rem)] min-w-80");
  });

  // The chat under it is made inert by the same media query, read in the page (usePanelCovers), so
  // the two change together. Not by a class that hides it: under Reduce motion every element has a
  // 0.01 ms transition (styles.css), and a `visibility` that comes back through a transition is
  // still hidden when Close gives the focus back, which then falls to the page.
  it("makes the chat under it inert from the same width: the query says 42.5rem too", () => {
    expect(panelCoversQuery()).toBe("(width < 42.5rem)");
    expect(app).toContain("inert={chatCovered}");
    expect(app).not.toContain("max-[42.5rem]:invisible");
  });
});

// [0.5.0 E1.1, review] The main window is created hidden; a webview that has not been laid out may
// report no width (0) for its first frame. That is not a narrow window: the list would start folded
// and a resize never shows it again. A real width decides.
describe("whether the window is too narrow for the chat list (E1.1)", () => {
  it("is false for a window that reports no width yet, true under 616 px, false from it", () => {
    expect(tooNarrowForList(0)).toBe(false);
    expect(tooNarrowForList(1)).toBe(true);
    expect(tooNarrowForList(615)).toBe(true);
    expect(tooNarrowForList(616)).toBe(false);
    expect(tooNarrowForList(1200)).toBe(false);
  });
});

describe("chat list fold width (B1.2)", () => {
  it("B1: the list fits a window of 800 px or more, and a window not laid out yet (0 px)", () => {
    expect(LIST_FOLD_WIDTH).toBe(800);
    expect(listFitsWindow(0)).toBe(true);
    expect(listFitsWindow(720)).toBe(false);
    expect(listFitsWindow(799)).toBe(false);
    expect(listFitsWindow(800)).toBe(true);
    expect(listFitsWindow(1200)).toBe(true);
  });
});

// The list and the Panel are sized in rem, and Settings → General → Text size makes a rem larger.
describe("the room at a larger Text size", () => {
  const wide = window.innerWidth;
  afterEach(() => {
    document.documentElement.style.fontSize = "";
    window.innerWidth = wide;
  });

  it("measures a window at 150% as one zoomed to 150%", () => {
    window.innerWidth = 1200;
    expect(pageWidth()).toBe(1200);
    expect(listFitsBesidePanel(pageWidth())).toBe(true);
    document.documentElement.style.fontSize = "24px";
    // The list is 384 px and the Panel 552: they would leave the chat 264.
    expect(pageWidth()).toBe(800);
    expect(listFitsBesidePanel(pageWidth())).toBe(false);
  });

  it("has the Panel cover the chat from the width where its larger 20rem no longer fits", () => {
    document.documentElement.style.fontSize = "24px";
    // 1020 px: 680 at 100%.
    expect(panelCoversQuery()).toBe("(width < 63.75rem)");
  });
});
