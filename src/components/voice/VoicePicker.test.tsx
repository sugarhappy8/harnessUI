// The voice picker (0.3.0 Task W2, design 6.4 "Built-in voices"): a chip in the composer's
// toolbar that names the voice chosen and opens the list: the person's voices first, then the
// model's built-in voices under the model's name. With a model that does not clone the person's
// voices are greyed, with why; with a model never loaded it says it is getting the voices, and
// asks the backend to load it once. *Make a voice from your audio* is there only once its dialog
// is (Task W3 passes `onMakeVoice`, and *Manage voices* with it: VoicesList.test.tsx). The
// models differ in their own voices, and the picker with them: many named voices; one named
// "default", shown as "Default voice"; none, with cloning (only the person's voices, and no
// default to pick); one, without cloning (nothing to pick).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within, type BoundFunctions, type queries } from "@testing-library/react";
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
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));

const api = await import("./api");
const { CHATTERBOX, KOKORO, KOKORO_VOICE_NAMES, kokoroName, models, QWEN, QWEN_READY, SOPRANO } = await import("./testing/fixtures");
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

/** The picker's chip: named "Voice: Mira" with a voice chosen; "Pick a voice" with none chosen
 *  that the model can use; "No voices yet" while there is none to pick; "Getting voices…" while
 *  a model that clones is loaded for the first time. */
const chip = () => screen.getByRole("button", { name: /^(Voice: |Pick a voice$|No voices yet$|Getting voices…$)/ });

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
    expect(listed(kokoro)).toEqual(KOKORO_VOICE_NAMES);
    expect(kokoro.getByRole("menuitemradio", { name: kokoroName("bm_george") }).getAttribute("aria-disabled")).toBeNull();
    await click(kokoro.getByRole("menuitemradio", { name: kokoroName("bm_george") }));
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "bm_george" });
  });

  it("with no voice of the person's, lists only the model's", async () => {
    await showVoice({ models: models([KOKORO]), voices: [] });
    const menu = await openPicker();
    expect(menu.queryByRole("group", { name: "Your voices" })).toBeNull();
    expect(menu.queryByText("This model can't use your voices. Pick a model that clones.")).toBeNull();
    expect(listed(menu)).toEqual(KOKORO_VOICE_NAMES);
  });

  it("with a model whose voices are not known yet, says it is getting them and has the backend load it, once", async () => {
    let answer: (m: VoiceModel) => void = () => undefined;
    await showVoice({ models: models([{ ...KOKORO, voices: null, defaultVoice: null }]) });
    vi.mocked(api.voiceModelPrepare).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    // Nothing is loaded for opening Voice alone: a model that does not clone has a voice of its own.
    expect(api.voiceModelPrepare).not.toHaveBeenCalled();
    expect(chip().getAttribute("aria-label")).toBe("Voice: Default voice");
    const menu = await openPicker();
    expect(menu.getByRole("status").textContent).toBe("Getting this model's voices…");
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(KOKORO.id);
    await act(async () => answer(KOKORO));
    await flush();
    expect(menu.queryByRole("status")).toBeNull();
    expect(listed(within(menu.getByRole("group", { name: "Kokoro 82M" })))).toEqual(KOKORO_VOICE_NAMES);
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(1);
    // (Behind the open list, the chip is out of a screen reader's sight: read from the page.)
    expect(document.querySelector("[data-voice-picker]")?.getAttribute("aria-label")).toBe(`Voice: ${kokoroName("af_heart")}`);
  });

  it("with a model that clones and was never loaded, says on its chip that its voices are being got; the person's can be picked meanwhile", async () => {
    let answer: (m: VoiceModel) => void = () => undefined;
    await showVoice({ models: models([QWEN]) }, () =>
      vi.mocked(api.voiceModelPrepare).mockImplementation(() => new Promise((resolve) => (answer = resolve))),
    );
    // Not "Default voice": it may have none of its own.
    expect(chip().getAttribute("aria-label")).toBe("Getting voices…");
    expect(chip().textContent).toBe("Getting voices…");
    const menu = await openPicker();
    expect(menu.getByRole("status").textContent).toBe("Getting this model's voices…");
    expect(listed(menu)).toEqual(["Mira", "Tom"]);
    // The list's ask and the view's are one.
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(QWEN.id);
    await click(menu.getByRole("menuitemradio", { name: "Mira" }));
    expect(chip().getAttribute("aria-label")).toBe("Voice: Mira");
    await act(async () => answer(QWEN_VOICES));
    await flush();
    expect(chip().getAttribute("aria-label")).toBe("Voice: Mira");
    expect(listed(await openPicker())).toEqual(["Mira", "Tom", "Vivian", "Ryan"]);
  });

  it("voices that could not be got are said in the list with Try again, which asks again", async () => {
    await showVoice({ models: models([{ ...KOKORO, voices: null, defaultVoice: null }]) });
    vi.mocked(api.voiceModelPrepare).mockRejectedValueOnce(ENGINE_FAILED);
    const menu = await openPicker();
    await flush();
    const said = menu.getByRole("alert");
    within(said).getByText("The voice engine could not start.");
    within(said).getByText("Try again, or pick a smaller model.");
    expect(menu.queryByRole("status")).toBeNull();
    // In the list only: the section's banner does not say it too.
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    vi.mocked(api.voiceModelPrepare).mockResolvedValue(KOKORO);
    await click(menu.getByRole("menuitem", { name: "Try again" }));
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(2);
    // Asked from the list, the list stays open, and the voices come into it.
    expect(listed(within(screen.getByRole("menu")))).toEqual(["Mira", "Tom", ...KOKORO_VOICE_NAMES]);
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

describe("a model's own voices, as the engine has them", () => {
  it("one voice named default (it clones too) is shown as Default voice, never as the raw word", async () => {
    await showVoice({ models: models([CHATTERBOX]) });
    expect(chip().getAttribute("aria-label")).toBe("Voice: Default voice");
    expect(chip().textContent).toBe("Default voice");
    const menu = await openPicker();
    expect(listed(menu)).toEqual(["Mira", "Tom", "Default voice"]);
    expect(menu.getByRole("menuitemradio", { name: "Default voice" }).getAttribute("aria-checked")).toBe("true");
    await click(menu.getByRole("menuitemradio", { name: "Tom" }));
    expect(chip().getAttribute("aria-label")).toBe("Voice: Tom");
    await click((await openPicker()).getByRole("menuitemradio", { name: "Default voice" }));
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "default" });
    expect(chip().getAttribute("aria-label")).toBe("Voice: Default voice");
  });

  it("none, with cloning: only the person's voices are listed, with no default to pick, and the chip says to pick one", async () => {
    await showVoice({ models: models([QWEN_READY]) });
    expect(chip().getAttribute("aria-label")).toBe("Pick a voice");
    expect(chip().textContent).toBe("Pick a voice");
    const menu = await openPicker();
    expect(listed(menu)).toEqual(["Mira", "Tom"]);
    expect(menu.getAllByRole("menuitemradio").every((i) => i.getAttribute("aria-checked") === "false")).toBe(true);
    expect(menu.queryByRole("group", { name: "Qwen3-TTS 1.7B Base" })).toBeNull();
    expect(menu.queryByText("Default voice")).toBeNull();
    await click(menu.getByRole("menuitemradio", { name: "Mira" }));
    expect(chip().getAttribute("aria-label")).toBe("Voice: Mira");
  });

  it("none, with cloning, and no voice of the person's either: one line says what the model needs, and the way to make one is under it", async () => {
    await showVoice({ models: models([QWEN_READY]), voices: [] });
    // Not "Pick a voice": there is none to pick.
    expect(chip().getAttribute("aria-label")).toBe("No voices yet");
    expect(chip().textContent).toBe("No voices yet");
    const menu = await openPicker();
    menu.getByText("This model has no voices of its own. Make a voice from your audio to use it.");
    expect(menu.queryByRole("menuitemradio")).toBeNull();
    // The one way out it names is there; with no voice of the person's, nothing to manage.
    expect(menu.getAllByRole("menuitem").map((i) => i.textContent)).toEqual(["Make a voice from your audio"]);
    // Drawn without that dialog, the line points at nothing that is not there.
    cleanup();
    const { VoicePicker } = await import("./VoicePicker");
    await act(async () => {
      render(
        <UiProviders>
          <VoicePicker />
        </UiProviders>,
      );
    });
    const alone = await openPicker();
    alone.getByText("This model has no voices of its own. It needs a voice made from your audio.");
    expect(alone.queryByRole("menuitem")).toBeNull();
  });

  it("one voice, without cloning: there is nothing to pick, so the picker says One voice and is no menu", async () => {
    await showVoice({ models: models([SOPRANO]) });
    expect(screen.queryByRole("button", { name: /^Voice: / })).toBeNull();
    const picker = document.querySelector<HTMLElement>("[data-voice-picker]")!;
    expect(picker.tagName).not.toBe("BUTTON");
    expect(picker.textContent).toBe("Voice: One voice");
    expect(picker.hasAttribute("aria-haspopup")).toBe(false);
    await openMenu(picker);
    await click(picker);
    expect(screen.queryByRole("menu")).toBeNull();
    // The person's voices are not offered greyed either: this model has one voice.
    expect(screen.queryByText("This model can't use your voices. Pick a model that clones.")).toBeNull();
  });
});

describe("Make a voice from your audio", () => {
  it("is in Voice's list, and opens Make a voice (Task W3); drawn without that dialog, the list has no such entry", async () => {
    await showVoice({ models: models([QWEN_VOICES]) });
    const menu = await openPicker();
    await click(menu.getByRole("menuitem", { name: "Make a voice from your audio" }));
    expect(screen.queryByRole("menu")).toBeNull();
    expect(screen.getByRole("dialog", { name: "Make a voice" })).toBeTruthy();
    // [1.1.0 V5] The key that chose the row, still held, presses nothing in the dialog (it would ask
    // for a file again and again).
    await waitFor(() => expect(fireEvent.keyDown(document.activeElement!, { key: "Enter", repeat: true })).toBe(false));
    // Without what to open, nothing there to press that does nothing.
    cleanup();
    const { VoicePicker } = await import("./VoicePicker");
    await act(async () => {
      render(
        <UiProviders>
          <VoicePicker />
        </UiProviders>,
      );
    });
    const alone = await openPicker();
    expect(alone.queryByText("Make a voice from your audio")).toBeNull();
    expect(alone.queryByRole("menuitem")).toBeNull();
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

  it("is what the one line points at, for a model with no voices of its own and a person with none", async () => {
    const { VoicePicker } = await import("./VoicePicker");
    await showVoice({ models: models([QWEN_READY]), voices: [] });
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
    menu.getByText("This model has no voices of its own. Make a voice from your audio to use it.");
    expect(menu.queryByText(/It needs a voice made from your audio/)).toBeNull();
    await click(menu.getByRole("menuitem", { name: "Make a voice from your audio" }));
    expect(onMakeVoice).toHaveBeenCalledTimes(1);
  });
});
