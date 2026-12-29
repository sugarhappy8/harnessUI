// 0.2.1: a workbench tab that fails to draw shows a notice inside the side panel. The panel's
// tab list and Close stay usable, and choosing another tab (or another chat) draws it again.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";

const broken = vi.hoisted(() => ({ sources: false }));
vi.mock("./workbench/SourcesTab", () => ({
  SourcesTab: (props: { chatId: number }) => {
    if (broken.sources) throw new TypeError("Cannot read properties of undefined (reading 'url')");
    return <p>sources of {props.chatId}</p>;
  },
}));
vi.mock("./workbench/ArtifactsTab", () => ({ ArtifactsTab: () => <p>artifacts</p> }));
vi.mock("./workbench/TaskTab", () => ({ TaskTab: () => <p>task</p> }));
vi.mock("./workbench/ContextTab", () => ({ ContextTab: () => <p>context</p> }));

const { Workbench } = await import("./Workbench");
const { useApp } = await import("../store/app");

let quiet: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  broken.sources = true;
  useApp.setState({ activeChatId: 1, workbench: { open: true, tab: "sources" } });
  quiet = vi.spyOn(console, "error").mockImplementation(() => {});
});
afterEach(() => {
  cleanup();
  quiet.mockRestore();
});

it("a tab that throws shows a notice in the panel; its tab list and Close stay, and another tab draws", () => {
  render(<Workbench />);
  const aside = screen.getByRole("complementary", { name: "Workbench" });
  expect(within(aside).getByRole("alert", { name: "The side panel couldn't be shown." })).toBeTruthy();
  expect(within(aside).getByRole("tablist", { name: "Workbench tabs" })).toBeTruthy();

  fireEvent.click(within(aside).getByRole("tab", { name: "Artifacts" }));
  expect(within(aside).queryByRole("alert")).toBeNull();
  expect(within(aside).getByText("artifacts")).toBeTruthy();

  // Back on the broken tab, then closed with the panel's own Close.
  fireEvent.click(within(aside).getByRole("tab", { name: "Sources" }));
  expect(within(aside).getByRole("alert")).toBeTruthy();
  fireEvent.click(within(aside).getByRole("button", { name: "Close the panel" }));
  expect(screen.queryByRole("complementary", { name: "Workbench" })).toBeNull();
});

it("another chat draws the tab again, and opening the panel elsewhere is not swallowed", () => {
  render(<Workbench />);
  expect(screen.getByRole("alert")).toBeTruthy();
  broken.sources = false;
  act(() => useApp.setState({ activeChatId: 2 }));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByText("sources of 2")).toBeTruthy();

  broken.sources = true;
  act(() => useApp.setState({ activeChatId: 3 }));
  expect(screen.getByRole("alert")).toBeTruthy();
  // A citation card asking for another tab (openWorkbench) shows it.
  act(() => useApp.getState().openWorkbench("context"));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByText("context")).toBeTruthy();
});

// [0.3.0 C4] The panel in Studio's look: on the surface, like Studio's side panel, with its tabs
// as Studio's segmented control. The roles and names are as they were.
it("draws the panel on the surface and its tabs as a segmented control, with Close beside it", () => {
  broken.sources = false;
  render(<Workbench />);
  const aside = screen.getByRole("complementary", { name: "Workbench" });
  const classes = (e: Element) => (e as HTMLElement).className.split(" ");
  for (const c of ["border-l", "border-border", "bg-surface"]) expect(classes(aside), c).toContain(c);
  expect(classes(aside)).not.toContain("bg-bg-subtle");
  const list = within(aside).getByRole("tablist", { name: "Workbench tabs" });
  for (const c of ["flex", "gap-0.5", "rounded-lg", "niche", "p-0.5", "text-fg-muted"]) expect(classes(list), c).toContain(c);
  // The list holds the four tabs and the light under the chosen one; Close comes after it.
  const tabs = within(list).getAllByRole("tab");
  expect([...list.children].filter((e) => !e.matches(".moving-light[aria-hidden]"))).toEqual(tabs);
  expect(tabs.map((t) => t.textContent)).toEqual(["Artifacts", "Task", "Sources", "Context"]);
  const close = within(aside).getByRole("button", { name: "Close the panel" });
  expect(list.contains(close)).toBe(false);
  expect(within(aside).getAllByRole("button").at(-1)).toBe(close);
  expect(within(aside).getAllByRole("tab").concat(close)).toEqual([...aside.querySelectorAll("button")].slice(0, 5));
  // The light stands under the tab shown (`MovingLight`), found by `aria-selected`; every tab
  // takes the one focus ring.
  expect(list.querySelector(".moving-light")!.classList.contains("lit-slab")).toBe(true);
  expect(tabs.map((t) => t.getAttribute("aria-selected"))).toEqual(["false", "false", "true", "false"]);
  for (const t of tabs) {
    for (const c of ["rounded-md", "aria-selected:font-medium", "focus-visible:ring-2"]) {
      expect(classes(t), c).toContain(c);
    }
  }
});

// [0.3.0 P1 item 11] At 720 px with the panel open nothing scrolls the page sideways: where the
// tabs do not fit (a wider font, larger text), they scroll inside their own row, and Close stays.
it("lets the tabs scroll inside their own row, never the page, with Close always in sight", () => {
  broken.sources = false;
  render(<Workbench />);
  const aside = screen.getByRole("complementary", { name: "Workbench" });
  const list = within(aside).getByRole("tablist", { name: "Workbench tabs" });
  const classes = (e: Element) => (e as HTMLElement).className.split(" ");
  for (const c of ["min-w-0", "overflow-x-auto"]) expect(classes(list), c).toContain(c);
  // The ring of a focused tab (2 px) fits in the list's own padding, so the scrolling row
  // never cuts it.
  expect(classes(list)).toContain("p-0.5");
  for (const t of within(list).getAllByRole("tab")) expect(classes(t), "shrink-0").toContain("shrink-0");
  expect(classes(within(aside).getByRole("button", { name: "Close the panel" }))).toContain("shrink-0");
});
