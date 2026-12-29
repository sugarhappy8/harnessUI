import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ApprovedFolder, CodingAppsStatus, ToolDto, ToolSelection } from "../lib/types";
import { HEADER_CONTROL } from "./ui/styles";

// Radix positions the popover with ResizeObserver, which jsdom does not have.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

const CHAT = 7;
let folders: ApprovedFolder[] = [];
let loaded: string[] = [];

const NOT_CHECKED = vi.hoisted<CodingAppsStatus>(() => ({
  checked: false,
  apps: [
    {
      app: "claudeCode",
      label: "Claude Code",
      tool: "ask_claude_code",
      path: null,
      version: null,
      usable: false,
      problem: null,
    },
    { app: "codex", label: "Codex", tool: "ask_codex", path: null, version: null, usable: false, problem: null },
  ],
  message: null,
}));

const ipcMock = vi.hoisted(() => ({
  listChatTools: vi.fn<(chatId: number) => Promise<ToolDto[]>>(async () => []),
  gitInfo: vi.fn(async () => ({ backend: "system", notice: null, tokenHosts: [], identity: { name: "", email: "" } })),
  onMcpChanged: vi.fn(async () => () => undefined),
  listApprovedFolders: vi.fn<(chatId: number | null) => Promise<ApprovedFolder[]>>(async () => []),
  loadedSkills: vi.fn<(chatId: number) => Promise<string[]>>(async () => []),
  approveFolder: vi.fn<(chatId: number | null) => Promise<ApprovedFolder | null>>(async () => null),
  removeApprovedFolder: vi.fn<(id: number) => Promise<void>>(async () => undefined),
  setChatWorkingFolder: vi.fn<(chatId: number, path: string | null) => Promise<void>>(async () => undefined),
  unloadSkill: vi.fn<(chatId: number, name: string) => Promise<void>>(async () => undefined),
  clearChatGrants: vi.fn(async () => undefined),
  setChatTools: vi.fn<(chatId: number, enabled: string[]) => Promise<void>>(async () => undefined),
  setChatBrowserKeepSignins: vi.fn<(chatId: number, keep: boolean) => Promise<void>>(async () => undefined),
  getToolSelection: vi.fn<() => Promise<ToolSelection>>(async () => ({ auto: true, max: 14 })),
  setToolSelection: vi.fn<(auto: boolean) => Promise<ToolSelection>>(async (auto) => ({ auto, max: 14 })),
  getChat: vi.fn(async () => {
    throw new Error("not used");
  }),
  // Coding apps (0.0.6): never looked for unless a test says otherwise.
  codingAppsStatus: vi.fn<() => Promise<CodingAppsStatus>>(async () => NOT_CHECKED),
  findCodingApps: vi.fn<() => Promise<CodingAppsStatus>>(async () => NOT_CHECKED),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { ToolsPanel } = await import("./ToolsPanel");
const { useApprovalMode } = await import("../lib/approvalMode");

function toolsButton(): HTMLButtonElement {
  const btn = document.querySelector("[data-tools-button]") as HTMLButtonElement | null;
  if (!btn) throw new Error("Tools button [data-tools-button] not found");
  return btn;
}

function toolsCost(): HTMLElement | null {
  return document.querySelector("[data-tools-cost]") as HTMLElement | null;
}

async function openPanel(workingFolder: string | null = null) {
  await act(async () => {
    render(<ToolsPanel chatId={CHAT} nCtx={8192} workingFolder={workingFolder} />);
  });
  await act(async () => {
    fireEvent.click(toolsButton());
  });
}

function isChecked(el: Element): boolean {
  return el.getAttribute("aria-checked") === "true";
}

function checkboxFor(text: string): HTMLButtonElement {
  const label = screen.getByText(text).closest("label") as HTMLLabelElement;
  return document.getElementById(label.htmlFor) as HTMLButtonElement;
}

function sectionTitles(): (string | undefined)[] {
  return [...document.querySelectorAll("section > div > label")].map((l) => l.textContent?.trim());
}

function radio(path: string): HTMLButtonElement {
  return screen.getByTitle(path).closest('[role="radio"]') as HTMLButtonElement;
}

describe("ToolsPanel: folders and loaded skills", () => {
  beforeEach(() => {
    folders = [
      { id: 1, path: "/home/u/all", chatId: null },
      { id: 2, path: "/home/u/proj", chatId: CHAT },
    ];
    loaded = [];
    vi.clearAllMocks();
    ipcMock.listApprovedFolders.mockImplementation(async () => folders);
    ipcMock.loadedSkills.mockImplementation(async () => loaded);
  });
  afterEach(cleanup);

  it("lists global and this chat's folders, and lets only this chat's own be removed", async () => {
    await openPanel();
    expect(ipcMock.listApprovedFolders).toHaveBeenCalledWith(CHAT);
    expect(screen.getByText("/home/u/all")).toBeTruthy();
    expect(screen.getByText("/home/u/proj")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Remove /home/u/all from this chat" })).toBeNull();
    folders = [folders[0]!];
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove /home/u/proj from this chat" }));
    });
    expect(ipcMock.removeApprovedFolder).toHaveBeenCalledWith(2);
    expect(screen.queryByText("/home/u/proj")).toBeNull();
  });

  it("approves a folder for this chat only", async () => {
    await openPanel();
    const added = { id: 3, path: "/home/u/new", chatId: CHAT };
    ipcMock.approveFolder.mockImplementationOnce(async () => {
      folders = [...folders, added];
      return added;
    });
    await act(async () => {
      fireEvent.click(screen.getByText(/Approve a folder for this chat/));
    });
    expect(ipcMock.approveFolder).toHaveBeenCalledWith(CHAT);
    expect(screen.getByText("/home/u/new")).toBeTruthy();
  });

  it("marks the folder the backend uses as the working folder", async () => {
    await openPanel(null);
    expect(isChecked(radio("/home/u/all"))).toBe(true);
    cleanup();
    await openPanel("/home/u/proj");
    expect(isChecked(radio("/home/u/proj"))).toBe(true);
    expect(isChecked(radio("/home/u/all"))).toBe(false);
    cleanup();
    // A stored folder that is no longer approved is not used: the first one is.
    await openPanel("/home/u/removed");
    expect(isChecked(radio("/home/u/all"))).toBe(true);
  });

  it("saves the chosen working folder", async () => {
    await openPanel();
    await act(async () => {
      fireEvent.click(radio("/home/u/proj"));
    });
    expect(ipcMock.setChatWorkingFolder).toHaveBeenCalledWith(CHAT, "/home/u/proj");
  });

  it("shows a folder's hidden and direction-changing characters escaped, like the folder chip", async () => {
    const odd = "/home/u/odd\u202Egnp.exe\u200B";
    const shown = "/home/u/odd\\u{202E}gnp.exe\\u{200B}";
    folders = [...folders, { id: 3, path: odd, chatId: CHAT }];
    await openPanel();
    const list = screen.getByRole("radiogroup", { name: "Working folder" });
    // Not in the text, the tooltips or the Remove buttons' names.
    const said = [
      list.textContent ?? "",
      ...[...list.querySelectorAll("[title], [aria-label]")].map(
        (e) => `${e.getAttribute("title") ?? ""} ${e.getAttribute("aria-label") ?? ""}`,
      ),
    ].join("\n");
    expect(said.includes("\u202E")).toBe(false);
    expect(said.includes("\u200B")).toBe(false);
    expect(list.textContent).toContain(shown);
    // The path reads left to right whatever its letters are.
    const path = screen.getByTitle(shown).querySelector("bdi");
    expect(path?.getAttribute("dir")).toBe("ltr");
    expect(path?.textContent).toBe(shown);
    // The commands still get the folder's real path and id.
    await act(async () => {
      fireEvent.click(radio(shown));
    });
    expect(ipcMock.setChatWorkingFolder).toHaveBeenCalledWith(CHAT, odd);
    folders = folders.slice(0, 2);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: `Remove ${shown} from this chat` }));
    });
    expect(ipcMock.removeApprovedFolder).toHaveBeenCalledWith(3);
  });

  // The line under "Folders for this chat" says what the file tools can reach, which follows
  // the chat's approval mode (the mode the header's menu and the folder chip read): these
  // folders in Ask first and Allow all; in Full access every folder but those the path
  // sandbox keeps from every mode, harnessUI's own and the system's saved keys
  // (`permissions::forbidden_for_tools`, `approvals::widen`).
  describe("its note follows the chat's approval mode", () => {
    const NOTE =
      "File tools work only inside these folders. The selected one is the working folder, where relative paths start.";
    const FULL_ACCESS_NOTE =
      "Full access is on, so file tools can reach every folder on this computer except harnessUI's own and the folders where the system keeps saved keys. The selected one is the working folder, where relative paths start. With no folder here, they start in your home folder.";

    afterEach(() => {
      cleanup();
      useApprovalMode.setState({ modes: {}, defaultMode: "ask" });
    });

    it.each([
      ["Ask first", "ask"],
      ["Allow all", "allowAll"],
    ] as const)("in %s says file tools work only inside these folders", async (_name, mode) => {
      useApprovalMode.setState({ modes: { [CHAT]: mode }, defaultMode: "ask" });
      await openPanel();
      expect(screen.getAllByText(NOTE)).toHaveLength(1);
      expect(screen.queryByText(FULL_ACCESS_NOTE)).toBeNull();
    });

    it("in Full access says file tools reach every folder but harnessUI's own and the saved keys", async () => {
      useApprovalMode.setState({ modes: { [CHAT]: "fullAccess" }, defaultMode: "ask" });
      await openPanel();
      expect(screen.getAllByText(FULL_ACCESS_NOTE)).toHaveLength(1);
      expect(screen.queryByText(NOTE)).toBeNull();
      // The chat's folders and its working folder are still listed and chosen as before.
      expect(isChecked(radio("/home/u/all"))).toBe(true);
      expect(screen.getByText("/home/u/proj")).toBeTruthy();
      cleanup();
      // With no folder the working folder is the home folder, which the line says.
      folders = [];
      await openPanel();
      expect(screen.getByText("No folders approved yet.")).toBeTruthy();
      expect(screen.getAllByText(FULL_ACCESS_NOTE)).toHaveLength(1);
    });

    it("changes while the panel is open when the chat's mode changes, and says only these folders until the mode is read", async () => {
      // Another chat in Full access does not widen this chat's line.
      useApprovalMode.setState({ modes: { [CHAT + 1]: "fullAccess" }, defaultMode: "fullAccess" });
      await openPanel();
      expect(screen.getByText(NOTE)).toBeTruthy();
      await act(async () => {
        useApprovalMode.setState({ modes: { [CHAT]: "fullAccess" } });
      });
      expect(screen.getByText(FULL_ACCESS_NOTE)).toBeTruthy();
      expect(screen.queryByText(NOTE)).toBeNull();
      await act(async () => {
        useApprovalMode.setState({ modes: { [CHAT]: "ask" } });
      });
      expect(screen.getByText(NOTE)).toBeTruthy();
      expect(screen.queryByText(FULL_ACCESS_NOTE)).toBeNull();
    });
  });

  it("unloads a loaded skill from this chat", async () => {
    loaded = ["pdf-forms", "release-notes"];
    await openPanel();
    expect(ipcMock.loadedSkills).toHaveBeenCalledWith(CHAT);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Unload pdf-forms" }));
    });
    expect(ipcMock.unloadSkill).toHaveBeenCalledWith(CHAT, "pdf-forms");
    expect(screen.queryByText("pdf-forms")).toBeNull();
    expect(screen.getByText("release-notes")).toBeTruthy();
  });
});

function tool(server: string, name: string, over: Partial<ToolDto> = {}): ToolDto {
  return {
    exposed: name,
    server,
    original: name,
    description: "",
    builtin: true,
    enabledInChat: false,
    available: true,
    changed: false,
    allowAnyArgs: false,
    alwaysAsk: false,
    destructive: false,
    ready: true,
    schemaError: null,
    tokenEstimate: 140,
    companion: false,
    // As the backend reports it: a tool that is on is shown unless a test says otherwise.
    shown: over.enabledInChat === true,
    ...over,
  };
}

describe("ToolsPanel: the Browser group", () => {
  const NO_BROWSER = "The browser tool needs Chrome, Edge, Brave, Vivaldi or Chromium, and none was found.";

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
  });
  afterEach(cleanup);

  it("says why the browser cannot work and opens Settings on the Browser page", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "files_read", { enabledInChat: true }),
      tool("browser", "browser_navigate", { available: false, schemaError: NO_BROWSER }),
      tool("browser", "browser_click", { available: false, schemaError: NO_BROWSER }),
    ]);
    const opened: unknown[] = [];
    const listener = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-settings", listener);
    try {
      await openPanel();
      // Once on the group, not once per tool.
      expect(screen.getAllByText(NO_BROWSER)).toHaveLength(1);
      const navigate = checkboxFor("browser_navigate");
      expect(navigate.disabled).toBe(true);
      expect(isChecked(navigate)).toBe(false);
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Set up the browser" }));
      });
      expect(opened).toEqual(["browser"]);
      // The panel closes so the Settings dialog is not behind it.
      expect(screen.queryByText("Tools for this chat", { selector: "h2" })).toBeNull();
    } finally {
      window.removeEventListener("app:open-settings", listener);
    }
  });

  it("shows no set-up button when a browser is available", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("browser", "browser_navigate", { enabledInChat: true }),
      tool("browser", "browser_click", { enabledInChat: true }),
    ]);
    await openPanel();
    expect(screen.queryByRole("button", { name: "Set up the browser" })).toBeNull();
    expect(toolsButton().textContent).toContain("Tools (2)");
  });

  it("keeps another group's per-tool reason on the tool", async () => {
    const why =
      "This model was loaded without an image file, so it can't see the screen. If it has one, download it in Models → Installed; otherwise pick a model with the vision badge.";
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("computer", "computer_screenshot", { available: false, schemaError: why }),
      tool("computer", "computer_click", { available: false, schemaError: why }),
    ]);
    await openPanel();
    expect(screen.getAllByText(why)).toHaveLength(2);
    expect(screen.queryByRole("button", { name: "Set up the browser" })).toBeNull();
  });

  it("reads the tools again when the model's context becomes known", async () => {
    let view!: ReturnType<typeof render>;
    await act(async () => {
      view = render(<ToolsPanel chatId={CHAT} nCtx={null} />);
    });
    const before = ipcMock.listChatTools.mock.calls.length;
    await act(async () => {
      view.rerender(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    expect(ipcMock.listChatTools.mock.calls.length).toBe(before + 1);
  });
});

describe("ToolsPanel: the Subagents group", () => {
  const NOTE =
    "Lets the model hand a task to a helper that works in its own context with the same tools and the same approvals.";

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
  });
  afterEach(cleanup);

  it("is named, explained in one line, listed last and off until it is switched on", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true }),
      tool("subagents", "run_subagent"),
      tool("browser", "browser_navigate"),
    ]);
    await openPanel();
    expect(screen.getAllByText(NOTE)).toHaveLength(1);
    expect(sectionTitles()).toEqual(["Files", "Browser", "Subagents"]);
    const group = checkboxFor("Subagents");
    expect(isChecked(group)).toBe(false);
    expect(toolsButton().textContent).toContain("Tools (1)");
    await act(async () => {
      fireEvent.click(group);
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, ["read_file", "run_subagent"]);
  });

  it("does not add its note to other groups", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [tool("files", "read_file", { enabledInChat: true })]);
    await openPanel();
    expect(screen.queryByText(NOTE)).toBeNull();
  });
});

describe("ToolsPanel: tools chosen for each task", () => {
  const companions = [
    tool("toolfinder", "find_tools", { enabledInChat: true, companion: true, tokenEstimate: 100 }),
    tool("toolfinder", "call_tool", { enabledInChat: true, companion: true, tokenEstimate: 100 }),
    tool("task", "update_task", { enabledInChat: true, companion: true, tokenEstimate: 100 }),
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
    ipcMock.getToolSelection.mockImplementation(async () => ({ auto: true, max: 14 }));
    ipcMock.setToolSelection.mockImplementation(async (auto) => ({ auto, max: 14 }));
  });
  afterEach(cleanup);

  function row(name: string): HTMLElement {
    return screen.getByText(name).closest("li") as HTMLElement;
  }

  it("marks each tool that is on as shown or on request, and a tool that is off not at all", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true, shown: true }),
      tool("git", "git_commit", { enabledInChat: true, shown: false }),
      tool("git", "git_push", { enabledInChat: false }),
      ...companions,
    ]);
    await openPanel();
    expect(row("read_file").textContent).toContain("shown");
    expect(row("read_file").textContent).not.toContain("on request");
    expect(row("git_commit").textContent).toContain("on request");
    expect(row("git_push").textContent).not.toContain("shown");
    expect(row("git_push").textContent).not.toContain("on request");
  });

  it("counts the tools that are on, not the ones shown, and never the companions", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true, shown: true }),
      tool("git", "git_commit", { enabledInChat: true, shown: false }),
      tool("git", "git_push", { enabledInChat: false }),
      ...companions,
    ]);
    await openPanel();
    expect(toolsButton().textContent).toContain("Tools (2)");
    // The context estimate is what a request carries: the shown tools, companions included.
    expect(toolsCost()!.textContent).toContain("~440 tokens");
  });

  it("adds the list of tools and the call guide in the system message to the estimate once", async () => {
    // [0.0.7] The backend gives the same number on every tool of the list.
    ipcMock.listChatTools.mockImplementation(async () =>
      [
        tool("files", "read_file", { enabledInChat: true, shown: true }),
        tool("git", "git_commit", { enabledInChat: true, shown: false }),
        ...companions,
      ].map((t) => ({ ...t, guideTokens: 250 })),
    );
    await openPanel();
    expect(toolsCost()!.textContent).toContain(
      "~690 tokens",
    );
  });

  it("lists the companions in one line, not as switches", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true, shown: true }),
      ...companions,
    ]);
    await openPanel();
    expect(sectionTitles()).toEqual(["Files"]);
    const line = screen.getByText(/Always included/);
    expect(line.textContent).toContain("find_tools, call_tool, update_task");
    expect(line.closest("label")).toBeNull();
    // The automatic-choice switch, Files, read_file and (0.0.6) the Coding apps switch:
    // no companion has one.
    expect(document.querySelectorAll('[role="checkbox"], [role="switch"]').length).toBe(4);
    expect(screen.getByRole("switch", { name: "Coding apps (experimental)" })).toBeTruthy();
    // Switching a group on never sends a companion as a switch.
    await act(async () => {
      fireEvent.click(checkboxFor("Files"));
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, []);
  });

  it("says nothing about companions when no tool is on", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file"),
      ...companions.map((c) => ({ ...c, enabledInChat: false, shown: false })),
    ]);
    await openPanel();
    expect(screen.queryByText(/Always included/)).toBeNull();
    expect(toolsButton().textContent).toBe(" Tools");
  });

  it("has a switch for choosing tools automatically, with one line saying what it does", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true, shown: true }),
      tool("git", "git_commit", { enabledInChat: true, shown: false }),
    ]);
    await openPanel();
    const auto = screen.getByRole("switch", { name: "Choose tools for each task automatically" }) as HTMLButtonElement;
    expect(isChecked(auto)).toBe(true);
    expect(screen.getByText(/gets the tools that fit your message/)).toBeTruthy();
    // It is not a tool group.
    expect(auto.closest("section")).toBeNull();
    // Off: the setting is saved and the list is read again (every tool is shown then).
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true, shown: true }),
      tool("git", "git_commit", { enabledInChat: true, shown: true }),
    ]);
    const before = ipcMock.listChatTools.mock.calls.length;
    await act(async () => {
      fireEvent.click(auto);
    });
    expect(ipcMock.setToolSelection).toHaveBeenCalledWith(false);
    expect(ipcMock.listChatTools.mock.calls.length).toBeGreaterThan(before);
    expect(isChecked(auto)).toBe(false);
    expect(row("git_commit").textContent).not.toContain("on request");
  });

  it("shows the switch as off when the setting is off", async () => {
    ipcMock.getToolSelection.mockImplementation(async () => ({ auto: false, max: 14 }));
    ipcMock.listChatTools.mockImplementation(async () => [tool("files", "read_file", { enabledInChat: true })]);
    await openPanel();
    const auto = screen.getByRole("switch", { name: "Choose tools for each task automatically" }) as HTMLButtonElement;
    expect(isChecked(auto)).toBe(false);
  });

  it("names the new groups", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("artifacts", "create_artifact", { enabledInChat: true }),
      tool("search", "web_search", { enabledInChat: true }),
    ]);
    await openPanel();
    expect(sectionTitles()).toEqual(["Artifacts", "Web search"]);
  });
});

describe("ToolsPanel: the Coding apps group (0.0.6)", () => {
  const NOTE =
    "Lets the model hand a task to Claude Code or Codex on this computer. They work online with your own account. Every request asks you first, except in Full access.";
  const NOT_INSTALLED = "Claude Code and Codex are not installed on this computer.";
  const FOUND: CodingAppsStatus = {
    checked: true,
    apps: [
      {
        app: "claudeCode",
        label: "Claude Code",
        tool: "ask_claude_code",
        path: "/home/u/.local/share/claude/versions/2.1.322",
        version: "2.1.322",
        usable: true,
        problem: null,
      },
      {
        app: "codex",
        label: "Codex",
        tool: "ask_codex",
        path: null,
        version: null,
        usable: false,
        problem: "Codex is not installed on this computer.",
      },
    ],
    message: null,
  };
  const groupSwitch = () => screen.getByRole("switch", { name: "Coding apps (experimental)" }) as HTMLButtonElement;

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
    ipcMock.codingAppsStatus.mockImplementation(async () => NOT_CHECKED);
    ipcMock.findCodingApps.mockImplementation(async () => NOT_CHECKED);
  });
  afterEach(cleanup);

  it("is named, marked experimental, explained in one line and off in a new chat", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [tool("files", "read_file", { enabledInChat: true })]);
    await openPanel();
    expect(ipcMock.codingAppsStatus).toHaveBeenCalled();
    expect(isChecked(groupSwitch())).toBe(false);
    expect(screen.getAllByText(NOTE)).toHaveLength(1);
    // Nothing was looked for yet, so no program is named.
    expect(ipcMock.findCodingApps).not.toHaveBeenCalled();
    expect(screen.queryByText("Claude Code")).toBeNull();
    // It is not one of the ordinary groups, and it does not count as a tool that is on.
    expect(sectionTitles()).toEqual(["Files"]);
    expect(toolsButton().textContent).toContain("Tools (1)");
  });

  it("looks for the programs when switched on, names each by its full path and turns its tools on", async () => {
    let found = false;
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true }),
      ...(found ? [tool("coding_apps", "ask_claude_code")] : []),
    ]);
    ipcMock.findCodingApps.mockImplementation(async () => {
      found = true;
      return FOUND;
    });
    await openPanel();
    await act(async () => {
      fireEvent.click(groupSwitch());
    });
    expect(ipcMock.findCodingApps).toHaveBeenCalledTimes(1);
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, ["read_file", "ask_claude_code"]);
    expect(screen.getByText("/home/u/.local/share/claude/versions/2.1.322")).toBeTruthy();
    expect(screen.getByText("Codex is not installed on this computer.")).toBeTruthy();
    // The coding apps never show up as an ordinary group as well.
    expect(sectionTitles()).toEqual(["Files"]);
  });

  it("says when neither program is installed and turns nothing on", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [tool("files", "read_file", { enabledInChat: true })]);
    ipcMock.findCodingApps.mockImplementation(async () => ({
      checked: true,
      apps: FOUND.apps.map((a) => ({ ...a, path: null, version: null, usable: false, problem: `${a.label} is not installed on this computer.` })),
      message: NOT_INSTALLED,
    }));
    await openPanel();
    await act(async () => {
      fireEvent.click(groupSwitch());
    });
    expect(screen.getByText(NOT_INSTALLED)).toBeTruthy();
    expect(ipcMock.setChatTools).not.toHaveBeenCalled();
    expect(isChecked(groupSwitch())).toBe(false);
  });

  it("is on when its tools are on, and switching it off turns them off without looking again", async () => {
    ipcMock.codingAppsStatus.mockImplementation(async () => FOUND);
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true }),
      tool("coding_apps", "ask_claude_code", { enabledInChat: true }),
    ]);
    await openPanel();
    expect(isChecked(groupSwitch())).toBe(true);
    expect(screen.getByText("/home/u/.local/share/claude/versions/2.1.322")).toBeTruthy();
    await act(async () => {
      fireEvent.click(groupSwitch());
    });
    expect(ipcMock.findCodingApps).not.toHaveBeenCalled();
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, ["read_file"]);
  });

  it("shows why a program found earlier can no longer be used", async () => {
    const changed = "Claude Code changed on this computer after Coding apps was turned on, perhaps by an update. Turn Coding apps off and on again in the Tools panel to use it.";
    ipcMock.codingAppsStatus.mockImplementation(async () => ({
      ...FOUND,
      apps: [{ ...FOUND.apps[0]!, usable: false, problem: changed }, FOUND.apps[1]!],
    }));
    ipcMock.listChatTools.mockImplementation(async () => [tool("coding_apps", "ask_claude_code")]);
    await openPanel();
    expect(screen.getByText(changed)).toBeTruthy();
  });

  it("shows a program path with hidden and right-to-left characters as codes", async () => {
    ipcMock.codingAppsStatus.mockImplementation(async () => ({
      ...FOUND,
      apps: [{ ...FOUND.apps[0]!, path: "/home/u/bin/\u202Eedualc\u200B", version: "2.1\u202E" }, FOUND.apps[1]!],
    }));
    ipcMock.listChatTools.mockImplementation(async () => [tool("coding_apps", "ask_claude_code", { enabledInChat: true })]);
    await openPanel();
    const path = screen.getByText("/home/u/bin/\\u{202E}edualc\\u{200B}");
    expect(path.tagName).toBe("BDI");
    expect(path.getAttribute("dir")).toBe("ltr");
    expect(screen.getByText("2.1\\u{202E}")).toBeTruthy();
    expect(new XMLSerializer().serializeToString(document.body)).not.toMatch(/[\u202E\u200B]/);
  });
});

describe("ToolsPanel: the Reverse engineering group (0.0.6)", () => {
  // The reasons as the backend gives them (`ReverseServer::unavailable_reason`, pinned in
  // `mcp_cmd.rs`'s tests).
  const NOT_SET_UP = "Not set up yet. Set it up in Settings → Reverse engineering.";
  const APPLE = "Needs Apple's command line tools. Install them in Settings → Reverse engineering.";
  const UPDATE = "Needs an update in Settings → Reverse engineering.";
  const DECOMPILER = "Needs a decompiler. Install one in Settings → Reverse engineering.";
  const CHANGED = "Changed in the installed rea. Update rea in Settings → Reverse engineering.";
  const NOTE = "Lets the model look inside program files in this chat's folders with rea. It never runs them.";
  const DECOMPILER_LINE = "Readable code needs a decompiler. Install one in Settings → Reverse engineering.";
  // A few of the 37, one of each kind: opening, a file check, two that work on the open file.
  const OPEN = "open_binary";
  const CHECK = "inspect_pe_imports";
  const SESSION = ["list_procedures", "procedure_pseudo_code"];

  function reverse(
    reasons: { open?: string | null; check?: string | null; session?: string | null },
    over: Partial<ToolDto> = {},
  ): ToolDto[] {
    const one = (name: string, why: string | null | undefined) =>
      tool("reverse", name, { available: !why, schemaError: why ?? null, ...over });
    return [one(OPEN, reasons.open), one(CHECK, reasons.check), ...SESSION.map((n) => one(n, reasons.session))];
  }

  function groupBox(): HTMLButtonElement {
    return checkboxFor("Reverse engineering");
  }

  function toolBox(name: string): HTMLButtonElement {
    return checkboxFor(name);
  }

  async function opensSettingsOnTheTab(button: string) {
    const opened: unknown[] = [];
    const listener = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-settings", listener);
    try {
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: button }));
      });
      expect(opened).toEqual(["reverse"]);
      // The panel closes so the Settings dialog is not behind it.
      expect(screen.queryByText("Tools for this chat", { selector: "h2" })).toBeNull();
    } finally {
      window.removeEventListener("app:open-settings", listener);
    }
  }

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
  });
  afterEach(cleanup);

  it("is named and explained in one line", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true }),
      ...reverse({}),
    ]);
    await openPanel();
    expect(sectionTitles()).toEqual(["Files", "Reverse engineering"]);
    expect(screen.getAllByText(NOTE)).toHaveLength(1);
    expect(isChecked(groupBox())).toBe(false);
    expect(groupBox().disabled).toBe(false);
    // Everything can run: no line about setting it up.
    expect(screen.queryByRole("button", { name: "Set up reverse engineering" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open Reverse engineering settings" })).toBeNull();
    expect(screen.queryByText(DECOMPILER_LINE)).toBeNull();
  });

  // The note says what rea can reach, which follows the chat's approval mode (the mode the
  // header's menu and the folder chip read): the chat's folders in Ask first and Allow all,
  // every file but harnessUI's own in Full access (item5-spec.md, the per-mode table).
  describe("its note follows the chat's approval mode", () => {
    const FULL_ACCESS_NOTE =
      "Lets the model look inside any program file on this computer except harnessUI's own, with rea. It never runs them.";

    beforeEach(() => {
      ipcMock.listChatTools.mockImplementation(async () => reverse({}));
    });
    afterEach(() => {
      cleanup();
      useApprovalMode.setState({ modes: {}, defaultMode: "ask" });
    });

    it.each([
      ["Ask first", "ask"],
      ["Allow all", "allowAll"],
    ] as const)("in %s says rea works only in this chat's folders", async (_name, mode) => {
      useApprovalMode.setState({ modes: { [CHAT]: mode }, defaultMode: "ask" });
      await openPanel();
      expect(screen.getAllByText(NOTE)).toHaveLength(1);
      expect(screen.queryByText(FULL_ACCESS_NOTE)).toBeNull();
    });

    it("in Full access says rea can look inside any program file except harnessUI's own", async () => {
      useApprovalMode.setState({ modes: { [CHAT]: "fullAccess" }, defaultMode: "ask" });
      await openPanel();
      expect(screen.getAllByText(FULL_ACCESS_NOTE)).toHaveLength(1);
      expect(screen.queryByText(NOTE)).toBeNull();
    });

    it("changes while the panel is open when the chat's mode changes, and says the chat's folders until the mode is read", async () => {
      // Another chat in Full access does not widen this chat's note.
      useApprovalMode.setState({ modes: { [CHAT + 1]: "fullAccess" }, defaultMode: "fullAccess" });
      await openPanel();
      expect(screen.getByText(NOTE)).toBeTruthy();
      await act(async () => {
        useApprovalMode.setState({ modes: { [CHAT]: "fullAccess" } });
      });
      expect(screen.getByText(FULL_ACCESS_NOTE)).toBeTruthy();
      expect(screen.queryByText(NOTE)).toBeNull();
      await act(async () => {
        useApprovalMode.setState({ modes: { [CHAT]: "allowAll" } });
      });
      expect(screen.getByText(NOTE)).toBeTruthy();
      expect(screen.queryByText(FULL_ACCESS_NOTE)).toBeNull();
    });
  });

  it("before rea is set up says so once on the group, and Set up reverse engineering opens its Settings tab", async () => {
    ipcMock.listChatTools.mockImplementation(async () => reverse({ open: NOT_SET_UP, check: NOT_SET_UP, session: NOT_SET_UP }));
    await openPanel();
    expect(screen.getAllByText(NOT_SET_UP)).toHaveLength(1);
    // Nothing to switch on yet.
    expect(groupBox().disabled).toBe(true);
    expect(isChecked(groupBox())).toBe(false);
    expect(toolBox(OPEN).disabled).toBe(true);
    expect(screen.queryByRole("button", { name: "Open Reverse engineering settings" })).toBeNull();
    await opensSettingsOnTheTab("Set up reverse engineering");
  });

  for (const [what, why] of [
    ["Apple's command line tools are missing", APPLE],
    ["rea needs an update", UPDATE],
  ] as const) {
    it(`when ${what} says so once, keeps open_binary a switch and opens Settings`, async () => {
      ipcMock.listChatTools.mockImplementation(async () => reverse({ check: why, session: why }));
      await openPanel();
      expect(screen.getAllByText(why)).toHaveLength(1);
      expect(toolBox(OPEN).disabled).toBe(false);
      expect(toolBox(CHECK).disabled).toBe(true);
      expect(screen.queryByRole("button", { name: "Set up reverse engineering" })).toBeNull();
      expect(screen.queryByText(DECOMPILER_LINE)).toBeNull();
      await opensSettingsOnTheTab("Open Reverse engineering settings");
    });
  }

  it("without a decompiler says readable code needs one, greys those tools and opens Settings", async () => {
    ipcMock.listChatTools.mockImplementation(async () => reverse({ session: DECOMPILER }));
    await openPanel();
    expect(screen.getAllByText(DECOMPILER_LINE)).toHaveLength(1);
    // The tools' own reason is said by that line, not once per tool.
    expect(screen.queryByText(DECOMPILER)).toBeNull();
    for (const name of SESSION) {
      expect(toolBox(name).disabled).toBe(true);
      expect(screen.getByText(name).className).toContain("text-fg-muted");
    }
    expect(toolBox(OPEN).disabled).toBe(false);
    expect(toolBox(CHECK).disabled).toBe(false);
    expect(screen.getByText(OPEN).className).not.toContain("text-fg-muted");
    await opensSettingsOnTheTab("Open Reverse engineering settings");
  });

  it("switched on saves every reverse tool, also those that can't run yet, so a decompiler installed later finds them on", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true }),
      ...reverse({ session: DECOMPILER }),
    ]);
    await openPanel();
    await act(async () => {
      fireEvent.click(groupBox());
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, ["read_file", OPEN, CHECK, ...SESSION]);
  });

  it("is on when every tool that can run is on, and switching it off turns every reverse tool off", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true }),
      ...reverse({ session: DECOMPILER }, { enabledInChat: true }),
    ]);
    await openPanel();
    expect(isChecked(groupBox())).toBe(true);
    // Saved but not able to run: not counted as tools that are on.
    expect(toolsButton().textContent).toContain("Tools (3)");
    await act(async () => {
      fireEvent.click(groupBox());
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, ["read_file"]);
  });

  it("keeps a reason that only one tool has on that tool", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      ...reverse({}),
      tool("reverse", "list_strings", { available: false, schemaError: CHANGED }),
    ]);
    await openPanel();
    expect(screen.getAllByText(CHANGED)).toHaveLength(1);
    expect(screen.getByText(CHANGED).closest("li")?.textContent).toContain("list_strings");
    expect(screen.queryByRole("button", { name: "Open Reverse engineering settings" })).toBeNull();
    expect(screen.queryByText(DECOMPILER_LINE)).toBeNull();
  });

  it("does not change how other groups switch: a browser tool that can't run is not saved", async () => {
    const NO_BROWSER = "The browser tool needs Chrome, Edge, Brave, Vivaldi or Chromium, and none was found.";
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("computer", "computer_screenshot"),
      tool("computer", "computer_click", { available: false, schemaError: NO_BROWSER }),
    ]);
    await openPanel();
    await act(async () => {
      fireEvent.click(checkboxFor("Computer"));
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, ["computer_screenshot"]);
  });
});

describe("ToolsPanel: the header button (header-layout r2)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listChatTools.mockImplementation(async () => []);
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
  });
  afterEach(cleanup);

  it("says No tools in the narrowest header for a model that can't use tools, and why in the panel", async () => {
    await act(async () => {
      render(<ToolsPanel chatId={CHAT} nCtx={8192} unsupported />);
    });
    const button = toolsButton();
    const full = button.querySelector("[data-tools-label='full']") as HTMLElement;
    const short = button.querySelector("[data-tools-label='short']") as HTMLElement;
    // jsdom has no layout: the classes are checked here, the real 720-pixel window in the e2e
    // scenario header-layout (the chat's buttons stay on one row there in Full access).
    expect(full.textContent).toBe("Tools (unavailable)");
    expect(full.className).toBe("@max-md:hidden");
    expect(short.textContent).toBe("No tools");
    expect(short.className).toBe("hidden @max-md:inline");
    await act(async () => {
      fireEvent.click(button);
    });
    expect(screen.getByText(/This model's chat template has no tool-calling format/)).toBeTruthy();
  });

  it("counts the tools that are on otherwise, at every width", async () => {
    await act(async () => {
      render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    const button = toolsButton();
    expect(button.textContent).toBe(" Tools");
    expect(button.querySelector("[data-tools-label]")).toBeNull();
  });

  // [0.3.0 C4 fix 1] One look for the whole header: the button is the header's quiet ghost button
  // (the same height, radius, words, hover ground and focus ring as its neighbours), as wide as
  // it was. Its words, title and panel are as they were.
  it("is the header's quiet ghost button", async () => {
    await act(async () => {
      render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    const button = toolsButton();
    for (const c of [...HEADER_CONTROL.split(" "), "px-2"]) expect(button.className.split(" "), c).toContain(c);
    expect(button.className).not.toMatch(/(^| )(border|bg-surface|shadow-soft)( |$)/);
  });
});

// [0.0.7 P6] Listening for tool changes starts asynchronously. A listener that started after
// the panel had moved on (React's development mode mounts every effect twice; a quick chat
// switch) stayed behind and later read the previous chat's tools into the panel, which the
// next switch then saved to the chat on screen.
describe("ToolsPanel: listening for tool changes (0.0.7 P6)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
  });
  afterEach(() => {
    cleanup();
    ipcMock.onMcpChanged.mockImplementation(async () => () => undefined);
    ipcMock.listChatTools.mockImplementation(async () => []);
  });

  it("stops every listener that starts after the panel moved on, and keeps the newest", async () => {
    const { StrictMode } = await import("react");
    const started: { unlisten: ReturnType<typeof vi.fn<() => undefined>>; ready: () => void }[] = [];
    ipcMock.onMcpChanged.mockImplementation(
      () =>
        new Promise<() => undefined>((resolve) => {
          const unlisten = vi.fn<() => undefined>();
          started.push({ unlisten, ready: () => resolve(unlisten) });
        }),
    );
    const { rerender } = render(
      <StrictMode>
        <ToolsPanel chatId={CHAT} nCtx={8192} />
      </StrictMode>,
    );
    // Another chat is opened before any listener has started.
    rerender(
      <StrictMode>
        <ToolsPanel chatId={CHAT + 1} nCtx={8192} />
      </StrictMode>,
    );
    expect(started.length).toBeGreaterThan(1);
    await act(async () => {
      for (const s of started) s.ready();
    });
    const left = started.filter((s) => s.unlisten.mock.calls.length === 0);
    expect(left).toEqual([started[started.length - 1]]);
    cleanup();
    expect(started[started.length - 1]!.unlisten).toHaveBeenCalledTimes(1);
  });

  it("drops tools read for a chat it no longer shows, so a switch never saves them to this chat", async () => {
    const answers = new Map<number, (t: ToolDto[]) => void>();
    ipcMock.listChatTools.mockImplementation((chatId) => new Promise((resolve) => answers.set(chatId, resolve)));
    const { rerender } = render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    rerender(<ToolsPanel chatId={CHAT + 1} nCtx={8192} />);
    // The new chat's answer comes first, the old chat's after it.
    await act(async () => answers.get(CHAT + 1)!([tool("files", "read_file", { enabledInChat: true })]));
    await act(async () =>
      answers.get(CHAT)!([
        tool("files", "read_file", { enabledInChat: true }),
        tool("files", "write_file", { enabledInChat: true }),
        tool("terminal", "run_command", { enabledInChat: true }),
      ]),
    );
    expect(toolsButton().textContent).toBe(" Tools (1)");
  });
});

// [0.0.7 P6a review] Which tools a chat may use decides what the model can do there. After a
// chat switch the panel still held the previous chat's tools until the new chat's list came
// (or for good, when that read failed), and a switch flipped meanwhile saved that whole list,
// with the change, to the chat on screen. Coding apps switched on in one chat put that chat's
// list into the next chat's panel when the programs were found after the switch.
describe("ToolsPanel: after a chat switch (0.0.7 P6a review)", () => {
  const chatOne = [
    tool("files", "read_file", { enabledInChat: true }),
    tool("files", "write_file", { enabledInChat: true }),
    tool("terminal", "run_command", { enabledInChat: true }),
    tool("coding_apps", "ask_claude_code"),
    tool("subagents", "run_subagent"),
  ];
  const chatTwo = [tool("files", "read_file", { enabledInChat: true }), tool("subagents", "run_subagent")];
  const FOUND: CodingAppsStatus = {
    checked: true,
    apps: [
      {
        app: "claudeCode",
        label: "Claude Code",
        tool: "ask_claude_code",
        path: "/home/u/.local/bin/claude",
        version: "2.1.322",
        usable: true,
        problem: null,
      },
    ],
    message: null,
  };
  const subagents = () => checkboxFor("Subagents");
  const codingSwitch = () => screen.getByRole("switch", { name: "Coding apps (experimental)" }) as HTMLButtonElement;

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
    ipcMock.codingAppsStatus.mockImplementation(async () => NOT_CHECKED);
  });
  afterEach(() => {
    cleanup();
    ipcMock.listChatTools.mockImplementation(async () => []);
    ipcMock.findCodingApps.mockImplementation(async () => NOT_CHECKED);
  });

  it("lets nothing be switched until the chat's own list is read, and never saves another chat's tools to it", async () => {
    let answerTwo!: (t: ToolDto[]) => void;
    ipcMock.listChatTools.mockImplementation((chatId) =>
      chatId === CHAT ? Promise.resolve(chatOne) : new Promise((resolve) => (answerTwo = resolve)),
    );
    let view!: ReturnType<typeof render>;
    await act(async () => {
      view = render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    expect(toolsButton().textContent).toBe(" Tools (3)");
    // Another chat is opened; its list has not come yet.
    await act(async () => {
      view.rerender(<ToolsPanel chatId={CHAT + 1} nCtx={8192} />);
    });
    await act(async () => {
      fireEvent.click(toolsButton());
    });
    // Nothing of the first chat is shown or can be switched.
    expect(toolsButton().textContent).toBe(" Tools");
    expect(screen.queryByText("Subagents")).toBeNull();
    expect(screen.queryByText("run_command")).toBeNull();
    expect(ipcMock.setChatTools).not.toHaveBeenCalled();
    // Its own list comes: its tools are shown, and a switch saves them.
    await act(async () => answerTwo(chatTwo));
    expect(toolsButton().textContent).toBe(" Tools (1)");
    await act(async () => {
      fireEvent.click(subagents());
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledTimes(1);
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT + 1, ["read_file", "run_subagent"]);
  });

  it("switches Coding apps on before the chat's list is shown with that chat's own list only", async () => {
    // The chat's own reads never come, except the one Coding apps makes after looking.
    let looked = false;
    ipcMock.findCodingApps.mockImplementation(async () => {
      looked = true;
      return FOUND;
    });
    ipcMock.listChatTools.mockImplementation((chatId) =>
      chatId === CHAT
        ? Promise.resolve(chatOne)
        : looked
          ? Promise.resolve([...chatTwo, tool("coding_apps", "ask_claude_code")])
          : new Promise(() => undefined),
    );
    let view!: ReturnType<typeof render>;
    await act(async () => {
      view = render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    await act(async () => {
      view.rerender(<ToolsPanel chatId={CHAT + 1} nCtx={8192} />);
    });
    await act(async () => {
      fireEvent.click(toolsButton());
    });
    expect(toolsButton().textContent).toBe(" Tools");
    await act(async () => {
      fireEvent.click(codingSwitch());
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledTimes(1);
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT + 1, ["read_file", "ask_claude_code"]);
  });

  it("keeps the list read when Coding apps is switched on in the chat it was switched on in", async () => {
    let found!: (s: CodingAppsStatus) => void;
    ipcMock.findCodingApps.mockImplementation(() => new Promise((resolve) => (found = resolve)));
    ipcMock.listChatTools.mockImplementation(async (chatId) => (chatId === CHAT ? chatOne : chatTwo));
    let view!: ReturnType<typeof render>;
    await act(async () => {
      view = render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    await act(async () => {
      fireEvent.click(toolsButton());
    });
    await act(async () => {
      fireEvent.click(codingSwitch());
    });
    // While the programs are looked for, another chat is opened and its own list comes.
    await act(async () => {
      view.rerender(<ToolsPanel chatId={CHAT + 1} nCtx={8192} />);
    });
    expect(toolsButton().textContent).toBe(" Tools (1)");
    await act(async () => found(FOUND));
    // The first chat gets its coding app, as asked there; this chat's panel keeps its own list.
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, ["read_file", "write_file", "run_command", "ask_claude_code"]);
    expect(toolsButton().textContent).toBe(" Tools (1)");
    expect(screen.queryByText("run_command")).toBeNull();
    ipcMock.setChatTools.mockClear();
    await act(async () => {
      fireEvent.click(subagents());
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT + 1, ["read_file", "run_subagent"]);
  });
});

// [0.3.0 F2, bug hunt m8] For a model that can't use tools the panel said so, and still let
// every tool be switched on and showed the context they would take.
describe("ToolsPanel: a model that can't use tools (0.3.0)", () => {
  const FOUND: CodingAppsStatus = {
    checked: true,
    apps: [
      {
        app: "claudeCode",
        label: "Claude Code",
        tool: "ask_claude_code",
        path: "/home/u/.local/bin/claude",
        version: "2.1.322",
        usable: true,
        problem: null,
      },
    ],
    message: null,
  };
  const WHY = /This model's chat template has no tool-calling format, so it can't request tools\./;
  const LARGE = "The switched-on tools take a large part of the context. Switch off the ones this chat does not need.";

  beforeEach(() => {
    vi.clearAllMocks();
    // 380 tokens on every request: read_file, ask_claude_code and the companion.
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true }),
      tool("git", "git_commit"),
      tool("coding_apps", "ask_claude_code", { enabledInChat: true }),
      tool("toolfinder", "find_tools", { enabledInChat: true, companion: true, tokenEstimate: 100 }),
    ]);
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
    ipcMock.codingAppsStatus.mockImplementation(async () => FOUND);
    ipcMock.getToolSelection.mockImplementation(async () => ({ auto: true, max: 14 }));
  });
  afterEach(() => {
    cleanup();
    ipcMock.listChatTools.mockImplementation(async () => []);
    ipcMock.codingAppsStatus.mockImplementation(async () => NOT_CHECKED);
  });

  async function open(unsupported: boolean, nCtx = 8192) {
    await act(async () => {
      render(<ToolsPanel chatId={CHAT} nCtx={nCtx} unsupported={unsupported} />);
    });
    await act(async () => {
      fireEvent.click(toolsButton());
    });
  }
  const switches = () => [...document.querySelectorAll<HTMLButtonElement>('[role="checkbox"], [role="switch"]')];
  const box = (name: string) => checkboxFor(name);

  it("lets nothing be switched, and keeps saying why", async () => {
    await open(true);
    expect(screen.getByText(WHY)).toBeTruthy();
    // Choosing automatically, Files, read_file, Git, git_commit, Coding apps and Claude Code.
    expect(switches()).toHaveLength(7);
    for (const s of switches()) expect(s.disabled).toBe(true);
    // What is on for the chat still shows: it counts again with a model that can use tools.
    expect(isChecked(box("read_file"))).toBe(true);
    expect(isChecked(box("git_commit"))).toBe(false);
  });

  it("shows no token cost: the tools take none of this model's context", async () => {
    // A small context, where the tools that are on would take a large part.
    await open(true, 1000);
    expect(screen.getByText(WHY)).toBeTruthy();
    expect(toolsCost()).toBeNull();
    expect(screen.queryByText(LARGE)).toBeNull();
    const panel = screen.getByRole("dialog").textContent ?? "";
    expect(panel).not.toMatch(/~\d|tokens|% of context/);
    // Nor what a request would carry.
    expect(panel).not.toMatch(/shown|on request|Always included/);
    // The tools are still listed by name.
    expect(panel).toContain("read_file");
    expect(panel).toContain("git_commit");
  });

  it("leaves the panel of a model that can use tools as it was", async () => {
    await open(false, 1000);
    expect(screen.queryByText(WHY)).toBeNull();
    for (const s of switches()) expect(s.disabled).toBe(false);
    expect(toolsCost()!.textContent).toBe("~380 tokens (38% of context)");
    expect(screen.getByText(LARGE)).toBeTruthy();
    const panel = screen.getByRole("dialog").textContent ?? "";
    expect(panel).toContain("~140");
    expect(panel).toContain("shown");
    expect(panel).toContain("Always included with the tools above: find_tools");
    await act(async () => {
      fireEvent.click(box("git_commit"));
    });
    expect(ipcMock.setChatTools).toHaveBeenCalledWith(CHAT, ["read_file", "ask_claude_code", "git_commit"]);
  });
});

describe("ToolsPanel: header store integration (0.5.0 B1.1)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listChatTools.mockImplementation(async () => [tool("files", "read_file", { enabledInChat: true })]);
    ipcMock.listApprovedFolders.mockImplementation(async () => []);
    ipcMock.loadedSkills.mockImplementation(async () => []);
  });
  afterEach(cleanup);

  it("B1: opened through the header store, the panel reads the chat's tools and folders again", async () => {
    const { openToolsPanel, useHeader } = await import("../store/header");
    await act(async () => {
      render(<ToolsPanel chatId={CHAT} nCtx={8192} compact />);
    });
    expect(useHeader.getState().panelMounted).toBe(true);
    expect(useHeader.getState().toolCount).toBe(1);
    const toolCallsBefore = ipcMock.listChatTools.mock.calls.length;
    const folderCallsBefore = ipcMock.listApprovedFolders.mock.calls.length;
    await act(async () => {
      openToolsPanel();
    });
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(ipcMock.listChatTools.mock.calls.length).toBeGreaterThan(toolCallsBefore);
    expect(ipcMock.listApprovedFolders.mock.calls.length).toBeGreaterThan(folderCallsBefore);
  });

  it("B1: a panel that goes with its chat leaves the header store closed", async () => {
    const { openToolsPanel, useHeader } = await import("../store/header");
    const { unmount } = render(<ToolsPanel chatId={CHAT} nCtx={8192} compact />);
    await act(async () => {});
    await act(async () => {
      openToolsPanel();
    });
    expect(useHeader.getState().toolsOpen).toBe(true);
    unmount();
    expect(useHeader.getState().panelMounted).toBe(false);
    expect(useHeader.getState().toolsOpen).toBe(false);
    expect(useHeader.getState().toolCount).toBeNull();
  });

  it("B2: says Tools with no count when no tool is on", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [tool("files", "read_file", { enabledInChat: false })]);
    await act(async () => {
      render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    const btn = toolsButton();
    expect(btn.textContent).toBe(" Tools");
    expect(btn.textContent).not.toContain("(0)");
  });

  it("B2: says Tools (3) when three tools are on", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("files", "read_file", { enabledInChat: true }),
      tool("files", "write_file", { enabledInChat: true }),
      tool("files", "list_dir", { enabledInChat: true }),
    ]);
    await act(async () => {
      render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    expect(toolsButton().textContent).toBe(" Tools (3)");
  });

  it("shows Keep sign-ins for this chat with the browser tools", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [
      tool("browser", "browser_navigate", { enabledInChat: true }),
      tool("browser", "browser_snapshot", { enabledInChat: true }),
    ]);
    await openPanel();
    const sw = screen.getByRole("switch", { name: "Keep sign-ins for this chat" }) as HTMLButtonElement;
    expect(isChecked(sw)).toBe(false);
    expect(screen.getByText(/when the chat is deleted, the browser restarts or the app quits/)).toBeTruthy();
    await act(async () => {
      fireEvent.click(sw);
    });
    expect(ipcMock.setChatBrowserKeepSignins).toHaveBeenCalledWith(CHAT, true);
    expect(isChecked(sw)).toBe(true);
  });

  it("the Tools button shows its hint when focused", async () => {
    ipcMock.listChatTools.mockImplementation(async () => [tool("files", "read_file", { enabledInChat: true })]);
    await act(async () => {
      render(<ToolsPanel chatId={CHAT} nCtx={8192} />);
    });
    const btn = toolsButton();
    await act(async () => {
      btn.focus();
    });
    expect((await screen.findByRole("tooltip")).textContent).toBe("Tools for this chat");
  });
});

// A switch saves the whole list: one pressed before the last was saved and read again was built
// from the list without it, and took it back.
describe("ToolsPanel: switches pressed one right after the other", () => {
  let stored: string[] = [];
  beforeEach(() => {
    vi.clearAllMocks();
    stored = [];
    ipcMock.listChatTools.mockImplementation(async () =>
      ["read_file", "write_file"].map((n) => tool("files", n, { enabledInChat: stored.includes(n) })),
    );
  });
  afterEach(() => {
    cleanup();
    ipcMock.listChatTools.mockImplementation(async () => []);
    ipcMock.setChatTools.mockImplementation(async () => undefined);
  });

  it("keeps the first, saves them in order, and shows what was stored", async () => {
    const answers: (() => void)[] = [];
    ipcMock.setChatTools.mockImplementation(
      (_chat, enabled) =>
        new Promise((resolve) =>
          answers.push(() => {
            stored = enabled;
            resolve();
          }),
        ),
    );
    await openPanel();
    await act(async () => {
      fireEvent.click(checkboxFor("read_file"));
    });
    expect(isChecked(checkboxFor("read_file"))).toBe(true);
    await act(async () => {
      fireEvent.click(checkboxFor("write_file"));
    });
    // The second waits for the first, whose answer does not undo it.
    expect(ipcMock.setChatTools).toHaveBeenCalledTimes(1);
    await act(async () => answers[0]!());
    expect(ipcMock.setChatTools).toHaveBeenLastCalledWith(CHAT, ["read_file", "write_file"]);
    expect(isChecked(checkboxFor("write_file"))).toBe(true);
    await act(async () => answers[1]!());
    expect(isChecked(checkboxFor("read_file"))).toBe(true);
    expect(isChecked(checkboxFor("write_file"))).toBe(true);
  });

  it("shows the stored switches again when a save fails", async () => {
    ipcMock.setChatTools.mockRejectedValue({ code: "x", message: "No.", nextStep: "", details: "" });
    await openPanel();
    await act(async () => {
      fireEvent.click(checkboxFor("read_file"));
    });
    expect(isChecked(checkboxFor("read_file"))).toBe(false);
  });

  it("reads the tools again when they were switched elsewhere in this chat", async () => {
    await openPanel();
    ipcMock.listChatTools.mockClear();
    await act(async () => void window.dispatchEvent(new CustomEvent("chat-tools-changed", { detail: CHAT + 1 })));
    expect(ipcMock.listChatTools).not.toHaveBeenCalled();
    await act(async () => void window.dispatchEvent(new CustomEvent("chat-tools-changed", { detail: CHAT })));
    expect(ipcMock.listChatTools).toHaveBeenCalledTimes(1);
  });
});
