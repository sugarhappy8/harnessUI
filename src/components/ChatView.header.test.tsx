// [0.5.0 B1.1] Compact chat header under 56rem, More menu, status chip popover, and wide header.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ApprovedFolder, ChatDetail, ModelOption, RuntimeStatus, ToolDto, UsageNow } from "../lib/types";
import type { ApprovalModeName } from "../lib/ipc";
import { stubMeasure, type MeasureStub } from "../lib/testing/measure";
import { placement, usage } from "./fine.fixtures";

const USAGE: UsageNow = usage();

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listChatTools: vi.fn<() => Promise<ToolDto[]>>(async () => []),
  setChatTools: vi.fn(async () => undefined),
  listApprovedFolders: vi.fn<() => Promise<ApprovedFolder[]>>(async () => []),
  approveFolder: vi.fn(async () => null),
  removeApprovedFolder: vi.fn(async () => undefined),
  setChatWorkingFolder: vi.fn(async () => undefined),
  loadedSkills: vi.fn(async () => []),
  getChatApprovalMode: vi.fn<() => Promise<ApprovalModeName>>(async () => "ask"),
  setChatApprovalMode: vi.fn(async (_id: number, mode: ApprovalModeName) => mode),
  getDefaultApprovalMode: vi.fn<() => Promise<ApprovalModeName>>(async () => "ask"),
  onApprovalModeChanged: vi.fn(async () => () => undefined),
  onDownloadProgress: vi.fn(async () => () => undefined),
  usageNow: vi.fn<() => Promise<UsageNow>>(async () => USAGE),
  modelBusy: vi.fn(async () => ({ chatTurns: 0, modelChecks: 0, otherApps: 0 })),
  shareStatus: vi.fn(async () => ({
    enabled: false,
    port: null,
    listening: false,
    error: null,
    refused: 0,
    inUse: false,
    modelCtx: null,
  })),
  loadLocalModel: vi.fn(async () => true),
  reloadLocalModel: vi.fn(async () => true),
  unloadModel: vi.fn(async () => true),
  cancelPendingReload: vi.fn(async () => undefined),
  modelLoadInfo: vi.fn(async () => new Promise(() => undefined)),
  setChatModel: vi.fn(async () => undefined),
  setChatArchived: vi.fn(async () => undefined),
  setChatThinking: vi.fn(async () => undefined),
  setChatThinkingLevel: vi.fn(async () => undefined),
  getChat: vi.fn(async (id: number) => ({ chat: { id, modelRef: "local:/models/a.gguf" }, messages: [] })),
  listModelOptions: vi.fn(async () => MODELS),
  listChats: vi.fn(async () => []),
  toolsRefusalForget: vi.fn(async () => undefined),
  gitInfo: vi.fn(async () => ({ notice: null })),
  onMcpChanged: vi.fn(async () => () => undefined),
  getToolSelection: vi.fn(async () => ({ auto: false })),
  codingAppsStatus: vi.fn(async () => []),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("./studio/api");
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./Composer", () => ({ Composer: () => null }));

Element.prototype.scrollTo = () => undefined;

const { useApp } = await import("../store/app");
const { useHeader, openToolsPanel } = await import("../store/header");
const { useApprovalMode } = await import("../lib/approvalMode");
const { useChatFolders } = await import("./FolderChip");
const { useProjects } = await import("../store/projects");
const { useRestartNote, useWaiting } = await import("../store/modelChange");
const { UiProviders } = await import("./ui/UiProviders");
const { ChatView } = await import("./ChatView");

const A_MODEL = "local:/models/a.gguf";
const B_MODEL = "local:/models/b.gguf";
const CLOUD_MODEL = "provider:2:anthropic/claude-sonnet-4.5";

function runtimeReady(over: Partial<RuntimeStatus> = {}): RuntimeStatus {
  return {
    state: "ready",
    backend: "vulkan",
    device: "Vulkan0",
    modelPath: "/models/a.gguf",
    modelName: "a.gguf",
    progress: 1,
    stage: null,
    nCtx: 32768,
    supportsTools: true,
    preserveReasoning: false,
    thinking: false,
    speedTps: null,
    slow: false,
    vision: true,
    offloadedLayers: null,
    totalLayers: null,
    error: null,
    loadStage: null,
    adjustments: [],
    ctxSource: null,
    settingsChanged: false,
    reloadWaiting: false,
    unloadedPath: null,
    waitingForStudio: false,
    placement: placement(),
    ...over,
  };
}

function chatDetail(over: Partial<ChatDetail["chat"]> = {}): ChatDetail {
  return {
    chat: {
      id: 1,
      title: "Test chat",
      modelRef: A_MODEL,
      systemPrompt: null,
      leafMessageId: null,
      thinking: false,
      workingFolder: null,
      cloudHost: null,
      endpointThinking: false,
      endpointThinkingLow: false,
      createdAt: 0,
      updatedAt: 0,
      ...over,
    },
    messages: [],
  };
}

const MODELS: ModelOption[] = [
  { ref: A_MODEL, label: "a.gguf", source: "local", contextLength: 32768 },
  { ref: B_MODEL, label: "b.gguf", source: "local", contextLength: 32768 },
  { ref: CLOUD_MODEL, label: "claude-sonnet-4.5", source: "provider", contextLength: 200000 },
];

function tool(name: string, enabledInChat: boolean): ToolDto {
  return {
    exposed: name,
    server: "files",
    original: name,
    description: name,
    builtin: true,
    enabledInChat,
    available: true,
    changed: false,
    allowAnyArgs: false,
    alwaysAsk: false,
    destructive: false,
    ready: true,
    schemaError: null,
    tokenEstimate: 100,
    shown: true,
    companion: false,
    guideTokens: 0,
  };
}

async function openMore() {
  const trigger = screen.getByRole("button", { name: "More for this chat" });
  await act(async () => {
    fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
  });
  return screen.getByRole("menu");
}

describe("ChatView header (0.5.0 B1.1)", () => {
  let measure: MeasureStub;

  beforeEach(() => {
    vi.clearAllMocks();
    measure = stubMeasure(700, "header[data-chat-header]");
    ipcMock.listChatTools.mockResolvedValue([tool("read_file", true), tool("write_file", false)]);
    ipcMock.listApprovedFolders.mockResolvedValue([]);
    ipcMock.getChatApprovalMode.mockResolvedValue("ask");
    ipcMock.usageNow.mockResolvedValue(USAGE);
    useApprovalMode.setState({ modes: {}, defaultMode: "ask" });
    useChatFolders.setState({ byChat: {} });
    useHeader.setState({ toolsOpen: false, toolCount: null, panelMounted: false });
    useWaiting.setState({ change: null, kind: null, path: null });
    useRestartNote.setState({ shown: false });
    useApp.setState({
      detail: chatDetail(),
      runtime: runtimeReady(),
      modelOptions: MODELS,
      generation: null,
      workbench: { open: false, tab: "artifacts" },
      error: null,
      chats: [],
      approvals: [],
      stoppedTurns: {},
      openChat: vi.fn(async () => undefined),
    });
  });

  afterEach(() => {
    cleanup();
    measure.restore();
    useHeader.setState({ toolsOpen: false, toolCount: null, panelMounted: false });
  });

  const renderChat = async (props: { chatListFolded?: boolean } = {}) => {
    let res!: ReturnType<typeof render>;
    await act(async () => {
      res = render(
        <UiProviders>
          <ChatView {...props} />
        </UiProviders>,
      );
    });
    return res;
  };

  it("B1: under 56rem the header is one row: model, status chip, approval icon, More; no Tools, folder, System prompt or Panel buttons", async () => {
    await renderChat();
    const header = document.querySelector("header[data-chat-header]") as HTMLElement;
    expect(header).toBeTruthy();
    expect(within(header).getByRole("button", { name: "Model for this chat" })).toBeTruthy();
    expect(within(header).getByRole("button", { name: "Model ready" })).toBeTruthy();
    expect(within(header).getByRole("button", { name: "Approval mode: Ask first" })).toBeTruthy();
    expect(within(header).getByRole("button", { name: "More for this chat" })).toBeTruthy();
    expect(header.querySelector("[data-tools-button]")).toBeNull();
    expect(header.querySelector("[data-folder-chip]")).toBeNull();
    expect(within(header).queryByRole("button", { name: "System prompt" })).toBeNull();
    expect(within(header).queryByRole("button", { name: "Panel" })).toBeNull();
  });

  it("B1: a compact header keeps Allow all and Full access in words, Whole computer, and the Cloud mark", async () => {
    ipcMock.getChatApprovalMode.mockResolvedValue("allowAll");
    useApprovalMode.setState({ modes: { 1: "allowAll" }, defaultMode: "ask" });
    useApp.setState({ detail: chatDetail({ modelRef: CLOUD_MODEL, cloudHost: "openrouter.ai" }) });
    await renderChat();
    const header = document.querySelector("header[data-chat-header]") as HTMLElement;
    expect(within(header).getByRole("button", { name: "Allow all" }).textContent).toContain("Allow all");
    expect(header.querySelector("[data-cloud-mark]")).toBeTruthy();
    expect(header.querySelector("[data-folder-chip]")).toBeNull();

    cleanup();
    ipcMock.getChatApprovalMode.mockResolvedValue("fullAccess");
    useApprovalMode.setState({ modes: { 1: "fullAccess" }, defaultMode: "ask" });
    await renderChat();
    const header2 = document.querySelector("header[data-chat-header]") as HTMLElement;
    expect(within(header2).getByRole("button", { name: "Full access" }).textContent).toContain("Full access");
    expect(header2.querySelector("[data-folder-chip]")?.textContent).toContain("Whole computer");
    expect(header2.querySelector("[data-cloud-mark]")).toBeTruthy();
  });

  it("one row in the narrowest header: words go by the header's width, their buttons keep their names and tips", async () => {
    ipcMock.getChatApprovalMode.mockResolvedValue("fullAccess");
    useApprovalMode.setState({ modes: { 1: "fullAccess" }, defaultMode: "ask" });
    useApp.setState({ runtime: runtimeReady({ state: "starting", progress: null }) });
    await renderChat();
    const header = document.querySelector("header[data-chat-header]") as HTMLElement;
    expect(header.className).toContain("flex-nowrap");
    const gone = (button: HTMLElement, words: string, below: string) => {
      const span = within(button).getByText(words);
      expect(span.className).toContain(`@max-[${below}]`);
      expect(button.getAttribute("data-tip")).toBeTruthy();
    };
    // Whole computer first, then Full access; the status chip's word last.
    const chip = header.querySelector("[data-folder-chip]") as HTMLElement;
    expect(chip.getAttribute("aria-label")).toBe("Folders for this chat: Whole computer");
    gone(chip, "Whole computer", "38rem");
    gone(within(header).getByRole("button", { name: "Full access" }), "Full access", "27rem");
    gone(within(header).getByRole("button", { name: "Loading the model" }), "Loading", "24rem");
    // A percentage is short enough to stay.
    act(() => useApp.setState({ runtime: runtimeReady({ state: "starting", progress: 0.45 }) }));
    expect(within(header).getByText("45%").className).not.toContain("@max-");
  });

  it("the chat's project is always in More, and gives way first in the row", async () => {
    useProjects.setState({ projects: [{ id: 7, name: "Garden" }] as ReturnType<typeof useProjects.getState>["projects"], dialog: null });
    useApp.setState({ detail: chatDetail({ projectId: 7 }) });
    try {
      for (const width of [450, 1000]) {
        measure.setWidth(width);
        await renderChat();
        const link = document.querySelector("header [data-project-link]") as HTMLElement;
        expect(link.className).toContain("shrink-[100]!");
        expect(link.className).toContain("@max-[28rem]/header:hidden");
        expect(link.getAttribute("data-tip")).toContain("Project: Garden");
        const menu = await openMore();
        await act(async () => {
          fireEvent.click(within(menu).getByRole("menuitem", { name: "Project: Garden" }));
        });
        expect(useProjects.getState().dialog).toBe(7);
        useProjects.setState({ dialog: null });
        cleanup();
      }
    } finally {
      useProjects.setState({ projects: [] });
    }
  });

  it("Thinking's words: the model's own setting in one word, a picked level by its name, and always its tip", async () => {
    measure.setWidth(1000);
    useApp.setState({ runtime: runtimeReady({ thinking: true }), detail: chatDetail({ thinking: true }) });
    await renderChat();
    const words = (name: string) => {
      const button = screen.getByRole("button", { name });
      expect(button.getAttribute("data-tip")).toBe(name);
      return button.querySelector("[data-thinking-words]") as HTMLElement;
    };
    expect(words("Thinking: Model's setting").textContent).toBe("Thinking: Model's setting");
    expect(words("Thinking: Model's setting").querySelector("span")?.className).toBe("hidden @min-[84rem]/header:inline");
    cleanup();

    useApp.setState({ detail: chatDetail({ thinking: false }) });
    await renderChat();
    expect(words("Thinking: Off").textContent).toBe("Thinking: Off");
    expect(words("Thinking: Off").className).not.toContain("hidden");
    expect(words("Thinking: Off").querySelector("span")?.className).toBe("@max-[72rem]/header:hidden");
    cleanup();

    // Full access in words needs the room: under 72rem Thinking is its icon.
    ipcMock.getChatApprovalMode.mockResolvedValue("fullAccess");
    useApprovalMode.setState({ modes: { 1: "fullAccess" }, defaultMode: "ask" });
    await renderChat();
    expect(words("Thinking: Off").className).toContain("@max-[72rem]/header:hidden");
  });

  it("B1: More lists Tools, the folder, Thinking only for a thinking model, System prompt and Panel, then the usage line", async () => {
    await renderChat();
    let menu = await openMore();
    expect(within(menu).getByRole("menuitem", { name: "Tools (1)" })).toBeTruthy();
    expect(within(menu).getByRole("menuitem", { name: "Choose a folder…" })).toBeTruthy();
    expect(within(menu).queryByRole("menuitemcheckbox", { name: /Thinking/ })).toBeNull();
    expect(within(menu).getByRole("menuitem", { name: "System prompt…" })).toBeTruthy();
    expect(within(menu).getByRole("menuitemcheckbox", { name: "Panel beside the chat" })).toBeTruthy();
    await waitFor(() => expect(menu.textContent).toContain("Processor"));

    // With a thinking-capable model, Thinking appears.
    cleanup();
    useApp.setState({ runtime: runtimeReady({ thinking: true }), detail: chatDetail({ thinking: true }) });
    await renderChat();
    menu = await openMore();
    const thinking = within(menu).getByRole("menuitem", { name: "Thinking: Model's setting" });
    expect(thinking).toBeTruthy();
  });

  it("B1: More leaves the folder out in Full access, where the folder chip is in the row", async () => {
    ipcMock.getChatApprovalMode.mockResolvedValue("fullAccess");
    useApprovalMode.setState({ modes: { 1: "fullAccess" }, defaultMode: "ask" });
    await renderChat();
    expect(document.querySelector("[data-folder-chip]")?.textContent).toContain("Whole computer");
    const menu = await openMore();
    expect(within(menu).queryByRole("menuitem", { name: /Folder:|Choose a folder/ })).toBeNull();
  });

  it("B1: Tools in More, and openToolsPanel, open the Tools panel and read its tools again", async () => {
    await renderChat();
    const callsBefore = ipcMock.listChatTools.mock.calls.length;
    const menu = await openMore();
    await act(async () => {
      fireEvent.click(within(menu).getByRole("menuitem", { name: "Tools (1)" }));
    });
    await waitFor(() => expect(screen.getByRole("dialog")).toBeTruthy());
    expect(ipcMock.listChatTools.mock.calls.length).toBeGreaterThan(callsBefore);

    // Close and reopen via openToolsPanel().
    await act(async () => {
      useHeader.getState().setToolsOpen(false);
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await act(async () => {
      await new Promise((r) => setTimeout(r, 0));
    });
    const callsBefore2 = ipcMock.listChatTools.mock.calls.length;
    await act(async () => {
      openToolsPanel();
    });
    await waitFor(() => expect(screen.getByRole("dialog")).toBeTruthy());
    expect(ipcMock.listChatTools.mock.calls.length).toBeGreaterThan(callsBefore2);
  });

  it("B1: the status chip opens the model line with Load, Try again and Model settings…", async () => {
    // [0.5.0 B3.1] When another model is loaded and the card shows, the compact header is quiet
    // (Model menu dots in place of the Not loaded chip) while the card has Load it; a waiting
    // switch keeps the status chip popover with Load.
    useApp.setState({ detail: chatDetail({ modelRef: B_MODEL }) });
    await renderChat();
    expect(document.querySelector("[data-header-quiet]")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Model menu" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Load it" })).toBeTruthy();

    // Failed -> Try again and Model settings…
    cleanup();
    useApp.setState({
      detail: chatDetail({ modelRef: A_MODEL }),
      runtime: runtimeReady({
        state: "failed",
        error: { code: "load_failed", message: "Out of memory.", nextStep: "", details: "" },
      }),
    });
    await renderChat();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Didn't load" }));
    });
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Model settings…" })).toBeTruthy();
  });

  it("B1: Panel beside the chat and Thinking in More act as the wide buttons do", async () => {
    useApp.setState({ runtime: runtimeReady({ thinking: true }), detail: chatDetail({ thinking: false }) });
    await renderChat();
    let menu = await openMore();
    await act(async () => {
      fireEvent.click(within(menu).getByRole("menuitemcheckbox", { name: "Panel beside the chat" }));
    });
    // Once the menu has let go of the focus.
    await waitFor(() => expect(useApp.getState().workbench.open).toBe(true));

    menu = await openMore();
    const trigger = within(menu).getByRole("menuitem", { name: "Thinking: Off" });
    await act(async () => {
      fireEvent.pointerMove(trigger);
      fireEvent.keyDown(trigger, { key: "ArrowRight" });
    });
    const mediumItem = await screen.findByRole("menuitemradio", { name: "Medium" });
    await act(async () => {
      fireEvent.click(mediumItem);
    });
    expect(ipcMock.setChatThinkingLevel).toHaveBeenCalledWith(1, "medium");
  });

  it("B1: at 56rem and wider the header is the wide one: the Tools trigger and More, no status chip", async () => {
    measure.setWidth(1000);
    await renderChat();
    const header = document.querySelector("header[data-chat-header]") as HTMLElement;
    expect(header.querySelector("[data-tools-button]")).toBeTruthy();
    expect(within(header).getByRole("button", { name: "More for this chat" })).toBeTruthy();
    expect(header.querySelector("[data-header-status]")).toBeNull();
    expect(within(header).queryByRole("button", { name: "System prompt" })).toBeNull();
    expect(within(header).queryByRole("button", { name: "Panel" })).toBeNull();
  });

  it("B2: a wide header has the folder, Thinking, the approval chip, Tools and More on the right, and no System prompt or Panel button", async () => {
    measure.setWidth(1000);
    useApp.setState({
      runtime: runtimeReady({ thinking: true }),
      detail: {
        ...chatDetail({ thinking: true }),
        messages: [
          {
            id: 1,
            parentId: null,
            role: "assistant",
            text: "ok",
            reasoning: null,
            status: "complete",
            modelRef: A_MODEL,
            promptTokens: 50,
            completionTokens: 10,
            tokensPerSecond: null,
            error: null,
            createdAt: 0,
            siblingIds: [1],
            imageIds: [],
            documents: [],
            toolCalls: [],
            toolResult: null,
          },
        ],
      },
    });
    await renderChat();
    const header = document.querySelector("header[data-chat-header]") as HTMLElement;
    const controls = header.querySelector("[data-header-controls]") as HTMLElement;
    const buttons = [...controls.querySelectorAll("button")];
    expect(buttons.map((b) => b.getAttribute("data-folder-chip") !== null ? "folder" : b.hasAttribute("data-tools-button") ? "tools" : b.getAttribute("data-header-more") !== null ? "more" : b.getAttribute("aria-label"))).toEqual([
      "folder",
      "Thinking: Model's setting",
      "Ask first",
      "tools",
      "more",
    ]);
    expect(within(header).queryByRole("button", { name: "System prompt" })).toBeNull();
    expect(within(header).queryByRole("button", { name: "Panel" })).toBeNull();
    const status = header.querySelector("[data-model-status]") as HTMLElement;
    expect(status.querySelector("[data-context-meter]")).toBeTruthy();
    expect(within(status).queryByRole("button", { name: /Thinking/ })).toBeNull();
  });

  it("B2: More in a wide header opens System prompt and toggles the Panel", async () => {
    measure.setWidth(1000);
    useApp.setState({ runtime: runtimeReady({ thinking: true }), detail: chatDetail({ thinking: true }) });
    await renderChat();
    let menu = await openMore();
    expect(within(menu).getAllByRole("menuitem").map((i) => i.textContent?.trim())).toEqual([
      "System prompt…",
      "Export chat…",
      "Repeat on a schedule…",
      "Archive",
    ]);
    const panelItem = within(menu).getByRole("menuitemcheckbox", { name: "Panel beside the chat" });
    expect(panelItem.getAttribute("aria-checked")).toBe("false");
    expect(within(menu).queryByRole("menuitem", { name: /Tools|Folder|Choose a folder/ })).toBeNull();
    expect(within(menu).queryByRole("menuitemcheckbox", { name: /Thinking/ })).toBeNull();
    expect(menu.querySelector("[data-usage-text]")).toBeNull();

    // Toggle Panel on and check ticked on reopen.
    await act(async () => {
      fireEvent.click(panelItem);
    });
    // Once the menu has let go of the focus.
    await waitFor(() => expect(useApp.getState().workbench.open).toBe(true));
    menu = await openMore();
    expect(within(menu).getByRole("menuitemcheckbox", { name: "Panel beside the chat" }).getAttribute("aria-checked")).toBe("true");

    // System prompt… opens the dialog.
    await act(async () => {
      fireEvent.click(within(menu).getByRole("menuitem", { name: "System prompt…" }));
    });
    await waitFor(() => expect(screen.getByRole("dialog")).toBeTruthy());
  });

  // [1.1.0 V5] The Enter that chose the row can still be held as the dialog opens on its first button.
  it.each(["System prompt…", "Export chat…", "Repeat on a schedule…"])(
    "V5: the held key that chose %s in More presses nothing in the dialog",
    async (row) => {
      measure.setWidth(1000);
      await renderChat();
      const menu = await openMore();
      await act(async () => void fireEvent.click(within(menu).getByRole("menuitem", { name: row })));
      const dialog = await screen.findByRole("dialog");
      await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
      const at = document.activeElement!;
      await waitFor(() => {
        for (const key of ["Enter", " "]) expect(fireEvent.keyDown(at, { key, repeat: true }), key).toBe(false);
      });
      fireEvent.keyUp(at, { key: "Enter" });
      expect(fireEvent.keyDown(at, { key: "Enter", repeat: true })).toBe(true);
    },
  );

  // [1.1.0 V2] More archives the chat, or brings it back; the chat stays open.
  it("V2: More archives the chat, then offers Unarchive, and the focus stays in the header", async () => {
    measure.setWidth(1000);
    useApp.setState({ activeChatId: 1 });
    await renderChat();
    const more = screen.getByRole("button", { name: "More for this chat" });
    let menu = await openMore();
    await act(async () => {
      fireEvent.click(within(menu).getByRole("menuitem", { name: "Archive" }));
    });
    expect(ipcMock.setChatArchived).toHaveBeenCalledWith(1, true);
    expect(useApp.getState().detail?.chat.archived).toBe(true);
    expect(useApp.getState().activeChatId).toBe(1);
    await waitFor(() => expect(document.activeElement).toBe(more));
    menu = await openMore();
    expect(within(menu).queryByRole("menuitem", { name: "Archive" })).toBeNull();
    await act(async () => {
      fireEvent.click(within(menu).getByRole("menuitem", { name: "Unarchive" }));
    });
    expect(ipcMock.setChatArchived).toHaveBeenLastCalledWith(1, false);
  });

  it("V2: the narrow header's More has Archive too, and a failure is said", async () => {
    ipcMock.setChatArchived.mockRejectedValueOnce({ code: "storage", message: "No.", nextStep: "", details: "" });
    await renderChat();
    const menu = await openMore();
    await act(async () => {
      fireEvent.click(within(menu).getByRole("menuitem", { name: "Archive" }));
    });
    expect(ipcMock.setChatArchived).toHaveBeenCalledWith(1, true);
    expect(useApp.getState().error?.message).toBe("No.");
  });

  it("B2: a wide header keeps Allow all, Full access, Whole computer and the Cloud mark in the row", async () => {
    measure.setWidth(1000);
    ipcMock.getChatApprovalMode.mockResolvedValue("allowAll");
    useApprovalMode.setState({ modes: { 1: "allowAll" }, defaultMode: "ask" });
    useApp.setState({ detail: chatDetail({ modelRef: CLOUD_MODEL, cloudHost: "openrouter.ai" }) });
    await renderChat();
    const header = document.querySelector("header[data-chat-header]") as HTMLElement;
    expect(within(header).getByRole("button", { name: "Allow all" }).textContent).toContain("Allow all");
    expect(header.querySelector("[data-cloud-mark]")).toBeTruthy();

    cleanup();
    ipcMock.getChatApprovalMode.mockResolvedValue("fullAccess");
    useApprovalMode.setState({ modes: { 1: "fullAccess" }, defaultMode: "ask" });
    await renderChat();
    const header2 = document.querySelector("header[data-chat-header]") as HTMLElement;
    expect(within(header2).getByRole("button", { name: "Full access" }).textContent).toContain("Full access");
    expect(header2.querySelector("[data-folder-chip]")?.textContent).toContain("Whole computer");
    expect(header2.querySelector("[data-cloud-mark]")).toBeTruthy();
  });

  it("B2: a wide header's usage line is crowded only while the chat's buttons are there", async () => {
    measure.setWidth(1000);
    await renderChat();
    expect(document.querySelector('[data-usage="one"]')).toBeTruthy();
    expect(document.querySelector('[data-usage="medium"]')).toBeNull();
    cleanup();
    useApp.setState({ detail: null });
    await renderChat();
    expect(document.querySelector('[data-usage="one"]')).toBeNull();
    expect(document.querySelector('[data-usage="medium"]')).toBeTruthy();
  });

  it("B1: with no chat open the compact header is Show chats, the model chip and the usage line, with no More and no status chip", async () => {
    useApp.setState({ detail: null });
    await renderChat({ chatListFolded: true });
    const header = document.querySelector("header[data-chat-header]") as HTMLElement;
    expect(within(header).getByRole("button", { name: /Show chats/ })).toBeTruthy();
    expect(within(header).getByRole("button", { name: "Model for this chat" })).toBeTruthy();
    expect(within(header).getByRole("button", { name: "Computer usage" })).toBeTruthy();
    expect(within(header).queryByRole("button", { name: "More for this chat" })).toBeNull();
    expect(header.querySelector("[data-header-status]")).toBeNull();
  });

  it("B1: More's folder item names the chat's folder as soon as the compact header shows, before More is opened", async () => {
    ipcMock.listApprovedFolders.mockResolvedValue([{ id: 1, path: "/work/harnessUI", chatId: 1 }]);
    await renderChat();
    // Loaded on mount before More is opened.
    await waitFor(() => expect(ipcMock.listApprovedFolders).toHaveBeenCalledWith(1));
    const menu = await openMore();
    expect(within(menu).getByRole("menuitem", { name: "Folder: harnessUI" })).toBeTruthy();
  });

  it("B1: openToolsPanel with no chat open does nothing, and the next chat's panel opens closed", async () => {
    useApp.setState({ detail: null });
    await renderChat();
    act(() => openToolsPanel());
    expect(useHeader.getState().toolsOpen).toBe(false);
    await act(async () => {
      useApp.setState({ detail: chatDetail() });
    });
    expect(useHeader.getState().toolsOpen).toBe(false);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("B1: with no chat open the compact header still mounts the model settings host: Settings for this model in the model menu opens its dialog", async () => {
    useApp.setState({ detail: null });
    await renderChat();
    const picker = screen.getByRole("button", { name: "Model for this chat" });
    await act(async () => {
      fireEvent.pointerDown(picker, { button: 0, ctrlKey: false });
    });
    const settingsBtn = screen.getAllByRole("menuitem", { name: /Settings for this model/ })[0] as HTMLElement;
    await act(async () => {
      fireEvent.click(settingsBtn);
    });
    await waitFor(() => expect(ipcMock.modelLoadInfo).toHaveBeenCalledWith("/models/a.gguf"));
  });
});
