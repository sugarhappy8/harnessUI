// Models -> Compare ends Talk (0.4.1 T5, design section 2); the dialog on another tab does not.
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

  it("ends Talk when opened again on Compare, the tab it was left on", () => {
    const { rerender } = render(<ModelsDialog open onOpenChange={() => undefined} />);
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-models", { detail: "compare" }));
    });
    rerender(<ModelsDialog open={false} onOpenChange={() => undefined} />);
    end.mockClear();
    rerender(<ModelsDialog open onOpenChange={() => undefined} />);
    expect(end).toHaveBeenCalledTimes(1);
  });
});
