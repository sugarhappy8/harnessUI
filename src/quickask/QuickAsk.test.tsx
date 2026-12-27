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

  it("reopening while an answer is written keeps it, its Stop button and the question", async () => {
    let channel: { onmessage: (ev: unknown) => void } | null = null;
    let finish!: (v: { chatId: number }) => void;
    mockInvoke.mockImplementation((cmd: string, args?: { onEvent?: { onmessage: (ev: unknown) => void } }) => {
      if (cmd !== "quickask_ask") return Promise.resolve(undefined);
      channel = args?.onEvent ?? null;
      return new Promise<{ chatId: number }>((res) => {
        finish = res;
      });
    });

    render(<QuickAsk />);
    await waitFor(() => expect(listeners.has("quickask-opened")).toBe(true));
    const box = screen.getByPlaceholderText(QUICK_ASK.placeholder);
    fireEvent.change(box, { target: { value: "First question" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(channel).not.toBeNull());
    act(() => channel?.onmessage({ type: "content", text: "Half an " }));

    box.blur();
    emitOpened({ includeCopied: false, modelReady: true, modelName: "Model B" });
    expect(screen.getByRole("button", { name: QUICK_ASK.stop })).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(box));

    act(() => {
      channel?.onmessage({ type: "content", text: "answer" });
      finish({ chatId: 5 });
    });
    await waitFor(() => expect(screen.getByText(QUICK_ASK.continueInChat)).toBeTruthy());
    expect(screen.getByTestId("markdown").textContent).toBe("Half an answer");

    // With nothing running, the box opens empty.
    emitOpened({ includeCopied: false, modelReady: true, modelName: "Model B" });
    expect(screen.queryByTestId("markdown")).toBeNull();
    expect((box as HTMLTextAreaElement).value).toBe("");
  });

  it("asks for what the first open said, which was sent before it listened, and takes the focus", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "quickask_opened_state") {
        return Promise.resolve({ includeCopied: true, modelReady: true, modelName: "Model A" });
      }
      if (cmd === "quickask_peek") return Promise.resolve({ chars: 5, preview: "hello" });
      return Promise.resolve(undefined);
    });
    render(<QuickAsk />);
    await waitFor(() => expect(document.activeElement).toBe(screen.getByPlaceholderText(QUICK_ASK.placeholder)));
    expect(await screen.findByText("Model A")).toBeTruthy();
    expect(await screen.findByText(/hello/)).toBeTruthy();
    cleanup();

    mockInvoke.mockImplementation((cmd: string) =>
      Promise.resolve(
        cmd === "quickask_opened_state" ? { includeCopied: false, modelReady: false, modelName: null } : undefined,
      ),
    );
    render(<QuickAsk />);
    expect(await screen.findByText(QUICK_ASK.noModel)).toBeTruthy();
  });

  it("an opening heard while it asks wins over the older state", async () => {
    let state!: (v: unknown) => void;
    mockInvoke.mockImplementation((cmd: string) =>
      cmd === "quickask_opened_state" ? new Promise((res) => (state = res)) : Promise.resolve(undefined),
    );
    render(<QuickAsk />);
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("quickask_opened_state"));
    emitOpened({ includeCopied: false, modelReady: true, modelName: "Newer" });
    await act(async () => state({ includeCopied: false, modelReady: false, modelName: "Older" }));
    expect(screen.getByText("Newer")).toBeTruthy();
  });

  it("leaves Enter and Escape to an input method that is composing", async () => {
    mockInvoke.mockResolvedValue(undefined);
    render(<QuickAsk />);
    const box = screen.getByPlaceholderText(QUICK_ASK.placeholder);
    fireEvent.change(box, { target: { value: "にほ" } });
    fireEvent.keyDown(box, { key: "Enter", isComposing: true });
    fireEvent.keyDown(box, { key: "Enter", keyCode: 229 });
    fireEvent.keyDown(box, { key: "Escape", isComposing: true });
    expect(mockInvoke).not.toHaveBeenCalledWith("quickask_ask", expect.anything());
    expect(mockInvoke).not.toHaveBeenCalledWith("quickask_hide", expect.anything());

    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("quickask_ask", expect.anything()));
  });

  it("says what to do next when asking fails", async () => {
    mockInvoke.mockImplementation((cmd: string) =>
      cmd === "quickask_ask"
        ? Promise.reject({ code: "busy", message: "A reply is already being generated.", nextStep: "Wait for it to finish or press Stop." })
        : Promise.resolve(undefined),
    );
    render(<QuickAsk />);
    const box = screen.getByPlaceholderText(QUICK_ASK.placeholder);
    fireEvent.change(box, { target: { value: "Hi" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect((await screen.findByRole("alert")).textContent).toBe(
      "A reply is already being generated. Wait for it to finish or press Stop.",
    );
  });

  it("says when only the start of the copied text is used", () => {
    expect(QUICK_ASK.copiedChip(20_000)).toBe(`Using copied text (${(20_000).toLocaleString()} chars).`);
    expect(QUICK_ASK.copiedChip(60_000)).toBe(
      `Using the first ${(20_000).toLocaleString()} of ${(60_000).toLocaleString()} copied characters.`,
    );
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

    // The first turn ends, and the box is opened anew; its last events come only later.
    await act(async () => resolveFirst({ chatId: 111 }));
    emitOpened({ includeCopied: false, modelReady: true, modelName: "Model B" });

    // Start second question.
    const box2 = screen.getByPlaceholderText(QUICK_ASK.placeholder);
    fireEvent.change(box2, { target: { value: "Second question" } });
    fireEvent.keyDown(box2, { key: "Enter" });
    await waitFor(() => expect(secondChannel).not.toBeNull());

    // Stale first stream sends chunk and error.
    act(() => {
      firstChannel?.onmessage({ type: "content", text: "STALE CHUNK" });
      firstChannel?.onmessage({ type: "finished", status: "error", message: "STALE ERROR" });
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
