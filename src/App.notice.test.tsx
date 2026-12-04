// [0.3.0 F6 fix round 1] The app's error notice was drawn only by the chat view, and the chat
// is hidden while another section (Studio) is shown in its place: a chat's rename that failed
// from the chat list said nothing there. The app as it is, with the real chat list and the real
// chat view; what the tests count is what a person sees.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";

vi.mock("./lib/ipc", () => ({ isTauri: () => false }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
// The chat view's parts that talk to the backend, as in ChatView.test.tsx: its notice is its own.
vi.mock("./components/ModelPicker", () => ({ ModelPicker: () => null }));
vi.mock("./components/RuntimeIndicator", () => ({ RuntimeIndicator: () => null }));
vi.mock("./components/ToolsPanel", () => ({ ToolsPanel: () => null }));
vi.mock("./components/AllowAllButton", () => ({ ApprovalModeMenu: () => null }));
vi.mock("./components/Composer", () => ({ Composer: () => null }));
vi.mock("./components/SystemPromptDialog", () => ({ SystemPromptDialog: () => null }));
vi.mock("./components/MessageItem", () => ({ MessageItem: () => null }));
vi.mock("./components/Workbench", () => ({ Workbench: () => null }));
vi.mock("./components/studio/StudioView", () => ({ StudioView: () => <div data-testid="studio-view" /> }));
vi.mock("./components/studio/api");
// Voice draws its own notice for its own failures; here only the app's notice is counted.
vi.mock("./components/voice/VoiceView", () => ({ VoiceView: () => <div data-testid="voice-view" /> }));
vi.mock("./components/SettingsDialog", () => ({ SettingsDialog: () => null }));
vi.mock("./components/ModelsDialog", () => ({ ModelsDialog: () => null }));
vi.mock("./components/FirstRun", () => ({ FirstRun: () => null }));
vi.mock("./components/ShortcutsDialog", () => ({ ShortcutsDialog: () => null }));
vi.mock("./components/AppNotices", () => ({ AppNotices: () => null }));

// jsdom does not scroll.
Element.prototype.scrollTo = () => undefined;

const { default: App } = await import("./App");
const { useApp } = await import("./store/app");
const { useStudio } = await import("./store/studio");
const studioApi = await import("./components/studio/api");

const original = useApp.getState();
const failure = {
  code: "storage",
  message: "The chat could not be renamed.",
  nextStep: "Try again.",
  details: "disk I/O error",
};

beforeEach(() => {
  vi.mocked(studioApi.studioLive).mockResolvedValue([]);
  vi.mocked(studioApi.onQuitRequested).mockResolvedValue(() => {});
  useStudio.setState({ view: "chat", tab: "image", live: {}, readyNotice: null });
  useApp.setState({
    chats: [{ id: 1, title: "Install the toolchain", updatedAt: 0, snippet: null }] as never,
    activeChatId: null,
    detail: null,
    search: "",
    runtime: null,
    modelOptions: [],
    approvals: [],
    generation: null,
    runningTurn: null,
    error: null,
    renameChat: vi.fn(async () => {
      throw failure;
    }),
  });
});
afterEach(() => {
  cleanup();
  useStudio.setState({ view: "chat" });
  useApp.setState({ renameChat: original.renameChat, error: null });
});

/** Renames the chat from the chat list, which fails. */
async function renameFails() {
  fireEvent.click(screen.getByRole("button", { name: "Rename Install the toolchain" }));
  const title = screen.getByRole("textbox", { name: "Chat title" });
  fireEvent.change(title, { target: { value: "Set up the compiler" } });
  await act(async () => {
    fireEvent.submit(title.closest("form") as HTMLFormElement);
  });
  expect(useApp.getState().renameChat).toHaveBeenCalledWith(1, "Set up the compiler");
}

/** The error notices a person can see (one in a hidden pane is not seen). */
const seen = () => screen.queryAllByRole("alert");

it("a rename that fails while Studio is shown says so above Studio, until it is dismissed", async () => {
  useStudio.setState({ view: "studio" });
  render(<App />);
  expect(screen.getByTestId("studio-view").closest("[hidden]")).toBeNull();
  expect(seen()).toHaveLength(0);
  await renameFails();
  expect(seen()).toHaveLength(1);
  const notice = seen()[0]!;
  expect(notice.textContent).toContain("The chat could not be renamed.");
  expect(notice.textContent).toContain("Try again.");
  // Above the section shown: before Studio in the page, and not inside it.
  const studio = screen.getByTestId("studio-view");
  expect(notice.compareDocumentPosition(studio) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  fireEvent.click(within(notice).getByRole("button", { name: "Dismiss" }));
  expect(seen()).toHaveLength(0);
  expect(useApp.getState().error).toBeNull();
  // Nothing is left over in the chat either.
  act(() => useStudio.getState().showChat());
  expect(seen()).toHaveLength(0);
});

it("with the chat shown there is one notice, the chat's own, and one again wherever the person goes", async () => {
  render(<App />);
  await renameFails();
  expect(seen()).toHaveLength(1);
  // Not a second one out of sight either.
  expect(document.querySelectorAll('[role="alert"]')).toHaveLength(1);
  // In Studio it is still there to see, once; back in the chat too.
  act(() => useStudio.getState().showStudio());
  expect(seen()).toHaveLength(1);
  expect(seen()[0]!.textContent).toContain("The chat could not be renamed.");
  act(() => useStudio.getState().showChat());
  expect(seen()).toHaveLength(1);
  expect(document.querySelectorAll('[role="alert"]')).toHaveLength(1);
  fireEvent.click(within(seen()[0]!).getByRole("button", { name: "Dismiss" }));
  expect(seen()).toHaveLength(0);
});

// A section added later (Voice) is covered by the same rule: the chat is not the one shown.
it("any section shown in place of the chat has the notice above it", () => {
  render(<App />);
  // The chat view's first screen, while the chat is the section shown.
  expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(/work on\?$/);
  act(() => useStudio.setState({ view: "voice" }));
  expect(screen.queryByRole("heading", { level: 1 })).toBeNull();
  act(() => useApp.getState().showError(failure));
  expect(seen()).toHaveLength(1);
  expect(seen()[0]!.textContent).toContain("The chat could not be renamed.");
  fireEvent.click(within(seen()[0]!).getByRole("button", { name: "Dismiss" }));
  expect(seen()).toHaveLength(0);
});
