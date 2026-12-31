import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

// The question asked before what is loaded changes (0.0.6 D3), as its host shows it.

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  modelLoadInfo: vi.fn(),
  modelBusy: vi.fn(),
  unloadModel: vi.fn(),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const { QuestionHost } = await import("./ModelSettings");
const { answerQuestion, ask, useQuestion } = await import("../store/modelChange");

/** Asks "Load it?" with the choice "Load anyway"; `then` runs with the answer. */
function askToLoad(then: (answer: string | null) => void = () => undefined) {
  act(() => {
    void ask({ text: "Load it?", cancel: "Cancel", choices: [{ label: "Load anyway", value: "load" }], busy: false }).then(then);
  });
}

beforeEach(() => vi.clearAllMocks());
afterEach(() => {
  act(() => {
    const question = useQuestion.getState().question;
    if (question) answerQuestion(question.id, null);
  });
  cleanup();
});

describe("the question: keys held from what asked it (1.1.0 V5)", () => {
  it("is not answered by a held Enter's or Space's repeats, only by a press of its own", async () => {
    await act(async () => void render(<QuestionHost />));
    askToLoad();
    const cancel = screen.getByRole("button", { name: "Cancel" });
    expect(document.activeElement).toBe(cancel);
    // A button is pressed by the key's default action: preventing it is what stops the answer.
    expect(fireEvent.keyDown(cancel, { key: "Enter", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(screen.getByRole("button", { name: "Load anyway" }), { key: " ", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(cancel, { key: "Enter" })).toBe(true);
    expect(fireEvent.keyDown(cancel, { key: "Tab", repeat: true })).toBe(true);
  });
});
