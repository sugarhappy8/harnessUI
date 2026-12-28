// Voice's composer (0.3.0 Task W2, design 6.1 and 6.5): the text box with its character count,
// the voice picker and the model chip in its toolbar, and Create, which is off with its reason
// said when it cannot work; Ctrl+Enter; and the hint about lines that start with a voice's name.
// It is there only once a model is chosen: the first run has no text box.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import type { VoiceClip, VoiceModel } from "./types";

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
const { CHATTERBOX, clip, KOKORO, kokoroName, models, PREFS, QWEN, QWEN_READY, SOPRANO, VOICES } = await import("./testing/fixtures");
const { click, downloadListener, flush, showVoice, wait } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

const ENGINE_FAILED: ErrorInfo = {
  code: "voice_engine_failed",
  message: "The voice engine could not start.",
  nextStep: "Try again, or pick a smaller model.",
  details: "exit status 1",
};

const NAMES_HINT = 'Start a line with a voice\'s name, like "Mira:" or "Tom:", and that voice speaks the line.';
const PLAIN_HINT =
  'Lines that start with a voice\'s name, like "Mira:", need a model that clones. This model reads them as plain text.';

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
});
afterEach(cleanup);

const composer = () => screen.getByRole("region", { name: "Make a clip" });
const box = () => screen.getByRole("textbox", { name: "Text to speak" }) as HTMLTextAreaElement;
const create = () => screen.getByRole("button", { name: "Create" }) as HTMLButtonElement;

/** Types `text` in the text box, as one change. */
async function type(text: string) {
  await act(async () => {
    fireEvent.change(box(), { target: { value: text } });
  });
}

/** What `el` is described by, as a screen reader reads it out. */
function describedBy(el: HTMLElement): string {
  return (el.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? "")
    .join(" ");
}

/** The clip the backend answers Create with. */
function started(text: string): VoiceClip {
  return clip({ id: "new", seq: 1, text, firstLine: text, state: "working", piecesDone: 0, piecesTotal: 3, seconds: 0, createdAt: "2026-11-30T11:00:00Z" });
}

describe("the composer", () => {
  it("is not there on the first run: no text box and nothing to press before a model is installed", async () => {
    await showVoice();
    expect(screen.queryByRole("region", { name: "Make a clip" })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Text to speak" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Create" })).toBeNull();
  });

  it("with a model chosen has the text box, the voice picker and the model chip in its toolbar, and Create", async () => {
    await showVoice({ models: models([KOKORO]) });
    expect(box().placeholder).toBe("Type what the voice should say…");
    const bar = within(within(composer()).getByRole("toolbar", { name: "Voice and model" }));
    expect(bar.getByRole("button", { name: `Voice: ${kokoroName("af_heart")}` })).toBeTruthy();
    expect(bar.getByRole("button", { name: "Model: Kokoro 82M" })).toBeTruthy();
    expect(bar.getByRole("button", { name: "Create" })).toBeTruthy();
    // Under it, where the text goes.
    screen.getByText("On this computer: your text and voices stay here");
  });

  // [0.4.0 B2] Speaking instead of typing: the microphone sits after the model chip, and the
  // words heard go into the store's text.
  it("has the microphone after the model chip, and the words heard become the text", async () => {
    const { setDictateApi, setRecorderFactory, useDictate } = await import("../../store/dictate");
    setDictateApi({
      status: () => Promise.resolve({ offer: null, installed: { catalogId: "x", name: "x" }, downloadGroup: null }),
      transcribe: () => Promise.resolve({ text: "Good evening." }),
      cancel: () => Promise.resolve(),
      download: () => Promise.resolve("g1"),
    });
    setRecorderFactory(() =>
      Promise.resolve({ stop: () => Promise.resolve(new Int16Array(16_000).fill(9)), cancel: () => undefined, seconds: () => 0 }),
    );
    try {
      await showVoice({ models: models([KOKORO]) });
      const bar = within(within(composer()).getByRole("toolbar", { name: "Voice and model" }));
      const buttons = bar.getAllByRole("button").map((b) => b.getAttribute("aria-label") ?? b.textContent);
      expect(buttons.indexOf("Dictate: speak instead of typing")).toBe(buttons.indexOf("Model: Kokoro 82M") + 1);
      await act(async () => fireEvent.click(bar.getByRole("button", { name: "Dictate: speak instead of typing" })));
      await act(async () => fireEvent.click(bar.getByRole("button", { name: "Dictate: stop and turn into text" })));
      await act(async () => wait(20));
      expect(useVoice.getState().text).toBe("Good evening.");
      expect(bar.getByRole("button", { name: "Create" }).hasAttribute("disabled")).toBe(false);
    } finally {
      setDictateApi(null);
      setRecorderFactory(null);
      useDictate.setState({ status: null, phase: "idle", where: null, notice: null });
    }
  });

  it("B4.1: Voice's microphone has no container to draw its word in", async () => {
    await showVoice({ models: models([KOKORO]) });
    expect(composer().querySelector("[class*='@container/box']")).toBeNull();
    expect(composer().className).not.toContain("@container/box");
  });

  it("keeps what is typed, and takes the cursor when Voice is opened by its key", async () => {
    await showVoice({ models: models([KOKORO]) });
    await type("Good morning.");
    expect(box().value).toBe("Good morning.");
    expect(useVoice.getState().text).toBe("Good morning.");
    expect(document.activeElement).not.toBe(box());
    act(() => {
      window.dispatchEvent(new Event("app:focus-voice-text"));
    });
    expect(document.activeElement).toBe(box());
  });
});

describe("Create", () => {
  it("is off with its reason said once the text is longer than the backend makes a clip of (20,000 characters)", async () => {
    await showVoice({ models: models([KOKORO]) });
    // An emoji is one character, as the backend counts them.
    await type("😀".repeat(20_000));
    expect(create().disabled).toBe(false);
    await type("😀".repeat(20_001));
    expect(create().disabled).toBe(true);
    within(composer()).getByText("At most 20,000 characters. This has 20,001.");
    expect(describedBy(create())).toContain("At most 20,000 characters. This has 20,001.");
    await click(create());
    expect(api.voiceClipStart).not.toHaveBeenCalled();
  });

  it("is off with its reason said while nothing is typed, and on once there is text", async () => {
    await showVoice({ models: models([KOKORO]) });
    expect(create().disabled).toBe(true);
    within(composer()).getByText("Type some text first.");
    expect(describedBy(create())).toBe("Type some text first.");
    await type("Good morning.");
    expect(create().disabled).toBe(false);
    expect(within(composer()).queryByText("Type some text first.")).toBeNull();
    // Spaces and empty lines are not text.
    await type("  \n ");
    expect(create().disabled).toBe(true);
    expect(describedBy(create())).toBe("Type some text first.");
  });

  it("is beside the character count, which counts as a person does", async () => {
    await showVoice({ models: models([KOKORO]) });
    await type("Good morning.");
    within(composer()).getByText("13 characters");
    expect(describedBy(create())).toBe("13 characters");
    await type("a");
    within(composer()).getByText("1 character");
    // An emoji is one character, and a long text is counted with its thousands apart.
    await type("Hi 👋");
    within(composer()).getByText("4 characters");
    await type("a".repeat(12_345));
    within(composer()).getByText("12,345 characters");
  });

  it("sends the text, the model and the voice chosen, and the new clip's card shows above; the text stays", async () => {
    await showVoice({ models: models([KOKORO]) });
    vi.mocked(api.voiceClipStart).mockResolvedValue(started("Good morning."));
    await type("Good morning.");
    await click(create());
    expect(api.voiceClipStart).toHaveBeenCalledExactlyOnceWith("Good morning.", KOKORO.id, { kind: "default" });
    expect(screen.getByRole("article", { name: "Good morning." })).toBeTruthy();
    expect(screen.queryByText("Nothing made yet.")).toBeNull();
    expect(box().value).toBe("Good morning.");
  });

  it("sends the voice picked: one of the person's with a model that clones", async () => {
    await showVoice({ models: models([QWEN]) });
    act(() => useVoice.getState().setVoice({ kind: "own", voiceId: "voice-mira" }));
    vi.mocked(api.voiceClipStart).mockResolvedValue(started("Hello."));
    await type("Hello.");
    await click(create());
    expect(api.voiceClipStart).toHaveBeenCalledExactlyOnceWith("Hello.", QWEN.id, { kind: "own", voiceId: "voice-mira" });
  });

  it("Ctrl+Enter creates, once however long it is held; Enter alone only adds a line", async () => {
    await showVoice({ models: models([KOKORO]) });
    vi.mocked(api.voiceClipStart).mockResolvedValue(started("Good morning."));
    await type("Good morning.");
    // Not taken from the text box: Enter is a new line there.
    expect(fireEvent.keyDown(box(), { key: "Enter" })).toBe(true);
    expect(api.voiceClipStart).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter", ctrlKey: true });
      fireEvent.keyDown(box(), { key: "Enter", ctrlKey: true, repeat: true });
    });
    await flush();
    expect(api.voiceClipStart).toHaveBeenCalledTimes(1);
    // The Mac's key for it.
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter", metaKey: true });
    });
    await flush();
    expect(api.voiceClipStart).toHaveBeenCalledTimes(2);
  });

  it("leaves the Enter that accepts an input method's word alone", async () => {
    await showVoice({ models: models([KOKORO]) });
    await type("Good morning.");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter", metaKey: true, isComposing: true });
      // macOS: the composition has ended by then, and only the key's code tells.
      fireEvent.keyDown(box(), { key: "Enter", metaKey: true, keyCode: 229 });
    });
    expect(api.voiceClipStart).not.toHaveBeenCalled();
  });

  it("Ctrl+Enter starts nothing while Create is off", async () => {
    await showVoice({ models: models([KOKORO]) });
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter", ctrlKey: true });
    });
    expect(api.voiceClipStart).not.toHaveBeenCalled();
  });

  it("waits while a start is on its way, so two presses make one clip", async () => {
    await showVoice({ models: models([KOKORO]) });
    let answer: (c: VoiceClip) => void = () => undefined;
    vi.mocked(api.voiceClipStart).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await type("Good morning.");
    await click(create());
    expect(create().disabled).toBe(true);
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter", ctrlKey: true });
    });
    expect(api.voiceClipStart).toHaveBeenCalledTimes(1);
    await act(async () => answer(started("Good morning.")));
    await flush();
    expect(create().disabled).toBe(false);
  });

  it("a start the backend refuses is said in the composer with its next step, once, until it is dismissed", async () => {
    await showVoice({ models: models([KOKORO]) });
    vi.mocked(api.voiceClipStart).mockRejectedValue(ENGINE_FAILED);
    await type("Good morning.");
    await click(create());
    const said = within(composer()).getByRole("alert");
    within(said).getByText("The voice engine could not start.");
    within(said).getByText("Try again, or pick a smaller model.");
    // Not on the section's banner as well.
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    expect(create().disabled).toBe(false);
    await click(within(said).getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("is off, and says why, with a voice of the person's and a model that does not clone", async () => {
    await showVoice({ models: models([KOKORO, QWEN]) });
    await type("Good morning.");
    expect(create().disabled).toBe(false);
    act(() => useVoice.getState().setVoice({ kind: "own", voiceId: "voice-mira" }));
    expect(create().disabled).toBe(true);
    within(composer()).getByText("This model can't use your voices. Pick a model that clones.");
    expect(describedBy(create())).toContain("This model can't use your voices. Pick a model that clones.");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter", ctrlKey: true });
    });
    expect(api.voiceClipStart).not.toHaveBeenCalled();
    // A model that clones can use it.
    act(() => useVoice.getState().pickModel(QWEN.id));
    expect(create().disabled).toBe(false);
    expect(within(composer()).queryByText("This model can't use your voices. Pick a model that clones.")).toBeNull();
  });

  it("is off, and says to pick a voice, with a model that clones and has no voice of its own, until one of the person's is picked", async () => {
    await showVoice({ models: models([QWEN_READY]) });
    await type("Good morning.");
    expect(create().disabled).toBe(true);
    within(composer()).getByText("Pick a voice first.");
    expect(describedBy(create())).toContain("Pick a voice first.");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter", ctrlKey: true });
    });
    expect(api.voiceClipStart).not.toHaveBeenCalled();
    // The person has voices to pick: nothing more needs saying.
    expect(within(composer()).queryByText(/has no voices of its own/)).toBeNull();
    act(() => useVoice.getState().setVoice({ kind: "own", voiceId: "voice-tom" }));
    expect(create().disabled).toBe(false);
    expect(within(composer()).queryByText("Pick a voice first.")).toBeNull();
  });

  it("with such a model and no voice of the person's either, also says what the model needs", async () => {
    await showVoice({ models: models([QWEN_READY]), voices: [] });
    await type("Good morning.");
    expect(create().disabled).toBe(true);
    within(composer()).getByText("Pick a voice first.");
    // Voice has the dialog that makes a voice (Task W3): the line names it.
    within(composer()).getByText("This model has no voices of its own. Make a voice from your audio to use it.");
  });

  it("a model that clones and was never loaded has its voices got as Voice shows it, and Create waits meanwhile, saying so", async () => {
    let answer: (m: VoiceModel) => void = () => undefined;
    await showVoice({ models: models([QWEN]) }, () =>
      vi.mocked(api.voiceModelPrepare).mockImplementation(() => new Promise((resolve) => (answer = resolve))),
    );
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(QWEN.id);
    await type("Good morning.");
    // It may have a voice of its own or none: nothing is made in a voice nobody chose.
    expect(create().disabled).toBe(true);
    within(composer()).getByText("Getting this model's voices…");
    expect(describedBy(create())).toContain("Getting this model's voices…");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter", ctrlKey: true });
    });
    await act(async () => answer(QWEN_READY));
    await flush();
    // It has none: only a voice of the person's will do.
    expect(within(composer()).queryByText("Getting this model's voices…")).toBeNull();
    within(composer()).getByText("Pick a voice first.");
    expect(create().disabled).toBe(true);
    expect(api.voiceClipStart).not.toHaveBeenCalled();
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("such a model that turns out to have a voice of its own speaks with it: Create is on once that is known", async () => {
    await showVoice({ models: models([{ ...CHATTERBOX, voices: null, defaultVoice: null }]) }, () =>
      vi.mocked(api.voiceModelPrepare).mockResolvedValue(CHATTERBOX),
    );
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(CHATTERBOX.id);
    vi.mocked(api.voiceClipStart).mockResolvedValue(started("Good morning."));
    await type("Good morning.");
    expect(create().disabled).toBe(false);
    expect(within(composer()).queryByText("Getting this model's voices…")).toBeNull();
    await click(create());
    expect(api.voiceClipStart).toHaveBeenCalledExactlyOnceWith("Good morning.", CHATTERBOX.id, { kind: "default" });
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(1);
  });

  it("voices that could not be got are said on the banner; Create then asks again itself, and says in the composer why nothing was made", async () => {
    await showVoice({ models: models([QWEN]) }, () => vi.mocked(api.voiceModelPrepare).mockRejectedValue(ENGINE_FAILED));
    const banner = screen.getByRole("alert");
    within(banner).getByText("The voice engine could not start.");
    await click(within(banner).getByRole("button", { name: "Dismiss" }));
    await type("Good morning.");
    // Not known still, and nothing being got: a press asks again.
    expect(create().disabled).toBe(false);
    await click(create());
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(2);
    within(within(composer()).getByRole("alert")).getByText("The voice engine could not start.");
    expect(api.voiceClipStart).not.toHaveBeenCalled();
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    expect(create().disabled).toBe(false);
  });

  it("nothing is got by itself for a model that does not clone, nor with a voice of the person's chosen", async () => {
    await showVoice({ models: models([{ ...KOKORO, voices: null, defaultVoice: null }]) });
    expect(api.voiceModelPrepare).not.toHaveBeenCalled();
    cleanup();
    useVoice.setState(INITIAL, true);
    await showVoice({
      models: models([QWEN]),
      prefs: { ...PREFS, defaultModelId: QWEN.id, defaultVoice: { kind: "own", voiceId: "voice-mira" } },
    });
    expect(api.voiceModelPrepare).not.toHaveBeenCalled();
    // Create sends that voice, with nothing got first: the model is loaded to speak.
    vi.mocked(api.voiceClipStart).mockResolvedValue(started("Hello."));
    await type("Hello.");
    expect(create().disabled).toBe(false);
    await click(create());
    expect(api.voiceClipStart).toHaveBeenCalledExactlyOnceWith("Hello.", QWEN.id, { kind: "own", voiceId: "voice-mira" });
    expect(api.voiceModelPrepare).not.toHaveBeenCalled();
  });

  it("a model with one voice speaks with it, whatever voice was chosen before: nothing holds Create back", async () => {
    await showVoice({ models: models([SOPRANO]) });
    act(() => useVoice.getState().setVoice({ kind: "own", voiceId: "voice-mira" }));
    vi.mocked(api.voiceClipStart).mockResolvedValue(started("Good morning."));
    await type("Good morning.");
    expect(create().disabled).toBe(false);
    expect(within(composer()).queryByText("This model can't use your voices. Pick a model that clones.")).toBeNull();
    await click(create());
    expect(api.voiceClipStart).toHaveBeenCalledExactlyOnceWith("Good morning.", SOPRANO.id, { kind: "default" });
  });

  it("is off, and says to pick a model, should none be chosen", async () => {
    await showVoice({ models: models([KOKORO]) });
    await type("Good morning.");
    act(() => useVoice.setState({ modelId: null }));
    expect(create().disabled).toBe(true);
    within(composer()).getByText("Pick a voice model first.");
    expect(describedBy(create())).toContain("Pick a voice model first.");
  });
});

describe("namedLine: the backend's rule for a character line (Task WW3, text.rs `after_name`)", () => {
  it("finds a name in any case, with spaces around it and before its colon, and the full-width colon", async () => {
    const { namedLine } = await import("./Composer");
    // The voice engine's own cases (text.rs tests).
    for (const line of ["mira: Hello there.", "MIRA:Hello there.", "   mIrA :   Hello there.  ", "\tMira:\tHello there.\r"]) {
      expect(namedLine(line, [" Mira "]), JSON.stringify(line)).toBe(" Mira ");
    }
    expect(namedLine("Dr. Who: Run!", ["Dr. Who"])).toBe("Dr. Who");
    expect(namedLine("\u00c9LODIE : Bonjour.", ["\u00c9lodie"])).toBe("\u00c9lodie");
    expect(namedLine("мира: Привет.", ["Мира"])).toBe("Мира");
    expect(namedLine("米拉：你好。", ["米拉"])).toBe("米拉");
    expect(namedLine("小明：你去哪了", ["小明"])).toBe("小明");
    expect(namedLine("Léa : où étais-tu", ["Léa"])).toBe("Léa");
    expect(namedLine("The news.\n小明 ：你好", ["小明"])).toBe("小明");
  });

  it("finds no name that does not open a line, or is not followed by a colon", async () => {
    const { namedLine } = await import("./Composer");
    expect(namedLine("She turned. Mira: Where were you?", ["Mira"])).toBeNull();
    expect(namedLine("Mira said hello.", ["Mira"])).toBeNull();
    expect(namedLine("Miranda: Hi.", ["Mira"])).toBeNull();
    expect(namedLine("Mira: Hi.", [])).toBeNull();
    // Lines are cut at a line feed only, as Rust's `lines()` cuts them.
    expect(namedLine("The news.\u2028Mira: Hi.", ["Mira"])).toBeNull();
  });
});

describe("the hint about lines that start with a voice's name", () => {
  it("shows once the person has two voices and the model clones, named after their voices", async () => {
    await showVoice({ models: models([QWEN]) });
    within(composer()).getByText(NAMES_HINT);
  });

  it("is not shown with one voice of the person's, nor with a model that does not clone", async () => {
    await showVoice({ models: models([QWEN]), voices: [VOICES[0]!] });
    expect(screen.queryByText(/Start a line with a voice's name/)).toBeNull();
    cleanup();
    useVoice.setState(INITIAL, true);
    await showVoice({ models: models([KOKORO]) });
    expect(screen.queryByText(/Start a line with a voice's name/)).toBeNull();
    expect(screen.queryByText(/read them as plain text|reads them as plain text/)).toBeNull();
  });

  it("with a model that does not clone, says such lines are read as plain text once the text has one", async () => {
    await showVoice({ models: models([KOKORO]) });
    await type("Mira: Where were you?\nTom: By the river.");
    await wait(400);
    within(composer()).getByText(PLAIN_HINT);
    // A name that is no voice of the person's is only text.
    await type("Bob: Where were you?");
    await wait(400);
    expect(screen.queryByText(/reads them as plain text/)).toBeNull();
    // Any case, after spaces, on any line; named after the voice found.
    await type("The news.\n   tom: By the river.");
    await wait(400);
    within(composer()).getByText(
      'Lines that start with a voice\'s name, like "Tom:", need a model that clones. This model reads them as plain text.',
    );
    // A space before the colon, or the full-width colon, makes a name line too (Task WW3).
    await type("The news.\nTom ：By the river.");
    await wait(400);
    within(composer()).getByText(
      'Lines that start with a voice\'s name, like "Tom:", need a model that clones. This model reads them as plain text.',
    );
  });

  it("never shows what it found before, back on a model that does not clone after one that does", async () => {
    await showVoice({ models: models([KOKORO, QWEN_READY]), prefs: { ...PREFS, defaultModelId: KOKORO.id } });
    await type("Mira: Where were you?");
    await wait(400);
    within(composer()).getByText(PLAIN_HINT);
    act(() => useVoice.getState().pickModel(QWEN_READY.id));
    expect(screen.queryByText(/reads them as plain text/)).toBeNull();
    await type("The news, read by one voice.");
    await wait(400);
    act(() => useVoice.getState().pickModel(KOKORO.id));
    // The text has no such line now: nothing found earlier shows, not even for a moment.
    expect(screen.queryByText(/reads them as plain text/)).toBeNull();
    await wait(400);
    expect(screen.queryByText(/reads them as plain text/)).toBeNull();
  });

  it("looks at the lines once typing rests, not on every key, however long the text", async () => {
    await showVoice({ models: models([KOKORO]) });
    const long = `${"The house stood at the end of the lane. ".repeat(1500)}\nMira: Where were you?`;
    expect(long.length).toBeGreaterThan(60_000);
    await type(long);
    // Typed a moment ago: not read yet.
    expect(screen.queryByText(/reads them as plain text/)).toBeNull();
    await type(`${long} `);
    expect(screen.queryByText(/reads them as plain text/)).toBeNull();
    await wait(400);
    within(composer()).getByText(PLAIN_HINT);
  });
});
