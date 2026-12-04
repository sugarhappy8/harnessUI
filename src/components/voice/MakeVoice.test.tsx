// *Make a voice* (0.3.0 Task W3, design 6.4 with the controller's rulings): one dialog with three
// steps, named in one line, with Back and Next. 1 Add audio: the files chosen or dropped, each
// with its length or why it can't be read, and Next only once there are at least 5 seconds of
// speech (with a quiet hint under 10). 2 Choose the clip: a waveform for each file read, the
// clearest speech picked, the total against the 15-second limit, and *Play the reference*.
// 3 Name and confirm: the name's rules as it is typed, the language, and the backend's consent
// statement with its tick; Save only with both. After Save: the voice is made, and a sample is
// spoken with a model that clones, or the two suggested ones are offered when none is
// installed. A sample that fails never undoes the voice.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
  onDroppedPaths: vi.fn<(handler: (paths: string[]) => void) => Promise<() => void>>(),
}));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("./api");
vi.mock("../studio/api");
const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => dialog);
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));

const api = await import("./api");
const { analysis, CHATTERBOX, CONSENT, KOKORO, models, QWEN_READY, UNREADABLE, VOICES } = await import("./testing/fixtures");
const { click, downloadListener, fakeCanvas, fakeSound, flush, heard, openMenu, showVoice } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

const READING = "/home/me/Recordings/mira-reading.wav";
const MEMO = "/home/me/Recordings/voice-memo.ogg";

const REFUSED: ErrorInfo = {
  code: "voice_name_taken",
  message: "There is already a voice with that name.",
  nextStep: "Pick another name.",
  details: "",
};
const SPEAK_FAILED: ErrorInfo = {
  code: "voice_engine_failed",
  message: "The voice engine stopped while it was speaking.",
  nextStep: "Try again. If it keeps happening, try a smaller model.",
  details: "",
};

/** The voice Save makes. */
const ADA = { id: "voice-ada", name: "Ada", language: "en", transcript: null, seconds: 9.2, createdAt: "2026-12-03T10:00:00Z" };

let canvas: ReturnType<typeof fakeCanvas>;
let sound: ReturnType<typeof fakeSound>;
/** What the app's drop listener was given. */
let dropped: ((paths: string[]) => void) | undefined;

// Radix Select, in jsdom.
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.releasePointerCapture ??= () => undefined;
Element.prototype.scrollIntoView ??= () => undefined;

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
  dropped = undefined;
  ipc.onDroppedPaths.mockImplementation(async (handler) => {
    dropped = handler;
    return () => {
      if (dropped === handler) dropped = undefined;
    };
  });
  vi.mocked(api.voiceConsent).mockResolvedValue(CONSENT);
  vi.mocked(api.voiceReferenceAnalyze).mockImplementation(async (paths) => analysis(paths));
  vi.mocked(api.voiceReferencePreview).mockResolvedValue(new ArrayBuffer(8));
  // What the reference keeps of the parts: here all of them (Task RW3).
  vi.mocked(api.voiceReferenceMeasure).mockImplementation(async (_paths, parts) => parts.reduce((n, p) => n + (p.end - p.start), 0));
  vi.mocked(api.voiceCreateVoice).mockImplementation(async (v) => ({ ...ADA, name: v.name, language: v.language }));
  vi.mocked(api.voiceSpeak).mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(api.voiceSpeakCancel).mockResolvedValue(undefined);
  dialog.open.mockResolvedValue([MEMO, READING]);
  canvas = fakeCanvas();
  sound = fakeSound();
});
afterEach(() => {
  cleanup();
  canvas.restore();
  sound.restore();
});

/** The voice picker's chip. */
const chip = () => screen.getByRole("button", { name: /^(Voice: |Pick a voice$|No voices yet$|Getting voices…$)/ });
const makeVoice = () => screen.getByRole("dialog", { name: "Make a voice" });
const inDialog = () => within(makeVoice());
const button = (name: string | RegExp) => inDialog().getByRole("button", { name });
/** The step the step line marks as the one shown. */
const stepNow = () => inDialog().getByRole("list", { name: "Steps" }).querySelector("[aria-current='step']")?.textContent ?? "";
/** The files listed, each as its row's words. */
const rows = () => within(inDialog().getByRole("list", { name: "Files" })).getAllByRole("listitem");
const row = (name: string) => rows().find((r) => r.textContent?.includes(name))!;
/** Why Next or Save is off: the words its `aria-describedby` points at. */
function why(el: HTMLElement): string {
  return (el.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .map((id) => document.getElementById(id)?.textContent ?? "")
    .join(" ")
    .trim();
}
/** Presses `k` on `el`, then lets what it started settle (a part changed is measured). */
async function key(el: HTMLElement, k: string) {
  await act(async () => {
    fireEvent.keyDown(el, { key: k });
  });
  await flush();
}
const type = (el: HTMLElement, value: string) =>
  act(async () => {
    fireEvent.change(el, { target: { value } });
  });

/** Voice shown with `saved`, and *Make a voice* opened from the voice picker. */
async function openMakeVoice(saved: Parameters<typeof showVoice>[0] = {}) {
  await showVoice({ models: models([CHATTERBOX]), ...saved });
  await openMenu(chip());
  await click(screen.getByRole("menuitem", { name: "Make a voice from your audio" }));
}

/** On to Choose the clip, with the two files chosen. */
async function toChoose(saved: Parameters<typeof showVoice>[0] = {}) {
  await openMakeVoice(saved);
  await click(button("Choose files"));
  await click(button("Next"));
}

/** On to Name and confirm. */
async function toConfirm(saved: Parameters<typeof showVoice>[0] = {}) {
  await toChoose(saved);
  await click(button("Next"));
}

/** Named "Ada", the box ticked, and saved. */
async function save() {
  await type(inDialog().getByRole("textbox", { name: "Name" }), "Ada");
  await click(inDialog().getByRole("checkbox", { name: CONSENT.text }));
  await click(button("Save"));
}

describe("Make a voice: its steps", () => {
  it("opens from the voice picker, and names its three steps in one line, the first one shown", async () => {
    await openMakeVoice();
    expect(makeVoice()).toBeTruthy();
    expect(inDialog().getByText("From your own recordings, on this computer: nothing is sent.")).toBeTruthy();
    const steps = within(inDialog().getByRole("list", { name: "Steps" })).getAllByRole("listitem");
    expect(steps.map((s) => s.textContent)).toEqual(["1Add audio", "2Choose the clip", "3Name and confirm"]);
    expect(stepNow()).toBe("1Add audio");
    expect(button("Cancel")).toBeTruthy();
    expect(inDialog().queryByRole("button", { name: "Back" })).toBeNull();
  });

  it("goes back without losing what was done", async () => {
    await toChoose();
    expect(stepNow()).toBe("2Choose the clip");
    await key(inDialog().getByRole("slider", { name: "End of part 2" }), "ArrowLeft");
    await click(button("Back"));
    expect(stepNow()).toBe("1Add audio");
    expect(rows()).toHaveLength(2);
    await click(button("Next"));
    expect(inDialog().getByText("9.1 of 15 seconds picked")).toBeTruthy();
    // Nothing was read again.
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledTimes(1);
  });

  it("closes on Cancel, and makes nothing", async () => {
    await openMakeVoice();
    await click(button("Choose files"));
    await click(button("Cancel"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.voiceCreateVoice).not.toHaveBeenCalled();
    // Opened again, it starts afresh.
    await openMenu(chip());
    await click(screen.getByRole("menuitem", { name: "Make a voice from your audio" }));
    expect(inDialog().queryByRole("list", { name: "Files" })).toBeNull();
  });
});

describe("Make a voice: closing it", () => {
  let confirm: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
  });
  afterEach(() => confirm.mockRestore());

  it("closes at once with X on Add audio with nothing picked", async () => {
    await openMakeVoice();
    await click(button("Close"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(confirm).not.toHaveBeenCalled();
  });

  it("asks before X drops the parts picked, and stays on Cancel", async () => {
    await toChoose();
    await key(inDialog().getByRole("slider", { name: "End of part 2" }), "ArrowLeft");
    await click(button("Close"));
    expect(confirm).toHaveBeenCalledExactlyOnceWith("Close without making the voice? The parts you picked and the name are not kept.");
    expect(stepNow()).toBe("2Choose the clip");
    expect(inDialog().getByText("9.1 of 15 seconds picked")).toBeTruthy();
    // Escape asks the same.
    await act(async () => {
      fireEvent.keyDown(makeVoice(), { key: "Escape" });
    });
    expect(confirm).toHaveBeenCalledTimes(2);
    expect(makeVoice()).toBeTruthy();
    confirm.mockReturnValue(true);
    await click(button("Close"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.voiceCreateVoice).not.toHaveBeenCalled();
  });

  it("asks before X drops the name on Name and confirm", async () => {
    await toConfirm();
    await type(inDialog().getByRole("textbox", { name: "Name" }), "Ada");
    await click(button("Close"));
    expect(confirm).toHaveBeenCalledTimes(1);
    expect((inDialog().getByRole("textbox", { name: "Name" }) as HTMLInputElement).value).toBe("Ada");
    confirm.mockReturnValue(true);
    await click(button("Close"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("asks when the person went back to Add audio after picking, and closes at once once the voice is made", async () => {
    await toChoose();
    await click(button("Back"));
    await click(button("Close"));
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(makeVoice()).toBeTruthy();
    await click(button("Next"));
    await click(button("Next"));
    await save();
    expect(inDialog().getByText("Ada is ready.")).toBeTruthy();
    await click(button("Close"));
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("Make a voice: the sound of the recordings is let go once it closes (Task RW4)", () => {
  let confirm: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
  });
  afterEach(() => confirm.mockRestore());

  it("tells the backend to let go of what it read when the dialog closes on Cancel", async () => {
    await openMakeVoice();
    await click(button("Choose files"));
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledTimes(1);
    expect(api.voiceReferenceForget).not.toHaveBeenCalled();
    await click(button("Cancel"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.voiceReferenceForget).toHaveBeenCalledTimes(1);
  });

  it("tells it too when the person closes the dialog with X and says yes to dropping the parts", async () => {
    await toChoose();
    await click(button("Close"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.voiceReferenceForget).toHaveBeenCalledTimes(1);
  });

  it("asks nothing of it once the voice is saved, since saving lets go of the sound itself", async () => {
    await toConfirm();
    await save();
    expect(inDialog().getByText("Ada is ready.")).toBeTruthy();
    await click(button("Done"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.voiceReferenceForget).not.toHaveBeenCalled();
  });
});

describe("Make a voice: 1 Add audio", () => {
  it("says which files it reads and what makes the best voice", async () => {
    await openMakeVoice();
    expect(inDialog().getByText("Drop audio files here")).toBeTruthy();
    expect(inDialog().getByText("MP3, WAV, FLAC or OGG (Vorbis), up to 524 MB a file and 30 minutes in all.")).toBeTruthy();
    expect(inDialog().getByText("1 to 2 minutes of clear speech by one person, with no music, makes the best voice.")).toBeTruthy();
  });

  it("offers only MP3, WAV, FLAC and OGG files to choose, and lists each with its length or why it can't be read", async () => {
    await openMakeVoice();
    await click(button("Choose files"));
    expect(dialog.open).toHaveBeenCalledWith(
      expect.objectContaining({ multiple: true, filters: [{ name: "Audio", extensions: ["mp3", "wav", "flac", "ogg", "oga"] }] }),
    );
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledWith([MEMO, READING]);
    expect(rows().map((r) => r.querySelector("[data-file-name]")?.textContent)).toEqual(["voice-memo.ogg", "mira-reading.wav"]);
    expect(row("mira-reading.wav").textContent).toContain("0:42");
    expect(row("voice-memo.ogg").textContent).toContain(UNREADABLE);
    expect(inDialog().getByText("42 seconds of speech found.")).toBeTruthy();
  });

  it("lists a dropped file of another kind with why, and never sends it to be read", async () => {
    await openMakeVoice();
    let answer!: (a: ReturnType<typeof analysis>) => void;
    vi.mocked(api.voiceReferenceAnalyze).mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    await act(async () => dropped?.(["/home/me/notes.txt", READING]));
    await flush();
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledWith([READING]);
    expect(row("notes.txt").textContent).toContain("This kind of file can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).");
    // While the files are read, each says so, and Next waits.
    expect(row("mira-reading.wav").textContent).toContain("Reading…");
    expect((button("Next") as HTMLButtonElement).disabled).toBe(true);
    expect(why(button("Next"))).toBe("Reading the files…");
    await act(async () => answer(analysis([READING])));
    await flush();
    expect(row("mira-reading.wav").textContent).toContain("0:42");
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
  });

  it("says a dropped Opus file is not read, and never sends it to be read (Task RW2)", async () => {
    await openMakeVoice();
    await act(async () => dropped?.(["/home/me/voice-note.opus", READING]));
    await flush();
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledWith([READING]);
    expect(row("voice-note.opus").textContent).toContain("Opus files can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).");
    expect(row("voice-note.opus").textContent).not.toContain("This kind of file");
  });

  it("sends a dropped .oga file to be read, as an .ogg file is (Task RW3)", async () => {
    await openMakeVoice();
    await act(async () => dropped?.(["/home/me/voice-note.oga", READING]));
    await flush();
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledWith(["/home/me/voice-note.oga", READING]);
    expect(row("voice-note.oga").textContent).not.toContain("This kind of file");
  });

  it("takes a file off the list with Remove, and reads the rest again", async () => {
    await openMakeVoice();
    await click(button("Choose files"));
    await click(within(row("voice-memo.ogg")).getByRole("button", { name: "Remove" }));
    expect(rows()).toHaveLength(1);
    expect(api.voiceReferenceAnalyze).toHaveBeenLastCalledWith([READING]);
    await click(within(row("mira-reading.wav")).getByRole("button", { name: "Remove" }));
    expect(inDialog().queryByRole("list", { name: "Files" })).toBeNull();
    expect(why(button("Next"))).toBe("Add an audio file first.");
  });

  it("reads nothing again when a file of another kind is added or removed, since the audio to read is the same", async () => {
    await openMakeVoice();
    await act(async () => dropped?.([READING]));
    await flush();
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledTimes(1);
    await act(async () => dropped?.(["/home/me/notes.txt"]));
    await flush();
    expect(rows()).toHaveLength(2);
    await click(within(row("notes.txt")).getByRole("button", { name: "Remove" }));
    expect(rows()).toHaveLength(1);
    // Each of those left the audio to read as it was: the first answer stands, read once.
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledTimes(1);
    expect(row("mira-reading.wav").textContent).toContain("0:42");
  });

  it("drops the late answer for a list the person has since changed, and shows the one for the list as it is", async () => {
    await openMakeVoice();
    const answers: ((a: ReturnType<typeof analysis>) => void)[] = [];
    vi.mocked(api.voiceReferenceAnalyze).mockImplementation(() => new Promise((resolve) => answers.push(resolve)));
    await act(async () => dropped?.([READING]));
    await flush();
    await act(async () => dropped?.(["/home/me/Recordings/mira-second.wav"]));
    await flush();
    expect(answers).toHaveLength(2);
    // The answer for both files comes first; the one for the first file alone comes late.
    await act(async () => answers[1]!(analysis([READING, "/home/me/Recordings/mira-second.wav"], 84)));
    await flush();
    await act(async () => answers[0]!(analysis([READING], 3)));
    await flush();
    expect(row("mira-second.wav").textContent).toContain("0:42");
    expect(inDialog().getByText("About 1 minute of speech found.")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
  });

  it("keeps Next off until there are at least 5 seconds of speech in all, and hints at more under 10", async () => {
    await openMakeVoice();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(true);
    expect(why(button("Next"))).toBe("Add an audio file first.");

    vi.mocked(api.voiceReferenceAnalyze).mockImplementation(async (paths) => analysis(paths, 3.2));
    await click(button("Choose files"));
    expect(inDialog().getByText("3 seconds of speech found.")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(true);
    expect(why(button("Next"))).toBe("The files need at least 5 seconds of speech in all.");

    vi.mocked(api.voiceReferenceAnalyze).mockImplementation(async (paths) => analysis(paths, 7));
    await click(within(row("voice-memo.ogg")).getByRole("button", { name: "Remove" }));
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
    expect(inDialog().getByText("More speech makes a better voice.")).toBeTruthy();
    // The advice on how much is said once, not again in the hint.
    expect(inDialog().getAllByText(/1 to 2 minutes/)).toHaveLength(1);

    vi.mocked(api.voiceReferenceAnalyze).mockImplementation(async (paths) => analysis(paths, 95));
    await click(button("Choose files"));
    expect(inDialog().getByText("About 2 minutes of speech found.")).toBeTruthy();
    expect(inDialog().queryByText(/More speech makes a better voice/)).toBeNull();
  });

  it("reads the files again as the list changes, and keeps the parts the person changed in the files still on it", async () => {
    await toChoose();
    await key(inDialog().getByRole("slider", { name: "End of part 2" }), "ArrowLeft");
    expect(inDialog().getByText("9.1 of 15 seconds picked")).toBeTruthy();
    await click(button("Back"));
    // The file before it goes: the one changed is now the first on the list.
    await click(within(row("voice-memo.ogg")).getByRole("button", { name: "Remove" }));
    expect(api.voiceReferenceAnalyze).toHaveBeenLastCalledWith([READING]);
    await click(button("Next"));
    expect(inDialog().getAllByRole("slider", { name: /^Part \d$/ }).map((s) => s.getAttribute("aria-valuetext"))).toEqual([
      "0:02.4 to 0:06.1",
      "0:08.0 to 0:13.4",
    ]);
    expect(inDialog().getByText("9.1 of 15 seconds picked")).toBeTruthy();
    // A file added takes the picks the backend makes for it; the changed one keeps its parts.
    await click(button("Back"));
    vi.mocked(api.voiceReferenceAnalyze).mockImplementation(async (paths) => ({
      ...analysis(paths),
      picked: [
        { file: 0, start: 1, end: 3 },
        { file: 1, start: 4, end: 9 },
      ],
    }));
    await act(async () => dropped?.(["/home/me/Recordings/mira-second.wav"]));
    await flush();
    await click(button("Next"));
    expect(inDialog().getAllByRole("slider", { name: /^Part \d$/ }).map((s) => s.getAttribute("aria-valuetext"))).toEqual([
      "0:02.4 to 0:06.1",
      "0:08.0 to 0:13.4",
      "0:04.0 to 0:09.0",
    ]);
  });

  it("says why the files could not be read, with Try again", async () => {
    await openMakeVoice();
    vi.mocked(api.voiceReferenceAnalyze).mockRejectedValueOnce({ code: "internal", message: "The files could not be opened.", nextStep: "", details: "" });
    await click(button("Choose files"));
    expect(inDialog().getByRole("alert").textContent).toContain("The files could not be opened.");
    expect((button("Next") as HTMLButtonElement).disabled).toBe(true);
    await click(button("Try again"));
    expect(inDialog().queryByRole("alert")).toBeNull();
    expect(row("mira-reading.wav").textContent).toContain("0:42");
  });
});

describe("Make a voice: 2 Choose the clip", () => {
  it("shows a waveform for each file read, with the clearest speech picked, and the total against the 15-second limit", async () => {
    await toChoose();
    expect(inDialog().getByText(/The clearest speech is picked for you/)).toBeTruthy();
    expect(inDialog().getByRole("heading", { name: "mira-reading.wav" })).toBeTruthy();
    expect(inDialog().queryByRole("heading", { name: "voice-memo.ogg" })).toBeNull();
    expect(inDialog().getAllByRole("slider", { name: /^Part \d$/ }).map((s) => s.getAttribute("aria-valuetext"))).toEqual([
      "0:02.4 to 0:06.1",
      "0:08.0 to 0:13.5",
    ]);
    expect(inDialog().getByText("9.2 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
    // Drawn on a canvas.
    expect(canvas.last().length).toBeGreaterThan(0);
  });

  it("keeps the total and Play the reference in sight beside the dialog's foot, never in the part that scrolls", async () => {
    await toChoose();
    const body = makeVoice().querySelector("[data-make-voice-body]")!;
    expect(body).toBeTruthy();
    expect(body.contains(inDialog().getByRole("heading", { name: "mira-reading.wav" }))).toBe(true);
    expect(body.contains(inDialog().getByText("9.2 of 15 seconds picked"))).toBe(false);
    expect(body.contains(button("Play the reference"))).toBe(false);
  });

  it("keeps Next and Play off with why above 15 seconds and below 5", async () => {
    await toChoose();
    await key(inDialog().getByRole("slider", { name: "End of part 2" }), "End");
    expect(inDialog().getByText("37.7 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(true);
    expect(why(button("Next"))).toBe("Pick at most 15 seconds of speech.");
    expect((button("Play the reference") as HTMLButtonElement).disabled).toBe(true);
    await key(inDialog().getByRole("slider", { name: "Part 2" }), "Delete");
    expect(inDialog().getByText("3.7 of 15 seconds picked")).toBeTruthy();
    expect(why(button("Next"))).toBe("Pick at least 5 seconds of speech. Quiet at the start and end is not counted.");
    expect((button("Play the reference") as HTMLButtonElement).disabled).toBe(true);
    await click(button("Add a part"));
    expect(inDialog().getByText("5.7 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
  });

  it("never shows a total that reads as meeting a limit it does not meet: under 5 it is cut down to a tenth, over 15 rounded up", async () => {
    // Part times are kept to hundredths, so 4.97 and 15.02 are easy to reach by dragging.
    const picked = (parts: { start: number; end: number }[]) =>
      vi.mocked(api.voiceReferenceAnalyze).mockImplementation(async (paths) => ({
        ...analysis(paths),
        picked: parts.map((p) => ({ file: 1, ...p })),
      }));
    picked([{ start: 2.4, end: 7.37 }]);
    await toChoose();
    expect(inDialog().getByText("4.9 of 15 seconds picked")).toBeTruthy();
    expect(why(button("Next"))).toBe("Pick at least 5 seconds of speech. Quiet at the start and end is not counted.");
    cleanup();
    useVoice.setState(INITIAL, true);
    picked([{ start: 1, end: 16.02 }]);
    await toChoose();
    expect(inDialog().getByText("15.1 of 15 seconds picked")).toBeTruthy();
    expect(why(button("Next"))).toBe("Pick at most 15 seconds of speech.");
    cleanup();
    useVoice.setState(INITIAL, true);
    // Within the limits, the nearest tenth, as before.
    picked([{ start: 2.4, end: 7.46 }]);
    await toChoose();
    expect(inDialog().getByText("5.1 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
  });

  it("plays the reference as it would be made, from the files read only, and reads it afresh once a part changes", async () => {
    await toChoose();
    await click(button("Play the reference"));
    // The file that could not be read is not sent: the parts name the files sent.
    expect(api.voiceReferencePreview).toHaveBeenCalledWith(
      [READING],
      [
        { file: 0, start: 2.4, end: 6.1 },
        { file: 0, start: 8, end: 13.5 },
      ],
    );
    expect(sound.play).toHaveBeenCalledTimes(1);
    expect(button("Stop")).toBeTruthy();
    await click(button("Stop"));
    expect(button("Play the reference")).toBeTruthy();
    await key(inDialog().getByRole("slider", { name: "Start of part 1" }), "ArrowRight");
    expect(sound.revoked).toEqual(["blob:clip-1"]);
    await click(button("Play the reference"));
    expect(api.voiceReferencePreview).toHaveBeenCalledTimes(2);
    expect(vi.mocked(api.voiceReferencePreview).mock.calls[1]![1][0]).toEqual({ file: 0, start: 2.5, end: 6.1 });
  });

  it("says why the reference could not be made, and Play asks again", async () => {
    await toChoose();
    vi.mocked(api.voiceReferencePreview).mockRejectedValueOnce({
      code: "voice_audio_unreadable",
      message: "One of the recordings can't be read now.",
      nextStep: "Check that the files are still there, then add them again.",
      details: "",
    });
    await click(button("Play the reference"));
    expect(inDialog().getByRole("alert").textContent).toContain("One of the recordings can't be read now.");
    await click(button("Play the reference"));
    expect(inDialog().queryByRole("alert")).toBeNull();
    expect(sound.play).toHaveBeenCalledTimes(1);
  });
});

describe("Make a voice: 2 Choose the clip counts what the reference keeps (Task RW3)", () => {
  const PICKED = [
    { file: 0, start: 2.4, end: 6.1 },
    { file: 0, start: 8, end: 13.5 },
  ];

  it("shows the seconds the backend says the reference keeps and gates Next and Play on them, not on the parts' own length", async () => {
    // The quiet at the reference's ends is trimmed: 9.2 seconds picked keep 4.6.
    vi.mocked(api.voiceReferenceMeasure).mockResolvedValue(4.6);
    await toChoose();
    expect(api.voiceReferenceMeasure).toHaveBeenLastCalledWith([READING], PICKED);
    expect(inDialog().getByText("4.6 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(true);
    expect(why(button("Next"))).toBe("Pick at least 5 seconds of speech. Quiet at the start and end is not counted.");
    expect((button("Play the reference") as HTMLButtonElement).disabled).toBe(true);
    // A part made longer is measured again.
    vi.mocked(api.voiceReferenceMeasure).mockResolvedValue(9);
    await key(inDialog().getByRole("slider", { name: "End of part 2" }), "ArrowRight");
    expect(api.voiceReferenceMeasure).toHaveBeenLastCalledWith([READING], [PICKED[0], { file: 0, start: 8, end: 13.6 }]);
    expect(inDialog().getByText("9.0 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
    expect((button("Play the reference") as HTMLButtonElement).disabled).toBe(false);
  });

  it("lets parts over 15 seconds through when what the reference keeps is within it", async () => {
    await toChoose();
    vi.mocked(api.voiceReferenceMeasure).mockResolvedValue(14.9);
    await key(inDialog().getByRole("slider", { name: "End of part 2" }), "End");
    expect(inDialog().getByText("14.9 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
  });

  it("waits for the measure before Next, and says so", async () => {
    let answer: (seconds: number) => void = () => undefined;
    vi.mocked(api.voiceReferenceMeasure).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await toChoose();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(true);
    expect(why(button("Next"))).toBe("Measuring the parts…");
    expect((button("Play the reference") as HTMLButtonElement).disabled).toBe(true);
    await act(async () => answer(9));
    await flush();
    expect(inDialog().getByText("9.0 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
  });

  it("says why the parts could not be measured, with Try again", async () => {
    vi.mocked(api.voiceReferenceMeasure).mockRejectedValueOnce({
      code: "voice_audio_unreadable",
      message: "A recording can't be read any more.",
      nextStep: "Add it again.",
      details: "",
    });
    await toChoose();
    expect(inDialog().getByRole("alert").textContent).toContain("A recording can't be read any more.");
    expect((button("Next") as HTMLButtonElement).disabled).toBe(true);
    await click(button("Try again"));
    expect(inDialog().queryByRole("alert")).toBeNull();
    expect(inDialog().getByText("9.2 of 15 seconds picked")).toBeTruthy();
    expect((button("Next") as HTMLButtonElement).disabled).toBe(false);
  });
});

describe("Make a voice: 3 Name and confirm", () => {
  it("says the name's rules, and the one broken as it is typed", async () => {
    await toConfirm();
    expect(stepNow()).toBe("3Name and confirm");
    const name = inDialog().getByRole("textbox", { name: "Name" });
    expect(inDialog().getByText('Used in "Name:" lines. 1 to 40 characters, no colon.')).toBeTruthy();
    await type(name, "mira");
    expect(inDialog().getByText("You already have a voice called Mira.")).toBeTruthy();
    await type(name, "Bob: the builder");
    expect(inDialog().getByText("A name can't have a colon in it.")).toBeTruthy();
    await type(name, "a".repeat(41));
    expect(inDialog().getByText("At most 40 characters. This has 41.")).toBeTruthy();
    expect((button("Save") as HTMLButtonElement).disabled).toBe(true);
    expect(why(button("Save"))).toBe("At most 40 characters. This has 41.");
    await type(name, "Ada");
    expect(inDialog().queryByText(/At most 40 characters/)).toBeNull();
  });

  it("says the rule a name breaks beside Save, where it stays in sight however short the window", async () => {
    await toConfirm();
    const name = inDialog().getByRole("textbox", { name: "Name" });
    await type(name, "mira");
    const said = inDialog().getByText("You already have a voice called Mira.");
    expect(said.parentElement).toBe(button("Save").parentElement);
    expect(makeVoice().querySelector("[data-make-voice-body]")!.contains(said)).toBe(false);
    expect(why(button("Save"))).toBe("You already have a voice called Mira.");
    // The box says it too, with its rules.
    expect(why(name)).toBe('Used in "Name:" lines. 1 to 40 characters, no colon. You already have a voice called Mira.');
    expect(name.getAttribute("aria-invalid")).toBe("true");
  });

  it("refuses the full-width colon in a name, as the backend does", async () => {
    await toConfirm();
    await type(inDialog().getByRole("textbox", { name: "Name" }), "米拉：");
    expect(inDialog().getByText("A name can't have a colon in it.")).toBeTruthy();
    expect((button("Save") as HTMLButtonElement).disabled).toBe(true);
  });

  it("keeps Save off until the voice is named and the box under the backend's statement is ticked", async () => {
    await toConfirm();
    expect(api.voiceConsent).toHaveBeenCalled();
    expect((button("Save") as HTMLButtonElement).disabled).toBe(true);
    expect(why(button("Save"))).toBe("Name the voice first.");
    await type(inDialog().getByRole("textbox", { name: "Name" }), "Ada");
    expect(why(button("Save"))).toBe("Tick the box to confirm.");
    expect(inDialog().getByText(CONSENT.warning)).toBeTruthy();
    await click(inDialog().getByRole("checkbox", { name: CONSENT.text }));
    expect((button("Save") as HTMLButtonElement).disabled).toBe(false);
  });

  it("keeps Save off while the statement could not be read, and reads it again on Try again", async () => {
    vi.mocked(api.voiceConsent).mockRejectedValueOnce({ code: "internal", message: "The statement could not be read.", nextStep: "", details: "" });
    await toConfirm();
    await type(inDialog().getByRole("textbox", { name: "Name" }), "Ada");
    expect(inDialog().getByRole("alert").textContent).toContain("The statement could not be read.");
    expect(inDialog().queryByRole("checkbox")).toBeNull();
    expect(why(button("Save"))).toBe("The statement has to be shown first.");
    await click(button("Try again"));
    expect(inDialog().getByRole("checkbox", { name: CONSENT.text })).toBeTruthy();
  });

  it("offers the languages of the model the voice is tried with, and Not set", async () => {
    await toConfirm({ models: models([QWEN_READY]) });
    const language = inDialog().getByRole("combobox", { name: "Language" });
    expect(language.textContent).toContain("Not set");
    await act(async () => {
      fireEvent.pointerDown(language, { button: 0, ctrlKey: false, pointerType: "mouse" });
    });
    const options = screen.getAllByRole("option").map((o) => o.textContent);
    expect(options[0]).toBe("Not set");
    expect(options).toContain("English");
    expect(options).toContain("Chinese");
    expect(options).toHaveLength(11);
    await click(screen.getByRole("option", { name: "English" }));
    await save();
    expect(vi.mocked(api.voiceCreateVoice).mock.calls[0]![0].language).toBe("en");
  });

  it("lets go of a language the model the voice is tried with no longer lists", async () => {
    await toConfirm({ models: models([QWEN_READY, CHATTERBOX]) });
    const language = () => inDialog().getByRole("combobox", { name: "Language" });
    await act(async () => {
      fireEvent.pointerDown(language(), { button: 0, ctrlKey: false, pointerType: "mouse" });
    });
    await click(screen.getByRole("option", { name: "Chinese" }));
    expect(language().textContent).toContain("Chinese");
    // The voice is now tried with Chatterbox, which speaks English only.
    act(() => useVoice.getState().pickModel(CHATTERBOX.id));
    expect(language().textContent).toContain("Not set");
    // Back on Qwen3-TTS, it stays let go.
    act(() => useVoice.getState().pickModel(QWEN_READY.id));
    expect(language().textContent).toContain("Not set");
    await save();
    expect(vi.mocked(api.voiceCreateVoice).mock.calls[0]![0].language).toBeNull();
  });

  it("makes the voice from the files read and the parts picked, with the statement's version and no transcript", async () => {
    await toConfirm();
    await save();
    expect(api.voiceCreateVoice).toHaveBeenCalledWith({
      name: "Ada",
      language: null,
      transcript: null,
      paths: [READING],
      parts: [
        { file: 0, start: 2.4, end: 6.1 },
        { file: 0, start: 8, end: 13.5 },
      ],
      consentVersion: 1,
    });
  });

  it("stays on the last step with why when the voice is refused", async () => {
    await toConfirm();
    vi.mocked(api.voiceCreateVoice).mockRejectedValueOnce(REFUSED);
    await save();
    expect(stepNow()).toBe("3Name and confirm");
    expect(inDialog().getByRole("alert").textContent).toContain("There is already a voice with that name.");
    expect((button("Save") as HTMLButtonElement).disabled).toBe(false);
  });
});

describe("Make a voice: after Save", () => {
  it("says the voice is made, speaks a sample with the model that clones, and plays it", async () => {
    let spoken!: (b: ArrayBuffer) => void;
    vi.mocked(api.voiceSpeak).mockImplementationOnce(() => new Promise((resolve) => (spoken = resolve)));
    await toConfirm();
    await save();
    expect(inDialog().getByText("Ada is ready.")).toBeTruthy();
    expect(inDialog().getByText("It is saved on this computer with your other voices.")).toBeTruthy();
    expect(api.voiceSpeak).toHaveBeenCalledWith(
      expect.any(String),
      "Hello. This is my new voice, made from my own recording.",
      CHATTERBOX.id,
      { kind: "own", voiceId: "voice-ada" },
    );
    expect(inDialog().getByText("Speaking a sample with Chatterbox Turbo…")).toBeTruthy();
    await act(async () => spoken(new ArrayBuffer(8)));
    await flush();
    expect(sound.play).toHaveBeenCalledTimes(1);
    expect(button("Stop")).toBeTruthy();
    expect(inDialog().queryByRole("button", { name: "Save" })).toBeNull();
  });

  it("Use this voice chooses it in the composer, and closes", async () => {
    await toConfirm();
    await save();
    await click(button("Use this voice"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(chip().textContent).toContain("Ada");
  });

  it("keeps the voice when the sample could not be spoken, says so plainly, and tries again", async () => {
    vi.mocked(api.voiceSpeak).mockRejectedValueOnce(SPEAK_FAILED);
    await toConfirm();
    await save();
    const alert = inDialog().getByRole("alert");
    expect(alert.textContent).toContain("The voice was made, but the sample could not be spoken.");
    expect(alert.textContent).toContain(SPEAK_FAILED.message);
    expect(inDialog().getByText("Ada is ready.")).toBeTruthy();
    expect(useVoice.getState().voices.map((v) => v.name)).toEqual([...VOICES.map((v) => v.name), "Ada"]);
    await click(button("Try again"));
    expect(api.voiceSpeak).toHaveBeenCalledTimes(2);
    expect(inDialog().queryByRole("alert")).toBeNull();
  });

  it("stops the sample being spoken when the dialog closes", async () => {
    vi.mocked(api.voiceSpeak).mockImplementationOnce(() => new Promise(() => undefined));
    await toConfirm();
    await save();
    const asked = vi.mocked(api.voiceSpeak).mock.calls[0]![0];
    await click(button("Done"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked);
  });

  it("with no model that clones, offers the two suggested ones with Download, and speaks the sample once one is installed", async () => {
    await toConfirm({ models: models([KOKORO]) });
    await save();
    expect(inDialog().getByText("Ada is ready.")).toBeTruthy();
    expect(inDialog().getByText("To hear it, get a model that clones voices.")).toBeTruthy();
    const cards = inDialog().getAllByRole("article").map((a) => a.getAttribute("aria-label"));
    expect(cards).toEqual(["Qwen3-TTS 1.7B Base", "Chatterbox Turbo"]);
    for (const card of inDialog().getAllByRole("article")) expect(within(card).getByRole("button", { name: "Download" })).toBeTruthy();
    expect(inDialog().queryByRole("button", { name: "Use this voice" })).toBeNull();
    expect(api.voiceSpeak).not.toHaveBeenCalled();
    // Chatterbox Turbo is installed meanwhile.
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, CHATTERBOX]));
    await act(async () => heard.modelsChanged?.());
    await flush();
    expect(api.voiceSpeak).toHaveBeenCalledWith(expect.any(String), expect.any(String), CHATTERBOX.id, { kind: "own", voiceId: "voice-ada" });
    expect(button("Use this voice")).toBeTruthy();
  });
});

describe("Make a voice, offered where it helps", () => {
  it("is offered beside Nothing made yet with a model that clones and no voice of the person's", async () => {
    await showVoice({ models: models([QWEN_READY]), voices: [] });
    expect(screen.getByText("This model can copy a voice from a recording of your own.")).toBeTruthy();
    await click(screen.getByRole("button", { name: "Make a voice from your audio" }));
    expect(makeVoice()).toBeTruthy();
  });

  it("is not offered there with a model that does not clone, or once the person has a voice", async () => {
    await showVoice({ models: models([KOKORO]), voices: [] });
    expect(screen.queryByText("This model can copy a voice from a recording of your own.")).toBeNull();
    cleanup();
    useVoice.setState(INITIAL, true);
    await showVoice({ models: models([CHATTERBOX]) });
    expect(screen.queryByText("This model can copy a voice from a recording of your own.")).toBeNull();
  });
});
