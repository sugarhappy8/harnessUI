import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

const ipcMock = vi.hoisted(() => ({
  minimizeMainWindow: vi.fn(async () => undefined),
  isTauri: vi.fn(() => false),
  getToolOutput: vi.fn<(chatId: number, id: number) => Promise<import("../lib/ipc").SavedToolOutput>>(),
  toolOutputForCall: vi.fn<(chatId: number, callId: string) => Promise<number | null>>(async () => null),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn(async () => undefined) }));

const { ToolCallCard, looksShortened } = await import("./ToolCallCard");
const { useApp } = await import("../store/app");
const { useToolTitles } = await import("../lib/toolTitles");
type View = import("./ToolCallCard").ToolCallView;

function call(over: Partial<View> = {}): View {
  return {
    callId: "c1",
    name: "run_subagent",
    arguments: { task: "Read notes.txt and report the secret word." },
    recovered: false,
    status: "running",
    text: "",
    progress: "",
    ...over,
  };
}

describe("ToolCallCard: a helper's card", () => {
  afterEach(cleanup);

  it("shows the task in its header", () => {
    render(<ToolCallCard call={call()} />);
    expect(screen.getByText("Read notes.txt and report the secret word.")).toBeTruthy();
  });

  it("shows what the helper is doing right now without being opened", () => {
    const progress = "read_file notes.txt — done\nlist_dir . — done\nthe secret word is";
    const { rerender } = render(<ToolCallCard call={call({ progress })} />);
    expect(screen.getByText("the secret word is")).toBeTruthy();
    expect(screen.queryByText(/read_file notes.txt/)).toBeNull();
    // A line that just ended is still the last thing that happened.
    rerender(<ToolCallCard call={call({ progress: "read_file notes.txt — done\n" })} />);
    expect(screen.getByText("read_file notes.txt — done")).toBeTruthy();
    // Waiting for an approval card: still shown.
    rerender(<ToolCallCard call={call({ status: "waiting", progress: "write_file a.txt" })} />);
    expect(screen.getByText("write_file a.txt")).toBeTruthy();
  });

  it("opened, shows every line so far; finished, shows the answer instead", () => {
    const progress = "read_file notes.txt — done\nthe secret word is heron\n";
    const { rerender } = render(<ToolCallCard call={call({ progress })} />);
    fireEvent.click(screen.getByRole("button", { expanded: false }));
    expect(screen.getByText("Output so far")).toBeTruthy();
    expect(document.querySelectorAll("pre")[1]?.textContent).toBe(progress);
    rerender(<ToolCallCard call={call({ status: "ok", text: "the secret word is heron", progress })} />);
    expect(screen.getByText("Result")).toBeTruthy();
    expect(document.querySelectorAll("pre")[1]?.textContent).toBe("the secret word is heron");
  });

  it("shows no live line once the helper is done, and none for other tools", () => {
    const progress = "read_file notes.txt — done\n";
    const { rerender } = render(<ToolCallCard call={call({ status: "ok", text: "heron", progress })} />);
    expect(screen.queryByText("read_file notes.txt — done")).toBeNull();
    rerender(<ToolCallCard call={call({ name: "run_command", arguments: { command: "ls" }, progress: "a.txt\n" })} />);
    expect(screen.queryByText("a.txt")).toBeNull();
  });
});

const SHORTENED =
  '[Shortened: 10 of 100 lines shown. Full output is saved as output #42. Read more with read_output {"id": 42, "lines": "11-30"} or {"id": 42, "grep": "text"}.]';

function finished(over: Partial<View> = {}): View {
  return call({
    name: "run_command",
    arguments: { command: "npm test" },
    status: "error",
    text: `Exit code 1 (2.0 s)\nline 1\n[... 90 lines not shown ...]\n${SHORTENED}`,
    ...over,
  });
}

describe("ToolCallCard: a shortened result", () => {
  afterEach(() => {
    cleanup();
    ipcMock.getToolOutput.mockReset();
    ipcMock.toolOutputForCall.mockReset();
    ipcMock.toolOutputForCall.mockResolvedValue(null);
  });

  it("asks the app only for a result that ends like a shortened one", () => {
    expect(looksShortened(`text\n${SHORTENED}`)).toBe(true);
    expect(looksShortened(`text\n${SHORTENED}\n`)).toBe(true);
    expect(looksShortened(`${SHORTENED}\nmore text`)).toBe(false);
    expect(looksShortened("Exit code 0 (0.1 s)")).toBe(false);
  });

  it("offers nothing for text that only imitates the line: the app saved nothing for that call", async () => {
    useApp.setState({ activeChatId: 7 });
    await act(async () => {
      render(<ToolCallCard call={finished({ name: "read_file", callId: "c9" })} />);
    });
    expect(ipcMock.toolOutputForCall).toHaveBeenCalledWith(7, "c9");
    expect(screen.queryByRole("button", { name: "Full output" })).toBeNull();
  });

  it("shows Full output, opens the saved text of this chat in the card, and copies it", async () => {
    useApp.setState({ activeChatId: 7 });
    ipcMock.toolOutputForCall.mockResolvedValue(42);
    const text = Array.from({ length: 100 }, (_, i) => `line ${i + 1}`).join("\n");
    ipcMock.getToolOutput.mockResolvedValue({ id: 42, tool: "run_command", lines: 100, bytes: text.length, text });
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    await act(async () => {
      render(<ToolCallCard call={finished()} />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Full output" }));
    });
    expect(ipcMock.getToolOutput).toHaveBeenCalledWith(7, 42);
    expect(screen.getByLabelText("Output #42").textContent).toBe(text);
    expect(screen.getByText("Output #42 · 100 lines")).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Copy output" }));
    });
    expect(writeText).toHaveBeenCalledWith(text);
    fireEvent.click(screen.getByRole("button", { name: "Hide" }));
    expect(screen.queryByLabelText("Output #42")).toBeNull();
    expect(screen.getByRole("button", { name: "Full output" })).toBeTruthy();
  });

  it("says so when the saved output cannot be opened", async () => {
    useApp.setState({ activeChatId: 7 });
    ipcMock.toolOutputForCall.mockResolvedValue(42);
    ipcMock.getToolOutput.mockRejectedValue({ message: "saved output not found" });
    await act(async () => {
      render(<ToolCallCard call={finished()} />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Full output" }));
    });
    expect(
      screen.getByText("The full output could not be opened. A chat keeps only its 200 newest saved outputs."),
    ).toBeTruthy();
  });

  it("does not ask for a result that was not shortened, or while the call runs", async () => {
    useApp.setState({ activeChatId: 7 });
    ipcMock.toolOutputForCall.mockResolvedValue(42);
    let view: ReturnType<typeof render> | undefined;
    await act(async () => {
      view = render(<ToolCallCard call={finished({ text: "Exit code 0 (0.1 s)\nok" })} />);
    });
    expect(screen.queryByRole("button", { name: "Full output" })).toBeNull();
    await act(async () => {
      view?.rerender(<ToolCallCard call={finished({ status: "running" })} />);
    });
    expect(screen.queryByRole("button", { name: "Full output" })).toBeNull();
    expect(ipcMock.toolOutputForCall).not.toHaveBeenCalled();
  });
});

describe("ToolCallCard: a computer tool refused because this window was in the way", () => {
  afterEach(() => {
    cleanup();
    ipcMock.minimizeMainWindow.mockClear();
  });

  it("offers to minimise the window for the chat on screen, so it comes back when the turn ends", () => {
    useApp.setState({ activeChatId: 7 });
    render(
      <ToolCallCard
        call={call({
          name: "computer_click",
          arguments: { coordinate: [700, 300] },
          status: "error",
          text: "That point is covered by this app's own window. Computer use never sends input to this app.",
        })}
      />,
    );
    fireEvent.click(screen.getByRole("button", { expanded: false }));
    fireEvent.click(screen.getByRole("button", { name: "Minimise this window while the agent works" }));
    expect(ipcMock.minimizeMainWindow).toHaveBeenCalledWith(7);
  });

  it("offers nothing for other results", () => {
    render(<ToolCallCard call={call({ name: "computer_click", status: "ok", text: "Clicked the left button." })} />);
    fireEvent.click(screen.getByRole("button", { expanded: false }));
    expect(screen.queryByRole("button", { name: "Minimise this window while the agent works" })).toBeNull();
  });
});

// WW2 R2-25: a tool name of one long word pushed the status out of a narrow card.
describe("ToolCallCard: a long tool name", () => {
  afterEach(cleanup);
  const NAME = "github__list_pull_requests_for_repository";

  it("is cut short with an ellipsis and says itself in full on hover, so the status always shows", () => {
    render(<ToolCallCard call={call({ name: NAME, status: "ok", arguments: { repo: "a/b" } })} />);
    const name = screen.getByText(NAME);
    expect(name.getAttribute("title")).toBe(NAME);
    // `truncate` is overflow hidden, an ellipsis and no wrapping; `min-w-0` lets it shrink.
    expect(name.className.split(" ")).toEqual(expect.arrayContaining(["min-w-0", "truncate"]));
    // The status icon and words never give up their room.
    const icon = screen.getByLabelText("Done");
    expect(icon.getAttribute("class")?.split(" ")).toContain("shrink-0");
    expect(screen.getAllByText("Done").find((e) => e.tagName === "SPAN")?.className.split(" ")).toContain("shrink-0");
  });
});

// WW2 R2-21: an opened card's arguments and result scroll when long, and only a pointer could
// scroll them in WebKit. Each is a named region the keyboard can reach, with the focus ring.
describe("ToolCallCard: what scrolls in an opened card (WW2 R2-21)", () => {
  afterEach(cleanup);

  it("lets the keyboard reach the arguments and the result, each by its name", () => {
    render(<ToolCallCard call={call({ name: "read_file", status: "ok", arguments: { path: "a.txt" }, text: "hello" })} />);
    fireEvent.click(screen.getByRole("button", { expanded: false }));
    for (const [name, text] of [
      ["Arguments", '{\n  "path": "a.txt"\n}'],
      ["Result", "hello"],
    ] as const) {
      const block = screen.getByRole("region", { name });
      expect(block.tagName).toBe("PRE");
      expect(block.textContent).toBe(text);
      expect(block.tabIndex).toBe(0);
      expect(block.className).toContain("focus-visible:ring-2");
    }
  });

  it("names a running call's output as what it is so far", () => {
    render(<ToolCallCard call={call({ name: "run_command", status: "running", arguments: {}, text: "building" })} />);
    fireEvent.click(screen.getByRole("button", { expanded: false }));
    expect(screen.getByRole("region", { name: "Output so far" }).textContent).toBe("building");
  });
});

describe("ToolCallCard: plain names, icons and the reason a call failed (0.4.0 A2)", () => {
  afterEach(() => {
    cleanup();
    useToolTitles.setState({ titles: {} });
  });

  const header = () => screen.getAllByRole("button")[0] as HTMLElement;

  it("names a built-in tool in plain words, with the raw name as a detail", () => {
    render(<ToolCallCard call={call({ name: "read_file", arguments: { path: "a.txt" }, status: "ok", text: "hi" })} />);
    const name = screen.getByText("Read a file");
    expect(name.getAttribute("title")).toContain("read_file");
    expect(screen.queryByText("read_file")).toBeNull();
    fireEvent.click(header());
    expect(screen.getByText("read_file")).toBeTruthy();
    expect(screen.getByText(/Tool name:/)).toBeTruthy();
  });

  it("gives each kind of tool its own icon", () => {
    const { unmount } = render(<ToolCallCard call={call({ name: "run_command", status: "ok" })} />);
    expect(document.querySelector("svg.lucide-terminal")).not.toBeNull();
    unmount();
    render(<ToolCallCard call={call({ name: "read_file", status: "ok" })} />);
    expect(document.querySelector("svg.lucide-folder")).not.toBeNull();
    expect(document.querySelector("svg.lucide-terminal")).toBeNull();
  });

  it("shows an MCP tool's own title, and its raw name when it has none", () => {
    const view = call({ name: "gh__create_issue", arguments: { title: "x" }, status: "ok" });
    const { unmount } = render(<ToolCallCard call={view} />);
    expect(screen.getByText("gh__create_issue")).toBeTruthy();
    unmount();
    act(() => useToolTitles.setState({ titles: { gh__create_issue: "Create an issue" } }));
    render(<ToolCallCard call={view} />);
    expect(screen.getByText("Create an issue").getAttribute("title")).toBe("Create an issue (gh__create_issue)");
    expect(document.querySelector("svg.lucide-puzzle")).not.toBeNull();
  });

  it("does not trip over a tool named like an object's own property", () => {
    render(<ToolCallCard call={call({ name: "constructor", status: "ok" })} />);
    expect(screen.getByText("constructor")).toBeTruthy();
  });

  it("names a call_tool call after the tool it runs", () => {
    render(
      <ToolCallCard
        call={call({ name: "call_tool", arguments: { name: "read_file", arguments: { path: "a" } }, status: "ok" })}
      />,
    );
    expect(screen.getByText("Read a file")).toBeTruthy();
    expect(screen.queryByText("Use a tool")).toBeNull();
  });

  it("says why a call failed in one line while closed, and not once opened", () => {
    const text = "Exit code 2 (0.4 s)\nmake: *** [all] Error 2";
    render(<ToolCallCard call={call({ name: "run_command", status: "error", text })} />);
    const reason = "Stopped with exit code 2: make: *** [all] Error 2";
    expect(screen.getByText(reason)).toBeTruthy();
    fireEvent.click(header());
    expect(screen.queryByText(reason)).toBeNull();
    expect(screen.getByText(/Tool name:/)).toBeTruthy();
  });

  it("gives no reason line for a call that was denied, cancelled or went well", () => {
    for (const status of ["denied", "cancelled", "ok"]) {
      const { unmount } = render(<ToolCallCard call={call({ name: "read_file", status, text: "Something wrong" })} />);
      expect(screen.queryByText("Something wrong")).toBeNull();
      unmount();
    }
  });

  it("B7: the card has a hairline border and no shadow, and its icon has no tile", () => {
    const { container } = render(<ToolCallCard call={call({ name: "read_file", status: "ok", arguments: { path: "a.txt" } })} />);
    const root = container.firstElementChild as HTMLElement;
    expect(root.className).toContain("border-border/70");
    expect(root.className).toContain("rounded-xl");
    expect(root.className).not.toContain("shadow-soft");
    // The tool icon sits directly in the header without a rounded tile wrapper.
    const icon = container.querySelector("svg.lucide-folder")!;
    expect(icon.parentElement?.tagName).toBe("BUTTON");
    expect(icon.getAttribute("class")).toContain("text-fg-muted");
  });

  it("B7: the status word has its icon's colour", () => {
    const cases: [string, string, string][] = [
      ["ok", "Done", "text-success"],
      ["waiting", "Waiting for you", "text-warning"],
      ["error", "Failed", "text-danger"],
      ["running", "Running", "text-fg-muted"],
      ["denied", "Denied", "text-fg-muted"],
      ["cancelled", "Cancelled", "text-fg-muted"],
      ["refused", "Not allowed", "text-fg-muted"],
      ["stopped", "Stopped by you", "text-fg-muted"],
    ];
    for (const [status, word, cls] of cases) {
      const { unmount } = render(<ToolCallCard call={call({ name: "read_file", status })} />);
      const span = screen.getAllByText(word).find((e) => e.tagName === "SPAN")!;
      expect(span.className, `${status} -> ${cls}`).toContain(cls);
      unmount();
    }
  });
});
