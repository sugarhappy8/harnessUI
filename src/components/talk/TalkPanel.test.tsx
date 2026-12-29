// The talk panel (0.4.1 T5, design section 2): the circle, the one line (said politely), End and
// Esc, and what Talk needs with a button for each.
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useApprovalMode, type ApprovalModeName } from "../../lib/approvalMode";
import type { DownloadGroup } from "../../lib/types";
import { DICTATE, TALK } from "../../lib/words";
import { useDictate } from "../../store/dictate";
import { useDownloads } from "../../store/downloads";
import { useApp } from "../../store/app";
import { useTalk, type TalkNeed, type TalkNeedKind, type TalkPause, type TalkPauseFix, type TalkPhase } from "../../store/talk";
import { useVoice } from "../../store/voice";
import { TALK_TIP_KEY, TALK_TIP_MS, TalkPanel, talkHint } from "./TalkPanel";

const INITIAL = useTalk.getState();
const INITIAL_VOICE = useVoice.getState();
const INITIAL_DOWNLOADS = useDownloads.getState();
const INITIAL_MODES = useApprovalMode.getState();
const INITIAL_APP = useApp.getState();

let end: Mock<() => void>;
let start: Mock<() => Promise<void>>;
let getNeed: Mock<(need: TalkNeedKind) => Promise<void>>;

beforeEach(() => {
  end = vi.fn<() => void>();
  start = vi.fn<() => Promise<void>>(() => Promise.resolve());
  getNeed = vi.fn<(need: TalkNeedKind) => Promise<void>>(() => Promise.resolve());
  useTalk.setState({ end, start, getNeed, tap: vi.fn(), pauseFix: null });
  useDictate.setState({ notice: null, phase: "idle", where: null });
  window.localStorage.setItem(TALK_TIP_KEY, "1");
  vi.stubGlobal("requestAnimationFrame", () => 0);
  vi.stubGlobal("cancelAnimationFrame", () => undefined);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  window.localStorage.removeItem(TALK_TIP_KEY);
  useTalk.setState(INITIAL, true);
  useVoice.setState(INITIAL_VOICE, true);
  useDownloads.setState(INITIAL_DOWNLOADS, true);
  useApprovalMode.setState(INITIAL_MODES, true);
  useApp.setState(INITIAL_APP, true);
});

function show(
  phase: TalkPhase,
  line: string,
  needs: TalkNeed[] = [],
  pausedBy: TalkPause | null = null,
  pauseFix: TalkPauseFix = null,
) {
  act(() => useTalk.setState({ phase, line, needs, pausedBy, pauseFix }));
}

/** What the screen reader is told (the panel's one live region). */
function said(): string {
  return document.querySelector("[data-talk-said]")?.textContent ?? "";
}

const SPEECH: TalkNeed = { need: "speech", sizeBytes: 1_000_000_000, catalogId: "qwen3-asr", line: TALK.needSpeech("1.0 GB") };
const VOICE: TalkNeed = { need: "voice", sizeBytes: 330_000_000, catalogId: "kokoro-82m", line: TALK.needVoice("330 MB") };
const CHAT: TalkNeed = { need: "chat", sizeBytes: null, catalogId: null, line: "Choose a model above to start chatting" };

describe("TalkPanel", () => {
  it("shows the circle and the line saying what is happening", () => {
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(screen.getByRole("group", { name: TALK.panel })).toBeTruthy();
    expect(screen.getByRole("button", { name: TALK.listening })).toBeTruthy();
    const line = screen.getByText(TALK.listening, { selector: "[data-talk-line]" });
    // Shown; what is said goes through the one live region.
    expect(line.getAttribute("aria-live")).toBeNull();
    show("speaking", TALK.speaking);
    expect(screen.getByText(TALK.speaking, { selector: "[data-talk-line]" })).toBeTruthy();
  });

  it("T5 M1: says listening, waiting, a pause and what Talk needs, in one live region kept throughout", () => {
    show("listening", TALK.listening);
    render(<TalkPanel />);
    const region = document.querySelector("[data-talk-said]")!;
    expect(region.getAttribute("aria-live")).toBe("polite");
    expect(said()).toBe(TALK.listening);
    show("waiting", TALK.waiting);
    expect(said()).toBe(TALK.waiting);
    show("paused", TALK.sendFailed("No model."), [], "failure");
    // [0.5.0 B5.1] Screen reader hears "Paused." followed by the calm sentence once.
    expect(said()).toBe(`${TALK.pausedTitle}. ${TALK.sendFailed("No model.")}`);
    show("needs", TALK.needs, [CHAT]);
    expect(said()).toBe(TALK.needs);
    // The same element the whole time, whatever the panel shows.
    expect(document.querySelector("[data-talk-said]")).toBe(region);
  });

  it("T5 M1: shows hearing and turning but does not say them", () => {
    show("listening", TALK.listening);
    render(<TalkPanel />);
    show("hearing", TALK.hearing);
    expect(screen.getByText(TALK.hearing, { selector: "[data-talk-line]" })).toBeTruthy();
    expect(said()).toBe(TALK.listening);
    show("turning", TALK.turning);
    expect(screen.getByText(TALK.turning, { selector: "[data-talk-line]" })).toBeTruthy();
    expect(said()).toBe(TALK.listening);
    show("listening", TALK.listening);
    expect(said()).toBe(TALK.listening);
  });

  it("shows the not-caught notice in place of the line, without speaking it", () => {
    show("listening", TALK.listening);
    render(<TalkPanel />);
    act(() => useTalk.setState({ notice: TALK.notCaught }));
    expect(screen.getByText(TALK.notCaught, { selector: "[data-talk-line]" })).toBeTruthy();
    expect(screen.queryByText(TALK.listening, { selector: "[data-talk-line]" })).toBeNull();
    // Shown, not said: the live region keeps what it was told (A8.1).
    expect(said()).toBe(TALK.listening);
    act(() => useTalk.setState({ notice: null }));
    expect(screen.getByText(TALK.listening, { selector: "[data-talk-line]" })).toBeTruthy();
  });

  it("puts the keyboard on the circle when it opens", () => {
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: TALK.listening }));
  });

  it("moves the keyboard to the first need's button when the list takes the circle's place, and back", () => {
    show("checking", TALK.checking);
    render(<TalkPanel />);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: TALK.checking }));
    show("needs", TALK.needs, [CHAT]);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: TALK.chooseModel }));
    show("listening", TALK.listening);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: TALK.listening }));
  });

  it("leaves the keyboard where it is when it is elsewhere on the page", () => {
    render(
      <>
        <input aria-label="Elsewhere" />
        <TalkPanel />
      </>,
    );
    const elsewhere = screen.getByRole("textbox", { name: "Elsewhere" });
    elsewhere.focus();
    show("needs", TALK.needs, [CHAT]);
    expect(document.activeElement).toBe(elsewhere);
  });

  it("T5 M4: says under the box what Esc and a tap do now, from why Talk paused", () => {
    expect(talkHint("listening", null)).toBe(TALK.hint);
    expect(talkHint("needs", null)).toBe(TALK.hint);
    expect(talkHint("speaking", null)).toBe(TALK.hintInterrupt);
    expect(talkHint("thinking", null)).toBe(TALK.hintInterrupt);
    expect(talkHint("paused", "failure")).toBe(TALK.hintAgain);
    // These pauses' lines end in "tap the circle" already.
    expect(talkHint("paused", "idle")).toBe(TALK.hint);
    expect(talkHint("paused", "busy")).toBe(TALK.hint);
    expect(talkHint("paused", "timeout")).toBe(TALK.hint);
  });

  it("B5.1: shows a Paused heading and the sentence in the normal text colour", () => {
    render(<TalkPanel />);
    const line = () => document.querySelector("[data-talk-line]")!;
    show("paused", TALK.sendFailed("No model."), [], "failure", "choose");
    expect(screen.getByRole("heading", { name: TALK.pausedTitle })).toBeTruthy();
    expect(line().className).toContain("text-fg");
    expect(line().className).not.toContain("text-danger");
    show("paused", TALK.turningTimeout, [], "timeout", "retry");
    expect(line().className).not.toContain("text-danger");
    show("paused", TALK.busy, [], "busy", null);
    expect(line().className).not.toContain("text-danger");
    show("paused", TALK.pausedIdle, [], "idle", null);
    expect(line().className).not.toContain("text-danger");
  });

  it("ends with End", () => {
    show("listening", TALK.listening);
    render(<TalkPanel />);
    fireEvent.click(screen.getByRole("button", { name: TALK.end }));
    expect(end).toHaveBeenCalledTimes(1);
  });

  it("ends with Esc, and takes the key so the reply is not stopped as well", () => {
    show("speaking", TALK.speaking);
    render(<TalkPanel />);
    const key = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    act(() => {
      document.body.dispatchEvent(key);
    });
    expect(end).toHaveBeenCalledTimes(1);
    expect(key.defaultPrevented).toBe(true);
  });

  it("T5 I2: Esc from inside the panel ends Talk", () => {
    show("listening", TALK.listening);
    render(<TalkPanel />);
    const circle = screen.getByRole("button", { name: TALK.listening });
    circle.focus();
    fireEvent.keyDown(circle, { key: "Escape" });
    expect(end).toHaveBeenCalledTimes(1);
  });

  it("T5 I2: Esc from a plain control outside the panel ends Talk", () => {
    show("listening", TALK.listening);
    render(
      <>
        <button type="button">Elsewhere</button>
        <TalkPanel />
      </>,
    );
    const elsewhere = screen.getByRole("button", { name: "Elsewhere" });
    elsewhere.focus();
    fireEvent.keyDown(elsewhere, { key: "Escape" });
    expect(end).toHaveBeenCalledTimes(1);
  });

  it("T5 I2: Esc taken by the focused control's own handler leaves Talk on", () => {
    show("listening", TALK.listening);
    render(
      <>
        <input
          aria-label="Search"
          onKeyDown={(e) => {
            if (e.key === "Escape") e.preventDefault();
          }}
        />
        <TalkPanel />
      </>,
    );
    const input = screen.getByRole("textbox", { name: "Search" });
    input.focus();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(end).not.toHaveBeenCalled();
  });

  it("leaves Esc to another dialog that has the keyboard, and to a key already taken", () => {
    show("listening", TALK.listening);
    render(
      <>
        <TalkPanel />
        <div role="dialog" aria-label="Settings">
          <input aria-label="Name" />
        </div>
      </>,
    );
    const input = screen.getByRole("textbox", { name: "Name" });
    input.focus();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(end).not.toHaveBeenCalled();
    const taken = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    taken.preventDefault();
    act(() => {
      document.body.dispatchEvent(taken);
    });
    expect(end).not.toHaveBeenCalled();
  });

  it("stops listening for Esc once gone", () => {
    show("listening", TALK.listening);
    const { unmount } = render(<TalkPanel />);
    unmount();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(end).not.toHaveBeenCalled();
  });

  it("ends Talk when it goes away while Talk is on (the chat box went away)", async () => {
    show("listening", TALK.listening);
    const { unmount } = render(<TalkPanel />);
    unmount();
    await Promise.resolve();
    expect(end).toHaveBeenCalledTimes(1);
  });

  it("does not end Talk when it goes because Talk ended", async () => {
    show("listening", TALK.listening);
    const { unmount } = render(<TalkPanel />);
    act(() => useTalk.setState({ phase: "off", line: "" }));
    unmount();
    await Promise.resolve();
    expect(end).not.toHaveBeenCalled();
  });

  it("is not ended by StrictMode mounting it twice", async () => {
    show("listening", TALK.listening);
    render(
      <StrictMode>
        <TalkPanel />
      </StrictMode>,
    );
    await Promise.resolve();
    expect(end).not.toHaveBeenCalled();
  });

  it("lists what Talk needs, each with its button", () => {
    show("needs", TALK.needs, [SPEECH, VOICE, CHAT]);
    render(<TalkPanel />);
    expect(screen.getByText(TALK.needs, { selector: "[data-talk-line]" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: TALK.listening })).toBeNull();
    const rows = screen.getAllByRole("listitem");
    expect(rows.map((r) => r.getAttribute("data-need"))).toEqual(["speech", "voice", "chat"]);
    expect(rows[0]!.textContent).toContain(SPEECH.line);
    fireEvent.click(screen.getByRole("button", { name: `${TALK.download}: ${SPEECH.line}` }));
    expect(getNeed).toHaveBeenCalledWith("speech");
    fireEvent.click(screen.getByRole("button", { name: `${TALK.download}: ${VOICE.line}` }));
    expect(getNeed).toHaveBeenCalledWith("voice");
  });

  it("T5 M3: offers for the chat model what the chat box's reason asks for", () => {
    const pickModel = vi.fn(() => Promise.resolve());
    const before = useApp.getState();
    act(() => useApp.setState({ pickModel, detail: { chat: { modelRef: "m-1" } } } as never));
    show("needs", TALK.needs, [CHAT]);
    const { rerender } = render(<TalkPanel chatFix="load" />);
    fireEvent.click(screen.getByRole("button", { name: TALK.load }));
    expect(pickModel).toHaveBeenCalledWith("m-1");
    rerender(<TalkPanel chatFix="chooseOrLoad" />);
    expect(screen.getByRole("button", { name: TALK.chooseOrLoad })).toBeTruthy();
    rerender(<TalkPanel chatFix="choose" />);
    expect(screen.getByRole("button", { name: TALK.chooseModel })).toBeTruthy();
    // Still loading: nothing to press.
    rerender(<TalkPanel chatFix={null} />);
    const row = screen.getByRole("listitem");
    expect(row.querySelector("button")).toBeNull();
    act(() => useApp.setState(before, true));
  });

  it("T5 M8: moves the keyboard to the next need's button when a Download button goes away", async () => {
    show("needs", TALK.needs, [SPEECH, VOICE]);
    render(<TalkPanel />);
    const speech = screen.getByRole("button", { name: `${TALK.download}: ${SPEECH.line}` });
    speech.focus();
    act(() => useDictate.setState({ notice: { where: "chat", kind: "downloading", text: DICTATE.gettingModel(1) } }));
    await act(async () => {
      await Promise.resolve();
    });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: `${TALK.download}: ${VOICE.line}` }));
  });

  it("T5 M8: moves the keyboard to the need's line when no later need has a button", async () => {
    show("needs", TALK.needs, [SPEECH]);
    render(<TalkPanel />);
    screen.getByRole("button", { name: `${TALK.download}: ${SPEECH.line}` }).focus();
    act(() => useDictate.setState({ notice: { where: "chat", kind: "downloading", text: DICTATE.gettingModel(1) } }));
    await act(async () => {
      await Promise.resolve();
    });
    const line = screen.getByText(SPEECH.line, { selector: "[data-need-line]" });
    expect(document.activeElement).toBe(line);
    expect(line.getAttribute("tabindex")).toBe("-1");
  });

  it("opens the chat's model picker for the chat model", () => {
    show("needs", TALK.needs, [CHAT]);
    render(<TalkPanel />);
    const chosen = vi.fn();
    window.addEventListener("app:choose-model", chosen);
    fireEvent.click(screen.getByRole("button", { name: TALK.chooseModel }));
    window.removeEventListener("app:choose-model", chosen);
    expect(chosen).toHaveBeenCalledTimes(1);
    expect(getNeed).not.toHaveBeenCalled();
  });

  it("shows the speech model's download in its line, in place of its button", () => {
    show("needs", TALK.needs, [SPEECH]);
    act(() => useDictate.setState({ notice: { where: "chat", kind: "downloading", text: DICTATE.gettingModel(40) } }));
    render(<TalkPanel />);
    expect(screen.getByText(DICTATE.gettingModel(40))).toBeTruthy();
    expect(screen.queryByRole("button", { name: `${TALK.download}: ${SPEECH.line}` })).toBeNull();
  });

  it("shows the voice model's download as it goes", () => {
    show("needs", TALK.needs, [VOICE]);
    const group = {
      id: "g-voice",
      status: "downloading",
      bytesDone: 165_000_000,
      bytesTotal: 330_000_000,
      bytesPerSecond: 0,
    } as unknown as DownloadGroup;
    act(() => {
      useVoice.setState({
        models: {
          installed: [],
          suggested: [{ catalogId: "kokoro-82m", installedId: null, downloadGroup: "g-voice", sizeBytes: 330_000_000 }],
        } as never,
      });
      useDownloads.setState({ groups: [group] });
    });
    render(<TalkPanel />);
    const bar = screen.getByRole("progressbar");
    expect(bar.getAttribute("aria-valuenow")).toBe("50");
    expect(screen.queryByRole("button", { name: `${TALK.download}: ${VOICE.line}` })).toBeNull();
  });

  it.each([
    ["paused", null, DICTATE.resume],
    ["error", { code: "network", message: "The connection dropped.", nextStep: "Check it.", details: "" }, DICTATE.tryAgain],
  ] as const)("offers to go on with a voice model's download that is %s", (status, error, word) => {
    show("needs", TALK.needs, [VOICE]);
    act(() => {
      useVoice.setState({
        models: {
          installed: [],
          suggested: [{ catalogId: "kokoro-82m", installedId: null, downloadGroup: "g-voice", sizeBytes: 330_000_000 }],
        } as never,
      });
      useDownloads.setState({
        groups: [{ id: "g-voice", status, error, bytesDone: 1, bytesTotal: 330_000_000, bytesPerSecond: 0 } as unknown as DownloadGroup],
      });
    });
    render(<TalkPanel />);
    fireEvent.click(screen.getByRole("button", { name: `${word}: ${VOICE.line}` }));
    expect(getNeed).toHaveBeenCalledWith("voice");
    expect(screen.queryByText(/The connection dropped/) !== null).toBe(error !== null);
  });

  it("offers Voice when no voice model can be suggested", () => {
    show("needs", TALK.needs, [{ need: "voice", sizeBytes: null, catalogId: null, line: TALK.noVoiceOffer }]);
    render(<TalkPanel />);
    const opened = vi.fn();
    window.addEventListener("app:open-voice", opened);
    fireEvent.click(screen.getByRole("button", { name: TALK.openVoice }));
    window.removeEventListener("app:open-voice", opened);
    expect(opened).toHaveBeenCalledTimes(1);
    expect((opened.mock.calls[0]![0] as CustomEvent).detail).toBe("models");
  });
});

// [0.5.0 A10] While Talk is on in a chat that asks less than Ask first, the panel says what that
// means for what Talk hears, with a button back to Ask first; the first Listening says it aloud, once.
describe("TalkPanel: the chat's approval mode (0.5.0 A10)", () => {
  const CHAT_ID = 7;

  /** Talk is in `chatId`, whose mode the window knows as `mode` (`null`: not read yet, so the mode
   *  every chat starts in, `fallback`, stands for it). The returned `setMode` writes the mirror as
   *  the real one does once the app says yes. */
  function talkIn(chatId: number | null, mode: ApprovalModeName | null, fallback: ApprovalModeName = "ask") {
    const setMode = vi.fn((id: number, next: ApprovalModeName) => {
      useApprovalMode.setState((s) => ({ modes: { ...s.modes, [id]: next } }));
      return Promise.resolve();
    });
    act(() => {
      useTalk.setState({ chatId });
      useApprovalMode.setState({ modes: chatId !== null && mode !== null ? { [chatId]: mode } : {}, defaultMode: fallback, setMode });
    });
    return setMode;
  }

  const warning = () => document.querySelector("[data-talk-mode-warning]");
  const askFirst = () => screen.queryByRole("button", { name: TALK.askFirstHere });

  it("warns in Full access and offers Ask first", () => {
    const setMode = talkIn(CHAT_ID, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
    // In the danger colour, as the line under the box is while the chat is in Full access.
    expect(warning()?.className).toContain("text-danger");
    fireEvent.click(screen.getByRole("button", { name: TALK.askFirstHere }));
    expect(setMode).toHaveBeenCalledTimes(1);
    expect(setMode).toHaveBeenCalledWith(CHAT_ID, "ask");
  });

  it("warns in Allow all with its own words", () => {
    const setMode = talkIn(CHAT_ID, "allowAll");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(warning()?.textContent).toBe(TALK.allowAllWarning);
    expect(TALK.allowAllWarning).not.toBe(TALK.fullAccessWarning);
    // The warning colour, not Full access's red.
    expect(warning()?.className).toContain("text-warning");
    expect(warning()?.className).not.toContain("text-danger");
    fireEvent.click(screen.getByRole("button", { name: TALK.askFirstHere }));
    expect(setMode).toHaveBeenCalledWith(CHAT_ID, "ask");
  });

  it("shows no warning in Ask first", () => {
    talkIn(CHAT_ID, "ask");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(warning()).toBeNull();
    expect(askFirst()).toBeNull();
    // Nor in what it says: only the line.
    expect(said()).toBe(TALK.listening);
  });

  it("says the warning once with the first Listening", () => {
    talkIn(CHAT_ID, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    // It stays on screen, and is not said again: not with another line, not with a second Listening.
    show("hearing", TALK.hearing);
    show("speaking", TALK.speaking);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    show("waiting", TALK.waiting);
    expect(said()).toBe(TALK.waiting);
    show("listening", TALK.listening);
    expect(said()).toBe(TALK.listening);
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
  });

  it("says Allow all's own warning with the first Listening", () => {
    talkIn(CHAT_ID, "allowAll");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(said()).toBe(`${TALK.listening} ${TALK.allowAllWarning}`);
    show("paused", TALK.pausedIdle, [], "idle");
    show("listening", TALK.listening);
    expect(said()).toBe(TALK.listening);
  });

  it("says the warning with the first Listening, not with what came before it", () => {
    talkIn(CHAT_ID, "fullAccess");
    show("checking", TALK.checking);
    render(<TalkPanel />);
    expect(said()).toBe("");
    show("needs", TALK.needs, [CHAT]);
    expect(said()).toBe(TALK.needs);
    show("listening", TALK.listening);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
  });

  it("says it once when StrictMode mounts the panel twice", () => {
    talkIn(CHAT_ID, "fullAccess");
    show("listening", TALK.listening);
    render(
      <StrictMode>
        <TalkPanel />
      </StrictMode>,
    );
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    show("waiting", TALK.waiting);
    show("listening", TALK.listening);
    expect(said()).toBe(TALK.listening);
  });

  it("says it again to a new Talk: once for each Talk, not once for the whole run of the app", () => {
    talkIn(CHAT_ID, "fullAccess");
    show("listening", TALK.listening);
    const first = render(<TalkPanel />);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    first.unmount();
    render(<TalkPanel />);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
  });

  it("says the warning, once, when the chat is switched to Full access while Talk listens", () => {
    talkIn(CHAT_ID, "ask");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(said()).toBe(TALK.listening);
    // The header's menu switches the chat: the line shows, and the screen reader is told with the Listening it is in.
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "fullAccess" } }));
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    // Not again with a later Listening.
    show("waiting", TALK.waiting);
    show("listening", TALK.listening);
    expect(said()).toBe(TALK.listening);
  });

  it("takes the warning out of what it said once the chat is back in Ask first, and says it again if one comes back", () => {
    talkIn(CHAT_ID, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    // Nothing is left to be read that says Full access is on.
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "ask" } }));
    expect(said()).toBe(TALK.listening);
    // A warning that comes back is said again, with the Listening it comes to; a different one too.
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "allowAll" } }));
    expect(said()).toBe(`${TALK.listening} ${TALK.allowAllWarning}`);
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "fullAccess" } }));
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    // The same one is not said twice.
    show("hearing", TALK.hearing);
    show("listening", TALK.listening);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
  });

  it("says it with the next Listening when the chat is switched while Talk is not listening", () => {
    talkIn(CHAT_ID, "ask");
    show("speaking", TALK.speaking);
    render(<TalkPanel />);
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "fullAccess" } }));
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
    expect(said()).toBe("");
    show("listening", TALK.listening);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
  });

  it("takes the line and the button away once the chat is in Ask first", () => {
    talkIn(CHAT_ID, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    fireEvent.click(screen.getByRole("button", { name: TALK.askFirstHere }));
    expect(warning()).toBeNull();
    expect(askFirst()).toBeNull();
  });

  it("keeps the line and shows the app's refusal when it does not switch the chat", async () => {
    talkIn(CHAT_ID, "fullAccess");
    const refused = { code: "refused", message: "The app said no.", nextStep: "Try again.", details: "" };
    const setMode = vi.fn(() => Promise.reject(refused));
    const showError = vi.fn();
    act(() => {
      useApprovalMode.setState({ setMode });
      useApp.setState({ showError });
    });
    show("listening", TALK.listening);
    render(<TalkPanel />);
    fireEvent.click(screen.getByRole("button", { name: TALK.askFirstHere }));
    await act(async () => {
      await Promise.resolve();
    });
    expect(showError).toHaveBeenCalledWith(refused);
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
  });

  // Talk started on the first screen has no chat until its first send makes one, in the mode every
  // chat starts in. Talk's hint takes the place of the line under the box that says that mode, and the
  // header's chip needs an open chat, so the panel's line is the only place the mode shows.
  it("warns while Talk has no chat yet, in the mode every chat starts in, with no button", () => {
    talkIn(null, null, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
    expect(warning()?.className).toContain("text-danger");
    // There is no chat to put back in Ask first, and the mode every chat starts in is not "this chat".
    expect(askFirst()).toBeNull();
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
  });

  it("warns in Allow all while Talk has no chat yet, with its own words and no button", () => {
    talkIn(null, null, "allowAll");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(warning()?.textContent).toBe(TALK.allowAllWarning);
    expect(warning()?.className).toContain("text-warning");
    expect(askFirst()).toBeNull();
    expect(said()).toBe(`${TALK.listening} ${TALK.allowAllWarning}`);
  });

  it("shows no warning while Talk has no chat yet and every chat starts in Ask first", () => {
    talkIn(null, null, "ask");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(warning()).toBeNull();
    expect(askFirst()).toBeNull();
    expect(said()).toBe(TALK.listening);
  });

  it("follows the mode every chat starts in while Talk has no chat yet", () => {
    talkIn(null, null, "ask");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    // The window reads the mode every chat starts in a moment after Talk began: the line shows, and is said.
    act(() => useApprovalMode.setState({ defaultMode: "fullAccess" }));
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    act(() => useApprovalMode.setState({ defaultMode: "allowAll" }));
    expect(warning()?.textContent).toBe(TALK.allowAllWarning);
    act(() => useApprovalMode.setState({ defaultMode: "ask" }));
    expect(warning()).toBeNull();
    expect(said()).toBe(TALK.listening);
  });

  it("goes on from a Talk without a chat to the chat its first send makes: the button comes, nothing is said again", () => {
    talkIn(null, null, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    const told: MutationRecord[] = [];
    const watching = new MutationObserver((records) => told.push(...records));
    watching.observe(document.querySelector("[data-talk-said]")!, { childList: true, characterData: true, subtree: true });
    // The chat is made, and its own mode not read yet: it starts in the mode every chat starts in.
    act(() => useTalk.setState({ chatId: CHAT_ID }));
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
    expect(askFirst()).not.toBeNull();
    // The line it has, the same words, no change in what the screen reader has: it is not told again.
    expect(said()).toBe(`${TALK.listening} ${TALK.fullAccessWarning}`);
    told.push(...watching.takeRecords());
    watching.disconnect();
    expect(told).toHaveLength(0);
  });

  it("puts the chat its first send made back in Ask first with the button that came after the line", () => {
    const setMode = talkIn(null, null, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    act(() => useTalk.setState({ chatId: CHAT_ID }));
    fireEvent.click(screen.getByRole("button", { name: TALK.askFirstHere }));
    expect(setMode).toHaveBeenCalledWith(CHAT_ID, "ask");
    expect(warning()).toBeNull();
    expect(askFirst()).toBeNull();
  });

  it("leaves the keyboard on the circle when the button that came after the line goes away", async () => {
    talkIn(null, null, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    act(() => useTalk.setState({ chatId: CHAT_ID }));
    const button = screen.getByRole("button", { name: TALK.askFirstHere });
    button.focus();
    expect(document.activeElement).toBe(button);
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "ask" } }));
    await act(async () => {
      await Promise.resolve();
    });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: TALK.listening }));
  });

  it("reads the mode every chat starts in for a chat whose own mode is not read yet, as the hint under the box does", () => {
    talkIn(CHAT_ID, null, "allowAll");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(warning()?.textContent).toBe(TALK.allowAllWarning);
    // Once the chat's own mode is read, that is the one.
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "ask" } }));
    expect(warning()).toBeNull();
  });

  it("follows the chat's mode while Talk is on", () => {
    talkIn(CHAT_ID, "ask");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(warning()).toBeNull();
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "fullAccess" } }));
    expect(warning()?.textContent).toBe(TALK.fullAccessWarning);
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "allowAll" } }));
    expect(warning()?.textContent).toBe(TALK.allowAllWarning);
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "ask" } }));
    expect(warning()).toBeNull();
    // Another chat's mode is not this chat's.
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "ask", 9: "fullAccess" } }));
    expect(warning()).toBeNull();
  });

  it("leaves the keyboard in the panel, on the circle, when the button goes away with the line", async () => {
    talkIn(CHAT_ID, "fullAccess");
    show("listening", TALK.listening);
    render(<TalkPanel />);
    const button = screen.getByRole("button", { name: TALK.askFirstHere });
    button.focus();
    expect(document.activeElement).toBe(button);
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "ask" } }));
    await act(async () => {
      await Promise.resolve();
    });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: TALK.listening }));
  });

  it("does not move the keyboard when it is elsewhere as the line goes away", async () => {
    talkIn(CHAT_ID, "fullAccess");
    show("listening", TALK.listening);
    render(
      <>
        <input aria-label="Elsewhere" />
        <TalkPanel />
      </>,
    );
    const elsewhere = screen.getByRole("textbox", { name: "Elsewhere" });
    elsewhere.focus();
    act(() => useApprovalMode.setState({ modes: { [CHAT_ID]: "ask" } }));
    await act(async () => {
      await Promise.resolve();
    });
    expect(document.activeElement).toBe(elsewhere);
  });
});

describe("TalkPanel: first-time headphones tip (0.5.0 A8.3)", () => {
  it("shows the headphones tip only on the first Talk start and clears it on the first sound", () => {
    window.localStorage.removeItem(TALK_TIP_KEY);
    show("listening", TALK.listening);
    const first = render(<TalkPanel />);
    expect(document.querySelector("[data-talk-tip]")?.textContent).toBe(TALK.headphonesTip);
    expect(window.localStorage.getItem(TALK_TIP_KEY)).toBe("1");
    // Clears when the first sound is heard.
    show("hearing", TALK.hearing);
    expect(document.querySelector("[data-talk-tip]")).toBeNull();
    first.unmount();

    // A second Talk on this computer never shows it again.
    show("listening", TALK.listening);
    render(<TalkPanel />);
    expect(document.querySelector("[data-talk-tip]")).toBeNull();
  });

  it("clears the headphones tip after 8 seconds", () => {
    vi.useFakeTimers();
    try {
      window.localStorage.removeItem(TALK_TIP_KEY);
      show("listening", TALK.listening);
      render(<TalkPanel />);
      expect(document.querySelector("[data-talk-tip]")?.textContent).toBe(TALK.headphonesTip);
      act(() => {
        vi.advanceTimersByTime(TALK_TIP_MS - 1);
      });
      expect(document.querySelector("[data-talk-tip]")).not.toBeNull();
      act(() => {
        vi.advanceTimersByTime(1);
      });
      expect(document.querySelector("[data-talk-tip]")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("shows the headphones tip without throwing when storage fails", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new DOMException("blocked", "SecurityError");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new DOMException("blocked", "SecurityError");
    });
    show("listening", TALK.listening);
    expect(() => render(<TalkPanel />)).not.toThrow();
    expect(document.querySelector("[data-talk-tip]")?.textContent).toBe(TALK.headphonesTip);
  });
});

describe("TalkPanel: pause fix, bottom-centre End, and short-window caption (0.5.0 B5)", () => {
  it("B5.1: offers Load model, Choose a model, or Try again according to pauseFix", () => {
    const pickModel = vi.fn(() => Promise.resolve());
    act(() => useApp.setState({ pickModel, detail: { chat: { modelRef: "local:/m.gguf" }, messages: [] } } as never));
    render(<TalkPanel />);

    show("paused", TALK.sendFailed("Not loaded."), [], "failure", "load");
    fireEvent.click(screen.getByRole("button", { name: TALK.loadModel }));
    expect(pickModel).toHaveBeenCalledWith("local:/m.gguf");

    const chosen = vi.fn();
    window.addEventListener("app:choose-model", chosen);
    show("paused", TALK.sendFailed("No model."), [], "failure", "choose");
    fireEvent.click(screen.getByRole("button", { name: TALK.chooseModel }));
    window.removeEventListener("app:choose-model", chosen);
    expect(chosen).toHaveBeenCalledTimes(1);

    show("paused", TALK.replyFailed("Connection dropped."), [], "failure", "retry");
    fireEvent.click(screen.getByRole("button", { name: TALK.tryAgain }));
    expect(start).toHaveBeenCalledTimes(1);
  });

  it("B5.2: places End centred below the line in every phase, and beside the line in the needs list", () => {
    show("listening", TALK.listening);
    render(<TalkPanel />);
    const endRow = document.querySelector("[data-talk-end-row]")!;
    expect(endRow).toBeTruthy();
    expect(endRow.className).toContain("justify-center");
    expect(endRow.contains(screen.getByRole("button", { name: TALK.end }))).toBe(true);
    expect(document.querySelector(".absolute.top-0.right-0")).toBeNull();

    show("needs", TALK.needs, [CHAT]);
    expect(document.querySelector("[data-talk-end-row]")).toBeNull();
    const endBtn = screen.getByRole("button", { name: TALK.end });
    expect(endBtn.parentElement?.contains(document.querySelector("[data-talk-line]")!)).toBe(true);
  });

  it("B5.3: renders the two-line short-window caption from the last exchange", () => {
    act(() => {
      useTalk.setState({ chatId: 1 });
      useApp.setState({
        detail: {
          chat: { id: 1 },
          messages: [
            { id: 1, role: "user", text: "Tell me about Lisbon" },
            { id: 2, role: "assistant", text: "Lisbon sits on seven hills." },
          ],
        },
        generation: null,
      } as never);
    });
    show("speaking", TALK.speaking);
    render(<TalkPanel />);
    const caption = document.querySelector("[data-talk-caption]")!;
    expect(caption.className).toContain("hidden");
    expect(caption.className).toContain("[@media(max-height:599px)]:flex");
    expect(document.querySelector("[data-talk-caption-said]")?.textContent).toBe("Tell me about Lisbon");
    expect(document.querySelector("[data-talk-caption-reply]")?.textContent).toBe("Lisbon sits on seven hills.");
  });

  it("D7.3: shows partial live words muted under the circle with the screen-reader label while hearing", () => {
    show("hearing", TALK.hearing);
    act(() => {
      useTalk.setState({ liveWords: "Can you make the summary" });
    });
    render(<TalkPanel />);
    const live = screen.getByLabelText(TALK.liveWordsLabel);
    expect(live.textContent).toBe("Can you make the summary");
    expect(live.className).toContain("text-fg-muted");
    // Cleared/hidden once Talk moves past turning into thinking.
    show("thinking", TALK.thinking);
    expect(screen.queryByLabelText(TALK.liveWordsLabel)).toBeNull();
  });
});

