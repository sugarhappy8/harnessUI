// Speaking instead of typing (0.4.0): the microphone button, its line, the hold-to-talk keys,
// and where the words go in the box.
import { useCallback, useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { Recorder } from "../lib/dictate/recorder";
import type { DictateStatus } from "../lib/dictate/types";
import { DICTATE } from "../lib/words";
import { useApp } from "../store/app";
import { draftOf, editDraft, useDraft, useDrafts } from "../store/drafts";
import { useVoice } from "../store/voice";
import { setDictateApi, setRecorderFactory, useDictate, type DictateApi } from "../store/dictate";
import { APACHE } from "./voice/testing/fixtures";
import { clock, DictateLine, insertSpoken, isDictateChord, MicButton, useDictateKeys } from "./MicButton";

// [0.5.0 B20.3] The one Mac check (src/lib/shortcut.ts), switched by a test.
const platform = vi.hoisted(() => ({ mac: false }));
vi.mock("../lib/shortcut", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/shortcut")>();
  return {
    ...real,
    get isMac() {
      return platform.mac;
    },
  };
});

const OFFER = {
  catalogId: "qwen3-asr-0.6b-q8",
  name: "Qwen3-ASR 0.6B",
  why: "Turns your speech into text",
  languagesNote: "30 languages",
  sizeBytes: 1_019_142_080,
  repo: "ggml-org/Qwen3-ASR-0.6B-GGUF",
  licence: APACHE,
};
const READY: DictateStatus = { offer: OFFER, installed: { catalogId: OFFER.catalogId, name: OFFER.name }, downloadGroup: null };

describe("insertSpoken and clock", () => {
  it("puts the words at the caret, with a space either side only where one is missing", () => {
    expect(insertSpoken("", 0, 0, " hello ")).toEqual({ value: "hello", caret: 5 });
    expect(insertSpoken("Say this", 8, 8, "and that")).toEqual({ value: "Say this and that", caret: 17 });
    expect(insertSpoken("Say ", 4, 4, "that")).toEqual({ value: "Say that", caret: 8 });
    expect(insertSpoken("onetwo", 3, 3, "and")).toEqual({ value: "one and two", caret: 7 });
    expect(insertSpoken("one OLD two", 4, 7, "new")).toEqual({ value: "one new two", caret: 7 });
    expect(insertSpoken("keep", 4, 4, "   ")).toEqual({ value: "keep", caret: 4 });
  });

  it("reads minutes and seconds", () => {
    expect(clock(0)).toBe("0:00");
    expect(clock(7.9)).toBe("0:07");
    expect(clock(65)).toBe("1:05");
  });

  it("knows the chord", () => {
    const k = (p: Partial<KeyboardEvent>) => ({ ctrlKey: false, metaKey: false, shiftKey: false, code: "", key: "", ...p });
    expect(isDictateChord(k({ ctrlKey: true, shiftKey: true, code: "Space" }))).toBe(true);
    expect(isDictateChord(k({ metaKey: true, shiftKey: true, key: " " }))).toBe(true);
    expect(isDictateChord(k({ ctrlKey: true, code: "Space" }))).toBe(false);
    expect(isDictateChord(k({ shiftKey: true, code: "Space" }))).toBe(false);
  });
});

/** A box with the button, its line and the keys, as a composer has them. */
function Box(props: { onSend?: () => void }) {
  const [text, setText] = useState("Hello");
  const ref = useRef<HTMLTextAreaElement>(null);
  useDictateKeys("chat", ref, setText);
  return (
    <div>
      <textarea aria-label="Message" ref={ref} value={text} onChange={(e) => setText(e.target.value)} />
      <MicButton where="chat" box={ref} setText={setText} />
      <button type="button" onClick={props.onSend}>
        Send
      </button>
      <p aria-live="polite">
        <DictateLine where="chat" />
      </p>
    </div>
  );
}

let api: { status: ReturnType<typeof vi.fn>; download: ReturnType<typeof vi.fn>; transcribe: ReturnType<typeof vi.fn>; cancel: ReturnType<typeof vi.fn> };
let recorders: { stop: ReturnType<typeof vi.fn>; cancel: ReturnType<typeof vi.fn> }[];

beforeEach(() => {
  platform.mac = false;
  api = {
    status: vi.fn(() => Promise.resolve(READY)),
    transcribe: vi.fn(() => Promise.resolve({ text: "and goodbye" })),
    cancel: vi.fn(() => Promise.resolve()),
    download: vi.fn(() => Promise.resolve("g1")),
  };
  setDictateApi(api as unknown as DictateApi);
  recorders = [];
  setRecorderFactory(() => {
    const rec = {
      stop: vi.fn(() => Promise.resolve(new Int16Array(16_000).fill(500))),
      cancel: vi.fn(),
      seconds: () => 0,
    };
    recorders.push(rec);
    return Promise.resolve(rec as Recorder);
  });
  useDictate.setState({ status: null, phase: "idle", where: null, seconds: 0, notice: null });
});

afterEach(() => {
  cleanup();
  setDictateApi(null);
  setRecorderFactory(null);
});

describe("MicButton", () => {
  it("names the keys to hold, records on a click and puts the words at the caret on the next", async () => {
    const onSend = vi.fn();
    render(<Box onSend={onSend} />);
    const box = screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
    const mic = screen.getByRole("button", { name: DICTATE.button.name });
    expect(mic.getAttribute("data-tip")).toContain("Shift Space");
    await waitFor(() => expect(mic.getAttribute("data-dictate-ready")).toBe("true"));
    box.focus();
    box.setSelectionRange(5, 5);
    await act(async () => fireEvent.click(mic));
    expect(screen.getByRole("button", { name: DICTATE.button.nameStop }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText(DICTATE.listening("0:00"))).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.button.nameStop })));
    await waitFor(() => expect(box.value).toBe("Hello and goodbye"));
    expect(recorders[0]!.stop).toHaveBeenCalled();
    expect(screen.getByText(DICTATE.checkIt)).toBeTruthy();
    expect(onSend).not.toHaveBeenCalled();
    await waitFor(() => expect(document.activeElement).toBe(box));
  });

  // [0.5.0 B20.3] The button asks the app's one Mac check, not a copy of its own.
  it("names the keys with ⌘ on a Mac and Ctrl elsewhere", () => {
    render(<Box />);
    expect(screen.getByRole("button", { name: DICTATE.button.name }).getAttribute("data-tip")).toBe(
      `${DICTATE.button.speak} (Hold Ctrl Shift Space to speak)`,
    );
    cleanup();
    platform.mac = true;
    render(<Box />);
    expect(screen.getByRole("button", { name: DICTATE.button.name }).getAttribute("data-tip")).toBe(
      `${DICTATE.button.speak} (Hold ⌘ Shift Space to speak)`,
    );
  });

  it("B4.1: keeps the word Dictate, and a name that begins with it, in every phase", () => {
    const check = (
      phase: "idle" | "recording" | "working",
      expectedName: string,
      expectedTitle: string,
    ) => {
      useDictate.setState({ phase, where: phase === "idle" ? null : "chat" });
      const r = render(<Box />);
      const btn = screen.getByRole("button", { name: expectedName });
      expect(btn.getAttribute("data-tip")).toBe(expectedTitle);
      const tokens = btn.className.split(/\s+/);
      expect(tokens).toContain("w-8");
      expect(tokens).toContain("@min-[44rem]/box:w-auto");
      expect(tokens.includes("text-danger")).toBe(phase === "recording");

      const [iconSlot, wordSlot] = [...btn.children];
      expect(iconSlot?.tagName).toBe("SPAN");
      const iconTokens = iconSlot!.className.split(/\s+/);
      expect(iconTokens).toContain("contents");
      expect(iconTokens).toContain("@min-[44rem]/box:grid");
      expect(iconTokens).toContain("@min-[44rem]/box:size-4");
      expect(iconTokens).toContain("@min-[44rem]/box:shrink-0");
      expect(iconTokens).toContain("@min-[44rem]/box:place-items-center");

      expect(wordSlot?.tagName).toBe("SPAN");
      expect(wordSlot?.textContent).toBe("Dictate");
      expect(wordSlot?.className.split(/\s+/)).toEqual(["hidden", "@min-[44rem]/box:inline"]);
      r.unmount();
    };
    check("idle", DICTATE.button.name, `${DICTATE.button.speak} (Hold Ctrl Shift Space to speak)`);
    check("recording", DICTATE.button.nameStop, DICTATE.button.stop);
    check("working", DICTATE.button.nameWorking, DICTATE.button.working);
  });

  it("with no speech model, says what it is and gets it in place, not in Voice", async () => {
    api.status.mockResolvedValue({ ...READY, installed: null });
    render(<Box />);
    const opened = vi.fn();
    window.addEventListener("app:open-voice", opened);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.button.name })));
    expect(recorders).toHaveLength(0);
    expect(screen.getByText(DICTATE.needModel("1.0 GB"))).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.getModel })));
    expect(api.download).toHaveBeenCalledWith(OFFER.catalogId);
    expect(opened).not.toHaveBeenCalled();
    const line = screen.getByText(DICTATE.gettingModel(null));
    expect(line.className).toContain("text-fg-muted");
    expect(screen.queryByRole("button", { name: DICTATE.getModel })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: DICTATE.dismiss }));
    expect(screen.queryByText(DICTATE.gettingModel(null))).toBeNull();
    window.removeEventListener("app:open-voice", opened);
  });

  it("says a download that failed in danger's colour, with Try again that asks for it again", async () => {
    api.status.mockResolvedValue({ ...READY, installed: null });
    api.download.mockRejectedValueOnce({ code: "network", message: "Hugging Face could not be reached.", nextStep: "Check your connection." });
    render(<Box />);
    await act(async () => useDictate.getState().getModel("chat"));
    const text = DICTATE.getModelFailed("Hugging Face could not be reached. Check your connection.");
    expect(screen.getByText(text).className).toContain("text-danger");
    expect(screen.queryByRole("button", { name: DICTATE.getModel })).toBeNull();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.tryAgain })));
    expect(api.download).toHaveBeenCalledTimes(2);
    expect(screen.getByText(DICTATE.gettingModel(null))).toBeTruthy();
    act(() => useDictate.getState().dismissNotice());
  });

  it("says a paused download with Resume, which asks for it again", async () => {
    render(<Box />);
    act(() => useDictate.setState({ notice: { where: "chat", kind: "paused", text: DICTATE.modelPaused(34) } }));
    expect(screen.getByText(DICTATE.modelPaused(34)).className).toContain("text-fg-muted");
    api.status.mockResolvedValue({ ...READY, installed: null });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.resume })));
    expect(api.download).toHaveBeenCalledWith(OFFER.catalogId);
    act(() => useDictate.getState().dismissNotice());
  });

  it("is off while another box turns its words into text", () => {
    useDictate.setState({ phase: "working", where: "voice" });
    render(<Box />);
    expect((screen.getByRole("button", { name: DICTATE.button.name }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("records while the keys are held and finishes when one is let go", async () => {
    render(<Box />);
    const box = screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
    await waitFor(() => expect(useDictate.getState().status).not.toBeNull());
    box.setSelectionRange(5, 5);
    await act(async () => fireEvent.keyDown(box, { key: " ", code: "Space", ctrlKey: true, shiftKey: true }));
    expect(useDictate.getState().phase).toBe("recording");
    // Held down, the key repeats: still one recording.
    await act(async () => fireEvent.keyDown(box, { key: " ", code: "Space", ctrlKey: true, shiftKey: true, repeat: true }));
    expect(recorders).toHaveLength(1);
    await act(async () => fireEvent.keyUp(window, { key: "Shift", code: "ShiftLeft" }));
    await waitFor(() => expect(box.value).toBe("Hello and goodbye"));
  });

  it("finishes when the window loses the keyboard", async () => {
    render(<Box />);
    const box = screen.getByRole("textbox", { name: "Message" });
    await act(async () => fireEvent.keyDown(box, { key: " ", code: "Space", ctrlKey: true, shiftKey: true }));
    await act(async () => fireEvent.blur(window));
    await waitFor(() => expect(api.transcribe).toHaveBeenCalledTimes(1));
  });

  it("lets the microphone go when the keys are let go before it has opened", async () => {
    let open: (rec: Recorder) => void = () => undefined;
    const rec = { stop: vi.fn(() => Promise.resolve(new Int16Array(16_000).fill(500))), cancel: vi.fn(), seconds: () => 0 };
    setRecorderFactory(() => new Promise<Recorder>((r) => (open = r)));
    render(<Box />);
    const box = screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
    await waitFor(() => expect(useDictate.getState().status).not.toBeNull());
    await act(async () => fireEvent.keyDown(box, { key: " ", code: "Space", ctrlKey: true, shiftKey: true }));
    await act(async () => fireEvent.keyUp(window, { key: " ", code: "Space" }));
    await act(async () => open(rec as Recorder));
    await waitFor(() => expect(useDictate.getState().phase).toBe("idle"));
    expect(rec.cancel).toHaveBeenCalled();
    expect(rec.stop).not.toHaveBeenCalled();
    expect(api.transcribe).not.toHaveBeenCalled();
    expect(screen.queryByText(DICTATE.listening("0:00"))).toBeNull();
    expect(box.value).toBe("Hello");
  });

  it("throws the recording away on Esc, and puts nothing in the box", async () => {
    render(<Box />);
    const box = screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
    await act(async () => fireEvent.keyDown(box, { key: " ", code: "Space", ctrlKey: true, shiftKey: true }));
    await act(async () => fireEvent.keyDown(box, { key: "Escape", code: "Escape" }));
    expect(recorders[0]!.cancel).toHaveBeenCalled();
    await act(async () => fireEvent.keyUp(window, { key: " ", code: "Space" }));
    expect(api.transcribe).not.toHaveBeenCalled();
    expect(box.value).toBe("Hello");
    expect(useDictate.getState().phase).toBe("idle");
  });
});

// The box a recording was started in can be gone, or show another chat, when its words come.
describe("words that come when the box has changed", () => {
  /** The chat box as the composer has it: it shows the open chat's draft. */
  function ChatBox() {
    const chatId = useApp((s) => s.detail?.chat.id ?? null);
    const { text } = useDraft(chatId);
    const setText = useCallback((value: string) => void editDraft(chatId, (d) => ({ ...d, text: value })), [chatId]);
    const ref = useRef<HTMLTextAreaElement>(null);
    useDictateKeys("chat", ref, setText);
    return (
      <div>
        <textarea aria-label="Message" ref={ref} value={text} onChange={(e) => setText(e.target.value)} />
        <MicButton where="chat" box={ref} setText={setText} />
      </div>
    );
  }
  const open = (id: number | null) => useApp.setState({ detail: id === null ? null : ({ chat: { id } } as never) });
  const speak = () => act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.button.name })));

  beforeEach(() => {
    useDrafts.setState({ byChat: {} });
    open(null);
  });
  afterEach(() => {
    useDrafts.setState({ byChat: {} });
    open(null);
  });

  it("keeps the typed text and adds the words to it when another box takes its place", async () => {
    editDraft(null, (d) => ({ ...d, text: "Please review" }));
    const { rerender } = render(<ChatBox key="empty" />);
    await speak();
    await act(async () => rerender(<ChatBox key="with-messages" />));
    // The microphone was let go with its box.
    expect(recorders[0]!.stop).toHaveBeenCalledTimes(1);
    const box = screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
    await waitFor(() => expect(box.value).toBe("Please review and goodbye"));
    expect(useDictate.getState().phase).toBe("idle");
  });

  it("keeps the typed text when no box is left", async () => {
    editDraft(null, (d) => ({ ...d, text: "Please review" }));
    const { unmount } = render(<ChatBox />);
    await speak();
    await act(async () => unmount());
    await waitFor(() => expect(draftOf(null).text).toBe("Please review and goodbye"));
  });

  it("puts the words in the chat they were spoken for, not the one open now", async () => {
    open(1);
    editDraft(2, (d) => ({ ...d, text: "Second" }));
    render(<ChatBox />);
    await speak();
    act(() => open(2));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.button.nameStop })));
    await waitFor(() => expect(draftOf(1).text).toBe("and goodbye"));
    expect(draftOf(2).text).toBe("Second");
  });

  it("forgets the empty draft it kept once the recording is thrown away", async () => {
    render(<ChatBox />);
    await speak();
    expect(Object.keys(useDrafts.getState().byChat)).toHaveLength(1);
    act(() => useDictate.getState().cancel());
    expect(useDrafts.getState().byChat).toEqual({});
  });

  it("adds to Voice's text when its box is gone", async () => {
    useVoice.setState({ text: "Good morning" });
    function VoiceBox() {
      const ref = useRef<HTMLTextAreaElement>(null);
      return (
        <div>
          <textarea ref={ref} defaultValue="Good morning" />
          <MicButton where="voice" box={ref} setText={useVoice.getState().setText} />
        </div>
      );
    }
    const { unmount } = render(<VoiceBox />);
    await speak();
    await act(async () => unmount());
    await waitFor(() => expect(useVoice.getState().text).toBe("Good morning and goodbye"));
    useVoice.setState({ text: "" });
  });
});
