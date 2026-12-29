import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatDetail, ModelOption, RuntimeStatus, TurnStreamEvent } from "../lib/types";

// Capture the stream callback the store hands to sendMessage, and serve a chat detail.
let emit: (e: TurnStreamEvent) => void = () => undefined;
let finishSend: () => void = () => undefined;
const detail: ChatDetail = {
  chat: {
    id: 1,
    title: "t",
    modelRef: "local:/m.gguf",
    systemPrompt: null,
    leafMessageId: null,
    createdAt: 0,
    updatedAt: 0,
    thinking: true,
    workingFolder: null,
  },
  messages: [],
};

vi.mock("../lib/ipc", () => ({
  getChat: vi.fn(async () => detail),
  getMessagesAfter: vi.fn(async () => ({ messages: [], parentSiblingIds: [] })),
  listChats: vi.fn(async () => []),
  countChats: vi.fn(async () => 734),
  sendMessage: vi.fn((_opts: unknown, onEvent: (e: TurnStreamEvent) => void) => {
    emit = onEvent;
    return new Promise<void>((resolve) => {
      finishSend = resolve;
    });
  }),
  resolveApproval: vi.fn(async () => undefined),
  createChat: vi.fn(async (modelRef: string | null) => ({ ...detail.chat, id: 7, modelRef })),
  setChatModel: vi.fn(async () => undefined),
  setChatPinned: vi.fn(async () => undefined),
}));

const ipc = await import("../lib/ipc");
const { setStreamFrameSchedulerForTest, useApp } = await import("./app");

async function flush() {
  for (let i = 0; i < 5; i++) await Promise.resolve();
}

describe("streamed turn events", () => {
  beforeEach(async () => {
    useApp.setState({ activeChatId: 1, detail, generation: null, turnNotes: null, error: null, approvals: [] });
    void useApp.getState().send("hi", null);
    await flush();
  });

  it("accumulates text and thinking, and clears them when a message is stored", async () => {
    emit({ type: "reasoning", text: "Let me " });
    emit({ type: "reasoning", text: "think." });
    emit({ type: "content", text: "Hello" });
    emit({ type: "content", text: " there" });
    let g = useApp.getState().generation!;
    expect(g.reasoning).toBe("Let me think.");
    expect(g.text).toBe("Hello there");
    emit({ type: "messageSaved", messageId: 5, role: "assistant" });
    g = useApp.getState().generation!;
    expect(g.text).toBe("");
    expect(g.reasoning).toBe("");
  });

  it("keeps what the next step writes while the stored message is read", async () => {
    useApp.setState({ detail: { ...detail, messages: [{ id: 4, role: "user" }] as never } });
    let answer: () => void = () => undefined;
    vi.mocked(ipc.getMessagesAfter).mockImplementationOnce(
      () => new Promise((resolve) => (answer = () => resolve({ messages: [], parentSiblingIds: [] }))),
    );
    emit({ type: "content", text: "Step one." });
    emit({ type: "messageSaved", messageId: 5, role: "assistant" });
    emit({ type: "reasoning", text: "Next" });
    emit({ type: "content", text: "Step two" });
    answer();
    await flush();
    expect(useApp.getState().generation!.text).toBe("Step two");
    expect(useApp.getState().generation!.reasoning).toBe("Next");
  });

  it("starts an MCP tool's card even though the title list cannot be asked for (0.4.0 A2)", async () => {
    // The ipc mock above has no listToolTitles: asking for titles must never break a turn.
    emit({ type: "toolStarted", callId: "c9", name: "gh__create_issue", arguments: {}, recovered: false });
    await flush();
    expect(useApp.getState().generation!.tools.at(-1)?.name).toBe("gh__create_issue");
  });

  it("tracks a tool call from start to finish, with progress", () => {
    emit({ type: "toolStarted", callId: "c1", name: "run_command", arguments: { command: "ls" }, recovered: false });
    emit({ type: "toolProgress", callId: "", text: "a.txt\n" });
    emit({ type: "toolProgress", callId: "", text: "b.txt\n" });
    let t = useApp.getState().generation!.tools[0]!;
    expect(t.status).toBe("running");
    expect(t.progress).toBe("a.txt\nb.txt\n");
    emit({
      type: "toolFinished",
      callId: "c1",
      name: "run_command",
      status: "ok",
      text: "a.txt\nb.txt",
      decision: "allowed once",
      durationMs: 120,
      ui: null,
    });
    t = useApp.getState().generation!.tools[0]!;
    expect(t.status).toBe("ok");
    expect(t.decision).toBe("allowed once");
  });

  it("puts a helper's progress on its own card, and keeps it out of the chat's text and numbers", () => {
    const finished = { type: "toolFinished", durationMs: 5, ui: null } as const;
    emit({
      type: "usage",
      promptTokens: 900,
      completionTokens: 20,
      tokensPerSecond: null,
      contextUsed: 900,
      nCtx: 8192,
    });
    emit({ type: "toolStarted", callId: "c1", name: "read_file", arguments: { path: "a.txt" }, recovered: false });
    emit({ ...finished, callId: "c1", name: "read_file", status: "ok", text: "a", decision: "allowed once" });
    emit({ type: "toolStarted", callId: "c2", name: "run_subagent", arguments: { task: "Read." }, recovered: false });
    // The helper's lines name the call they belong to.
    emit({ type: "toolProgress", callId: "c2", text: "read_file notes.txt" });
    emit({ type: "toolProgress", callId: "c2", text: " — done\n" });
    emit({ type: "toolProgress", callId: "c2", text: "the secret word is heron\n" });
    let g = useApp.getState().generation!;
    expect(g.tools.map((t) => t.name)).toEqual(["read_file", "run_subagent"]);
    expect(g.tools[0]!.progress).toBe("");
    expect(g.tools[1]!.progress).toBe("read_file notes.txt — done\nthe secret word is heron\n");
    expect(g.tools[1]!.status).toBe("running");
    // Nothing of the helper is the chat's answer text or its context numbers.
    expect(g.text).toBe("");
    expect(g.contextUsed).toBe(900);
    expect(g.promptTokens).toBe(900);
    emit({
      ...finished,
      callId: "c2",
      name: "run_subagent",
      status: "ok",
      text: "the secret word is heron",
      decision: "no approval needed",
    });
    g = useApp.getState().generation!;
    expect(g.tools[1]!.text).toBe("the secret word is heron");
    expect(g.tools[1]!.decision).toBe("no approval needed");
  });

  it("drops a discarded attempt's text", () => {
    emit({ type: "content", text: "<tool_call>{" });
    emit({ type: "discarded" });
    expect(useApp.getState().generation!.text).toBe("");
  });

  it("reports a step-limit finish and ends the generation", async () => {
    emit({ type: "finished", status: "stepCap", message: "The step limit for one turn was reached." });
    await flush();
    // [0.0.7 P6] Kept with its chat (1), not as an error for whatever chat is open.
    expect(useApp.getState().stoppedTurns[1]?.code).toBe("stepCap");
    expect(useApp.getState().error).toBeNull();
    expect(useApp.getState().generation).toBeNull();
    finishSend();
  });

  it("keeps a turn's notes readable after it ends, until the next message", async () => {
    emit({ type: "content", text: "Half an ans" });
    emit({ type: "note", text: "The reply may be cut short." });
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(useApp.getState().generation).toBeNull();
    expect(useApp.getState().turnNotes).toEqual({ chatId: 1, notes: ["The reply may be cut short."] });
    finishSend();
    void useApp.getState().send("next", null);
    await flush();
    expect(useApp.getState().turnNotes).toBeNull();
    // A turn without notes leaves none behind.
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(useApp.getState().turnNotes).toBeNull();
    finishSend();
  });

  it("ends the generation even when the chat cannot be reloaded (deleted mid-reply)", async () => {
    const ipc = await import("../lib/ipc");
    vi.mocked(ipc.getChat).mockRejectedValueOnce({ code: "not_found", message: "gone", nextStep: "", details: "" });
    emit({ type: "content", text: "still writ" });
    emit({ type: "finished", status: "stopped", message: null });
    await flush();
    expect(useApp.getState().generation).toBeNull();
    finishSend();
  });

  it("keeps approval cards by id and removes them when answered", async () => {
    const r = {
      id: "a1",
      chatId: 1,
      callId: "c1",
      server: "files",
      tool: "write_file",
      summary: "s",
      preview: "p",
      card: "grantable" as const,
      reason: "normal" as const,
    };
    useApp.getState().addApproval(r);
    useApp.getState().addApproval(r);
    expect(useApp.getState().approvals).toHaveLength(1);
    await useApp.getState().decideApproval("a1", "deny", "no");
    expect(useApp.getState().approvals).toHaveLength(0);
  });
});

// Reported from a real PC: a model picked with no chat open loaded in the background, but
// nothing on screen changed, so it was picked again and the first load "was cancelled".
describe("picking a model", () => {
  it("opens a new chat for it when no chat is open", async () => {
    const ipc = await import("../lib/ipc");
    useApp.setState({ activeChatId: null, detail: null, error: null });
    await useApp.getState().setChatModel("local:/models/a.gguf");
    expect(ipc.createChat).toHaveBeenCalledWith("local:/models/a.gguf");
    expect(ipc.setChatModel).not.toHaveBeenCalled();
    expect(useApp.getState().activeChatId).toBe(7);
  });

  it("changes the open chat's model when there is one", async () => {
    const ipc = await import("../lib/ipc");
    vi.mocked(ipc.createChat).mockClear();
    useApp.setState({ activeChatId: 1, detail, error: null });
    await useApp.getState().setChatModel("local:/models/b.gguf");
    expect(ipc.setChatModel).toHaveBeenCalledWith(1, "local:/models/b.gguf");
    expect(ipc.createChat).not.toHaveBeenCalled();
  });
});

// [0.3.0 F2] One local model is loaded at a time. A new chat took the open chat's model even
// when another one was loaded, so it looked ready and its first message was refused.
describe("a new chat's model", () => {
  const A = "local:/models/a.gguf";
  const B = "local:/models/b.gguf";
  const on = (modelRef: string | null): ChatDetail => ({ ...detail, chat: { ...detail.chat, modelRef } });
  const runtime = (state: RuntimeStatus["state"], modelPath: string | null) => ({ state, modelPath }) as RuntimeStatus;
  const A_READY = runtime("ready", "/models/a.gguf");

  async function newChatFrom(open: ChatDetail | null, rt: RuntimeStatus | null, modelOptions: ModelOption[] = []) {
    const ipc = await import("../lib/ipc");
    vi.mocked(ipc.createChat).mockClear();
    useApp.setState({ activeChatId: open?.chat.id ?? null, detail: open, runtime: rt, modelOptions, error: null });
    await useApp.getState().newChat();
    return vi.mocked(ipc.createChat).mock.calls.map((c) => c[0]);
  }

  it("is the loaded model when the open chat's local model is not the one loaded", async () => {
    expect(await newChatFrom(on(B), A_READY)).toEqual([A]);
    // Loading counts: the new chat can send as soon as the load ends.
    expect(await newChatFrom(on(B), runtime("starting", "/models/a.gguf"))).toEqual([A]);
  });

  it("is the open chat's model when that is the one loaded, or when no model is loaded", async () => {
    expect(await newChatFrom(on(A), A_READY)).toEqual([A]);
    expect(await newChatFrom(on(B), runtime("stopped", null))).toEqual([B]);
    expect(await newChatFrom(on(B), runtime("failed", "/models/a.gguf"))).toEqual([B]);
    expect(await newChatFrom(on(B), null)).toEqual([B]);
  });

  it("is the open chat's endpoint model whatever is loaded: an endpoint needs no load", async () => {
    expect(await newChatFrom(on("remote:1:m"), A_READY)).toEqual(["remote:1:m"]);
    expect(await newChatFrom(on("remote:1:m"), runtime("stopped", null))).toEqual(["remote:1:m"]);
  });

  it("with no chat open, or an open chat without a model, is the loaded model, else the most recent one that can be opened", async () => {
    const options: ModelOption[] = [
      { ref: "local:/models/old.gguf", label: "old.gguf", source: "local", contextLength: null, cantOpen: true },
      { ref: B, label: "b.gguf", source: "local", contextLength: null },
    ];
    expect(await newChatFrom(null, A_READY, options)).toEqual([A]);
    expect(await newChatFrom(on(null), A_READY, options)).toEqual([A]);
    expect(await newChatFrom(null, runtime("stopped", null), options)).toEqual([B]);
    expect(await newChatFrom(null, runtime("stopped", null))).toEqual([null]);
  });
});

// [0.0.5 memory] When a reply has to make room, the chat says what was done, in plain words.
describe("making room in a long chat", () => {
  beforeEach(async () => {
    useApp.setState({ activeChatId: 1, detail, generation: null, turnNotes: null, error: null, approvals: [] });
    void useApp.getState().send("hi", null);
    await flush();
  });

  it("names each stage once, and keeps the notes after the reply", async () => {
    const { compactionNote } = await import("./app");
    emit({ type: "compacted", stage: 1 });
    emit({ type: "compacted", stage: 2 });
    // A stage that runs again (several summaries, several steps shortened) is said once.
    emit({ type: "compacted", stage: 2 });
    emit({ type: "compacted", stage: 3 });
    emit({ type: "compacted", stage: 3 });
    const notes = [
      "Older tool results were shortened to make room.",
      "Earlier messages were summarised to make room.",
      "Older steps of this reply were shortened to make room.",
    ];
    expect(useApp.getState().generation!.notes).toEqual(notes);
    expect([1, 2, 3].map(compactionNote)).toEqual(notes);
    // A stage this version does not know still says something true.
    expect(compactionNote(9)).toBe("Earlier parts of this chat were shortened to make room.");
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(useApp.getState().turnNotes).toEqual({ chatId: 1, notes });
    finishSend();
  });

  it("replaces the note shown while summarising with what happened", async () => {
    const summarising = "Summarising earlier messages to make room.";
    const done = "Earlier messages were summarised to make room.";
    const failed = "Could not summarise earlier messages. The reply goes on, but this chat may run out of room soon.";
    emit({ type: "note", text: summarising });
    expect(useApp.getState().generation!.notes).toEqual([summarising]);
    emit({ type: "compacted", stage: 2 });
    expect(useApp.getState().generation!.notes).toEqual([done]);
    // A second summary in the same reply: shown while it is written, then said once.
    emit({ type: "note", text: summarising });
    expect(useApp.getState().generation!.notes).toEqual([done, summarising]);
    emit({ type: "compacted", stage: 2 });
    expect(useApp.getState().generation!.notes).toEqual([done]);
    // One that fails takes the place of its "Summarising" note too.
    emit({ type: "note", text: summarising });
    emit({ type: "note", text: failed });
    expect(useApp.getState().generation!.notes).toEqual([done, failed]);
    // Other notes and other stages leave it alone.
    emit({ type: "note", text: summarising });
    emit({ type: "compacted", stage: 1 });
    emit({ type: "note", text: "Not offered to the model: x." });
    expect(useApp.getState().generation!.notes).toEqual([
      done,
      failed,
      summarising,
      "Older tool results were shortened to make room.",
      "Not offered to the model: x.",
    ]);
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    finishSend();
  });

  it("shows a summary that failed as the loop words it, and the reply goes on", async () => {
    const failed = "Could not summarise earlier messages. The reply goes on, but this chat may run out of room soon.";
    emit({ type: "note", text: failed });
    emit({ type: "content", text: "Here is the answer." });
    const g = useApp.getState().generation!;
    expect(g.notes).toEqual([failed]);
    expect(g.text).toBe("Here is the answer.");
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(useApp.getState().turnNotes?.notes).toEqual([failed]);
    finishSend();
  });
});

// [0.5.0 A6] The chat list asks for as many chats as it shows (the 500 most recent to start),
// says how many there are in all, and loads 200 more when asked.
describe("how many chats the list holds", () => {
  const chat = (id: number) => ({ id, title: `Chat ${id}`, updatedAt: 0, snippet: null });

  beforeEach(() => {
    vi.mocked(ipc.listChats).mockReset();
    vi.mocked(ipc.listChats).mockResolvedValue([]);
    vi.mocked(ipc.countChats).mockReset();
    vi.mocked(ipc.countChats).mockResolvedValue(734);
    useApp.setState({ chats: [], search: "", chatLimit: 500, chatTotal: null, error: null });
  });

  it("starts with the 500 most recent chats, and asks how many there are in all", async () => {
    expect(useApp.getState().chatLimit).toBe(500);
    expect(useApp.getState().chatTotal).toBeNull();
    await useApp.getState().refreshChats();
    expect(ipc.listChats).toHaveBeenCalledWith(null, 500);
    expect(ipc.countChats).toHaveBeenCalledTimes(1);
    expect(useApp.getState().chatTotal).toBe(734);
  });

  it("loads 200 more chats when asked", async () => {
    await useApp.getState().loadOlderChats();
    expect(ipc.listChats).toHaveBeenLastCalledWith(null, 700);
    expect(useApp.getState().chatLimit).toBe(700);
    // Each press adds 200 more.
    await useApp.getState().loadOlderChats();
    expect(ipc.listChats).toHaveBeenLastCalledWith(null, 900);
    expect(useApp.getState().chatLimit).toBe(900);
  });

  it("shows what came back, and counts the chats again each time it reads the list", async () => {
    const some = [chat(1), chat(2)];
    vi.mocked(ipc.listChats).mockResolvedValue(some as never);
    await useApp.getState().loadOlderChats();
    expect(useApp.getState().chats).toEqual(some);
    vi.mocked(ipc.countChats).mockResolvedValue(735);
    await useApp.getState().refreshChats();
    expect(useApp.getState().chatTotal).toBe(735);
  });

  it("keeps the number it shows while a search is typed, and goes back to it when the search is cleared", async () => {
    await useApp.getState().loadOlderChats();
    useApp.getState().setSearch("ferry");
    await flush();
    // A search is asked with the text alone, as before: no limit rides with it.
    expect(ipc.listChats).toHaveBeenLastCalledWith("ferry");
    expect(useApp.getState().chatLimit).toBe(700);
    useApp.getState().setSearch("");
    await flush();
    expect(ipc.listChats).toHaveBeenLastCalledWith(null, 700);
    expect(useApp.getState().chatLimit).toBe(700);
  });

  it("still shows the chats when they cannot be counted, and says nothing of a total", async () => {
    vi.mocked(ipc.listChats).mockResolvedValue([chat(1)] as never);
    vi.mocked(ipc.countChats).mockRejectedValue({ code: "storage", message: "No.", nextStep: "", details: "" });
    useApp.setState({ chatTotal: 734 });
    await useApp.getState().refreshChats();
    expect(useApp.getState().chats).toEqual([chat(1)]);
    expect(useApp.getState().chatTotal).toBeNull();
    expect(useApp.getState().error).toBeNull();
  });

  it("keeps the number and the chats it showed when the older chats cannot be read, so the row can be tried again", async () => {
    const failure = { code: "storage", message: "The chats could not be read.", nextStep: "Try again.", details: "x" };
    const shown = [chat(1), chat(2)];
    useApp.setState({ chats: shown as never });
    vi.mocked(ipc.listChats).mockRejectedValue(failure);
    await expect(useApp.getState().loadOlderChats()).rejects.toEqual(failure);
    expect(useApp.getState().chatLimit).toBe(500);
    expect(useApp.getState().chats).toEqual(shown);
  });

  // The row at the list's end shows while the list is as long as the number it asks for. If that
  // number rose the moment the row was pressed, the list (still the old, shorter one) would not be
  // that long, and the row would leave the page until the answer came: a keyboard or screen-reader
  // user would lose the place the focus was in. So the number rises with the chats it asked for.
  it("raises the number only when the chats it asked for arrive", async () => {
    let answer: (rows: unknown[]) => void = () => undefined;
    vi.mocked(ipc.listChats).mockImplementation(
      () =>
        new Promise((resolve) => {
          answer = resolve as (rows: unknown[]) => void;
        }),
    );
    const shown = [chat(1), chat(2)];
    useApp.setState({ chats: shown as never });
    const pressed = useApp.getState().loadOlderChats();
    await flush();
    // It asks for 200 more, and the list and the number are as they were while it waits.
    expect(ipc.listChats).toHaveBeenLastCalledWith(null, 700);
    expect(useApp.getState().chatLimit).toBe(500);
    expect(useApp.getState().chats).toEqual(shown);
    answer([chat(1), chat(2), chat(3)]);
    await pressed;
    expect(useApp.getState().chatLimit).toBe(700);
    expect(useApp.getState().chats.map((c) => c.id)).toEqual([1, 2, 3]);
  });

  it("shows the newest answer when an older one arrives after it, and both presses ask for the same 200 more", async () => {
    // Two presses close together: the answers may come back in either order.
    const answers: Array<(rows: unknown[]) => void> = [];
    vi.mocked(ipc.listChats).mockImplementation(
      () =>
        new Promise((resolve) => {
          answers.push(resolve as (rows: unknown[]) => void);
        }),
    );
    const first = useApp.getState().loadOlderChats();
    const second = useApp.getState().loadOlderChats();
    await flush();
    // Neither has an answer yet, so the number is still 500, and both ask for 700: a double press
    // is one more 200, not two.
    expect(useApp.getState().chatLimit).toBe(500);
    expect(vi.mocked(ipc.listChats).mock.calls).toEqual([
      [null, 700],
      [null, 700],
    ]);
    answers[1]!([chat(1), chat(2), chat(3)]);
    await second;
    expect(useApp.getState().chatLimit).toBe(700);
    answers[0]!([chat(1)]);
    await first;
    expect(useApp.getState().chats.map((c) => c.id)).toEqual([1, 2, 3]);
    expect(useApp.getState().chatLimit).toBe(700);
  });

  it("leaves the number alone when a search is typed while the older chats load", async () => {
    // The search is the newer read, so it takes the place of the press that came before it.
    const answers: Array<(rows: unknown[]) => void> = [];
    vi.mocked(ipc.listChats).mockImplementation(
      () =>
        new Promise((resolve) => {
          answers.push(resolve as (rows: unknown[]) => void);
        }),
    );
    const pressed = useApp.getState().loadOlderChats();
    useApp.getState().setSearch("ferry");
    await flush();
    answers[1]!([chat(9)]);
    await vi.waitFor(() => expect(useApp.getState().chats.map((c) => c.id)).toEqual([9]));
    answers[0]!([chat(1), chat(2)]);
    await pressed;
    expect(useApp.getState().chats.map((c) => c.id)).toEqual([9]);
    expect(useApp.getState().chatLimit).toBe(500);
  });

  it("pins a chat and refreshes the list", async () => {
    vi.mocked(ipc.listChats).mockResolvedValue([
      { id: 4, title: "Pinned one", updatedAt: 10, snippet: null, pinnedAt: 100 },
    ]);
    vi.mocked(ipc.countChats).mockResolvedValue(1);
    await useApp.getState().setChatPinned(4, true);
    expect(ipc.setChatPinned).toHaveBeenCalledWith(4, true);
    expect(ipc.listChats).toHaveBeenCalled();
    expect(useApp.getState().chats[0]?.pinnedAt).toBe(100);
  });
});

describe("long chats incremental updates and RAF stream batching (0.6.5 D6.2)", () => {
  const msg = (id: number, parentId: number | null, role: "user" | "assistant", text: string) => ({
    id,
    parentId,
    role,
    text,
    reasoning: null,
    status: "complete" as const,
    modelRef: role === "assistant" ? "local:/m.gguf" : null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: null,
    error: null,
    createdAt: id,
    siblingIds: [id],
    imageIds: [],
    documents: [],
    toolCalls: [],
    toolResult: null,
  });

  beforeEach(() => {
    setStreamFrameSchedulerForTest(null);
    vi.mocked(ipc.getChat).mockClear();
    vi.mocked(ipc.getMessagesAfter).mockClear();
  });

  it("appends saved messages via getMessagesAfter without calling getChat", async () => {
    const initial: ChatDetail = {
      ...detail,
      chat: { ...detail.chat, leafMessageId: 10 },
      messages: [msg(10, null, "user", "hi")],
    };
    useApp.setState({ activeChatId: 1, detail: initial, generation: null, turnNotes: null, error: null, approvals: [] });
    vi.mocked(ipc.getMessagesAfter).mockResolvedValueOnce({
      messages: [msg(11, 10, "assistant", "step 1")],
      parentSiblingIds: [10],
    });
    void useApp.getState().send("hi", null);
    await flush();
    vi.mocked(ipc.getChat).mockClear();

    emit({ type: "messageSaved", messageId: 11, role: "assistant" });
    await flush();

    expect(ipc.getMessagesAfter).toHaveBeenCalledWith(1, 10);
    expect(ipc.getChat).not.toHaveBeenCalled();
    expect(useApp.getState().detail?.messages.map((m) => m.id)).toEqual([10, 11]);
    expect(useApp.getState().detail?.chat.leafMessageId).toBe(11);
    finishSend();
    await flush();
  });

  it("falls back to full getChat when getMessagesAfter reports pathChanged", async () => {
    const initial: ChatDetail = {
      ...detail,
      chat: { ...detail.chat, leafMessageId: 10 },
      messages: [msg(10, null, "user", "hi")],
    };
    const reloaded: ChatDetail = {
      ...detail,
      chat: { ...detail.chat, leafMessageId: 22 },
      messages: [msg(20, null, "user", "branch"), msg(22, 20, "assistant", "reloaded")],
    };
    useApp.setState({ activeChatId: 1, detail: initial, generation: null, turnNotes: null, error: null, approvals: [] });
    vi.mocked(ipc.getMessagesAfter).mockRejectedValueOnce({ code: "pathChanged", message: "branch changed" });
    vi.mocked(ipc.getChat).mockResolvedValueOnce(reloaded);
    void useApp.getState().send("hi", null);
    await flush();
    vi.mocked(ipc.getChat).mockClear();

    emit({ type: "messageSaved", messageId: 22, role: "assistant" });
    await flush();

    expect(ipc.getMessagesAfter).toHaveBeenCalledWith(1, 10);
    expect(ipc.getChat).toHaveBeenCalledWith(1);
    expect(useApp.getState().detail?.messages.map((m) => m.id)).toEqual([20, 22]);
    finishSend();
    await flush();
  });

  it("batches streamed content and reasoning once per animation frame in order and flushes before messageSaved", async () => {
    let nextId = 1;
    const frames = new Map<number, FrameRequestCallback>();
    setStreamFrameSchedulerForTest({
      request: (cb) => {
        const id = nextId++;
        frames.set(id, cb);
        return id;
      },
      cancel: (id) => {
        frames.delete(id);
      },
    });
    try {
      const initial: ChatDetail = {
        ...detail,
        chat: { ...detail.chat, leafMessageId: 10 },
        messages: [msg(10, null, "user", "hi")],
      };
      useApp.setState({ activeChatId: 1, detail: initial, generation: null, turnNotes: null, error: null, approvals: [] });
      void useApp.getState().send("hi", null);
      await flush();

      emit({ type: "reasoning", text: "One " });
      emit({ type: "reasoning", text: "two." });
      emit({ type: "content", text: "Hello" });
      emit({ type: "content", text: " world" });
      // Nothing applied yet until the frame fires, and only one frame was scheduled.
      expect(frames.size).toBe(1);
      expect(useApp.getState().generation?.text).toBe("");
      expect(useApp.getState().generation?.reasoning).toBe("");

      for (const [id, cb] of [...frames.entries()]) {
        frames.delete(id);
        cb(16);
      }
      expect(useApp.getState().generation?.reasoning).toBe("One two.");
      expect(useApp.getState().generation?.text).toBe("Hello world");

      // Further deltas buffered right before messageSaved are flushed cleanly without leaking after save.
      emit({ type: "content", text: "!" });
      expect(frames.size).toBe(1);
      emit({ type: "messageSaved", messageId: 11, role: "assistant" });
      expect(frames.size).toBe(0);
      expect(useApp.getState().generation?.text).toBe("");
      expect(useApp.getState().generation?.reasoning).toBe("");
      finishSend();
      await flush();
    } finally {
      setStreamFrameSchedulerForTest(null);
    }
  });
});
