// The numbers and full lists of the projects follow the chats: deleting, renaming or pinning one
// sends no `projects-changed`.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ChatSummary, Project } from "../lib/types";

const ipcMock = vi.hoisted(() => ({
  listProjects: vi.fn<() => Promise<Project[]>>(),
  listChats: vi.fn<(q: string | null, limit?: number, projectId?: number) => Promise<ChatSummary[]>>(),
  countChats: vi.fn(async () => 7),
  onProjectsChanged: vi.fn(async () => () => undefined),
  deleteChat: vi.fn<(id: number) => Promise<void>>(),
  createChat: vi.fn(async (modelRef: string | null, projectId: number) => ({ id: 9, modelRef, projectId })),
  getChat: vi.fn(async (id: number) => ({ chat: { id, modelRef: null }, messages: [] })),
  createProject: vi.fn(async (name: string) => ({ id: 2, name, folder: null, defaultModelRef: null, folded: false, chats: 0, libraryId: null })),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { followProjects, useProjects } = await import("./projects");
const { useApp } = await import("./app");
const { draftOf, editDraft } = await import("./drafts");

let stored: ChatSummary[] = [];
let stop: () => void = () => undefined;

beforeEach(async () => {
  vi.clearAllMocks();
  stored = Array.from({ length: 7 }, (_, i) => ({
    id: i + 1,
    title: `Chapter ${i + 1}`,
    updatedAt: i,
    snippet: null,
    pinnedAt: null,
    projectId: 1,
  }));
  ipcMock.listProjects.mockImplementation(async () => [
    { id: 1, name: "Book", folder: null, defaultModelRef: null, folded: false, chats: stored.length, libraryId: null },
  ]);
  ipcMock.listChats.mockImplementation(async () => [...stored]);
  ipcMock.deleteChat.mockImplementation(async (id) => {
    stored = stored.filter((c) => c.id !== id);
  });
  useApp.setState({ chats: [], search: "", activeChatId: null });
  useProjects.setState({ projects: [], loaded: false, allChatsByProject: {}, dialog: null });
  stop = followProjects();
  await vi.waitFor(() => expect(useProjects.getState().projects).toHaveLength(1));
});
afterEach(() => stop());

it("a deleted chat leaves its project's number and full list", async () => {
  await useProjects.getState().loadAllProjectChats(1);
  await useApp.getState().deleteChat(3);
  await vi.waitFor(() => expect(useProjects.getState().projects[0]?.chats).toBe(6));
  await vi.waitFor(() =>
    expect(useProjects.getState().allChatsByProject[1]?.map((c) => c.id)).toEqual([1, 2, 4, 5, 6, 7]),
  );
});

it("reads no full list that was not asked for, and nothing for a search's results", async () => {
  ipcMock.listChats.mockClear();
  ipcMock.listProjects.mockClear();
  useApp.setState({ search: "chapter", chats: [] });
  expect(ipcMock.listProjects).not.toHaveBeenCalled();
  useApp.setState({ search: "", chats: [] });
  await vi.waitFor(() => expect(ipcMock.listProjects).toHaveBeenCalledTimes(1));
  expect(ipcMock.listChats).not.toHaveBeenCalled();
  expect(useProjects.getState().allChatsByProject).toEqual({});
});

it("a new chat takes what was written on the first screen, and nothing of another chat's", async () => {
  editDraft(null, (d) => ({ ...d, text: "half a message" }));
  await useProjects.getState().newChatInProject(1);
  expect(useApp.getState().activeChatId).toBe(9);
  expect(draftOf(9).text).toBe("half a message");
  expect(draftOf(null).text).toBe("");

  ipcMock.createChat.mockResolvedValueOnce({ id: 10, modelRef: null, projectId: 1 });
  await useProjects.getState().newChatInProject(1);
  expect(draftOf(10).text).toBe("");
  expect(draftOf(9).text).toBe("half a message");
});

// [1.1.0 V2] The projects are not in the archived view: a new one is shown, not left out of sight.
it("leaves the archived view when a project is made", async () => {
  useApp.setState({ showArchived: true });
  await useProjects.getState().createProject("Garden");
  expect(useApp.getState().showArchived).toBe(false);
});
