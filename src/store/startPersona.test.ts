// [1.1.0 V6] Starting a persona: the chat, its words and its model (loaded when it is a local
// one that is not loaded, asking first when the model is in use), a model that is gone or cannot
// be opened, and a press too many.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ModelOption, RuntimeStatus, SavedPrompt } from "../lib/types";

const ipcMock = vi.hoisted(() => ({
  startChatWithPrompt: vi.fn(),
  listModelOptions: vi.fn(),
  modelBusy: vi.fn(),
  loadLocalModel: vi.fn(),
  setChatModel: vi.fn(),
}));
const confirmMock = vi.hoisted(() => ({ confirmBox: vi.fn() }));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("../lib/confirm", () => confirmMock);

const { startPersona } = await import("./startPersona");
const { useApp } = await import("./app");
const { useDrafts } = await import("./drafts");
const { useStudio } = await import("./studio");
const { PERSONA_WORDS } = await import("../lib/words");
const INITIAL = useApp.getState();

const LOADED = "local:/m/loaded.gguf";
const OTHER = "local:/m/other.gguf";

const option = (ref: string, more: Partial<ModelOption> = {}) =>
  ({ ref, label: ref, source: "local", contextLength: null, ...more }) as ModelOption;
/** The personas the app has stored, by id, and the models it lists. */
const stored = new Map<string, SavedPrompt>();
let listed: ModelOption[] = [];
const persona = (more: Partial<SavedPrompt> = {}): SavedPrompt => {
  const made: SavedPrompt = {
    id: "sp_1",
    name: "Reviewer",
    text: "Review this:",
    modelRef: OTHER,
    systemPrompt: "Be brief.",
    tools: null,
    ...more,
  };
  stored.set(made.id, made);
  return made;
};
/** The chat the app makes (`start_chat_in`): the persona's model while it is listed, else the
 *  fallback, never the gone model again. */
const appMakes = (chatId: number) => async (id: string, fallback: string | null) => {
  const own = stored.get(id)?.modelRef ?? null;
  const has = own !== null && listed.some((o) => o.ref === own);
  return { id: chatId, modelRef: has ? own : fallback === own ? null : fallback };
};

const pickModel = vi.fn<(ref: string, opts?: { onChatSet?: () => void }) => Promise<void>>(async () => undefined);
const draftText = (chatId: number) => useDrafts.getState().byChat[String(chatId)]?.text;
const later = () => new Promise((r) => setTimeout(r, 40));

beforeEach(() => {
  vi.clearAllMocks();
  pickModel.mockImplementation(async () => undefined);
  useDrafts.setState({ byChat: {} });
  stored.clear();
  listed = [option(LOADED), option(OTHER), option("provider:1:m", { source: "provider" })];
  ipcMock.listModelOptions.mockImplementation(async () => listed);
  ipcMock.startChatWithPrompt.mockImplementation(appMakes(9));
  useApp.setState({
    runtime: { state: "ready", modelPath: "/m/loaded.gguf" } as RuntimeStatus,
    detail: null,
    activeChatId: 3,
    error: null,
    refreshChats: async () => undefined,
    openChat: async (chatId) => useApp.setState({ activeChatId: chatId }),
    pickModel,
  });
});
afterEach(() => {
  useApp.setState(INITIAL, true);
  useStudio.setState({ view: "chat" });
});

describe("starting a persona", () => {
  it("makes the chat, writes the words in its box and opens it", async () => {
    await expect(startPersona(persona(), "Look at this")).resolves.toBe(9);
    // A persona without a model of its own starts with the one a new chat would take.
    expect(ipcMock.startChatWithPrompt).toHaveBeenCalledWith("sp_1", LOADED);
    expect(useApp.getState().activeChatId).toBe(9);
    expect(draftText(9)).toBe("Look at this");
  });

  it.each(["studio", "voice"] as const)("shows the chat when it is chosen in %s", async (view) => {
    useStudio.setState({ view });
    await startPersona(persona({ modelRef: null }), "w");
    expect(useStudio.getState().view).toBe("chat");
  });

  it("puts the keyboard in the message box", async () => {
    const focus = vi.fn();
    window.addEventListener("app:focus-input", focus);
    await startPersona(persona({ modelRef: null }), "w");
    await vi.waitFor(() => expect(focus).toHaveBeenCalled());
    window.removeEventListener("app:focus-input", focus);
  });

  it("loads a local model that is not the loaded one, in the new chat", async () => {
    const shown: (number | null)[] = [];
    pickModel.mockImplementation(async () => void shown.push(useApp.getState().activeChatId));
    await startPersona(persona(), "w");
    await vi.waitFor(() => expect(pickModel).toHaveBeenCalledWith(OTHER, expect.anything()));
    expect(shown).toEqual([9]);
  });

  it.each([
    ["the loaded model", LOADED],
    ["a model of an endpoint", "provider:1:m"],
    ["no model", null],
  ])("loads nothing for %s", async (_, modelRef) => {
    await startPersona(persona({ modelRef }), "w");
    await later();
    expect(pickModel).not.toHaveBeenCalled();
  });

  it("asks the app nothing about models when the persona names none", async () => {
    await startPersona(persona({ modelRef: null }), "w");
    expect(ipcMock.listModelOptions).not.toHaveBeenCalled();
  });

  it("keeps the new chat and its words when the question before a switch is cancelled", async () => {
    // The real pick: the model is in use, and the person cancels.
    useApp.setState({ pickModel: INITIAL.pickModel });
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0, pairedComputers: 0 });
    confirmMock.confirmBox.mockResolvedValue(false);
    await startPersona(persona(), "w");
    await vi.waitFor(() => expect(confirmMock.confirmBox).toHaveBeenCalled());
    await later();
    expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
    expect(ipcMock.setChatModel).not.toHaveBeenCalled();
    expect(useApp.getState().activeChatId).toBe(9);
    expect(draftText(9)).toBe("w");
  });

  describe("the keyboard once the question about the model is answered", () => {
    /** What the message box is asked for by a start whose pick ends with the keyboard on the page
     *  (where a dialog that closed can leave it) or on a control the person went to. */
    async function asked(where: "the page" | "another control") {
      const heard: unknown[] = [];
      const hear = (e: Event) => heard.push((e as CustomEvent).detail);
      window.addEventListener("app:focus-input", hear);
      const other = document.body.appendChild(document.createElement("button"));
      pickModel.mockImplementation(async (_, opts) => {
        await later();
        if (where === "another control") other.focus();
        opts?.onChatSet?.();
      });
      await startPersona(persona(), "w");
      await later();
      await later();
      window.removeEventListener("app:focus-input", hear);
      other.remove();
      return heard;
    }

    it("is asked back to the box when nothing has it, its caret left where it is", async () => {
      const [first, ...again] = await asked("the page");
      expect(first).toEqual({ caretAtEnd: true });
      expect(again.length).toBeGreaterThan(0);
      expect(again).toEqual(again.map(() => ({ caretAtEnd: false })));
    });

    it("stays on what the person went to meanwhile", async () => {
      expect(await asked("another control")).toEqual([{ caretAtEnd: true }]);
    });
  });

  it("opens the chat of a model this version cannot open, loads nothing and says so", async () => {
    listed = [option(OTHER, { cantOpen: true })];
    await expect(startPersona(persona(), "w")).resolves.toBe(9);
    await later();
    expect(pickModel).not.toHaveBeenCalled();
    expect(useApp.getState().error?.message).toBe(PERSONA_WORDS.modelCantOpen("Reviewer"));
    expect(draftText(9)).toBe("w");
  });

  // [1.1.0 V6] Whatever the persona says of tools: the app gives its chat exactly those.
  it.each([
    ["no choice of tools", null],
    ["all tools off", []],
    ["tools of its own", ["read_file"]],
  ])("opens the chat of a gone model's persona with %s, and says so", async (_, tools) => {
    listed = [option(LOADED)];
    await expect(startPersona(persona({ tools }), "w")).resolves.toBe(9);
    await later();
    // One call makes the chat with its instructions and tools: nothing is set on it afterwards.
    expect(ipcMock.startChatWithPrompt).toHaveBeenCalledExactlyOnceWith("sp_1", LOADED);
    expect(pickModel).not.toHaveBeenCalled();
    expect(useApp.getState().activeChatId).toBe(9);
    expect(draftText(9)).toBe("w");
    expect(useApp.getState().error?.message).toBe(PERSONA_WORDS.modelGone("Reviewer"));
  });

  it.each([
    ["the open chat still names", { detail: { chat: { id: 3, modelRef: OTHER } } as never }],
    ["the old list still has first", { modelOptions: [option(OTHER), option(LOADED)] }],
  ])("does not offer the gone model that %s", async (_, state) => {
    useApp.setState({ runtime: null, ...state });
    listed = [option(LOADED)];
    await startPersona(persona({ tools: [] }), "w");
    expect(ipcMock.startChatWithPrompt).toHaveBeenCalledExactlyOnceWith("sp_1", LOADED);
  });

  it("opens the chat without a model, and says so, when there is no other to take", async () => {
    useApp.setState({ runtime: null, detail: { chat: { id: 3, modelRef: OTHER } } as never });
    listed = [];
    await expect(startPersona(persona({ tools: [] }), "w")).resolves.toBe(9);
    await later();
    expect(ipcMock.startChatWithPrompt).toHaveBeenCalledExactlyOnceWith("sp_1", null);
    expect(pickModel).not.toHaveBeenCalled();
    expect(useApp.getState().activeChatId).toBe(9);
    expect(useApp.getState().error?.message).toBe(PERSONA_WORDS.modelGone("Reviewer"));
  });

  describe("when the list of models cannot be read here", () => {
    beforeEach(() => void ipcMock.listModelOptions.mockRejectedValue(new Error("no list")));

    it("starts the persona on its own model as usual", async () => {
      await expect(startPersona(persona(), "w")).resolves.toBe(9);
      await vi.waitFor(() => expect(pickModel).toHaveBeenCalledWith(OTHER, expect.anything()));
      expect(useApp.getState().error).toBeNull();
    });

    it("still says that the model is gone when the app found so", async () => {
      useApp.setState({ runtime: null, detail: { chat: { id: 3, modelRef: OTHER } } as never, modelOptions: [option(OTHER), option(LOADED)] });
      listed = [option(LOADED)];
      await startPersona(persona({ tools: [] }), "w");
      await later();
      expect(ipcMock.startChatWithPrompt).toHaveBeenCalledExactlyOnceWith("sp_1", LOADED);
      expect(pickModel).not.toHaveBeenCalled();
      expect(useApp.getState().error?.message).toBe(PERSONA_WORDS.modelGone("Reviewer"));
    });
  });

  it("makes one chat for two presses at once, and another for a later one", async () => {
    await expect(Promise.all([startPersona(persona(), "w"), startPersona(persona(), "w")])).resolves.toEqual([9, 9]);
    expect(ipcMock.startChatWithPrompt).toHaveBeenCalledTimes(1);
    await startPersona(persona(), "w");
    expect(ipcMock.startChatWithPrompt).toHaveBeenCalledTimes(2);
  });

  it.each(["its model is looked up", "it is made"])("leaves the screen to a chat opened while %s", async (when) => {
    const openAnother = () => useApp.setState({ activeChatId: 5 });
    if (when === "it is made") ipcMock.startChatWithPrompt.mockImplementation(async () => (openAnother(), { id: 9, modelRef: OTHER }));
    else ipcMock.listModelOptions.mockImplementation(async () => (openAnother(), listed));
    await expect(startPersona(persona(), "w")).resolves.toBe(9);
    await later();
    expect(useApp.getState().activeChatId).toBe(5);
    expect(draftText(9)).toBe("w");
    expect(pickModel).not.toHaveBeenCalled();
  });

  it("shows the persona chosen last when two are being started", async () => {
    ipcMock.startChatWithPrompt.mockImplementation((id, fallback) => appMakes(id === "sp_1" ? 9 : 10)(id, fallback));
    await Promise.all([
      startPersona(persona({ modelRef: null }), "one"),
      startPersona(persona({ id: "sp_2", modelRef: null }), "two"),
    ]);
    expect(useApp.getState().activeChatId).toBe(10);
    expect([draftText(9), draftText(10)]).toEqual(["one", "two"]);
  });

  it("loads nothing when another chat was opened meanwhile", async () => {
    useApp.setState({ openChat: async () => undefined });
    await startPersona(persona(), "w");
    await later();
    expect(pickModel).not.toHaveBeenCalled();
    expect(draftText(9)).toBe("w");
  });
});
