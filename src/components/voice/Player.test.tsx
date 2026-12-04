// A clip's player (0.3.0 Task W2): a plain `<audio>` on a `blob:` URL read by the clip's id,
// drawn by the app (no browser controls): play and pause, a seek bar that is a real slider, the
// time, and the speed (0.75×, 1×, 1.25×, 1.5×, kept for the session). The sound is read only
// when Play is first pressed; only one clip plays at a time; a clip whose sound cannot be read
// says so with *Try again*; and the URL is let go when the card goes.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
}));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("./api");
vi.mock("../studio/api");
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn() }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));

const api = await import("./api");
const { clip, KOKORO, models, PREFS } = await import("./testing/fixtures");
const { click, downloadListener, fakeSound, flush, openMenu, showVoice } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { stopAllPlayback, useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

/** Two finished clips, the news (4.2 s) above the story (42 s). */
const NEWS = clip({ id: "clip-news", firstLine: "Good morning. Here is the news for today.", seconds: 4.2, createdAt: "2026-11-30T09:30:00Z" });
const STORY = clip({ id: "clip-story", firstLine: "Chapter one.", text: "Chapter one.", seconds: 42, createdAt: "2026-11-30T09:00:00Z" });

const GONE: ErrorInfo = {
  code: "voice_engine_failed",
  message: "This clip's sound file is missing.",
  nextStep: "Make it again.",
  details: "no such file",
};

let sound: ReturnType<typeof fakeSound>;

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
  sound = fakeSound();
  vi.mocked(api.voiceClipBytes).mockResolvedValue(new ArrayBuffer(8));
});
afterEach(() => {
  cleanup();
  sound.restore();
});

async function withClips() {
  await showVoice({ models: models([KOKORO]), prefs: { ...PREFS, defaultModelId: KOKORO.id }, clips: [NEWS, STORY] });
}

const card = (firstLine: string) => screen.getByRole("article", { name: firstLine });
const news = () => within(card(NEWS.firstLine));
const story = () => within(card(STORY.firstLine));
const audioOf = (firstLine: string) => card(firstLine).querySelector("audio")!;
/** The time a card's player shows. */
const timeOf = (firstLine: string) => card(firstLine).querySelector("[data-player-time]")?.textContent;

/** Presses Play on the news, and lets its sound be read. */
async function playNews() {
  await click(news().getByRole("button", { name: "Play" }));
  await flush();
}

describe("a clip's player", () => {
  it("reads no sound until Play is pressed: a page of clips does not read every file", async () => {
    await withClips();
    expect(api.voiceClipBytes).not.toHaveBeenCalled();
    expect(news().getByRole("button", { name: "Play" })).toBeTruthy();
    expect(story().getByRole("button", { name: "Play" })).toBeTruthy();
  });

  it("Play reads the clip by its id into a blob URL, as a WAV, and plays it; the button is then Pause, and pauses", async () => {
    await withClips();
    await playNews();
    expect(api.voiceClipBytes).toHaveBeenCalledExactlyOnceWith(NEWS.id);
    const blob = vi.mocked(URL.createObjectURL).mock.calls[0]![0] as Blob;
    expect(blob.type).toBe("audio/wav");
    expect(audioOf(NEWS.firstLine).getAttribute("src")).toBe("blob:clip-1");
    expect(sound.play).toHaveBeenCalledTimes(1);
    await click(news().getByRole("button", { name: "Pause" }));
    expect(sound.pause).toHaveBeenCalledTimes(1);
    // Played again, the sound is not read again.
    await click(news().getByRole("button", { name: "Play" }));
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
    expect(api.voiceClipBytes).toHaveBeenCalledTimes(1);
    expect(sound.play).toHaveBeenCalledTimes(2);
  });

  it("says it is getting the clip while its sound is read, and does not ask twice", async () => {
    await withClips();
    let answer: (bytes: ArrayBuffer) => void = () => undefined;
    vi.mocked(api.voiceClipBytes).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await click(news().getByRole("button", { name: "Play" }));
    const waiting = news().getByRole("button", { name: "Getting the clip…" });
    expect(waiting.getAttribute("aria-busy")).toBe("true");
    await click(waiting);
    expect(api.voiceClipBytes).toHaveBeenCalledTimes(1);
    await act(async () => answer(new ArrayBuffer(8)));
    await flush();
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
  });

  it("is drawn by the app: the audio element has no controls of its own", async () => {
    await withClips();
    await playNews();
    expect(audioOf(NEWS.firstLine).controls).toBe(false);
    expect(audioOf(NEWS.firstLine).hasAttribute("controls")).toBe(false);
  });

  it("shows the time and the length, and follows the sound as it plays", async () => {
    await withClips();
    expect(timeOf(NEWS.firstLine)).toBe("0:00 / 0:04");
    expect(timeOf(STORY.firstLine)).toBe("0:00 / 0:42");
    await playNews();
    const audio = audioOf(NEWS.firstLine);
    await sound.loaded(audio, 4.2);
    await sound.at(audio, 2.3);
    expect(timeOf(NEWS.firstLine)).toBe("0:02 / 0:04");
    const bar = news().getByRole("slider", { name: "Position" });
    expect(bar.getAttribute("aria-valuetext")).toBe("0:02 of 0:04");
    expect(Number(bar.getAttribute("aria-valuenow"))).toBeCloseTo(2.3, 1);
    expect(Number(bar.getAttribute("aria-valuemax"))).toBeCloseTo(4.2, 1);
  });

  it("the seek bar is a slider: the arrow keys, Home and End move through the clip", async () => {
    await withClips();
    await click(story().getByRole("button", { name: "Play" }));
    await flush();
    const audio = audioOf(STORY.firstLine);
    await sound.loaded(audio, 42);
    const bar = story().getByRole("slider", { name: "Position" });
    const press = async (key: string) => {
      await act(async () => {
        fireEvent.keyDown(bar, { key });
      });
    };
    await press("ArrowRight");
    expect(audio.currentTime).toBe(1);
    expect(timeOf(STORY.firstLine)).toBe("0:01 / 0:42");
    await press("ArrowRight");
    await press("ArrowLeft");
    expect(audio.currentTime).toBe(1);
    await press("End");
    expect(audio.currentTime).toBe(42);
    await press("Home");
    expect(audio.currentTime).toBe(0);
  });

  it("moved before the sound was read, the bar reads it and waits there, without playing", async () => {
    await withClips();
    const bar = story().getByRole("slider", { name: "Position" });
    for (let press = 0; press < 2; press++) {
      await act(async () => {
        fireEvent.keyDown(bar, { key: "ArrowRight" });
      });
    }
    await flush();
    expect(api.voiceClipBytes).toHaveBeenCalledExactlyOnceWith(STORY.id);
    expect(sound.play).not.toHaveBeenCalled();
    await sound.loaded(audioOf(STORY.firstLine), 42);
    expect(audioOf(STORY.firstLine).currentTime).toBe(2);
    expect(timeOf(STORY.firstLine)).toBe("0:02 / 0:42");
    expect(story().getByRole("button", { name: "Play" })).toBeTruthy();
  });

  it("the play button is a real button, so Space and Enter press it, and nothing on the card takes Space away", async () => {
    await withClips();
    const play = news().getByRole("button", { name: "Play" });
    expect(play.tagName).toBe("BUTTON");
    expect(play.getAttribute("type")).toBe("button");
    play.focus();
    expect(document.activeElement).toBe(play);
    // `true`: no handler called preventDefault, so the browser presses the button.
    expect(fireEvent.keyDown(play, { key: " " })).toBe(true);
    expect(fireEvent.keyUp(play, { key: " " })).toBe(true);
  });

  it("played to its end, the button is Play again", async () => {
    await withClips();
    await playNews();
    await sound.loaded(audioOf(NEWS.firstLine), 4.2);
    await sound.end(audioOf(NEWS.firstLine));
    expect(news().getByRole("button", { name: "Play" })).toBeTruthy();
  });
});

describe("only one clip plays at a time", () => {
  it("starting a second pauses the first", async () => {
    await withClips();
    await playNews();
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
    await click(story().getByRole("button", { name: "Play" }));
    await flush();
    expect(story().getByRole("button", { name: "Pause" })).toBeTruthy();
    expect(news().getByRole("button", { name: "Play" })).toBeTruthy();
    expect(audioOf(NEWS.firstLine).paused).toBe(true);
    expect(audioOf(STORY.firstLine).paused).toBe(false);
    // And back.
    await click(news().getByRole("button", { name: "Play" }));
    expect(audioOf(STORY.firstLine).paused).toBe(true);
    expect(audioOf(NEWS.firstLine).paused).toBe(false);
  });

  it("stopAllPlayback pauses whatever Voice plays, for whoever else is about to make sound", async () => {
    await withClips();
    await playNews();
    act(() => stopAllPlayback());
    expect(audioOf(NEWS.firstLine).paused).toBe(true);
    expect(news().getByRole("button", { name: "Play" })).toBeTruthy();
    // With nothing playing it does nothing.
    act(() => stopAllPlayback());
    expect(sound.pause).toHaveBeenCalledTimes(1);
  });
});

describe("the speed", () => {
  it("is 0.75×, 1×, 1.25× or 1.5×; it changes how fast the sound plays, and is kept for every clip this session", async () => {
    await withClips();
    await playNews();
    expect(audioOf(NEWS.firstLine).playbackRate).toBe(1);
    await openMenu(news().getByRole("button", { name: "Speed: 1×" }));
    const choices = screen.getAllByRole("menuitemradio");
    expect(choices.map((c) => c.textContent)).toEqual(["0.75×", "1×", "1.25×", "1.5×"]);
    expect(choices[1]!.getAttribute("aria-checked")).toBe("true");
    await click(screen.getByRole("menuitemradio", { name: "1.25×" }));
    expect(useVoice.getState().speed).toBe(1.25);
    expect(audioOf(NEWS.firstLine).playbackRate).toBe(1.25);
    expect(news().getByRole("button", { name: "Speed: 1.25×" })).toBeTruthy();
    // The other clip's player says the same, and plays at it.
    expect(story().getByRole("button", { name: "Speed: 1.25×" })).toBeTruthy();
    await click(story().getByRole("button", { name: "Play" }));
    await flush();
    await sound.loaded(audioOf(STORY.firstLine), 42);
    expect(audioOf(STORY.firstLine).playbackRate).toBe(1.25);
    // Kept for the session: not a preference.
    expect(api.voiceSetPrefs).not.toHaveBeenCalled();
  });
});

describe("a clip that cannot be played", () => {
  it("whose sound cannot be read says why on its card, with Try again in place of a dead player", async () => {
    await withClips();
    vi.mocked(api.voiceClipBytes).mockRejectedValueOnce(GONE);
    await playNews();
    const said = news().getByRole("alert");
    within(said).getByText("This clip's sound file is missing.");
    within(said).getByText("Make it again.");
    expect(news().queryByRole("button", { name: "Play" })).toBeNull();
    expect(news().queryByRole("slider")).toBeNull();
    // On the card, not on the section's banner too.
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    // The other clip's player is as it was.
    expect(story().getByRole("button", { name: "Play" })).toBeTruthy();
    await click(within(said).getByRole("button", { name: "Try again" }));
    await flush();
    expect(api.voiceClipBytes).toHaveBeenCalledTimes(2);
    expect(news().queryByRole("alert")).toBeNull();
    // It was Play that asked: it plays now.
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
  });

  it("whose sound the webview cannot play says so, with Try again, which reads it afresh", async () => {
    await withClips();
    await playNews();
    await act(async () => {
      audioOf(NEWS.firstLine).dispatchEvent(new Event("error"));
    });
    const said = news().getByRole("alert");
    within(said).getByText("This clip could not be played.");
    await click(within(said).getByRole("button", { name: "Try again" }));
    await flush();
    expect(api.voiceClipBytes).toHaveBeenCalledTimes(2);
    expect(sound.revoked).toContain("blob:clip-1");
    expect(news().queryByRole("alert")).toBeNull();
  });

  it("a play the webview refuses leaves the player ready, to be pressed again", async () => {
    await withClips();
    sound.play.mockRejectedValueOnce(new DOMException("play() needs a user gesture", "NotAllowedError"));
    await playNews();
    expect(news().queryByRole("alert")).toBeNull();
    await click(news().getByRole("button", { name: "Play" }));
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
  });
});

describe("when the card goes", () => {
  it("the sound stops and its blob URL is let go", async () => {
    await withClips();
    await playNews();
    expect(sound.revoked).toEqual([]);
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "removed" });
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
    try {
      await click(news().getByRole("button", { name: "Delete" }));
    } finally {
      confirm.mockRestore();
    }
    expect(screen.queryByRole("article", { name: NEWS.firstLine })).toBeNull();
    expect(sound.revoked).toEqual(["blob:clip-1"]);
    expect(sound.pause).toHaveBeenCalledTimes(1);
    // What played is gone: there is nothing left for stopAllPlayback to pause.
    act(() => stopAllPlayback());
    expect(sound.pause).toHaveBeenCalledTimes(1);
  });
});

describe("a played clip's sound is let go (Task WW3)", () => {
  it("half a minute after it was paused, and the next Play reads it again and goes on from where it was", async () => {
    await withClips();
    await playNews();
    const audio = audioOf(NEWS.firstLine);
    await sound.loaded(audio, 4.2);
    await sound.at(audio, 2.3);
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await click(news().getByRole("button", { name: "Pause" }));
      act(() => vi.advanceTimersByTime(29_000));
      expect(sound.revoked).toEqual([]);
      act(() => vi.advanceTimersByTime(2_000));
    } finally {
      vi.useRealTimers();
    }
    expect(sound.revoked).toEqual(["blob:clip-1"]);
    expect(audio.hasAttribute("src")).toBe(false);
    // The card still says where it was.
    expect(timeOf(NEWS.firstLine)).toBe("0:02 / 0:04");
    await click(news().getByRole("button", { name: "Play" }));
    await flush();
    expect(api.voiceClipBytes).toHaveBeenCalledTimes(2);
    expect(audio.getAttribute("src")).toBe("blob:clip-2");
    await sound.loaded(audio, 4.2);
    expect(audio.currentTime).toBeCloseTo(2.3, 1);
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
  });

  it("half a minute after it was played to its end, or paused by another clip; played again before then, it is kept", async () => {
    await withClips();
    await playNews();
    const audio = audioOf(NEWS.firstLine);
    await sound.loaded(audio, 4.2);
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await click(news().getByRole("button", { name: "Pause" }));
      act(() => vi.advanceTimersByTime(20_000));
      await click(news().getByRole("button", { name: "Play" }));
      act(() => vi.advanceTimersByTime(60_000));
      // Playing: kept, and not read again.
      expect(sound.revoked).toEqual([]);
      expect(api.voiceClipBytes).toHaveBeenCalledTimes(1);
      await sound.end(audio);
      act(() => vi.advanceTimersByTime(31_000));
      expect(sound.revoked).toEqual(["blob:clip-1"]);
    } finally {
      vi.useRealTimers();
    }
    // Played from its start again.
    await click(news().getByRole("button", { name: "Play" }));
    await flush();
    await sound.loaded(audio, 4.2);
    expect(audio.currentTime).toBe(0);
    // Another clip started: this one is paused, and let go a while after; the one playing is kept.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await click(story().getByRole("button", { name: "Play" }));
      await flush();
      expect(audio.paused).toBe(true);
      act(() => vi.advanceTimersByTime(31_000));
    } finally {
      vi.useRealTimers();
    }
    expect(sound.revoked).toEqual(["blob:clip-1", "blob:clip-2"]);
    expect(story().getByRole("button", { name: "Pause" })).toBeTruthy();
  });

  // Task WW4 (P-1): a real browser's `load()` on an element whose sound was let go puts it back
  // at 0 and says so with `timeupdate`. The card went back to 0:00 and the next Play started the
  // clip from its start.
  it("keeps where it was when the webview goes back to 0 as the sound is let go, and the next Play goes on from there", async () => {
    await withClips();
    await playNews();
    const audio = audioOf(NEWS.firstLine);
    await sound.loaded(audio, 4.2);
    await sound.at(audio, 2.3);
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await click(news().getByRole("button", { name: "Pause" }));
      act(() => vi.advanceTimersByTime(31_000));
    } finally {
      vi.useRealTimers();
    }
    expect(sound.revoked).toEqual(["blob:clip-1"]);
    // What the browser does once the element has dropped its sound.
    await sound.at(audio, 0);
    expect(timeOf(NEWS.firstLine)).toBe("0:02 / 0:04");
    expect(news().getByRole("slider", { name: "Position" }).getAttribute("aria-valuenow")).toBe("2.3");
    await click(news().getByRole("button", { name: "Play" }));
    await flush();
    expect(audio.getAttribute("src")).toBe("blob:clip-2");
    // The new sound starts at 0 until it is read, and says so as a browser does.
    await sound.at(audio, 0);
    await sound.loaded(audio, 4.2);
    expect(audio.currentTime).toBeCloseTo(2.3, 1);
    await sound.at(audio, 2.4);
    expect(timeOf(NEWS.firstLine)).toBe("0:02 / 0:04");
  });

  // Task WW4 (P-1): Chromium loads a new address on an element that dropped its sound a moment
  // after it is set, and that load refuses a play asked for before it (AbortError), so the first
  // Play after the sound was let go did nothing at all.
  it("plays on the first Play after the sound was let go, in a browser that loads a new address a moment later", async () => {
    await withClips();
    await playNews();
    const audio = audioOf(NEWS.firstLine);
    await sound.loaded(audio, 4.2);
    await sound.at(audio, 1.6);
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await click(news().getByRole("button", { name: "Pause" }));
      act(() => vi.advanceTimersByTime(31_000));
    } finally {
      vi.useRealTimers();
    }
    expect(sound.revoked).toEqual(["blob:clip-1"]);
    // From now on a play asked for before the element has read its address is refused, as
    // Chromium refuses it (even after a `load()`).
    let readSrc: string | null = null;
    const plays = sound.play.getMockImplementation()!;
    sound.play.mockImplementation(function (this: HTMLMediaElement) {
      if (this.getAttribute("src") !== readSrc) return Promise.reject(new DOMException("The play() request was interrupted by a new load request.", "AbortError"));
      return plays.call(this);
    });
    await click(news().getByRole("button", { name: "Play" }));
    await flush();
    expect(audio.getAttribute("src")).toBe("blob:clip-2");
    // The element has read the new address, and says so.
    readSrc = audio.getAttribute("src");
    await sound.loaded(audio, 4.2);
    await flush();
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
    expect(audio.currentTime).toBeCloseTo(1.6, 1);
  });
});

describe("a sound read again after it was let go, that fails (Task WW5, Q-3)", () => {
  /** Plays the news to 2.3 s, pauses it, and lets half a minute go, so its sound is let go. */
  async function letGoAt23() {
    await withClips();
    await playNews();
    const audio = audioOf(NEWS.firstLine);
    await sound.loaded(audio, 4.2);
    await sound.at(audio, 2.3);
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await click(news().getByRole("button", { name: "Pause" }));
      act(() => vi.advanceTimersByTime(31_000));
    } finally {
      vi.useRealTimers();
    }
    expect(sound.revoked).toEqual(["blob:clip-1"]);
    return audio;
  }

  /** From now on a play asked for before the element has read its address is refused, as
   *  Chromium refuses it on an element that held a sound before (Task WW4). `read(audio)` says
   *  the element has read the address it has now. */
  function refusePlayBeforeRead() {
    let readSrc: string | null = null;
    const plays = sound.play.getMockImplementation()!;
    sound.play.mockImplementation(function (this: HTMLMediaElement) {
      if (this.getAttribute("src") !== readSrc) return Promise.reject(new DOMException("The play() request was interrupted by a new load request.", "AbortError"));
      return plays.call(this);
    });
    return (audio: HTMLMediaElement) => {
      readSrc = audio.getAttribute("src");
    };
  }

  it("Play whose read fails says so; Try again reads it, and plays from where it was once the element has read it", async () => {
    const audio = await letGoAt23();
    const read = refusePlayBeforeRead();
    vi.mocked(api.voiceClipBytes).mockRejectedValueOnce(GONE);
    await click(news().getByRole("button", { name: "Play" }));
    await flush();
    const said = news().getByRole("alert");
    await click(within(said).getByRole("button", { name: "Try again" }));
    await flush();
    expect(api.voiceClipBytes).toHaveBeenCalledTimes(3);
    expect(audio.getAttribute("src")).toBe("blob:clip-2");
    read(audio);
    await sound.loaded(audio, 4.2);
    await flush();
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
    expect(audio.currentTime).toBeCloseTo(2.3, 1);
    // The next Play, after a pause, plays too.
    await click(news().getByRole("button", { name: "Pause" }));
    await click(news().getByRole("button", { name: "Play" }));
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
  });

  it("a sound the webview cannot play says so; Try again reads it afresh, and plays from where it was", async () => {
    const audio = await letGoAt23();
    const read = refusePlayBeforeRead();
    await click(news().getByRole("button", { name: "Play" }));
    await flush();
    expect(audio.getAttribute("src")).toBe("blob:clip-2");
    // The webview fails to read it, before it has read how long it is.
    await act(async () => {
      audio.dispatchEvent(new Event("error"));
    });
    await click(within(news().getByRole("alert")).getByRole("button", { name: "Try again" }));
    await flush();
    expect(audio.getAttribute("src")).toBe("blob:clip-3");
    read(audio);
    await sound.loaded(audio, 4.2);
    await flush();
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
    expect(audio.currentTime).toBeCloseTo(2.3, 1);
  });

  it("Try again more than half a minute after the alert still reads the sound and plays it from where it was", async () => {
    const audio = await letGoAt23();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await click(news().getByRole("button", { name: "Play" }));
      await flush();
      await act(async () => {
        audio.dispatchEvent(new Event("error"));
      });
      expect(news().getByRole("alert")).toBeTruthy();
      // The alert stays: the sound that could not be played is let go meanwhile.
      act(() => vi.advanceTimersByTime(31_000));
    } finally {
      vi.useRealTimers();
    }
    expect(sound.revoked).toEqual(["blob:clip-1", "blob:clip-2"]);
    await click(within(news().getByRole("alert")).getByRole("button", { name: "Try again" }));
    await flush();
    // The Play that failed is not lost: the sound is read again, and plays once it is read.
    expect(api.voiceClipBytes).toHaveBeenCalledTimes(3);
    expect(audio.getAttribute("src")).toBe("blob:clip-3");
    await sound.loaded(audio, 4.2);
    await flush();
    expect(news().getByRole("button", { name: "Pause" })).toBeTruthy();
    expect(audio.currentTime).toBeCloseTo(2.3, 1);
  });
});

describe("the keyboard's place (Task WW3)", () => {
  it("a Play that fails puts focus on Try again, and a Try again that works puts it back on the play button", async () => {
    await withClips();
    vi.mocked(api.voiceClipBytes).mockRejectedValueOnce(GONE);
    const play = news().getByRole("button", { name: "Play" });
    play.focus();
    await click(play);
    await flush();
    const again = within(news().getByRole("alert")).getByRole("button", { name: "Try again" });
    expect(document.activeElement).toBe(again);
    await click(again);
    await flush();
    expect(news().queryByRole("alert")).toBeNull();
    expect(document.activeElement).toBe(news().getByRole("button", { name: "Pause" }));
  });

  it("takes no focus from elsewhere when a sound the webview cannot play fails", async () => {
    await withClips();
    await playNews();
    const elsewhere = story().getByRole("button", { name: "Play" });
    elsewhere.focus();
    await act(async () => {
      audioOf(NEWS.firstLine).dispatchEvent(new Event("error"));
    });
    expect(news().getByRole("alert")).toBeTruthy();
    expect(document.activeElement).toBe(elsewhere);
  });
});
