import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { QuickAsk } from "./QuickAsk";
import { QUICK_ASK } from "../lib/words";

type EventCb = (e: { payload: unknown }) => void;

const listeners = new Map<string, EventCb>();
const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
  Channel: class MockChannel<T> {
    onmessage: (ev: T) => void = () => undefined;
  },
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, cb: EventCb) => {
    listeners.set(event, cb);
    return () => {
      listeners.delete(event);
    };
  }),
}));

vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText: vi.fn(() => Promise.resolve()),
}));

vi.mock("../components/Markdown", () => ({
  Markdown: ({ text }: { text: string }) => <div data-testid="markdown">{text}</div>,
}));

function emitOpened(payload: { includeCopied: boolean; modelReady: boolean; modelName: string | null }) {
  const cb = listeners.get("quickask-opened");
  if (!cb) throw new Error("quickask-opened listener missing");
  act(() => {
    cb({ payload });
  });
}

describe("QuickAsk", () => {
  beforeEach(() => {
    listeners.clear();
    mockInvoke.mockReset();
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: vi.fn(() => Promise.resolve()) },
      configurable: true,
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("ignores stale stream chunks/errors/completion after quickask-opened resets session", async () => {
    let firstChannel: { onmessage: (ev: unknown) => void } | null = null;
    let resolveFirst!: (v: { chatId: number }) => void;
    let secondChannel: { onmessage: (ev: unknown) => void } | null = null;
    let resolveSecond!: (v: { chatId: number }) => void;

    mockInvoke.mockImplementation((cmd: string, args?: { onEvent?: { onmessage: (ev: unknown) => void } }) => {
      if (cmd === "quickask_ask") {
        if (!firstChannel) {
          firstChannel = args?.onEvent ?? null;
          return new Promise<{ chatId: number }>((res) => {
            resolveFirst = res;
          });
        }
        secondChannel = args?.onEvent ?? null;
        return new Promise<{ chatId: number }>((res) => {
          resolveSecond = res;
        });
      }
      return Promise.resolve(undefined);
    });

    render(<QuickAsk />);
    await waitFor(() => expect(listeners.has("quickask-opened")).toBe(true));

    const box = screen.getByPlaceholderText(QUICK_ASK.placeholder);
    fireEvent.change(box, { target: { value: "First question" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(firstChannel).not.toBeNull());

    // Reopen mid-stream (cancels first generation token).
    emitOpened({ includeCopied: false, modelReady: true, modelName: "Model B" });

    // Start second question.
    const box2 = screen.getByPlaceholderText(QUICK_ASK.placeholder);
    fireEvent.change(box2, { target: { value: "Second question" } });
    fireEvent.keyDown(box2, { key: "Enter" });
    await waitFor(() => expect(secondChannel).not.toBeNull());

    // Stale first stream sends chunk, error, and resolves.
    act(() => {
      firstChannel?.onmessage({ type: "content", text: "STALE CHUNK" });
      firstChannel?.onmessage({ type: "finished", status: "error", message: "STALE ERROR" });
      resolveFirst({ chatId: 111 });
    });

    // Active second stream sends its chunk and resolves.
    act(() => {
      secondChannel?.onmessage({ type: "content", text: "Fresh answer" });
      resolveSecond({ chatId: 222 });
    });

    await waitFor(() => {
      expect(screen.getByTestId("markdown").textContent).toBe("Fresh answer");
    });
    expect(screen.queryByText("STALE ERROR")).toBeNull();
    expect(screen.queryByText(/STALE CHUNK/)).toBeNull();

    // Mod+Enter triggers continueInChat with chatId 222 (not 111).
    await waitFor(() => expect(screen.getByText(QUICK_ASK.continueInChat)).toBeTruthy());
    fireEvent.keyDown(box2, { key: "Enter", metaKey: true });
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("quickask_continue", { chatId: 222 });
    });
  });

  it("does not hide on blur while streaming, supports Shift+Enter newline, copies answer, and hides on Escape", async () => {
    let ch: { onmessage: (ev: unknown) => void } | null = null;
    let resolveAsk!: (v: { chatId: number }) => void;

    mockInvoke.mockImplementation((cmd: string, args?: { onEvent?: { onmessage: (ev: unknown) => void } }) => {
      if (cmd === "quickask_ask") {
        ch = args?.onEvent ?? null;
        return new Promise<{ chatId: number }>((res) => {
          resolveAsk = res;
        });
      }
      return Promise.resolve(undefined);
    });

    render(<QuickAsk />);
    const box = screen.getByPlaceholderText(QUICK_ASK.placeholder);

    // Shift+Enter should NOT submit.
    fireEvent.change(box, { target: { value: "Line 1" } });
    fireEvent.keyDown(box, { key: "Enter", shiftKey: true });
    expect(mockInvoke).not.toHaveBeenCalledWith("quickask_ask", expect.anything());

    // Enter submits.
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(ch).not.toBeNull());

    // Blur while running must NOT auto-hide.
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    expect(mockInvoke).not.toHaveBeenCalledWith("quickask_hide", expect.anything());

    // Complete stream and copy answer.
    act(() => {
      ch?.onmessage({ type: "content", text: "Helpful reply" });
      resolveAsk({ chatId: 7 });
    });
    await waitFor(() => expect(screen.getByRole("button", { name: QUICK_ASK.copy })).toBeTruthy());

    fireEvent.click(screen.getByRole("button", { name: QUICK_ASK.copy }));
    await waitFor(() => {
      expect(navigator.clipboard.writeText).toHaveBeenCalledWith("Helpful reply");
    });

    // Escape hides.
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("quickask_hide", { openMain: false });
    });

    // Blur when idle hides.
    mockInvoke.mockClear();
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("quickask_hide", { openMain: false });
    });
  });

  it("ignores stale clipboard peek responses when toggled quickly", async () => {
    let resolveFirst!: (v: { chars: number; preview: string }) => void;
    let resolveSecond!: (v: { chars: number; preview: string }) => void;
    let count = 0;

    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "quickask_peek") {
        count += 1;
        return new Promise((res) => {
          if (count === 1) resolveFirst = res;
          else resolveSecond = res;
        });
      }
      return Promise.resolve(undefined);
    });

    render(<QuickAsk />);
    const sw = screen.getByRole("switch", { name: QUICK_ASK.includeCopied });
    fireEvent.click(sw);
    fireEvent.click(sw);
    fireEvent.click(sw);

    act(() => {
      resolveSecond({ chars: 12, preview: "fresh clip" });
    });
    await waitFor(() => expect(screen.getByText(/fresh clip/)).toBeTruthy());

    act(() => {
      resolveFirst({ chars: 99, preview: "stale clip" });
    });
    expect(screen.getByText(/fresh clip/)).toBeTruthy();
    expect(screen.queryByText(/stale clip/)).toBeNull();
  });

  it("stops generation on Escape while running instead of hiding the window", async () => {
    let resolveAsk!: (v: { chatId: number }) => void;
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "quickask_ask") {
        return new Promise<{ chatId: number }>((res) => {
          resolveAsk = res;
        });
      }
      return Promise.resolve(undefined);
    });

    render(<QuickAsk />);
    const box = screen.getByPlaceholderText(QUICK_ASK.placeholder);
    fireEvent.change(box, { target: { value: "Explain Rust lifetimes" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("quickask_ask", expect.anything()));

    mockInvoke.mockClear();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("quickask_stop"));
    expect(mockInvoke).not.toHaveBeenCalledWith("quickask_hide", expect.anything());

    act(() => {
      resolveAsk({ chatId: 42 });
    });
    await waitFor(() => expect(screen.getByText(QUICK_ASK.continueInChat)).toBeTruthy());

    mockInvoke.mockClear();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("quickask_hide", { openMain: false }));
  });
});
