import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { RuntimeStatus } from "../lib/types";
import type { Run } from "./studio/types";
import { RUN } from "./studio/fixtures/models";

vi.mock("../lib/ipc", () => ({
  isTauri: () => false,
  listChats: vi.fn(),
  countChats: vi.fn(),
  appInfo: vi.fn(async () => ({
    name: "harnessUI",
    version: "0.6.5",
    identifier: "app.harnessui",
    os: "linux",
    arch: "x86_64",
    commit: "",
    upgradeCopies: false,
  })),
}));
vi.mock("./studio/api");
// [0.5.0 B20.3] The one Mac check, switched by a test (the sidebar hands it to the words as it is).
const platform = vi.hoisted(() => ({ mac: false }));
vi.mock("../lib/shortcut", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/shortcut")>();
  return {
    ...real,
    get isMac() {
      return platform.mac;
    },
  };
});

const ipc = await import("../lib/ipc");
const { Sidebar, SECTION_BUTTON } = await import("./Sidebar");
const { ICON_BUTTON, SECONDARY_BUTTON } = await import("./studio/styles");
const { useApp } = await import("../store/app");
const { useStudio } = await import("../store/studio");
const { useProjects } = await import("../store/projects");

function status(patch: Partial<RuntimeStatus>): RuntimeStatus {
  return {
    state: "ready",
    backend: "vulkan",
    device: "Vulkan0",
    modelPath: "/models/a.gguf",
    modelName: "a.gguf",
    progress: 1,
    stage: null,
    nCtx: 8192,
    supportsTools: true,
    preserveReasoning: false,
    thinking: false,
    speedTps: null,
    slow: false,
    vision: false,
    offloadedLayers: null,
    totalLayers: null,
    error: null,
    loadStage: null,
    adjustments: [],
    ctxSource: null,
    settingsChanged: false,
    reloadWaiting: false,
    unloadedPath: null,
    placement: null,
    ...patch,
  };
}

/** The model chip at the bottom of the chat list. */
function chip(): string {
  return screen.getByRole("button", { name: /a\.gguf|No model loaded|did not load/ }).textContent ?? "";
}

describe("the sidebar's model chip, in plain words", () => {
  afterEach(cleanup);

  function show(rt: RuntimeStatus | null) {
    useApp.setState({ runtime: rt, chats: [], activeChatId: null, search: "" });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }

  it("names where the model runs, never the backend's identifier or device id", () => {
    show(status({}));
    expect(chip()).toBe("a.ggufGraphics card (Vulkan)");
    cleanup();
    show(status({ backend: "cpu", device: null }));
    expect(chip()).toBe("a.ggufProcessor only (slower)");
    expect(document.body.textContent).not.toMatch(/vulkan|Vulkan0/);
  });

  it("says loading, unloaded and nothing loaded with capitals and the model's name", () => {
    show(status({ state: "starting" }));
    expect(chip()).toBe("a.ggufLoading…");
    cleanup();
    show(status({ state: "stopped", modelPath: null, modelName: null, unloadedPath: "/models/a.gguf" }));
    expect(chip()).toBe("a.ggufUnloaded to free memory");
    cleanup();
    show(null);
    expect(chip()).toBe("No model loadedRuns on this computer");
    cleanup();
    show(status({ state: "failed" }));
    expect(chip()).toBe("The model did not loadRuns on this computer");
  });

  it("names a catalog model by the catalog, with the file name first in the tooltip (0.4.0)", () => {
    useApp.setState({ modelOptions: [{ ref: "local:/models/a.gguf", label: "a.gguf", source: "local" as const, contextLength: null, friendlyName: "Fancy 4B" }] });
    show(status({}));
    const name = screen.getByText("Fancy 4B");
    expect(name.closest("button")?.getAttribute("data-tip")).toBe("a.gguf · /models/a.gguf");
    cleanup();
    useApp.setState({ modelOptions: [] });
    show(status({}));
    expect(screen.getByText("a.gguf").closest("button")?.getAttribute("data-tip")).toBe("/models/a.gguf");
  });

  // A GGUF named with a right-to-left override reads reversed unless the name is escaped
  // (the header's model menu does the same).
  it("shows the model's name and path with hidden and right-to-left characters as codes", () => {
    show(status({ modelName: "X-\u202Efuug.Q4_K_M.gguf\u200B", modelPath: "/models/X-\u202Efuug.Q4_K_M.gguf\u200B" }));
    const name = screen.getByText("X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B}");
    expect(name.tagName).toBe("BDI");
    expect(name.getAttribute("dir")).toBe("ltr");
    expect(name.closest("button")?.getAttribute("data-tip")).toBe("/models/X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B}");
    expect(new XMLSerializer().serializeToString(document.body)).not.toMatch(/[\u202E\u200B]/);
    cleanup();
    show(status({ state: "stopped", modelPath: null, modelName: null, unloadedPath: "/models/X-\u202Efuug.Q4_K_M.gguf" }));
    const unloaded = screen.getByText("X-\\u{202E}fuug.Q4_K_M.gguf");
    expect(unloaded.tagName).toBe("BDI");
    expect(unloaded.getAttribute("dir")).toBe("ltr");
    expect(new XMLSerializer().serializeToString(document.body)).not.toMatch(/[\u202E\u200B]/);
  });
});

// [0.0.7 P6] A reply waiting for an approval, or running, in a chat that is not open was
// invisible: its card is drawn in its own chat only. The chat list marks such chats.
describe("the chat list's marks for replies", () => {
  afterEach(cleanup);

  const chats = [
    { id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null },
    { id: 2, title: "Holiday plans", updatedAt: 0, snippet: null },
  ];
  const card = {
    id: "card-1",
    chatId: 1,
    callId: "c1",
    server: "terminal",
    tool: "run_command",
    summary: "Run a command",
    preview: "make",
    card: "grantable" as const,
    reason: "normal" as const,
  };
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

  function row(title: string): HTMLElement {
    return screen.getByText(title).closest("button") as HTMLElement;
  }

  function show(patch: Partial<ReturnType<typeof useApp.getState>>) {
    useApp.setState({
      runtime: null,
      chats: chats as never,
      activeChatId: 2,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      ...patch,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }

  it("marks a chat whose reply waits for an approval, in words a screen reader says too", () => {
    show({ approvals: [card], generation: turn(1) });
    expect(row("Install the toolchain").textContent).toContain("Waiting for your approval");
    expect(row("Install the toolchain").querySelector("[data-chat-mark='waiting']")).toBeTruthy();
    // Waiting says more than running: one mark.
    expect(row("Install the toolchain").querySelector("[data-chat-mark='running']")).toBeNull();
    expect(row("Holiday plans").querySelector("[data-chat-mark]")).toBeNull();
  });

  it("marks the chat whose reply is running, also one this window did not start", () => {
    show({ generation: turn(1) });
    expect(row("Install the toolchain").textContent).toContain("A reply is running");
    expect(row("Install the toolchain").querySelector("[data-chat-mark='running']")).toBeTruthy();
    expect(row("Holiday plans").querySelector("[data-chat-mark]")).toBeNull();
    cleanup();
    show({ runningTurn: 2 });
    expect(row("Holiday plans").querySelector("[data-chat-mark='running']")).toBeTruthy();
    expect(row("Install the toolchain").querySelector("[data-chat-mark]")).toBeNull();
    cleanup();
    show({});
    expect(document.querySelector("[data-chat-mark]")).toBeNull();
  });
});

// 0.1.0 Studio: its button sits beside Models and Settings and says how many runs are
// working; going to a chat (or starting one) leaves Studio.
describe("the Studio button", () => {
  afterEach(cleanup);

  const chats = [{ id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null }];

  function run(patch: Partial<Run>): Run {
    return { ...RUN, ...patch };
  }

  function show(patch: Partial<ReturnType<typeof useApp.getState>> = {}) {
    useApp.setState({
      runtime: null,
      chats: chats as never,
      activeChatId: null,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      ...patch,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }

  it("lists Chat, Studio and Voice as tabs, and counts working runs on Studio", async () => {
    useStudio.setState({ view: "chat", live: { r1: run({ status: "waiting", watching: true }) } });
    show();
    expect(screen.getAllByRole("tab").map((t) => t.getAttribute("aria-label") ?? t.textContent)).toEqual([
      "Chat",
      "Studio, 1 picture or video being made",
      "Voice",
    ]);
    const studio = screen.getByRole("tab", { name: "Studio, 1 picture or video being made" });
    expect(studio.title).toBe("");
    const badge = within(studio).getByText("1");
    expect(badge).toBeTruthy();
    expect(badge.className).not.toContain("absolute");
    await act(async () => {
      studio.focus();
    });
    expect((await screen.findByRole("tooltip")).textContent).toBe("Studio (Ctrl+G) · 1 picture or video being made");
  });

  it("puts Studio's number inside the tab and says what is being made", async () => {
    useStudio.setState({
      view: "chat",
      live: {
        r1: run({ status: "running", watching: true }),
        r2: run({ id: "r2", status: "waiting", watching: true }),
      },
    });
    show();
    const studio = screen.getByRole("tab", { name: "Studio, 2 pictures or videos being made" });
    const badge = within(studio).getByText("2");
    expect(badge.className).not.toContain("absolute");
    expect(badge.className).toContain("text-xs");
    await act(async () => {
      studio.focus();
    });
    expect((await screen.findByRole("tooltip")).textContent).toBe("Studio (Ctrl+G) · 2 pictures or videos being made");
  });

  it("counts pictures or videos being made", () => {
    useStudio.setState({ view: "chat", live: { r1: run({ status: "running", watching: true }) } });
    show();
    expect(screen.getByRole("tab", { name: "Studio, 1 picture or video being made" })).toBeTruthy();
  });

  it("says only its name when nothing works, and opens Studio", () => {
    useStudio.setState({ view: "chat", live: { r1: run({ status: "done" }) } });
    show();
    const studio = screen.getByRole("tab", { name: "Studio" });
    expect(studio.textContent).toBe("Studio");
    fireEvent.click(studio);
    expect(useStudio.getState().view).toBe("studio");
  });

  it("while Studio is shown, only the Studio tab is selected, not the open chat", () => {
    useStudio.setState({ view: "studio", live: {} });
    show({ activeChatId: 1 });
    const chat = screen.getByRole("button", { name: "Install the toolchain" });
    const row = chat.parentElement as HTMLElement;
    expect(chat.getAttribute("aria-current")).toBeNull();
    expect(row.className).not.toContain("before:bg-accent");
    expect(screen.getByRole("tab", { name: "Studio" }).getAttribute("aria-selected")).toBe("true");
    // Back in the chat, the open chat is current again, with its accent.
    act(() => useStudio.getState().showChat());
    expect(chat.getAttribute("aria-current")).toBe("page");
    expect(row.className).toContain("before:bg-accent");
    expect(screen.getByRole("tab", { name: "Studio" }).getAttribute("aria-selected")).toBe("false");
  });

  // [0.2.0 U9] Design 10.4: in Studio the gradient is Create's alone; New chat is not Studio's
  // primary action, so there it is a quiet button (critique §2.5).
  it("in Studio, New chat gives the gradient up to Studio's Create", () => {
    useStudio.setState({ view: "studio", live: {} });
    show();
    const newChat = screen.getByRole("button", { name: "New chat" });
    expect(newChat.className).not.toContain("btn-primary");
    act(() => useStudio.getState().showChat());
    expect(screen.getByRole("button", { name: "New chat" }).className).toContain("btn-primary");
  });

  it("a chat click or New chat leaves Studio", () => {
    const openChat = vi.fn(async () => undefined);
    const newChat = vi.fn(async () => undefined);
    const original = useApp.getState();
    try {
      useStudio.setState({ view: "studio", live: {} });
      show({ openChat, newChat });
      fireEvent.click(screen.getByText("Install the toolchain"));
      expect(useStudio.getState().view).toBe("chat");
      expect(openChat).toHaveBeenCalledWith(1);
      useStudio.setState({ view: "studio" });
      fireEvent.click(screen.getByRole("button", { name: "New chat" }));
      expect(useStudio.getState().view).toBe("chat");
      expect(newChat).toHaveBeenCalledTimes(1);
    } finally {
      useApp.setState({ openChat: original.openChat, newChat: original.newChat });
    }
  });
});

// [0.3.0 F6] Rename and Delete were `display: none` until the pointer was over their row, and a
// button that is not drawn takes no focus: no key and no touch reached them. And a rename or a
// delete that failed said nothing.
describe("a chat's Rename and Delete", () => {
  afterEach(cleanup);

  const chats = [
    { id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null },
    { id: 2, title: "Holiday plans", updatedAt: 0, snippet: null },
  ];
  const failure = {
    code: "storage",
    message: "The chat could not be changed.",
    nextStep: "Try again.",
    details: "disk I/O error",
  };

  function show(patch: Partial<ReturnType<typeof useApp.getState>> = {}) {
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({
      runtime: null,
      chats: chats as never,
      activeChatId: 2,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      error: null,
      ...patch,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }

  it("stay in the tab order, after their chat, and show while focus is in its row", () => {
    show();
    const open = screen.getByRole("button", { name: "Install the toolchain" });
    const rename = screen.getByRole("button", { name: "Rename Install the toolchain" });
    const remove = screen.getByRole("button", { name: "Delete Install the toolchain" });
    // Never `display: none`: a button that is not drawn takes no focus.
    for (const b of [rename, remove]) {
      expect(b.tagName).toBe("BUTTON");
      expect(b.getAttribute("tabindex")).not.toBe("-1");
      expect(b.classList.contains("hidden"), "display: none").toBe(false);
    }
    // Both sit in one box at the end of the chat's row, see-through until they are wanted.
    const actions = rename.parentElement as HTMLElement;
    expect(remove.parentElement).toBe(actions);
    expect(actions.parentElement).toBe(open.parentElement);
    expect(actions.classList.contains("hidden"), "display: none").toBe(false);
    expect(actions.classList.contains("opacity-0")).toBe(true);
    // Shown on hover and while focus is in the row (on the chat or on either of them).
    expect(actions.closest(".group")).toBe(open.closest("li"));
    expect(actions.className).toContain("group-hover:opacity-100");
    expect(actions.className).toContain("group-focus-within:opacity-100");
    // Where nothing can hover (a touch screen) they are always shown.
    expect(actions.className).toContain("[@media(hover:none)]:opacity-100");
    // The chat's button leaves them room whenever they show, so they never cover its title.
    for (const when of ["group-hover", "group-focus-within", "[@media(hover:none)]"]) {
      expect(open.className.split(" ").some((c) => c.startsWith(`${when}:pr-`)), when).toBe(true);
    }
    // Tab goes from the chat to its Pin, to its Rename, to its Delete, then to the next chat.
    const pin = screen.getByRole("button", { name: "Pin Install the toolchain" });
    const order = screen.getAllByRole("button");
    const at = order.indexOf(open);
    expect(order.slice(at, at + 5)).toEqual([
      open,
      pin,
      rename,
      remove,
      screen.getByRole("button", { name: "Holiday plans" }),
    ]);
  });

  it("a rename that fails shows the error and leaves the old title", async () => {
    const renameChat = vi.fn(async () => {
      throw failure;
    });
    const original = useApp.getState();
    try {
      show({ renameChat });
      fireEvent.click(screen.getByRole("button", { name: "Rename Install the toolchain" }));
      const title = screen.getByRole("textbox", { name: "Chat title" });
      fireEvent.change(title, { target: { value: "Set up the compiler" } });
      await act(async () => {
        fireEvent.submit(title.closest("form") as HTMLFormElement);
      });
      expect(renameChat).toHaveBeenCalledWith(1, "Set up the compiler");
      expect(useApp.getState().error).toEqual(failure);
      expect(screen.getByRole("button", { name: "Install the toolchain" })).toBeTruthy();
      expect(screen.queryByText("Set up the compiler")).toBeNull();
    } finally {
      useApp.setState({ renameChat: original.renameChat, error: null });
    }
  });

  it("a delete that fails shows the error and keeps the chat in the list", async () => {
    const deleteChat = vi.fn(async () => {
      throw failure;
    });
    const original = useApp.getState();
    try {
      show({ deleteChat });
      fireEvent.click(screen.getByRole("button", { name: "Delete Install the toolchain" }));
      await act(async () => {
        fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete chat" }));
      });
      expect(deleteChat).toHaveBeenCalledWith(1);
      expect(useApp.getState().error).toEqual(failure);
      expect(screen.getByRole("button", { name: "Install the toolchain" })).toBeTruthy();
    } finally {
      useApp.setState({ deleteChat: original.deleteChat, error: null });
    }
  });

  // [0.3.0 F6 fix round 1] The same for a click on a chat and for New chat.
  it("a chat that cannot be opened, and a new chat that cannot be started, show the error", async () => {
    const notStarted = { ...failure, message: "The chat could not be started." };
    const openChat = vi.fn(async () => {
      throw failure;
    });
    const newChat = vi.fn(async () => {
      throw notStarted;
    });
    const original = useApp.getState();
    try {
      show({ openChat, newChat });
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Install the toolchain" }));
      });
      expect(openChat).toHaveBeenCalledWith(1);
      expect(useApp.getState().error).toEqual(failure);
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "New chat" }));
      });
      expect(newChat).toHaveBeenCalledTimes(1);
      expect(useApp.getState().error).toEqual(notStarted);
    } finally {
      useApp.setState({ openChat: original.openChat, newChat: original.newChat, error: null });
    }
  });
});

// [0.3.0 F6 fix round 1] Now that the keyboard reaches Rename and Delete, the focus must not fall
// to the page when the edit box or the deleted chat's row goes away: the next Tab would start
// again from the top of the window.
describe("where the focus goes after a rename or a delete", () => {
  const original = useApp.getState();
  afterEach(() => {
    cleanup();
    useApp.setState({ renameChat: original.renameChat, deleteChat: original.deleteChat });
  });

  const three = [
    { id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null },
    { id: 2, title: "Holiday plans", updatedAt: 0, snippet: null },
    { id: 3, title: "Sourdough schedule", updatedAt: 0, snippet: null },
  ];

  /** The list with `chats`; a delete takes its chat out of the list, as the app's does. */
  function show(chats = three) {
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({
      runtime: null,
      chats: chats as never,
      activeChatId: null,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      error: null,
      renameChat: vi.fn(async () => undefined),
      deleteChat: vi.fn(async (id: number) => {
        useApp.setState({ chats: useApp.getState().chats.filter((c) => c.id !== id) });
      }),
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }

  const row = (title: string) => screen.getByRole("button", { name: title });

  /** A rename started from the chat's Rename button, as Enter on it does: the title's box. */
  function startRename(title: string): HTMLElement {
    fireEvent.click(screen.getByRole("button", { name: `Rename ${title}` }));
    return screen.getByRole("textbox", { name: "Chat title" });
  }

  /** The question's box hands the focus on a moment after it closes. */
  const closed = () => act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)));

  /** Delete on the chat's row, then Delete chat in the question. */
  async function deleteChat(title: string) {
    fireEvent.click(screen.getByRole("button", { name: `Delete ${title}` }));
    await act(async () => {
      fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete chat" }));
    });
    await closed();
    expect(screen.queryByRole("button", { name: title })).toBeNull();
  }

  it("after a rename is saved, it is back on that chat", async () => {
    show();
    const box = startRename("Holiday plans");
    expect(document.activeElement).toBe(box);
    fireEvent.change(box, { target: { value: "Summer plans" } });
    await act(async () => {
      fireEvent.submit(box.closest("form") as HTMLFormElement);
    });
    expect(useApp.getState().renameChat).toHaveBeenCalledWith(2, "Summer plans");
    expect(document.activeElement).toBe(row("Holiday plans"));
  });

  it("after a rename is cancelled with Escape, it is back on that chat", () => {
    show();
    const box = startRename("Holiday plans");
    fireEvent.keyDown(box, { key: "Escape" });
    expect(screen.queryByRole("textbox", { name: "Chat title" })).toBeNull();
    expect(useApp.getState().renameChat).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(row("Holiday plans"));
  });

  it("stays where a click elsewhere put it, which also ends the rename", () => {
    show();
    startRename("Holiday plans");
    const search = screen.getByRole("textbox", { name: "Search chats" });
    // A click on another field moves the focus there, and the title's box loses it.
    act(() => search.focus());
    expect(screen.queryByRole("textbox", { name: "Chat title" })).toBeNull();
    expect(document.activeElement).toBe(search);
  });

  it("is not moved after a rename started with a double click on the title", () => {
    show();
    fireEvent.doubleClick(row("Holiday plans"));
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Chat title" }), { key: "Escape" });
    expect(screen.queryByRole("textbox", { name: "Chat title" })).toBeNull();
    expect(document.activeElement).toBe(document.body);
  });

  it("after a delete, it is on the chat that followed", async () => {
    show();
    await deleteChat("Holiday plans");
    expect(useApp.getState().deleteChat).toHaveBeenCalledWith(2);
    expect(document.activeElement).toBe(row("Sourdough schedule"));
  });

  it("after the last chat of the list is deleted, it is on the one before it", async () => {
    show();
    await deleteChat("Sourdough schedule");
    expect(document.activeElement).toBe(row("Holiday plans"));
  });

  it("after the only chat is deleted, it is on New chat", async () => {
    show([three[0]!]);
    await deleteChat("Install the toolchain");
    expect(screen.getByText("No chats yet.")).toBeTruthy();
    expect(document.activeElement).toBe(row("New chat"));
  });

  it("after Cancel in the question, it is back on the Delete button that asked", async () => {
    show();
    const asked = screen.getByRole("button", { name: "Delete Holiday plans" });
    fireEvent.click(asked);
    fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancel" }));
    await closed();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(useApp.getState().deleteChat).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(asked);
  });
});

// 0.3.0 Voice: the third section's button sits between Studio and Settings; going to a chat (or
// starting one) leaves Voice, as it leaves Studio.
describe("the Voice button", () => {
  afterEach(cleanup);

  const chats = [{ id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null }];

  function show(patch: Partial<ReturnType<typeof useApp.getState>> = {}) {
    useApp.setState({
      runtime: null,
      chats: chats as never,
      activeChatId: null,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      ...patch,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }

  it("has Voice as a tab after Studio, says its shortcut, and opens Voice", () => {
    useStudio.setState({ view: "chat", live: {} });
    show();
    expect(screen.getAllByRole("tab").map((t) => t.textContent)).toEqual(["Chat", "Studio", "Voice"]);
    const voice = screen.getByRole("tab", { name: "Voice" });
    expect(voice.getAttribute("data-tip")).toBe("Voice (Ctrl+J)");
    expect(voice.getAttribute("aria-selected")).toBe("false");
    fireEvent.click(voice);
    expect(useStudio.getState().view).toBe("voice");
    expect(voice.getAttribute("aria-selected")).toBe("true");
  });

  it("moves between the tabs with the arrow keys and Home and End, and shows each section it reaches", () => {
    useStudio.setState({ view: "chat", live: {} });
    show();
    const chatTab = screen.getByRole("tab", { name: "Chat" });
    expect(chatTab.tabIndex).toBe(0);
    expect(screen.getByRole("tab", { name: "Studio" }).tabIndex).toBe(-1);
    chatTab.focus();
    fireEvent.keyDown(chatTab, { key: "ArrowRight" });
    expect(useStudio.getState().view).toBe("studio");
    expect(document.activeElement).toBe(screen.getByRole("tab", { name: "Studio" }));
    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "End" });
    expect(useStudio.getState().view).toBe("voice");
    expect(document.activeElement).toBe(screen.getByRole("tab", { name: "Voice" }));
    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "ArrowRight" });
    expect(useStudio.getState().view).toBe("chat");
    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "ArrowLeft" });
    expect(useStudio.getState().view).toBe("voice");
    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "Home" });
    expect(useStudio.getState().view).toBe("chat");
  });
  it("while Voice is shown, only the Voice tab is selected: not Studio's, not the open chat", () => {
    useStudio.setState({ view: "voice", live: {} });
    show({ activeChatId: 1 });
    const chat = screen.getByRole("button", { name: "Install the toolchain" });
    const row = chat.parentElement as HTMLElement;
    expect(screen.getByRole("tab", { name: "Voice" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("tab", { name: "Studio" }).getAttribute("aria-selected")).toBe("false");
    expect(chat.getAttribute("aria-current")).toBeNull();
    expect(row.className).not.toContain("before:bg-accent");
    // In Studio, the Voice button is not current.
    act(() => useStudio.getState().showStudio());
    expect(screen.getByRole("tab", { name: "Voice" }).getAttribute("aria-selected")).toBe("false");
    // Back in the chat, the open chat is current again.
    act(() => useStudio.getState().showChat());
    expect(chat.getAttribute("aria-current")).toBe("page");
    expect(screen.getByRole("tab", { name: "Voice" }).getAttribute("aria-selected")).toBe("false");
  });

  // As in Studio (design 10.4): the gradient is the section's own main button's, so New chat is
  // a quiet button while Voice is shown.
  it("in Voice, New chat is a quiet button", () => {
    useStudio.setState({ view: "voice", live: {} });
    show();
    expect(screen.getByRole("button", { name: "New chat" }).className).not.toContain("btn-primary");
    act(() => useStudio.getState().showChat());
    expect(screen.getByRole("button", { name: "New chat" }).className).toContain("btn-primary");
  });

  it("a chat click or New chat leaves Voice", () => {
    const openChat = vi.fn(async () => undefined);
    const newChat = vi.fn(async () => undefined);
    const original = useApp.getState();
    try {
      useStudio.setState({ view: "voice", live: {} });
      show({ openChat, newChat });
      fireEvent.click(screen.getByText("Install the toolchain"));
      expect(useStudio.getState().view).toBe("chat");
      expect(openChat).toHaveBeenCalledWith(1);
      useStudio.setState({ view: "voice" });
      fireEvent.click(screen.getByRole("button", { name: "New chat" }));
      expect(useStudio.getState().view).toBe("chat");
      expect(newChat).toHaveBeenCalledTimes(1);
    } finally {
      useApp.setState({ openChat: original.openChat, newChat: original.newChat });
    }
  });
});

// [0.3.0 C4] The sidebar in Studio's look: the open chat is a card on the list, the top row's
// buttons are Studio's small icon buttons with one shared look, and the delete question's
// buttons are Studio's. The look only: names, order and what each button does are as they were.
describe("the sidebar's look, as Studio's (0.3.0)", () => {
  afterEach(cleanup);

  const chats = [
    { id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null },
    { id: 2, title: "Holiday plans", updatedAt: 0, snippet: null },
  ];

  function show(view: "chat" | "studio" = "chat") {
    useStudio.setState({ view, live: {} });
    useApp.setState({
      runtime: null,
      chats: chats as never,
      activeChatId: 2,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      error: null,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }
  const classes = (e: Element | null) => (e as HTMLElement).className.split(" ");

  it("draws Models, Studio, Voice and Settings with one shared look, the section shown in the accent", () => {
    show("studio");
    // Studio's small icon button, and the accent while `aria-current="page"` (as a pressed
    // toggle of Studio's top bar), which hover's grey does not look like.
    for (const c of [...ICON_BUTTON.split(" "), "relative", "aria-[current=page]:bg-accent/10", "aria-[current=page]:text-accent"]) {
      expect(SECTION_BUTTON.split(" "), c).toContain(c);
    }
    for (const name of ["Models", "Settings"]) {
      expect(screen.getByRole("button", { name }).className, name).toBe(SECTION_BUTTON);
    }
    expect(screen.getByRole("tab", { name: "Studio" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("button", { name: "Settings" }).hasAttribute("aria-current")).toBe(false);
  });

  it("draws the open chat as a card on the list, with its accent bar, and no other chat", () => {
    show();
    const open = screen.getByRole("button", { name: "Holiday plans" }).parentElement;
    const other = screen.getByRole("button", { name: "Install the toolchain" }).parentElement;
    for (const c of ["bg-surface", "shadow-soft", "before:bg-accent"]) {
      expect(classes(open), c).toContain(c);
      expect(classes(other), c).not.toContain(c);
    }
    expect(classes(open)).not.toContain("bg-bg-muted");
    // In a dark theme the surface is almost the list's own ground, and a chat under the pointer
    // would be brighter than the open one: there the open chat keeps the muted ground it had.
    // Dark is the theme chosen in Settings, or the system's unless light is chosen (the two
    // rules of styles.css; jsdom has no stylesheet, the preview harness measures the colours).
    for (const c of [
      "[:root[data-theme=dark]_&]:bg-bg-muted",
      "[@media(prefers-color-scheme:dark)]:[:root:not([data-theme=light])_&]:bg-bg-muted",
    ]) {
      expect(classes(open), c).toContain(c);
      expect(classes(other), c).not.toContain(c);
    }
  });

  it("writes the day headings as meta text, not as small capitals", () => {
    show();
    const heading = document.querySelector("nav li[aria-hidden]");
    expect(heading?.textContent).toBeTruthy();
    expect(classes(heading)).toContain("text-meta");
    expect((heading as HTMLElement).className).not.toMatch(/uppercase|text-\[11px\]/);
  });

  it("draws a chat's Pin, Rename and Delete as icon buttons that fit the room their row leaves", () => {
    show();
    const pin = screen.getByRole("button", { name: "Pin Holiday plans" });
    const rename = screen.getByRole("button", { name: "Rename Holiday plans" });
    const remove = screen.getByRole("button", { name: "Delete Holiday plans" });
    for (const b of [pin, rename, remove]) for (const c of ICON_BUTTON.split(" ")) expect(classes(b), c).toContain(c);
    // Three buttons of 1.75rem: the 5.25rem the chat's own button leaves while they show.
    expect(classes(rename)).toContain("size-7");
    expect(classes(screen.getByRole("button", { name: "Holiday plans" }))).toContain("group-hover:pr-21");
    // Delete's icon takes the danger colour under the pointer. On the icon, by the button's own
    // group: a colour on the button would lose to the icon button's hover colour.
    expect(classes(remove)).toContain("group/delete");
    expect(remove.querySelector("svg")?.classList.contains("group-hover/delete:text-danger")).toBe(true);
    expect(rename.querySelector("svg")?.classList.contains("group-hover/delete:text-danger")).toBe(false);
  });

  it("asks before a delete with Studio's buttons", () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Delete Holiday plans" }));
    const question = screen.getByRole("alertdialog", { name: "Delete this chat?" });
    expect(within(question).getByRole("button", { name: "Cancel" }).className).toBe(SECONDARY_BUTTON);
    const remove = within(question).getByRole("button", { name: "Delete chat" });
    // WW2 R2-24: the theme's words on the red (white was 2.8:1 on dark's light red).
    for (const c of ["rounded-lg", "bg-danger", "text-danger-fg", "font-medium", "focus-visible:ring-2"]) {
      expect(classes(remove), c).toContain(c);
    }
    // Cancel first, then Delete chat, as before.
    expect(within(question).getAllByRole("button").map((b) => b.textContent)).toEqual(["Cancel", "Delete chat"]);
  });

  // [0.6.5 E2.5] Replaces E2.1's interim test: after E2.2 removes tool details on delete,
  // the delete dialog explains what is removed and what the audit log keeps.
  it("the delete question says what the audit log keeps after a delete", () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Delete Holiday plans" }));
    const question = screen.getByRole("alertdialog", { name: "Delete this chat?" });
    expect(question.textContent).toContain("Its messages, attached files and pictures are removed from this computer.");
    expect(question.textContent).toContain(
      "The audit log keeps only that a tool was used, its decision and when — never what the tool was given or returned.",
    );
    expect(question.textContent).toContain("This cannot be undone.");
    expect(question.textContent).not.toContain("Copies made before an app update");
  });

  it("shows the copies line only when copies exist", async () => {
    vi.mocked(ipc.appInfo).mockResolvedValueOnce({
      name: "harnessUI",
      version: "0.6.5",
      identifier: "app.harnessui",
      os: "linux",
      arch: "x86_64",
      commit: "",
      upgradeCopies: true,
    });
    show();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Delete Holiday plans" }));
    });
    const question = screen.getByRole("alertdialog", { name: "Delete this chat?" });
    expect(question.textContent).toContain("Copies made before an app update may still hold this chat");
  });
});

// [0.6.5 B13.4] Pinned group, pin/unpin row button, screen reader mark, and search order.
describe("pinned chats in the sidebar", () => {
  const original = useApp.getState();
  afterEach(() => {
    cleanup();
    useApp.setState({ setChatPinned: original.setChatPinned, search: "" });
  });

  const now = Date.now();

  it("shows a Pinned group first", () => {
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({
      runtime: null,
      chats: [
        { id: 2, title: "Old pinned", updatedAt: now - 40 * 86_400_000, snippet: null, pinnedAt: now - 1000 },
        { id: 1, title: "Fresh chat", updatedAt: now - 1000, snippet: null, pinnedAt: null },
      ],
      activeChatId: null,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
    const headings = Array.from(document.querySelectorAll("nav li[aria-hidden]")).map((el) => el.textContent);
    expect(headings).toEqual(["Pinned", "Today"]);
  });

  it("pins and unpins from the row", async () => {
    const setChatPinned = vi.fn(async (id: number, pinned: boolean) => {
      const cur = useApp.getState().chats.map((c) => (c.id === id ? { ...c, pinnedAt: pinned ? now : null } : c));
      useApp.setState({ chats: cur });
    });
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({
      runtime: null,
      chats: [{ id: 1, title: "Release checklist", updatedAt: now, snippet: null, pinnedAt: null }],
      activeChatId: null,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      setChatPinned,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
    const pinBtn = screen.getByRole("button", { name: "Pin Release checklist" });
    await act(async () => {
      fireEvent.click(pinBtn);
    });
    expect(setChatPinned).toHaveBeenCalledWith(1, true);
    const unpinBtn = screen.getByRole("button", { name: "Unpin Release checklist" });
    expect(document.activeElement).toBe(unpinBtn);
    await act(async () => {
      fireEvent.click(unpinBtn);
    });
    expect(setChatPinned).toHaveBeenLastCalledWith(1, false);
  });

  it("marks a pinned row for screen readers", () => {
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({
      runtime: null,
      chats: [{ id: 1, title: "Release checklist", updatedAt: now, snippet: null, pinnedAt: now }],
      activeChatId: null,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
    const row = document.querySelector('[data-chat-row="1"]')!;
    const mark = row.querySelector('[data-chat-mark="pinned"]');
    expect(mark).not.toBeNull();
    expect(mark?.textContent).toBe("Pinned");
  });

  it("shows the title only outside search", () => {
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({
      runtime: null,
      chats: [{ id: 1, title: "Release checklist", updatedAt: now, snippet: null, pinnedAt: now }],
      activeChatId: null,
      search: "release",
      approvals: [],
      generation: null,
      runningTurn: null,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
    // No group headings during search, but the pinned mark stays on the row.
    expect(document.querySelectorAll("nav li[aria-hidden]").length).toBe(0);
    expect(document.querySelector('[data-chat-mark="pinned"]')).not.toBeNull();
  });
});

// [0.5.0 B20.3] Every shortcut hint of the sidebar is written the way the computer writes keys:
// Ctrl on Windows and Linux, ⌘ on a Mac (the tooltips of Models, Settings, New chat, Studio and
// Voice, and the search box).
describe("the sidebar's shortcut hints", () => {
  afterEach(() => {
    cleanup();
    platform.mac = false;
  });

  function show() {
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({ runtime: null, chats: [], activeChatId: null, search: "", approvals: [], generation: null, runningTurn: null });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }

  const hints = async () => {
    const studio = screen.getByRole("tab", { name: "Studio" });
    await act(async () => {
      studio.focus();
    });
    const studioTip = (await screen.findByRole("tooltip")).textContent ?? "";
    return {
      models: screen.getByRole("button", { name: "Models" }).getAttribute("data-tip"),
      settings: screen.getByRole("button", { name: "Settings" }).getAttribute("data-tip"),
      newChat: screen.getByRole("button", { name: "New chat" }).getAttribute("data-tip"),
      studio: studioTip,
      voice: screen.getByRole("tab", { name: "Voice" }).getAttribute("data-tip"),
      search: screen.getByRole("textbox").getAttribute("placeholder"),
    };
  };

  it("writes Ctrl on a Windows computer", async () => {
    show();
    expect(await hints()).toEqual({
      models: "Models (Ctrl+M)",
      settings: "Settings (Ctrl+,)",
      newChat: "New chat (Ctrl+N)",
      studio: "Studio (Ctrl+G)",
      voice: "Voice (Ctrl+J)",
      search: "Search chats (Ctrl+K)",
    });
  });

  it("shows ⌘ in the tooltips on a Mac", async () => {
    platform.mac = true;
    show();
    expect(await hints()).toEqual({
      models: "Models (⌘M)",
      settings: "Settings (⌘,)",
      newChat: "New chat (⌘N)",
      studio: "Studio (⌘G)",
      voice: "Voice (⌘J)",
      search: "Search chats (⌘K)",
    });
    // Nothing in the sidebar still says Ctrl.
    for (const el of Array.from(document.querySelectorAll("[title], [data-tip], [placeholder]"))) {
      expect(
        `${el.getAttribute("title") ?? ""}${el.getAttribute("data-tip") ?? ""}${el.getAttribute("placeholder") ?? ""}`,
      ).not.toContain("Ctrl");
    }
  });
});

// [0.5.0 A6] The list asks for 500 chats. When exactly that many come back there may be older
// ones, and the row at the list's end loads 200 more; the search box says how many chats there
// are in all.
describe("older chats and the chat total", () => {
  const realLoadOlder = useApp.getState().loadOlderChats;
  const loadOlderChats = vi.fn(async () => undefined);
  const many = (n: number) =>
    Array.from({ length: n }, (_, i) => ({ id: i + 1, title: `Chat ${i + 1}`, updatedAt: 0, snippet: null }));
  // The row's rule is "as many chats came back as were asked for", whatever that number is (500 in
  // the app, then 700, 900 ...). So a short list stands in for a full one here: drawing 500 chats
  // takes the better part of a second, and a busy test machine turns that into a timeout.
  const PAGE = 20;

  afterEach(() => {
    cleanup();
    platform.mac = false;
    loadOlderChats.mockClear();
    vi.mocked(ipc.listChats).mockReset();
    vi.mocked(ipc.countChats).mockReset();
    useApp.setState({ loadOlderChats: realLoadOlder, chatLimit: 500, chatTotal: null });
  });

  function show(patch: Partial<ReturnType<typeof useApp.getState>> = {}) {
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({
      runtime: null,
      chats: many(PAGE) as never,
      chatLimit: PAGE,
      chatTotal: 734,
      activeChatId: null,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      error: null,
      loadOlderChats,
      ...patch,
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }

  const row = () => document.querySelector("[data-show-older]");

  it("offers older chats when the list is full", () => {
    show();
    const button = screen.getByRole("button", { name: "Show older chats" });
    expect(button).toBe(row());
    // After the last chat, inside the list's own scrolling column.
    const nav = screen.getByRole("navigation", { name: "Chat history" });
    expect(nav.contains(button)).toBe(true);
    const last = screen.getByRole("button", { name: `Chat ${PAGE}` });
    expect(last.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    fireEvent.click(button);
    expect(loadOlderChats).toHaveBeenCalledTimes(1);
  });

  it("goes on offering older chats while a page comes back full, and stops when one comes back short", () => {
    show({ chats: many(2 * PAGE) as never, chatLimit: 2 * PAGE });
    expect(row()).not.toBeNull();
    cleanup();
    // Fewer came back than were asked for: those were all the chats there are.
    show({ chats: many(PAGE + 14) as never, chatLimit: 2 * PAGE });
    expect(row()).toBeNull();
  });

  it("offers no older chats while searching or when the list is short", () => {
    // Searching: the list is what the search found, as many as 500 of them.
    show({ search: "ferry" });
    expect(row()).toBeNull();
    expect(screen.queryByText("Show older chats")).toBeNull();
    cleanup();
    // Short: fewer chats than were asked for.
    show({ chats: many(3) as never });
    expect(row()).toBeNull();
    expect(screen.queryByText("Show older chats")).toBeNull();
    cleanup();
    // None at all.
    show({ chats: [] });
    expect(row()).toBeNull();
  });

  it("takes a search of only spaces for no search, as the list does", () => {
    // The store reads "   " as no search and lists the plain list, which can be full.
    show({ search: "   " });
    expect(row()).not.toBeNull();
  });

  it("offers no older chats when the total says that the list holds every chat", () => {
    // Exactly as many came back as were asked for, and that is all there are: nothing is older.
    show({ chatTotal: PAGE });
    expect(row()).toBeNull();
    cleanup();
    show({ chatTotal: PAGE + 1 });
    expect(row()).not.toBeNull();
    cleanup();
    // The total could not be read: the row is offered, as the list being full says.
    show({ chatTotal: null });
    expect(row()).not.toBeNull();
  });

  it("says what failed when the older chats cannot be read", async () => {
    const failure = { code: "storage", message: "The chats could not be read.", nextStep: "Try again.", details: "x" };
    show({ loadOlderChats: vi.fn(async () => Promise.reject(failure)) as never });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Show older chats" }));
    });
    expect(useApp.getState().error).toEqual(failure);
    // The row stays, to try again.
    expect(row()).not.toBeNull();
  });

  // Pressing the row with the keyboard leaves the focus on it. If the row left the page while the
  // older chats loaded, the focus would fall to the page, and the next Tab would start again from
  // the top of the window (the sidebar's rename and delete take care of the same thing).
  it("keeps the pressed row, with the focus on it, while the older chats load", async () => {
    let answer: (rows: unknown[]) => void = () => undefined;
    vi.mocked(ipc.listChats).mockImplementation(
      () =>
        new Promise((resolve) => {
          answer = resolve as (rows: unknown[]) => void;
        }),
    );
    vi.mocked(ipc.countChats).mockResolvedValue(734);
    show({ loadOlderChats: realLoadOlder });
    const button = screen.getByRole("button", { name: "Show older chats" });
    button.focus();
    expect(document.activeElement).toBe(button);
    await act(async () => {
      fireEvent.click(button);
    });
    // The chats are on their way: the row is the same one, on the page, and has the focus.
    expect(ipc.listChats).toHaveBeenLastCalledWith(null, PAGE + 200);
    expect(document.querySelector("[data-show-older]")).toBe(button);
    expect(document.activeElement).toBe(button);
    // They come, as many as were asked for (there are more): still that row, still with the focus.
    await act(async () => {
      answer(many(PAGE + 200));
    });
    expect(screen.getByRole("button", { name: `Chat ${PAGE + 200}` })).toBeTruthy();
    expect(document.querySelector("[data-show-older]")).toBe(button);
    expect(document.activeElement).toBe(button);
    // The one test here that draws a long list (a press brings 200 more chats), so on a busy
    // machine it gets more than vitest's 5 seconds.
  }, 20_000);

  // The last press brings the last chats, and the row goes, since the list is whole. The focus has
  // nothing left to stay on, and goes to the first of the chats that came, where the reading goes on.
  it("gives the focus to the first of the older chats when the last of them come and the row goes", async () => {
    let answer: (rows: unknown[]) => void = () => undefined;
    vi.mocked(ipc.listChats).mockImplementation(
      () =>
        new Promise((resolve) => {
          answer = resolve as (rows: unknown[]) => void;
        }),
    );
    vi.mocked(ipc.countChats).mockResolvedValue(PAGE + 14);
    show({ loadOlderChats: realLoadOlder, chatTotal: PAGE + 14 + 100 });
    const button = screen.getByRole("button", { name: "Show older chats" });
    button.focus();
    await act(async () => {
      fireEvent.click(button);
    });
    // Fewer came back than were asked for: those were all the chats there are.
    await act(async () => {
      answer(many(PAGE + 14));
    });
    expect(row()).toBeNull();
    const first = document.querySelector(`[data-chat-row="${PAGE + 1}"]`);
    expect(first).not.toBeNull();
    expect(document.activeElement).toBe(first);
  });

  it("leaves the focus where it was put, when it is not on the row as the last chats come", async () => {
    let answer: (rows: unknown[]) => void = () => undefined;
    vi.mocked(ipc.listChats).mockImplementation(
      () =>
        new Promise((resolve) => {
          answer = resolve as (rows: unknown[]) => void;
        }),
    );
    vi.mocked(ipc.countChats).mockResolvedValue(PAGE + 14);
    show({ loadOlderChats: realLoadOlder });
    const button = screen.getByRole("button", { name: "Show older chats" });
    button.focus();
    await act(async () => {
      fireEvent.click(button);
    });
    // The person goes to the search box while the chats load.
    const box = screen.getByRole("textbox");
    box.focus();
    await act(async () => {
      answer(many(PAGE + 14));
    });
    expect(row()).toBeNull();
    expect(document.activeElement).toBe(box);
  });

  it("keeps the row, with the focus on it, when the older chats cannot be read", async () => {
    const failure = { code: "storage", message: "The chats could not be read.", nextStep: "Try again.", details: "x" };
    vi.mocked(ipc.listChats).mockRejectedValue(failure);
    vi.mocked(ipc.countChats).mockResolvedValue(734);
    show({ loadOlderChats: realLoadOlder });
    const button = screen.getByRole("button", { name: "Show older chats" });
    button.focus();
    await act(async () => {
      fireEvent.click(button);
    });
    expect(useApp.getState().error).toEqual(failure);
    expect(document.querySelector("[data-show-older]")).toBe(button);
    expect(document.activeElement).toBe(button);
  });

  it("puts the number of chats in the search box", () => {
    // No chats need drawing for this.
    show({ chats: [] });
    expect(screen.getByRole("textbox").getAttribute("placeholder")).toBe("Search 734 chats (Ctrl+K)");
    cleanup();
    platform.mac = true;
    show({ chats: [] });
    expect(screen.getByRole("textbox").getAttribute("placeholder")).toBe("Search 734 chats (⌘K)");
    cleanup();
    // Until it is known, the box does not guess.
    show({ chats: [], chatTotal: null });
    expect(screen.getByRole("textbox").getAttribute("placeholder")).toBe("Search chats (⌘K)");
  });

  it("0.6.6: clears chat search with the Clear search button and Escape key", () => {
    const setSearch = vi.fn();
    show({ chats: [], search: "hello", setSearch });
    fireEvent.click(screen.getByRole("button", { name: "Clear chat search" }));
    expect(setSearch).toHaveBeenCalledWith("");
    setSearch.mockClear();
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Escape" });
    expect(setSearch).toHaveBeenCalledWith("");
  });

  it("shows active and connecting split load status in RuntimeChip", () => {
    const baseRuntime = {
      state: "ready" as const,
      modelPath: "/models/qwen.gguf",
      modelName: "Qwen3-32B",
      backend: "vulkan" as const,
      device: "AMD Radeon RX 7600",
      progress: null,
      stage: null,
      loadStage: null,
      error: null,
      nCtx: 16384,
      ctxSource: null,
      supportsTools: true,
      preserveReasoning: false,
      thinking: false,
      vision: false,
      offloadedLayers: 32,
      totalLayers: 32,
      speedTps: 60,
      slow: false,
      settingsChanged: false,
      reloadWaiting: false,
      adjustments: [],
      placement: null,
      unloadedPath: null,
    };
    show({
      chats: [],
      runtime: {
        ...baseRuntime,
        split: { state: "active", peerName: "MacBook Air", localPercent: 58, remotePercent: 42 },
      },
    });
    expect(screen.getByText("Split · MacBook Air 58/42%")).toBeTruthy();
    cleanup();
    show({
      chats: [],
      runtime: {
        ...baseRuntime,
        state: "starting",
        split: { state: "connecting", peerName: "MacBook Air" },
      },
    });
    expect(screen.getByText("Connecting to MacBook Air…")).toBeTruthy();
  });
});

// A pinned chat of a project is in the list twice, and the rows of a project are outside the main list.
describe("the chats of a project", () => {
  const original = useApp.getState();
  const now = Date.now();
  afterEach(() => {
    cleanup();
    useProjects.setState({ projects: [], allChatsByProject: {} });
    useApp.setState({ renameChat: original.renameChat, setChatPinned: original.setChatPinned });
  });

  function show(pinned: boolean, folded = false) {
    useProjects.setState({
      projects: [{ id: 1, name: "Book", folder: null, defaultModelRef: null, folded, chats: 1, libraryId: null }],
      loaded: true,
      allChatsByProject: {},
    });
    useStudio.setState({ view: "chat", live: {} });
    useApp.setState({
      runtime: null,
      chats: [{ id: 5, title: "Chapter 1", updatedAt: now, snippet: null, projectId: 1, pinnedAt: pinned ? now : null }],
      activeChatId: null,
      search: "",
      approvals: [],
      generation: null,
      runningTurn: null,
      renameChat: vi.fn(async () => undefined),
      setChatPinned: vi.fn(async (id: number, on: boolean) => {
        useApp.setState({
          chats: useApp.getState().chats.map((c) => (c.id === id ? { ...c, pinnedAt: on ? now : null } : c)),
        });
      }),
    });
    render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
  }
  const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-chat-row="5"]'));

  it("a pinned one is renamed in the row that asked, and the focus goes back to that row", () => {
    show(true);
    expect(rows()).toHaveLength(2);
    // Each of its two rows: in the project, then under Pinned.
    for (const at of [0, 1]) {
      fireEvent.click(screen.getAllByRole("button", { name: "Rename Chapter 1" })[at]!);
      const box = screen.getByRole("textbox", { name: "Chat title" });
      expect(document.activeElement).toBe(box);
      fireEvent.keyDown(box, { key: "Escape" });
      expect(document.activeElement).toBe(rows()[at]);
    }
  });

  it("keeps the focus in the list after a rename in a project", async () => {
    show(false);
    fireEvent.click(screen.getByRole("button", { name: "Rename Chapter 1" }));
    const box = screen.getByRole("textbox", { name: "Chat title" });
    fireEvent.change(box, { target: { value: "Chapter one" } });
    await act(async () => {
      fireEvent.submit(box.closest("form") as HTMLFormElement);
    });
    expect(useApp.getState().renameChat).toHaveBeenCalledWith(5, "Chapter one");
    expect(document.activeElement).toBe(rows()[0]);
  });

  it("keeps the focus when a chat is unpinned: its row in the project, or New chat when that is folded", async () => {
    show(true);
    const pins = screen.getAllByRole("button", { name: "Unpin Chapter 1" });
    pins[1]!.focus();
    await act(async () => {
      fireEvent.click(pins[1]!);
    });
    expect(rows()).toHaveLength(1);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Pin Chapter 1" }));
    cleanup();

    show(true, true);
    const pin = screen.getByRole("button", { name: "Unpin Chapter 1" });
    pin.focus();
    await act(async () => {
      fireEvent.click(pin);
    });
    expect(rows()).toHaveLength(0);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "New chat" }));
  });
});
