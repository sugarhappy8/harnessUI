// [1.1.0 V7] The keyboard in the Workbench panel while a reply is written, with the panel's real tabs:
// their controls go away and are turned off as they do in the app (App.workbenchEsc.test.tsx has tabs
// that never change). Only the message box and what the backend answers are made up here.
import { useEffect, useRef } from "react";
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
vi.mock("./components/ChatView", () => ({
  ChatView: () => {
    const box = useRef<HTMLTextAreaElement>(null);
    useEffect(() => {
      const toBox = () => box.current?.focus();
      window.addEventListener("app:focus-input", toBox);
      return () => window.removeEventListener("app:focus-input", toBox);
    }, []);
    return <textarea ref={box} aria-label="Message box" />;
  },
}));
vi.mock("./components/workbench/SourcesTab", () => ({ SourcesTab: () => <p>sources</p> }));
vi.mock("./components/context/ContextInspector", () => ({ ContextInspector: () => null }));
vi.mock("./components/studio/StudioView", () => ({ StudioView: () => <div data-testid="studio-view" /> }));
vi.mock("./components/studio/api");
vi.mock("./components/SettingsDialog", () => ({ SettingsDialog: () => null }));
vi.mock("./components/ModelsDialog", () => ({ ModelsDialog: () => null }));
vi.mock("./components/FirstRun", () => ({ FirstRun: () => null }));
vi.mock("./components/ShortcutsDialog", () => ({ ShortcutsDialog: () => null }));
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
  useTalk.setState(talk, true);
  useApp.setState({ stop: original.stop, activeChatId: null, runningTurn: null, workbench: { open: false, tab: "artifacts" } });
});

const panel = () => screen.queryByRole("complementary", { name: "Workbench" });
const inPanel = () => panel()?.contains(document.activeElement) === true;
const messageBox = () => screen.getByRole("textbox", { name: "Message box" });
const button = (name: string) => screen.getByRole("button", { name });
const settle = () => act(async () => void (await new Promise((resolve) => setTimeout(resolve, 0))));

/** The app with the panel open on `tab`, as the message box asked for it. */
async function open(tab: "artifacts" | "task" | "context") {
  render(<App />);
  messageBox().focus();
  act(() => useApp.getState().openWorkbench(tab));
  await settle();
}

/** A key, pressed where the focus is; `repeat`: as the browser says it again while the key is held. */
async function press(key: string, repeat = false) {
  await act(async () => void fireEvent.keyDown(document.activeElement ?? document.body, { key, repeat }));
  await settle();
}

/** A control pressed with the keyboard: it has the focus, and Enter clicks it. */
async function use(control: HTMLElement) {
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
    await use(button("Write a goal"));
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
