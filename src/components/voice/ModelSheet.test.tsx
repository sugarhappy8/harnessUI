// The model chip and its sheet (0.3.0 Task W2): the chip in the composer's toolbar names the
// model Voice speaks with and opens the sheet, which lists the installed voice models with what
// each does and its size, a Delete on each (asked first, through the app's confirm box), and
// *Get more models*. Picking one goes through the store's `pickModel`. Task W5 adds *Add a model
// file* to its foot, as Studio's sheet has it.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, within, type BoundFunctions, type queries } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import type { VoiceModel } from "./types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
}));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("./api");
vi.mock("../studio/api");
const dialog = vi.hoisted(() => ({ save: vi.fn(), open: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => dialog);
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));

const api = await import("./api");
const { KOKORO, models, PREFS, QWEN } = await import("./testing/fixtures");
const { click, downloadListener, showVoice, wait } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { FOCUS_RING } = await import("../ui/styles");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

/** Soprano, installed from a search and loaded once: one voice, with no name. */
const SOPRANO: VoiceModel = {
  id: "repo:0123456789abcdef",
  name: "Soprano 1.1 80M",
  family: "soprano",
  familyName: "Soprano",
  clones: false,
  tried: true,
  voices: [],
  defaultVoice: null,
  languages: ["en"],
  sizeBytes: 145_742_432,
  source: "search",
};

const IN_USE: ErrorInfo = {
  code: "voice_engine_failed",
  message: "This model is speaking a clip.",
  nextStep: "Wait for the clip, or cancel it, then delete the model.",
  details: "",
};

let confirm: ReturnType<typeof vi.spyOn>;

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
  confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
});
afterEach(() => {
  cleanup();
  confirm.mockRestore();
});

const chip = () => screen.getByRole("button", { name: /^Model: / });

/** What `within` gives: the queries inside one element. */
type Inside = BoundFunctions<typeof queries>;

/** The sheet, opened from the chip. */
async function openSheet(): Promise<Inside> {
  await click(chip());
  return within(await screen.findByRole("dialog", { name: "Voice models" }));
}

/** The row of the model called `name`. */
function row(sheet: Inside, name: string): HTMLElement {
  return sheet.getAllByRole("listitem").find((li) => li.textContent?.startsWith(name))!;
}

describe("the model chip", () => {
  it("names the model Voice speaks with, and opens the sheet; pressed again, it closes it", async () => {
    await showVoice({ models: models([KOKORO, QWEN]) });
    expect(chip().getAttribute("aria-label")).toBe("Model: Kokoro 82M");
    expect(chip().getAttribute("aria-expanded")).toBe("false");
    await click(chip());
    expect(chip().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("dialog", { name: "Voice models" })).toBeTruthy();
    await click(chip());
    expect(screen.queryByRole("dialog", { name: "Voice models" })).toBeNull();
  });
});

describe("the model sheet", () => {
  it("lists the installed models with what each does and its size, the one chosen marked", async () => {
    await showVoice({ models: models([KOKORO, QWEN, SOPRANO]) });
    const sheet = await openSheet();
    expect(sheet.getAllByRole("listitem")).toHaveLength(3);
    const kokoro = within(row(sheet, "Kokoro 82M"));
    kokoro.getByText("7 voices · English");
    kokoro.getByText("270 MB");
    const qwen = within(row(sheet, "Qwen3-TTS 1.7B Base"));
    qwen.getByText("Clones voices · 10 languages");
    qwen.getByText("1.5 GB");
    const soprano = within(row(sheet, "Soprano 1.1 80M"));
    soprano.getByText("One voice · English");
    soprano.getByText("146 MB");
    expect(kokoro.getByRole("button", { name: /^Kokoro 82M/ }).getAttribute("aria-current")).toBe("true");
    expect(qwen.getByRole("button", { name: /^Qwen3-TTS 1.7B Base/ }).getAttribute("aria-current")).toBeNull();
    // Where they run, as Studio's sheet says it.
    sheet.getByText("On this computer");
    sheet.getByText("free · private · nothing is sent");
  });

  it("a model never loaded, which does not clone, says it has built-in voices", async () => {
    await showVoice({ models: models([{ ...KOKORO, voices: null, defaultVoice: null, languages: [] }]) });
    const sheet = await openSheet();
    within(row(sheet, "Kokoro 82M")).getByText("Built-in voices");
  });

  it("picking a model makes it the one Voice speaks with, closes the sheet and gives focus back to the chip", async () => {
    await showVoice({ models: models([KOKORO, QWEN]), prefs: { ...PREFS, defaultModelId: KOKORO.id } });
    vi.mocked(api.voiceModelPrepare).mockResolvedValue({ ...QWEN, voices: [], defaultVoice: null });
    const sheet = await openSheet();
    await click(within(row(sheet, "Qwen3-TTS 1.7B Base")).getByRole("button", { name: /^Qwen3-TTS 1.7B Base/ }));
    expect(useVoice.getState().modelId).toBe(QWEN.id);
    expect(screen.queryByRole("dialog", { name: "Voice models" })).toBeNull();
    expect(chip().getAttribute("aria-label")).toBe("Model: Qwen3-TTS 1.7B Base");
    // Focus goes back a moment after the sheet has gone, as Radix gives it back.
    await wait(0);
    expect(document.activeElement).toBe(chip());
    // Choosing a model whose voices are not known yet loads it once, so they are (design 6.2).
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(QWEN.id);
    // One whose voices are known is not loaded for being picked.
    await click(within(row(await openSheet(), "Kokoro 82M")).getByRole("button", { name: /^Kokoro 82M/ }));
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(1);
  });

  it("a model picked that could not be loaded for its voices is said on the banner, and stays picked", async () => {
    await showVoice({ models: models([KOKORO, QWEN]), prefs: { ...PREFS, defaultModelId: KOKORO.id } });
    vi.mocked(api.voiceModelPrepare).mockRejectedValue(IN_USE);
    const sheet = await openSheet();
    await click(within(row(sheet, "Qwen3-TTS 1.7B Base")).getByRole("button", { name: /^Qwen3-TTS 1.7B Base/ }));
    within(screen.getByRole("alert")).getByText("This model is speaking a clip.");
    expect(useVoice.getState().modelId).toBe(QWEN.id);
  });

  it("Delete asks first, and deletes only on OK; the model then leaves the list", async () => {
    await showVoice({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    const sheet = await openSheet();
    confirm.mockReturnValue(false);
    await click(sheet.getByRole("button", { name: "Delete Qwen3-TTS 1.7B Base" }));
    expect(confirm).toHaveBeenCalledExactlyOnceWith(
      "Delete Qwen3-TTS 1.7B Base? The files the app downloaded or copied for it are removed. Clips made with it stay.",
    );
    expect(api.voiceModelDelete).not.toHaveBeenCalled();
    confirm.mockReturnValue(true);
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await click(sheet.getByRole("button", { name: "Delete Qwen3-TTS 1.7B Base" }));
    expect(api.voiceModelDelete).toHaveBeenCalledExactlyOnceWith(QWEN.id);
    expect(sheet.getAllByRole("listitem")).toHaveLength(1);
    expect(sheet.queryByRole("button", { name: "Delete Qwen3-TTS 1.7B Base" })).toBeNull();
  });

  it("a late focus change after deletion cannot close a newly opened sheet", async () => {
    await showVoice({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    const sheet = await openSheet();
    // Hold the frame until Voice has been closed and opened again, as can happen between tests.
    const pending: FrameRequestCallback[] = [];
    const frame = vi.spyOn(window, "requestAnimationFrame").mockImplementation((cb) => pending.push(cb));
    try {
      await click(sheet.getByRole("button", { name: "Delete Qwen3-TTS 1.7B Base" }));
      expect(api.voiceModelDelete).toHaveBeenCalledExactlyOnceWith(QWEN.id);
    } finally {
      frame.mockRestore();
    }
    cleanup();
    await showVoice({ models: models([KOKORO, QWEN]) });
    const reopened = await openSheet();
    const pick = reopened.getByRole("button", { name: /^Kokoro 82M/ });
    expect(document.activeElement).toBe(pick);
    await act(async () => {
      for (const callback of pending) callback(performance.now());
    });
    expect(screen.queryByRole("dialog", { name: "Voice models" })).not.toBeNull();
    expect(document.activeElement).toBe(pick);
  });

  it("waits for the answer of a confirm box that answers later, as the app's does", async () => {
    await showVoice({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    let answer!: (ok: boolean) => void;
    confirm.mockReturnValue(new Promise<boolean>((resolve) => (answer = resolve)) as unknown as boolean);
    const sheet = await openSheet();
    const remove = sheet.getByRole<HTMLButtonElement>("button", { name: "Delete Qwen3-TTS 1.7B Base" });
    await click(remove);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(remove.disabled).toBe(true);
    expect(api.voiceModelDelete).not.toHaveBeenCalled();
    await act(async () => answer(false));
    expect(remove.disabled).toBe(false);
    expect(api.voiceModelDelete).not.toHaveBeenCalled();
  });

  it("a delete the backend refuses is said in the sheet, and the model stays listed", async () => {
    await showVoice({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voiceModelDelete).mockRejectedValue(IN_USE);
    const sheet = await openSheet();
    await click(sheet.getByRole("button", { name: "Delete Qwen3-TTS 1.7B Base" }));
    const said = sheet.getByRole("alert");
    within(said).getByText("This model is speaking a clip.");
    within(said).getByText("Wait for the clip, or cancel it, then delete the model.");
    expect(sheet.getAllByRole("listitem")).toHaveLength(2);
  });

  it("deleting the model chosen moves Voice to the next one; deleting the last brings the first run back, with no text box", async () => {
    await showVoice({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models([QWEN]));
    await click((await openSheet()).getByRole("button", { name: "Delete Kokoro 82M" }));
    expect(chip().getAttribute("aria-label")).toBe("Model: Qwen3-TTS 1.7B Base");
    vi.mocked(api.voiceModels).mockResolvedValue(models());
    const sheet = screen.queryByRole("dialog", { name: "Voice models" }) ? within(screen.getByRole("dialog", { name: "Voice models" })) : await openSheet();
    await click(sheet.getByRole("button", { name: "Delete Qwen3-TTS 1.7B Base" }));
    expect(screen.getByRole("heading", { name: "Get a voice model" })).toBeTruthy();
    expect(screen.queryByRole("textbox", { name: "Text to speak" })).toBeNull();
    expect(screen.queryByRole("dialog", { name: "Voice models" })).toBeNull();
  });

  it("after a delete, focus goes to the next model, else the one before (WW1 R2-04)", async () => {
    await showVoice({ models: models([KOKORO, QWEN, SOPRANO]) });
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, SOPRANO]));
    let sheet = await openSheet();
    await click(sheet.getByRole("button", { name: "Delete Qwen3-TTS 1.7B Base" }));
    await wait(20);
    sheet = within(screen.getByRole("dialog", { name: "Voice models" }));
    expect(document.activeElement).toBe(sheet.getByRole("button", { name: /^Soprano 1.1 80M/ }));
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await click(sheet.getByRole("button", { name: "Delete Soprano 1.1 80M" }));
    await wait(20);
    expect(document.activeElement).toBe(sheet.getByRole("button", { name: /^Kokoro 82M/ }));
  });

  it("after the last model is deleted the sheet goes with the composer, and focus goes to Get models (WW1 R2-04)", async () => {
    await showVoice({ models: models([KOKORO]) });
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models());
    await click((await openSheet()).getByRole("button", { name: "Delete Kokoro 82M" }));
    await wait(20);
    expect(screen.queryByRole("dialog", { name: "Voice models" })).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Get models" }));
  });

  // Task WW4 (P-9): the heading took the keyboard's focus with no mark, so a keyboard user could
  // not see where it was.
  it("puts the focus on the sheet's heading, with the app's focus ring, when no row next to the deleted one is left (Task WW4, P-9)", async () => {
    await showVoice({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    // Qwen3-TTS went too meanwhile, and Soprano came: no row next to Kokoro is left.
    vi.mocked(api.voiceModels).mockResolvedValue(models([SOPRANO]));
    const sheet = await openSheet();
    await click(sheet.getByRole("button", { name: "Delete Kokoro 82M" }));
    await wait(20);
    const heading = within(screen.getByRole("dialog", { name: "Voice models" })).getByRole("heading", { name: "On this computer" });
    expect(document.activeElement).toBe(heading);
    for (const token of FOCUS_RING.split(" ")) expect(heading.classList.contains(token), token).toBe(true);
  });

  it("Get more models closes the sheet and opens Get models", async () => {
    await showVoice({ models: models([KOKORO]) });
    const sheet = await openSheet();
    await click(sheet.getByRole("button", { name: "Get more models" }));
    expect(screen.queryByRole("dialog", { name: "Voice models" })).toBeNull();
    expect(screen.getByRole("region", { name: "Get models" })).toBeTruthy();
  });

  it("Add a model file closes the sheet and opens the app's file chooser for a voice model's files (Task W5)", async () => {
    dialog.open.mockResolvedValue(null);
    await showVoice({ models: models([KOKORO]) });
    const sheet = await openSheet();
    await click(sheet.getByRole("button", { name: "Add a model file" }));
    expect(screen.queryByRole("dialog", { name: "Voice models" })).toBeNull();
    expect(dialog.open).toHaveBeenCalledTimes(1);
    expect(JSON.stringify(dialog.open.mock.calls[0]![0])).toContain('"gguf"');
  });

  it("opens with focus on the model chosen; the arrow keys move through the models, and Esc closes it with focus back on the chip", async () => {
    await showVoice({ models: models([KOKORO, QWEN, SOPRANO]) });
    const sheet = await openSheet();
    const pick = (name: RegExp) => sheet.getByRole("button", { name });
    expect(document.activeElement).toBe(pick(/^Kokoro 82M/));
    await act(async () => {
      fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    });
    expect(document.activeElement).toBe(pick(/^Qwen3-TTS 1.7B Base/));
    await act(async () => {
      fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
      fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    });
    expect(document.activeElement).toBe(pick(/^Soprano 1.1 80M/));
    await act(async () => {
      fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
    });
    expect(document.activeElement).toBe(pick(/^Qwen3-TTS 1.7B Base/));
    await act(async () => {
      fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    });
    await wait(0);
    expect(screen.queryByRole("dialog", { name: "Voice models" })).toBeNull();
    expect(document.activeElement).toBe(chip());
  });
});
