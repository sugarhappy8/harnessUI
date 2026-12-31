// [1.1.0 V7] Esc with the Workbench panel open and a reply running: with the focus in the panel it
// closes the panel, and the reply goes on; with the focus in the chat it stops the reply, as before.
// The app with its real panel (Workbench.esc.test.tsx has the panel's own cases).
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("./lib/ipc", () => ({ isTauri: () => false, appInfo: vi.fn(async () => ({ upgradeCopies: 0 })) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./components/ChatView", () => ({ ChatView: () => <textarea aria-label="Message box" /> }));
vi.mock("./components/workbench/ArtifactsTab", () => ({
  ArtifactsTab: () => <button type="button">Panel control</button>,
}));
vi.mock("./components/workbench/TaskTab", () => ({ TaskTab: () => <p>task</p> }));
vi.mock("./components/workbench/SourcesTab", () => ({ SourcesTab: () => <p>sources</p> }));
vi.mock("./components/workbench/ContextTab", () => ({ ContextTab: () => <p>context</p> }));
vi.mock("./components/studio/StudioView", () => ({ StudioView: () => <div data-testid="studio-view" /> }));
vi.mock("./components/studio/api");
vi.mock("./components/SettingsDialog", () => ({ SettingsDialog: () => null }));
vi.mock("./components/ModelsDialog", () => ({ ModelsDialog: () => null }));
vi.mock("./components/FirstRun", () => ({ FirstRun: () => null }));
vi.mock("./components/ShortcutsDialog", () => ({ ShortcutsDialog: () => null }));
vi.mock("./components/AppNotices", () => ({ AppNotices: () => null }));

const { default: App } = await import("./App");
const { useApp } = await import("./store/app");
const { useStudio } = await import("./store/studio");
const studioApi = await import("./components/studio/api");

const original = useApp.getState();
const stop = vi.fn(async () => undefined);

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(studioApi.studioLive).mockResolvedValue([]);
  vi.mocked(studioApi.onQuitRequested).mockResolvedValue(() => {});
  useStudio.setState({ view: "chat", tab: "image", live: {}, readyNotice: null });
  useApp.setState({
    chats: [{ id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null }] as never,
    // The open chat's reply is being written: Esc stops it.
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
  useApp.setState({
    stop: original.stop,
    activeChatId: null,
    runningTurn: null,
    workbench: { open: false, tab: "artifacts" },
  });
});

/** Esc, pressed where the focus is. */
const esc = () => fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });

it("Esc with the focus in the panel closes the panel, and the reply goes on", () => {
  render(<App />);
  act(() => useApp.getState().openWorkbench("artifacts"));
  screen.getByRole("button", { name: "Panel control" }).focus();
  esc();
  expect(useApp.getState().workbench.open).toBe(false);
  expect(stop).not.toHaveBeenCalled();
});

it("Esc with the focus on the panel itself, as after a click on its text, closes it and the reply goes on", () => {
  render(<App />);
  act(() => useApp.getState().openWorkbench("artifacts"));
  const aside = screen.getByRole("complementary", { name: "Workbench" });
  aside.focus();
  expect(document.activeElement).toBe(aside);
  esc();
  expect(useApp.getState().workbench.open).toBe(false);
  expect(stop).not.toHaveBeenCalled();
});

// An Esc that ends an input method's word is the IME's: neither the panel nor the window stops the reply.
it("an Esc that ends an input method's word stops nothing, in the panel or in the chat", () => {
  render(<App />);
  act(() => useApp.getState().openWorkbench("artifacts"));
  const control = screen.getByRole("button", { name: "Panel control" });
  control.focus();
  fireEvent.keyDown(control, { key: "Escape", isComposing: true });
  fireEvent.keyDown(control, { key: "Escape", keyCode: 229 });
  const box = screen.getByRole("textbox", { name: "Message box" });
  fireEvent.keyDown(box, { key: "Escape", isComposing: true });
  fireEvent.keyDown(box, { key: "Escape", keyCode: 229 });
  expect(stop).not.toHaveBeenCalled();
  expect(useApp.getState().workbench.open).toBe(true);
});

it("Esc with the focus in the chat still stops the reply, and the panel stays open", () => {
  render(<App />);
  act(() => useApp.getState().openWorkbench("artifacts"));
  screen.getByRole("textbox", { name: "Message box" }).focus();
  esc();
  expect(stop).toHaveBeenCalledTimes(1);
  expect(stop).toHaveBeenCalledWith(1);
  expect(useApp.getState().workbench.open).toBe(true);
});
