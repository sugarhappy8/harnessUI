// A clip's card (0.3.0 Task W2, design 6.5): the text's first line, the voice, the model and the
// length; and by state: while it is spoken, which piece, a progress bar and Cancel; once done,
// the player with Save as…, Copy text, Make again and Delete; stopped or failed, what was made
// (playable), with its label or the error, and Make again. The backend's notes show on the card.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, within } from "@testing-library/react";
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
const dialog = await import("@tauri-apps/plugin-dialog");
const clipboard = await import("@tauri-apps/plugin-clipboard-manager");
const { clip, CLIPS, ENGINE, KOKORO, kokoroName, models, PREFS, QWEN, QWEN_READY } = await import("./testing/fixtures");
const { click, downloadListener, fakeSound, flush, heard, showVoice, wait } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

const WORKING = CLIPS[0]!;
const DONE = CLIPS[1]!;
const STOPPED = CLIPS[2]!;
const FAILED = CLIPS[3]!;

const REFUSED: ErrorInfo = {
  code: "voice_engine_failed",
  message: "The clip could not be saved there.",
  nextStep: "Pick another folder, then try again.",
  details: "permission denied",
};

let confirm: ReturnType<typeof vi.spyOn>;
let sound: ReturnType<typeof fakeSound>;

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
  confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
  sound = fakeSound();
  vi.mocked(api.voiceClipBytes).mockResolvedValue(new ArrayBuffer(8));
});
afterEach(() => {
  cleanup();
  confirm.mockRestore();
  sound.restore();
});

/** Voice with both models and the fixture's clip in each state. */
async function withClips(saved: Parameters<typeof showVoice>[0] = {}) {
  await showVoice({ models: models([KOKORO, QWEN]), prefs: { ...PREFS, defaultModelId: KOKORO.id }, clips: CLIPS, ...saved });
}

/** The card of the clip whose first line is `firstLine`. */
function card(firstLine: string): HTMLElement {
  return screen.getByRole("article", { name: firstLine });
}

/** The names of the buttons on `el`, in order. */
function buttons(el: HTMLElement): string[] {
  return within(el)
    .getAllByRole("button")
    .map((b) => b.getAttribute("aria-label") ?? b.textContent ?? "");
}

const box = () => screen.getByRole("textbox", { name: "Text to speak" }) as HTMLTextAreaElement;

describe("a clip's card", () => {
  it("shows the text's first line, the voice, the model and the length", async () => {
    await withClips();
    const done = within(card(DONE.firstLine));
    expect(done.getByRole("heading", { name: "Chapter one. The house stood at the end of the lane." })).toBeTruthy();
    done.getByText("bm_george · Kokoro 82M");
    // 6.8 seconds.
    expect(card(DONE.firstLine).querySelector("[data-clip-length]")?.textContent).toBe("0:07");
    const stopped = within(card(STOPPED.firstLine));
    stopped.getByText("Mira · Qwen3-TTS 1.7B Base");
    expect(card(STOPPED.firstLine).querySelector("[data-clip-length]")?.textContent).toBe("0:03");
  });

  it("names a model's voice called default as Default voice, not by the raw word", async () => {
    await withClips({
      clips: [
        clip({ id: "a", firstLine: "One.", voiceLabel: "default", modelName: "Chatterbox Turbo", createdAt: "2026-11-30T09:02:00Z" }),
        clip({ id: "b", firstLine: "Two.", voiceLabel: "Mira, default", modelName: "Chatterbox Turbo", createdAt: "2026-11-30T09:01:00Z" }),
      ],
    });
    within(card("One.")).getByText("Default voice · Chatterbox Turbo");
    within(card("Two.")).getByText("Mira, Default voice · Chatterbox Turbo");
  });

  it("names the model once when its one voice has no name of its own", async () => {
    await withClips({
      clips: [
        clip({ id: "a", firstLine: "One.", voiceLabel: "Soprano 1.1 80M", modelName: "Soprano 1.1 80M", createdAt: "2026-11-30T09:02:00Z" }),
        clip({ id: "b", firstLine: "Two.", voiceLabel: "", modelName: "Soprano 1.1 80M", createdAt: "2026-11-30T09:01:00Z" }),
      ],
    });
    expect(card("One.").querySelector("[data-clip-made-with]")?.textContent).toBe("Soprano 1.1 80M");
    expect(card("Two.").querySelector("[data-clip-made-with]")?.textContent).toBe("Soprano 1.1 80M");
  });

  it("shows only the first line of a long text, never the whole of it", async () => {
    const text = "Mira: Where were you?\nTom: I missed the last train, so I walked along the river.";
    await withClips({ clips: [clip({ text, firstLine: "Mira: Where were you?" })] });
    expect(screen.queryByText(/I missed the last train/)).toBeNull();
  });

  it("shows the backend's notes, such as a name that is no voice", async () => {
    await withClips();
    within(card(STOPPED.firstLine)).getByText("No voice called 'Bob'");
    expect(within(card(DONE.firstLine)).queryByText(/No voice called/)).toBeNull();
  });
});

describe("a clip being spoken", () => {
  it("says which piece is spoken, with a progress bar and Cancel, and no player yet", async () => {
    await withClips();
    const working = within(card(WORKING.firstLine));
    // 3 of its 12 pieces are made: the fourth is being spoken.
    working.getByText("Speaking 4 of 12…");
    expect(working.getByRole("progressbar", { name: "Progress" }).getAttribute("aria-valuenow")).toBe("25");
    // [0.7.0 C11] With pieces made, what is made so far can be played while it works.
    expect(buttons(card(WORKING.firstLine))).toEqual(["Play so far", "Cancel"]);
    // It follows the clip's event.
    await act(async () => heard.clip!({ ...WORKING, seq: WORKING.seq + 1, piecesDone: 6, seconds: 19 }));
    working.getByText("Speaking 7 of 12…");
    expect(working.getByRole("progressbar", { name: "Progress" }).getAttribute("aria-valuenow")).toBe("50");
    expect(card(WORKING.firstLine).querySelector("[data-clip-length]")?.textContent).toBe("0:19");
  });

  it("does not look stuck between pieces, however slow the model: it counts up how long it has been spoken for, with Cancel throughout", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
    try {
      vi.setSystemTime(new Date("2026-11-30T09:30:42Z"));
      await withClips({ clips: [WORKING] });
      const working = within(card(WORKING.firstLine));
      expect(card(WORKING.firstLine).querySelector("[data-clip-so-far]")?.textContent).toBe("0:42 so far");
      await act(async () => {
        vi.advanceTimersByTime(3000);
      });
      expect(card(WORKING.firstLine).querySelector("[data-clip-so-far]")?.textContent).toBe("0:45 so far");
      // The same piece all the while: the words stay, and Cancel with them.
      working.getByText("Speaking 4 of 12…");
      expect(working.getByRole("button", { name: "Cancel" })).toBeTruthy();
      expect(card(WORKING.firstLine).querySelector("[data-clip-working]")).not.toBeNull();
      // Done, it counts no more.
      await act(async () => heard.clip!({ ...WORKING, seq: WORKING.seq + 1, state: "done", piecesDone: 12 }));
      expect(card(WORKING.firstLine).querySelector("[data-clip-so-far]")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("says nothing of the time when the clip's own time cannot be told from this computer's", async () => {
    // Made "tomorrow", by a clock that is not this computer's.
    await withClips({ clips: [{ ...WORKING, createdAt: "2999-01-01T00:00:00Z" }] });
    expect(card(WORKING.firstLine).querySelector("[data-clip-so-far]")).toBeNull();
    within(card(WORKING.firstLine)).getByText("Speaking 4 of 12…");
  });

  it("before its first piece, while the voice engine starts, says the voice is getting ready", async () => {
    await withClips({
      clips: [{ ...WORKING, piecesDone: 0, seconds: 0 }],
      engine: { ...ENGINE, state: "starting", modelId: QWEN.id },
    });
    const working = within(card(WORKING.firstLine));
    working.getByText("Getting the voice ready…");
    expect(working.queryByText(/Speaking/)).toBeNull();
    expect(working.getByRole("button", { name: "Cancel" })).toBeTruthy();
    // Nothing made yet: no length to show.
    expect(card(WORKING.firstLine).querySelector("[data-clip-length]")).toBeNull();
    await act(async () => heard.engine!({ ...ENGINE, state: "ready", modelId: QWEN.id }));
    working.getByText("Speaking 1 of 12…");
    expect(working.getByRole("progressbar", { name: "Progress" }).getAttribute("aria-valuenow")).toBe("0");
  });

  it("made while an older clip is still being made, it waits its turn: it says so, with no time and a bar that does not move (WW1 R2-09)", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
    try {
      vi.setSystemTime(new Date("2026-11-30T09:40:00Z"));
      // The queue is first in, first out: the clip made after WORKING (09:30) waits for it.
      const after = clip({ id: "after", seq: 1, firstLine: "Made after it.", text: "Made after it.", state: "working", piecesDone: 0, piecesTotal: 3, seconds: 0, createdAt: "2026-11-30T09:35:00Z" });
      await withClips({ clips: [after, WORKING] });
      const waiting = within(card("Made after it."));
      waiting.getByText("Waiting for the clip before it…");
      expect(waiting.queryByText(/Speaking/)).toBeNull();
      expect(card("Made after it.").querySelector("[data-clip-so-far]")).toBeNull();
      expect(waiting.getByRole("progressbar", { name: "Progress" }).getAttribute("aria-valuenow")).toBe("0");
      expect(waiting.getByRole("button", { name: "Cancel" })).toBeTruthy();
      // The older one is the one being spoken.
      within(card(WORKING.firstLine)).getByText("Speaking 4 of 12…");
      // Its turn comes once the clip before it is done; its time counts from then, not from when it was made.
      await act(async () => {
        vi.advanceTimersByTime(60_000);
      });
      await act(async () => heard.clip!({ ...WORKING, seq: WORKING.seq + 1, state: "done", piecesDone: 12 }));
      waiting.getByText("Speaking 1 of 3…");
      await act(async () => {
        vi.advanceTimersByTime(4000);
      });
      expect(card("Made after it.").querySelector("[data-clip-so-far]")?.textContent).toBe("0:04 so far");
    } finally {
      vi.useRealTimers();
    }
  });

  it("an older clip with nothing made yet is the one being spoken, not the one waiting (WW1 R2-09)", async () => {
    const older = clip({ id: "older", seq: 1, firstLine: "Made first.", text: "Made first.", state: "working", piecesDone: 0, piecesTotal: 2, seconds: 0, createdAt: "2026-11-30T09:20:00Z" });
    const newer = clip({ id: "newer", seq: 1, firstLine: "Made second.", text: "Made second.", state: "working", piecesDone: 0, piecesTotal: 2, seconds: 0, createdAt: "2026-11-30T09:25:00Z" });
    await withClips({ clips: [newer, older] });
    within(card("Made first.")).getByText("Speaking 1 of 2…");
    within(card("Made second.")).getByText("Waiting for the clip before it…");
  });

  it("Cancel sends the clip's id; what was made is then kept as a shorter clip, labelled stopped, with its player", async () => {
    await withClips();
    vi.mocked(api.voiceClipCancel).mockResolvedValue(undefined);
    await click(within(card(WORKING.firstLine)).getByRole("button", { name: "Cancel" }));
    expect(api.voiceClipCancel).toHaveBeenCalledExactlyOnceWith(WORKING.id);
    await act(async () => heard.clip!({ ...WORKING, seq: WORKING.seq + 1, state: "stopped" }));
    const stopped = within(card(WORKING.firstLine));
    stopped.getByText("Stopped at 3 of 12");
    expect(stopped.queryByRole("progressbar")).toBeNull();
    expect(stopped.getByRole("button", { name: "Play" })).toBeTruthy();
    expect(stopped.queryByRole("button", { name: "Cancel" })).toBeNull();
  });

  it("Cancel leaves the keyboard on the stopped card's Play once what was made is kept (Task WW3, R3-21)", async () => {
    await withClips();
    vi.mocked(api.voiceClipCancel).mockResolvedValue(undefined);
    const cancel = within(card(WORKING.firstLine)).getByRole("button", { name: "Cancel" });
    cancel.focus();
    await click(cancel);
    await act(async () => heard.clip!({ ...WORKING, seq: WORKING.seq + 1, state: "stopped" }));
    expect(document.activeElement).toBe(within(card(WORKING.firstLine)).getByRole("button", { name: "Play" }));
  });

  it("Cancel before any piece was made leaves the keyboard in the composer's text box, as the card goes (Task WW3, R3-21)", async () => {
    const fresh = { ...WORKING, piecesDone: 0 };
    await withClips({ clips: [fresh, DONE] });
    vi.mocked(api.voiceClipCancel).mockResolvedValue(undefined);
    const cancel = within(card(fresh.firstLine)).getByRole("button", { name: "Cancel" });
    cancel.focus();
    await click(cancel);
    await act(async () => heard.clip!({ ...fresh, seq: fresh.seq + 1, state: "stopped" }));
    expect(screen.queryByRole("article", { name: fresh.firstLine })).toBeNull();
    await act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
    expect(document.activeElement).toBe(box());
  });

  it("Cancel moves nothing when the keyboard went elsewhere before the clip stopped (Task WW3, R3-21)", async () => {
    await withClips();
    vi.mocked(api.voiceClipCancel).mockResolvedValue(undefined);
    await click(within(card(WORKING.firstLine)).getByRole("button", { name: "Cancel" }));
    box().focus();
    await act(async () => heard.clip!({ ...WORKING, seq: WORKING.seq + 1, state: "stopped" }));
    expect(document.activeElement).toBe(box());
  });

  it("a cancel the backend refuses is said on the card", async () => {
    await withClips({ clips: [WORKING] });
    vi.mocked(api.voiceClipCancel).mockRejectedValue(REFUSED);
    await click(within(card(WORKING.firstLine)).getByRole("button", { name: "Cancel" }));
    const said = within(card(WORKING.firstLine)).getByRole("alert");
    within(said).getByText("The clip could not be saved there.");
    within(said).getByText("Pick another folder, then try again.");
    // On the card only.
    expect(screen.getAllByRole("alert")).toHaveLength(1);
  });
});

describe("a finished clip", () => {
  it("has the player, then Save as…, Copy text, Make again and Delete", async () => {
    await withClips();
    expect(within(card(DONE.firstLine)).getByRole("group", { name: "Player" })).toBeTruthy();
    expect(buttons(card(DONE.firstLine))).toEqual(["Play", "Speed: 1×", "Save as…", "Copy text", "Make again", "Delete"]);
  });

  it("Save as… asks where, with the first line as the file's name, then sends the id and the path, and says where it was saved", async () => {
    await withClips();
    vi.mocked(dialog.save).mockResolvedValue("/home/me/Chapter one.wav");
    vi.mocked(api.voiceClipSaveAs).mockResolvedValue(undefined);
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Save as…" }));
    expect(dialog.save).toHaveBeenCalledExactlyOnceWith({
      defaultPath: "Chapter one. The house stood at the end of the lane.wav",
      filters: [{ name: "WAV audio", extensions: ["wav"] }],
    });
    expect(api.voiceClipSaveAs).toHaveBeenCalledExactlyOnceWith(DONE.id, "/home/me/Chapter one.wav");
    expect(within(card(DONE.firstLine)).getByRole("status").textContent).toBe("Saved to /home/me/Chapter one.wav");
  });

  it("names the file without the marks a file name cannot hold, and never with nothing", async () => {
    await withClips({
      clips: [
        clip({ id: "a", firstLine: 'Mira: "Where/were\\you?" <now>', createdAt: "2026-11-30T09:02:00Z" }),
        clip({ id: "b", firstLine: "???", createdAt: "2026-11-30T09:01:00Z" }),
      ],
    });
    vi.mocked(dialog.save).mockResolvedValue(null);
    await click(within(card('Mira: "Where/were\\you?" <now>')).getByRole("button", { name: "Save as…" }));
    expect(vi.mocked(dialog.save).mock.calls[0]![0]?.defaultPath).toBe("Mira Where were you now.wav");
    await click(within(card("???")).getByRole("button", { name: "Save as…" }));
    expect(vi.mocked(dialog.save).mock.calls[1]![0]?.defaultPath).toBe("Voice clip.wav");
  });

  it("cuts the file's name at 60 characters a person sees, never inside an emoji or a letter's mark (Task WW3)", async () => {
    const { fileNameOf } = await import("./ClipCard");
    const words = "a".repeat(59);
    // An emoji of two UTF-16 units at the cut: whole, never half of it (a lone surrogate, which
    // the save dialog's call refuses).
    const name = fileNameOf(`${words}😀 and more`);
    expect(name).toBe(`${words}😀.wav`);
    expect(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/.test(name)).toBe(false);
    // A family emoji (several code points joined) and a letter with its combining mark stay whole.
    expect(fileNameOf(`${words}👩‍👩‍👧 after`)).toBe(`${words}👩‍👩‍👧.wav`);
    expect(fileNameOf(`${words}é after`)).toBe(`${words}é.wav`);
    // Sixty characters of a CJK extension (two units each) are kept, not thirty.
    const wide = "𠀀".repeat(70);
    expect(fileNameOf(wide)).toBe(`${"𠀀".repeat(60)}.wav`);
  });

  it("Save as… left without a file chosen saves nothing and says nothing", async () => {
    await withClips({ clips: [DONE] });
    vi.mocked(dialog.save).mockResolvedValue(null);
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Save as…" }));
    expect(api.voiceClipSaveAs).not.toHaveBeenCalled();
    expect(within(card(DONE.firstLine)).queryByRole("status")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("a save that fails is said on the card with its next step", async () => {
    await withClips({ clips: [DONE] });
    vi.mocked(dialog.save).mockResolvedValue("/root/clip.wav");
    vi.mocked(api.voiceClipSaveAs).mockRejectedValue(REFUSED);
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Save as…" }));
    const said = within(card(DONE.firstLine)).getByRole("alert");
    within(said).getByText("The clip could not be saved there.");
    within(said).getByText("Pick another folder, then try again.");
    expect(screen.getAllByRole("alert")).toHaveLength(1);
  });

  it("Copy text copies the whole text, not only its first line, and says so", async () => {
    await withClips();
    vi.mocked(clipboard.writeText).mockResolvedValue(undefined);
    const stopped = within(card(STOPPED.firstLine));
    await click(stopped.getByRole("button", { name: "Copy text" }));
    expect(clipboard.writeText).toHaveBeenCalledExactlyOnceWith(STOPPED.text);
    expect(STOPPED.text).toContain("\n");
    expect(stopped.getByRole("button", { name: "Copied" })).toBeTruthy();
  });

  it("Copy text says Copied in a polite live region, there before it is filled, and empties it with the label (Task WW3, R3-22)", async () => {
    await withClips();
    vi.mocked(clipboard.writeText).mockResolvedValue(undefined);
    const el = card(DONE.firstLine);
    const live = el.querySelector<HTMLElement>('[aria-live="polite"]');
    expect(live).not.toBeNull();
    expect(live!.textContent).toBe("");
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await click(within(el).getByRole("button", { name: "Copy text" }));
      expect(el.querySelector('[aria-live="polite"]')).toBe(live);
      expect(live!.textContent).toBe("Copied");
      await act(async () => vi.advanceTimersByTime(1500));
      expect(within(el).getByRole("button", { name: "Copy text" })).toBeTruthy();
      expect(live!.textContent).toBe("");
    } finally {
      vi.useRealTimers();
    }
  });

  it("a card that goes while it says Copied leaves no timer behind", async () => {
    await withClips();
    vi.mocked(clipboard.writeText).mockResolvedValue(undefined);
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "removed" });
    const set = vi.spyOn(window, "setTimeout");
    const clear = vi.spyOn(window, "clearTimeout");
    try {
      await click(within(card(DONE.firstLine)).getByRole("button", { name: "Copy text" }));
      expect(within(card(DONE.firstLine)).getByRole("button", { name: "Copied" })).toBeTruthy();
      const at = set.mock.calls.findIndex((call) => call[1] === 1500);
      expect(at).toBeGreaterThanOrEqual(0);
      const timer = set.mock.results[at]!.value as number;
      await click(within(card(DONE.firstLine)).getByRole("button", { name: "Delete" }));
      expect(screen.queryByRole("article", { name: DONE.firstLine })).toBeNull();
      expect(clear).toHaveBeenCalledWith(timer);
    } finally {
      set.mockRestore();
      clear.mockRestore();
    }
  });

  it("a copy the clipboard refuses is said on the card", async () => {
    await withClips();
    vi.mocked(clipboard.writeText).mockRejectedValue(new Error("no clipboard"));
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Copy text" }));
    within(within(card(DONE.firstLine)).getByRole("alert")).getByText("The text could not be copied.");
  });

  it("Make again puts the text, the voice and the model back in the composer, with the cursor there, and starts nothing", async () => {
    await withClips();
    act(() => useVoice.getState().pickModel(QWEN.id));
    expect(screen.getByRole("button", { name: /^Model: / }).getAttribute("aria-label")).toBe("Model: Qwen3-TTS 1.7B Base");
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Make again" }));
    expect(box().value).toBe(DONE.text);
    expect(screen.getByRole("button", { name: /^Model: / }).getAttribute("aria-label")).toBe("Model: Kokoro 82M");
    expect(screen.getByRole("button", { name: /^Voice: / }).getAttribute("aria-label")).toBe(`Voice: ${kokoroName("bm_george")}`);
    await act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
    expect(document.activeElement).toBe(box());
    expect(api.voiceClipStart).not.toHaveBeenCalled();
    expect(within(card(DONE.firstLine)).queryByRole("status")).toBeNull();
  });

  it("Make again says when the voice or the model could not be put back", async () => {
    await withClips();
    await click(within(card(FAILED.firstLine)).getByRole("button", { name: "Make again" }));
    expect(box().value).toBe(FAILED.text);
    // Its model has voices of its own: the default one is chosen, and the card says so.
    within(card(FAILED.firstLine)).getByText("The voice it was made with was not found, so the model's default voice is chosen.");
    expect(screen.getByRole("button", { name: /^Voice: / }).getAttribute("aria-label")).toBe(`Voice: ${kokoroName("af_heart")}`);
    cleanup();
    useVoice.setState(INITIAL, true);
    // A model that clones and has no voice of its own: there is none to fall back on.
    await withClips({
      models: models([KOKORO, QWEN_READY]),
      clips: [clip({ modelId: QWEN.id, modelName: QWEN.name, voiceLabel: "voice deleted" })],
    });
    await click(screen.getByRole("button", { name: "Make again" }));
    screen.getByText("The voice it was made with was not found. Pick another voice.");
    expect(screen.getByRole("button", { name: "Pick a voice" })).toBeTruthy();
    cleanup();
    useVoice.setState(INITIAL, true);
    await withClips({ clips: [clip({ modelId: null, modelName: "Tiny Voca", voiceLabel: "Tiny Voca" })] });
    await click(screen.getByRole("button", { name: "Make again" }));
    screen.getByText("The model it was made with is no longer on this computer, so the model chosen was left as it is.");
    expect(screen.queryByText(/was not found/)).toBeNull();
  });

  it("Make again with a model whose voices are not known yet keeps the built-in voice by its name, and says nothing is missing", async () => {
    const unloaded = { ...KOKORO, voices: null, defaultVoice: null };
    await withClips({ models: models([unloaded, QWEN]) });
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Make again" }));
    expect(box().value).toBe(DONE.text);
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "bm_george" });
    expect(screen.getByRole("button", { name: /^Voice: / }).getAttribute("aria-label")).toBe(`Voice: ${kokoroName("bm_george")}`);
    expect(within(card(DONE.firstLine)).queryByText(/was not found/)).toBeNull();
    expect(within(card(DONE.firstLine)).queryByRole("status")).toBeNull();
  });

  it("Delete says when the clip's sound file was not in the Voice folder, or could not be removed (Task RW1)", async () => {
    await withClips();
    confirm.mockReturnValue(true);
    const clips = screen.getByRole("region", { name: "Clips" });
    /** The note the clips show after a delete: a status, read out. */
    const note = () => within(clips).queryByText(/^The clip was deleted/)?.closest("[role=status]")?.textContent ?? null;
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "notFound" });
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Delete" }));
    expect(screen.queryByRole("article", { name: DONE.firstLine })).toBeNull();
    expect(note()).toBe(
      "The clip was deleted. Its sound file was not in the Voice folder: it stays in the earlier Voice folder it was made in until the app starts with that Voice folder again.",
    );
    // The next delete says what it did, and a removed sound says nothing.
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "notRemoved" });
    await click(within(clips).getAllByRole("button", { name: "Delete" })[0]!);
    expect(note()).toBe("The clip was deleted, but its sound file could not be removed from the Voice folder.");
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "removed" });
    await click(within(clips).getAllByRole("button", { name: "Delete" })[0]!);
    expect(note()).toBeNull();
  });

  it("the line about a sound file not in the Voice folder goes when the Voice folder changes or Voice is left (Task RW3)", async () => {
    await withClips();
    // The backend keeps what was saved before: each change is made on the saved preferences.
    vi.mocked(api.voiceSetPrefs).mockImplementation(async (patch) => ({ ...useVoice.getState().prefs!, ...patch }));
    confirm.mockReturnValue(true);
    const clips = screen.getByRole("region", { name: "Clips" });
    const note = () => within(clips).queryByText(/^The clip was deleted/);
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "notFound" });
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Delete" }));
    expect(note()).not.toBeNull();
    // Another Voice folder: the line spoke of the one before.
    await act(async () => {
      await useVoice.getState().setPrefs({ folder: "/elsewhere/voice" });
    });
    expect(note()).toBeNull();
    // Saving another setting keeps a line said after it.
    await click(within(clips).getAllByRole("button", { name: "Delete" })[0]!);
    expect(note()).not.toBeNull();
    await act(async () => {
      await useVoice.getState().setPrefs({ readSpeed: 1.25 });
    });
    expect(note()).not.toBeNull();
    // The chat shown instead, then Voice again: the line went with the page.
    act(() => useStudio.getState().showChat());
    await flush();
    act(() => useStudio.getState().showVoice());
    await flush();
    expect(note()).toBeNull();
  });

  it("Delete asks first, and deletes only on OK; the card then goes", async () => {
    await withClips();
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "removed" });
    confirm.mockReturnValue(false);
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Delete" }));
    expect(confirm).toHaveBeenCalledExactlyOnceWith(
      "Delete this clip? Its sound file is removed from the Voice folder. A clip made in an earlier Voice folder keeps its sound file in that folder until the app starts with that Voice folder again. A copy you saved elsewhere stays.",
    );
    expect(api.voiceClipDelete).not.toHaveBeenCalled();
    confirm.mockReturnValue(true);
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Delete" }));
    expect(api.voiceClipDelete).toHaveBeenCalledExactlyOnceWith(DONE.id);
    expect(screen.queryByRole("article", { name: DONE.firstLine })).toBeNull();
    expect(screen.getAllByRole("article")).toHaveLength(3);
  });

  it("after a delete, focus goes to the next card's Delete, else the one before, else the text box (WW1 R1-3)", async () => {
    await withClips();
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "removed" });
    const del = (firstLine: string) => within(card(firstLine)).getByRole("button", { name: "Delete" });
    // The next card.
    del(DONE.firstLine).focus();
    await click(del(DONE.firstLine));
    await wait(20);
    expect(document.activeElement).toBe(del(STOPPED.firstLine));
    // The last card: the one before it (here the working clip, whose Cancel takes focus).
    await click(del(FAILED.firstLine));
    await wait(20);
    expect(document.activeElement).toBe(del(STOPPED.firstLine));
    await click(del(STOPPED.firstLine));
    await wait(20);
    expect(document.activeElement).toBe(within(card(WORKING.firstLine)).getByRole("button", { name: "Cancel" }));
  });

  it("after the only clip is deleted, focus goes to the composer's text box (WW1 R1-3)", async () => {
    await withClips({ clips: [DONE] });
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "removed" });
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Delete" }));
    await wait(20);
    expect(document.activeElement).toBe(box());
  });

  it("a delete that fails is said on the card, which stays", async () => {
    await withClips();
    vi.mocked(api.voiceClipDelete).mockRejectedValue(REFUSED);
    await click(within(card(DONE.firstLine)).getByRole("button", { name: "Delete" }));
    await flush();
    within(within(card(DONE.firstLine)).getByRole("alert")).getByText("The clip could not be saved there.");
  });
});

describe("a card's buttons", () => {
  it("each say which clip they act on, read out with their name", async () => {
    await withClips();
    for (const name of ["Play", "Save as…", "Copy text", "Make again", "Delete"]) {
      const button = within(card(DONE.firstLine)).getByRole("button", { name });
      expect(document.getElementById(button.getAttribute("aria-describedby") ?? "")?.textContent, name).toBe(DONE.firstLine);
    }
    const cancel = within(card(WORKING.firstLine)).getByRole("button", { name: "Cancel" });
    expect(document.getElementById(cancel.getAttribute("aria-describedby") ?? "")?.textContent).toBe(WORKING.firstLine);
  });
});

describe("a clip that was stopped or failed", () => {
  it("stopped: says how far it got, is playable, and has the actions of a clip", async () => {
    await withClips();
    const stopped = within(card(STOPPED.firstLine));
    stopped.getByText("Stopped at 1 of 2");
    expect(stopped.getByRole("group", { name: "Player" })).toBeTruthy();
    expect(buttons(card(STOPPED.firstLine))).toEqual(["Play", "Speed: 1×", "Save as…", "Copy text", "Make again", "Delete"]);
    // Stopped on purpose: not a failure.
    expect(stopped.queryByRole("alert")).toBeNull();
  });

  it("stopped before anything was made: no card at all, as the backend forgot the clip (Task X1)", async () => {
    await withClips({ clips: [{ ...STOPPED, piecesDone: 0, seconds: 0 }] });
    expect(screen.queryByRole("heading", { name: STOPPED.firstLine })).toBeNull();
  });

  it("failed with nothing made: the error with its next step and its details when asked, no player, Make again and Delete", async () => {
    await withClips();
    const failed = within(card(FAILED.firstLine));
    const said = failed.getByRole("alert");
    within(said).getByText("The voice engine stopped while it was speaking.");
    within(said).getByText("Make it again. If it keeps happening, try a smaller model.");
    expect(failed.queryByRole("group", { name: "Player" })).toBeNull();
    expect(buttons(card(FAILED.firstLine))).toEqual(["Details", "Copy text", "Make again", "Delete"]);
    expect(failed.queryByText("llama-server exited with status 1")).toBeNull();
    await click(failed.getByRole("button", { name: "Details" }));
    failed.getByText("llama-server exited with status 1");
    expect(failed.getByRole("button", { name: "Details" }).getAttribute("aria-expanded")).toBe("true");
  });

  it("failed with no reason given by the backend: it still says that it failed, and what to do", async () => {
    await withClips({ clips: [{ ...FAILED, error: null }] });
    const said = within(card(FAILED.firstLine)).getByRole("alert");
    within(said).getByText("This clip could not be made.");
    within(said).getByText("Try making it again.");
    expect(buttons(card(FAILED.firstLine))).toEqual(["Copy text", "Make again", "Delete"]);
  });

  it("failed after some pieces: what was made is kept and playable, with the error", async () => {
    await withClips({ clips: [{ ...FAILED, piecesDone: 2, seconds: 5.1 }] });
    const failed = within(card(FAILED.firstLine));
    within(failed.getByRole("alert")).getByText("The voice engine stopped while it was speaking.");
    expect(failed.getByRole("group", { name: "Player" })).toBeTruthy();
    expect(buttons(card(FAILED.firstLine))).toEqual(["Play", "Speed: 1×", "Details", "Save as…", "Copy text", "Make again", "Delete"]);
  });
});
