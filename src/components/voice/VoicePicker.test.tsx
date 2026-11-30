// The voice picker (0.3.0 Task W2, design 6.4 "Built-in voices"): a chip in the composer's
// toolbar that names the voice chosen and opens the list: the person's voices first, then the
// model's built-in voices under the model's name. With a model that does not clone the person's
// voices are greyed, with why; with a model never loaded it says it is getting the voices, and
// asks the backend to load it once. *Make a voice from your audio* is there only once its dialog
// is (Task W3 passes `onMakeVoice`).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within, type BoundFunctions, type queries } from "@testing-library/react";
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
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn() }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));

const api = await import("./api");
const { KOKORO, models, QWEN } = await import("./testing/fixtures");
const { click, downloadListener, flush, openMenu, showVoice, wait } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");
const { UiProviders } = await import("../ui/UiProviders");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

/** Qwen3-TTS loaded once, with two voices of its own. */
const QWEN_VOICES: VoiceModel = { ...QWEN, voices: ["Vivian", "Ryan"], defaultVoice: "Vivian" };

const ENGINE_FAILED: ErrorInfo = {
  code: "voice_engine_failed",
  message: "The voice engine could not start.",
  nextStep: "Try again, or pick a smaller model.",
  details: "exit status 1",
};

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
});
afterEach(cleanup);

const chip = () => screen.getByRole("button", { name: /^Voice: / });

/** What `within` gives: the queries inside one element. */
type Inside = BoundFunctions<typeof queries>;

/** The picker's list, opened from its chip. */
async function openPicker(): Promise<Inside> {
  await openMenu(chip());
  return within(screen.getByRole("menu"));
}

/** The names of the voices listed, in order. */
function listed(menu: Inside): string[] {
  return menu.getAllByRole("menuitemradio").map((i) => i.textContent ?? "");
}

describe("the voice picker", () => {
  it("lists the person's voices first, then the model's built-in voices under the model's name", async () => {
    await showVoice({ models: models([QWEN_VOICES]) });
    const menu = await openPicker();
    expect(listed(menu)).toEqual(["Mira", "Tom", "Vivian", "Ryan"]);
    expect(listed(within(menu.getByRole("group", { name: "Your voices" })))).toEqual(["Mira", "Tom"]);
    expect(listed(within(menu.getByRole("group", { name: "Qwen3-TTS 1.7B Base" })))).toEqual(["Vivian", "Ryan"]);
  });

  it("names the voice chosen on its chip and ticks it in the list; picking another changes it and closes the list", async () => {
    await showVoice({ models: models([QWEN_VOICES]) });
    // Nothing picked yet: the voice the model speaks with by itself.
    expect(chip().getAttribute("aria-label")).toBe("Voice: Vivian");
    let menu = await openPicker();
    expect(menu.getByRole("menuitemradio", { name: "Vivian" }).getAttribute("aria-checked")).toBe("true");
    expect(menu.getByRole("menuitemradio", { name: "Mira" }).getAttribute("aria-checked")).toBe("false");
    await click(menu.getByRole("menuitemradio", { name: "Mira" }));
    expect(useVoice.getState().voice).toEqual({ kind: "own", voiceId: "voice-mira" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(chip().getAttribute("aria-label")).toBe("Voice: Mira");
    menu = await openPicker();
    expect(menu.getByRole("menuitemradio", { name: "Mira" }).getAttribute("aria-checked")).toBe("true");
    await click(menu.getByRole("menuitemradio", { name: "Ryan" }));
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "Ryan" });
    expect(chip().getAttribute("aria-label")).toBe("Voice: Ryan");
  });

  it("with a model that does not clone, greys the person's voices and says why; the model's own can be picked", async () => {
    await showVoice({ models: models([KOKORO]) });
    const menu = await openPicker();
    const yours = within(menu.getByRole("group", { name: "Your voices" }));
    yours.getByText("This model can't use your voices. Pick a model that clones.");
    for (const name of ["Mira", "Tom"]) {
      expect(yours.getByRole("menuitemradio", { name }).getAttribute("aria-disabled")).toBe("true");
    }
    await click(yours.getByRole("menuitemradio", { name: "Mira" }));
    expect(useVoice.getState().voice).toEqual({ kind: "default" });
    const kokoro = within(screen.getByRole("group", { name: "Kokoro 82M" }));
    expect(listed(kokoro)).toEqual(KOKORO.voices);
    expect(kokoro.getByRole("menuitemradio", { name: "bm_george" }).getAttribute("aria-disabled")).toBeNull();
    await click(kokoro.getByRole("menuitemradio", { name: "bm_george" }));
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "bm_george" });
  });

  it("with no voice of the person's, lists only the model's", async () => {
    await showVoice({ models: models([KOKORO]), voices: [] });
    const menu = await openPicker();
    expect(menu.queryByRole("group", { name: "Your voices" })).toBeNull();
    expect(menu.queryByText("This model can't use your voices. Pick a model that clones.")).toBeNull();
    expect(listed(menu)).toEqual(KOKORO.voices);
  });

  it("with a model whose voices are not known yet, says it is getting them and has the backend load it, once", async () => {
    let answer: (m: VoiceModel) => void = () => undefined;
    vi.mocked(api.voiceModelPrepare).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await showVoice({ models: models([QWEN]) });
    // Nothing is loaded for opening Voice alone.
    expect(api.voiceModelPrepare).not.toHaveBeenCalled();
    const menu = await openPicker();
    expect(menu.getByRole("status").textContent).toBe("Getting this model's voices…");
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(QWEN.id);
    // The person's voices can be picked meanwhile: the model clones.
    expect(listed(menu)).toEqual(["Mira", "Tom"]);
    await act(async () => answer(QWEN_VOICES));
    await flush();
    expect(menu.queryByRole("status")).toBeNull();
    expect(listed(menu)).toEqual(["Mira", "Tom", "Vivian", "Ryan"]);
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(1);
  });

  it("a model with no voice of its own to name offers its own voice, and says so on the chip", async () => {
    await showVoice({ models: models([{ ...QWEN, voices: [], defaultVoice: null }]) });
    expect(chip().getAttribute("aria-label")).toBe("Voice: The model's own voice");
    const menu = await openPicker();
    const own = menu.getByRole("menuitemradio", { name: "The model's own voice" });
    expect(own.getAttribute("aria-checked")).toBe("true");
    await click(menu.getByRole("menuitemradio", { name: "Tom" }));
    await click((await openPicker()).getByRole("menuitemradio", { name: "The model's own voice" }));
    expect(useVoice.getState().voice).toEqual({ kind: "default" });
  });

  it("voices that could not be got are said in the list with Try again, which asks again", async () => {
    vi.mocked(api.voiceModelPrepare).mockRejectedValueOnce(ENGINE_FAILED);
    await showVoice({ models: models([QWEN]) });
    const menu = await openPicker();
    await flush();
    const said = menu.getByRole("alert");
    within(said).getByText("The voice engine could not start.");
    within(said).getByText("Try again, or pick a smaller model.");
    expect(menu.queryByRole("status")).toBeNull();
    vi.mocked(api.voiceModelPrepare).mockResolvedValue(QWEN_VOICES);
    await click(menu.getByRole("menuitem", { name: "Try again" }));
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(2);
    // Asked from the list, the list stays open, and the voices come into it.
    expect(listed(within(screen.getByRole("menu")))).toEqual(["Mira", "Tom", "Vivian", "Ryan"]);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("the arrow keys move through the voices, and Esc closes the list with focus back on the chip", async () => {
    await showVoice({ models: models([QWEN_VOICES]) });
    await act(async () => {
      chip().focus();
      fireEvent.keyDown(chip(), { key: "ArrowDown" });
    });
    await wait(0);
    const menu = screen.getByRole("menu");
    // Opened from the keyboard, the list has focus on its first voice.
    expect(document.activeElement?.textContent).toBe("Mira");
    // The menu moves focus a moment after the key, as Radix's menus do.
    for (const next of ["Tom", "Vivian", "Ryan"]) {
      fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
      await wait(0);
      expect(document.activeElement?.textContent).toBe(next);
    }
    fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
    await wait(0);
    expect(document.activeElement?.textContent).toBe("Vivian");
    expect(menu.contains(document.activeElement)).toBe(true);
    await act(async () => {
      fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    });
    await wait(0);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(chip());
  });
});

describe("Make a voice from your audio", () => {
  it("is not in the list until its dialog exists: nothing there to press that does nothing", async () => {
    await showVoice({ models: models([QWEN_VOICES]) });
    const menu = await openPicker();
    expect(menu.queryByText("Make a voice from your audio")).toBeNull();
    expect(menu.queryByRole("menuitem")).toBeNull();
  });

  it("is at the foot of the list once it is given what to open, and opens it", async () => {
    const { VoicePicker } = await import("./VoicePicker");
    await showVoice({ models: models([QWEN_VOICES]) });
    cleanup();
    const onMakeVoice = vi.fn();
    await act(async () => {
      render(
        <UiProviders>
          <VoicePicker onMakeVoice={onMakeVoice} />
        </UiProviders>,
      );
    });
    const menu = await openPicker();
    await click(menu.getByRole("menuitem", { name: "Make a voice from your audio" }));
    expect(onMakeVoice).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).toBeNull();
  });
});
