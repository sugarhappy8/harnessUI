// Voice's view (0.3.0 Task W1, design 6.1): the top bar, the processor note under it, the first
// run ("Get a voice model" with the suggested models) while no model is installed, the clips and
// the composer once one is (Task W2: Composer.test.tsx and the files beside it test those), Get
// models as a full view, and the banner every failure goes to.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
  pauseDownload: vi.fn<(groupId: string) => Promise<void>>(),
  resumeDownload: vi.fn<(groupId: string) => Promise<void>>(),
  cancelDownload: vi.fn<(groupId: string) => Promise<void>>(),
}));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("./api");
vi.mock("../studio/api");

const api = await import("./api");
const { clip, CLIPS, download, ENGINE, KOKORO, models, PREFS, QWEN } = await import("./testing/fixtures");
const { click, downloadListener, flush, heard, showVoice } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();
const events: { download?: (g: DownloadGroup) => void } = {};

const NO_SPACE: ErrorInfo = {
  code: "download_no_space",
  message: "There is not enough free space for this model.",
  nextStep: "Free some space, then try again.",
  details: "needs 270 MB, 120 MB free",
};

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener(events));
  ipc.pauseDownload.mockResolvedValue(undefined);
  ipc.resumeDownload.mockResolvedValue(undefined);
  ipc.cancelDownload.mockResolvedValue(undefined);
});
afterEach(cleanup);

/** The card of the suggested model called `name`. */
function card(name: string): HTMLElement {
  return screen.getByRole("article", { name });
}

describe("when Voice is first shown", () => {
  it("reads what is saved once, and follows the Voice events and the downloads", async () => {
    await showVoice();
    expect(api.voiceModels).toHaveBeenCalledTimes(1);
    expect(api.voiceVoices).toHaveBeenCalledTimes(1);
    expect(api.voicePrefs).toHaveBeenCalledTimes(1);
    expect(api.voiceEngineStatus).toHaveBeenCalledTimes(1);
    expect(api.voiceClips).toHaveBeenCalledWith(null);
    expect(api.onVoiceEngine).toHaveBeenCalledTimes(1);
    expect(api.onVoiceClip).toHaveBeenCalledTimes(1);
    expect(api.onVoiceModelsChanged).toHaveBeenCalledTimes(1);
    expect(ipc.onDownloadProgress).toHaveBeenCalledTimes(1);
  });

  it("shown again after the chat, reads the models, voices, preferences, engine and newest clips again (Task WW3, R3-26)", async () => {
    await showVoice();
    await act(async () => useStudio.getState().showChat());
    vi.mocked(api.voiceModels).mockClear();
    vi.mocked(api.voiceClips).mockClear();
    await act(async () => useStudio.getState().showVoice());
    await flush();
    expect(api.voiceModels).toHaveBeenCalledTimes(1);
    expect(api.voiceClips).toHaveBeenCalledExactlyOnceWith(null);
  });
});

describe("the top bar", () => {
  it("names the section, shows or hides the chat list, and has Get models", async () => {
    await showVoice();
    expect(screen.getByRole("heading", { level: 1, name: "Voice" })).toBeTruthy();
    const toggled = vi.fn();
    window.addEventListener("app:toggle-sidebar", toggled);
    try {
      await click(screen.getByRole("button", { name: "Show or hide the chat list" }));
      expect(toggled).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:toggle-sidebar", toggled);
    }
    expect(screen.getByRole("button", { name: "Get models" }).getAttribute("aria-pressed")).toBe("false");
  });
});

describe("with no model chosen", () => {
  it('says "Get a voice model" and shows the four suggested models as cards', async () => {
    await showVoice();
    expect(screen.getByRole("heading", { name: "Get a voice model" })).toBeTruthy();
    screen.getByText("A voice model speaks your text on this computer: free, and nothing is sent.");
    expect(screen.getAllByRole("article").map((a) => a.getAttribute("aria-label"))).toEqual([
      "Kokoro 82M",
      "Soprano 1.1 80M",
      "Qwen3-TTS 1.7B Base",
      "Chatterbox Turbo",
    ]);
    expect(screen.queryByText("Nothing made yet.")).toBeNull();
  });

  it("a card says the model's name, what it is for, its voices, languages, size and licence, with one Download", async () => {
    await showVoice();
    const kokoro = within(card("Kokoro 82M"));
    expect(kokoro.getByRole("heading", { name: "Kokoro 82M" })).toBeTruthy();
    kokoro.getByText("ggml-org/Kokoro-82M-GGUF on Hugging Face");
    kokoro.getByText("Reading aloud: 54 voices, fast on any computer");
    kokoro.getByText("54 voices");
    kokoro.getByText("English");
    kokoro.getByText("270 MB");
    expect(card("Kokoro 82M").querySelector("[data-licence='green']")?.textContent).toBe("Free for any use, including commercial");
    expect(kokoro.getAllByRole("button", { name: "Download" })).toHaveLength(1);
    // Another model's card says its own.
    const qwen = within(card("Qwen3-TTS 1.7B Base"));
    qwen.getByText("Cloning your own voices, 10 languages");
    qwen.getByText("Clones your own voices");
    qwen.getByText("10 languages");
    qwen.getByText("1.5 GB");
  });

  it("Download sends the model's catalog id, and its card then shows how far the download got", async () => {
    await showVoice();
    vi.mocked(api.voiceDownloadSuggested).mockResolvedValue("voice-group-1");
    ipc.listDownloads.mockResolvedValue([download()]);
    vi.mocked(api.voiceModels).mockResolvedValue(models([], { "kokoro-82m": { downloadGroup: "voice-group-1" } }));
    await click(within(card("Kokoro 82M")).getByRole("button", { name: "Download" }));
    expect(api.voiceDownloadSuggested).toHaveBeenCalledTimes(1);
    expect(api.voiceDownloadSuggested).toHaveBeenCalledWith("kokoro-82m");
    const kokoro = within(card("Kokoro 82M"));
    kokoro.getByText("81 MB of 270 MB · 21 s left");
    expect(kokoro.getByRole("progressbar", { name: "Downloading Kokoro 82M" }).getAttribute("aria-valuenow")).toBe("30");
    expect(kokoro.queryByRole("button", { name: "Download" })).toBeNull();
    // The other cards still offer theirs.
    expect(within(card("Soprano 1.1 80M")).getByRole("button", { name: "Download" })).toBeTruthy();
  });

  it("a download that could not start is said on the banner, and the card still offers Download", async () => {
    await showVoice();
    vi.mocked(api.voiceDownloadSuggested).mockRejectedValue(NO_SPACE);
    await click(within(card("Kokoro 82M")).getByRole("button", { name: "Download" }));
    const banner = screen.getByRole("alert");
    within(banner).getByText("There is not enough free space for this model.");
    within(banner).getByText("Free some space, then try again.");
    expect(within(card("Kokoro 82M")).getByRole("button", { name: "Download" })).toBeTruthy();
    await click(within(banner).getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("a download that could not start, started again once the problem is fixed, takes its banner away (WW1 R2-03)", async () => {
    await showVoice();
    vi.mocked(api.voiceDownloadSuggested).mockRejectedValueOnce(NO_SPACE);
    await click(within(card("Kokoro 82M")).getByRole("button", { name: "Download" }));
    within(screen.getByRole("alert")).getByText("There is not enough free space for this model.");
    vi.mocked(api.voiceDownloadSuggested).mockResolvedValue("voice-group-1");
    ipc.listDownloads.mockResolvedValue([download()]);
    vi.mocked(api.voiceModels).mockResolvedValue(models([], { "kokoro-82m": { downloadGroup: "voice-group-1" } }));
    await click(within(card("Kokoro 82M")).getByRole("button", { name: "Download" }));
    expect(within(card("Kokoro 82M")).getByRole("progressbar", { name: "Downloading Kokoro 82M" })).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("a download started keeps a banner about something else (WW1 R2-03)", async () => {
    await showVoice();
    const other: ErrorInfo = { code: "internal", message: "The clips could not be read.", nextStep: "", details: "" };
    act(() => useVoice.getState().fail(other));
    vi.mocked(api.voiceDownloadSuggested).mockResolvedValue("voice-group-1");
    await click(within(card("Kokoro 82M")).getByRole("button", { name: "Download" }));
    within(screen.getByRole("alert")).getByText("The clips could not be read.");
  });

  it("opened by Read aloud in a chat with no voice model, says why over the first run and over Get models (0.3.0 W4)", async () => {
    useStudio.getState().showChat();
    useVoice.getState().explainGetModels("Get a voice model to read replies aloud.");
    await showVoice({ models: models([]) });
    const firstRun = screen.getByRole("heading", { name: "Get a voice model" }).closest("section")!;
    const why = within(firstRun).getByText("Get a voice model to read replies aloud.");
    // Plain words, not the accent a link is drawn in (0.3.0 VP2): it is not something to press.
    expect(why.className).not.toMatch(/text-accent/);
    expect(why.className).toMatch(/\btext-fg\b/);
    // A little room under the line above it (Task FW1: at 720x480 it sat tight under it).
    expect(why.className).toMatch(/\bmt-1\b/);
    await click(screen.getByRole("button", { name: "Get models" }));
    within(screen.getByRole("region", { name: "Get models" })).getByText("Get a voice model to read replies aloud.");
  });

  it("lets go of why Read aloud opened it once Voice is left: opened again, it says nothing of reading aloud (0.3.0 VP2)", async () => {
    useStudio.getState().showChat();
    useVoice.getState().explainGetModels("Get a voice model to read replies aloud.");
    await showVoice({ models: models([]) });
    screen.getByText("Get a voice model to read replies aloud.");
    await act(async () => useStudio.getState().showChat());
    await act(async () => useStudio.getState().showVoice());
    await flush();
    expect(screen.queryByText("Get a voice model to read replies aloud.")).toBeNull();
  });

  it("opened by anything but Read aloud, says nothing of reading aloud, even with a reason left from before (0.3.0 VP2)", async () => {
    useStudio.getState().showChat();
    // Left from before (asked while Voice was shown, never let go): not this opening's reason.
    useVoice.setState({ getModelsWhy: "Get a voice model to read replies aloud." });
    await showVoice({ models: models([]) });
    expect(screen.queryByText("Get a voice model to read replies aloud.")).toBeNull();
    await click(screen.getByRole("button", { name: "Get models" }));
    expect(screen.queryByText("Get a voice model to read replies aloud.")).toBeNull();
  });

  it("says nothing of reading aloud once a model is chosen, nor when opened for itself", async () => {
    await showVoice({ models: models([]) });
    expect(screen.queryByText("Get a voice model to read replies aloud.")).toBeNull();
    cleanup();
    useVoice.setState({ ...INITIAL, getModelsWhy: "Get a voice model to read replies aloud." }, true);
    await showVoice({ models: models([KOKORO]) });
    await click(screen.getByRole("button", { name: "Get models" }));
    expect(screen.queryByText("Get a voice model to read replies aloud.")).toBeNull();
  });

  it("has no text box and no Create: there is nothing to speak with yet", async () => {
    await showVoice();
    expect(screen.queryByRole("textbox", { name: "Text to speak" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Create" })).toBeNull();
    expect(screen.queryByRole("region", { name: "Make a clip" })).toBeNull();
  });
});

describe("with clips made and no model left (WW1 R2-01)", () => {
  /** The strip that says to get a model, over the clips. */
  function strip(): HTMLElement {
    return screen.getByRole("region", { name: "Get a voice model" });
  }

  it("keeps every clip, under a short strip that says to get a model, with no composer and no suggested models", async () => {
    await showVoice({ models: models([]), clips: CLIPS.slice(1) });
    const clips = screen.getByRole("region", { name: "Clips" });
    expect(within(clips).getAllByRole("article").map((a) => a.getAttribute("data-voice-clip"))).toEqual(["clip-3", "clip-2", "clip-1"]);
    within(strip()).getByText("Your clips stay here. To make new ones, get a voice model.");
    // The strip sits over the clips, and the first run's cards are not drawn.
    expect(strip().compareDocumentPosition(clips) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.queryByRole("article", { name: "Kokoro 82M" })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Text to speak" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Create" })).toBeNull();
    // A clip can still be saved, copied and deleted; Make again would fill a composer that is not there.
    const done = within(screen.getByRole("article", { name: "Chapter one. The house stood at the end of the lane." }));
    expect(done.getByRole("button", { name: "Save as…" })).toBeTruthy();
    expect(done.getByRole("button", { name: "Copy text" })).toBeTruthy();
    expect(done.getByRole("button", { name: "Delete" })).toBeTruthy();
    expect(done.queryByRole("button", { name: "Make again" })).toBeNull();
  });

  it("the strip's button opens Get models", async () => {
    await showVoice({ models: models([]), clips: CLIPS.slice(1) });
    await click(within(strip()).getByRole("button", { name: "Choose a model" }));
    expect(screen.getByRole("region", { name: "Get models" })).toBeTruthy();
  });

  it("with only an older page of clips, still shows the clips' Show older, not the first run", async () => {
    await showVoice({ models: models([]), clips: [], next: "cursor-30" });
    expect(strip()).toBeTruthy();
    expect(within(screen.getByRole("region", { name: "Clips" })).getByRole("button", { name: "Show older" })).toBeTruthy();
    expect(screen.queryByText("Nothing made yet.")).toBeNull();
    expect(screen.queryByRole("article", { name: "Kokoro 82M" })).toBeNull();
  });

  it("deleting the only model keeps the clips it made in sight", async () => {
    await showVoice({ models: models([KOKORO]), clips: CLIPS.slice(1) });
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models([]));
    await act(async () => useVoice.getState().deleteModel(KOKORO.id));
    await flush();
    expect(within(screen.getByRole("region", { name: "Clips" })).getAllByRole("article")).toHaveLength(3);
    expect(strip()).toBeTruthy();
    expect(screen.queryByRole("textbox", { name: "Text to speak" })).toBeNull();
  });

  it("the last clip deleted with no model brings the first run back", async () => {
    await showVoice({ models: models([]), clips: [clip({ id: "only" })] });
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "removed" });
    await act(async () => useVoice.getState().deleteClip("only"));
    await flush();
    expect(screen.queryByRole("region", { name: "Clips" })).toBeNull();
    expect(screen.getAllByRole("article").map((a) => a.getAttribute("aria-label"))).toContain("Kokoro 82M");
  });

  it("says why it was opened, when Read aloud opened it", async () => {
    useStudio.getState().showChat();
    useVoice.getState().explainGetModels("Get a voice model to read replies aloud.");
    await showVoice({ models: models([]), clips: CLIPS.slice(1) });
    within(strip()).getByText("Get a voice model to read replies aloud.");
  });
});

describe("a suggested model's download", () => {
  /** Voice on its first run, with Kokoro's download running as `group`. */
  async function downloading(group = download()) {
    ipc.listDownloads.mockResolvedValue([group]);
    await showVoice({ models: models([], { "kokoro-82m": { downloadGroup: group.id } }) });
  }

  it("found running when Voice opens shows on its card, with Pause and Cancel named for the model", async () => {
    await downloading();
    const kokoro = within(card("Kokoro 82M"));
    kokoro.getByText("81 MB of 270 MB · 21 s left");
    await click(kokoro.getByRole("button", { name: "Pause downloading Kokoro 82M" }));
    expect(ipc.pauseDownload).toHaveBeenCalledWith("voice-group-1");
    await click(kokoro.getByRole("button", { name: "Cancel downloading Kokoro 82M" }));
    expect(ipc.cancelDownload).toHaveBeenCalledWith("voice-group-1");
  });

  it("follows download-progress: further on, paused with Resume, stopped with why", async () => {
    await downloading();
    const kokoro = within(card("Kokoro 82M"));
    await act(async () => events.download!(download({ bytesDone: 135_000_000 })));
    kokoro.getByText("135 MB of 270 MB · 15 s left");
    await act(async () => events.download!(download({ status: "paused", bytesPerSecond: null })));
    kokoro.getByText("81 MB of 270 MB · Paused");
    expect(kokoro.queryByRole("button", { name: "Pause downloading Kokoro 82M" })).toBeNull();
    await click(kokoro.getByRole("button", { name: "Resume downloading Kokoro 82M" }));
    expect(ipc.resumeDownload).toHaveBeenCalledWith("voice-group-1");
    await act(async () => events.download!(download({ status: "error", bytesPerSecond: null, error: NO_SPACE })));
    kokoro.getByText("81 MB of 270 MB · Stopped");
    kokoro.getByText("There is not enough free space for this model. Free some space, then try again.");
    expect(kokoro.getByRole("button", { name: "Resume downloading Kokoro 82M" })).toBeTruthy();
  });

  it("cancelled, its card offers Download again", async () => {
    await downloading();
    vi.mocked(api.voiceModels).mockResolvedValue(models());
    await act(async () => events.download!(download({ status: "cancelled" })));
    await flush();
    const kokoro = within(card("Kokoro 82M"));
    expect(kokoro.queryByRole("progressbar")).toBeNull();
    expect(kokoro.getByRole("button", { name: "Download" })).toBeTruthy();
  });

  it("done on the first run, its model is chosen: the composer takes the first run's place, with the cursor in the text box", async () => {
    await downloading();
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await act(async () => events.download!(download({ status: "done", bytesDone: 270_000_000 })));
    await flush();
    expect(screen.queryByRole("heading", { name: "Get a voice model" })).toBeNull();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    // The first model used becomes the default, so reading aloud in a chat has a model too.
    expect(api.voiceSetPrefs).toHaveBeenCalledWith({ defaultModelId: KOKORO.id });
    screen.getByText("Nothing made yet.");
    await act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Text to speak" }));
  });

  it("done on the first run, Get models' card for it says it is in use, with no Use it for what has happened already", async () => {
    await downloading();
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await act(async () => events.download!(download({ status: "done", bytesDone: 270_000_000 })));
    await flush();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    await click(screen.getByRole("button", { name: "Get models" }));
    const kokoro = within(card("Kokoro 82M"));
    kokoro.getByText("In use");
    expect(kokoro.queryByText("Ready")).toBeNull();
    expect(kokoro.queryByRole("button", { name: "Use it" })).toBeNull();
    expect(kokoro.queryByRole("button", { name: "Download" })).toBeNull();
  });

  it("back at Voice after a model finished installing meanwhile, that model is chosen and the first run is over", async () => {
    await showVoice();
    expect(screen.getByRole("heading", { name: "Get a voice model" })).toBeTruthy();
    await act(async () => useStudio.getState().showChat());
    // Its download ended while the chat was shown, and its event was missed.
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await act(async () => useStudio.getState().showVoice());
    await flush();
    expect(screen.queryByRole("heading", { name: "Get a voice model" })).toBeNull();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    expect(screen.getByRole("button", { name: "Model: Kokoro 82M" })).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Text to speak" })).toBeTruthy();
  });

  it("done while another model is chosen, says Ready with Use it, which picks it and puts the cursor in the text box", async () => {
    const group = download({ id: "voice-group-2", label: "Qwen3-TTS 1.7B Base", voiceModelId: QWEN.id });
    ipc.listDownloads.mockResolvedValue([group]);
    await showVoice({
      models: models([KOKORO], { "qwen3-tts-1.7b-base": { downloadGroup: group.id } }),
      prefs: { ...PREFS, defaultModelId: KOKORO.id },
    });
    await click(screen.getByRole("button", { name: "Get models" }));
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, QWEN]));
    await act(async () => events.download!({ ...group, status: "done", bytesDone: group.bytesTotal }));
    await flush();
    // Nothing was chosen for the person: Kokoro still speaks.
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    const qwen = within(card("Qwen3-TTS 1.7B Base"));
    qwen.getByText("Ready");
    const focused = vi.fn();
    window.addEventListener("app:focus-voice-text", focused);
    try {
      await click(qwen.getByRole("button", { name: "Use it" }));
      await act(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())));
      expect(focused).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:focus-voice-text", focused);
    }
    expect(useVoice.getState()).toMatchObject({ modelId: QWEN.id, getModelsOpen: false });
    expect(screen.getByRole("button", { name: "Model: Qwen3-TTS 1.7B Base" })).toBeTruthy();
  });
});

describe("with a model chosen", () => {
  it("shows the layout of the section: nothing made yet, and the text box", async () => {
    await showVoice({ models: models([KOKORO]) });
    expect(screen.queryByRole("heading", { name: "Get a voice model" })).toBeNull();
    expect(screen.queryByRole("article")).toBeNull();
    within(screen.getByRole("region", { name: "Clips" })).getByText("Nothing made yet.");
    const box = screen.getByRole("textbox", { name: "Text to speak" }) as HTMLTextAreaElement;
    expect(box.placeholder).toBe("Type what the voice should say…");
    fireEvent.change(box, { target: { value: "Good morning." } });
    expect(box.value).toBe("Good morning.");
    expect(useVoice.getState().text).toBe("Good morning.");
  });

  it("keeps the composer out of the scrolling list, beside it, so it never covers the last clip (0.3.0 VP2)", async () => {
    await showVoice({ models: models([KOKORO, QWEN]), clips: CLIPS });
    const clips = screen.getByRole("region", { name: "Clips" });
    const scroller = clips.closest(".overflow-y-auto");
    expect(scroller, "the clips scroll").not.toBeNull();
    const composer = screen.getByRole("textbox", { name: "Text to speak" }).closest("[data-voice-composer]");
    expect(composer).not.toBeNull();
    expect(scroller!.contains(composer)).toBe(false);
    // A sibling of the scrolling list: the list ends where the composer starts.
    const beside = [...scroller!.parentElement!.children];
    expect(beside.indexOf(scroller!)).toBeGreaterThanOrEqual(0);
    expect(beside.some((el) => el !== scroller && el.contains(composer))).toBe(true);
    expect(scroller!.compareDocumentPosition(composer!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("app:focus-voice-text puts the cursor in the text box", async () => {
    await showVoice({ models: models([KOKORO]) });
    const box = screen.getByRole("textbox", { name: "Text to speak" });
    expect(document.activeElement).not.toBe(box);
    act(() => {
      window.dispatchEvent(new Event("app:focus-voice-text"));
    });
    expect(document.activeElement).toBe(box);
  });

  it("clips already made are listed by their first line, newest first, and nothing says none were made", async () => {
    await showVoice({ models: models([KOKORO, QWEN]), clips: CLIPS });
    expect(screen.queryByText("Nothing made yet.")).toBeNull();
    const clips = within(screen.getByRole("region", { name: "Clips" }));
    expect(clips.getAllByRole("heading").map((h) => h.textContent)).toEqual([
      "Mira: Where were you?",
      "Chapter one. The house stood at the end of the lane.",
      "Bob: This line has no voice of its own.",
      "A long story that could not be finished.",
    ]);
    // A clip the backend reports while Voice is open joins them at the top.
    await act(async () =>
      heard.clip!({ ...CLIPS[1]!, id: "clip-9", seq: 1, firstLine: "One more.", createdAt: "2026-11-30T10:00:00Z" }),
    );
    expect(clips.getAllByRole("heading")[0]?.textContent).toBe("One more.");
  });
});

describe("a model that clones and was never loaded", () => {
  it("has its voices got once by Voice itself: shown again after the chat, Voice does not ask again", async () => {
    await showVoice({ models: models([QWEN]) }, () => vi.mocked(api.voiceModelPrepare).mockRejectedValue(NO_SPACE));
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(QWEN.id);
    within(screen.getByRole("alert")).getByText("There is not enough free space for this model.");
    await act(async () => useStudio.getState().showChat());
    await act(async () => useStudio.getState().showVoice());
    await flush();
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(1);
  });

  it("chosen for the person while the chat is shown, is loaded only once Voice is shown", async () => {
    await showVoice();
    await act(async () => useStudio.getState().showChat());
    vi.mocked(api.voiceModels).mockResolvedValue(models([QWEN]));
    await act(async () => heard.modelsChanged!());
    await flush();
    expect(useVoice.getState().modelId).toBe(QWEN.id);
    // Nothing starts the voice engine behind the chat.
    expect(api.voiceModelPrepare).not.toHaveBeenCalled();
    await act(async () => useStudio.getState().showVoice());
    await flush();
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(QWEN.id);
  });
});

describe("the processor note", () => {
  it("is one line under the top bar, in the design's words, while the engine runs on the processor", async () => {
    await showVoice({
      models: models([KOKORO]),
      engine: { state: "ready", modelId: KOKORO.id, onProcessor: true, note: "chatFillsCard", error: null, behindClip: false },
    });
    const note = screen.getByRole("status");
    expect(note.textContent).toBe(
      "Voice runs on the processor because the chat model fills the graphics memory, so it is slower.",
    );
    // After the top bar, before the page.
    const bar = screen.getByRole("banner");
    expect(bar.compareDocumentPosition(note) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(note.compareDocumentPosition(screen.getByRole("main")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await act(async () => heard.engine!({ state: "ready", modelId: KOKORO.id, onProcessor: true, note: "studioWorking", error: null, behindClip: false }));
    expect(screen.getByRole("status").textContent).toBe("Voice runs on the processor while Studio is working.");
    await act(async () => heard.engine!({ state: "ready", modelId: KOKORO.id, onProcessor: true, note: "cardFailed", error: null, behindClip: false }));
    expect(screen.getByRole("status").textContent).toBe(
      "Voice could not start on the graphics card, so it runs on the processor.",
    );
  });

  it("is not shown on the graphics card, nor once the engine has stopped", async () => {
    await showVoice({ models: models([KOKORO]), engine: { ...ENGINE, state: "ready", modelId: KOKORO.id } });
    expect(screen.queryByRole("status")).toBeNull();
    await act(async () => heard.engine!({ state: "ready", modelId: KOKORO.id, onProcessor: true, note: "studioWorking", error: null, behindClip: false }));
    expect(screen.getByRole("status")).toBeTruthy();
    await act(async () => heard.engine!(ENGINE));
    expect(screen.queryByRole("status")).toBeNull();
  });
});

describe("failures", () => {
  it("a first read that fails is said on a banner with Try again, which reads again and shows Voice", async () => {
    await showVoice({}, () => vi.mocked(api.voiceModels).mockRejectedValueOnce(NO_SPACE));
    const banner = screen.getByRole("alert");
    within(banner).getByText("There is not enough free space for this model.");
    expect(screen.queryByRole("heading", { name: "Get a voice model" })).toBeNull();
    await click(within(banner).getByRole("button", { name: "Try again" }));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("heading", { name: "Get a voice model" })).toBeTruthy();
  });

  it("an engine that failed says why on a banner, which goes when the engine runs again", async () => {
    await showVoice({ models: models([KOKORO]) });
    const failed: ErrorInfo = {
      code: "voice_engine_failed",
      message: "The voice engine could not start.",
      nextStep: "Try again, or pick a smaller model.",
      details: "exit status 1",
    };
    await act(async () => heard.engine!({ state: "failed", modelId: KOKORO.id, onProcessor: false, note: null, error: failed, behindClip: false }));
    const banner = screen.getByRole("alert");
    within(banner).getByText("The voice engine could not start.");
    within(banner).getByText("Try again, or pick a smaller model.");
    await act(async () => heard.engine!({ state: "ready", modelId: KOKORO.id, onProcessor: false, note: null, error: null, behindClip: false }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("an engine failure dismissed stays away while the engine has not changed: Get models opened and closed, Voice shown again (WW1 R1-2)", async () => {
    await showVoice({ models: models([KOKORO]) });
    const failed: ErrorInfo = { code: "voice_engine_failed", message: "The voice engine could not start.", nextStep: "", details: "" };
    const status = { state: "failed", modelId: KOKORO.id, onProcessor: false, note: null, behindClip: false, error: failed } as const;
    await act(async () => heard.engine!({ ...status }));
    await click(within(screen.getByRole("alert")).getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("alert")).toBeNull();
    await click(screen.getByRole("button", { name: "Get models" }));
    expect(screen.getByRole("region", { name: "Get models" })).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    await click(screen.getByRole("button", { name: "Get models" }));
    expect(screen.queryByRole("region", { name: "Get models" })).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    // Shown again after the chat, Voice reads the engine again: the same failure, already put away.
    vi.mocked(api.voiceEngineStatus).mockResolvedValue({ ...status });
    await act(async () => useStudio.getState().showChat());
    await act(async () => useStudio.getState().showVoice());
    await flush();
    expect(api.voiceEngineStatus).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("alert")).toBeNull();
    // The engine started again and failed again: that failure is said.
    await act(async () => heard.engine!({ state: "starting", modelId: KOKORO.id, onProcessor: false, note: null, behindClip: false, error: null }));
    await act(async () => heard.engine!({ ...status }));
    within(screen.getByRole("alert")).getByText("The voice engine could not start.");
  });
});

describe("Get models", () => {
  it("is a full view with the suggested models: no clips, no text box; pressed again or Back, it goes", async () => {
    await showVoice({ models: models([KOKORO]) });
    const button = screen.getByRole("button", { name: "Get models" });
    await click(button);
    expect(button.getAttribute("aria-pressed")).toBe("true");
    const view = within(screen.getByRole("region", { name: "Get models" }));
    view.getByText("Voice models that run on this computer: free, and private.");
    expect(view.getByRole("heading", { name: "Suggested" })).toBeTruthy();
    expect(view.getAllByRole("article")).toHaveLength(4);
    expect(screen.queryByRole("textbox", { name: "Text to speak" })).toBeNull();
    expect(screen.queryByText("Nothing made yet.")).toBeNull();
    await click(view.getByRole("button", { name: "Back" }));
    expect(screen.queryByRole("region", { name: "Get models" })).toBeNull();
    screen.getByText("Nothing made yet.");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Get models" }));
    // Pressed twice, it opens and closes.
    await click(screen.getByRole("button", { name: "Get models" }));
    await click(screen.getByRole("button", { name: "Get models" }));
    expect(screen.queryByRole("region", { name: "Get models" })).toBeNull();
  });

  it("an installed model's card says Installed, with Use it in place of Download", async () => {
    await showVoice({ models: models([KOKORO, QWEN]), prefs: { ...PREFS, defaultModelId: KOKORO.id } });
    await click(screen.getByRole("button", { name: "Get models" }));
    const qwen = within(card("Qwen3-TTS 1.7B Base"));
    qwen.getByText("Installed");
    expect(qwen.queryByRole("button", { name: "Download" })).toBeNull();
    await click(qwen.getByRole("button", { name: "Use it" }));
    expect(useVoice.getState()).toMatchObject({ modelId: QWEN.id, getModelsOpen: false });
    // A default model is set already: it stays.
    expect(api.voiceSetPrefs).not.toHaveBeenCalled();
    screen.getByText("Nothing made yet.");
  });

  it("the card of the model in use says In use, with no Use it", async () => {
    await showVoice({ models: models([KOKORO, QWEN]), prefs: { ...PREFS, defaultModelId: KOKORO.id } });
    await click(screen.getByRole("button", { name: "Get models" }));
    const kokoro = within(card("Kokoro 82M"));
    kokoro.getByText("In use");
    expect(kokoro.queryByText("Installed")).toBeNull();
    expect(kokoro.queryByRole("button", { name: "Use it" })).toBeNull();
    // Another model is chosen: the card says Installed again, with Use it.
    await click(within(card("Qwen3-TTS 1.7B Base")).getByRole("button", { name: "Use it" }));
    await click(screen.getByRole("button", { name: "Get models" }));
    within(card("Kokoro 82M")).getByText("Installed");
    expect(within(card("Kokoro 82M")).getByRole("button", { name: "Use it" })).toBeTruthy();
    within(card("Qwen3-TTS 1.7B Base")).getByText("In use");
  });
});
