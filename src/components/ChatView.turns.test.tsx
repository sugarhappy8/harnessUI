// [0.0.7 P6] Turns across chats: why a turn stopped, and its Continue, stay with their chat; a
// reply running in another chat is named, with a way to it, instead of a Stop that would stop
// it; a tool call stored without a result shows as running only while its own turn runs.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ApprovalRequest, ChatDetail, ChatSummary, MessageDto, ToolCallDto, TurnStreamEvent } from "../lib/types";

const fixtures = vi.hoisted(() => ({
  details: new Map<number, unknown>(),
  /** What the backend's turn does for each message sent: the events it sends. */
  events: [] as { chatId: number; text: string; send: TurnStreamEvent[] }[],
  /** [0.5.0 A3.2] The `onContinue` each message was given, in the order the messages were drawn. */
  continueSeen: [] as ((() => void) | undefined)[],
}));

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listChats: vi.fn(async () => [] as unknown[]),
  getChat: vi.fn(async (chatId: number) => fixtures.details.get(chatId)),
  sendMessage: vi.fn(async (opts: { chatId: number; text: string }, onEvent: (e: unknown) => void) => {
    const found = fixtures.events.find((e) => e.chatId === opts.chatId && e.text === opts.text);
    for (const e of found?.send ?? [{ type: "finished", status: "complete", message: null }]) onEvent(e);
  }),
  stopGeneration: vi.fn<(chatId?: number | null) => Promise<void>>(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./ModelPicker", () => ({ ModelPicker: () => null }));
vi.mock("./RuntimeIndicator", () => ({ RuntimeIndicator: () => null }));
// The Tools panel says which chat it was made for (its state starts there) and which it shows.
vi.mock("./ToolsPanel", async () => {
  const { useState } = await import("react");
  return {
    ToolsPanel: (p: { chatId: number }) => {
      const [madeFor] = useState(p.chatId);
      return <div data-tools-panel={`${madeFor} ${p.chatId}`} />;
    },
  };
});
vi.mock("./AllowAllButton", () => ({ ApprovalModeMenu: () => null }));
vi.mock("./SystemPromptDialog", () => ({ SystemPromptDialog: () => null }));
vi.mock("./UsageLine", () => ({ UsageLine: () => null }));
vi.mock("./FolderChip", async (original) => ({
  ...(await original<typeof import("./FolderChip")>()),
  FolderChip: () => null,
}));
vi.mock("./MessageItem", () => ({
  MessageItem: (p: {
    message: MessageDto;
    onEditResend: (m: MessageDto, text: string, attachmentIds: number[]) => void;
    onContinue?: () => void;
  }) => {
    fixtures.continueSeen.push(p.onContinue);
    return (
      <div data-message={p.message.id}>
        {p.message.text}
        {/* [0.5.0 A3.2] A reply cut off part-way has the box's Continue (MessageItem.test.tsx draws it). */}
        {p.message.error?.code === "cut_off" && p.onContinue && (
          <button type="button" onClick={p.onContinue}>
            Continue
          </button>
        )}
        {p.message.role === "user" && (
          <>
            <button type="button" onClick={() => p.onEditResend(p.message, "edited", [5, 7])}>
              Resend {p.message.id} with its attachments
            </button>
            <button type="button" onClick={() => p.onEditResend(p.message, "edited", [])}>
              Resend {p.message.id} without attachments
            </button>
          </>
        )}
      </div>
    );
  },
}));
// The message box: what the chat tells it (Stop, or why it cannot send).
vi.mock("./Composer", () => ({
  Composer: (p: { busy: boolean; disabledReason: string | null; onStop: () => void }) => (
    <div data-testid="composer" data-disabled={p.disabledReason ?? ""}>
      {p.busy && <button type="button" aria-label="Stop" onClick={p.onStop} />}
    </div>
  ),
}));

// jsdom does not scroll.
Element.prototype.scrollTo = () => undefined;

const { useApp, CONTINUE_MESSAGE } = await import("../store/app");
const { ChatView } = await import("./ChatView");
const { INPUT_DELAY_MS } = await import("../lib/useInputDelay");

const STEP_LIMIT = "The model reached the step limit for one turn.";

function message(id: number, role: "user" | "assistant", text: string, toolCalls: ToolCallDto[] = []): MessageDto {
  return {
    id,
    parentId: id > 1 ? id - 1 : null,
    role,
    text,
    reasoning: null,
    status: "complete",
    modelRef: null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: null,
    error: null,
    createdAt: 0,
    siblingIds: [id],
    imageIds: [],
    documents: [],
    toolCalls,
    toolResult: null,
  };
}

function chat(id: number, title: string, messages: MessageDto[] = []): ChatDetail {
  return {
    chat: {
      id,
      title,
      modelRef: "remote:1:m",
      systemPrompt: null,
      leafMessageId: null,
      createdAt: 0,
      updatedAt: 0,
      thinking: true,
      workingFolder: null,
    },
    messages,
    summary: null,
  };
}

function summary(id: number, title: string): ChatSummary {
  return { id, title, updatedAt: 0, snippet: null } as ChatSummary;
}

function generation(chatId: number) {
  return {
    chatId,
    text: "",
    reasoning: "",
    tools: [],
    notes: [],
    step: 1,
    tokensPerSecond: null,
    promptTokens: null,
    completionTokens: null,
    contextUsed: null,
    nCtx: null,
  };
}

function approval(chatId: number): ApprovalRequest {
  return {
    id: "card-1",
    chatId,
    callId: "c9",
    server: "terminal",
    tool: "run_command",
    summary: "Run a command",
    preview: "rm -rf build",
    card: "grantable",
    reason: "normal",
  } as ApprovalRequest;
}

const INSTALL = chat(1, "Install the toolchain");
const OTHER = chat(2, "Holiday plans");

function start(open: ChatDetail, patch: Partial<ReturnType<typeof useApp.getState>> = {}) {
  fixtures.details.set(1, INSTALL);
  fixtures.details.set(2, OTHER);
  useApp.setState({
    chats: [summary(1, INSTALL.chat.title), summary(2, OTHER.chat.title)],
    activeChatId: open.chat.id,
    detail: open,
    generation: null,
    runningTurn: null,
    turnNotes: null,
    stoppedTurns: {},
    error: null,
    approvals: [],
    ...patch,
  });
  return render(<ChatView />);
}

beforeEach(() => {
  vi.clearAllMocks();
  fixtures.events = [];
});
afterEach(cleanup);

describe("a turn that stopped before it was done", () => {
  it("keeps the step-limit notice and its Continue in its own chat, and Continue goes there", async () => {
    fixtures.events.push({
      chatId: 1,
      text: "Install the toolchain",
      send: [{ type: "finished", status: "stepCap", message: STEP_LIMIT }],
    });
    start(INSTALL);
    await act(async () => {
      await useApp.getState().send("Install the toolchain");
    });
    expect(screen.getByRole("status").textContent).toContain(STEP_LIMIT);
    expect(screen.getByRole("button", { name: "Continue" })).toBeTruthy();

    // Another chat is opened (the sidebar's openChat): the notice is not its.
    await act(async () => {
      await useApp.getState().openChat(2);
    });
    expect(screen.queryByText(STEP_LIMIT)).toBeNull();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();

    // Back in the first chat it is still there, and Continue goes to that chat.
    await act(async () => {
      await useApp.getState().openChat(1);
    });
    expect(screen.getByText(STEP_LIMIT)).toBeTruthy();
    // [0.0.7] Not at once: Continue ignores clicks for a moment after it appears.
    const sent = ipcMock.sendMessage.mock.calls.length;
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(ipcMock.sendMessage.mock.calls.length).toBe(sent);
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, INPUT_DELAY_MS + 50));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    });
    const last = ipcMock.sendMessage.mock.calls.at(-1)![0];
    expect(last.chatId).toBe(1);
    expect(last.text).toBe(CONTINUE_MESSAGE);
    expect(CONTINUE_MESSAGE).toBe("Continue where you left off.");
    expect(screen.queryByText(STEP_LIMIT)).toBeNull();
  });

  it("keeps the notices about a repeated call and about invalid calls with their chat too", async () => {
    for (const [status, words] of [
      ["loop", "The model kept repeating the same tool call."],
      ["mistakes", "The model made too many invalid tool calls in a row."],
    ] as const) {
      fixtures.events = [{ chatId: 1, text: "go", send: [{ type: "finished", status, message: words }] }];
      start(INSTALL);
      await act(async () => {
        await useApp.getState().send("go");
      });
      expect(screen.getByRole("alert").textContent).toContain(words);
      await act(async () => {
        await useApp.getState().openChat(2);
      });
      expect(screen.queryByText(words)).toBeNull();
      expect(useApp.getState().error).toBeNull();
      await act(async () => {
        await useApp.getState().openChat(1);
      });
      expect(screen.getByText(words)).toBeTruthy();
      cleanup();
    }
  });

  it("never sends Continue to a chat that is not open, and a message in another chat leaves the notice", async () => {
    const notice = { code: "stepCap", message: STEP_LIMIT, nextStep: "Choose Continue.", details: "" };
    start(OTHER, { stoppedTurns: { 1: notice } });
    await act(async () => {
      await useApp.getState().continueTurn(1);
    });
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    await act(async () => {
      await useApp.getState().send("Where shall we go?");
    });
    expect(ipcMock.sendMessage.mock.calls[0]![0].chatId).toBe(2);
    expect(useApp.getState().stoppedTurns[1]).toEqual(notice);
    // Dismiss forgets it.
    act(() => useApp.getState().dismissStoppedTurn(1));
    expect(useApp.getState().stoppedTurns).toEqual({});
  });
});

// [0.5.0 A3.2] A reply that broke after some text: its box's Continue goes on in its own chat.
describe("a reply cut off part-way (0.5.0 A3.2)", () => {
  it("Continue under the newest cut-off reply asks its own chat for the rest", async () => {
    const cut: MessageDto = {
      ...message(2, "assistant", "The first part of the answer"),
      status: "error",
      error: {
        code: "cut_off",
        message: "The reply was cut off: the model engine stopped.",
        nextStep: "Choose Continue to pick up where it stopped, or regenerate to start again.",
        details: "",
      },
    };
    start(chat(1, "Install the toolchain", [message(1, "user", "Install the toolchain"), cut]));
    const sent = ipcMock.sendMessage.mock.calls.length;
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    });
    expect(ipcMock.sendMessage.mock.calls.length).toBe(sent + 1);
    const last = ipcMock.sendMessage.mock.calls.at(-1)![0];
    expect(last.chatId).toBe(1);
    expect(last.text).toBe(CONTINUE_MESSAGE);
  });

  it("gives the messages the same Continue on every draw, so a message is not drawn again for nothing", async () => {
    // MessageItem is memoised: a new Continue on each draw would draw every message again.
    const cut: MessageDto = {
      ...message(2, "assistant", "The first part of the answer"),
      status: "error",
      error: { code: "cut_off", message: "The reply was cut off.", nextStep: "Choose Continue.", details: "" },
    };
    start(chat(1, "Install the toolchain", [message(1, "user", "Install the toolchain"), cut]));
    const first = fixtures.continueSeen.at(-1);
    expect(first).toBeTypeOf("function");
    fixtures.continueSeen.length = 0;
    await act(async () => {
      useApp.setState({ chats: [summary(1, INSTALL.chat.title), summary(2, OTHER.chat.title)] });
    });
    expect(fixtures.continueSeen.length).toBeGreaterThan(0);
    for (const seen of fixtures.continueSeen) expect(seen).toBe(first);
  });

  it("hands the keyboard to the message box when Continue is pressed, as Regenerate does", async () => {
    // Continue removes its own button while the reply runs, so the focus must not fall to the page.
    const cut: MessageDto = {
      ...message(2, "assistant", "The first part of the answer"),
      status: "error",
      error: { code: "cut_off", message: "The reply was cut off.", nextStep: "Choose Continue.", details: "" },
    };
    start(chat(1, "Install the toolchain", [message(1, "user", "Install the toolchain"), cut]));
    const focus = vi.fn();
    window.addEventListener("app:focus-input", focus);
    try {
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Continue" }));
      });
      expect(focus).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:focus-input", focus);
    }
  });
});

describe("a reply running in another chat", () => {
  it("is named, with a way to it, instead of a Stop that would stop it", async () => {
    start(OTHER, { generation: generation(1) });
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
    const line = document.querySelector("[data-turn-elsewhere]") as HTMLElement;
    expect(line.textContent).toBe("A reply is running in “Install the toolchain”. Open it");
    // The message box cannot send while it runs (the app writes one reply at a time).
    expect(screen.getByTestId("composer").getAttribute("data-disabled")).not.toBe("");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Open it" }));
    });
    expect(useApp.getState().activeChatId).toBe(1);
    // In its own chat: Stop, which stops that chat's reply only.
    expect(document.querySelector("[data-turn-elsewhere]")).toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    });
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1);
  });

  it("says when that reply waits for an approval", () => {
    start(OTHER, { generation: generation(1), approvals: [approval(1)] });
    const line = document.querySelector("[data-turn-elsewhere]") as HTMLElement;
    expect(line.textContent).toBe("A reply in “Install the toolchain” is waiting for your approval. Open it");
    // The card itself is drawn in its own chat only.
    expect(screen.queryByText("Run a command")).toBeNull();
  });

  it("counts a reply this window did not start (one that went on while the window reloaded)", async () => {
    start(OTHER, { runningTurn: 1 });
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
    expect(document.querySelector("[data-turn-elsewhere]")?.textContent).toContain("Install the toolchain");
    await act(async () => {
      await useApp.getState().openChat(1);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    });
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1);
    // When it ends, its chat is read again: its messages were stored without events here.
    ipcMock.getChat.mockClear();
    await act(async () => {
      useApp.getState().setRunningTurn(null);
    });
    expect(ipcMock.getChat).toHaveBeenCalledWith(1);
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  });

  it("names a chat it cannot find in the list as another chat", () => {
    start(OTHER, { generation: generation(9) });
    expect(document.querySelector("[data-turn-elsewhere]")?.textContent).toBe("A reply is running in another chat. Open it");
  });

  // [0.0.7 P6a review] The sidebar's list holds only the chats a search finds; the running
  // chat's name was taken from it, so during a search the line said "another chat".
  it("is named while a search leaves its chat out of the chat list", async () => {
    ipcMock.listChats.mockImplementation(async (query?: string | null) =>
      query ? [summary(2, OTHER.chat.title)] : [summary(1, INSTALL.chat.title), summary(2, OTHER.chat.title)],
    );
    try {
      start(OTHER, { generation: generation(1), search: "holiday", chats: [summary(2, OTHER.chat.title)] });
      await act(async () => {
        for (let i = 0; i < 5; i++) await Promise.resolve();
      });
      expect(document.querySelector("[data-turn-elsewhere]")?.textContent).toBe(
        "A reply is running in “Install the toolchain”. Open it",
      );
    } finally {
      ipcMock.listChats.mockImplementation(async () => []);
    }
  });

  // [1.1.0 V2] The chat list leaves the archived chats out: one that is answering keeps its name.
  it("is named when its chat is archived", async () => {
    ipcMock.listChats.mockImplementation((async (_query: string | null, _limit?: number, _project?: number, archived?: boolean) =>
      archived ? [summary(1, INSTALL.chat.title)] : [summary(2, OTHER.chat.title)]) as never);
    try {
      start(OTHER, { generation: generation(1), chats: [summary(2, OTHER.chat.title)] });
      await act(async () => {
        for (let i = 0; i < 5; i++) await Promise.resolve();
      });
      expect(document.querySelector("[data-turn-elsewhere]")?.textContent).toBe(
        "A reply is running in “Install the toolchain”. Open it",
      );
    } finally {
      ipcMock.listChats.mockImplementation(async () => []);
    }
  });
});

// [0.0.7 P6a review] Each chat gets a Tools panel of its own: nothing the panel held for the
// previous chat (its tools, its folders, a lookup still on its way) is there to be saved to
// the chat on screen.
describe("the Tools panel", () => {
  it("starts afresh for each chat", async () => {
    start(INSTALL);
    const panel = () => document.querySelector("[data-tools-panel]")?.getAttribute("data-tools-panel");
    expect(panel()).toBe("1 1");
    await act(async () => {
      await useApp.getState().openChat(2);
    });
    expect(panel()).toBe("2 2");
  });
});

describe("a tool call stored without a result (the app closed while it ran)", () => {
  const call: ToolCallDto = { id: "c1", name: "run_command", arguments: { command: "make" }, recovered: false };

  function card(): string {
    return (screen.getByText("Run a command").closest("button") as HTMLElement).textContent ?? "";
  }

  it("shows as cancelled while a reply runs in another chat", () => {
    const old = chat(2, "Holiday plans", [message(1, "user", "build it"), message(2, "assistant", "", [call])]);
    start(old, { generation: generation(1) });
    expect(card()).toContain("Cancelled");
    expect(card()).not.toContain("Running");
  });

  it("shows as cancelled when it is older than this chat's running turn", () => {
    const old = chat(2, "Holiday plans", [
      message(1, "user", "build it"),
      message(2, "assistant", "", [call]),
      message(3, "user", "try again"),
    ]);
    start(old, { generation: generation(2) });
    expect(card()).toContain("Cancelled");
  });

  it("shows as running while it belongs to its chat's running turn", () => {
    const now = chat(2, "Holiday plans", [message(1, "user", "build it"), message(2, "assistant", "", [call])]);
    start(now, { generation: generation(2) });
    expect(card()).toContain("Running");
    cleanup();
    // Also for a reply this window did not start.
    start(now, { runningTurn: 2 });
    expect(card()).toContain("Running");
  });
});

// [0.0.7 P6] Edit and resend: the attachments left in the edit box go with the new message.
describe("edit and resend", () => {
  it("sends the new text on the edited message's branch with the attachments it keeps", async () => {
    const asked = chat(2, "Holiday plans", [
      message(1, "user", "hello"),
      message(2, "assistant", "hi"),
      message(3, "user", "What's wrong here?"),
    ]);
    start(asked);
    // The chat as it is read again after each reply.
    fixtures.details.set(2, asked);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Resend 3 with its attachments" }));
    });
    expect(ipcMock.sendMessage.mock.calls.at(-1)![0]).toMatchObject({
      chatId: 2,
      text: "edited",
      parentId: 2,
      copyAttachments: { messageId: 3, attachmentIds: [5, 7] },
    });
    // With every attachment removed, nothing is copied.
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Resend 3 without attachments" }));
    });
    const plain = ipcMock.sendMessage.mock.calls.at(-1)![0] as { copyAttachments?: unknown };
    expect(plain.copyAttachments).toBeUndefined();
  });
});

describe("many tool calls under one line (0.6.5 B7)", () => {
  it("B7: a reply with five tool calls in a row shows one group row", () => {
    const toolResultMsg = (id: number, callId: string): MessageDto => ({
      ...message(id, "assistant", ""),
      role: "tool",
      toolResult: { callId, name: "read_file", status: "ok", text: "ok", imageCount: 0 },
    });
    const steps: MessageDto[] = [message(1, "user", "Check five files")];
    let nextId = 2;
    for (let i = 1; i <= 5; i++) {
      const cid = `call_${i}`;
      steps.push(message(nextId++, "assistant", "", [{ id: cid, name: "read_file", arguments: { path: `f${i}.ts` }, recovered: false }]));
      steps.push(toolResultMsg(nextId++, cid));
    }
    steps.push(message(nextId, "assistant", "Checked all five."));
    start(chat(1, "Install the toolchain", steps));

    const toggle = screen.getByRole("button", { name: "Used 5 tools" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Read a file")).toBeNull();
    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getAllByText("Read a file")).toHaveLength(5);
  });

  it("B7: inside a group, a call waiting for an answer shows only its approval card (B9.1)", () => {
    const doneTool: MessageDto = {
      ...message(3, "assistant", ""),
      role: "tool",
      toolResult: { callId: "c1", name: "read_file", status: "ok", text: "ok", imageCount: 0 },
    };
    const steps: MessageDto[] = [
      message(1, "user", "Check and run"),
      message(2, "assistant", "", [{ id: "c1", name: "read_file", arguments: { path: "a.ts" }, recovered: false }]),
      doneTool,
      message(4, "assistant", "", [{ id: "c9", name: "run_command", arguments: { command: "rm -rf build" }, recovered: false }]),
    ];
    start(chat(1, "Install the toolchain", steps), {
      generation: generation(1),
      approvals: [approval(1)],
    });

    const toggle = screen.getByRole("button", { name: "Using 2 tools…, 1 waiting for you" });
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    // The completed call shows inside the open group; the waiting call shows only its approval card.
    const group = document.querySelector<HTMLElement>("[data-tool-group]")!;
    expect(group.textContent).toContain("Read a file");
    expect(group.textContent).not.toContain("Run a command");
    expect(screen.getByRole("alertdialog")).toBeTruthy();
  });
});
