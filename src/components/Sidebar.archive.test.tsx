// [1.1.0 V2] The chat list's Archive row button and Archived switch.
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ChatSummary, Project } from "../lib/types";

vi.mock("../lib/ipc", () => ({
  isTauri: () => false,
  listChats: vi.fn(async () => []),
  countChats: vi.fn(async () => 0),
  appInfo: vi.fn(async () => ({ upgradeCopies: false })),
}));
vi.mock("./studio/api");

const ipc = await import("../lib/ipc");
const { Sidebar } = await import("./Sidebar");
const { useApp } = await import("../store/app");
const { useStudio } = await import("../store/studio");
const { useProjects } = await import("../store/projects");

const original = useApp.getState();
const now = Date.now();
const chat = (id: number, title: string, extra: Partial<ChatSummary> = {}): ChatSummary => ({
  id,
  title,
  updatedAt: now - id * 1000,
  snippet: null,
  pinnedAt: null,
  projectId: null,
  ...extra,
});
const ALPHA = chat(1, "Alpha");
const BETA = chat(2, "Beta");
const GAMMA = chat(3, "Gamma");
const OLD = chat(7, "Old plans", { updatedAt: now - 40 * 86_400_000, projectId: 4 });
const PAST = chat(8, "Past trip");
const BOOK: Project = { id: 4, name: "Book", folder: null, defaultModelRef: null, folded: false, chats: 0, libraryId: null };

/** As the store does it: an archived chat leaves its side of the list. */
const setChatArchived = vi.fn(async (id: number, archived: boolean) => {
  const { chats, archivedChats } = useApp.getState();
  useApp.setState(
    archived
      ? { chats: chats.filter((c) => c.id !== id) }
      : { archivedChats: (archivedChats ?? []).filter((c) => c.id !== id) },
  );
});
const refreshArchivedTotal = vi.fn(async () => undefined);
const setShowArchived = vi.fn();
const loadOlderChats = vi.fn(async () => undefined);

function show(patch: Partial<ReturnType<typeof useApp.getState>> = {}, projects: Project[] = []) {
  useStudio.setState({ view: "chat", live: {} });
  useProjects.setState({ projects, allChatsByProject: {} });
  useApp.setState({
    runtime: null,
    chats: [ALPHA, BETA, GAMMA],
    chatLimit: 500,
    chatTotal: 3,
    archivedChats: null,
    archivedLimit: 500,
    archivedTotal: 0,
    showArchived: false,
    activeChatId: null,
    search: "",
    approvals: [],
    generation: null,
    runningTurn: null,
    error: null,
    setChatArchived,
    refreshArchivedTotal,
    setShowArchived,
    loadOlderChats,
    ...patch,
  });
  render(<Sidebar onOpenSettings={() => undefined} onOpenModels={() => undefined} />);
}

const theSwitch = () => screen.queryByRole("switch", { name: "Archived" });
const rowOf = (title: string) => screen.getByRole("button", { name: title });
/** A row by its chat's id: a row's name also has its project's name, or its marks. */
const rowId = (id: number) => document.querySelector(`[data-chat-row="${id}"]`);

async function press(name: string) {
  const button = screen.getByRole("button", { name });
  button.focus();
  await act(async () => {
    fireEvent.click(button);
  });
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  useApp.setState({
    setChatArchived: original.setChatArchived,
    refreshArchivedTotal: original.refreshArchivedTotal,
    setShowArchived: original.setShowArchived,
    loadOlderChats: original.loadOlderChats,
    deleteChat: original.deleteChat,
    showArchived: false,
    archivedChats: null,
    archivedTotal: null,
    search: "",
    error: null,
  });
});

describe("the Archived switch", () => {
  it("is offered only while there are archived chats, or it is on", () => {
    show({ archivedTotal: 0 });
    expect(theSwitch()).toBeNull();
    act(() => useApp.setState({ archivedTotal: null }));
    expect(theSwitch()).toBeNull();
    act(() => useApp.setState({ archivedTotal: 2 }));
    expect(theSwitch()?.getAttribute("aria-checked")).toBe("false");
    act(() => useApp.setState({ archivedTotal: 0, showArchived: true, archivedChats: [] }));
    expect(theSwitch()?.getAttribute("aria-checked")).toBe("true");
  });

  it("turns the archived view on and off", () => {
    show({ archivedTotal: 2 });
    fireEvent.click(theSwitch()!);
    expect(setShowArchived).toHaveBeenCalledWith(true);
    act(() => useApp.setState({ showArchived: true, archivedChats: [PAST] }));
    fireEvent.click(theSwitch()!);
    expect(setShowArchived).toHaveBeenLastCalledWith(false);
  });

  it("never leaves the focus on the page when turning the view off takes the switch with it", () => {
    for (const [left, after] of [
      [0, () => screen.getByRole("button", { name: "New chat" })],
      [2, () => theSwitch()!],
    ] as const) {
      // As the store does it.
      setShowArchived.mockImplementationOnce((on: boolean) => useApp.setState({ showArchived: on, archivedChats: null }));
      show({ showArchived: true, archivedChats: [], archivedTotal: left });
      theSwitch()!.focus();
      fireEvent.click(theSwitch()!);
      expect(theSwitch() === null, `with ${left} left`).toBe(left === 0);
      expect(document.activeElement, `with ${left} left`).toBe(after());
      cleanup();
    }
  });

  it("reads the number of archived chats itself, and again when the chats change", async () => {
    vi.mocked(ipc.countChats).mockImplementation(async (archived?: boolean) => (archived ? 2 : 3));
    await act(async () => {
      show({ refreshArchivedTotal: original.refreshArchivedTotal, archivedTotal: null });
    });
    expect(ipc.countChats).toHaveBeenCalledWith(true);
    expect(theSwitch()).not.toBeNull();
    vi.mocked(ipc.countChats).mockClear();
    await act(async () => {
      useApp.setState({ chats: [ALPHA] });
    });
    expect(ipc.countChats).toHaveBeenCalledWith(true);
  });
});

describe("archiving from a row", () => {
  it("archives the chat and gives the focus to the next row", async () => {
    show();
    await press("Archive Alpha");
    expect(setChatArchived).toHaveBeenCalledWith(1, true);
    expect(screen.queryByRole("button", { name: "Alpha" })).toBeNull();
    expect(document.activeElement).toBe(rowOf("Beta"));
  });

  it("gives the focus to the row before when the last one goes, and to New chat when none is left", async () => {
    show();
    await press("Archive Gamma");
    expect(document.activeElement).toBe(rowOf("Beta"));
    await press("Archive Alpha");
    await press("Archive Beta");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "New chat" }));
  });

  it("leaves the focus where the person took it while the chat was being archived", async () => {
    let release: () => void = () => undefined;
    setChatArchived.mockImplementationOnce(
      (id: number) =>
        new Promise<void>((done) => {
          release = () => {
            useApp.setState({ chats: useApp.getState().chats.filter((c) => c.id !== id) });
            done();
          };
        }),
    );
    show();
    await press("Archive Alpha");
    const box = screen.getByRole("textbox");
    box.focus();
    await act(async () => release());
    expect(document.activeElement).toBe(box);
  });

  // The next row moves up under the pointer, so the second press of a double press is on it.
  it("archives one chat for a double press, and others again after it", async () => {
    show();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Archive Alpha" }), { detail: 1 });
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Archive Beta" }), { detail: 2 });
    });
    expect(setChatArchived.mock.calls).toEqual([[1, true]]);
    // A later press, or a key press (which counts none), archives as before.
    await press("Archive Beta");
    expect(setChatArchived).toHaveBeenLastCalledWith(2, true);
  });

  it("says why a chat could not be archived, and keeps its row", async () => {
    setChatArchived.mockRejectedValueOnce({ code: "storage", message: "No.", nextStep: "", details: "" });
    show();
    await press("Archive Alpha");
    expect(useApp.getState().error?.message).toBe("No.");
    expect(rowOf("Alpha")).toBeTruthy();
  });

  it("leaves room for the five buttons of a row where projects are (24px each)", () => {
    show({}, [BOOK]);
    const rename = screen.getByRole("button", { name: "Rename Alpha" });
    const actions = rename.parentElement as HTMLElement;
    expect(actions.querySelectorAll("button")).toHaveLength(5);
    expect(actions.className).toContain("[&>button]:w-6");
    for (const when of ["group-hover", "group-focus-within", "[@media(hover:none)]"]) {
      expect(rowOf("Alpha").className.split(" "), when).toContain(`${when}:pr-30`);
    }
  });

  it("goes to another chat's row when both rows of a pinned project chat go at once", async () => {
    const pinned = chat(1, "Alpha", { pinnedAt: now, projectId: 4 });
    const { container } = { container: document.body };
    show({ chats: [pinned, BETA] }, [{ ...BOOK, chats: 1 }]);
    const buttons = screen.getAllByRole("button", { name: "Archive Alpha" });
    expect(buttons).toHaveLength(2);
    buttons[0]!.focus();
    await act(async () => {
      fireEvent.click(buttons[0]!);
    });
    expect(within(container).queryByRole("button", { name: "Alpha" })).toBeNull();
    expect(document.activeElement).toBe(rowOf("Beta"));
  });

  // A pinned chat of a project has a row in the list and one in its project, which is read again
  // later than the list: the focus must not go to the row that is still on its way out.
  it("goes past the same chat's other row, which stays until the project's list is read", async () => {
    const pinned = chat(1, "Alpha", { pinnedAt: now, projectId: 4 });
    show({ chats: [pinned] }, [{ ...BOOK, chats: 1 }]);
    act(() => useProjects.setState({ allChatsByProject: { 4: [pinned] } }));
    const inList = within(document.querySelector<HTMLElement>('nav li[data-item="1"]')!);
    const button = inList.getByRole("button", { name: "Archive Alpha" });
    button.focus();
    await act(async () => {
      fireEvent.click(button);
    });
    expect(screen.getAllByRole("button", { name: "Archive Alpha" })).toHaveLength(1);
    act(() => useProjects.setState({ allChatsByProject: { 4: [] } }));
    expect(screen.queryByRole("button", { name: "Archive Alpha" })).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "New chat" }));
  });

  it("gives the focus on when the pressed row goes only with the project's own list", async () => {
    const alpha = chat(1, "Alpha", { projectId: 4 });
    const beta = chat(2, "Beta", { projectId: 4 });
    show({ chats: [alpha, beta] }, [{ ...BOOK, chats: 2 }]);
    act(() => useProjects.setState({ allChatsByProject: { 4: [alpha, beta] } }));
    await press("Archive Alpha");
    // The list is read first: the project's own list still holds Alpha, so its row stays.
    expect(rowId(1)).not.toBeNull();
    act(() => useProjects.setState({ allChatsByProject: { 4: [beta] } }));
    expect(rowId(1)).toBeNull();
    expect(document.activeElement).toBe(rowId(2));
  });
});

describe("the list with every chat archived", () => {
  it("says they are archived, not that there are none", () => {
    show({ chats: [], chatTotal: 0, archivedTotal: 2 });
    expect(screen.getByText("All chats are archived.")).toBeTruthy();
    expect(screen.queryByText("No chats yet.")).toBeNull();
    // Not before the chats are read, when their number is not known.
    act(() => useApp.setState({ chatTotal: null }));
    expect(screen.getByText("No chats yet.")).toBeTruthy();
    act(() => useApp.setState({ chatTotal: 0, archivedTotal: 0 }));
    expect(screen.getByText("No chats yet.")).toBeTruthy();
  });
});

describe("what an empty list says", () => {
  // The floor for text is 14px: `text-sm`.
  it("is at the body size, on both sides of the archive", () => {
    show({ chats: [], chatTotal: 0 });
    expect(screen.getByText("No chats yet.").className.split(" ")).toContain("text-sm");
    act(() => useApp.setState({ showArchived: true, archivedChats: [], archivedTotal: 0 }));
    expect(screen.getByText("No archived chats.").className.split(" ")).toContain("text-sm");
  });
});

describe("the archived view", () => {
  const view = (patch: Partial<ReturnType<typeof useApp.getState>> = {}) =>
    show({ showArchived: true, archivedChats: [PAST, OLD], archivedTotal: 2, ...patch }, [BOOK]);

  it("is one flat list, without the projects, the headings or the other chats", () => {
    view();
    expect(rowOf("Past trip")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Alpha" })).toBeNull();
    expect(document.querySelectorAll("nav li[aria-hidden]")).toHaveLength(0);
    expect(document.querySelector("[data-projects-section]")).toBeNull();
    // Its project's name is under the row, as in a search.
    expect(document.querySelector('[data-chat-row="7"]')?.textContent).toContain("Book");
    expect(screen.getByRole("button", { name: "Unarchive Old plans" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Archive Old plans" })).toBeNull();
  });

  it("says it is empty in its own words, and only once its list is read", () => {
    view({ archivedChats: null });
    expect(screen.queryByText("No archived chats.")).toBeNull();
    expect(screen.queryByText("No chats yet.")).toBeNull();
    act(() => useApp.setState({ archivedChats: [] }));
    expect(screen.getByText("No archived chats.")).toBeTruthy();
    act(() => useApp.setState({ search: "ferry" }));
    expect(screen.getByText("No archived chats match.")).toBeTruthy();
    expect(screen.queryByText("No chats match.")).toBeNull();
  });

  it("counts the archived chats in the search box", () => {
    view({ archivedTotal: 12 });
    const box = screen.getByRole("textbox", { name: "Search archived chats" });
    expect(box.getAttribute("placeholder")).toBe("Search 12 archived (Ctrl+K)");
    for (const none of [null, 0]) {
      act(() => useApp.setState({ archivedTotal: none }));
      expect(box.getAttribute("placeholder"), String(none)).toBe("Search archived (Ctrl+K)");
    }
  });

  it("offers older archived chats by the archived list's own length and number", () => {
    view({ archivedChats: [PAST, OLD], archivedLimit: 2, archivedTotal: 5, chatLimit: 500 });
    fireEvent.click(screen.getByRole("button", { name: "Show older chats" }));
    expect(loadOlderChats).toHaveBeenCalledTimes(1);
    act(() => useApp.setState({ archivedTotal: 2 }));
    expect(screen.queryByRole("button", { name: "Show older chats" })).toBeNull();
  });

  it("unarchives from the row and gives the focus to the switch when none is left", async () => {
    view();
    await press("Unarchive Past trip");
    expect(setChatArchived).toHaveBeenCalledWith(8, false);
    expect(document.activeElement).toBe(rowId(7));
    await press("Unarchive Old plans");
    expect(document.activeElement).toBe(theSwitch());
  });

  /** As the store does it when New chat's key, not the list, leaves the view. */
  async function leaveTheView() {
    act(() => useApp.setState({ showArchived: false, archivedChats: null }));
    await act(() => new Promise<void>((done) => requestAnimationFrame(() => done())));
  }

  it("sends a row's focus to the message box when the view is left from elsewhere", async () => {
    const asked = vi.fn();
    window.addEventListener("app:focus-input", asked);
    try {
      view();
      (rowId(8) as HTMLElement).focus();
      await leaveTheView();
      expect(asked).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:focus-input", asked);
    }
  });

  it("leaves a focus that is not in the list where it is when the view is left", async () => {
    const asked = vi.fn();
    window.addEventListener("app:focus-input", asked);
    try {
      view();
      const box = screen.getByRole("textbox", { name: "Search archived chats" });
      box.focus();
      await leaveTheView();
      expect(asked).not.toHaveBeenCalled();
      expect(document.activeElement).toBe(box);
    } finally {
      window.removeEventListener("app:focus-input", asked);
    }
  });

  it("drops a title box with its side of the list, so it does not come back half typed", async () => {
    view();
    fireEvent.click(screen.getByRole("button", { name: "Rename Past trip" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Chat title" }), { target: { value: "Half" } });
    await leaveTheView();
    act(() => useApp.setState({ showArchived: true, archivedChats: [PAST, OLD] }));
    expect(screen.queryByRole("textbox", { name: "Chat title" })).toBeNull();
    expect(rowOf("Past trip")).toBeTruthy();
  });

  it("gives the focus after a delete to the next archived row, else to the switch", async () => {
    const deleteChat = vi.fn(async (id: number) => {
      useApp.setState({ archivedChats: (useApp.getState().archivedChats ?? []).filter((c) => c.id !== id) });
    });
    view({ deleteChat });
    for (const [title, after] of [
      ["Past trip", () => rowId(7)],
      ["Old plans", () => theSwitch()!],
    ] as const) {
      fireEvent.click(screen.getByRole("button", { name: `Delete ${title}` }));
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Delete chat" }));
      });
      // The question gives the focus back a moment after it closes (Radix).
      await act(() => new Promise<void>((done) => setTimeout(done, 0)));
      expect(document.activeElement).toBe(after());
    }
  });
});
