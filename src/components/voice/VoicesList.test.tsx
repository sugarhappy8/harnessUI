// The person's voices (0.3.0 Task W3): in Voice from the voice picker's *Manage voices* (and in
// Settings → Voice later, Task W4). Each voice with its length and language, *Play* (its own
// recording), *Rename* (the name's rules as it is typed) and *Delete* (asked first). What the
// backend refuses is said in the voice's row. *Make a voice from your audio* opens that dialog
// in the list's place.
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
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));

const api = await import("./api");
const { CHATTERBOX, CONSENT, models, VOICES } = await import("./testing/fixtures");
const { click, downloadListener, fakeCanvas, fakeSound, openMenu, showVoice } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

const REFUSED: ErrorInfo = { code: "storage", message: "The voices could not be saved.", nextStep: "Try again.", details: "" };

let sound: ReturnType<typeof fakeSound>;
let canvas: ReturnType<typeof fakeCanvas>;
let confirm: ReturnType<typeof vi.spyOn>;

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
  ipc.onDroppedPaths.mockResolvedValue(() => undefined);
  vi.mocked(api.voiceConsent).mockResolvedValue(CONSENT);
  vi.mocked(api.voiceVoiceReference).mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(api.voiceRenameVoice).mockImplementation(async (id, name) => ({ ...VOICES.find((v) => v.id === id)!, name }));
  vi.mocked(api.voiceDeleteVoice).mockResolvedValue(undefined);
  confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
  sound = fakeSound();
  canvas = fakeCanvas();
});
afterEach(() => {
  cleanup();
  sound.restore();
  canvas.restore();
  confirm.mockRestore();
});

const chip = () => screen.getByRole("button", { name: /^(Voice: |Pick a voice$|No voices yet$|Getting voices…$)/ });
const voicesDialog = () => screen.getByRole("dialog", { name: "Your voices" });
const list = () => within(voicesDialog()).getByRole("list", { name: "Your voices" });
const rows = () => within(list()).getAllByRole("listitem");
const row = (name: string) => rows().find((r) => r.querySelector("[data-voice-name]")?.textContent === name)!;
const type = (el: HTMLElement, value: string) =>
  act(async () => {
    fireEvent.change(el, { target: { value } });
  });
const key = (el: HTMLElement, k: string) =>
  act(async () => {
    fireEvent.keyDown(el, { key: k });
  });

/** Voice shown, and the person's voices opened from the voice picker. */
async function openVoices(saved: Parameters<typeof showVoice>[0] = {}) {
  await showVoice({ models: models([CHATTERBOX]), ...saved });
  await openMenu(chip());
  await click(screen.getByRole("menuitem", { name: "Manage voices" }));
}

describe("the person's voices", () => {
  it("open from the voice picker's Manage voices, each with its length and language", async () => {
    await openVoices();
    expect(rows().map((r) => r.querySelector("[data-voice-name]")?.textContent)).toEqual(["Mira", "Tom"]);
    expect(row("Mira").textContent).toContain("0:18 · English");
    expect(row("Tom").textContent).toContain("0:12");
  });

  it("are not offered in the voice picker while the person has none", async () => {
    await showVoice({ models: models([CHATTERBOX]), voices: [] });
    await openMenu(chip());
    expect(screen.queryByRole("menuitem", { name: "Manage voices" })).toBeNull();
    expect(screen.getByRole("menuitem", { name: "Make a voice from your audio" })).toBeTruthy();
  });

  it("Play plays the voice's own recording, and Stop stops it", async () => {
    await openVoices();
    await click(within(row("Mira")).getByRole("button", { name: "Play" }));
    expect(api.voiceVoiceReference).toHaveBeenCalledWith("voice-mira");
    expect(sound.play).toHaveBeenCalledTimes(1);
    await click(within(row("Mira")).getByRole("button", { name: "Stop" }));
    expect(sound.pause).toHaveBeenCalled();
    expect(within(row("Mira")).getByRole("button", { name: "Play" })).toBeTruthy();
  });

  it("says in the row why a recording could not be played", async () => {
    vi.mocked(api.voiceVoiceReference).mockRejectedValueOnce({
      code: "not_found",
      message: "This voice's recording can't be found.",
      nextStep: "If you changed the Voice folder in Settings, change it back. Or delete the voice and make it again.",
      details: "",
    });
    await openVoices();
    await click(within(row("Tom")).getByRole("button", { name: "Play" }));
    expect(within(row("Tom")).getByRole("alert").textContent).toContain("This voice's recording can't be found.");
  });
});

describe("renaming a voice", () => {
  it("says the rule broken as the new name is typed, and saves it with Enter", async () => {
    await openVoices();
    await click(within(row("Mira")).getByRole("button", { name: "Rename" }));
    const box = within(voicesDialog()).getByRole("textbox", { name: "New name for Mira" });
    expect((box as HTMLInputElement).value).toBe("Mira");
    await type(box, "tom");
    expect(within(voicesDialog()).getByText("You already have a voice called Tom.")).toBeTruthy();
    expect((within(voicesDialog()).getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
    await key(box, "Enter");
    expect(api.voiceRenameVoice).not.toHaveBeenCalled();
    await type(box, "Mira: reading");
    expect(within(voicesDialog()).getByText("A name can't have a colon in it.")).toBeTruthy();
    // The full-width colon too, as the backend refuses it.
    await type(box, "米拉：朗读");
    expect(within(voicesDialog()).getByText("A name can't have a colon in it.")).toBeTruthy();
    await key(box, "Enter");
    expect(api.voiceRenameVoice).not.toHaveBeenCalled();
    // Its own name in another case is no other voice's.
    await type(box, "MIRA");
    expect(within(voicesDialog()).queryByText(/already have a voice/)).toBeNull();
    await type(box, "  Mira Reading ");
    await key(box, "Enter");
    expect(api.voiceRenameVoice).toHaveBeenCalledWith("voice-mira", "Mira Reading");
    expect(within(voicesDialog()).queryByRole("textbox")).toBeNull();
    expect(row("Mira Reading")).toBeTruthy();
  });

  it("leaves the name as it was on Escape, and the list stays open", async () => {
    await openVoices();
    await click(within(row("Tom")).getByRole("button", { name: "Rename" }));
    const box = within(voicesDialog()).getByRole("textbox", { name: "New name for Tom" });
    await type(box, "Thomas");
    await key(box, "Escape");
    expect(voicesDialog()).toBeTruthy();
    expect(within(voicesDialog()).queryByRole("textbox")).toBeNull();
    expect(row("Tom")).toBeTruthy();
    expect(api.voiceRenameVoice).not.toHaveBeenCalled();
  });

  it("says in the row why a new name was refused, and keeps it to try again", async () => {
    vi.mocked(api.voiceRenameVoice).mockRejectedValueOnce(REFUSED);
    await openVoices();
    await click(within(row("Tom")).getByRole("button", { name: "Rename" }));
    await type(within(voicesDialog()).getByRole("textbox", { name: "New name for Tom" }), "Thomas");
    await click(within(voicesDialog()).getByRole("button", { name: "Save" }));
    expect(within(voicesDialog()).getByRole("alert").textContent).toContain("The voices could not be saved.");
    expect((within(voicesDialog()).getByRole("textbox", { name: "New name for Tom" }) as HTMLInputElement).value).toBe("Thomas");
  });
});

describe("deleting a voice", () => {
  it("asks first, and keeps the voice on Cancel", async () => {
    confirm.mockReturnValue(false);
    await openVoices();
    await click(within(row("Mira")).getByRole("button", { name: "Delete" }));
    expect(confirm).toHaveBeenCalledWith(
      'Delete Mira? Its recording is removed from this computer. Clips made with it stay, marked "voice deleted".',
    );
    expect(api.voiceDeleteVoice).not.toHaveBeenCalled();
    expect(rows()).toHaveLength(2);
  });

  it("removes the voice once the person says yes", async () => {
    await openVoices();
    await click(within(row("Mira")).getByRole("button", { name: "Delete" }));
    expect(api.voiceDeleteVoice).toHaveBeenCalledWith("voice-mira");
    expect(rows().map((r) => r.querySelector("[data-voice-name]")?.textContent)).toEqual(["Tom"]);
  });

  it("says in the row why a voice could not be deleted", async () => {
    vi.mocked(api.voiceDeleteVoice).mockRejectedValueOnce(REFUSED);
    await openVoices();
    await click(within(row("Tom")).getByRole("button", { name: "Delete" }));
    expect(within(row("Tom")).getByRole("alert").textContent).toContain("The voices could not be saved.");
  });

  it("a voice deleted whose recording could not be removed leaves the list, and what the backend said stays in sight (WW1 R2-34)", async () => {
    const stuck: ErrorInfo = {
      code: "storage",
      message: "The voice is deleted, but its recording could not be removed.",
      nextStep: "You can remove it from the voices folder inside the Voice folder yourself.",
      details: "",
    };
    await openVoices();
    vi.mocked(api.voiceDeleteVoice).mockRejectedValueOnce(stuck);
    vi.mocked(api.voiceVoices).mockResolvedValue(VOICES.filter((v) => v.name !== "Mira"));
    await click(within(row("Mira")).getByRole("button", { name: "Delete" }));
    expect(rows().map((r) => r.querySelector("[data-voice-name]")?.textContent)).toEqual(["Tom"]);
    const said = within(voicesDialog()).getByRole("alert");
    within(said).getByText("The voice is deleted, but its recording could not be removed.");
    within(said).getByText("You can remove it from the voices folder inside the Voice folder yourself.");
    // It is not a voice to pick any more.
    expect(useVoice.getState().voices.map((v) => v.name)).toEqual(["Tom"]);
    // Put away by hand, or by the next delete.
    await click(within(said).getByRole("button", { name: "Dismiss" }));
    expect(within(voicesDialog()).queryByRole("alert")).toBeNull();
  });

  it("the message stays in sight when the voice deleted that way was the last one (WW1 R2-34)", async () => {
    const stuck: ErrorInfo = { code: "storage", message: "The voice is deleted, but its recording could not be removed.", nextStep: "", details: "" };
    await openVoices({ voices: VOICES.filter((v) => v.name === "Tom") });
    vi.mocked(api.voiceDeleteVoice).mockRejectedValueOnce(stuck);
    vi.mocked(api.voiceVoices).mockResolvedValue([]);
    await click(within(row("Tom")).getByRole("button", { name: "Delete" }));
    expect(within(voicesDialog()).getByText("No voices yet.")).toBeTruthy();
    within(within(voicesDialog()).getByRole("alert")).getByText("The voice is deleted, but its recording could not be removed.");
  });

  it("says when no voice is left, and Make a voice opens that dialog in the list's place", async () => {
    await openVoices();
    await click(within(row("Mira")).getByRole("button", { name: "Delete" }));
    await click(within(row("Tom")).getByRole("button", { name: "Delete" }));
    expect(within(voicesDialog()).getByText("No voices yet.")).toBeTruthy();
    expect(within(voicesDialog()).getByText("Make one from a recording of your own.")).toBeTruthy();
    await click(within(voicesDialog()).getByRole("button", { name: "Make a voice from your audio" }));
    expect(screen.queryByRole("dialog", { name: "Your voices" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "Make a voice" })).toBeTruthy();
  });
});
