import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { KeyboardEventHandler } from "react";
import type { RuntimeStatus } from "../lib/types";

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
const { ModelPicker } = await import("./ModelPicker");
const { Tip } = await import("./ui/Tip");
const { clearModelFitCache } = await import("./models/fitCache");
const { useApp } = await import("../store/app");
const { answerQuestion, ask, unloadModel, useQuestion } = await import("../store/modelChange");

/** Asks "Load it?" with the choice "Load anyway"; `then` runs with the answer. */
function askToLoad(then: (answer: string | null) => void = () => undefined) {
  act(() => {
    void ask({ text: "Load it?", cancel: "Cancel", choices: [{ label: "Load anyway", value: "load" }], busy: false }).then(then);
  });
}

/** Lets the closing menu and question hand the focus on. */
const settle = () => act(async () => void (await new Promise((resolve) => setTimeout(resolve, 10))));

beforeEach(() => vi.clearAllMocks());
afterEach(() => {
  act(() => {
    const question = useQuestion.getState().question;
    if (question) answerQuestion(question.id, null);
  });
  cleanup();
  vi.useRealTimers();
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

describe("the question: the focus after it (1.1.0 V5)", () => {
  const B = "/models/b.gguf";
  const busy = { chatTurns: 1, modelChecks: 0, otherApps: 0 };

  beforeEach(() => {
    clearModelFitCache();
    ipcMock.unloadModel.mockResolvedValue(true);
    useApp.setState({
      detail: null,
      refreshModelOptions: async () => undefined,
      runtime: { state: "ready", modelPath: B } as RuntimeStatus,
      modelOptions: [{ ref: `local:${B}`, label: "b.gguf", source: "local", contextLength: null }],
    });
  });
  afterEach(() => useApp.setState({ runtime: null }));

  // The picker's menu closes as its question is asked, and hands the focus back to its button a
  // moment later: after the question opens when the count is there at once, before it when the
  // count takes a while (as over the app's IPC).
  it.each([
    ["at once", () => Promise.resolve(busy)],
    ["after a while", () => new Promise((resolve) => setTimeout(() => resolve(busy), 20))],
  ])("goes back to the model button, cancelled or confirmed, when the count is there %s", async (_, count) => {
    ipcMock.modelBusy.mockImplementation(count);
    await act(async () => void render(
      <>
        <ModelPicker />
        <QuestionHost />
      </>,
    ));
    const button = () => screen.getByRole("button", { name: "Model for this chat" });
    for (const answer of ["cancel", "confirm"] as const) {
      await act(async () => void fireEvent.keyDown(button(), { key: "Enter" }));
      await act(async () => void fireEvent.click(screen.getByRole("menuitem", { name: /^Unload / })));
      const dialog = await screen.findByRole("alertdialog");
      await settle();
      const buttons = within(dialog).getAllByRole("button");
      await act(async () => void fireEvent.click(answer === "cancel" ? buttons[0]! : buttons.at(-1)!));
      await settle();
      expect(screen.queryByRole("alertdialog"), answer).toBeNull();
      expect(document.activeElement, answer).toBe(button());
    }
    expect(ipcMock.unloadModel).toHaveBeenCalledTimes(1);
  });

  it("goes back to what had it, and stays where the answer itself put it", async () => {
    const withNext = (opened: boolean) => (
      <>
        <button type="button">Opener</button>
        {opened && <input aria-label="Next" ref={(el) => el?.focus()} />}
        <QuestionHost />
      </>
    );
    const view = render(withNext(false));
    const opener = screen.getByRole("button", { name: "Opener" });
    for (const choice of ["Cancel", "Load anyway"]) {
      act(() => opener.focus());
      askToLoad();
      await act(async () => void fireEvent.click(screen.getByRole("button", { name: choice })));
      await settle();
      expect(document.activeElement, choice).toBe(opener);
    }
    // A second question straight after a first one goes back where the first would have.
    act(() => opener.focus());
    askToLoad(() => askToLoad());
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Load anyway" })));
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Cancel" })));
    await settle();
    expect(document.activeElement, "after two questions").toBe(opener);
    act(() => opener.focus());
    askToLoad(() => view.rerender(withNext(true)));
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Load anyway" })));
    await settle();
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Next" }));
  });
});

describe("the question: the hint of what gets the focus back (1.1.0 V5)", () => {
  // The Model menu's hint would open over the waiting line under it, on its Cancel.
  it("stays shut as the focus comes back, and shows on the next focus of the keyboard", async () => {
    await act(async () => {
      render(
        <>
          <Tip content="Remembers about 24,000 words">
            <button type="button">Model menu</button>
          </Tip>
          <QuestionHost />
        </>,
      );
    });
    const opener = screen.getByRole("button", { name: "Model menu" });
    fireEvent.pointerDown(opener);
    act(() => opener.focus());
    fireEvent.pointerUp(document);
    expect(screen.queryByRole("tooltip")).toBeNull();
    askToLoad();
    fireEvent.click(screen.getByRole("button", { name: "Load anyway" }));
    await settle();
    expect(document.activeElement).toBe(opener);
    expect(screen.queryByRole("tooltip")).toBeNull();
    act(() => opener.blur());
    act(() => opener.focus());
    expect(screen.getByRole("tooltip").textContent).toContain("Remembers about 24,000 words");
  });
});

describe("the question: a key still held as the focus goes back (1.1.0 V5)", () => {
  // A button is pressed by the key's default action: a prevented repeat presses nothing.
  const repeat = (target: Element, key = "Enter") => fireEvent.keyDown(target, { key, repeat: true });

  async function show(onKeyDown?: KeyboardEventHandler) {
    const view = render(
      <>
        <button type="button" onKeyDown={onKeyDown}>
          Opener
        </button>
        <QuestionHost />
      </>,
    );
    await act(async () => undefined);
    return { view, opener: screen.getByRole("button", { name: "Opener" }) };
  }

  /** Asks from the focused opener, answers with `choice` and lets the focus go back to it. */
  async function answeredFrom(opener: HTMLElement, choice = "Cancel") {
    act(() => opener.focus());
    askToLoad();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: choice })));
    await settle();
    expect(document.activeElement).toBe(opener);
  }

  it("does not press the opener until the key is let go, and lets a press of its own work", async () => {
    // The opener also has a handler of its own, as the header's Model menu has: Radix opens it on
    // Enter or Space unless the key was stopped first. So the guard must act before that handler
    // does, which a listener in the bubble phase does not.
    const acted = vi.fn();
    const { opener } = await show((e) => {
      if (!e.defaultPrevented) acted(e.key);
    });
    await answeredFrom(opener);
    expect(repeat(opener)).toBe(false);
    expect(repeat(opener, " ")).toBe(false);
    expect(acted).not.toHaveBeenCalled();
    expect(repeat(opener, "Tab")).toBe(true);
    // Another key let go, such as the Tab that reached the answer, is not the held one.
    fireEvent.keyUp(opener, { key: "Tab" });
    expect(repeat(opener), "after another key's release").toBe(false);
    fireEvent.keyUp(opener, { key: "Enter" });
    expect(repeat(opener), "after the release").toBe(true);
    // A key let go before the focus was back sends no keyup here: a new press works all the same.
    await answeredFrom(opener);
    expect(fireEvent.keyDown(opener, { key: "Enter" }), "a press of its own").toBe(true);
    expect(acted).toHaveBeenLastCalledWith("Enter");
    expect(repeat(opener), "after a press of its own").toBe(true);
  });

  it("stops when the window loses the focus, for no keyup comes then", async () => {
    const { opener } = await show();
    await answeredFrom(opener);
    expect(repeat(opener)).toBe(false);
    fireEvent.blur(window);
    expect(repeat(opener)).toBe(true);
  });

  it("is not left behind by a second question or by the host going", async () => {
    const { view, opener } = await show();
    await answeredFrom(opener);
    await answeredFrom(opener, "Load anyway");
    expect(repeat(opener)).toBe(false);
    view.unmount();
    expect(repeat(document.body)).toBe(true);
  });
});

describe("the question: an unload says unload (1.1.0 V5)", () => {
  it("keeps saying unload as what uses the model changes while the question is open", async () => {
    vi.useFakeTimers();
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
    await act(async () => void render(<QuestionHost />));
    await act(async () => {
      void unloadModel({ state: "ready", modelPath: "/models/b.gguf" } as RuntimeStatus);
    });
    expect(screen.getByRole("alertdialog").textContent).toContain("A reply is being written. Stop it and unload the model?");
    expect(screen.getByRole("button", { name: "Unload when it ends" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Stop and unload" })).toBeTruthy();
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 0, modelChecks: 0, otherApps: 1 });
    await act(async () => void (await vi.advanceTimersByTimeAsync(1500)));
    expect(screen.getByRole("alertdialog").textContent).toContain(
      "Another app is using the model. Stop its request and unload the model?",
    );
  });
});
