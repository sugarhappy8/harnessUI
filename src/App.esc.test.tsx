// [0.3.0 F6 fix round 1] Esc in a chat's rename box cancelled the rename and also stopped the
// reply being written in the open chat: the key went on to the window, where Esc stops the
// reply. The app with its real chat list.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("./lib/ipc", () => ({ isTauri: () => false, appInfo: vi.fn(async () => ({ upgradeCopies: 0 })) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./components/ChatView", () => ({ ChatView: () => <div data-testid="chat-view" /> }));
vi.mock("./components/Workbench", () => ({ Workbench: () => null }));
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
const renameChat = vi.fn(async () => undefined);
const deleteChat = vi.fn(async () => undefined);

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
    renameChat,
    deleteChat,
  });
});
afterEach(() => {
  cleanup();
  useApp.setState({
    stop: original.stop,
    renameChat: original.renameChat,
    deleteChat: original.deleteChat,
    activeChatId: null,
    runningTurn: null,
  });
});

/** Esc, pressed where the cursor is. */
const esc = () => fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });

it("Esc in a chat's rename box only cancels the rename; with no box open it stops the reply as before", () => {
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Rename Install the toolchain" }));
  const box = screen.getByRole("textbox", { name: "Chat title" });
  fireEvent.change(box, { target: { value: "Set up the compiler" } });
  expect(document.activeElement).toBe(box);
  esc();
  // The box is gone and the chat has the name it had (its row also says a reply is running).
  expect(screen.queryByRole("textbox", { name: "Chat title" })).toBeNull();
  expect(screen.getByRole("button", { name: /^Install the toolchain/ })).toBeTruthy();
  expect(screen.queryByText("Set up the compiler")).toBeNull();
  expect(renameChat).not.toHaveBeenCalled();
  // The reply goes on.
  expect(stop).not.toHaveBeenCalled();
  // With no rename box open, Esc stops the open chat's reply.
  esc();
  expect(stop).toHaveBeenCalledTimes(1);
  expect(stop).toHaveBeenCalledWith(1);
});

// The question before a delete is a dialog, which takes its own Esc.
it("Esc in the question before a delete only closes the question", () => {
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Delete Install the toolchain" }));
  expect(screen.getByRole("alertdialog")).toBeTruthy();
  esc();
  expect(screen.queryByRole("alertdialog")).toBeNull();
  expect(deleteChat).not.toHaveBeenCalled();
  expect(stop).not.toHaveBeenCalled();
});
