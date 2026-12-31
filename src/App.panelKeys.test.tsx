// [1.1.0 V7] The keyboard in the Workbench panel while a reply is written, with the panel's real tabs:
// their controls go away and are turned off as they do in the app (App.workbenchEsc.test.tsx has tabs
// that never change). Only the message box and what the backend answers are made up here.
import { useEffect, useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ArtifactDetail, ArtifactDto } from "./components/artifacts/types";
import type { PinList } from "./components/context/types";
import type { Task, TaskEdit } from "./components/task/types";

vi.mock("./lib/ipc", async () => ({
  ...(await vi.importActual<typeof import("./lib/ipc")>("./lib/ipc")),
  isTauri: () => false,
  appInfo: vi.fn(async () => ({ upgradeCopies: 0 })),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
/** Whether the page is under 680 px, where the panel covers the chat, or has room for the wide header
 *  beside the panel too. */
const page = vi.hoisted(() => ({ narrow: false, roomy: false }));
vi.mock("./components/ChatView", async () => {
  const { HeaderMoreMenu } = await import("./components/HeaderMoreMenu");
  const { useApp } = await import("./store/app");
  return {
    ChatView: () => {
      const box = useRef<HTMLTextAreaElement>(null);
      const { workbench, openWorkbench, closeWorkbench } = useApp();
      // The panel beside the chat takes room from the header, which is measured and then drawn in its
      // other form, with another More button.
      const [header, setHeader] = useState("wide");
      useEffect(() => setHeader(workbench.open && !page.narrow && !page.roomy ? "compact" : "wide"), [workbench.open]);
      useEffect(() => {
        const toBox = () => box.current?.focus();
        window.addEventListener("app:focus-input", toBox);
        return () => window.removeEventListener("app:focus-input", toBox);
      }, []);
      return (
        <>
          <HeaderMoreMenu
            key={header}
            chatId={1}
            items={["panel"]}
            toolsUnsupported={false}
            fullAccess={false}
            thinking={null}
            onSystemPrompt={() => undefined}
            panelOpen={workbench.open}
            onPanel={(open) => (open ? openWorkbench() : closeWorkbench())}
          />
          <textarea ref={box} aria-label="Message box" />
        </>
      );
    },
  };
});
vi.mock("./components/workbench/SourcesTab", () => ({ SourcesTab: () => <p>sources</p> }));
vi.mock("./components/context/ContextInspector", () => ({ ContextInspector: () => null }));
vi.mock("./components/studio/StudioView", () => ({ StudioView: () => <div data-testid="studio-view" /> }));
vi.mock("./components/studio/api");
vi.mock("./components/SettingsDialog", () => ({ SettingsDialog: () => null }));
vi.mock("./components/ModelsDialog", () => ({ ModelsDialog: () => null }));
vi.mock("./components/FirstRun", () => ({ FirstRun: () => null }));
vi.mock("./components/AppNotices", () => ({ AppNotices: () => null }));

const taskApi = vi.hoisted(() => ({
  getTask: vi.fn<(chatId: number) => Promise<Task | null>>(),
  editTask: vi.fn<(chatId: number, edit: TaskEdit) => Promise<Task | null>>(),
  setTaskStatus: vi.fn(),
  clearTask: vi.fn(async () => undefined),
  onTaskChanged: vi.fn(async () => () => undefined),
}));
vi.mock("./components/task/api", () => taskApi);
const pinApi = vi.hoisted(() => ({
  listPins: vi.fn<() => Promise<PinList>>(),
  addPin: vi.fn<() => Promise<PinList>>(),
  editPin: vi.fn(),
  removePin: vi.fn(),
  movePin: vi.fn<() => Promise<PinList>>(),
  setPinScope: vi.fn(),
  onPinsChanged: vi.fn(async () => () => undefined),
}));
vi.mock("./components/context/api", () => pinApi);
const artifactApi = vi.hoisted(() => ({
  listArtifacts: vi.fn<() => Promise<ArtifactDto[]>>(),
  getArtifact: vi.fn<() => Promise<ArtifactDetail>>(),
  deleteArtifact: vi.fn(async () => undefined),
  renameArtifact: vi.fn(async () => undefined),
  onArtifactChanged: vi.fn(async () => () => undefined),
  onArtifactIsolation: vi.fn(async () => () => undefined),
  artifactIsolation: vi.fn(() => new Promise(() => undefined)),
}));
vi.mock("./components/artifacts/api", () => artifactApi);

const { default: App } = await import("./App");
const { useApp } = await import("./store/app");
const { useStudio } = await import("./store/studio");
const { useTalk } = await import("./store/talk");
const { TalkPanel } = await import("./components/talk/TalkPanel");
const { resetTasks } = await import("./components/task/state");
const { focusQuietly } = await import("./components/ui/quietFocus");
const studioApi = await import("./components/studio/api");

const original = useApp.getState();
const talk = useTalk.getState();
const stop = vi.fn(async () => undefined);
const PINS: PinList = {
  pins: [
    { id: 1, text: "Answer in German.", scope: "chat" },
    { id: 2, text: "Use metric units.", scope: "chat" },
  ],
  max: 20,
  maxChars: 1000,
};
const PLAN: ArtifactDto = { id: 3, chatId: 1, title: "Launch plan", kind: "markdown", versions: 1, latestVersion: 1, createdAt: 0, updatedAt: 0 };

beforeEach(() => {
  vi.clearAllMocks();
  resetTasks();
  taskApi.getTask.mockResolvedValue(null);
  pinApi.listPins.mockResolvedValue(PINS);
  artifactApi.listArtifacts.mockResolvedValue([PLAN]);
  artifactApi.getArtifact.mockResolvedValue({
    artifact: PLAN,
    versions: [{ version: 1, author: "model", note: null, createdAt: 0, bytes: 10 }],
    version: 1,
    content: "The plan",
    framed: false,
  });
  vi.mocked(studioApi.studioLive).mockResolvedValue([]);
  vi.mocked(studioApi.onQuitRequested).mockResolvedValue(() => {});
  useStudio.setState({ view: "chat", tab: "image", live: {}, readyNotice: null });
  useApp.setState({
    chats: [{ id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null }] as never,
    // The open chat's reply is being written: Esc in the chat stops it.
    activeChatId: 1,
    runningTurn: 1,
    generation: null,
    search: "",
    runtime: null,
    approvals: [],
    error: null,
    stop,
  });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  page.narrow = false;
  page.roomy = false;
  useTalk.setState(talk, true);
  useApp.setState({ stop: original.stop, activeChatId: null, runningTurn: null, workbench: { open: false, tab: "artifacts" } });
});

const panel = () => screen.queryByRole("complementary", { name: "Workbench" });
const inPanel = () => panel()?.contains(document.activeElement) === true;
const messageBox = () => screen.getByRole("textbox", { name: "Message box" });
const button = (name: string) => screen.getByRole("button", { name });
const settle = () => act(async () => void (await new Promise((resolve) => setTimeout(resolve, 0))));

function pageIs(narrow: boolean) {
  page.narrow = narrow;
  const media = (query: string) => ({ matches: narrow && query === "(width < 42.5rem)", addEventListener: () => undefined, removeEventListener: () => undefined });
  vi.stubGlobal("matchMedia", vi.fn(media));
}

/** The app with the panel open on `tab`, as the message box asked for it. */
async function open(tab: "artifacts" | "task" | "context") {
  render(<App />);
  messageBox().focus();
  act(() => useApp.getState().openWorkbench(tab));
  await settle();
}

/** A key, pressed where the focus is; `repeat`: as the browser says it again while the key is held. */
async function press(key: string, repeat = false, ctrlKey = false) {
  await act(async () => void fireEvent.keyDown(document.activeElement ?? document.body, { key, repeat, ctrlKey }));
  await settle();
}

/** A control pressed with the keyboard: it has the focus, and Enter clicks it. */
async function activate(control: HTMLElement) {
  control.focus();
  await act(async () => void fireEvent.click(control));
  await settle();
}

describe("Esc held down", () => {
  it("closes the panel once and never stops the reply; a press of its own in the chat does", async () => {
    await open("task");
    screen.getByRole("tab", { name: "Task" }).focus();
    await press("Escape");
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(messageBox());
    for (let i = 0; i < 5; i++) await press("Escape", true);
    expect(stop).not.toHaveBeenCalled();
    await press("Escape");
    expect(stop).toHaveBeenCalledTimes(1);
  });

  it("leaves the edit it was pressed in, and not also the panel", async () => {
    await open("task");
    await activate(button("Write a goal"));
    await press("Escape");
    for (let i = 0; i < 5; i++) await press("Escape", true);
    expect(screen.queryByRole("textbox", { name: "Goal" })).toBeNull();
    expect(panel()).not.toBeNull();
    expect(stop).not.toHaveBeenCalled();
  });

  it("closes the panel and leaves Talk on", async () => {
    const end = vi.fn();
    vi.stubGlobal("requestAnimationFrame", () => 0);
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    act(() => useTalk.setState({ phase: "listening", line: "Listening", end }));
    render(<TalkPanel />);
    await open("task");
    screen.getByRole("tab", { name: "Task" }).focus();
    await press("Escape");
    for (let i = 0; i < 5; i++) await press("Escape", true);
    expect(panel()).toBeNull();
    expect(end).not.toHaveBeenCalled();
    await press("Escape");
    expect(end).toHaveBeenCalledTimes(1);
    expect(stop).not.toHaveBeenCalled();
  });
});

// A control that has the focus goes away (an edit is left, a dialog closes) or is turned off (while its
// change is saved). The focus fell to the page, where Esc stopped the reply and the panel stayed open.
describe("the focus stays in the panel when the control that had it is gone or turned off", () => {
  /** Esc now closes the panel, and the reply goes on. */
  async function escCloses() {
    expect(inPanel()).toBe(true);
    await press("Escape");
    expect(panel()).toBeNull();
    expect(stop).not.toHaveBeenCalled();
  }

  it("after Esc in the Goal field", async () => {
    await open("task");
    await activate(button("Write a goal"));
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Goal" }));
    await press("Escape");
    expect(screen.queryByRole("textbox", { name: "Goal" })).toBeNull();
    await escCloses();
  });

  it("after the editor's Cancel button", async () => {
    await open("task");
    await activate(button("Write a goal"));
    await activate(button("Cancel"));
    await escCloses();
  });

  it("while an edit is saved, and Esc there leaves the edit first when it could not be", async () => {
    let refuse: (why: unknown) => void = () => undefined;
    taskApi.editTask.mockReturnValue(new Promise((_, reject) => (refuse = reject)));
    await open("task");
    await activate(button("Write a goal"));
    fireEvent.change(screen.getByRole("textbox", { name: "Goal" }), { target: { value: "Ship it" } });
    await activate(button("Apply"));
    expect((button("Apply") as HTMLButtonElement).disabled).toBe(true);
    expect(inPanel()).toBe(true);
    await act(async () => refuse({ code: "io", message: "The disk is full.", nextStep: "", details: "" }));
    await settle();
    await press("Escape");
    expect(screen.queryByRole("textbox", { name: "Goal" })).toBeNull();
    expect(stop).not.toHaveBeenCalled();
    await escCloses();
  });

  it("after Esc in an artifact's rename", async () => {
    await open("artifacts");
    await activate(button("Rename"));
    await press("Escape");
    expect(screen.queryByRole("textbox", { name: "Title" })).toBeNull();
    await escCloses();
  });

  it("after Esc in a pin's edit, near the pin: Tab goes on from there", async () => {
    await open("context");
    const pin = () => screen.getByRole("listitem", { name: "Pinned instruction 2" });
    await activate(within(pin()).getByRole("button", { name: "Edit pin" }));
    await press("Escape");
    expect(document.activeElement).toBe(pin());
    await escCloses();
  });

  it("while a pin is moved, and after a new one is pinned", async () => {
    pinApi.movePin.mockResolvedValue({ ...PINS, pins: [...PINS.pins].reverse() });
    pinApi.addPin.mockResolvedValue(PINS);
    await open("context");
    await activate(within(screen.getByRole("listitem", { name: "Pinned instruction 2" })).getByRole("button", { name: "Move up" }));
    expect(inPanel()).toBe(true);
    fireEvent.change(screen.getByRole("textbox", { name: "New pinned instruction" }), { target: { value: "Be brief." } });
    await activate(button("Pin it"));
    expect((button("Pin it") as HTMLButtonElement).disabled).toBe(true);
    await escCloses();
  });

  it("after Esc in the question before a delete, on the button that asked", async () => {
    await open("artifacts");
    await activate(button("Delete artifact"));
    expect(screen.getByRole("alertdialog").contains(document.activeElement)).toBe(true);
    await press("Escape");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(document.activeElement).toBe(button("Delete artifact"));
    // Its hint would lie over the panel, and the Enter that answered presses it only once let go.
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(fireEvent.keyDown(button("Delete artifact"), { key: "Enter", repeat: true })).toBe(false);
    await escCloses();
  });

  it("also while the chat asks to allow a tool", async () => {
    await open("task");
    // The approval card, which is an alertdialog in the chat's own flow and not over the page.
    const card = document.body.appendChild(document.createElement("div"));
    card.setAttribute("role", "alertdialog");
    await activate(button("Write a goal"));
    await press("Escape");
    card.remove();
    await escCloses();
  });

  it("does not scroll the panel", async () => {
    await open("task");
    await activate(button("Write a goal"));
    const focus = vi.spyOn(HTMLElement.prototype, "focus");
    await press("Escape");
    expect(focus.mock.calls).toEqual([[{ preventScroll: true }]]);
    focus.mockRestore();
  });
});

// The menu's own hold on the focus pulled it back from the panel, and then gave it to a More button
// that is inert under the panel, or gone: Esc stopped the reply.
describe("Panel beside the chat, in the real More menu", () => {
  it.each([
    ["over the chat", true],
    ["beside it", false],
  ])("opens the panel %s with the focus in it, and Esc closes it", async (_, narrow) => {
    pageIs(narrow);
    render(<App />);
    button("More for this chat").focus();
    await press("Enter");
    screen.getByRole("menuitemcheckbox", { name: "Panel beside the chat" }).focus();
    await press("Enter");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("tab", { name: "Artifacts" }));
    // The Enter still held closes nothing.
    expect(fireEvent.keyDown(document.activeElement!, { key: "Enter", repeat: true })).toBe(false);
    await press("Escape");
    expect(panel()).toBeNull();
    expect(stop).not.toHaveBeenCalled();
    // Back to the button that opened it, else to the message box.
    expect(document.activeElement).toBe(narrow ? button("More for this chat") : messageBox());
    // Without the button's hint, which would take the next Esc.
    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});

// The model wrote an artifact, or a citation asked for its tab, with the focus still on the More button
// from an earlier look at its menu: the panel took it, and the first Esc no longer stopped the reply.
describe("the panel opened by itself while the More button has the focus", () => {
  async function opensByItself() {
    render(<App />);
    // Without its hint, which takes an Esc of its own.
    focusQuietly(button("More for this chat"));
    act(() => useApp.getState().openWorkbench("artifacts"));
    await settle();
    expect(panel()).not.toBeNull();
  }

  it("leaves it there, and the first Esc stops the reply", async () => {
    page.roomy = true;
    await opensByItself();
    expect(document.activeElement).toBe(button("More for this chat"));
    await press("Escape");
    expect(stop).toHaveBeenCalledTimes(1);
    expect(panel()).not.toBeNull();
  });

  it("gives it to the message box when the header is drawn in its other form, without that button", async () => {
    await opensByItself();
    expect(document.activeElement).toBe(messageBox());
    await press("Escape");
    expect(stop).toHaveBeenCalledTimes(1);
    expect(panel()).not.toBeNull();
  });

  it("also after the menu's own row opened it once", async () => {
    page.roomy = true;
    render(<App />);
    button("More for this chat").focus();
    await press("Enter");
    screen.getByRole("menuitemcheckbox", { name: "Panel beside the chat" }).focus();
    await press("Enter");
    expect(inPanel()).toBe(true);
    await press("Escape");
    expect(document.activeElement).toBe(button("More for this chat"));
    act(() => useApp.getState().openWorkbench("task"));
    await settle();
    expect(document.activeElement).toBe(button("More for this chat"));
  });
});

// Settings, the palette and the shortcut sheet open by their keys from anywhere. No button opened them,
// so the focus fell to the page as they closed, and the Esc meant for the panel stopped the reply.
describe("a dialog of the app's own, opened by its key with the focus in the panel", () => {
  const taskTab = () => screen.getByRole("tab", { name: "Task" });

  it.each([
    ["the shortcut sheet", "/"],
    ["the command palette", "p"],
  ])("gives it back as it closes: %s", async (_, key) => {
    await open("task");
    taskTab().focus();
    await press(key, false, true);
    expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(true);
    await press("Escape");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(taskTab());
    expect(panel()).not.toBeNull();
    await press("Escape");
    expect(panel()).toBeNull();
    expect(stop).not.toHaveBeenCalled();
  });

  /** Something over the page, as Radix draws it, with the focus in it. */
  function over(role: string) {
    const el = document.body.appendChild(document.createElement("div"));
    el.setAttribute("role", role);
    el.dataset.state = "open";
    el.tabIndex = -1;
    el.focus();
    return el;
  }

  it("also when the panel changes while the dialog fades out", async () => {
    await open("task");
    taskTab().focus();
    const dialog = over("dialog");
    await settle();
    dialog.dataset.state = "closed";
    screen.getByRole("tabpanel").appendChild(document.createElement("p"));
    await settle();
    dialog.remove();
    await settle();
    expect(document.activeElement).toBe(taskTab());
  });

  it("not when the focus was let go of before, with a click on the chat's words", async () => {
    await open("task");
    taskTab().focus();
    taskTab().blur();
    await settle();
    await press("/", false, true);
    await press("Escape");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(document.body);
  });

  it("not from what the dialog gave it to", async () => {
    await open("task");
    taskTab().focus();
    const dialog = over("dialog");
    await settle();
    messageBox().focus();
    dialog.remove();
    await settle();
    expect(document.activeElement).toBe(messageBox());
  });

  // A click elsewhere closes these, and it is that click which let go of the focus.
  it.each([
    ["menu", undefined],
    ["popover", "bottom"],
  ])("not after a %s of the chat, which is no dialog over the page", async (_, side) => {
    await open("task");
    taskTab().focus();
    const el = over(side === undefined ? "menu" : "dialog");
    // Radix says on which side of its button a popover is.
    if (side !== undefined) el.dataset.side = side;
    await settle();
    el.remove();
    await settle();
    expect(document.activeElement).toBe(document.body);
  });
});

describe("the panel takes no focus that was not its own", () => {
  /** The Goal field goes away by itself: the person's own change was saved. */
  async function goalWithSaving() {
    let saved: (t: Task | null) => void = () => undefined;
    taskApi.editTask.mockReturnValue(new Promise((resolve) => (saved = resolve)));
    await open("task");
    await activate(button("Write a goal"));
    const field = screen.getByRole("textbox", { name: "Goal" });
    fireEvent.change(field, { target: { value: "Ship it" } });
    await act(async () => void fireEvent.click(button("Apply")));
    field.focus();
    return async () => {
      await act(async () => saved(null));
      await settle();
      expect(screen.queryByRole("textbox", { name: "Goal" })).toBeNull();
    };
  }

  it("not when the message box has it", async () => {
    const save = await goalWithSaving();
    messageBox().focus();
    await settle();
    await save();
    expect(document.activeElement).toBe(messageBox());
  });

  it("not after a click elsewhere on the page, where Esc stops the reply as before", async () => {
    const save = await goalWithSaving();
    // A click on words: the field loses the focus and nothing takes it.
    (document.activeElement as HTMLElement).blur();
    await settle();
    await save();
    expect(document.activeElement).toBe(document.body);
    await press("Escape");
    expect(stop).toHaveBeenCalledTimes(1);
    expect(panel()).not.toBeNull();
  });

  it("not when a dialog has it", async () => {
    const save = await goalWithSaving();
    const dialog = document.body.appendChild(document.createElement("div"));
    dialog.setAttribute("role", "dialog");
    dialog.dataset.state = "open";
    dialog.tabIndex = -1;
    dialog.focus();
    await settle();
    await save();
    expect(document.activeElement).toBe(dialog);
    dialog.remove();
  });

  it("not when the chat had it and a control of the panel goes", async () => {
    await open("task");
    await activate(button("Write a goal"));
    messageBox().focus();
    await settle();
    messageBox().blur();
    await act(async () => void fireEvent.click(button("Cancel")));
    await settle();
    expect(document.activeElement).toBe(document.body);
  });
});

// Closing the panel throws the new pin's words away, so no Esc in the panel closes it over them.
describe("a half-typed new pin", () => {
  const box = () => screen.getByRole("textbox", { name: "New pinned instruction" }) as HTMLTextAreaElement;

  it("is kept by Esc in its box, on what is beside it and after a click on the panel's words", async () => {
    await open("context");
    fireEvent.change(box(), { target: { value: "Answer in Fren" } });
    const at: Record<string, HTMLElement> = {
      "its box": box(),
      "its scope": within(screen.getByRole("group", { name: "Pin for" })).getByRole("button", { name: "Every chat" }),
      "its button": button("Pin it"),
      "a tab": screen.getByRole("tab", { name: "Context" }),
      // The panel itself has the focus after a click on its words.
      "the panel": panel()!,
    };
    for (const [name, el] of Object.entries(at)) {
      el.focus();
      expect(document.activeElement, name).toBe(el);
      await press("Escape");
      expect(panel(), name).not.toBeNull();
      expect(box().value, name).toBe("Answer in Fren");
    }
    expect(stop).not.toHaveBeenCalled();
  });

  it("holds the panel open only while there are words in it", async () => {
    await open("context");
    fireEvent.change(box(), { target: { value: "Answer" } });
    fireEvent.change(box(), { target: { value: "" } });
    box().focus();
    await press("Escape");
    expect(panel()).toBeNull();
    expect(stop).not.toHaveBeenCalled();
  });
});
