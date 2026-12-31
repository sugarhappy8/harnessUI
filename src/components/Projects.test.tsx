import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { render } from "../lib/testing/renderWithUi";
import type { ChatSummary, Project } from "../lib/types";

const ipcMock = vi.hoisted(() => ({
  listProjects: vi.fn<() => Promise<Project[]>>(),
  createProject: vi.fn<(name: string) => Promise<Project>>(),
  updateProject: vi.fn(),
  deleteProject: vi.fn(),
  setChatProject: vi.fn(),
  approveProjectFolder: vi.fn(),
  removeProjectFolder: vi.fn(),
  listProjectTools: vi.fn(),
  setProjectTools: vi.fn(),
  listChats: vi.fn(),
  createChat: vi.fn(),
  listApprovedFolders: vi.fn(),
  removeApprovedFolder: vi.fn(),
  stopHotkeyStatus: vi.fn(),
  getTerminalPassThrough: vi.fn(),
  getApprovalModeDefault: vi.fn(),
  listModelOptions: vi.fn(async () => []),
  onProjectsChanged: vi.fn(async () => () => undefined),
  libraryStatus: vi.fn(async (libraryId: number) => ({
    libraryId,
    model: { state: "notOffered" },
    reranker: { state: "notOffered" },
    folders: [],
    state: "idle",
    done: 0,
    total: 0,
    passages: 0,
    lastCheckedAt: null,
  })),
  libraryAddFolder: vi.fn(),
  libraryRemoveFolder: vi.fn(),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("./context/api", () => ({
  listPins: vi.fn(async () => ({ pins: [], max: 20, maxChars: 1000 })),
  addPin: vi.fn(),
  editPin: vi.fn(),
  removePin: vi.fn(),
  movePin: vi.fn(),
  setPinScope: vi.fn(),
  onPinsChanged: vi.fn(async () => () => undefined),
}));

const contextApi = await import("./context/api");
const { useProjects } = await import("../store/projects");
const { ProjectList } = await import("./ProjectList");
const { ProjectDialog } = await import("./ProjectDialog");
const { MoveToProjectMenu } = await import("./MoveToProjectMenu");
const { PermissionsSettings } = await import("./PermissionsSettings");
const { PROJECT_WORDS } = await import("../lib/words");

function makeProjects(count: number): Project[] {
  return Array.from({ length: count }, (_, i) => ({
    id: i + 1,
    name: `Project ${i + 1}`,
    folder: i === 0 ? "/home/me/book" : null,
    defaultModelRef: null,
    folded: i > 0,
    chats: i === 0 ? 7 : 0,
    libraryId: null,
  }));
}

function makeChats(projectId: number, count: number): ChatSummary[] {
  return Array.from({ length: count }, (_, i) => ({
    id: 100 + i,
    title: `Chapter ${i + 1}`,
    updatedAt: 1_700_000_000_000 + i * 1000,
    snippet: null,
    pinnedAt: null,
    projectId,
  }));
}

describe("Projects UI (0.6.5 C3.4)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useProjects.setState({ projects: [], loaded: true, allChatsByProject: {}, dialog: null });
    ipcMock.listProjectTools.mockResolvedValue([]);
    ipcMock.stopHotkeyStatus.mockResolvedValue({ accelerator: "Control+Alt+Backspace", registered: true, error: null });
    ipcMock.getTerminalPassThrough.mockResolvedValue([]);
    ipcMock.getApprovalModeDefault.mockResolvedValue("ask");
  });
  afterEach(cleanup);

  it("renders 100 projects, each folded or with at most five chats initially, and offers Show all", () => {
    const projects = makeProjects(100);
    const chats = makeChats(1, 7);
    useProjects.setState({ projects, loaded: true, allChatsByProject: {}, dialog: null });
    render(
      <ProjectList
        chats={chats}
        renderChatRow={(c) => (
          <li key={c.id} data-proj-chat={c.id}>
            {c.title}
          </li>
        )}
      />,
    );
    expect(screen.getByText("Project 1")).toBeTruthy();
    expect(screen.getByText("Project 100")).toBeTruthy();
    expect(document.querySelectorAll("[data-proj-chat]")).toHaveLength(5);
    expect(screen.getByRole("button", { name: PROJECT_WORDS.showAll(7) })).toBeTruthy();
  });

  // [1.1.0 V5] The key that chose a row can still be held as its dialog opens on Cancel.
  it("closes neither dialog of a project's menu with the held key that opened it", async () => {
    for (const [row, role] of [[PROJECT_WORDS.editProject, "dialog"], [PROJECT_WORDS.deleteProject, "alertdialog"]] as const) {
      useProjects.setState({ projects: makeProjects(1), loaded: true, allChatsByProject: {}, dialog: null });
      const view = render(
        <>
          <ProjectList chats={[]} renderChatRow={() => null} />
          <ProjectDialog />
        </>,
      );
      fireEvent.keyDown(screen.getByRole("button", { name: "Project options for Project 1" }), { key: "Enter" });
      fireEvent.click(screen.getByRole("menuitem", { name: row }));
      const dialog = await screen.findByRole(role);
      await waitFor(() => expect(document.activeElement).toBe(within(dialog).getAllByRole("button", { name: "Cancel" })[0]));
      await waitFor(() => expect(fireEvent.keyDown(document.activeElement!, { key: "Enter", repeat: true }), row).toBe(false));
      expect(fireEvent.keyDown(document.activeElement!, { key: "Enter" }), row).toBe(true);
      view.unmount();
    }
  });

  it("asks before a chat moves to a project with a folder, also with the key that chose it still held", async () => {
    useProjects.setState({ projects: makeProjects(1), loaded: true });
    render(<MoveToProjectMenu chat={{ ...makeChats(1, 1)[0]!, projectId: null }} />);
    fireEvent.keyDown(screen.getByRole("button", { name: `${PROJECT_WORDS.moveToProject} Chapter 1` }), { key: "Enter" });
    fireEvent.click(screen.getByRole("menuitem", { name: "Project 1" }));
    const question = await screen.findByRole("alertdialog");
    const cancel = within(question).getByRole("button", { name: PROJECT_WORDS.cancel });
    await waitFor(() => expect(document.activeElement).toBe(cancel));
    await waitFor(() => expect(fireEvent.keyDown(cancel, { key: "Enter", repeat: true })).toBe(false));
    expect(fireEvent.keyDown(cancel, { key: "Enter" })).toBe(true);
  });

  it("offers Show all while chats of a project are missing from the newest ones, also when none of them is there", async () => {
    const project = { ...makeProjects(1)[0]!, chats: 3 };
    const chats = makeChats(1, 3);
    useProjects.setState({ projects: [project], loaded: true, allChatsByProject: {}, dialog: null });
    ipcMock.listChats.mockResolvedValue(chats);
    const row = (c: ChatSummary) => (
      <li key={c.id} data-proj-chat={c.id}>
        {c.title}
      </li>
    );
    const { rerender } = render(<ProjectList chats={[]} renderChatRow={row} />);
    expect(document.querySelectorAll("[data-proj-chat]")).toHaveLength(0);
    rerender(<ProjectList chats={chats.slice(0, 1)} renderChatRow={row} />);
    expect(document.querySelectorAll("[data-proj-chat]")).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: PROJECT_WORDS.showAll(3) }));
    await waitFor(() => expect(document.querySelectorAll("[data-proj-chat]")).toHaveLength(3));
    expect(ipcMock.listChats).toHaveBeenCalledWith(null, 500, 1);
    // All of them are there, and they are few: nothing more to show or to fold.
    expect(screen.queryByRole("button", { name: /^Show/ })).toBeNull();
  });

  it("ProjectDialog keeps the first of two quick switches in a project's tools", async () => {
    const tool = (name: string) => ({
      exposed: name, server: "files", original: name, description: "", enabledInChat: false, available: true,
      schemaError: null, tokenEstimate: 1, companion: false, shown: false,
    });
    let stored: string[] = [];
    ipcMock.listProjectTools.mockImplementation(async () =>
      ["read_file", "write_file"].map((n) => ({ ...tool(n), enabledInChat: stored.includes(n) })),
    );
    ipcMock.setProjectTools.mockImplementation(async (_id: number, enabled: string[]) => {
      stored = enabled;
    });
    useProjects.setState({ projects: makeProjects(1), loaded: true, allChatsByProject: {}, dialog: 1 });
    render(<ProjectDialog />);
    const first = await screen.findByRole("checkbox", { name: "read_file" });
    // Both before the first save has answered.
    fireEvent.click(first);
    fireEvent.click(screen.getByRole("checkbox", { name: "write_file" }));
    await waitFor(() => expect(ipcMock.setProjectTools).toHaveBeenCalledTimes(2));
    expect(ipcMock.setProjectTools).toHaveBeenLastCalledWith(1, ["read_file", "write_file"]);
    await waitFor(() => expect(first.getAttribute("aria-checked")).toBe("true"));
  });

  it("ProjectDialog asks only for the name first, then shows all fields after Create", async () => {
    const created: Project = {
      id: 11,
      name: "Book",
      folder: null,
      defaultModelRef: null,
      folded: false,
      chats: 0,
      libraryId: null,
    };
    ipcMock.createProject.mockResolvedValue(created);
    ipcMock.listProjects.mockResolvedValue([created]);
    useProjects.setState({ projects: [], loaded: true, allChatsByProject: {}, dialog: "new" });

    render(<ProjectDialog />);
    fireEvent.change(screen.getByLabelText(PROJECT_WORDS.nameLabel), { target: { value: "Book" } });
    fireEvent.click(screen.getByRole("button", { name: PROJECT_WORDS.create }));
    await waitFor(() => expect(ipcMock.createProject).toHaveBeenCalledWith("Book"));
    expect(await screen.findByText(PROJECT_WORDS.newChatsOnlyNote)).toBeTruthy();
    expect(screen.getByRole("button", { name: PROJECT_WORDS.chooseFolder })).toBeTruthy();
  });

  it("PermissionsSettings tags a project's folder and calls removeProjectFolder", async () => {
    ipcMock.listApprovedFolders.mockResolvedValue([
      { id: 5, path: "/home/me/book", chatId: null, projectId: 1, projectName: "Book" },
    ]);
    ipcMock.removeProjectFolder.mockResolvedValue({ id: 1, name: "Book", folder: null, defaultModelRef: null, folded: false, chats: 0, libraryId: null });

    render(<PermissionsSettings />);
    expect(await screen.findByText(PROJECT_WORDS.projectTag("Book"))).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Remove /home/me/book" }));
    await waitFor(() => expect(ipcMock.removeProjectFolder).toHaveBeenCalledWith(1));
    expect(ipcMock.removeApprovedFolder).not.toHaveBeenCalled();
  });

  it("Escape in a pin being edited drops that edit and leaves ProjectDialog open", async () => {
    vi.mocked(contextApi.listPins).mockResolvedValueOnce({
      pins: [{ id: 5, scope: "project", text: "Answer in German." }],
      max: 20,
      maxChars: 1000,
    } as never);
    useProjects.setState({ projects: makeProjects(1), loaded: true, allChatsByProject: {}, dialog: 1 });
    render(<ProjectDialog />);
    // [1.1.0 V7] On the edit's buttons as in its field.
    for (const at of ["Pinned instruction", "Discard changes"]) {
      fireEvent.click(await screen.findByRole("button", { name: "Edit pin" }));
      const control = at === "Discard changes" ? screen.getByRole("button", { name: at }) : screen.getByRole("textbox", { name: at });
      fireEvent.keyDown(control, { key: "Escape" });
      expect(screen.queryByRole("textbox", { name: "Pinned instruction" }), at).toBeNull();
      expect(useProjects.getState().dialog, at).toBe(1);
    }
    // Anywhere else in it Escape closes it, as before.
    fireEvent.keyDown(screen.getByRole("textbox", { name: "New pinned instruction" }), { key: "Escape" });
    expect(useProjects.getState().dialog).toBeNull();
  });

  it("ProjectDialog lets a project switch to its own library and renders its folder list (0.6.5 C3.10)", async () => {
    const base: Project = {
      id: 11,
      name: "Book",
      folder: null,
      defaultModelRef: null,
      folded: false,
      chats: 0,
      libraryId: null,
    };
    const withLib: Project = { ...base, libraryId: 42 };
    ipcMock.updateProject.mockResolvedValue(withLib);
    ipcMock.listProjects.mockResolvedValue([withLib]);
    useProjects.setState({ projects: [base], loaded: true, allChatsByProject: {}, dialog: 11 });

    render(<ProjectDialog />);
    fireEvent.click(screen.getByRole("radio", { name: PROJECT_WORDS.libraryOwn }));
    await waitFor(() => expect(ipcMock.updateProject).toHaveBeenCalledWith(11, { ownLibrary: true }));
    expect(await screen.findByRole("button", { name: "Add a folder…" })).toBeTruthy();
  });
});
