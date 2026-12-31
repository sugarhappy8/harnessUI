// [1.1.0 V7] Esc with the focus in the Workbench panel closes it, as its Close does (the focus goes
// back to what opened it), and takes the key, so the window's Esc does not stop the reply. An Esc that
// a control in the panel already took does neither, nor does one from a dialog or menu the panel
// opened (a portal: not in the panel on the page), nor one that ends an input method's word.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { createPortal } from "react-dom";

vi.mock("./workbench/SourcesTab", () => ({ SourcesTab: () => <p>sources</p> }));
vi.mock("./workbench/TaskTab", () => ({ TaskTab: () => <p>task</p> }));
vi.mock("./workbench/ContextTab", () => ({ ContextTab: () => <p>context</p> }));
// The Artifacts tab: a field that takes its own Esc, a control, and a dialog a control opens (a portal).
vi.mock("./workbench/ArtifactsTab", () => ({
  ArtifactsTab: () => (
    <>
      <input
        aria-label="Field"
        onKeyDown={(e) => {
          if (e.key === "Escape") e.preventDefault();
        }}
      />
      <button type="button">Panel control</button>
      {createPortal(<button type="button">Dialog control</button>, document.body)}
    </>
  ),
}));

const { Workbench } = await import("./Workbench");
const { useApp } = await import("../store/app");

/** The panel beside a button that opens it, as the chat's header has. */
function Page() {
  return (
    <>
      <button type="button" onClick={() => useApp.getState().openWorkbench("artifacts")}>
        Open it
      </button>
      <Workbench />
    </>
  );
}

/** The panel, opened from its button as a person opens it. */
function openPanel() {
  const opener = screen.getByRole("button", { name: "Open it" });
  opener.focus();
  fireEvent.click(opener);
  return opener;
}

const panel = () => screen.queryByRole("complementary", { name: "Workbench" });

beforeEach(() => {
  useApp.setState({ activeChatId: 1, workbench: { open: false, tab: "artifacts" } });
});
afterEach(cleanup);

it("closes on Esc with the focus in the panel, gives the focus back to what opened it, and takes the key", () => {
  render(<Page />);
  const opener = openPanel();
  const control = screen.getByRole("button", { name: "Panel control" });
  control.focus();
  // Cancelled: the window's Esc (which stops a reply) returns on a key that was taken.
  expect(fireEvent.keyDown(control, { key: "Escape" })).toBe(false);
  expect(panel()).toBeNull();
  expect(document.activeElement).toBe(opener);
});

// A click on the panel's text, which is no control, leaves the focus on the panel itself: Esc
// there closes it too, as it does with the focus on a control.
it("closes on Esc with the focus on the panel itself, as after a click on its text", () => {
  render(<Page />);
  const opener = openPanel();
  const aside = panel() as HTMLElement;
  aside.focus();
  expect(document.activeElement).toBe(aside);
  expect(fireEvent.keyDown(aside, { key: "Escape" })).toBe(false);
  expect(panel()).toBeNull();
  expect(document.activeElement).toBe(opener);
});

it("leaves the panel open when a control in it already took the Esc", () => {
  render(<Page />);
  openPanel();
  const field = screen.getByRole("textbox", { name: "Field" });
  field.focus();
  expect(fireEvent.keyDown(field, { key: "Escape" })).toBe(false);
  expect(panel()).not.toBeNull();
});

it("leaves the panel open for an Esc from a dialog that a control in it opened", () => {
  render(<Page />);
  openPanel();
  const dialogControl = screen.getByRole("button", { name: "Dialog control" });
  dialogControl.focus();
  // Not in the panel on the page, though React passes the key up through it: not taken here.
  expect(fireEvent.keyDown(dialogControl, { key: "Escape" })).toBe(true);
  expect(panel()).not.toBeNull();
});

it("leaves the panel open for an Esc that ends an input method's word", () => {
  render(<Page />);
  openPanel();
  const control = screen.getByRole("button", { name: "Panel control" });
  control.focus();
  expect(fireEvent.keyDown(control, { key: "Escape", isComposing: true })).toBe(true);
  expect(fireEvent.keyDown(control, { key: "Escape", keyCode: 229 })).toBe(true);
  expect(panel()).not.toBeNull();
});

it("leaves the panel open for an Esc with the focus outside it", () => {
  render(<Page />);
  const opener = openPanel();
  expect(fireEvent.keyDown(opener, { key: "Escape" })).toBe(true);
  expect(panel()).not.toBeNull();
});
