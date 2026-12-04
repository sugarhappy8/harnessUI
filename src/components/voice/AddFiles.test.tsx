// *Add a model file* in Voice (0.3.0 Task W5, design 6.3), opened from Get models and from the
// model sheet's foot, as Studio's is: the app's file chooser opens at once, for one or two .gguf
// files (with one, the app looks beside it for the other half); what was found is shown with the
// verdict; files outside the models folder ask "Copy into the models folder" or "Use it where it
// is"; *Add* adds the model, and *Use it* picks it. Files that cannot run say why and offer other
// files, never *Add*.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, within } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import type { VoiceModel } from "./types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
  hubTokenStatus: vi.fn<() => Promise<{ saved: boolean; account: string | null }>>(),
}));
const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("./api");
vi.mock("../studio/api");
vi.mock("@tauri-apps/plugin-dialog", () => dialog);

const api = await import("./api");
const { inspection, KOKORO, models } = await import("./testing/fixtures");
const { click, downloadListener, flush, showVoice } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

const BACKBONE = "/home/me/Downloads/kokoro/Kokoro-82M-F32.gguf";
const MMPROJ = "/home/me/Downloads/kokoro/mmproj-Kokoro-82M-F16.gguf";

/** The model the two files make once added. */
const ADDED: VoiceModel = { ...KOKORO, id: "local:fedcba9876543210", name: "Kokoro 82M F32", voices: null, defaultVoice: null, source: "import" };

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
  ipc.hubTokenStatus.mockResolvedValue({ saved: false, account: null });
  dialog.open.mockResolvedValue(null);
});
afterEach(cleanup);

/** Voice shown with an installed model (`installed`), then *Add a model file* pressed in Get
 *  models, with the chooser answering `chosen`. */
async function addFrom(chosen: string[] | string | null, installed: VoiceModel[] = [KOKORO]) {
  dialog.open.mockResolvedValueOnce(chosen);
  await showVoice({ models: models(installed) });
  await click(screen.getByRole("button", { name: "Get models" }));
  await click(within(screen.getByRole("region", { name: "Get models" })).getByRole("button", { name: "Add a model file" }));
  await flush();
}

const box = () => within(screen.getByRole("dialog", { name: "Add a model file" }));

describe("Add a model file", () => {
  it("opens the app's file chooser at once, for one or two .gguf files; closed without a file, the dialog closes too", async () => {
    await addFrom(null);
    expect(dialog.open).toHaveBeenCalledTimes(1);
    const options = dialog.open.mock.calls[0]![0] as { multiple: boolean; filters: { extensions: string[] }[] };
    expect(options.multiple).toBe(true);
    expect(options.filters.flatMap((f) => f.extensions)).toEqual(["gguf"]);
    expect(screen.queryByRole("dialog", { name: "Add a model file" })).toBeNull();
    expect(useVoice.getState().addFilesOpen).toBe(false);
  });

  it("opens no dialog while the chooser is open, and none at all when it is closed without a file (0.3.0 VP2)", async () => {
    let answer!: (chosen: string[] | null) => void;
    dialog.open.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    await showVoice({ models: models([KOKORO]) });
    await click(screen.getByRole("button", { name: "Get models" }));
    await click(within(screen.getByRole("region", { name: "Get models" })).getByRole("button", { name: "Add a model file" }));
    await flush();
    expect(dialog.open).toHaveBeenCalledTimes(1);
    // The system's chooser is all there is: nothing of the app's flashes behind it.
    expect(screen.queryByRole("dialog")).toBeNull();
    await act(async () => answer(null));
    await flush();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useVoice.getState().addFilesOpen).toBe(false);
  });

  it("opens the dialog once files are chosen, while they are read (0.3.0 VP2)", async () => {
    vi.mocked(api.voiceInspectFiles).mockReturnValue(new Promise(() => undefined));
    await addFrom([BACKBONE]);
    box().getByText("Reading the files…");
  });

  it("with one file, shows what was found beside it and the verdict; outside the models folder it asks how to add it", async () => {
    vi.mocked(api.voiceInspectFiles).mockResolvedValue(inspection());
    await addFrom([BACKBONE]);
    expect(api.voiceInspectFiles).toHaveBeenCalledWith([BACKBONE]);
    const b = box();
    b.getByText("Kokoro 82M F32");
    b.getByText("Works in Voice · Built-in voices");
    const found = within(b.getByRole("region", { name: "What was found" }));
    found.getByText("Model file");
    found.getByText("Kokoro-82M-F32.gguf");
    found.getByText("Speech part");
    found.getByText("mmproj-Kokoro-82M-F16.gguf");
    const how = within(b.getByRole("radiogroup", { name: "How to add it" }));
    expect(how.getByRole("radio", { name: "Copy into the models folder" }).getAttribute("aria-checked")).toBe("true");
    how.getByRole("radio", { name: "Use it where it is" });
  });

  it("Add adds the two files as chosen, then Use it picks the new model", async () => {
    vi.mocked(api.voiceInspectFiles).mockResolvedValue(inspection());
    vi.mocked(api.voiceAddFiles).mockImplementation(async () => {
      vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, ADDED]));
      return ADDED;
    });
    await addFrom([BACKBONE, MMPROJ]);
    expect(api.voiceInspectFiles).toHaveBeenCalledWith([BACKBONE, MMPROJ]);
    await click(box().getByRole("radio", { name: "Use it where it is" }));
    await click(box().getByRole("button", { name: "Add" }));
    expect(api.voiceAddFiles).toHaveBeenCalledWith(BACKBONE, MMPROJ, "inPlace");
    box().getByText("Added");
    expect(useVoice.getState().models?.installed.map((m) => m.id)).toContain(ADDED.id);
    await click(box().getByRole("button", { name: "Use it" }));
    expect(useVoice.getState()).toMatchObject({ modelId: ADDED.id, addFilesOpen: false, getModelsOpen: false });
  });

  it("copies them into the models folder unless asked otherwise", async () => {
    vi.mocked(api.voiceInspectFiles).mockResolvedValue(inspection());
    vi.mocked(api.voiceAddFiles).mockResolvedValue(ADDED);
    await addFrom([BACKBONE, MMPROJ]);
    await click(box().getByRole("button", { name: "Add" }));
    expect(api.voiceAddFiles).toHaveBeenCalledWith(BACKBONE, MMPROJ, "copy");
    await click(box().getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog", { name: "Add a model file" })).toBeNull();
  });

  it("files inside the models folder are used where they are, without asking", async () => {
    vi.mocked(api.voiceInspectFiles).mockResolvedValue(inspection({ insideModels: true }));
    vi.mocked(api.voiceAddFiles).mockResolvedValue(ADDED);
    await addFrom([BACKBONE, MMPROJ]);
    expect(box().queryByRole("radiogroup")).toBeNull();
    await click(box().getByRole("button", { name: "Add" }));
    expect(api.voiceAddFiles).toHaveBeenCalledWith(BACKBONE, MMPROJ, "inPlace");
  });

  it("files that cannot run say why and offer other files, never Add", async () => {
    vi.mocked(api.voiceInspectFiles).mockResolvedValue(
      inspection({ mmproj: null, verdict: { kind: "cantRun", reason: "noSpeechPart", projector: null } }),
    );
    await addFrom([BACKBONE]);
    const b = box();
    b.getByText("Can't run in Voice");
    b.getByText("It has no speech part.");
    within(b.getByRole("region", { name: "What was found" })).getByText("Not found");
    expect(b.queryByRole("button", { name: "Add" })).toBeNull();
    expect(b.queryByRole("radiogroup")).toBeNull();
    dialog.open.mockResolvedValueOnce([BACKBONE, MMPROJ]);
    vi.mocked(api.voiceInspectFiles).mockResolvedValue(inspection());
    await click(b.getByRole("button", { name: "Choose other files" }));
    expect(dialog.open).toHaveBeenCalledTimes(2);
    box().getByRole("button", { name: "Add" });
  });

  it("more than two files: asks for one or two, and reads none", async () => {
    await addFrom([BACKBONE, MMPROJ, "/home/me/Downloads/other.gguf"]);
    box().getByText("Choose one or two files: the model file and its speech part.");
    expect(api.voiceInspectFiles).not.toHaveBeenCalled();
    box().getByRole("button", { name: "Choose other files" });
  });

  it("files that could not be read say why, in the backend's words", async () => {
    vi.mocked(api.voiceInspectFiles).mockRejectedValue({
      code: "voice_import_failed",
      message: "Voice could not read or copy the file.",
      nextStep: "Check that the file is still there and the models folder has room, then try again.",
      details: "",
    } satisfies ErrorInfo);
    await addFrom([BACKBONE]);
    box().getByText("Voice could not read or copy the file.");
    box().getByRole("button", { name: "Choose other files" });
  });

  it("an add that is refused says why, and Add can be pressed again", async () => {
    vi.mocked(api.voiceInspectFiles).mockResolvedValue(inspection());
    vi.mocked(api.voiceAddFiles).mockRejectedValueOnce({
      code: "download_no_space",
      message: "There is not enough free space for this model.",
      nextStep: "Free some space, then try again.",
      details: "",
    } satisfies ErrorInfo);
    await addFrom([BACKBONE, MMPROJ]);
    await click(box().getByRole("button", { name: "Add" }));
    box().getByText("There is not enough free space for this model.");
    vi.mocked(api.voiceAddFiles).mockResolvedValueOnce(ADDED);
    await click(box().getByRole("button", { name: "Add" }));
    box().getByText("Added");
  });

  it("Cancel closes it", async () => {
    vi.mocked(api.voiceInspectFiles).mockResolvedValue(inspection());
    await addFrom([BACKBONE, MMPROJ]);
    await click(box().getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog", { name: "Add a model file" })).toBeNull();
    expect(api.voiceAddFiles).not.toHaveBeenCalled();
  });

  it("a late answer for files chosen before is dropped once it is closed", async () => {
    let give!: (i: ReturnType<typeof inspection>) => void;
    vi.mocked(api.voiceInspectFiles).mockReturnValue(new Promise((resolve) => (give = resolve)));
    await addFrom([BACKBONE]);
    box().getByText("Reading the files…");
    await click(box().getByRole("button", { name: "Cancel" }));
    await act(async () => give(inspection()));
    await flush();
    expect(screen.queryByRole("dialog", { name: "Add a model file" })).toBeNull();
  });
});
