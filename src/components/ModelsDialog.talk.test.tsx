// Models -> Compare ends Talk (0.4.1 T5, design section 2); the dialog on another tab does not, and
// with no tab asked it opens on Installed, not on the tab it was left on (final review M-2).
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("./models/Installed", () => ({ Installed: () => <p>installed</p> }));
vi.mock("./models/Browse", () => ({ Browse: () => <p>browse</p> }));
vi.mock("./models/Downloads", () => ({ Downloads: () => <p>downloads</p> }));
vi.mock("./models/Compare", () => ({ Compare: () => <p>compare</p>, CompareTabLabel: () => <>Compare</> }));

const { ModelsDialog } = await import("./ModelsDialog");
const { useTalk } = await import("../store/talk");
const INITIAL = useTalk.getState();
let end: Mock<() => void>;

beforeEach(() => {
  end = vi.fn<() => void>();
  useTalk.setState({ phase: "listening", end });
});

afterEach(() => {
  cleanup();
  useTalk.setState(INITIAL, true);
});

describe("ModelsDialog and Talk", () => {
  it("does not end Talk when it opens on another tab", () => {
    render(<ModelsDialog open onOpenChange={() => undefined} />);
    expect(end).not.toHaveBeenCalled();
  });

  it("ends Talk when Compare's tab is chosen", () => {
    render(<ModelsDialog open onOpenChange={() => undefined} />);
    const tab = screen.getByRole("tab", { name: "Compare" });
    act(() => {
      fireEvent.mouseDown(tab, { button: 0, ctrlKey: false });
      fireEvent.click(tab);
    });
    expect(end).toHaveBeenCalled();
  });

  it("ends Talk when asked to open on Compare", () => {
    render(<ModelsDialog open onOpenChange={() => undefined} />);
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-models", { detail: "compare" }));
    });
    expect(end).toHaveBeenCalled();
  });

  it("final review M-2: left on Compare, then opened with no tab asked (the model picker's Find and manage models): on Installed, and Talk goes on", () => {
    useTalk.setState({ phase: "off" });
    const { rerender } = render(<ModelsDialog open onOpenChange={() => undefined} />);
    const compare = screen.getByRole("tab", { name: "Compare" });
    act(() => {
      fireEvent.mouseDown(compare, { button: 0, ctrlKey: false });
      fireEvent.click(compare);
    });
    expect(compare.getAttribute("aria-selected")).toBe("true");
    rerender(<ModelsDialog open={false} onOpenChange={() => undefined} />);
    // Later: Talk is on and needs a chat model; the picker's item opens the dialog, naming no tab.
    useTalk.setState({ phase: "needs" });
    end.mockClear();
    act(() => {
      window.dispatchEvent(new Event("app:open-models"));
    });
    rerender(<ModelsDialog open onOpenChange={() => undefined} />);
    expect(screen.getByRole("tab", { name: "Installed" }).getAttribute("aria-selected")).toBe("true");
    expect(end).not.toHaveBeenCalled();
  });

  it("closed, then asked to open on Compare: opens on it and ends Talk", () => {
    const { rerender } = render(<ModelsDialog open={false} onOpenChange={() => undefined} />);
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-models", { detail: "compare" }));
    });
    expect(end).not.toHaveBeenCalled();
    rerender(<ModelsDialog open onOpenChange={() => undefined} />);
    expect(screen.getByRole("tab", { name: "Compare" }).getAttribute("aria-selected")).toBe("true");
    expect(end).toHaveBeenCalledTimes(1);
  });

  it("asked for a tab while open, then closed and opened with none asked: on Installed", () => {
    const { rerender } = render(<ModelsDialog open onOpenChange={() => undefined} />);
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-models", { detail: "downloads" }));
    });
    expect(screen.getByRole("tab", { name: "Downloads" }).getAttribute("aria-selected")).toBe("true");
    rerender(<ModelsDialog open={false} onOpenChange={() => undefined} />);
    rerender(<ModelsDialog open onOpenChange={() => undefined} />);
    expect(screen.getByRole("tab", { name: "Installed" }).getAttribute("aria-selected")).toBe("true");
  });
});
