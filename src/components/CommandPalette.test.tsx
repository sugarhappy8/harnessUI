import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, createEvent, fireEvent, render, screen } from "@testing-library/react";

const themeMock = vi.hoisted(() => ({
  loadTheme: vi.fn(() => "dark" as const),
  applyTheme: vi.fn(),
}));
vi.mock("../lib/theme", () => themeMock);

const openChat = vi.fn(async () => undefined);
const pickModel = vi.fn(async () => undefined);
const newChat = vi.fn(async () => undefined);

const { useApp } = await import("../store/app");
const { useConnect } = await import("../store/connect");
const { useStudio } = await import("../store/studio");
const { CommandPalette } = await import("./CommandPalette");

beforeEach(() => {
  openChat.mockClear();
  pickModel.mockClear();
  newChat.mockClear();
  themeMock.applyTheme.mockClear();
  useApp.setState({
    chats: [
      { id: 10, title: "Plan weekend trip", updatedAt: "2026-12-20T10:00:00Z", snippet: "Trains and hotels" },
      { id: 11, title: "Debug Rust borrow checker", updatedAt: "2026-12-21T10:00:00Z" },
    ] as never,
    activeChatId: 10,
    detail: {
      chat: { id: 10, modelRef: "local:/models/qwen3-8b.gguf" },
      messages: [],
    } as never,
    modelOptions: [
      {
        ref: "local:/models/qwen3-8b.gguf",
        label: "qwen3-8b.gguf",
        friendlyName: "Qwen3 8B",
        source: "local",
        quant: "Q4_K_M",
        sizeBytes: 5_000_000_000,
      },
      {
        ref: "local:/models/gemma-3-12b.gguf",
        label: "gemma-3-12b.gguf",
        friendlyName: "Gemma 3 12B",
        source: "local",
        quant: "Q4_K_M",
        sizeBytes: 7_200_000_000,
      },
    ] as never,
    openChat,
    pickModel,
    newChat,
  });
  useConnect.setState({ status: null });
  useStudio.setState({ view: "chat", remixView: false });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("CommandPalette (Mod+P)", () => {
  it("filters models, chats, settings, and actions and runs the active match with Enter", () => {
    const onOpenChange = vi.fn();
    render(<CommandPalette open onOpenChange={onOpenChange} />);

    const input = screen.getByRole("combobox");
    fireEvent.change(input, { target: { value: "Gemma 3" } });
    expect(screen.getByText("Gemma 3 12B")).toBeTruthy();

    fireEvent.keyDown(input, { key: "Enter" });
    expect(pickModel).toHaveBeenCalledWith("local:/models/gemma-3-12b.gguf");
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("navigates with ArrowDown and switches theme live", () => {
    const onOpenChange = vi.fn();
    render(<CommandPalette open onOpenChange={onOpenChange} />);

    const input = screen.getByRole("combobox");
    fireEvent.change(input, { target: { value: "light mode" } });
    expect(screen.getByText("Switch to light mode")).toBeTruthy();

    fireEvent.keyDown(input, { key: "Enter" });
    expect(themeMock.applyTheme).toHaveBeenCalledWith("light");
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("opens a recent chat and jumps to a Settings section", () => {
    const onOpenChange = vi.fn();
    const events: CustomEvent<unknown>[] = [];
    const listener = (e: Event) => events.push(e as CustomEvent<unknown>);
    window.addEventListener("app:open-settings", listener);

    const { rerender } = render(<CommandPalette open onOpenChange={onOpenChange} />);
    const input = screen.getByRole("combobox");
    fireEvent.change(input, { target: { value: "borrow checker" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(openChat).toHaveBeenCalledWith(11);

    rerender(<CommandPalette open={false} onOpenChange={onOpenChange} />);
    rerender(<CommandPalette open onOpenChange={onOpenChange} />);
    const input2 = screen.getByRole("combobox");
    expect((input2 as HTMLInputElement).value).toBe("");
    fireEvent.change(input2, { target: { value: "My computers" } });
    fireEvent.keyDown(input2, { key: "ArrowDown" });
    fireEvent.keyDown(input2, { key: "ArrowUp" });
    fireEvent.keyDown(input2, { key: "Enter" });
    expect(events.some((e) => e.detail === "myComputers")).toBe(true);

    window.removeEventListener("app:open-settings", listener);
  });

  it("clears non-empty search on Escape before closing", () => {
    const onOpenChange = vi.fn();
    render(<CommandPalette open onOpenChange={onOpenChange} />);
    const input = screen.getByRole("combobox");
    fireEvent.change(input, { target: { value: "zzzz-no-match" } });
    expect(screen.getByText("Nothing matches that search.")).toBeTruthy();

    fireEvent.keyDown(input, { key: "Escape" });
    expect((input as HTMLInputElement).value).toBe("");
    expect(onOpenChange).not.toHaveBeenCalled();
  });
});

describe("the palette's selected row", () => {
  const ids = () => screen.getAllByRole("option").map((o) => o.id);

  it("is named by the search box as the arrow keys move it, and by nothing when no row matches", () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    const input = screen.getByRole("combobox");
    expect(input.getAttribute("aria-activedescendant")).toBe(ids()[0]);
    fireEvent.keyDown(input, { key: "ArrowDown" });
    const active = document.getElementById(input.getAttribute("aria-activedescendant")!)!;
    expect(active.id).toBe(ids()[1]);
    expect(active.getAttribute("aria-selected")).toBe("true");
    expect(new Set(ids()).size).toBe(ids().length);
    fireEvent.change(input, { target: { value: "zzzz-no-match" } });
    expect(input.hasAttribute("aria-activedescendant")).toBe(false);
  });

  it("follows a pointer that moves, never a still one the rows moved under", () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    const input = screen.getByRole("combobox");
    const row = screen.getAllByRole("option")[3]!;
    /** A `mousemove` as a browser sends it (jsdom knows no `movementY`). */
    const move = (movementY: number) => {
      const e = createEvent.mouseMove(row);
      Object.defineProperties(e, { movementX: { value: 0 }, movementY: { value: movementY } });
      fireEvent(row, e);
    };
    fireEvent.mouseOver(row);
    move(0);
    expect(input.getAttribute("aria-activedescendant")).toBe(ids()[0]);
    move(3);
    expect(input.getAttribute("aria-activedescendant")).toBe(ids()[3]);
  });

  it("is not run by Enter that accepts an input method's word", () => {
    const onOpenChange = vi.fn();
    render(<CommandPalette open onOpenChange={onOpenChange} />);
    const input = screen.getByRole("combobox");
    fireEvent.keyDown(input, { key: "Enter", isComposing: true });
    fireEvent.keyDown(input, { key: "Enter", keyCode: 229 });
    expect(newChat).not.toHaveBeenCalled();
    expect(onOpenChange).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: "Enter" });
    expect(newChat).toHaveBeenCalledTimes(1);
  });
});
