// [0.0.7 P6] The app's own listeners: stopped even when they start after the window's effects
// were cleaned up, the chat whose reply runs read at start (a window that reloaded while a
// reply ran hears nothing more from it), and Esc stops the open chat's reply only.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { StrictMode } from "react";
import type { ApprovalRequest } from "./lib/types";
import type { Run } from "./components/studio/types";
import { RUN } from "./components/studio/fixtures/models";

type Started = { unlisten: ReturnType<typeof vi.fn>; ready: () => void; handler: (payload: unknown) => void };

const listeners = vi.hoisted(() => {
  const byName = new Map<string, Started[]>();
  return {
    byName,
    delayed: true,
    /** What the app sends: each listener of `name` hears it. */
    emit: (name: string, payload?: unknown) => (byName.get(name) ?? []).forEach((s) => s.handler(payload)),
  };
});

const ipcMock = vi.hoisted(() => {
  /** A listener that starts when the test says so, as Tauri's `listen` does (asynchronously). */
  const delayed = (name: string) =>
    vi.fn(
      (handler: (payload: unknown) => void) =>
        new Promise<() => void>((resolve) => {
          const unlisten = vi.fn();
          const list = listeners.byName.get(name) ?? [];
          list.push({ unlisten, handler, ready: () => resolve(unlisten) });
          listeners.byName.set(name, list);
          if (!listeners.delayed) resolve(unlisten);
        }),
    );
  return {
    isTauri: () => true,
    onApprovalRequest: delayed("approval-request"),
    onApprovalClosed: delayed("approval-closed"),
    onRuntimeStatus: delayed("runtime-status"),
    onTurnRunning: delayed("turn-running"),
    onStopRequested: delayed("stop-requested"),
    onToolsRefusalChanged: delayed("tools-refusal-changed"),
    onConnectStatus: delayed("connect:status"),
    onConnectPairRequest: delayed("connect:pair-request"),
    onConnectPairResult: delayed("connect:pair-result"),
    onConnectNotice: delayed("connect:notice"),
    onProjectsChanged: delayed("projects-changed"),
    onOpenChat: delayed("open-chat"),
    onSchedulesChanged: delayed("schedules-changed"),
    onHandsFreeState: delayed("handsfree-state"),
    onHandsFreeOpenMain: delayed("handsfree-open-main"),
    listProjects: vi.fn(async () => []),
    connectStatus: vi.fn(async () => null),
    runningTurn: vi.fn(async () => null as number | null),
    toolsRefusedModels: vi.fn(async () => [] as string[]),
    pendingApprovals: vi.fn(async (): Promise<ApprovalRequest[]> => []),
    runtimeStatus: vi.fn(async () => null),
    listChats: vi.fn(async () => []),
    listModelOptions: vi.fn(async () => []),
    firstRunInfo: vi.fn(async () => ({ done: true })),
    getChat: vi.fn(async () => {
      throw new Error("no chat");
    }),
    stopGeneration: vi.fn<(chatId?: number | null) => Promise<void>>(async () => undefined),
  };
});
vi.mock("./lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./components/Sidebar", () => ({ Sidebar: () => <nav data-testid="chat-list" /> }));
// The chat's top bar offers Show chats while the chat list is folded (Task WW5, Q-1).
vi.mock("./components/ChatView", () => ({
  ChatView: (p: { chatListFolded?: boolean; onShowChatList?: () => void; showingClosesPanel?: boolean }) => (
    <div data-testid="chat-view" data-closes-panel={String(Boolean(p.showingClosesPanel))}>
      {p.chatListFolded && (
        <button type="button" onClick={p.onShowChatList}>
          Show chats
        </button>
      )}
    </div>
  ),
}));
vi.mock("./components/Workbench", () => ({ Workbench: () => null }));
vi.mock("./components/studio/StudioView", () => ({ StudioView: () => <div data-testid="studio-view" /> }));
// Every Studio command and event wrapper, mocked as it is.
vi.mock("./components/studio/api");
vi.mock("./components/voice/VoiceView", () => ({ VoiceView: () => <div data-testid="voice-view" /> }));
// Every Voice command and event wrapper too.
vi.mock("./components/voice/api");
vi.mock("./lib/dictate/api");
/** What App last gave the Settings dialog. */
const settings = vi.hoisted(() => ({ open: false, onOpenChange: null as ((open: boolean) => void) | null }));
vi.mock("./components/SettingsDialog", () => ({
  SettingsDialog: (props: { open: boolean; onOpenChange: (open: boolean) => void }) => {
    settings.open = props.open;
    settings.onOpenChange = props.onOpenChange;
    return null;
  },
}));
vi.mock("./components/ModelsDialog", () => ({ ModelsDialog: () => null }));
vi.mock("./components/FirstRun", () => ({ FirstRun: () => null }));
vi.mock("./components/ShortcutsDialog", () => ({ ShortcutsDialog: () => null }));
vi.mock("./components/AppNotices", () => ({ AppNotices: () => null }));

const { default: App } = await import("./App");
const { useApp } = await import("./store/app");
const { useConnect } = await import("./store/connect");
const { useStudio } = await import("./store/studio");
const studioApi = await import("./components/studio/api");
const voiceApi = await import("./components/voice/api");
const dictateApi = await import("./lib/dictate/api");
const { useVoice } = await import("./store/voice");

const NAMES = [
  "approval-request",
  "approval-closed",
  "runtime-status",
  "turn-running",
  "tools-refusal-changed",
  "connect:status",
  "connect:pair-request",
  "connect:pair-result",
  "connect:notice",
  "projects-changed",
  "open-chat",
  "schedules-changed",
];

async function flush() {
  for (let i = 0; i < 5; i++) await Promise.resolve();
}

function started(name: string): Started[] {
  return listeners.byName.get(name) ?? [];
}

beforeEach(() => {
  vi.clearAllMocks();
  listeners.byName.clear();
  listeners.delayed = true;
  useApp.setState({ activeChatId: null, detail: null, generation: null, runningTurn: null, approvals: [], toolsRefused: [] });
  useConnect.setState({ status: null, loading: false, pairDialogOpen: false, pairRequest: null, pairResult: null, stoppedBanner: false, notice: null });
  useStudio.setState({ view: "chat", tab: "image", live: {}, readyNotice: null });
  useVoice.setState({ getModelsOpen: false });
  // The automock answers undefined, which is no list of runs.
  vi.mocked(studioApi.studioLive).mockResolvedValue([]);
  // App listens for the quit question while a local job works (QuitWhileMaking).
  vi.mocked(studioApi.onQuitRequested).mockResolvedValue(() => {});
  // App follows Voice's events (Task WW3, R3-26) and audiobooks/transcripts (0.7.0).
  vi.mocked(voiceApi.onVoiceEngine).mockResolvedValue(() => {});
  vi.mocked(voiceApi.onVoiceClip).mockResolvedValue(() => {});
  vi.mocked(voiceApi.onVoiceModelsChanged).mockResolvedValue(() => {});
  vi.mocked(voiceApi.onVoiceBook).mockResolvedValue(() => {});
  vi.mocked(dictateApi.onDictateQuitRequested).mockResolvedValue(() => {});
});
afterEach(cleanup);

/** A reply being written in chat `chatId`. */
const turn = (chatId: number) => ({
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
});

/** The app, with its listeners started. */
async function renderApp() {
  listeners.delayed = false;
  await act(async () => {
    render(<App />);
    await flush();
  });
}

describe("the app's listeners (0.0.7 P6)", () => {
  it("stops each listener that starts after its effect was cleaned up, and keeps the newest", async () => {
    render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
    // Development mode runs every effect, cleans it up and runs it again, before any
    // listener has started.
    for (const name of NAMES) expect(started(name).length, name).toBe(2);
    await act(async () => {
      for (const name of NAMES) for (const s of started(name)) s.ready();
      await flush();
    });
    for (const name of NAMES) {
      const [first, second] = started(name);
      expect(first!.unlisten, name).toHaveBeenCalledTimes(1);
      expect(second!.unlisten, name).not.toHaveBeenCalled();
    }
    cleanup();
    for (const name of NAMES) expect(started(name)[1]!.unlisten, name).toHaveBeenCalledTimes(1);
  });
});

// [0.5.0 A7] Which models' servers turned the tools of connected servers down: read at start (a
// window that reloaded after a reply found one missed what was said before), then followed.
describe("the models whose server turned the tools down", () => {
  it("are read at start and followed, so the chat on one of them can say so", async () => {
    ipcMock.toolsRefusedModels.mockResolvedValueOnce(["remote:3:llama3.2"]);
    await renderApp();
    expect(ipcMock.toolsRefusedModels).toHaveBeenCalledTimes(1);
    expect(useApp.getState().toolsRefused).toEqual(["remote:3:llama3.2"]);
    await act(async () => started("tools-refusal-changed")[0]!.handler([]));
    expect(useApp.getState().toolsRefused).toEqual([]);
    await act(async () => started("tools-refusal-changed")[0]!.handler(["remote:4:qwen3"]));
    expect(useApp.getState().toolsRefused).toEqual(["remote:4:qwen3"]);
  });
});

describe("the chat whose reply runs", () => {
  it("is read at start, so a window that reloaded while a reply ran knows of it", async () => {
    listeners.delayed = false;
    ipcMock.runningTurn.mockResolvedValueOnce(3);
    await act(async () => {
      render(<App />);
      await flush();
    });
    expect(useApp.getState().runningTurn).toBe(3);
    // The app says when it ends, and when another one starts.
    await act(async () => started("turn-running")[0]!.handler(null));
    expect(useApp.getState().runningTurn).toBeNull();
    await act(async () => started("turn-running")[0]!.handler(5));
    expect(useApp.getState().runningTurn).toBe(5);
  });

  it("follows what the app says over an older answer to the read at start", async () => {
    let answer: (chatId: number | null) => void = () => undefined;
    ipcMock.runningTurn.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    render(<App />);
    await act(async () => {
      started("turn-running")[0]!.ready();
      await flush();
    });
    await act(async () => started("turn-running")[0]!.handler(null));
    await act(async () => {
      answer(3);
      await flush();
    });
    expect(useApp.getState().runningTurn).toBeNull();
  });
});

describe("approval cards waiting when the window loads (0.0.7 P6)", () => {
  const card = (id: string, chatId = 2): ApprovalRequest => ({
    id,
    chatId,
    callId: `call-${id}`,
    server: "builtin",
    tool: "run_command",
    summary: "Run a command",
    preview: "ls",
    card: "onceOnly",
    reason: "normal",
    keepAsking: null,
  });

  it("are read once both listeners started, so a reply that waits for one can go on", async () => {
    ipcMock.pendingApprovals.mockResolvedValueOnce([card("a"), card("b", 3)]);
    render(<App />);
    await act(async () => {
      started("approval-request")[0]!.ready();
      await flush();
    });
    expect(ipcMock.pendingApprovals).not.toHaveBeenCalled();
    await act(async () => {
      started("approval-closed")[0]!.ready();
      await flush();
      await flush();
    });
    expect(ipcMock.pendingApprovals).toHaveBeenCalledTimes(1);
    expect(useApp.getState().approvals.map((a) => a.id)).toEqual(["a", "b"]);
  });

  it("keeps a card closed while the answer was on its way, and adds none twice", async () => {
    let answer: (cards: ApprovalRequest[]) => void = () => undefined;
    ipcMock.pendingApprovals.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    listeners.delayed = false;
    await act(async () => {
      render(<App />);
      await flush();
    });
    expect(ipcMock.pendingApprovals).toHaveBeenCalledTimes(1);
    // While the answer is on its way, card b arrives by its event and card a is answered.
    await act(async () => started("approval-request")[0]!.handler(card("b", 3)));
    await act(async () => started("approval-closed")[0]!.handler("a"));
    await act(async () => {
      answer([card("a"), card("b", 3), card("c")]);
      await flush();
    });
    expect(useApp.getState().approvals.map((a) => a.id)).toEqual(["b", "c"]);
  });
});

describe("Esc", () => {
  it("stops the open chat's reply, never another chat's", async () => {
    listeners.delayed = false;
    await act(async () => {
      render(<App />);
      await flush();
    });
    useApp.setState({ activeChatId: 2, generation: turn(1) });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(ipcMock.stopGeneration).not.toHaveBeenCalled();
    useApp.setState({ activeChatId: 1 });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1);
    // Also a reply this window did not start.
    ipcMock.stopGeneration.mockClear();
    useApp.setState({ activeChatId: 4, generation: null, runningTurn: 4 });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(4);
  });

  it("that closes a dialog leaves the reply being written alone", async () => {
    let asked: (() => void) | null = null;
    vi.mocked(studioApi.onQuitRequested).mockImplementation(async (handler) => {
      asked = handler;
      return () => {};
    });
    await renderApp();
    useApp.setState({ activeChatId: 1, generation: turn(1) });
    act(() => asked!());
    screen.getByText(/Quitting stops it/);
    // Pressed in the dialog: Radix closes it on the document, and the key goes on to the window.
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    expect(screen.queryByText(/Quitting stops it/)).toBeNull();
    expect(ipcMock.stopGeneration).not.toHaveBeenCalled();
    // With no dialog open, Esc stops the reply.
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1);
  });
});

// 0.1.0 Studio: a view beside the chat, which keeps running (and keeps its draft) while
// Studio is shown. Esc never cancels a Studio job, and the stop hotkey stops chat turns only.
describe("Studio", () => {
  function run(patch: Partial<Run>): Run {
    return { ...RUN, ...patch };
  }

  it("reads the runs still working at start, without a warning", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    try {
      await renderApp();
      await act(flush);
      expect(studioApi.studioLive).toHaveBeenCalledTimes(1);
      expect(warn).not.toHaveBeenCalled();
    } finally {
      warn.mockRestore();
    }
  });

  it("Ctrl+G opens Studio and Esc there stops nothing", async () => {
    await renderApp();
    useApp.setState({ activeChatId: 1, generation: turn(1) }); // Esc would stop this reply in the chat view
    fireEvent.keyDown(window, { key: "g", ctrlKey: true });
    expect(useStudio.getState().view).toBe("studio");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(ipcMock.stopGeneration).not.toHaveBeenCalled();
    act(() => useStudio.getState().showChat());
    fireEvent.keyDown(window, { key: "Escape" });
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1); // the seed was live
  });

  it("opening Studio by its key or from elsewhere puts the cursor in its prompt", async () => {
    await renderApp();
    const frame = () => act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
    // A frame asked for by a test before has run.
    await frame();
    const focused = vi.fn();
    window.addEventListener("app:focus-studio-prompt", focused);
    try {
      fireEvent.keyDown(window, { key: "g", ctrlKey: true });
      await frame();
      expect(focused).toHaveBeenCalledTimes(1);
      act(() => useStudio.getState().showChat());
      act(() => {
        window.dispatchEvent(new CustomEvent("app:open-studio", { detail: "video" }));
      });
      await frame();
      expect(focused).toHaveBeenCalledTimes(2);
    } finally {
      window.removeEventListener("app:focus-studio-prompt", focused);
    }
  });

  it("Studio's top bar shows or hides the chat list, as Ctrl+B does", async () => {
    await renderApp();
    screen.getByTestId("chat-list");
    act(() => {
      window.dispatchEvent(new Event("app:toggle-sidebar"));
    });
    expect(screen.queryByTestId("chat-list")).toBeNull();
    act(() => {
      window.dispatchEvent(new Event("app:toggle-sidebar"));
    });
    screen.getByTestId("chat-list");
  });

  // WW2 R2-20: Ctrl/⌘ K with the list hidden by Ctrl/⌘ B once moved the focus nowhere.
  it("Ctrl+K shows the hidden chat list, then asks its search to take the focus", async () => {
    await renderApp();
    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(screen.queryByTestId("chat-list")).toBeNull();
    // Whether the list was there each time its search was asked to take the focus.
    const asked: boolean[] = [];
    const onAsk = () => asked.push(screen.queryByTestId("chat-list") !== null);
    window.addEventListener("app:focus-search", onAsk);
    try {
      fireEvent.keyDown(window, { key: "k", ctrlKey: true });
      screen.getByTestId("chat-list");
      expect(asked).toEqual([true]);
      // Shown already: asked once more, at once.
      fireEvent.keyDown(window, { key: "k", metaKey: true });
      expect(asked).toEqual([true, true]);
    } finally {
      window.removeEventListener("app:focus-search", onAsk);
    }
  });

  // Task WW4 (P-5): with the chat list and the Panel both open in a small window, the chat's
  // column was about 130 px wide, and no tool card fitted.
  describe("the chat list beside the Panel (Task WW4, P-5)", () => {
    const wide = window.innerWidth;
    const at = (width: number) => Object.defineProperty(window, "innerWidth", { value: width, configurable: true, writable: true });
    const openPanel = () => act(() => useApp.getState().openWorkbench("artifacts"));
    const closePanel = () => act(() => useApp.getState().closeWorkbench());
    const panelIsOpen = () => useApp.getState().workbench.open;
    beforeEach(() => {
      useApp.setState({ activeChatId: 1, workbench: { open: false, tab: "artifacts" } });
    });
    afterEach(() => {
      at(wide);
      useApp.setState({ activeChatId: null, workbench: { open: false, tab: "artifacts" } });
    });

    it("folds away as Ctrl+B folds it when the Panel opens in a window too narrow for both and a 360 px column, and comes back when it closes", async () => {
      at(1024);
      await renderApp();
      screen.getByTestId("chat-list");
      openPanel();
      expect(screen.queryByTestId("chat-list")).toBeNull();
      closePanel();
      screen.getByTestId("chat-list");
    });

    it("stays where there is room for it, the Panel and a 360 px column", async () => {
      at(1200);
      await renderApp();
      openPanel();
      screen.getByTestId("chat-list");
      closePanel();
      screen.getByTestId("chat-list");
    });

    it("stays folded when the Panel closes if the person folded it themselves meanwhile, and Ctrl+K still shows it", async () => {
      at(1024);
      await renderApp();
      openPanel();
      expect(screen.queryByTestId("chat-list")).toBeNull();
      // Ctrl+K shows it (WW2); in this narrow window the Panel gives it its place (Task WW6, R-1).
      fireEvent.keyDown(window, { key: "k", ctrlKey: true });
      screen.getByTestId("chat-list");
      expect(panelIsOpen()).toBe(false);
      // A list the person folded before the Panel opened stays folded when it closes.
      fireEvent.keyDown(window, { key: "b", ctrlKey: true });
      expect(screen.queryByTestId("chat-list")).toBeNull();
      openPanel();
      closePanel();
      expect(screen.queryByTestId("chat-list")).toBeNull();
      // Where there is room for all three, a list the person folds beside the Panel stays folded
      // when it closes too.
      at(1200);
      fireEvent.keyDown(window, { key: "b", ctrlKey: true });
      openPanel();
      screen.getByTestId("chat-list");
      fireEvent.keyDown(window, { key: "b", ctrlKey: true });
      expect(screen.queryByTestId("chat-list")).toBeNull();
      expect(panelIsOpen()).toBe(true);
      closePanel();
      expect(screen.queryByTestId("chat-list")).toBeNull();
    });

    it("comes back when the chat gives way to Studio, where there is no Panel, and folds again back in the chat", async () => {
      at(1024);
      await renderApp();
      openPanel();
      expect(screen.queryByTestId("chat-list")).toBeNull();
      act(() => useStudio.getState().showStudio());
      screen.getByTestId("chat-list");
      act(() => useStudio.getState().showChat());
      expect(screen.queryByTestId("chat-list")).toBeNull();
    });

    // Task WW5 (Q-1): nothing on screen brought a folded list back, so a person who uses only the
    // mouse was stuck without their chats.
    it("is offered back by the chat's Show chats whenever it is folded, which shows it as Ctrl+B does, also where the Panel folded it (Task WW5, Q-1)", async () => {
      at(1024);
      await renderApp();
      const showChats = () => screen.queryByRole("button", { name: "Show chats" });
      expect(showChats()).toBeNull();
      // Folded by the person.
      fireEvent.keyDown(window, { key: "b", ctrlKey: true });
      expect(screen.queryByTestId("chat-list")).toBeNull();
      // The list's search takes the keyboard's place once the list is there, as after Ctrl+K: the
      // button goes away with it.
      const asked: boolean[] = [];
      const onAsk = () => asked.push(screen.queryByTestId("chat-list") !== null);
      window.addEventListener("app:focus-search", onAsk);
      try {
        fireEvent.click(showChats()!);
        screen.getByTestId("chat-list");
        expect(showChats()).toBeNull();
        expect(asked).toEqual([true]);
        // Folded by the Panel in this narrow window: Show chats shows it, and the Panel gives it its
        // place (Task WW6, R-1).
        openPanel();
        expect(screen.queryByTestId("chat-list")).toBeNull();
        fireEvent.click(showChats()!);
        screen.getByTestId("chat-list");
        expect(panelIsOpen()).toBe(false);
        expect(asked).toEqual([true, true]);
        expect(showChats()).toBeNull();
      } finally {
        window.removeEventListener("app:focus-search", onAsk);
      }
    });

    it("B21.1: tells the chat when showing the list would close the Panel", async () => {
      at(1024);
      await renderApp();
      const chat = () => screen.getByTestId("chat-view");
      expect(chat().getAttribute("data-closes-panel")).toBe("false");
      openPanel();
      expect(chat().getAttribute("data-closes-panel")).toBe("true");
      // Widening enough for list + Panel + 360 px column updates listBeside even while list is folded.
      at(1300);
      fireEvent(window, new Event("resize"));
      expect(chat().getAttribute("data-closes-panel")).toBe("false");
      // Narrowing again warns once more.
      at(900);
      fireEvent(window, new Event("resize"));
      expect(chat().getAttribute("data-closes-panel")).toBe("true");
      closePanel();
      expect(chat().getAttribute("data-closes-panel")).toBe("false");
    });

    // Task WW6 (R-1): Show chats (or Ctrl/⌘ B or K) beside the open Panel in a 720 px window
    // squeezed the chat's column back to about 120 px: its header wrapped into three rows and the
    // message box's words broke mid-word.
    describe("and the Panel take turns where the window cannot hold both and a 360 px column (Task WW6, R-1)", () => {
      const listShown = () => screen.queryByTestId("chat-list") !== null;
      const ways: [string, () => void][] = [
        ["Show chats", () => fireEvent.click(screen.getByRole("button", { name: "Show chats" }))],
        ["Ctrl+B", () => fireEvent.keyDown(window, { key: "b", ctrlKey: true })],
        ["Ctrl+K", () => fireEvent.keyDown(window, { key: "k", ctrlKey: true })],
        ["Cmd+K", () => fireEvent.keyDown(window, { key: "k", metaKey: true })],
      ];
      for (const width of [720, 1024]) {
        for (const [way, show] of ways) {
          it(`at ${width} px, showing the list with ${way} closes the Panel, and opening the Panel again folds the list and shows what it showed`, async () => {
            at(width);
            await renderApp();
            act(() => useApp.getState().openWorkbench("sources"));
            expect(listShown()).toBe(false);
            show();
            expect(listShown()).toBe(true);
            expect(panelIsOpen()).toBe(false);
            // The header's Panel button opens it on the tab it showed.
            act(() => useApp.getState().openWorkbench());
            expect(listShown()).toBe(false);
            expect(useApp.getState().workbench).toEqual({ open: true, tab: "sources" });
            // Closing it brings the list back: the app folded it.
            closePanel();
            expect(listShown()).toBe(true);
          });
        }
      }

      it("Ctrl+B that closes the Panel sends the keyboard to the message box if it was in the Panel, and leaves it where it was else", async () => {
        at(720);
        await renderApp();
        const frame = () => act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
        await frame();
        const toInput = vi.fn();
        window.addEventListener("app:focus-input", toInput);
        const box = document.createElement("textarea");
        document.body.appendChild(box);
        try {
          // The keyboard was in the Panel, which went with it: the page has it now.
          openPanel();
          (document.activeElement as HTMLElement | null)?.blur();
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          expect(panelIsOpen()).toBe(false);
          await frame();
          expect(toInput).toHaveBeenCalledTimes(1);
          // The keyboard in the message box: it stays there.
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          openPanel();
          box.focus();
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          expect(panelIsOpen()).toBe(false);
          await frame();
          expect(toInput).toHaveBeenCalledTimes(1);
          expect(document.activeElement).toBe(box);
        } finally {
          window.removeEventListener("app:focus-input", toInput);
          box.remove();
        }
      });

      it("in a window wide enough for all three nothing changes: the list folds and shows beside the open Panel", async () => {
        at(1200);
        await renderApp();
        openPanel();
        expect(listShown()).toBe(true);
        for (const [, show] of ways) {
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          expect(listShown()).toBe(false);
          show();
          expect(listShown()).toBe(true);
          expect(panelIsOpen()).toBe(true);
        }
      });

      it("folding the list never closes the Panel, and the list shown without a Panel closes nothing", async () => {
        at(1024);
        await renderApp();
        // No Panel: Ctrl+B folds and shows the list alone.
        fireEvent.keyDown(window, { key: "b", ctrlKey: true });
        fireEvent.keyDown(window, { key: "b", ctrlKey: true });
        expect(listShown()).toBe(true);
        expect(panelIsOpen()).toBe(false);
        // Ctrl+K with the list shown and no Panel only puts the keyboard in its search.
        fireEvent.keyDown(window, { key: "k", ctrlKey: true });
        expect(listShown()).toBe(true);
        // The person folds the list, then opens the Panel: both stay as they are.
        fireEvent.keyDown(window, { key: "b", ctrlKey: true });
        openPanel();
        expect(listShown()).toBe(false);
        expect(panelIsOpen()).toBe(true);
      });

      it("Studio's and Voice's top bars show the list there without closing the Panel, which folds the list again back in the chat", async () => {
        at(1024);
        await renderApp();
        openPanel();
        expect(listShown()).toBe(false);
        // Studio has no Panel: the list comes back there (WW4); the person folds and shows it.
        act(() => useStudio.getState().showStudio());
        expect(listShown()).toBe(true);
        act(() => {
          window.dispatchEvent(new Event("app:toggle-sidebar"));
        });
        act(() => {
          window.dispatchEvent(new Event("app:toggle-sidebar"));
        });
        expect(listShown()).toBe(true);
        expect(panelIsOpen()).toBe(true);
        // Back in the chat, the Panel shows again and takes its turn.
        act(() => useStudio.getState().showChat());
        expect(panelIsOpen()).toBe(true);
        expect(listShown()).toBe(false);
        // A list the person folded in Studio stays folded in the chat and when the Panel closes.
        act(() => useStudio.getState().showStudio());
        act(() => {
          window.dispatchEvent(new Event("app:toggle-sidebar"));
        });
        act(() => useStudio.getState().showChat());
        expect(listShown()).toBe(false);
        closePanel();
        expect(listShown()).toBe(false);
      });
    });

    // Task WW5 (Q-2): the width was read only when the Panel opened, so a window made narrower
    // with the Panel open squeezed the chat's column again.
    describe("as the window is resized while the Panel is open (Task WW5, Q-2)", () => {
      /** The window is made `width` wide, as a person drags its edge: a resize event. */
      const resize = (width: number) =>
        act(() => {
          at(width);
          window.dispatchEvent(new Event("resize"));
        });
      const wait = (ms: number) => act(() => vi.advanceTimersByTime(ms));
      beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] }));
      afterEach(() => vi.useRealTimers());

      it("folds the list once the size settles where the chat's column would fall under 360 px, never shows it again on a resize, and brings it back when the Panel closes", async () => {
        at(1280);
        await renderApp();
        openPanel();
        screen.getByTestId("chat-list");
        // Dragged narrower: nothing moves on every step, only once the size settles.
        resize(1100);
        wait(50);
        resize(900);
        wait(50);
        resize(720);
        screen.getByTestId("chat-list");
        wait(400);
        expect(screen.queryByTestId("chat-list")).toBeNull();
        // Wide again: the list stays folded (a resize never shows it); Show chats is there.
        resize(1400);
        wait(400);
        expect(screen.queryByTestId("chat-list")).toBeNull();
        screen.getByRole("button", { name: "Show chats" });
        closePanel();
        screen.getByTestId("chat-list");
      });

      it("leaves the list where there is still room beside the Panel", async () => {
        at(1400);
        await renderApp();
        openPanel();
        resize(1200);
        wait(400);
        screen.getByTestId("chat-list");
        closePanel();
        resize(720);
        wait(400);
        // B1.2: under 800 px the app folds a list it placed, Panel or not.
        expect(screen.queryByTestId("chat-list")).toBeNull();
      });

      // Task WW6 (R-1, fix round 1): a list the person showed beside the Panel in a wide window
      // was never folded again, so a window then made narrow showed all three, the chat's column
      // squeezed to about 120 px. The list the person put there stays; the Panel gives way.
      it("never folds a list the person showed while the Panel was open (Show chats, Ctrl+B or Ctrl+K): a window then made too narrow for all three closes the Panel, which opens again on its tab", async () => {
        at(1280);
        await renderApp();
        const listShown = () => screen.queryByTestId("chat-list") !== null;
        const shows = [
          () => fireEvent.keyDown(window, { key: "b", ctrlKey: true }),
          () => fireEvent.click(screen.getByRole("button", { name: "Show chats" })),
          () => fireEvent.keyDown(window, { key: "k", ctrlKey: true }),
        ];
        for (const show of shows) {
          resize(1280);
          wait(400);
          act(() => useApp.getState().openWorkbench("sources"));
          expect(listShown()).toBe(true);
          // Folded and shown again beside the Panel, where all three fit.
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          expect(listShown()).toBe(false);
          show();
          expect(listShown()).toBe(true);
          expect(panelIsOpen()).toBe(true);
          // A window that still holds all three moves nothing.
          resize(1200);
          wait(400);
          expect(listShown()).toBe(true);
          expect(panelIsOpen()).toBe(true);
          // Too narrow for all three: nothing moves while the edge is dragged, then the Panel gives
          // way once the size settles, and the list stays where the person put it.
          resize(720);
          expect(panelIsOpen()).toBe(true);
          wait(400);
          expect(listShown()).toBe(true);
          expect(panelIsOpen()).toBe(false);
          // The Panel opens again on its tab and takes its turn: the list folds, and comes back
          // when the Panel closes.
          act(() => useApp.getState().openWorkbench());
          expect(useApp.getState().workbench).toEqual({ open: true, tab: "sources" });
          expect(listShown()).toBe(false);
          closePanel();
          expect(listShown()).toBe(true);
        }
      });

      it("a Panel that gives way on a resize sends the keyboard to the message box if it was in the Panel, and leaves it where it was else", async () => {
        at(1280);
        await renderApp();
        const frame = () => act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
        const toInput = vi.fn();
        window.addEventListener("app:focus-input", toInput);
        const box = document.createElement("textarea");
        document.body.appendChild(box);
        try {
          // The keyboard was in the Panel, which went with it: the page has it now.
          openPanel();
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          (document.activeElement as HTMLElement | null)?.blur();
          resize(720);
          wait(400);
          expect(panelIsOpen()).toBe(false);
          await frame();
          expect(toInput).toHaveBeenCalledTimes(1);
          // The keyboard in the message box: it stays there.
          resize(1280);
          wait(400);
          openPanel();
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          box.focus();
          resize(720);
          wait(400);
          expect(panelIsOpen()).toBe(false);
          await frame();
          expect(toInput).toHaveBeenCalledTimes(1);
          expect(document.activeElement).toBe(box);
        } finally {
          window.removeEventListener("app:focus-input", toInput);
          box.remove();
        }
      });

      // Task WW6 (R-1, fix round 1): a resize is not measured while Studio or Voice shows, so a
      // window made narrow there showed all three again back in the chat.
      it("back in the chat after a window was made too narrow in Studio or Voice: the list the app placed folds, the one the person placed stays and the Panel gives way", async () => {
        at(1280);
        await renderApp();
        const listShown = () => screen.queryByTestId("chat-list") !== null;
        const sections: [string, () => void][] = [
          ["Studio", () => useStudio.getState().showStudio()],
          ["Voice", () => useStudio.getState().showVoice()],
        ];
        for (const [, leave] of sections) {
          // The list stayed beside the Panel because all three fitted: the Panel takes its turn.
          resize(1280);
          wait(400);
          act(() => useApp.getState().openWorkbench("sources"));
          expect(listShown()).toBe(true);
          act(leave);
          resize(720);
          wait(400);
          act(() => useStudio.getState().showChat());
          expect(listShown()).toBe(false);
          expect(panelIsOpen()).toBe(true);
          closePanel();
          // B1.2: folded for width at 720, the Panel's close does not bring it back.
          expect(listShown()).toBe(false);
          // The person showed the list beside the Panel: it stays, the Panel gives way and opens
          // again on its tab.
          resize(1280);
          wait(400);
          expect(listShown()).toBe(true);
          act(() => useApp.getState().openWorkbench("sources"));
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          fireEvent.keyDown(window, { key: "b", ctrlKey: true });
          expect(listShown()).toBe(true);
          expect(panelIsOpen()).toBe(true);
          act(leave);
          resize(720);
          wait(400);
          act(() => useStudio.getState().showChat());
          expect(listShown()).toBe(true);
          expect(panelIsOpen()).toBe(false);
          act(() => useApp.getState().openWorkbench());
          expect(useApp.getState().workbench).toEqual({ open: true, tab: "sources" });
          expect(listShown()).toBe(false);
          closePanel();
          expect(listShown()).toBe(true);
        }
      });

      // Task WW6 (R-1): the Panel folded the list on a resize; showing the list then takes the
      // Panel's place, as in a window that was narrow from the start.
      it("folds the list on a resize, and a person who then shows it closes the Panel", async () => {
        at(1280);
        await renderApp();
        openPanel();
        resize(720);
        wait(400);
        expect(screen.queryByTestId("chat-list")).toBeNull();
        fireEvent.click(screen.getByRole("button", { name: "Show chats" }));
        screen.getByTestId("chat-list");
        expect(panelIsOpen()).toBe(false);
      });

      it("never shows a list the person folded", async () => {
        at(1024);
        await renderApp();
        fireEvent.keyDown(window, { key: "b", ctrlKey: true });
        openPanel();
        resize(1400);
        wait(400);
        expect(screen.queryByTestId("chat-list")).toBeNull();
        closePanel();
        expect(screen.queryByTestId("chat-list")).toBeNull();
      });
    });
  });

  // [0.5.0 E1.1] Zoomed to 150%, the smallest window (720 px) is 480 px wide in the page's own pixels:
  // the chat list (16 rem) beside the chat left its column 224 px, and the chat's messages no room.
  // A window too narrow for the list and a 360 px column folds the list, as the Panel's does.
  describe("the chat list in a window too narrow for it and a 360 px column (E1.1)", () => {
    const wide = window.innerWidth;
    const at = (width: number) => Object.defineProperty(window, "innerWidth", { value: width, configurable: true, writable: true });
    /** The window is made `width` wide, as a zoom or a dragged edge does: a resize event. */
    const resize = (width: number) =>
      act(() => {
        at(width);
        window.dispatchEvent(new Event("resize"));
      });
    const wait = (ms: number) => act(() => vi.advanceTimersByTime(ms));
    const listShown = () => screen.queryByTestId("chat-list") !== null;
    const showChats = () => fireEvent.click(screen.getByRole("button", { name: "Show chats" }));
    beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] }));
    afterEach(() => {
      vi.useRealTimers();
      at(wide);
      useApp.setState({ activeChatId: null, workbench: { open: false, tab: "artifacts" } });
    });

    it("starts folded where the list and a 360 px column do not fit (under 616 px), and Show chats brings it back", async () => {
      at(480); // a 720 px window at 150%
      await renderApp();
      expect(listShown()).toBe(false);
      showChats();
      expect(listShown()).toBe(true);
    });

    it("B1: starts with the chat list folded in a window under 800 px", async () => {
      at(800);
      await renderApp();
      expect(listShown()).toBe(true);
      cleanup();
      at(799);
      await renderApp();
      expect(listShown()).toBe(false);
    });

    it("B1: folds the list when the window is made narrower than 800 px, and shows it again at 800 px", async () => {
      at(1200);
      await renderApp();
      expect(listShown()).toBe(true);
      // Zoomed/dragged step by step: nothing moves at every step, only once the size has settled.
      resize(1000);
      wait(50);
      resize(700);
      expect(listShown()).toBe(true);
      wait(400);
      expect(listShown()).toBe(false);
      screen.getByRole("button", { name: "Show chats" });
      // Widened back to 800 px: the list the app folded comes back.
      resize(800);
      wait(400);
      expect(listShown()).toBe(true);
    });

    it("B1: a list the person showed in a narrow window stays shown on resize", async () => {
      at(700);
      await renderApp();
      expect(listShown()).toBe(false);
      showChats();
      expect(listShown()).toBe(true);
      resize(750);
      wait(400);
      expect(listShown()).toBe(true);
      resize(1000);
      wait(400);
      expect(listShown()).toBe(true);
      resize(700);
      wait(400);
      expect(listShown()).toBe(true);
    });

    it("B1: the Panel closing in a window under 800 px does not bring back a list the app folded", async () => {
      useApp.setState({ activeChatId: 1, workbench: { open: false, tab: "artifacts" } });
      at(900);
      await renderApp();
      act(() => useApp.getState().openWorkbench("artifacts"));
      expect(listShown()).toBe(false);
      resize(700);
      wait(400);
      act(() => useApp.getState().closeWorkbench());
      expect(listShown()).toBe(false);
      // Widened back: the width-folded list returns.
      resize(1400);
      wait(400);
      expect(listShown()).toBe(true);
    });

    it("B1: a list folded for width in Studio or Voice stays folded back in the chat", async () => {
      at(1200);
      await renderApp();
      act(() => useStudio.getState().showStudio());
      resize(700);
      wait(400);
      expect(listShown()).toBe(false);
      act(() => useStudio.getState().showChat());
      expect(listShown()).toBe(false);
      resize(1200);
      wait(400);
      expect(listShown()).toBe(true);
      act(() => useStudio.getState().showVoice());
      resize(700);
      wait(400);
      expect(listShown()).toBe(false);
      act(() => useStudio.getState().showChat());
      expect(listShown()).toBe(false);
    });

    it("B1: a list folded for width while the Panel shows comes back when the Panel closes in a wide window", async () => {
      useApp.setState({ activeChatId: 1, workbench: { open: false, tab: "artifacts" } });
      at(700);
      await renderApp();
      expect(listShown()).toBe(false);
      act(() => useApp.getState().openWorkbench("artifacts"));
      resize(1400);
      wait(400);
      expect(listShown()).toBe(false);
      act(() => useApp.getState().closeWorkbench());
      expect(listShown()).toBe(true);
    });

    it("folds again once a chat is opened from it, as a drawer does, and stays in a window that holds it", async () => {
      at(480);
      await renderApp();
      showChats();
      expect(listShown()).toBe(true);
      // A chat picked, or a new one made: its messages have the window.
      act(() => useApp.setState({ activeChatId: 5 }));
      expect(listShown()).toBe(false);
      // The open chat deleted from the list (no chat open): the list stays for the next thing.
      showChats();
      act(() => useApp.setState({ activeChatId: null }));
      expect(listShown()).toBe(true);
      // A window that holds the list keeps it beside the chat.
      cleanup();
      at(1200);
      await renderApp();
      act(() => useApp.setState({ activeChatId: 6 }));
      expect(listShown()).toBe(true);
    });

    // [0.5.0 E1.1, review] The main window is made hidden, and a webview that has not been laid out
    // reports a width of 0 for its first frame: not a window too narrow for the list, which would
    // start folded and stay folded. A real width, once it is known, folds.
    it("starts with the list where the window reports no width yet, and folds it for a real narrow width", async () => {
      at(0);
      await renderApp();
      expect(listShown()).toBe(true);
      resize(480);
      wait(400);
      expect(listShown()).toBe(false);
    });

    it("folds the one list that Studio and Voice share, and their buttons show it", async () => {
      at(1200);
      await renderApp();
      act(() => useStudio.getState().showStudio());
      resize(480);
      wait(400);
      expect(listShown()).toBe(false);
      act(() => {
        window.dispatchEvent(new Event("app:toggle-sidebar"));
      });
      expect(listShown()).toBe(true);
    });
  });

  // [0.5.0 E1.1, review] Under 680 px the Panel covers the chat (Workbench.tsx). The chat under it is
  // inert then (out of the tab order, and not read by a screen reader), or Shift+Tab from the
  // Panel's first control lands in a message box nobody can see. Not hidden by a class: under
  // Reduce motion every element has a 0.01 ms transition (styles.css), a `visibility` coming back
  // through it is still hidden when Close gives the focus back, and the focus fell to the page.
  // `inert` comes off at once. jsdom has no media queries: `matchMedia` answers for the width here;
  // the preview pictures at 150% (e1-zoom150-panel-720) press Close in a real layout.
  describe("the chat under a Panel that covers it (E1.1)", () => {
    afterEach(() => {
      useApp.setState({ activeChatId: null, workbench: { open: false, tab: "artifacts" } });
      vi.unstubAllGlobals();
    });
    const chatPane = () => screen.getByTestId("chat-view").parentElement as HTMLElement;
    /** A page `narrow` (under 42.5rem) or not, as the Panel's media query reads it. */
    const page = (narrow: boolean) => {
      const listeners = new Set<() => void>();
      const list = {
        matches: narrow,
        addEventListener: (_: string, fn: () => void) => listeners.add(fn),
        removeEventListener: (_: string, fn: () => void) => listeners.delete(fn),
      };
      vi.stubGlobal(
        "matchMedia",
        vi.fn((query: string) => (query === "(width < 42.5rem)" ? list : { ...list, matches: false })),
      );
      return (now: boolean) => {
        list.matches = now;
        for (const fn of listeners) fn();
      };
    };

    it("is inert below 680 px while the Panel is open on a chat, and not otherwise", async () => {
      page(true);
      useApp.setState({ activeChatId: 1, workbench: { open: true, tab: "artifacts" } });
      await renderApp();
      expect(chatPane().hasAttribute("inert")).toBe(true);
      act(() => useApp.getState().closeWorkbench());
      expect(chatPane().hasAttribute("inert")).toBe(false);
      act(() => useApp.getState().openWorkbench("artifacts"));
      expect(chatPane().hasAttribute("inert")).toBe(true);
    });

    it("is not inert where the Panel is beside it, and follows the window as it narrows or widens", async () => {
      const set = page(false);
      useApp.setState({ activeChatId: 1, workbench: { open: true, tab: "artifacts" } });
      await renderApp();
      expect(chatPane().hasAttribute("inert")).toBe(false);
      act(() => set(true));
      expect(chatPane().hasAttribute("inert")).toBe(true);
      act(() => set(false));
      expect(chatPane().hasAttribute("inert")).toBe(false);
    });

    it("is not inert for a Panel with no chat to show (it draws nothing then)", async () => {
      page(true);
      useApp.setState({ activeChatId: null, workbench: { open: true, tab: "artifacts" } });
      await renderApp();
      expect(chatPane().hasAttribute("inert")).toBe(false);
    });

    it("is never hidden by a class that a transition could hold back", async () => {
      page(true);
      useApp.setState({ activeChatId: 1, workbench: { open: true, tab: "artifacts" } });
      await renderApp();
      expect(chatPane().className).not.toMatch(/invisible|hidden/);
    });

    it("keeps the chat itself in the page: the wrapper takes no box, so the column is as it was", async () => {
      useApp.setState({ activeChatId: 1, workbench: { open: false, tab: "artifacts" } });
      await renderApp();
      expect(chatPane().className.split(/\s+/)).toContain("contents");
    });
  });

  it("the stop hotkey leaves Studio runs alone", async () => {
    await renderApp();
    useStudio.setState({ live: { r1: run({ status: "waiting", watching: true }) } });
    listeners.emit("stop-requested"); // what hotkey::stop_now sends
    expect(studioApi.studioCancel).not.toHaveBeenCalled();
    expect(useStudio.getState().live.r1?.status).toBe("waiting");
  });

  it("app:open-studio opens Studio on the tab it names", async () => {
    await renderApp();
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-studio", { detail: "video" }));
    });
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "video" });
    // Without a tab it opens on the one shown last.
    act(() => useStudio.getState().showChat());
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-studio"));
    });
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "video" });
  });

  it('app:open-studio with "local" opens Studio on Get models', async () => {
    useStudio.setState({ localView: false });
    await renderApp();
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-studio", { detail: "video" }));
    });
    act(() => useStudio.getState().showChat());
    expect(useStudio.getState().localView).toBe(false);
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-studio", { detail: "local" }));
    });
    // On the tab shown last, which its filter starts on.
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "video", localView: true, searchFilter: "video" });
  });

  it("the chat stays mounted, hidden, while Studio is shown", async () => {
    await renderApp();
    expect(screen.queryByTestId("studio-view")).toBeNull(); // mounted on first open
    const chat = screen.getByTestId("chat-view");
    expect(chat.closest("[hidden]")).toBeNull();
    act(() => useStudio.getState().showStudio());
    expect(screen.getByTestId("chat-view")).toBe(chat);
    expect(chat.closest("[hidden]")).not.toBeNull();
    const studio = screen.getByTestId("studio-view");
    expect(studio.closest("[hidden]")).toBeNull();
    // Back in the chat, Studio stays mounted (hidden) too.
    act(() => useStudio.getState().showChat());
    expect(chat.closest("[hidden]")).toBeNull();
    expect(screen.getByTestId("studio-view")).toBe(studio);
    expect(studio.closest("[hidden]")).not.toBeNull();
  });

  it("Ctrl+N goes back to the chat", async () => {
    const original = useApp.getState().newChat;
    const newChat = vi.fn(async () => undefined);
    useApp.setState({ newChat });
    try {
      await renderApp();
      act(() => useStudio.getState().showStudio());
      fireEvent.keyDown(window, { key: "n", ctrlKey: true });
      expect(useStudio.getState().view).toBe("chat");
      expect(newChat).toHaveBeenCalledTimes(1);
    } finally {
      useApp.setState({ newChat: original });
    }
  });

  it("closing Settings tells Studio to read what is saved again", async () => {
    await renderApp();
    const closed = vi.fn();
    window.addEventListener("app:settings-closed", closed);
    try {
      act(() => {
        window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "endpoints" }));
      });
      expect(settings.open).toBe(true);
      expect(closed).not.toHaveBeenCalled();
      act(() => settings.onOpenChange!(false));
      expect(settings.open).toBe(false);
      expect(closed).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:settings-closed", closed);
    }
  });

  it("a video finished while the chat is shown is said in the chat, and Open goes to it", async () => {
    await renderApp();
    expect(screen.queryByText("Your video is ready")).toBeNull();
    act(() => useStudio.getState().applyProgress(run({ id: "v", kind: "video", status: "done" })));
    const notice = screen.getByText("Your video is ready");
    expect(notice.closest("[hidden]")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "video", viewer: RUN.outputs[0]!.id });
    expect(screen.queryByText("Your video is ready")).toBeNull();
  });

  it("asks before quitting while a local job works", async () => {
    let asked: (() => void) | null = null;
    vi.mocked(studioApi.onQuitRequested).mockImplementation(async (handler) => {
      asked = handler;
      return () => {};
    });
    await renderApp();
    useStudio.setState({ live: { l: run({ id: "l", runsOn: "local", kind: "video", status: "running" }) } });
    act(() => asked!());
    screen.getByText("A video is being made on this computer. Quitting stops it.");
    act(() => useStudio.getState().showStudio());
    // Shown over Studio too.
    screen.getByText("A video is being made on this computer. Quitting stops it.");
  });

  it("Ctrl+L goes back to the chat and focuses the message box", async () => {
    await renderApp();
    const focus = vi.fn();
    window.addEventListener("app:focus-input", focus);
    try {
      act(() => useStudio.getState().showStudio());
      fireEvent.keyDown(window, { key: "l", ctrlKey: true });
      expect(useStudio.getState().view).toBe("chat");
      expect(focus).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:focus-input", focus);
    }
  });
});

// 0.3.0 Voice: the third section, beside the chat and Studio. The chat stays mounted (hidden)
// while it is shown, and Esc there stops nothing.
describe("Voice", () => {
  const frame = () => act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));

  it("Ctrl+J opens Voice, and Esc there stops neither a clip nor the chat's reply", async () => {
    await renderApp();
    useApp.setState({ activeChatId: 1, generation: turn(1) }); // Esc would stop this reply in the chat view
    fireEvent.keyDown(window, { key: "j", ctrlKey: true });
    expect(useStudio.getState().view).toBe("voice");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(ipcMock.stopGeneration).not.toHaveBeenCalled();
    act(() => useStudio.getState().showChat());
    fireEvent.keyDown(window, { key: "Escape" });
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1);
  });

  it("Voice's events are followed by App from the start, outside Voice's boundary, so a crash in Voice stops none (Task WW3, R3-26)", async () => {
    await renderApp();
    expect(useStudio.getState().view).toBe("chat");
    expect(voiceApi.onVoiceEngine).toHaveBeenCalledTimes(1);
    expect(voiceApi.onVoiceClip).toHaveBeenCalledTimes(1);
    expect(voiceApi.onVoiceModelsChanged).toHaveBeenCalledTimes(1);
  });

  it("the platform key opens it too (Cmd+J on a Mac), from Studio as from the chat", async () => {
    await renderApp();
    act(() => useStudio.getState().showStudio());
    fireEvent.keyDown(window, { key: "J", metaKey: true });
    expect(useStudio.getState().view).toBe("voice");
  });

  it("a plain J, or one something on screen already took, opens nothing", async () => {
    await renderApp();
    fireEvent.keyDown(window, { key: "j" });
    expect(useStudio.getState().view).toBe("chat");
    const taken = new KeyboardEvent("keydown", { key: "j", ctrlKey: true, cancelable: true });
    taken.preventDefault();
    act(() => {
      window.dispatchEvent(taken);
    });
    expect(useStudio.getState().view).toBe("chat");
  });

  it("opening Voice by its key or from elsewhere puts the cursor in its text box", async () => {
    await renderApp();
    await frame(); // a frame asked for by a test before has run
    const focused = vi.fn();
    window.addEventListener("app:focus-voice-text", focused);
    try {
      fireEvent.keyDown(window, { key: "j", ctrlKey: true });
      await frame();
      expect(focused).toHaveBeenCalledTimes(1);
      act(() => useStudio.getState().showChat());
      act(() => {
        window.dispatchEvent(new CustomEvent("app:open-voice"));
      });
      await frame();
      expect(focused).toHaveBeenCalledTimes(2);
    } finally {
      window.removeEventListener("app:focus-voice-text", focused);
    }
  });

  it('app:open-voice opens Voice as it was left; with "models" it opens Get models', async () => {
    await renderApp();
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-voice"));
    });
    expect(useStudio.getState().view).toBe("voice");
    expect(useVoice.getState().getModelsOpen).toBe(false);
    act(() => useStudio.getState().showChat());
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-voice", { detail: "models" }));
    });
    expect(useStudio.getState().view).toBe("voice");
    expect(useVoice.getState().getModelsOpen).toBe(true);
    // Left on Get models, it opens there again.
    act(() => useStudio.getState().showChat());
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-voice"));
    });
    expect(useVoice.getState().getModelsOpen).toBe(true);
  });

  it("app:open-voice from Settings closes Settings, so Voice is seen", async () => {
    await renderApp();
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "general" }));
    });
    expect(settings.open).toBe(true);
    act(() => {
      window.dispatchEvent(new CustomEvent("app:open-voice", { detail: "models" }));
    });
    expect(settings.open).toBe(false);
    expect(useStudio.getState().view).toBe("voice");
  });

  it("the chat and Studio stay mounted, hidden, while Voice is shown", async () => {
    await renderApp();
    expect(screen.queryByTestId("voice-view")).toBeNull(); // mounted on first open
    const chat = screen.getByTestId("chat-view");
    act(() => useStudio.getState().showStudio());
    const studio = screen.getByTestId("studio-view");
    act(() => useStudio.getState().showVoice());
    const voice = screen.getByTestId("voice-view");
    expect(voice.closest("[hidden]")).toBeNull();
    expect(screen.getByTestId("chat-view")).toBe(chat);
    expect(chat.closest("[hidden]")).not.toBeNull();
    expect(screen.getByTestId("studio-view")).toBe(studio);
    expect(studio.closest("[hidden]")).not.toBeNull();
    // Back in the chat, Voice stays mounted (hidden) too.
    act(() => useStudio.getState().showChat());
    expect(chat.closest("[hidden]")).toBeNull();
    expect(screen.getByTestId("voice-view")).toBe(voice);
    expect(voice.closest("[hidden]")).not.toBeNull();
    // And in Studio, only Studio shows.
    act(() => useStudio.getState().showStudio());
    expect(studio.closest("[hidden]")).toBeNull();
    expect(voice.closest("[hidden]")).not.toBeNull();
    expect(chat.closest("[hidden]")).not.toBeNull();
  });

  it("Ctrl+N and Ctrl+L go back to the chat from Voice", async () => {
    const original = useApp.getState().newChat;
    const newChat = vi.fn(async () => undefined);
    useApp.setState({ newChat });
    try {
      await renderApp();
      act(() => useStudio.getState().showVoice());
      fireEvent.keyDown(window, { key: "n", ctrlKey: true });
      expect(useStudio.getState().view).toBe("chat");
      expect(newChat).toHaveBeenCalledTimes(1);
      act(() => useStudio.getState().showVoice());
      fireEvent.keyDown(window, { key: "l", ctrlKey: true });
      expect(useStudio.getState().view).toBe("chat");
    } finally {
      useApp.setState({ newChat: original });
    }
  });
});

describe("a chat asked for by Quick ask", () => {
  it("closes the dialog that would cover it, and says when the chat cannot be opened", async () => {
    await renderApp();
    fireEvent.keyDown(window, { key: ",", ctrlKey: true });
    expect(settings.open).toBe(true);
    await act(async () => {
      started("open-chat")[0]!.handler(7);
      await flush();
    });
    expect(settings.open).toBe(false);
    expect(ipcMock.getChat).toHaveBeenCalledWith(7);
    expect(useApp.getState().error?.details).toBe("no chat");
    useApp.setState({ error: null });
  });
});

describe("the app's shortcuts on a Mac", () => {
  it("take ⌘ only: Control+letter is the text box's own", async () => {
    await renderApp();
    const platform = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    try {
      for (const key of ["n", "k", "p", "b", "f", "l", ","]) {
        const e = new KeyboardEvent("keydown", { key, ctrlKey: true, cancelable: true });
        act(() => void window.dispatchEvent(e));
        expect(e.defaultPrevented, key).toBe(false);
      }
      fireEvent.keyDown(window, { key: ",", metaKey: true });
      expect(settings.open).toBe(true);
    } finally {
      platform.mockRestore();
    }
  });
});
