// Settings → Voice (0.3.0 Task W4, design 6.7): the default voice model and voice, *Read replies
// aloud* (off), the read-aloud speed, *Keep the voice engine loaded*, *Run voice on*, and the
// folder Voice keeps its clips and voices in; the processor note while Voice runs there (design
// 6.2); and *Manage voices* with the person's voices (Task W3's list). Opening the page reads
// what is saved and sends nothing; each change sends one patch of its own fields through
// `voice_set_prefs`, and a refusal is said in plain words beside its control.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { DownloadGroup } from "../../lib/types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(async () => []),
  onDownloadProgress: vi.fn(async () => () => undefined),
}));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("../voice/api");
vi.mock("../studio/api");
const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => dialog);

const api = await import("../voice/api");
const { CHATTERBOX, ENGINE, KOKORO, KOKORO_VOICE_NAMES, kokoroName, models, PREFS, QWEN, QWEN_READY, SOPRANO, VOICES } = await import("../voice/testing/fixtures");
const { answers, click, flush } = await import("../voice/testing/voice");
const { useConnect } = await import("../../store/connect");
const { useVoice } = await import("../../store/voice");
const { UiProviders } = await import("../ui/UiProviders");
const { VoiceSettings } = await import("./VoiceSettings");

// jsdom has none of what Radix Select measures and captures with.
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.setPointerCapture ??= () => {};
Element.prototype.releasePointerCapture ??= () => {};
Element.prototype.scrollIntoView ??= () => {};

const INITIAL = useVoice.getState();
const SAVED = { ...PREFS, defaultModelId: KOKORO.id };

beforeEach(() => {
  vi.clearAllMocks();
  useVoice.setState(INITIAL, true);
  useConnect.setState({ status: null });
});
afterEach(cleanup);

async function shown(saved: Parameters<typeof answers>[0] = {}) {
  answers({ models: models([KOKORO, CHATTERBOX, QWEN]), prefs: SAVED, ...saved });
  await act(async () => {
    render(
      <UiProviders>
        <VoiceSettings />
      </UiProviders>,
    );
  });
  await flush();
}

/** Opens a Radix select and picks `option`. */
async function choose(name: string, option: string) {
  await act(async () => {
    fireEvent.pointerDown(screen.getByRole("combobox", { name }), { button: 0, ctrlKey: false, pointerType: "mouse" });
  });
  await click(screen.getByRole("option", { name: option }));
}

function options(name: string): string[] {
  fireEvent.pointerDown(screen.getByRole("combobox", { name }), { button: 0, ctrlKey: false, pointerType: "mouse" });
  const all = screen.getAllByRole("option").map((o) => o.textContent ?? "");
  fireEvent.keyDown(screen.getByRole("listbox"), { key: "Escape" });
  return all;
}

const before = (a: HTMLElement, b: HTMLElement) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;

describe("Settings → Voice", () => {
  it("reads what Voice has saved when it opens, and sends nothing", async () => {
    await shown();
    expect(api.voicePrefs).toHaveBeenCalledTimes(1);
    expect(api.voiceModels).toHaveBeenCalledTimes(1);
    expect(api.voiceSetPrefs).not.toHaveBeenCalled();
    expect(api.voiceSpeak).not.toHaveBeenCalled();
  });

  it("shows design 6.7's controls in its order, as saved, with Keep voice ready under Advanced", async () => {
    await shown();
    const model = screen.getByRole("combobox", { name: "Default voice model" });
    expect(model.textContent).toContain("Kokoro 82M");
    // Kokoro's default voice, by its name.
    const voice = screen.getByRole("combobox", { name: "Default voice" });
    expect(voice.textContent).toContain(kokoroName("af_heart"));
    const readAloud = screen.getByRole("switch", { name: "Read replies aloud" });
    expect(readAloud.getAttribute("aria-checked")).toBe("false");
    const speed = screen.getByRole("group", { name: "Read-aloud speed" });
    expect(within(speed).getAllByRole("button").map((b) => b.textContent)).toEqual(["0.75×", "1×", "1.25×", "1.5×"]);
    expect(within(speed).getByRole("button", { name: "1×" }).getAttribute("aria-pressed")).toBe("true");
    const runOn = screen.getByRole("radiogroup", { name: "Where voice runs" });
    const auto = within(runOn).getByRole("radio", { name: /Automatic/ });
    expect(auto.getAttribute("aria-checked")).toBe("true");
    const adv = document.querySelector<HTMLDetailsElement>("details[data-advanced]")!;
    expect(adv).not.toBeNull();
    expect(adv.open).toBe(false);
    adv.open = true;
    const keep = within(adv).getByRole("combobox", { name: "Keep voice ready" });
    expect(keep.textContent).toContain("5 minutes");
    const folder = screen.getByText("harnessUI/voice in your home folder");
    const order = [model, voice, readAloud, speed, auto, keep, folder];
    for (let i = 1; i < order.length; i++) expect(before(order[i - 1]!, order[i]!), `${i}`).toBe(true);
  });

  it("names the speed chips by the visible words above them (0.3.0 VP2)", async () => {
    await shown();
    // A screen reader hears the same words a sighted person reads: the group is
    // named by the label on the page, not by a second copy of it.
    const speed = screen.getByRole("group", { name: "Read-aloud speed" });
    const by = speed.getAttribute("aria-labelledby");
    expect(by).toBeTruthy();
    const label = document.getElementById(by!);
    expect(label?.textContent).toBe("Read-aloud speed");
    expect(before(label!, speed)).toBe(true);
    expect(speed.hasAttribute("aria-label")).toBe(false);
  });

  it("sends each change on its own, once", async () => {
    await shown();
    await click(screen.getByRole("switch", { name: "Read replies aloud" }));
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ readAloud: true });
    expect(screen.getByRole("switch", { name: "Read replies aloud" }).getAttribute("aria-checked")).toBe("true");
    await click(screen.getByRole("button", { name: "1.25×" }));
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ readSpeed: 1.25 });
    document.querySelector<HTMLDetailsElement>("details[data-advanced]")!.open = true;
    await choose("Keep voice ready", "Until the app quits");
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ keepLoadedMinutes: 0 });
    await click(screen.getByRole("radio", { name: /Processor only/ }));
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ runOn: "processor" });
    expect(api.voiceSetPrefs).toHaveBeenCalledTimes(4);
  });

  // [0.5.0 A8.2 / 0.6.5 B16.3] *How long a pause ends my turn*: the Talk panel's wait after you stop talking, as chips.
  describe("how long a pause ends my turn", () => {
    const group = () => screen.getByRole("group", { name: "How long a pause ends my turn" });
    const chip = (name: string) => within(group()).getByRole("button", { name });

    it("saves the pause choice", async () => {
      await shown();
      await click(chip("Long"));
      expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ talkPause: "long" });
      expect(chip("Long").getAttribute("aria-pressed")).toBe("true");
      await click(chip("Short"));
      expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ talkPause: "short" });
      expect(chip("Short").getAttribute("aria-pressed")).toBe("true");
      await click(chip("Normal"));
      expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ talkPause: "normal" });
      expect(api.voiceSetPrefs).toHaveBeenCalledTimes(3);
    });

    it("offers Short, Normal and Long, with Normal chosen until it is changed, and says what they do", async () => {
      await shown();
      expect(within(group()).getAllByRole("button").map((b) => b.textContent)).toEqual(["Short", "Normal", "Long"]);
      expect(chip("Normal").getAttribute("aria-pressed")).toBe("true");
      expect(chip("Short").getAttribute("aria-pressed")).toBe("false");
      expect(chip("Long").getAttribute("aria-pressed")).toBe("false");
      const hint = screen.getByText("Short sends sooner; Long waits for you to think.");
      expect(group().parentElement?.getAttribute("aria-describedby")).toBe(hint.id);
    });

    it("shows the choice that is saved", async () => {
      await shown({ prefs: { ...SAVED, talkPause: "long" } });
      expect(chip("Long").getAttribute("aria-pressed")).toBe("true");
      expect(chip("Normal").getAttribute("aria-pressed")).toBe("false");
    });

    it("sits with Talk's own heading, between the read-aloud speed and the voice engine", async () => {
      await shown();
      const heading = screen.getByRole("heading", { name: "Talk" });
      expect(screen.getByRole("region", { name: "Talk" }).contains(group())).toBe(true);
      const order = [
        screen.getByRole("group", { name: "Read-aloud speed" }),
        heading,
        group(),
        screen.getByRole("radiogroup", { name: "Where voice runs" }),
      ];
      for (let i = 1; i < order.length; i++) expect(before(order[i - 1]!, order[i]!), `${i}`).toBe(true);
    });

    it("is there with no voice model, since it is a setting and not a model", async () => {
      await shown({ models: models([]), prefs: PREFS });
      expect(chip("Normal").getAttribute("aria-pressed")).toBe("true");
      await click(chip("Short"));
      expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ talkPause: "short" });
    });

    it("says a refusal beside the pause, and keeps the choice that is saved", async () => {
      await shown();
      vi.mocked(api.voiceSetPrefs).mockRejectedValueOnce({
        code: "voice_settings_newer",
        message: "These settings were saved by a newer harnessUI.",
        nextStep: "Update the app to change them.",
        details: "",
      });
      await click(chip("Long"));
      const alert = screen.getByRole("alert");
      expect(alert.textContent).toBe("These settings were saved by a newer harnessUI. Update the app to change them.");
      expect(group().parentElement!.contains(alert)).toBe(true);
      expect(chip("Normal").getAttribute("aria-pressed")).toBe("true");
      expect(chip("Long").getAttribute("aria-pressed")).toBe("false");
      // The next change clears it.
      await click(chip("Short"));
      expect(screen.queryByRole("alert")).toBeNull();
    });
  });

  it("offers the engine's times from a minute to an hour, and until the app quits", async () => {
    await shown();
    document.querySelector<HTMLDetailsElement>("details[data-advanced]")!.open = true;
    expect(options("Keep voice ready")).toEqual([
      "1 minute",
      "5 minutes",
      "10 minutes",
      "15 minutes",
      "30 minutes",
      "1 hour",
      "Until the app quits",
    ]);
  });

  it("lists the model's own voices for the default voice; with a model that clones, the person's voices too", async () => {
    await shown();
    // Kokoro: its own voices, and none of the person's (it does not clone).
    expect(options("Default voice")).toEqual(KOKORO_VOICE_NAMES);
    await choose("Default voice", kokoroName("af_bella"));
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ defaultVoice: { kind: "builtIn", name: "af_bella" } });
    cleanup();
    // Chatterbox: the person's voices, then its one voice called "default".
    await shown({ prefs: { ...SAVED, defaultModelId: CHATTERBOX.id } });
    expect(options("Default voice")).toEqual(["Mira", "Tom", "Default voice"]);
    await choose("Default voice", "Mira");
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ defaultVoice: { kind: "own", voiceId: VOICES[0]!.id } });
  });

  it("another default model is one change: a built-in voice it lacks goes back to its default voice with it", async () => {
    await shown({ prefs: { ...SAVED, defaultVoice: { kind: "builtIn", name: "af_bella" } } });
    await choose("Default voice model", "Chatterbox Turbo");
    expect(api.voiceSetPrefs).toHaveBeenCalledTimes(1);
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ defaultModelId: CHATTERBOX.id, defaultVoice: { kind: "default" } });
  });

  it("another default model that can use the voice chosen keeps it", async () => {
    await shown({ prefs: { ...SAVED, defaultModelId: CHATTERBOX.id, defaultVoice: { kind: "own", voiceId: VOICES[0]!.id } } });
    await choose("Default voice model", "Qwen3-TTS 1.7B Base");
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ defaultModelId: QWEN.id });
  });

  it("with a model of one voice says so in place of a list; with one that needs the person's voice and none made, says what it needs", async () => {
    await shown({ models: models([SOPRANO]), prefs: { ...SAVED, defaultModelId: SOPRANO.id } });
    expect(screen.queryByRole("combobox", { name: "Default voice" })).toBeNull();
    screen.getByText("One voice");
    cleanup();
    await shown({ models: models([QWEN_READY]), voices: [], prefs: { ...SAVED, defaultModelId: QWEN.id } });
    expect(screen.queryByRole("combobox", { name: "Default voice" })).toBeNull();
    screen.getByText("This model has no voices of its own. It needs a voice made from your audio.");
  });

  it("says a refusal beside its control in plain words, and the control keeps what is saved", async () => {
    await shown();
    vi.mocked(api.voiceSetPrefs).mockRejectedValueOnce({
      code: "bad_request",
      message: "Choose a speed from 0.75× to 1.5×.",
      nextStep: "",
      details: "",
    });
    await click(screen.getByRole("button", { name: "1.5×" }));
    const speed = screen.getByRole("group", { name: "Read-aloud speed" });
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toBe("Choose a speed from 0.75× to 1.5×.");
    // Beside the speed, not at the top of the page.
    expect(speed.parentElement!.contains(alert)).toBe(true);
    expect(within(speed).getByRole("button", { name: "1×" }).getAttribute("aria-pressed")).toBe("true");
    // The next change clears it.
    await click(screen.getByRole("button", { name: "1.25×" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("says why Voice runs on the processor, while it does", async () => {
    await shown({ engine: { ...ENGINE, state: "ready", modelId: KOKORO.id, onProcessor: true, note: "studioWorking" } });
    screen.getByText("Voice runs on the processor while Studio is working.");
    cleanup();
    await shown();
    expect(screen.queryByText("Voice runs on the processor while Studio is working.")).toBeNull();
  });

  it("changes the folder for new clips and voices, says those made before keep their files in the old folder, and goes back to the default", async () => {
    await shown();
    dialog.open.mockResolvedValue("/home/me/Voice clips");
    await click(screen.getByRole("button", { name: "Change…" }));
    expect(dialog.open).toHaveBeenCalledWith({ directory: true, multiple: false });
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ folder: "/home/me/Voice clips" });
    screen.getByText("/home/me/Voice clips");
    screen.getByText(
      "New clips and voices go to the new folder. Those made before keep their files in the old one: they work again only when you change the folder back, and deleting one leaves its file there until the app starts with that Voice folder again.",
    );
    await click(screen.getByRole("button", { name: "Use the default folder" }));
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ folder: null });
    screen.getByText("harnessUI/voice in your home folder");
    expect(screen.queryByRole("button", { name: "Use the default folder" })).toBeNull();
    // The folder dialog closed without a folder: nothing is sent.
    dialog.open.mockResolvedValue(null);
    await click(screen.getByRole("button", { name: "Change…" }));
    expect(api.voiceSetPrefs).toHaveBeenCalledTimes(2);
  });

  it("after Use the default folder, the keyboard is on Change… and the note is said in a polite live region there before it (Task WW3, R3-18)", async () => {
    await shown({ prefs: { ...SAVED, folder: "/home/me/Voice clips" } });
    const live = screen.getByRole("region", { name: "Folder" }).querySelector<HTMLElement>('[aria-live="polite"]');
    expect(live).not.toBeNull();
    expect(live!.textContent).toBe("");
    const useDefault = screen.getByRole("button", { name: "Use the default folder" });
    useDefault.focus();
    await click(useDefault);
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ folder: null });
    expect(screen.queryByRole("button", { name: "Use the default folder" })).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Change…" }));
    expect(live!.textContent).toBe(
      "New clips and voices go to the new folder. Those made before keep their files in the old one: they work again only when you change the folder back, and deleting one leaves its file there until the app starts with that Voice folder again.",
    );
  });

  it("with no voice model, says so and offers Get models, which opens Voice there", async () => {
    const opened = vi.fn();
    window.addEventListener("app:open-voice", opened);
    await shown({ models: models([]), prefs: PREFS });
    screen.getByText("No voice model yet.");
    expect(screen.queryByRole("combobox", { name: "Default voice model" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Default voice" })).toBeNull();
    await click(screen.getByRole("button", { name: "Get models" }));
    expect((opened.mock.calls[0]![0] as CustomEvent).detail).toBe("models");
    window.removeEventListener("app:open-voice", opened);
  });

  it("Manage voices shows the person's voices here, with Make a voice", async () => {
    const opened = vi.fn();
    window.addEventListener("app:open-voice", opened);
    await shown();
    screen.getByText("2 voices");
    const manage = screen.getByRole("button", { name: "Manage voices" });
    expect(manage.getAttribute("aria-expanded")).toBe("false");
    await click(manage);
    expect(manage.getAttribute("aria-expanded")).toBe("true");
    const list = screen.getByRole("list", { name: "Your voices" });
    within(list).getByText("Mira");
    within(list).getByText("Tom");
    await click(screen.getByRole("button", { name: "Make a voice from your audio" }));
    expect(opened).toHaveBeenCalledTimes(1);
    expect(useVoice.getState().makeVoiceOpen).toBe(true);
    window.removeEventListener("app:open-voice", opened);
  });

  it("Read aloud on lists paired computers this one uses and saves readOn (0.7.0 CN3)", async () => {
    const deskId = "a1".repeat(32);
    useConnect.setState({
      status: {
        sharing: false,
        name: "Laptop",
        allowRemoteLoad: false,
        autoStopMinutes: 1440,
        keepAwake: false,
        state: "off",
        devices: [
          {
            id: deskId,
            name: "Desk PC",
            pairedAt: "2026-12-15T10:00:00Z",
            canUseMine: false,
            iUseTheirs: true,
            link: { state: "connected", route: "lan", loading: false, busyHere: false, queue: 0 },
          },
        ],
        usingNow: [],
        firstNoticeSeen: true,
        relay: { kind: "off", state: "off" },
      },
    });
    await shown();
    expect(options("Read aloud on")).toEqual(["This computer", "Desk PC"]);
    await choose("Read aloud on", "Desk PC");
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ readOn: deskId });
    await choose("Read aloud on", "This computer");
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ readOn: null });
  });

  it("Microphone picker orders physical mics first, tags loopback sources, and saves locally without voiceSetPrefs", async () => {
    const { VOICE_MIC_STORAGE_KEY, saveVoiceMicId } = await import("../../lib/dictate/devices");
    const enumerateDevices = vi.fn(async () => [
      { kind: "audioinput", deviceId: "loop-1", groupId: "g-loop", label: "Stereo Mix" },
      { kind: "audioinput", deviceId: "usb-1", groupId: "g-usb", label: "Blue Yeti Microphone" },
    ]);
    const originalMedia = navigator.mediaDevices;
    Object.defineProperty(navigator, "mediaDevices", {
      value: { enumerateDevices, addEventListener: vi.fn(), removeEventListener: vi.fn() },
      configurable: true,
    });
    saveVoiceMicId(null);
    try {
      await shown();
      await flush();
      expect(options("Microphone")).toEqual([
        "Automatic (physical microphone)",
        "Blue Yeti Microphone",
        "Stereo Mix (System audio)",
      ]);
      await choose("Microphone", "Blue Yeti Microphone");
      expect(localStorage.getItem(VOICE_MIC_STORAGE_KEY)).toBe("usb-1");
      expect(api.voiceSetPrefs).not.toHaveBeenCalled();
    } finally {
      saveVoiceMicId(null);
      Object.defineProperty(navigator, "mediaDevices", { value: originalMedia, configurable: true });
    }
  });
});
