import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEffect, useRef } from "react";
import { act, cleanup, createEvent, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ChatSummary, MessageDto, SavedPrompt } from "../lib/types";
import { CHAT_WORDS, COMMAND_PALETTE, EXPORT_WORDS, SAVED_PROMPT_WORDS, SCHEDULES } from "../lib/words";

const themeMock = vi.hoisted(() => ({
  loadTheme: vi.fn(() => "dark" as const),
  applyTheme: vi.fn(),
}));
vi.mock("../lib/theme", () => themeMock);

const ipcMock = vi.hoisted(() => ({
  listChats: vi.fn<(...args: unknown[]) => Promise<ChatSummary[]>>(async () => []),
  listSavedPrompts: vi.fn<() => Promise<SavedPrompt[]>>(async () => []),
}));
vi.mock("../lib/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/ipc")>()),
  ...ipcMock,
}));
const startPersona = vi.hoisted(() => vi.fn(async () => 1));
vi.mock("../store/startPersona", () => ({ startPersona }));

const openChat = vi.fn(async () => undefined);
const pickModel = vi.fn(async () => undefined);
const newChat = vi.fn(async () => undefined);
const forkChat = vi.fn(async () => undefined);
const setChatArchived = vi.fn(async () => undefined);

const { useApp } = await import("../store/app");
const { useConnect } = await import("../store/connect");
const { useStudio } = await import("../store/studio");
const { CommandPalette } = await import("./CommandPalette");

beforeEach(() => {
  openChat.mockClear();
  pickModel.mockClear();
  newChat.mockClear();
  forkChat.mockClear();
  setChatArchived.mockClear();
  startPersona.mockClear();
  ipcMock.listChats.mockReset().mockResolvedValue([]);
  ipcMock.listSavedPrompts.mockReset().mockResolvedValue([]);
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
    forkChat,
    setChatArchived,
    generation: null,
    runningTurn: null,
    carrying: null,
    error: null,
  });
  useConnect.setState({ status: null });
  useStudio.setState({ view: "chat", remixView: false });
});

afterEach(() => {
  // A test that pressed Enter lets go of it.
  fireEvent.keyUp(window, { key: "Enter" });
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

  it("clears non-empty search on Escape before closing", async () => {
    const onOpenChange = vi.fn();
    render(<CommandPalette open onOpenChange={onOpenChange} />);
    const input = screen.getByRole("combobox");
    fireEvent.change(input, { target: { value: "zzzz-no-match" } });
    expect(await screen.findByText("Nothing matches that search.")).toBeTruthy();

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

function chatRow(id: number, title: string, snippet: string | null = null): ChatSummary {
  return { id, title, updatedAt: 0, snippet } as ChatSummary;
}
const search = () => screen.getByRole("combobox");
const type = (value: string) => fireEvent.change(search(), { target: { value } });
const pass = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
/** The rows of one group, by its heading; none when the group is not there. */
const rowsOf = (heading: string) => {
  const title = screen.queryByText(heading, { selector: "p" });
  return title ? within(title.parentElement!).getAllByRole("option") : [];
};
const selected = () => screen.getByRole("option", { selected: true });

describe("the palette's search in every chat (1.1.0 V4)", () => {
  /** Each search the app was asked for, to be answered when the test says so. */
  let asked: { query: unknown; found: (chats: ChatSummary[]) => Promise<void>; fails: () => Promise<void> }[] = [];
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    asked = [];
    ipcMock.listChats.mockImplementation(
      (query) =>
        new Promise((resolve, reject) => {
          asked.push({
            query,
            found: (chats) => act(async () => resolve(chats)),
            fails: () => act(async () => reject({ code: "storage", message: "No.", nextStep: "", details: "" })),
          });
        }),
    );
  });
  afterEach(() => void vi.useRealTimers());

  it("asks for 20 chats of any project, 200 ms after the last key, from two characters on", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("l");
    await pass(500);
    type(" l ");
    await pass(500);
    expect(ipcMock.listChats).not.toHaveBeenCalled();
    type("li");
    await pass(150);
    type("lis ");
    await pass(199);
    expect(ipcMock.listChats).not.toHaveBeenCalled();
    await pass(1);
    // No project, and nothing said of the archived chats: the app leaves those out.
    expect(ipcMock.listChats.mock.calls).toEqual([["lis", 20]]);
    // The same words with another space are the same search.
    type("lis");
    await pass(500);
    expect(ipcMock.listChats).toHaveBeenCalledTimes(1);
  });

  it("shows what the app found in place of the recent chats, with the words around it", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("trip");
    await pass(200);
    expect(rowsOf(COMMAND_PALETTE.groups.chats).map((r) => r.textContent)).toEqual([
      expect.stringContaining("Plan weekend trip"),
    ]);
    // Neither the title nor the snippet holds the word as it was typed: the app found it all the same.
    await asked[0]!.found([chatRow(77, "Summer", "…the boat leaves at nine…")]);
    expect(screen.queryByText("Plan weekend trip")).toBeNull();
    expect(rowsOf(COMMAND_PALETTE.groups.chats)).toEqual([]);
    const [row] = rowsOf(COMMAND_PALETTE.foundChats);
    expect(row!.textContent).toBe("Summer…the boat leaves at nine…");
    fireEvent.click(row!);
    expect(openChat).toHaveBeenCalledWith(77);
  });

  it("drops the late answer to an older search", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("lis");
    await pass(200);
    type("lisb");
    await pass(200);
    expect(asked.map((a) => a.query)).toEqual(["lis", "lisb"]);
    await asked[1]!.found([chatRow(5, "Lisbon")]);
    await asked[0]!.found([chatRow(6, "A list")]);
    expect(screen.getByText("Lisbon")).toBeTruthy();
    expect(screen.queryByText("A list")).toBeNull();
    // An older answer that comes before the newer one is not shown for a moment either.
    type("lisbo");
    await pass(200);
    type("lisbon");
    await asked[2]!.found([chatRow(7, "Lisbon in March")]);
    expect(screen.queryByText("Lisbon in March")).toBeNull();
  });

  it("drops an answer that comes after the palette closed, also once it is open again", async () => {
    const { rerender } = render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("lis");
    await pass(200);
    rerender(<CommandPalette open={false} onOpenChange={vi.fn()} />);
    rerender(<CommandPalette open onOpenChange={vi.fn()} />);
    await asked[0]!.found([chatRow(5, "Lisbon")]);
    expect(screen.queryByText("Lisbon")).toBeNull();
    type("lis");
    expect(screen.queryByText("Lisbon")).toBeNull();
    await pass(200);
    await asked[1]!.found([chatRow(5, "Lisbon")]);
    expect(screen.getByText("Lisbon")).toBeTruthy();
    // Closed with an answer shown, the next opening does not start with it.
    rerender(<CommandPalette open={false} onOpenChange={vi.fn()} />);
    rerender(<CommandPalette open onOpenChange={vi.fn()} />);
    type("lis");
    expect(screen.queryByText("Lisbon")).toBeNull();
    // Closed before the wait is over, nothing is asked.
    rerender(<CommandPalette open={false} onOpenChange={vi.fn()} />);
    await pass(500);
    expect(asked).toHaveLength(2);
  });

  it("keeps the title matches when the search fails, and says so in one line", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("trip");
    await pass(200);
    expect(screen.queryByText(COMMAND_PALETTE.searchFailed)).toBeNull();
    await asked[0]!.fails();
    expect(rowsOf(COMMAND_PALETTE.groups.chats)).toHaveLength(1);
    expect(screen.getByText("Plan weekend trip")).toBeTruthy();
    expect(screen.getByText(COMMAND_PALETTE.searchFailed).getAttribute("role")).toBe("status");
    // The next search starts afresh.
    type("tri");
    expect(screen.queryByText(COMMAND_PALETTE.searchFailed)).toBeNull();
  });

  it("does not say that nothing matches while it still looks", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("zzzz");
    expect(screen.queryByText(COMMAND_PALETTE.empty)).toBeNull();
    expect(screen.getByText(COMMAND_PALETTE.searching)).toBeTruthy();
    await pass(200);
    expect(screen.queryByText(COMMAND_PALETTE.empty)).toBeNull();
    await asked[0]!.found([]);
    expect(screen.getByText(COMMAND_PALETTE.empty)).toBeTruthy();
    expect(screen.queryByText(COMMAND_PALETTE.searching)).toBeNull();
    // One character is not looked for in the chats: the answer is there at once.
    type("ž");
    expect(screen.getByText(COMMAND_PALETTE.empty)).toBeTruthy();
  });

  it("keeps the row that was selected when the answer comes, so Enter opens what was lit", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("trip");
    expect(selected().dataset.paletteItem).toBe("chat:10");
    await pass(200);
    await asked[0]!.found([chatRow(50, "Newer trip"), chatRow(51, "Other"), chatRow(10, "Plan weekend trip")]);
    expect(rowsOf(COMMAND_PALETTE.foundChats).map((r) => r.dataset.paletteItem)).toEqual(["chat:50", "chat:51", "chat:10"]);
    expect(selected().dataset.paletteItem).toBe("chat:10");
    expect(search().getAttribute("aria-activedescendant")).toBe(selected().id);
    fireEvent.keyDown(search(), { key: "Enter" });
    expect(openChat).toHaveBeenCalledWith(10);
  });

  it("keeps a recent chat its title finds above an answer that was cut before it", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("trip");
    expect(selected().dataset.paletteItem).toBe("chat:10");
    await pass(200);
    // The recent chats start with the pinned ones, the answer has the 20 newest: 10 is an old one.
    const newest = Array.from({ length: 20 }, (_, i) => chatRow(100 + i, `Trip ${i}`));
    await asked[0]!.found(newest);
    const found = () => rowsOf(COMMAND_PALETTE.foundChats).map((r) => r.dataset.paletteItem);
    expect(found()).toEqual(["chat:10", ...newest.map((c) => `chat:${c.id}`)]);
    expect(selected().dataset.paletteItem).toBe("chat:10");
    // One the answer has is there once, in its place there.
    type("trips");
    type("trip");
    await pass(200);
    await asked[1]!.found([...newest.slice(1), chatRow(10, "Plan weekend trip")]);
    expect(found()).toEqual([...newest.slice(1).map((c) => `chat:${c.id}`), "chat:10"]);
    fireEvent.keyDown(search(), { key: "Enter" });
    expect(openChat).toHaveBeenCalledWith(10);
  });

  it("finds a recent chat by its title only, as the app will: no row that the answer takes away", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    // Neither the words of the row's kind nor those of an older search's snippet.
    for (const words of ["chat trip", "conversation", "hotels"]) {
      type(words);
      expect(rowsOf(COMMAND_PALETTE.groups.chats)).toEqual([]);
    }
    type("TRIP plan");
    expect(rowsOf(COMMAND_PALETTE.groups.chats).map((r) => r.dataset.paletteItem)).toEqual(["chat:10"]);
  });

  it("starts on the first row each time it opens, also when the chats changed meanwhile", () => {
    const { rerender } = render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("trip");
    expect(selected().dataset.paletteItem).toBe("chat:10");
    rerender(<CommandPalette open={false} onOpenChange={vi.fn()} />);
    act(() => {
      useApp.setState({ chats: [chatRow(12, "Another trip")] });
      rerender(<CommandPalette open onOpenChange={vi.fn()} />);
    });
    expect(screen.getByText("Another trip")).toBeTruthy();
    expect(selected().dataset.paletteItem).toBe("action:new-chat");
  });

  it("keeps a row the arrow keys chose, and takes the one in its place when it is gone", async () => {
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    type("settings");
    const before = screen.getAllByRole("option");
    fireEvent.keyDown(search(), { key: "ArrowDown" });
    fireEvent.keyDown(search(), { key: "ArrowDown" });
    const chosen = before[2]!.dataset.paletteItem;
    await pass(200);
    await asked[0]!.found([chatRow(60, "Dotfiles", "…my settings…")]);
    expect(selected().dataset.paletteItem).toBe(chosen);
    // A chat that only its title found is not among the answer: the selection stays where it was.
    type("trip");
    expect(selected().dataset.paletteItem).toBe("chat:10");
    await pass(200);
    await asked[1]!.found([chatRow(61, "Ferry"), chatRow(62, "Train")]);
    expect(selected().dataset.paletteItem).toBe("chat:61");
  });
});

/** In the app a dialog that closed stays on the page while its exit animation runs (styles.css,
 *  130 ms). jsdom runs none: from here on the palette has the names of the two animations, which
 *  Radix reads, and it stays until `faded`. */
function withExitAnimation() {
  const real = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((el, pseudo) => {
    const style = real(el, pseudo);
    if (!(el instanceof HTMLElement) || !el.matches("[data-command-palette]")) return style;
    return new Proxy(style, {
      get: (at, key) => {
        if (key === "animationName") return el.dataset.state === "closed" ? "dialog-out" : "dialog-in";
        const value: unknown = Reflect.get(at, key, at);
        return typeof value === "function" ? value.bind(at) : value;
      },
    });
  });
}
/** The palette that closed and is still on screen. */
const fading = () => document.querySelector<HTMLElement>('[data-command-palette][data-state="closed"]');
/** Its exit animation ends. */
function faded() {
  const ends = createEvent.animationEnd(fading()!);
  Object.defineProperty(ends, "animationName", { value: "dialog-out" });
  fireEvent(fading()!, ends);
  expect(fading()).toBeNull();
}

describe("the palette while it fades out (1.1.0 V4)", () => {
  beforeEach(() => {
    withExitAnimation();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  });
  afterEach(() => void vi.useRealTimers());

  const shownRows = () => [...fading()!.querySelectorAll<HTMLElement>("[data-palette-item]")].map((r) => r.textContent);
  /** The palette with what a search for `words` found, closed by `press` and still on screen. */
  async function closing(words: string, found: ChatSummary[], press: () => void) {
    ipcMock.listChats.mockResolvedValue(found);
    const onOpenChange = vi.fn();
    const { rerender } = render(<CommandPalette open onOpenChange={onOpenChange} />);
    onOpenChange.mockImplementation((open: boolean) => rerender(<CommandPalette open={open} onOpenChange={onOpenChange} />));
    type(words);
    await pass(200);
    const before = screen.getAllByRole("option").map((r) => r.textContent);
    act(press);
    expect(fading()).not.toBeNull();
    return before;
  }

  it("keeps the chats a search found, and never says that nothing matches", async () => {
    openChat.mockImplementationOnce(async () => {
      // The chat that opens is the current one from now on, with actions of its own.
      useApp.setState({ activeChatId: 77, detail: { chat: { id: 77, modelRef: null }, messages: [message(1, "user")] } as never });
    });
    const before = await closing("the boat", [chatRow(77, "Summer", "…the boat leaves at nine…")], () =>
      fireEvent.keyDown(search(), { key: "Enter" }),
    );
    await pass(100);
    expect(openChat).toHaveBeenCalledWith(77);
    expect(shownRows()).toEqual(before);
    expect(within(fading()!).queryByRole("status")).toBeNull();
    expect(within(fading()!).getByText(COMMAND_PALETTE.foundChats)).toBeTruthy();
  });

  it("runs nothing for a second Enter, nor for an arrow key before it", async () => {
    await closing("trip", [chatRow(50, "Newer trip"), chatRow(10, "Plan weekend trip")], () =>
      fireEvent.keyDown(search(), { key: "Enter" }),
    );
    const lit = () => fading()!.querySelector<HTMLElement>('[aria-selected="true"]')!.dataset.paletteItem;
    expect(lit()).toBe("chat:10");
    const input = fading()!.querySelector("input")!;
    fireEvent.keyDown(input, { key: "ArrowUp" });
    expect(lit()).toBe("chat:10");
    fireEvent.keyUp(input, { key: "Enter" });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(openChat.mock.calls).toEqual([[10]]);
  });

  it("runs nothing for the second click of a double click", async () => {
    await closing("trip", [chatRow(50, "Newer trip"), chatRow(10, "Plan weekend trip")], () =>
      fireEvent.click(row("chat:50")!),
    );
    fireEvent.click(row("chat:50")!);
    fireEvent.click(row("chat:10")!);
    expect(openChat.mock.calls).toEqual([[50]]);
  });
});

function message(id: number, role: MessageDto["role"], over: Partial<MessageDto> = {}): MessageDto {
  return { id, role, text: `Text ${id}`, status: "complete", toolCalls: [], siblingIds: [id], error: null, reasoning: null, ...over } as MessageDto;
}
function openDetail(over: { archived?: boolean; messages?: MessageDto[] } = {}) {
  useApp.setState({
    detail: {
      chat: { id: 10, title: "Plan weekend trip", modelRef: null, archived: over.archived ?? false },
      messages: over.messages ?? [message(1, "user"), message(2, "assistant"), message(3, "user"), message(4, "assistant")],
      summary: null,
    } as never,
  });
}
const CHAT_ACTIONS = ["action:export-chat", "action:repeat-chat", "action:branch-chat", "action:archive-chat"];
const row = (id: string) => document.querySelector<HTMLElement>(`[data-palette-item="${id}"]`);

describe("the palette's actions on the open chat (1.1.0 V4)", () => {
  it("are offered while the chat is shown, not in Studio or Voice, nor with no chat open", () => {
    openDetail();
    const { rerender } = render(<CommandPalette open onOpenChange={vi.fn()} />);
    const offered = () => CHAT_ACTIONS.filter((id) => row(id) !== null);
    expect(offered()).toEqual(CHAT_ACTIONS);
    for (const view of ["studio", "voice"] as const) {
      act(() => useStudio.setState({ view }));
      expect(offered()).toEqual([]);
    }
    act(() => useStudio.setState({ view: "chat" }));
    expect(offered()).toEqual(CHAT_ACTIONS);
    act(() => useApp.setState({ activeChatId: null, detail: null }));
    rerender(<CommandPalette open onOpenChange={vi.fn()} />);
    expect(offered()).toEqual([]);
  });

  it("Export and Repeat ask the chat for the dialogs of its More menu", () => {
    openDetail();
    const heard: [string, unknown][] = [];
    const listen = (e: Event) => heard.push([e.type, (e as CustomEvent<unknown>).detail]);
    window.addEventListener("app:export-chat", listen);
    window.addEventListener("app:repeat-chat", listen);
    const onOpenChange = vi.fn();
    render(<CommandPalette open onOpenChange={onOpenChange} />);
    fireEvent.click(screen.getByText(EXPORT_WORDS.menuItem));
    fireEvent.click(screen.getByText(SCHEDULES.menuItem));
    expect(heard).toEqual([
      ["app:export-chat", 10],
      ["app:repeat-chat", 10],
    ]);
    expect(onOpenChange).toHaveBeenCalledWith(false);
    window.removeEventListener("app:export-chat", listen);
    window.removeEventListener("app:repeat-chat", listen);
  });

  it("Branch goes from the newest reply that ended, and is offered as the button under it is", () => {
    openDetail({ messages: [message(1, "user"), message(2, "assistant"), message(3, "user")] });
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    fireEvent.click(screen.getByText(CHAT_WORDS.fork));
    expect(forkChat).toHaveBeenCalledWith(10, 2);

    // While a reply is written, in this chat or another, and while a chat is being carried over.
    act(() => useApp.setState({ runningTurn: 99 }));
    expect(row("action:branch-chat")).toBeNull();
    act(() => useApp.setState({ runningTurn: null, generation: { chatId: 10 } as never }));
    expect(row("action:branch-chat")).toBeNull();
    act(() => useApp.setState({ generation: null, carrying: 10 }));
    expect(row("action:branch-chat")).toBeNull();
    act(() => useApp.setState({ carrying: null }));
    expect(row("action:branch-chat")).not.toBeNull();
    // A chat with no reply has nothing to branch from; the rest is still there.
    act(() => openDetail({ messages: [message(1, "user")] }));
    expect(CHAT_ACTIONS.filter((id) => row(id) !== null)).toEqual([
      "action:export-chat",
      "action:repeat-chat",
      "action:archive-chat",
    ]);
  });

  it("Archive archives the chat, Unarchive brings it back, and a failure is said", async () => {
    openDetail();
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    fireEvent.click(screen.getByText(COMMAND_PALETTE.chat.archive));
    expect(setChatArchived).toHaveBeenCalledWith(10, true);

    act(() => openDetail({ archived: true }));
    expect(screen.queryByText(COMMAND_PALETTE.chat.archive)).toBeNull();
    const why = { code: "storage", message: "The chat could not be changed.", nextStep: "", details: "" };
    setChatArchived.mockRejectedValueOnce(why);
    await act(async () => void fireEvent.click(screen.getByText(COMMAND_PALETTE.chat.unarchive)));
    expect(setChatArchived).toHaveBeenLastCalledWith(10, false);
    expect(useApp.getState().error).toMatchObject(why);
  });

  it("a chat that cannot be opened is said too", async () => {
    const why = { code: "not_found", message: "This chat is gone.", nextStep: "", details: "" };
    openChat.mockRejectedValueOnce(why);
    render(<CommandPalette open onOpenChange={vi.fn()} />);
    await act(async () => void fireEvent.click(screen.getByText("Debug Rust borrow checker")));
    expect(useApp.getState().error).toMatchObject(why);
  });
});

describe("the palette's personas (1.1.0 V4)", () => {
  const prompt = (over: Partial<SavedPrompt> & { id: string; name: string }): SavedPrompt =>
    ({ text: "", modelRef: null, systemPrompt: null, tools: null, starterKey: null, ...over }) as SavedPrompt;
  const reviewer = prompt({ id: "a", name: "Code reviewer", text: "Review {{this}}.", modelRef: "local:/models/gemma-3-12b.gguf" });
  const letter = prompt({ id: "b", name: "Letter writer", text: "Write to {recipient}.", systemPrompt: "Be warm." });
  const plain = prompt({ id: "c", name: "Summarise", text: "Summarise this" });

  async function opened() {
    ipcMock.listSavedPrompts.mockResolvedValue([plain, reviewer, letter]);
    const onOpenChange = vi.fn();
    const view = render(<CommandPalette open onOpenChange={onOpenChange} />);
    await act(async () => undefined);
    return { onOpenChange, ...view };
  }

  it("are a group of their own, without the prompts that only write in the message box", async () => {
    await opened();
    expect(rowsOf(COMMAND_PALETTE.groups.personas).map((r) => r.textContent)).toEqual([
      `Code reviewer${SAVED_PROMPT_WORDS.startsNewChatWith("Gemma 3 12B")}`,
      `Letter writer${SAVED_PROMPT_WORDS.startsNewChat}`,
    ]);
    expect(screen.queryByText("Summarise")).toBeNull();
    // They came after the palette opened: the first row is still the one selected.
    expect(selected().dataset.paletteItem).toBe("action:new-chat");
  });

  it("start a new chat with their prompt, its braces as they read", async () => {
    const { onOpenChange } = await opened();
    type("reviewer");
    fireEvent.keyDown(search(), { key: "Enter" });
    expect(startPersona).toHaveBeenCalledWith(reviewer, "Review {this}.");
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("ask for the blanks first, and start with them filled", async () => {
    const { onOpenChange, rerender } = await opened();
    fireEvent.click(screen.getByText("Letter writer"));
    expect(onOpenChange).toHaveBeenCalledWith(false);
    rerender(<CommandPalette open={false} onOpenChange={onOpenChange} />);
    expect(startPersona).not.toHaveBeenCalled();
    const dialog = screen.getByRole("dialog", { name: "Letter writer" });
    const field = within(dialog).getByLabelText(/recipient/);
    const start = within(dialog).getByRole("button", { name: SAVED_PROMPT_WORDS.fillStartChat });
    expect((start as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(field, { target: { value: "Ana" } });
    fireEvent.click(start);
    expect(startPersona).toHaveBeenCalledTimes(1);
    expect(startPersona).toHaveBeenCalledWith(letter, "Write to Ana.");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("start nothing when the blanks are cancelled", async () => {
    const { onOpenChange, rerender } = await opened();
    fireEvent.click(screen.getByText("Letter writer"));
    rerender(<CommandPalette open={false} onOpenChange={onOpenChange} />);
    fireEvent.click(within(screen.getByRole("dialog")).getByText(SAVED_PROMPT_WORDS.cancel));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(startPersona).not.toHaveBeenCalled();
  });

  it("are read again each time the palette opens", async () => {
    const { onOpenChange, rerender } = await opened();
    rerender(<CommandPalette open={false} onOpenChange={onOpenChange} />);
    expect(ipcMock.listSavedPrompts).toHaveBeenCalledTimes(1);
    ipcMock.listSavedPrompts.mockResolvedValue([letter]);
    rerender(<CommandPalette open onOpenChange={onOpenChange} />);
    await act(async () => undefined);
    expect(rowsOf(COMMAND_PALETTE.groups.personas)).toHaveLength(1);
  });
});

describe("the palette's keyboard (1.1.0 V4)", () => {
  /** The palette over a page with a message box that has the keyboard, as App has it. Another chat
   *  has a message box of its own, as the first screen and a chat with messages do. */
  function Page(props: { open: boolean; onOpenChange: (open: boolean) => void }) {
    const chatId = useApp((s) => s.activeChatId);
    const box = useRef<HTMLTextAreaElement>(null);
    useEffect(() => {
      const focus = () => box.current?.focus();
      window.addEventListener("app:focus-input", focus);
      return () => window.removeEventListener("app:focus-input", focus);
    }, []);
    return (
      <>
        <textarea key={chatId} ref={box} aria-label="Message" />
        <button type="button">Elsewhere</button>
        <CommandPalette open={props.open} onOpenChange={props.onOpenChange} />
      </>
    );
  }
  const closed = () => act(async () => void (await new Promise((r) => setTimeout(r, 5))));
  /** Long enough for what waits for the next frame, too. */
  const settled = () => act(async () => void (await new Promise((r) => setTimeout(r, 60))));
  const messageBox = () => document.querySelector<HTMLTextAreaElement>('[aria-label="Message"]')!;
  /** The page as App has it: the palette closes when it asks to. It was opened from the message box,
   *  or from where `before` leaves the keyboard. */
  function openedPage(before?: () => void) {
    const onOpenChange = vi.fn();
    const { rerender } = render(<Page open={false} onOpenChange={onOpenChange} />);
    onOpenChange.mockImplementation((open: boolean) => rerender(<Page open={open} onOpenChange={onOpenChange} />));
    messageBox().focus();
    before?.();
    act(() => onOpenChange(true));
    expect(document.activeElement).toBe(search());
  }

  it("runs nothing for an Enter that is held down", () => {
    const onOpenChange = vi.fn();
    render(<CommandPalette open onOpenChange={onOpenChange} />);
    expect(fireEvent.keyDown(search(), { key: "Enter", repeat: true })).toBe(false);
    // Nor on a row that has the focus: a browser presses it for each one that is not prevented.
    expect(fireEvent.keyDown(screen.getAllByRole("option")[0]!, { key: "Enter", repeat: true })).toBe(false);
    expect(newChat).not.toHaveBeenCalled();
    expect(onOpenChange).not.toHaveBeenCalled();
  });

  it("does not let the rest of a held Enter press what the row opened", () => {
    render(<Page open onOpenChange={vi.fn()} />);
    fireEvent.keyDown(search(), { key: "Enter" });
    expect(newChat).toHaveBeenCalledTimes(1);
    const box = document.querySelector("textarea")!;
    const sent = vi.fn();
    box.addEventListener("keydown", sent);
    expect(fireEvent.keyDown(box, { key: "Enter", repeat: true })).toBe(false);
    expect(sent).not.toHaveBeenCalled();
    // Let go, the key is the message box's again.
    fireEvent.keyUp(box, { key: "Enter" });
    expect(fireEvent.keyDown(box, { key: "Enter", repeat: true })).toBe(true);
    expect(sent).toHaveBeenCalledTimes(1);
  });

  it("leaves an input method's Esc to the input method", () => {
    const onOpenChange = vi.fn();
    render(<CommandPalette open onOpenChange={onOpenChange} />);
    type("trip");
    fireEvent.keyDown(search(), { key: "Escape", isComposing: true });
    expect((search() as HTMLInputElement).value).toBe("trip");
    type("");
    fireEvent.keyDown(search(), { key: "Escape", keyCode: 229 });
    expect(onOpenChange).not.toHaveBeenCalled();
  });

  it("goes back to where it was when the palette closes, and not away from what a row opened", async () => {
    const onOpenChange = vi.fn();
    const { rerender } = render(<Page open={false} onOpenChange={onOpenChange} />);
    const box = screen.getByRole("textbox", { name: "Message" });
    box.focus();
    rerender(<Page open onOpenChange={onOpenChange} />);
    expect(document.activeElement).toBe(search());
    rerender(<Page open={false} onOpenChange={onOpenChange} />);
    await closed();
    expect(document.activeElement).toBe(box);

    rerender(<Page open onOpenChange={onOpenChange} />);
    rerender(<Page open={false} onOpenChange={onOpenChange} />);
    screen.getByRole("button", { name: "Elsewhere" }).focus();
    await closed();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Elsewhere" }));
  });

  it("goes to the message box of the chat it opened, when the one it came from went with its chat", async () => {
    withExitAnimation();
    /** Opens chat 11, once the test says so. */
    let arrive = () => undefined as void;
    const openLater = () =>
      new Promise<undefined>((done) => {
        arrive = () => {
          useApp.setState({ activeChatId: 11 });
          done(undefined);
        };
      });
    for (const [opens, words] of [[openChat, "borrow checker"], [newChat, "new chat"]] as const) {
      for (const slow of [false, true]) {
        act(() => useApp.setState({ activeChatId: 10 }));
        openedPage();
        const before = messageBox();
        opens.mockImplementationOnce(openLater);
        type(words);
        fireEvent.keyDown(search(), { key: "Enter" });
        fireEvent.keyUp(document.activeElement!, { key: "Enter" });
        if (slow) {
          // The palette is gone before the chat is there: the old box has the keyboard until then.
          faded();
          await settled();
          expect(document.activeElement).toBe(before);
          await act(async () => arrive());
        } else {
          // The chat is there while the palette still fades out, with the keyboard in it.
          await act(async () => arrive());
          await settled();
          expect(fading()!.contains(document.activeElement)).toBe(true);
          faded();
        }
        expect(before.isConnected).toBe(false);
        await waitFor(() => expect(document.activeElement).toBe(messageBox()));
        cleanup();
      }
    }
  });

  it("leaves the keyboard on the page it was opened from, unless a chat was opened", async () => {
    withExitAnimation();
    openChat.mockImplementationOnce(async () => {
      useApp.setState({ activeChatId: 11 });
      return undefined;
    });
    openedPage(() => messageBox().blur());
    fireEvent.keyDown(search(), { key: "Escape" });
    faded();
    await settled();
    expect(document.activeElement).toBe(document.body);
    cleanup();

    openedPage(() => messageBox().blur());
    fireEvent.click(row("chat:11")!);
    await settled();
    faded();
    await waitFor(() => expect(document.activeElement).toBe(messageBox()));
  });

  it("does not ask for the chat's message box from Studio or Voice", async () => {
    openedPage();
    const asked = vi.fn();
    window.addEventListener("app:focus-input", asked);
    // The box is hidden with the chat; here it is taken off the page.
    act(() => useApp.setState({ activeChatId: null }));
    fireEvent.click(row("action:voice")!);
    expect(useStudio.getState().view).toBe("voice");
    await settled();
    expect(asked).not.toHaveBeenCalled();
    window.removeEventListener("app:focus-input", asked);
  });

  it("goes back to where it was when a persona's blanks are cancelled", async () => {
    ipcMock.listSavedPrompts.mockResolvedValue([
      { id: "b", name: "Letter writer", text: "Write to {recipient}.", systemPrompt: "Be warm.", modelRef: null, tools: null, starterKey: null } as SavedPrompt,
    ]);
    openedPage();
    fireEvent.click(await screen.findByText("Letter writer"));
    await settled();
    const dialog = screen.getByRole("dialog", { name: "Letter writer" });
    expect(dialog.contains(document.activeElement)).toBe(true);
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(messageBox()));
  });
});
