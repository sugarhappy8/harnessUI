// WW2 R2-19: the panel's Close took itself away with the panel, and the keyboard's place fell
// to the page. Close gives the focus back to what opened the panel: its Panel button, or an
// artifact's or a pin's own button; when that is gone, the message box takes it.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("./workbench/SourcesTab", () => ({ SourcesTab: () => <p>sources</p> }));
vi.mock("./workbench/ArtifactsTab", () => ({ ArtifactsTab: () => <p>artifacts</p> }));
vi.mock("./workbench/TaskTab", () => ({ TaskTab: () => <p>task</p> }));
vi.mock("./workbench/ContextTab", () => ({ ContextTab: () => <p>context</p> }));

const { Workbench } = await import("./Workbench");
const { useApp } = await import("../store/app");

/** The panel beside a button that opens it, as the chat's header has. */
function Page(props: { opener: boolean }) {
  return (
    <>
      {props.opener && (
        <button type="button" onClick={() => useApp.getState().openWorkbench("artifacts")}>
          Open it
        </button>
      )}
      <Workbench />
    </>
  );
}

beforeEach(() => {
  useApp.setState({ activeChatId: 1, workbench: { open: false, tab: "artifacts" } });
});
afterEach(cleanup);

it("goes back to the button that opened the panel when Close closes it", () => {
  render(<Page opener />);
  const opener = screen.getByRole("button", { name: "Open it" });
  opener.focus();
  fireEvent.click(opener);
  // The keyboard moves into the panel: another tab.
  const tab = screen.getByRole("tab", { name: "Task" });
  tab.focus();
  fireEvent.click(tab);
  const close = screen.getByRole("button", { name: "Close the panel" });
  close.focus();
  fireEvent.click(close);
  expect(screen.queryByRole("complementary", { name: "Workbench" })).toBeNull();
  expect(document.activeElement).toBe(opener);
});

it("goes to the message box when what opened the panel is gone, or nothing had the focus", () => {
  const asked = vi.fn();
  window.addEventListener("app:focus-input", asked);
  try {
    const { rerender } = render(<Page opener />);
    const opener = screen.getByRole("button", { name: "Open it" });
    opener.focus();
    fireEvent.click(opener);
    rerender(<Page opener={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Close the panel" }));
    expect(asked).toHaveBeenCalledTimes(1);

    // Opened from elsewhere (a citation asks for its tab) while the page had the focus.
    (document.activeElement as HTMLElement | null)?.blur();
    act(() => useApp.getState().openWorkbench("sources"));
    fireEvent.click(screen.getByRole("button", { name: "Close the panel" }));
    expect(asked).toHaveBeenCalledTimes(2);
  } finally {
    window.removeEventListener("app:focus-input", asked);
  }
});

// [0.5.0 E1.1] Under 680 px the Panel covers the chat, and the chat is hidden (`invisible`: out of
// the tab order, and not read) while it does. What opened the panel is in the chat, so it can take
// the focus back only once the panel is off the page and the chat is drawn again: Close takes the
// panel away first. jsdom draws nothing, so a button that is disabled while the panel is on the
// page stands for the hidden chat's: the browser refuses `focus()` on both.
it("takes the panel off the page before it gives the focus back to what is hidden under it", () => {
  function Covered() {
    const open = useApp((s) => s.workbench.open);
    return (
      <>
        <button type="button" disabled={open} onClick={() => useApp.getState().openWorkbench("artifacts")}>
          Open it
        </button>
        <Workbench />
      </>
    );
  }
  render(<Covered />);
  const opener = screen.getByRole("button", { name: "Open it" });
  opener.focus();
  fireEvent.click(opener);
  // The chat is hidden under the panel: what had the focus loses it.
  (document.activeElement as HTMLElement | null)?.blur();
  expect((screen.getByRole("button", { name: "Open it" }) as HTMLButtonElement).disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Close the panel" }));
  expect(screen.queryByRole("complementary", { name: "Workbench" })).toBeNull();
  expect(document.activeElement).toBe(opener);
});
