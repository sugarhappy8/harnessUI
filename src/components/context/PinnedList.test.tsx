import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { Pin, PinList, PinScope, PinTarget } from "./types";

const apiMock = vi.hoisted(() => ({
  listPins: vi.fn<(target: PinTarget) => Promise<PinList>>(),
  addPin: vi.fn<(target: PinTarget, text: string, scope: PinScope) => Promise<PinList>>(),
  editPin: vi.fn<(target: PinTarget, id: number, text: string) => Promise<PinList>>(),
  removePin: vi.fn<(target: PinTarget, id: number) => Promise<PinList>>(),
  movePin: vi.fn<(target: PinTarget, id: number, up: boolean) => Promise<PinList>>(),
  setPinScope: vi.fn<(chatId: number, id: number, scope: PinScope) => Promise<PinList>>(),
  onPinsChanged: vi.fn<(handler: (chatId: number | null) => void) => Promise<() => void>>(),
  inspectContext: vi.fn(() => new Promise(() => undefined)),
  onTaskChanged: vi.fn(async () => () => undefined),
  onToolServersChanged: vi.fn(async () => () => undefined),
}));
vi.mock("./api", () => apiMock);

const { PinnedList, charCount } = await import("./PinnedList");
const { ContextTab } = await import("../workbench/ContextTab");

function list(pins: Pin[]): PinList {
  return { pins, max: 20, maxChars: 1000 };
}

const EVERY: Pin = { id: 1, text: "Answer in German.", scope: "everyChat" };
const PROJ: Pin = { id: 4, text: "Use TypeScript strict mode.", scope: "project" };
const OWN: Pin = { id: 2, text: "Use metric units.", scope: "chat" };
const OWN2: Pin = { id: 3, text: "Keep it short.\nNo tables.", scope: "chat" };

let changed: ((chatId: number | null) => void) | null = null;

async function show(pins: Pin[], chatId = 7, projectName?: string | null) {
  apiMock.listPins.mockResolvedValue(list(pins));
  await act(async () => {
    render(<PinnedList chatId={chatId} projectName={projectName} />);
  });
}

function items() {
  return screen.queryAllByRole("listitem").map((li) => li.querySelector("[data-pin-text]")?.textContent);
}

function item(n: number) {
  return within(screen.getAllByRole("listitem")[n]!);
}

async function click(el: HTMLElement) {
  await act(async () => {
    fireEvent.click(el);
  });
}

describe("PinnedList", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    changed = null;
    apiMock.onPinsChanged.mockImplementation(async (handler) => {
      changed = handler;
      return () => undefined;
    });
  });
  afterEach(() => cleanup());

  it("lists the pins for every chat first, with a counter and the plain-text warning", async () => {
    await show([EVERY, OWN, OWN2]);
    expect(apiMock.listPins).toHaveBeenCalledWith({ chatId: 7 });
    expect(items()).toEqual(["Answer in German.", "Use metric units.", "Keep it short.\nNo tables."]);
    expect(screen.getByText("3 of 20")).toBeTruthy();
    expect(screen.getByText(/do not put passwords or keys in\s+a pin/)).toBeTruthy();
    const scope = within(item(0).getByRole("group", { name: "Applies to" }));
    expect(scope.getByRole("button", { name: "Every chat" }).getAttribute("aria-pressed")).toBe("true");
    expect(scope.getByRole("button", { name: "This chat" }).getAttribute("aria-pressed")).toBe("false");
    // Nothing that the end-to-end checks read as a notice or an error.
    expect(document.querySelector("[role=status], [role=alert]")).toBeNull();
  });

  it("says when nothing is pinned", async () => {
    await show([]);
    expect(screen.getByText("Nothing is pinned yet.")).toBeTruthy();
    expect(screen.getByText("0 of 20")).toBeTruthy();
  });

  it("pins typed text for this chat or for every chat", async () => {
    await show([]);
    const box = screen.getByLabelText("New pinned instruction");
    const pinIt = screen.getByRole("button", { name: "Pin it" });
    expect((pinIt as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(box, { target: { value: "  " } });
    expect((pinIt as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(box, { target: { value: "Use metric units." } });
    apiMock.addPin.mockResolvedValueOnce(list([OWN]));
    await click(pinIt);
    expect(apiMock.addPin).toHaveBeenCalledWith({ chatId: 7 }, "Use metric units.", "chat");
    expect(items()).toEqual(["Use metric units."]);
    expect((box as HTMLTextAreaElement).value).toBe("");

    fireEvent.click(within(screen.getByRole("group", { name: "Pin for" })).getByRole("button", { name: "Every chat" }));
    fireEvent.change(box, { target: { value: "Answer in German." } });
    apiMock.addPin.mockResolvedValueOnce(list([EVERY, OWN]));
    await click(screen.getByRole("button", { name: "Pin it" }));
    expect(apiMock.addPin).toHaveBeenLastCalledWith({ chatId: 7 }, "Answer in German.", "everyChat");
    expect(screen.getByText("2 of 20")).toBeTruthy();
  });

  // [1.1.0 V7] Escape with text in the new-pin box keeps the text and takes the key, so the panel
  // (which closes on an Escape nothing took) stays open. An empty box leaves Escape to the panel.
  it("keeps the typed text on Escape, and takes the key so the panel stays open", async () => {
    await show([]);
    const box = screen.getByLabelText("New pinned instruction");
    fireEvent.change(box, { target: { value: "Answer in French." } });
    // An input method's Escape is the method's: not taken here.
    expect(fireEvent.keyDown(box, { key: "Escape", isComposing: true })).toBe(true);
    expect(fireEvent.keyDown(box, { key: "Escape" })).toBe(false);
    expect((box as HTMLTextAreaElement).value).toBe("Answer in French.");
  });

  it("leaves Escape to the panel while the new-pin box is empty", async () => {
    await show([]);
    expect(fireEvent.keyDown(screen.getByLabelText("New pinned instruction"), { key: "Escape" })).toBe(true);
  });

  it("shows three scopes and the project heading when in a project", async () => {
    await show([EVERY, PROJ, OWN], 7, "Atlas");
    expect(screen.getByText('From the project "Atlas"')).toBeTruthy();
    const scope = within(item(1).getByRole("group", { name: "Applies to" }));
    expect(scope.getByRole("button", { name: "This project" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(within(screen.getByRole("group", { name: "Pin for" })).getByRole("button", { name: "This project" }));
    fireEvent.change(screen.getByLabelText("New pinned instruction"), { target: { value: "Keep tests green." } });
    apiMock.addPin.mockResolvedValueOnce(list([EVERY, PROJ, OWN]));
    await click(screen.getByRole("button", { name: "Pin it" }));
    expect(apiMock.addPin).toHaveBeenCalledWith({ chatId: 7 }, "Keep tests green.", "project");
  });

  it("shows the character count while typing and refuses more than the limit", async () => {
    await show([]);
    const box = screen.getByLabelText("New pinned instruction");
    fireEvent.change(box, { target: { value: "🙂".repeat(1000) } });
    expect(screen.getByText("1,000 of 1,000 characters")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Pin it" }) as HTMLButtonElement).disabled).toBe(false);
    fireEvent.change(box, { target: { value: "x".repeat(1001) } });
    expect(screen.getByText(/1,001 of 1,000 characters: too long/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Pin it" }) as HTMLButtonElement).disabled).toBe(true);
    expect(charCount("a🙂ä")).toBe(3);
  });

  it("shows the app's refusal and keeps what was typed", async () => {
    await show([]);
    fireEvent.change(screen.getByLabelText("New pinned instruction"), { target: { value: "One more." } });
    apiMock.addPin.mockRejectedValueOnce({
      code: "pinned_refused",
      message: "This chat already has 20 pinned instructions, counting those for every chat. Remove one first.",
      nextStep: "",
      details: "",
    });
    await click(screen.getByRole("button", { name: "Pin it" }));
    expect(screen.getByText(/already has 20 pinned instructions/)).toBeTruthy();
    expect((screen.getByLabelText("New pinned instruction") as HTMLTextAreaElement).value).toBe("One more.");
  });

  it("stops offering to add at the limit", async () => {
    const twenty: Pin[] = Array.from({ length: 20 }, (_, i) => ({ id: i + 1, text: `pin ${i}`, scope: "chat" }));
    await show(twenty);
    expect(screen.getByText("20 of 20")).toBeTruthy();
    expect((screen.getByLabelText("New pinned instruction") as HTMLTextAreaElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Pin it" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("edits a pin in place, keeps or discards the change", async () => {
    await show([EVERY, OWN]);
    await click(item(1).getByRole("button", { name: "Edit pin" }));
    const editor = item(1).getByLabelText("Pinned instruction") as HTMLTextAreaElement;
    expect(editor.value).toBe("Use metric units.");
    fireEvent.change(editor, { target: { value: "Use SI units." } });
    expect(item(1).getByText("13 of 1,000 characters")).toBeTruthy();
    await click(item(1).getByRole("button", { name: "Discard changes" }));
    expect(apiMock.editPin).not.toHaveBeenCalled();
    expect(items()).toEqual(["Answer in German.", "Use metric units."]);

    await click(item(1).getByRole("button", { name: "Edit pin" }));
    fireEvent.change(item(1).getByLabelText("Pinned instruction"), { target: { value: "Use SI units." } });
    apiMock.editPin.mockResolvedValueOnce(list([EVERY, { ...OWN, text: "Use SI units." }]));
    await click(item(1).getByRole("button", { name: "Keep changes" }));
    expect(apiMock.editPin).toHaveBeenCalledWith({ chatId: 7 }, 2, "Use SI units.");
    expect(items()).toEqual(["Answer in German.", "Use SI units."]);
  });

  it("discards an edit with Escape and keeps one with Ctrl+Enter", async () => {
    await show([OWN]);
    await click(item(0).getByRole("button", { name: "Edit pin" }));
    fireEvent.keyDown(item(0).getByLabelText("Pinned instruction"), { key: "Escape" });
    expect(screen.queryByLabelText("Pinned instruction")).toBeNull();
    await click(item(0).getByRole("button", { name: "Edit pin" }));
    const editor = item(0).getByLabelText("Pinned instruction");
    fireEvent.change(editor, { target: { value: "Metric only." } });
    apiMock.editPin.mockResolvedValueOnce(list([{ ...OWN, text: "Metric only." }]));
    await act(async () => {
      fireEvent.keyDown(editor, { key: "Enter", ctrlKey: true });
    });
    expect(apiMock.editPin).toHaveBeenCalledWith({ chatId: 7 }, 2, "Metric only.");
  });

  // [1.1.0 V7] The buttons beside the field take Escape as the field does: the panel would close and
  // the edit would go with it. An input method's Escape is the method's.
  it("discards an edit with Escape on its buttons too, and with no Escape of an input method", async () => {
    await show([OWN]);
    for (const name of ["Discard changes", "Keep changes"]) {
      await click(item(0).getByRole("button", { name: "Edit pin" }));
      const editor = item(0).getByLabelText("Pinned instruction");
      fireEvent.change(editor, { target: { value: "Metric only." } });
      fireEvent.keyDown(editor, { key: "Escape", isComposing: true });
      fireEvent.keyDown(editor, { key: "Escape", keyCode: 229 });
      expect((editor as HTMLTextAreaElement).value).toBe("Metric only.");
      expect(fireEvent.keyDown(item(0).getByRole("button", { name }), { key: "Escape" }), name).toBe(false);
      expect(screen.queryByLabelText("Pinned instruction"), name).toBeNull();
    }
    expect(apiMock.editPin).not.toHaveBeenCalled();
    expect(items()).toEqual(["Use metric units."]);
  });

  it("moves a pin only within its own kind", async () => {
    await show([EVERY, OWN, OWN2]);
    const up = (n: number) => item(n).getByRole("button", { name: "Move up" }) as HTMLButtonElement;
    const down = (n: number) => item(n).getByRole("button", { name: "Move down" }) as HTMLButtonElement;
    // The one pin for every chat cannot move; the chat's own two can swap.
    expect([up(0).disabled, down(0).disabled]).toEqual([true, true]);
    expect([up(1).disabled, down(1).disabled]).toEqual([true, false]);
    expect([up(2).disabled, down(2).disabled]).toEqual([false, true]);
    apiMock.movePin.mockResolvedValueOnce(list([EVERY, OWN2, OWN]));
    await click(up(2));
    expect(apiMock.movePin).toHaveBeenCalledWith({ chatId: 7 }, 3, true);
    expect(items()).toEqual(["Answer in German.", "Keep it short.\nNo tables.", "Use metric units."]);
    apiMock.movePin.mockResolvedValueOnce(list([EVERY, OWN, OWN2]));
    await click(down(1));
    expect(apiMock.movePin).toHaveBeenLastCalledWith({ chatId: 7 }, 3, false);
  });

  it("switches a pin between this chat and every chat, and unpins", async () => {
    await show([EVERY, OWN]);
    apiMock.setPinScope.mockResolvedValueOnce(list([EVERY, { ...OWN, scope: "everyChat" }]));
    await click(item(1).getByRole("button", { name: "Every chat" }));
    expect(apiMock.setPinScope).toHaveBeenCalledWith(7, 2, "everyChat");
    // Pressing the side that is already on does nothing.
    await click(item(0).getByRole("button", { name: "Every chat" }));
    expect(apiMock.setPinScope).toHaveBeenCalledTimes(1);
    apiMock.removePin.mockResolvedValueOnce(list([{ ...OWN, scope: "everyChat" }]));
    await click(item(0).getByRole("button", { name: "Unpin" }));
    expect(apiMock.removePin).toHaveBeenCalledWith({ chatId: 7 }, 1);
    expect(items()).toEqual(["Use metric units."]);
  });

  it("reads the list again when pins change for this chat or for every chat", async () => {
    await show([OWN]);
    expect(changed).not.toBeNull();
    apiMock.listPins.mockResolvedValue(list([EVERY, OWN]));
    await act(async () => changed!(8));
    expect(apiMock.listPins).toHaveBeenCalledTimes(1);
    await act(async () => changed!(null));
    expect(apiMock.listPins).toHaveBeenCalledTimes(2);
    expect(items()).toEqual(["Answer in German.", "Use metric units."]);
    await act(async () => changed!(7));
    expect(apiMock.listPins).toHaveBeenCalledTimes(3);
  });

  it("shows a pin's text as text, never as markup", async () => {
    await show([{ id: 9, text: "<img src=x onerror=alert(1)> **bold**", scope: "chat" }]);
    expect(items()).toEqual(["<img src=x onerror=alert(1)> **bold**"]);
    expect(document.querySelector("li img")).toBeNull();
  });

  it("is what the Context tab shows", async () => {
    apiMock.listPins.mockResolvedValue(list([EVERY]));
    await act(async () => {
      render(<ContextTab chatId={4} />);
    });
    expect(apiMock.listPins).toHaveBeenCalledWith({ chatId: 4 });
    expect(screen.getByRole("heading", { name: "Pinned instructions" })).toBeTruthy();
    expect(items()).toEqual(["Answer in German."]);
  });
});
