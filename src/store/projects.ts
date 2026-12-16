// [0.6.5 C3.4b] Projects store: keeps the projects list in sync with `projects-changed`
// and performs project actions without modifying `src/store/app.ts`.
import { create } from "zustand";
import * as ipc from "../lib/ipc";
import type { ChatSummary, Project, ProjectPatch } from "../lib/types";
import { useApp } from "./app";

interface ProjectsState {
  projects: Project[];
  loaded: boolean;
  /** Expanded per-project chat lists fetched via `listChats(null, undefined, projectId)` for "Show all". */
  allChatsByProject: Record<number, ChatSummary[]>;
  /** Currently open ProjectDialog state (`null` = closed, `"new"` = creating, `number` = editing project id). */
  dialog: null | "new" | number;

  refresh: () => Promise<void>;
  openNewDialog: () => void;
  openEditDialog: (projectId: number) => void;
  closeDialog: () => void;

  createProject: (name: string) => Promise<Project>;
  updateProject: (id: number, patch: ProjectPatch) => Promise<Project>;
  deleteProject: (id: number) => Promise<void>;
  moveChat: (chatId: number, projectId: number | null) => Promise<void>;
  newChatInProject: (projectId: number) => Promise<void>;
  approveFolder: (projectId: number) => Promise<Project | null>;
  removeFolder: (projectId: number) => Promise<Project>;
  setTools: (projectId: number, enabled: string[]) => Promise<void>;
  loadAllProjectChats: (projectId: number) => Promise<ChatSummary[]>;
  clearProjectChatsCache: (projectId: number) => void;
}

export const useProjects = create<ProjectsState>((set, get) => ({
  projects: [],
  loaded: false,
  allChatsByProject: {},
  dialog: null,

  refresh: async () => {
    try {
      const list = await ipc.listProjects();
      set({ projects: list, loaded: true });
    } catch {
      set({ loaded: true });
    }
  },

  openNewDialog: () => set({ dialog: "new" }),
  openEditDialog: (projectId) => set({ dialog: projectId }),
  closeDialog: () => set({ dialog: null }),

  createProject: async (name) => {
    const created = await ipc.createProject(name);
    await get().refresh();
    return created;
  },

  updateProject: async (id, patch) => {
    const updated = await ipc.updateProject(id, patch);
    set((s) => ({
      projects: s.projects.map((p) => (p.id === id ? updated : p)),
    }));
    return updated;
  },

  deleteProject: async (id) => {
    await ipc.deleteProject(id);
    set((s) => {
      const nextCache = { ...s.allChatsByProject };
      delete nextCache[id];
      return {
        projects: s.projects.filter((p) => p.id !== id),
        allChatsByProject: nextCache,
        dialog: s.dialog === id ? null : s.dialog,
      };
    });
    const app = useApp.getState();
    await app.refreshChats();
    if (app.activeChatId !== null && app.detail?.chat.projectId === id) {
      await app.openChat(app.activeChatId);
    }
  },

  moveChat: async (chatId, projectId) => {
    await ipc.setChatProject(chatId, projectId);
    set({ allChatsByProject: {} });
    await get().refresh();
    const app = useApp.getState();
    await app.refreshChats();
    if (app.activeChatId === chatId) {
      await app.openChat(chatId);
    }
  },

  newChatInProject: async (projectId) => {
    const app = useApp.getState();
    const rt = app.runtime;
    const loaded =
      rt && rt.modelPath && (rt.state === "ready" || rt.state === "starting") ? `local:${rt.modelPath}` : null;
    const open = app.detail?.chat.modelRef ?? null;
    const notLoaded = open !== null && open.startsWith("local:") && loaded !== null && open !== loaded;
    const modelRef = (notLoaded ? null : open) ?? loaded ?? app.modelOptions.find((o) => !o.cantOpen)?.ref ?? null;
    const chat = await ipc.createChat(modelRef, projectId);
    set((s) => {
      const nextCache = { ...s.allChatsByProject };
      delete nextCache[projectId];
      return { allChatsByProject: nextCache };
    });
    await get().refresh();
    await app.refreshChats();
    await app.openChat(chat.id);
  },

  approveFolder: async (projectId) => {
    const updated = await ipc.approveProjectFolder(projectId);
    if (updated) {
      set((s) => ({
        projects: s.projects.map((p) => (p.id === projectId ? updated : p)),
      }));
    }
    return updated;
  },

  removeFolder: async (projectId) => {
    const updated = await ipc.removeProjectFolder(projectId);
    set((s) => ({
      projects: s.projects.map((p) => (p.id === projectId ? updated : p)),
    }));
    const app = useApp.getState();
    if (app.activeChatId !== null && app.detail?.chat.projectId === projectId) {
      await app.openChat(app.activeChatId);
    }
    return updated;
  },

  setTools: async (projectId, enabled) => {
    await ipc.setProjectTools(projectId, enabled);
  },

  loadAllProjectChats: async (projectId) => {
    const list = await ipc.listChats(null, 500, projectId);
    set((s) => ({
      allChatsByProject: { ...s.allChatsByProject, [projectId]: list },
    }));
    return list;
  },

  clearProjectChatsCache: (projectId) =>
    set((s) => {
      const next = { ...s.allChatsByProject };
      delete next[projectId];
      return { allChatsByProject: next };
    }),
}));

/** Subscribes to backend `projects-changed` events and does an initial load. */
export function followProjects(): () => void {
  let alive = true;
  let unlisten: (() => void) | undefined;
  void useProjects.getState().refresh();
  void ipc.onProjectsChanged(() => {
    if (alive) void useProjects.getState().refresh();
  }).then((fn) => {
    if (alive) unlisten = fn;
    else fn();
  });
  return () => {
    alive = false;
    unlisten?.();
  };
}
