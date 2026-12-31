import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ErrorInfo } from "../../lib/types";
import type { ArtifactDetail, ArtifactDto } from "../artifacts/types";

const apiMock = vi.hoisted(() => ({
  listArtifacts: vi.fn<(chatId: number) => Promise<ArtifactDto[]>>(),
  getArtifact: vi.fn<(chatId: number, id: number, version: number | null) => Promise<ArtifactDetail>>(),
  artifactFrame: vi.fn(),
  reportRender: vi.fn(async () => true),
  allowArtifactScripts: vi.fn(async () => undefined),
  saveArtifactContent: vi.fn(),
  restoreArtifactVersion: vi.fn(),
  renameArtifact: vi.fn(),
  deleteArtifact: vi.fn(async () => undefined),
  exportArtifact: vi.fn(),
  onArtifactChanged: vi.fn(async () => () => undefined),
  onArtifactIsolation: vi.fn(async () => () => undefined),
  artifactIsolation: vi.fn(),
  beginArtifactCheck: vi.fn(),
  finishArtifactCheck: vi.fn(),
}));
vi.mock("../artifacts/api", () => apiMock);

const previewNetworkStatusMock = vi.hoisted(() => vi.fn(async () => ({ sealed: false })));
vi.mock("../../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../../lib/ipc")>("../../lib/ipc");
  return {
    ...actual,
    previewNetworkStatus: previewNetworkStatusMock,
  };
});

const { ArtifactsTab } = await import("./ArtifactsTab");
const { useArtifacts } = await import("../artifacts/state");
const { useApp } = await import("../../store/app");
const { ARTIFACT_EDIT, RUN_SCRIPTS } = await import("../../lib/words");

/** The chats' artifacts, newest change first, as the app lists them. */
let held: Record<number, ArtifactDto[]> = {};
/** Artifacts whose own read never ends, to tell what the list alone decides. */
let hanging = new Set<number>();

function dto(chatId: number, id: number, over: Partial<ArtifactDto> = {}): ArtifactDto {
  return {
    id,
    chatId,
    title: `Notes ${id}`,
    kind: "markdown",
    versions: 3,
    latestVersion: 3,
    createdAt: 0,
    updatedAt: 0,
    ...over,
  };
}

function detail(a: ArtifactDto, version: number | null): ArtifactDetail {
  const shown = version ?? a.latestVersion;
  return {
    artifact: a,
    versions: Array.from({ length: a.latestVersion }, (_, i) => ({
      version: i + 1,
      author: "model" as const,
      note: null,
      createdAt: 0,
      bytes: 10,
    })),
    version: shown,
    content: `Text of ${a.title}, version ${shown}`,
    framed: false,
  };
}

const notFound: ErrorInfo = {
  code: "not_found",
  message: "There is no such artifact.",
  nextStep: "",
  details: "",
};

function hold(chatId: number, ...ids: number[]) {
  held[chatId] = ids.map((id) => dto(chatId, id));
}

const mounted: { current: ReturnType<typeof render> | null } = { current: null };

/** Draws the tab as the panel does: one for each chat, drawn from nothing when the chat or the tab changes. */
async function draw(chatId: number) {
  await act(async () => {
    mounted.current = render(<ArtifactsTab chatId={chatId} />);
  });
}

/** What the panel does when the tab or the chat is left: the tab is gone, and the app stays. */
function leave() {
  mounted.current?.unmount();
  mounted.current = null;
}

const heading = (title: string) => screen.findByRole("heading", { name: title });
const choose = (title: RegExp) => fireEvent.click(screen.getByRole("button", { name: title }));

describe("ArtifactsTab remembers what was open", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    held = {};
    hanging = new Set();
    useArtifacts.setState({ opened: {}, focus: null, focusSeen: {}, drafts: {}, changes: {}, pending: {} });
    apiMock.listArtifacts.mockImplementation(async (chatId) => held[chatId] ?? []);
    apiMock.getArtifact.mockImplementation(async (chatId, id, version) => {
      if (hanging.has(id)) return new Promise<ArtifactDetail>(() => undefined);
      const a = (held[chatId] ?? []).find((x) => x.id === id);
      if (!a) throw notFound;
      return detail(a, version);
    });
  });
  afterEach(() => {
    cleanup();
    mounted.current = null;
  });

  it("reopens the artifact that was open after the tab is drawn again", async () => {
    hold(7, 1, 2, 3);
    await draw(7);
    // With no choice made, the first.
    await heading("Notes 1");
    choose(/^Notes 2/);
    await heading("Notes 2");
    leave();

    await draw(7);
    await heading("Notes 2");
    expect(screen.getByText("Text of Notes 2, version 3")).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Notes 2/ }).getAttribute("aria-current")).toBe("true");
    expect(screen.getByRole("button", { name: /^Notes 1/ }).getAttribute("aria-current")).toBeNull();
  });

  it("reopens on the version that was open", async () => {
    hold(7, 1, 2);
    await draw(7);
    choose(/^Notes 2/);
    await heading("Notes 2");
    fireEvent.click(screen.getByRole("button", { name: "Older version" }));
    await screen.findByText("Version 2 of 3");
    leave();

    await draw(7);
    await screen.findByText("Version 2 of 3");
    expect(screen.getByText("Text of Notes 2, version 2")).toBeTruthy();
    expect(apiMock.getArtifact).toHaveBeenLastCalledWith(7, 2, 2);
  });

  it("keeps a separate choice for each chat", async () => {
    hold(7, 1, 2, 3);
    hold(8, 11, 12);
    await draw(7);
    choose(/^Notes 3/);
    await heading("Notes 3");
    leave();

    await draw(8);
    // Chat 7's choice is not chat 8's: the first of its own.
    await heading("Notes 11");
    choose(/^Notes 12/);
    await heading("Notes 12");
    leave();

    await draw(7);
    await heading("Notes 3");
    leave();
    await draw(8);
    await heading("Notes 12");
  });

  it("falls back to the first artifact when the remembered one is gone", async () => {
    hold(7, 1, 2);
    useArtifacts.getState().setOpened(7, { id: 99, version: 2 });
    await draw(7);
    await heading("Notes 1");
    expect(screen.getByRole("button", { name: /^Notes 1/ }).getAttribute("aria-current")).toBe("true");
    expect(useArtifacts.getState().opened[7]).toBeUndefined();
  });

  it("forgets an artifact the list no longer holds without waiting to read it", async () => {
    hold(7, 1, 2);
    hanging.add(99);
    useArtifacts.getState().setOpened(7, { id: 99, version: null });
    await draw(7);
    await heading("Notes 1");
    expect(useArtifacts.getState().opened[7]).toBeUndefined();
  });

  it("falls back after the artifact is deleted here", async () => {
    hold(7, 1, 2, 3);
    await draw(7);
    choose(/^Notes 2/);
    await heading("Notes 2");
    apiMock.deleteArtifact.mockImplementation(async () => {
      held[7] = (held[7] ?? []).filter((a) => a.id !== 2);
    });
    fireEvent.click(screen.getByRole("button", { name: "Delete artifact" }));
    const sure = await screen.findByRole("alertdialog");
    fireEvent.click(within(sure).getByRole("button", { name: "Delete artifact" }));
    await heading("Notes 1");
    expect(useArtifacts.getState().opened[7]).toBeUndefined();
    leave();

    await draw(7);
    await heading("Notes 1");
  });

  describe("a request to show an artifact", () => {
    it("is shown when it was made before the tab was drawn", async () => {
      hold(7, 1, 2, 3);
      useArtifacts.getState().requestFocus(7, 3, 2);
      await draw(7);
      await heading("Notes 3");
      await screen.findByText("Version 2 of 3");
      expect(useArtifacts.getState().opened[7]).toEqual({ id: 3, version: 2 });
    });

    it("is shown when it is made while the tab is drawn", async () => {
      hold(7, 1, 2, 3);
      await draw(7);
      await heading("Notes 1");
      act(() => useArtifacts.getState().requestFocus(7, 2, 1));
      await heading("Notes 2");
      await screen.findByText("Version 1 of 3");
    });

    it("is not an old one shown again when the tab is drawn again", async () => {
      hold(7, 1, 2, 3);
      useArtifacts.getState().requestFocus(7, 3, null);
      await draw(7);
      await heading("Notes 3");
      choose(/^Notes 2/);
      await heading("Notes 2");
      leave();

      // The request is still the store's newest, but this chat's panel has dealt with it.
      expect(useArtifacts.getState().focus).toMatchObject({ chatId: 7, id: 3 });
      await draw(7);
      await heading("Notes 2");
      expect(useArtifacts.getState().opened[7]).toEqual({ id: 2, version: null });
    });

    it("waits for its own chat's panel when another chat's panel is drawn", async () => {
      hold(7, 1, 2, 3);
      hold(8, 11, 12);
      await draw(8);
      await heading("Notes 11");
      act(() => useArtifacts.getState().requestFocus(7, 3, null));
      // Chat 8's panel leaves chat 7's request alone, and does not count it as dealt with.
      expect(screen.getByRole("heading", { name: "Notes 11" })).toBeTruthy();
      expect(useArtifacts.getState().opened[8]).toBeUndefined();
      expect(useArtifacts.getState().focusSeen[7]).toBeUndefined();
      leave();

      await draw(7);
      await heading("Notes 3");
      leave();
      // A request made after that one is a new request, and is shown.
      act(() => useArtifacts.getState().requestFocus(7, 1, null));
      await draw(7);
      await heading("Notes 1");
    });

    it("leaves a chat's unsaved edits where they are", async () => {
      hold(7, 1, 2);
      await draw(7);
      choose(/^Notes 1/);
      await heading("Notes 1");
      fireEvent.click(screen.getByRole("tab", { name: "Source" }));
      act(() => useArtifacts.getState().setDraft(1, { base: 3, text: "my own words" }));
      expect((screen.getByRole("textbox", { name: "Source of Notes 1" }) as HTMLTextAreaElement).value).toBe(
        "my own words",
      );

      const asked = useArtifacts.getState().requestFocus;
      act(() => asked(7, 2, null));
      // Still on the artifact being edited, and the request is not kept for later.
      expect(screen.getByRole("heading", { name: "Notes 1" })).toBeTruthy();
      expect((screen.getByRole("textbox", { name: "Source of Notes 1" }) as HTMLTextAreaElement).value).toBe(
        "my own words",
      );
      expect(useArtifacts.getState().opened[7]).toEqual({ id: 1, version: null });
      fireEvent.click(screen.getByRole("tab", { name: "Preview" }));
      expect(screen.getByRole("heading", { name: "Notes 1" })).toBeTruthy();
    });

    it("moves a panel that shows source with nothing unsaved to the preview of the artifact", async () => {
      hold(7, 1, 2);
      await draw(7);
      await heading("Notes 1");
      fireEvent.click(screen.getByRole("tab", { name: "Source" }));
      expect(screen.getByRole("tab", { name: "Source" }).getAttribute("aria-selected")).toBe("true");
      act(() => useArtifacts.getState().requestFocus(7, 2, null));
      await heading("Notes 2");
      expect(screen.getByRole("tab", { name: "Preview" }).getAttribute("aria-selected")).toBe("true");
    });

    it("does not lose an artifact the model just made while the list is still the old one", async () => {
      hold(7, 1, 2);
      await draw(7);
      await heading("Notes 1");
      // The app saves a third artifact, tells the window, and the window asks to show it;
      // its list is read again only after that.
      held[7] = [dto(7, 3), ...(held[7] ?? [])];
      await act(async () => {
        useArtifacts.getState().noteChange({
          chatId: 7,
          id: 3,
          version: 1,
          kind: "markdown",
          title: "Notes 3",
          wantsReport: false,
        });
        useArtifacts.getState().requestFocus(7, 3, 1);
      });
      await heading("Notes 3");
      await screen.findByRole("button", { name: /^Notes 3/ });
      expect(useArtifacts.getState().opened[7]).toEqual({ id: 3, version: 1 });
      expect(screen.getByRole("button", { name: /^Notes 3/ }).getAttribute("aria-current")).toBe("true");
    });
  });

  describe("while the model saves another artifact", () => {
    /** The model saves artifact 9, and the panel is asked to show it. */
    const saveAnother = async () => {
      held[7] = [dto(7, 9), ...(held[7] ?? [])];
      await act(async () => {
        useArtifacts.getState().noteChange({
          chatId: 7,
          id: 9,
          version: 1,
          kind: "markdown",
          title: "Notes 9",
          wantsReport: false,
        });
        useArtifacts.getState().requestFocus(7, 9, 1);
      });
    };

    it("deletes the artifact the question names", async () => {
      hold(7, 1, 2);
      await draw(7);
      await heading("Notes 1");
      fireEvent.click(screen.getByRole("button", { name: "Delete artifact" }));
      const sure = await screen.findByRole("alertdialog");
      await saveAnother();
      expect(sure.textContent).toContain('"Notes 1"');
      await act(async () => {
        fireEvent.click(within(sure).getByRole("button", { name: "Delete artifact" }));
      });
      expect(apiMock.deleteArtifact.mock.calls).toEqual([[7, 1]]);
      // The one shown meanwhile stays.
      await heading("Notes 9");
    });

    it("gives no artifact the name written for another", async () => {
      hold(7, 1, 2);
      await draw(7);
      await heading("Notes 1");
      fireEvent.click(screen.getByRole("button", { name: "Rename" }));
      fireEvent.change(screen.getByRole("textbox", { name: "Title" }), { target: { value: "My plan" } });
      await saveAnother();
      await heading("Notes 9");
      expect(screen.queryByRole("textbox", { name: "Title" })).toBeNull();
    });

    // [1.1.0 V7] The panel closes on an Escape nothing took, and the name being typed would go with it.
    it("leaves a rename on Escape in its field and on its buttons, and on none of an input method", async () => {
      hold(7, 1);
      await draw(7);
      await heading("Notes 1");
      for (const at of ["Title", "Rename", "Cancel"]) {
        fireEvent.click(screen.getByRole("button", { name: "Rename" }));
        const field = screen.getByRole("textbox", { name: "Title" });
        fireEvent.change(field, { target: { value: "My plan" } });
        fireEvent.keyDown(field, { key: "Escape", isComposing: true });
        fireEvent.keyDown(field, { key: "Escape", keyCode: 229 });
        expect((field as HTMLInputElement).value).toBe("My plan");
        const control = at === "Title" ? field : screen.getByRole("button", { name: at });
        expect(fireEvent.keyDown(control, { key: "Escape" }), at).toBe(false);
        await heading("Notes 1");
      }
      expect(apiMock.renameArtifact).not.toHaveBeenCalled();
    });

    it("stays on the artifact being written in, also one that was never chosen", async () => {
      hold(7, 1, 2);
      await draw(7);
      await heading("Notes 1");
      fireEvent.click(screen.getByRole("tab", { name: "Source" }));
      fireEvent.change(screen.getByRole("textbox", { name: "Source of Notes 1" }), { target: { value: "my own words" } });
      await saveAnother();
      await heading("Notes 1");
      expect((screen.getByRole("textbox", { name: "Source of Notes 1" }) as HTMLTextAreaElement).value).toBe("my own words");
    });
  });

  it("offers no edit of the selection while another chat's reply is written", async () => {
    hold(7, 1);
    await draw(7);
    await heading("Notes 1");
    fireEvent.click(screen.getByRole("tab", { name: "Source" }));
    const source = screen.getByRole("textbox", { name: "Source of Notes 1" }) as HTMLTextAreaElement;
    source.focus();
    source.setSelectionRange(0, 4);
    fireEvent.select(source);
    const shorter = () => screen.getByRole("button", { name: ARTIFACT_EDIT.shorter }) as HTMLButtonElement;
    expect(shorter().disabled).toBe(false);
    act(() => useApp.setState({ runningTurn: 8 }));
    try {
      expect(shorter().disabled).toBe(true);
    } finally {
      act(() => useApp.setState({ runningTurn: null }));
    }
  });

  it("says when the chat's model, loaded now, can't change artifacts", async () => {
    const before = useApp.getState();
    const loaded = (over: object) => ({ state: "ready", modelPath: "/m/a.gguf", supportsTools: false, ...over });
    useApp.setState({ detail: { chat: { id: 7, modelRef: "local:/m/a.gguf" } }, runtime: loaded({}) } as never);
    try {
      hold(7, 1);
      await draw(7);
      await heading("Notes 1");
      fireEvent.click(screen.getByRole("tab", { name: "Source" }));
      const source = screen.getByRole("textbox", { name: "Source of Notes 1" }) as HTMLTextAreaElement;
      source.focus();
      source.setSelectionRange(0, 4);
      fireEvent.select(source);
      const shorter = () => screen.getByRole("button", { name: ARTIFACT_EDIT.shorter }) as HTMLButtonElement;
      expect(shorter().disabled).toBe(true);
      expect(screen.getByText(ARTIFACT_EDIT.noTools)).toBeTruthy();
      // Another model is loaded: what it can do says nothing about this chat's.
      act(() => useApp.setState({ runtime: loaded({ modelPath: "/m/b.gguf" }) } as never));
      expect(shorter().disabled).toBe(false);
      act(() => useApp.setState({ runtime: loaded({ supportsTools: true }) } as never));
      expect(shorter().disabled).toBe(false);
    } finally {
      act(() => useApp.setState(before, true));
    }
  });

  describe("Run scripts notice (0.6.5 E5.5)", () => {
    function setupHeldHtml() {
      held[7] = [dto(7, 42, { title: "Interactive page", kind: "html", versions: 1, latestVersion: 1 })];
      apiMock.getArtifact.mockResolvedValue({
        ...detail(held[7][0]!, 1),
        framed: true,
        content: "<html><body><script>console.log(1)</script></body></html>",
      });
      apiMock.artifactFrame.mockResolvedValue({
        url: "artifact://localhost/7/42/1",
        running: "held",
      });
    }

    it("the Run scripts note says the preview cannot reach the internet when the app says so", async () => {
      previewNetworkStatusMock.mockResolvedValue({ sealed: true });
      setupHeldHtml();
      await draw(7);
      expect(await screen.findByText(RUN_SCRIPTS.sealed)).toBeTruthy();
      expect(screen.getByRole("button", { name: "Run scripts" })).toBeTruthy();
    });

    it("the note keeps the warning when the route is open", async () => {
      previewNetworkStatusMock.mockResolvedValue({ sealed: false });
      setupHeldHtml();
      await draw(7);
      expect(await screen.findByText(RUN_SCRIPTS.open)).toBeTruthy();
      expect(screen.getByRole("button", { name: "Run scripts" })).toBeTruthy();
    });
  });
});

