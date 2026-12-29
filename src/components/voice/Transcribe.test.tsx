import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TRANSCRIBE_WORDS, VOICE } from "../../lib/words";
import { useApp } from "../../store/app";
import { draftOf, editDraft, useDrafts } from "../../store/drafts";
import { useStudio } from "../../store/studio";
import { useTranscribe } from "../../store/transcribe";
import { TranscribeView } from "./Transcribe";

const mocks = vi.hoisted(() => ({
  open: vi.fn(),
  confirm: vi.fn(),
  drop: null as ((paths: string[]) => void) | null,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: mocks.open, save: vi.fn() }));
vi.mock("../../lib/confirm", () => ({ confirmBox: mocks.confirm }));
vi.mock("../../lib/ipc", async (original) => ({
  ...(await original<typeof import("../../lib/ipc")>()),
  onDroppedPaths: async (handler: (paths: string[]) => void) => {
    mocks.drop = handler;
    return () => {
      mocks.drop = null;
    };
  },
}));

const INITIAL = useTranscribe.getState();
const INITIAL_APP = useApp.getState();
let start: ReturnType<typeof vi.fn>;
let clear: ReturnType<typeof vi.fn>;

function show(patch: Partial<ReturnType<typeof useTranscribe.getState>> = {}) {
  useTranscribe.setState({ start, clear, ...patch } as never);
  return act(async () => {
    render(<TranscribeView />);
  });
}
const DONE = { filePath: "/a/talk.mp3", segments: [{ startS: 0, endS: 1, text: "Hello" }], text: "Hello", unsaved: true };
const press = (name: string) => act(async () => fireEvent.click(screen.getByRole("button", { name })));
const drop = (...paths: string[]) => act(async () => mocks.drop!(paths));

beforeEach(() => {
  start = vi.fn(() => Promise.resolve());
  clear = vi.fn();
  mocks.open.mockReset();
  mocks.confirm.mockReset().mockResolvedValue(false);
  useStudio.setState({ view: "voice" });
  useDrafts.setState({ byChat: {} });
});
afterEach(() => {
  cleanup();
  useTranscribe.setState(INITIAL, true);
  useApp.setState(INITIAL_APP, true);
  useStudio.setState({ view: "chat" });
  useDrafts.setState({ byChat: {} });
});

describe("TranscribeView", () => {
  it("offers only the kinds of recording the app reads", async () => {
    mocks.open.mockResolvedValue("/a/b.wav");
    await show();
    await press(TRANSCRIBE_WORDS.chooseFile);
    expect(mocks.open.mock.calls[0]![0].filters[0].extensions).toEqual(["mp3", "wav", "flac", "ogg", "oga"]);
    expect(start).toHaveBeenCalledWith("/a/b.wav");
  });

  it("transcribes a recording dropped on it, and says why another kind is not read", async () => {
    await show();
    await drop("/a/notes.txt", "/a/Talk.MP3");
    expect(start).toHaveBeenCalledWith("/a/Talk.MP3");
    start.mockClear();
    await drop("/a/memo.m4a");
    expect(start).not.toHaveBeenCalled();
    expect(screen.getByText(VOICE.make.notAudio)).toBeTruthy();
  });

  it("leaves drops alone behind another view and while it works", async () => {
    await show();
    useStudio.setState({ view: "chat" });
    await drop("/a/talk.mp3");
    useStudio.setState({ view: "voice" });
    act(() => useTranscribe.setState({ working: true }));
    await drop("/a/talk.mp3");
    expect(start).not.toHaveBeenCalled();
  });

  it("asks before it throws away a transcript that was not saved", async () => {
    mocks.open.mockResolvedValue("/a/b.wav");
    await show(DONE);
    await press(TRANSCRIBE_WORDS.clear);
    await press(TRANSCRIBE_WORDS.chooseFile);
    await drop("/a/c.wav");
    expect(mocks.confirm.mock.calls).toEqual(Array(3).fill([TRANSCRIBE_WORDS.confirmDiscard]));
    expect(clear).not.toHaveBeenCalled();
    expect(start).not.toHaveBeenCalled();
    mocks.confirm.mockResolvedValue(true);
    await press(TRANSCRIBE_WORDS.clear);
    expect(clear).toHaveBeenCalledTimes(1);
  });

  it("says when part of the recording could not be read", async () => {
    await show(DONE);
    expect(screen.queryByText(TRANSCRIBE_WORDS.partial)).toBeNull();
    act(() => useTranscribe.setState({ partial: true }));
    expect(screen.getByText(TRANSCRIBE_WORDS.partial)).toBeTruthy();
  });

  it("asks nothing once it is saved", async () => {
    await show({ ...DONE, unsaved: false });
    await press(TRANSCRIBE_WORDS.clear);
    expect(mocks.confirm).not.toHaveBeenCalled();
    expect(clear).toHaveBeenCalledTimes(1);
  });

  it("shows the message box the summary's prompt is in, after what was written there", async () => {
    useApp.setState({ activeChatId: 5, detail: { chat: { id: 5 } } } as never);
    editDraft(null, (d) => ({ ...d, text: "Dear team" }));
    editDraft(5, (d) => ({ ...d, text: "Half a message" }));
    await show(DONE);
    await press(TRANSCRIBE_WORDS.summariseInChat);
    expect(useStudio.getState().view).toBe("chat");
    expect(useApp.getState().activeChatId).toBeNull();
    expect(useApp.getState().detail).toBeNull();
    expect(draftOf(null).text).toBe(`Dear team\n\n${TRANSCRIBE_WORDS.summarisePrompt("Hello")}`);
    expect(draftOf(5).text).toBe("Half a message");
  });
});
