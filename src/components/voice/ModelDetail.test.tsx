// A voice model's page (0.3.0 Task W5, design 6.3), the detail panel of Get models drawn as
// Studio's is: its verdict, the pairs of files (a model file and its speech part) with their sizes
// and fit, the pair chosen (which can be changed), the licence, and Download, offered only for a
// model that can run (else its reason stands where Download would be); the download's progress,
// then *Use it*. A gated repository says what it needs, with Open Settings.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, within } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import type { VoiceModel } from "./types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
  pauseDownload: vi.fn<(groupId: string) => Promise<void>>(),
  resumeDownload: vi.fn<(groupId: string) => Promise<void>>(),
  cancelDownload: vi.fn<(groupId: string) => Promise<void>>(),
  hubTokenStatus: vi.fn<() => Promise<{ saved: boolean; account: string | null }>>(),
}));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("./api");
vi.mock("../studio/api");
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const api = await import("./api");
const { download, KOKORO, MIT, models, repoDetail } = await import("./testing/fixtures");
const { click, downloadListener, flush, showVoice } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();
const events: { download?: (g: DownloadGroup) => void } = {};

const REPO = "ggml-org/chatterbox-turbo-GGUF";

/** Chatterbox Turbo as it is once downloaded from its repository. */
const DOWNLOADED: VoiceModel = {
  id: "repo:0123456789abcdef",
  name: "chatterbox-turbo-Q8_0",
  family: "chatterbox",
  familyName: "Chatterbox",
  clones: true,
  tried: true,
  voices: null,
  defaultVoice: null,
  languages: ["en"],
  sizeBytes: 1_000_000_000,
  source: "search",
};

const NEEDS_TOKEN: ErrorInfo = {
  code: "hf_needs_token",
  message: "This model is gated.",
  nextStep: "Add a Hugging Face token in Settings → Hugging Face.",
  details: "401",
};

const TOKEN_LINE = "This model is gated. Add a Hugging Face token in Settings → Hugging Face first.";
/** Download's reason in the foot while the line over the page says the whole sentence (Task VB). */
const TOKEN_REASON = "Needs a Hugging Face token first.";

const OFFLINE: ErrorInfo = {
  code: "network",
  message: "Hugging Face could not be reached.",
  nextStep: "Check your connection. Everything else in the app works offline.",
  details: "",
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
  ipc.hubTokenStatus.mockResolvedValue({ saved: false, account: null });
});
afterEach(cleanup);

/** Voice shown in Get models, with `repo`'s page opened as a result's card opens it. */
/** The repository's page as read with the pair labelled `label` installed as the model `id`. */
function installedAs(id: string, label = "Q4_K_M") {
  const detail = repoDetail();
  return { ...detail, pairs: detail.pairs.map((p) => (p.label === label ? { ...p, installedId: id } : p)) };
}

async function openPage(installed: VoiceModel[] = [KOKORO], repo = REPO) {
  await showVoice({ models: models(installed) });
  await click(screen.getByRole("button", { name: "Get models" }));
  await act(async () => {
    void useVoice.getState().openRepo(repo);
  });
  await flush();
  return within(screen.getByRole("dialog", { name: repo }));
}

/** The panel's foot (Studio's action bar), where Download, the download and *Use it* are. */
function foot() {
  const bar = screen.getByRole("dialog").querySelector<HTMLElement>("[data-action-bar]");
  if (bar === null) throw new Error("the panel has no foot");
  return within(bar);
}

describe("a voice model's page", () => {
  it("says it is being read until its files are, then shows its verdict", async () => {
    let give!: (d: ReturnType<typeof repoDetail>) => void;
    vi.mocked(api.voiceRepo).mockReturnValue(new Promise((resolve) => (give = resolve)));
    const panel = await openPage();
    panel.getByText("Reading the repository on huggingface.co…");
    await act(async () => give(repoDetail()));
    await flush();
    panel.getByText("Works in Voice · Clones voices");
    panel.getByText("by ggml-org");
    expect(panel.queryByText("Reading the repository on huggingface.co…")).toBeNull();
  });

  it("shows each pair of files with its size and fit, the chosen one picked, its files, the licence and the total", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    const panel = await openPage();
    const small = panel.getByRole("radio", { name: /Q4_K_M/ });
    const large = panel.getByRole("radio", { name: /Q8_0/ });
    expect(small.getAttribute("aria-checked")).toBe("true");
    expect(large.getAttribute("aria-checked")).toBe("false");
    within(small).getByText("640 MB");
    within(small).getByText("Fits");
    within(large).getByText("1.0 GB");
    within(large).getByText("Fits, but only just");
    panel.getByText("chatterbox-turbo-Q4_K_M.gguf");
    panel.getByText("mmproj-chatterbox-turbo-F16.gguf");
    const licences = within(panel.getByRole("region", { name: "Licences" }));
    licences.getByText(MIT.plainWords);
    foot().getByText("Total to download: 640 MB");
  });

  it("the chosen pair can be changed, and Download sends the pair chosen", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    vi.mocked(api.voiceDownloadRepo).mockResolvedValue("voice-group-chatterbox");
    const panel = await openPage();
    await click(panel.getByRole("radio", { name: /Q8_0/ }));
    expect(panel.getByRole("radio", { name: /Q8_0/ }).getAttribute("aria-checked")).toBe("true");
    panel.getByText("chatterbox-turbo-Q8_0.gguf");
    foot().getByText("Total to download: 1.0 GB");
    await click(foot().getByRole("button", { name: "Download" }));
    expect(api.voiceDownloadRepo).toHaveBeenCalledWith(
      REPO,
      "3f1c0de2a9b84e7f6a5d4c3b2a1908f7e6d5c4b3",
      "chatterbox-turbo-Q8_0.gguf",
      "mmproj-chatterbox-turbo-F16.gguf",
    );
  });

  it("starts at the pair the backend chose", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail({ chosen: 1 }));
    const panel = await openPage();
    expect(panel.getByRole("radio", { name: /Q8_0/ }).getAttribute("aria-checked")).toBe("true");
  });

  it("shows the download as it goes, then Ready with Use it, which picks the model and closes Get models", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    vi.mocked(api.voiceDownloadRepo).mockResolvedValue("voice-group-chatterbox");
    const group = download({
      id: "voice-group-chatterbox",
      repo: REPO,
      label: "chatterbox-turbo",
      bytesTotal: 640_000_000,
      bytesDone: 64_000_000,
      voiceModelId: DOWNLOADED.id,
    });
    await openPage();
    // The app's downloads list it once it has started.
    ipc.listDownloads.mockResolvedValue([group]);
    await click(foot().getByRole("button", { name: "Download" }));
    expect(api.voiceDownloadRepo).toHaveBeenCalledWith(REPO, repoDetail().revision, "chatterbox-turbo-Q4_K_M.gguf", "mmproj-chatterbox-turbo-F16.gguf");
    foot().getByText(/64 MB of 640 MB/);
    expect(foot().queryByRole("button", { name: "Download" })).toBeNull();
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, DOWNLOADED]));
    await act(async () => events.download!({ ...group, status: "done", bytesDone: 640_000_000 }));
    await flush();
    foot().getByText("Ready");
    await click(foot().getByRole("button", { name: "Use it" }));
    expect(useVoice.getState()).toMatchObject({ modelId: DOWNLOADED.id, getModelsOpen: false, detail: null });
  });

  it("a pair downloaded this session says Ready only on that pair: another pair picked keeps its Download (Task WW1)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    vi.mocked(api.voiceDownloadRepo).mockResolvedValue("voice-group-chatterbox");
    const group = download({
      id: "voice-group-chatterbox",
      repo: REPO,
      label: "chatterbox-turbo",
      voiceModelId: DOWNLOADED.id,
      voiceBackbone: "chatterbox-turbo-Q4_K_M.gguf",
      voiceMmproj: "mmproj-chatterbox-turbo-F16.gguf",
    });
    const panel = await openPage();
    ipc.listDownloads.mockResolvedValue([group]);
    await click(foot().getByRole("button", { name: "Download" }));
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, DOWNLOADED]));
    await act(async () => events.download!({ ...group, status: "done", bytesDone: group.bytesTotal }));
    await flush();
    foot().getByText("Ready");
    await click(panel.getByRole("radio", { name: /Q8_0/ }));
    expect(foot().queryByText("Ready")).toBeNull();
    expect(foot().queryByRole("button", { name: "Use it" })).toBeNull();
    foot().getByRole("button", { name: "Download" });
    await click(panel.getByRole("radio", { name: /Q4_K_M/ }));
    foot().getByText("Ready");
  });

  // Task WW4 (P-11): the card speaks for the pair its download is of ("Ready", with Use it), and
  // the page opened from it opened on the backend's choice, another pair, with Download.
  it("opens on the pair whose download its card shows, not on the backend's choice (Task WW4, P-11)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    vi.mocked(api.voiceDownloadRepo).mockResolvedValue("voice-group-chatterbox");
    const group = download({
      id: "voice-group-chatterbox",
      repo: REPO,
      label: "chatterbox-turbo",
      voiceModelId: DOWNLOADED.id,
      voiceBackbone: "chatterbox-turbo-Q8_0.gguf",
      voiceMmproj: "mmproj-chatterbox-turbo-F16.gguf",
    });
    const panel = await openPage();
    await click(panel.getByRole("radio", { name: /Q8_0/ }));
    ipc.listDownloads.mockResolvedValue([group]);
    await click(foot().getByRole("button", { name: "Download" }));
    // While it downloads, and once it is done, the page opened again is on that pair.
    await act(async () => events.download!(group));
    await act(async () => useVoice.getState().closeRepo());
    await act(async () => {
      void useVoice.getState().openRepo(REPO);
    });
    await flush();
    const again = within(screen.getByRole("dialog", { name: REPO }));
    expect(again.getByRole("radio", { name: /Q8_0/ }).getAttribute("aria-checked")).toBe("true");
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, DOWNLOADED]));
    await act(async () => events.download!({ ...group, status: "done", bytesDone: group.bytesTotal }));
    await flush();
    await act(async () => useVoice.getState().closeRepo());
    await act(async () => {
      void useVoice.getState().openRepo(REPO);
    });
    await flush();
    const last = within(screen.getByRole("dialog", { name: REPO }));
    expect(last.getByRole("radio", { name: /Q8_0/ }).getAttribute("aria-checked")).toBe("true");
    foot().getByText("Ready");
    expect(foot().queryByRole("button", { name: "Download" })).toBeNull();
  });

  it("a download that does not start says why in the panel, and Download stays", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    vi.mocked(api.voiceDownloadRepo).mockRejectedValue({
      code: "download_no_space",
      message: "There is not enough free space for this model.",
      nextStep: "Free some space, then try again.",
      details: "",
    } satisfies ErrorInfo);
    await openPage();
    await click(foot().getByRole("button", { name: "Download" }));
    foot().getByText("There is not enough free space for this model.");
    foot().getByRole("button", { name: "Download" });
  });

  it("a model already installed says Installed, with Use it in place of Download", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(installedAs(DOWNLOADED.id));
    await openPage([KOKORO, DOWNLOADED]);
    foot().getByText("Installed");
    expect(foot().queryByRole("button", { name: "Download" })).toBeNull();
    await click(foot().getByRole("button", { name: "Use it" }));
    expect(useVoice.getState().modelId).toBe(DOWNLOADED.id);
  });

  it("a page read after its download, its model deleted since, and read again refused: the foot offers Download (0.3.0 VP2)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    vi.mocked(api.voiceDownloadRepo).mockResolvedValue("voice-group-chatterbox");
    const group = download({ id: "voice-group-chatterbox", repo: REPO, label: "chatterbox-turbo", voiceModelId: DOWNLOADED.id });
    await openPage();
    ipc.listDownloads.mockResolvedValue([group]);
    await click(foot().getByRole("button", { name: "Download" }));
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, DOWNLOADED]));
    await act(async () => events.download!({ ...group, status: "done", bytesDone: group.bytesTotal }));
    await flush();
    foot().getByText("Ready");
    // Deleted from the model sheet; the page closed and opened again, and its read refused.
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await act(async () => useVoice.getState().deleteModel(DOWNLOADED.id));
    await act(async () => useVoice.getState().closeRepo());
    vi.mocked(api.voiceRepo).mockRejectedValue(OFFLINE);
    await act(async () => {
      void useVoice.getState().openRepo(REPO);
    });
    await flush();
    within(screen.getByRole("dialog")).getByText(OFFLINE.message);
    expect(foot().queryByText("Ready")).toBeNull();
    expect(foot().queryByText("Installed")).toBeNull();
    foot().getByRole("button", { name: "Download" });
  });

  it("a page read as installed, its model deleted since, and read again refused: the foot offers Download, never Installed (0.3.0 VP2)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(installedAs(DOWNLOADED.id));
    await openPage([KOKORO, DOWNLOADED]);
    foot().getByText("Installed");
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await act(async () => useVoice.getState().deleteModel(DOWNLOADED.id));
    vi.mocked(api.voiceRepo).mockRejectedValue(OFFLINE);
    await act(async () => useVoice.getState().refreshRepo(REPO));
    await flush();
    expect(foot().queryByText("Installed")).toBeNull();
    foot().getByRole("button", { name: "Download" });
  });

  it("says Installed, with Use it, only on the pair that is installed: the other pairs keep Download (Task WW1)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(installedAs(DOWNLOADED.id, "Q8_0"));
    const panel = await openPage([KOKORO, DOWNLOADED]);
    // The pair picked for this computer is Q4_K_M, and only Q8_0 is installed.
    expect(foot().queryByText("Installed")).toBeNull();
    foot().getByRole("button", { name: "Download" });
    await click(panel.getByRole("radio", { name: /Q8_0/ }));
    foot().getByText("Installed");
    expect(foot().queryByRole("button", { name: "Download" })).toBeNull();
    await click(panel.getByRole("radio", { name: /Q4_K_M/ }));
    expect(foot().queryByText("Installed")).toBeNull();
    foot().getByRole("button", { name: "Download" });
    await click(panel.getByRole("radio", { name: /Q8_0/ }));
    await click(foot().getByRole("button", { name: "Use it" }));
    expect(useVoice.getState().modelId).toBe(DOWNLOADED.id);
  });

  it("says Installed only while the models list holds the model the page names (0.3.0 VP2)", async () => {
    // Read before the models list knew it was gone (deleted while the page was on its way).
    vi.mocked(api.voiceRepo).mockResolvedValue(installedAs(DOWNLOADED.id));
    await openPage([KOKORO]);
    expect(foot().queryByText("Installed")).toBeNull();
    foot().getByRole("button", { name: "Download" });
  });

  it("a pair that may not fit says so as a warning, and Download stays offered", async () => {
    const detail = repoDetail();
    vi.mocked(api.voiceRepo).mockResolvedValue({
      ...detail,
      pairs: [{ ...detail.pairs[0]!, fit: "tooBig" }],
    });
    const panel = await openPage();
    // One pair alone is shown as the one chosen, with its fit.
    panel.getByText("May not fit");
    foot().getByText("This model may not fit this computer. It may fail or be very slow.");
    foot().getByRole("button", { name: "Download" });
  });

  // Task X1 (carried item 7): when no pair fits, the backend still chooses one (the smallest), so
  // the page warns of the pair chosen among several, and the warning follows the pair picked.
  it("a chosen pair that may not fit, among several, says so; picking one that fits takes the warning away", async () => {
    const detail = repoDetail();
    const [small, large] = [detail.pairs[0]!, detail.pairs[1]!];
    vi.mocked(api.voiceRepo).mockResolvedValue({ ...detail, pairs: [small, { ...large, fit: "tooBig" }], chosen: 1 });
    const panel = await openPage();
    expect(panel.getByRole("radio", { name: /Q8_0/ }).getAttribute("aria-checked")).toBe("true");
    within(panel.getByRole("radio", { name: /Q8_0/ })).getByText("May not fit");
    const warning = "This model may not fit this computer. It may fail or be very slow.";
    foot().getByText(warning);
    foot().getByRole("button", { name: "Download" });
    await click(panel.getByRole("radio", { name: /Q4_K_M/ }));
    expect(foot().queryByText(warning)).toBeNull();
  });

  // Task X1 (carried item 8): `tried: false` reads on the page as it does on the card.
  it("a model of a family not tried yet says it should work, not tried yet, and still offers Download", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(
      repoDetail({ verdict: { kind: "works", family: "zonos3", familyName: "Zonos 3", clones: false, tried: false } }),
    );
    const panel = await openPage();
    panel.getByText("Should work in Voice · not tried yet");
    expect(panel.queryByText(/^Works in Voice/)).toBeNull();
    foot().getByRole("button", { name: "Download" });
  });

  it("a model that cannot run never offers Download: its reason stands there", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(
      repoDetail({
        repo: "ggml-org/YuE2-GGUF",
        verdict: { kind: "cantRun", reason: "songs", projector: "yue2_gen" },
        pairs: [],
        chosen: null,
        licence: null,
      }),
    );
    const panel = await openPage([KOKORO], "ggml-org/YuE2-GGUF");
    panel.getByText("Can't run in Voice");
    foot().getByText("It makes songs, not speech.");
    expect(panel.queryByRole("button", { name: "Download" })).toBeNull();
    expect(panel.queryByText(/Total to download/)).toBeNull();
  });

  it("a model that cannot run gives no licence warning, and says why in the card's look: red, with the slash (0.3.0 VP2)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(
      repoDetail({
        repo: "ggml-org/YuE2-GGUF",
        verdict: { kind: "cantRun", reason: "songs", projector: "yue2_gen" },
        pairs: [],
        chosen: null,
        licence: null,
      }),
    );
    const panel = await openPage([KOKORO], "ggml-org/YuE2-GGUF");
    // The person cannot use it anyway: its licence's red warning would only alarm.
    expect(panel.queryByText(/This repository names no licence/)).toBeNull();
    expect(panel.queryByRole("region", { name: "Licences" })).toBeNull();
    const reason = foot().getByText("It makes songs, not speech.").closest("[data-voice-cant-run]");
    expect(reason).not.toBeNull();
    expect(reason!.querySelector("svg.lucide-circle-slash.text-danger")).not.toBeNull();
    // Not Studio's amber warning.
    expect(reason!.className).not.toMatch(/text-warning/);
  });

  it("a model that can run still says its repository names no licence (0.3.0 VP2)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail({ licence: null }));
    const panel = await openPage();
    within(panel.getByRole("region", { name: "Licences" })).getByText(/This repository names no licence/);
  });

  it("files that could not be read are badged Not checked yet, dashed, not Can't run in Voice in red (Task WW3, R3-23)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(
      repoDetail({ verdict: { kind: "cantRun", reason: "notRead", projector: null }, pairs: [], chosen: null }),
    );
    const panel = await openPage();
    const badge = panel.getByText("Not checked yet").closest<HTMLElement>("[data-voice-verdict]")!;
    expect(badge.getAttribute("data-voice-verdict")).toBe("unknown");
    expect(badge.getAttribute("data-exact")).toBe("false");
    expect(badge.className).toContain("border-dashed");
    expect(panel.queryByText("Can't run in Voice")).toBeNull();
  });

  // Task WW4 (P-3): the foot said it with the red slash of a model that cannot run, under a badge
  // that says nothing was judged yet.
  it("files that could not be read say so at the foot in the warning's look, not the red slash of a model that cannot run (Task WW4, P-3)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(
      repoDetail({ verdict: { kind: "cantRun", reason: "notRead", projector: null }, pairs: [], chosen: null }),
    );
    await openPage();
    const line = foot().getByText("Its files could not be read.").closest<HTMLElement>("[data-voice-cant-run]")!;
    expect(line.querySelector("svg.text-danger")).toBeNull();
    expect(line.querySelector("svg.lucide-circle-slash")).toBeNull();
    expect(line.querySelector("svg.lucide-triangle-alert.text-warning")).not.toBeNull();
  });

  it("files that could not be read say so with Try again, which reads the repository again", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(
      repoDetail({ verdict: { kind: "cantRun", reason: "notRead", projector: null }, pairs: [], chosen: null }),
    );
    const panel = await openPage();
    foot().getByText("Its files could not be read.");
    expect(panel.queryByRole("button", { name: "Download" })).toBeNull();
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    await click(foot().getByRole("button", { name: "Try again" }));
    expect(api.voiceRepo).toHaveBeenCalledTimes(2);
    foot().getByRole("button", { name: "Download" });
  });

  it("a gated repository says what it needs with Open Settings; once Settings closes, it is read again", async () => {
    vi.mocked(api.voiceRepo).mockRejectedValueOnce(NEEDS_TOKEN);
    const panel = await openPage([KOKORO], "someone/voice-experiments-GGUF");
    panel.getByText(TOKEN_LINE);
    const opened = vi.fn();
    window.addEventListener("app:open-settings", opened);
    await click(panel.getByRole("button", { name: "Open Settings" }));
    window.removeEventListener("app:open-settings", opened);
    expect((opened.mock.calls[0]![0] as CustomEvent).detail).toBe("huggingface");
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail({ repo: "someone/voice-experiments-GGUF", gated: true }));
    await act(async () => {
      window.dispatchEvent(new Event("app:settings-closed"));
    });
    await flush();
    expect(api.voiceRepo).toHaveBeenCalledTimes(2);
    expect(panel.queryByText(TOKEN_LINE)).toBeNull();
    foot().getByRole("button", { name: "Download" });
  });

  it("a gated repository refused draws its gate line directly under its summary, with no empty foot below (0.3.0 VP2)", async () => {
    vi.mocked(api.voiceRepo).mockRejectedValueOnce(NEEDS_TOKEN);
    const panel = await openPage([KOKORO], "someone/voice-experiments-GGUF");
    const line = panel.getByText(TOKEN_LINE).closest<HTMLElement>("[data-gate]")!;
    // The summary, then the line: nothing between them, and no foot holding it far below.
    expect(line.closest("[data-action-bar]")).toBeNull();
    expect(screen.getByRole("dialog").querySelector("[data-action-bar]")).toBeNull();
    const summary = panel.getByText("by someone").closest<HTMLElement>(".flex-col")!;
    expect(summary.nextElementSibling).toBe(line);
    panel.getByText("Its files are shown once Hugging Face lets this app read them.");
  });

  it("a page read before and refused when read again for want of a token says so over the page, with Open Settings (0.3.0 VP2)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    const panel = await openPage();
    vi.mocked(api.voiceRepo).mockRejectedValueOnce(NEEDS_TOKEN);
    await act(async () => useVoice.getState().refreshRepo(REPO));
    await flush();
    // The line over the page, said once: the foot gives Download a shorter reason (Task VB).
    const line = panel.getByText(TOKEN_LINE).closest<HTMLElement>("[data-gate]")!;
    within(line).getByRole("button", { name: "Open Settings" });
    // Over the page read before, which stays as it was.
    expect(line.closest("[data-action-bar]")).toBeNull();
    expect(line.compareDocumentPosition(panel.getByText("Works in Voice · Clones voices")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    foot().getByRole("button", { name: "Download" });
    // Settings closed: read again, and let through, the line goes.
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    await act(async () => {
      window.dispatchEvent(new Event("app:settings-closed"));
    });
    await flush();
    expect(api.voiceRepo).toHaveBeenCalledTimes(3);
    expect(panel.queryByText(TOKEN_LINE)).toBeNull();
  });

  // Task FW1 (Task VP2's review): the download would be refused for the same want of a token.
  it("while a page read before is refused for want of a token, the foot's Download is off, with a shorter reason beside it", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    await openPage();
    expect(foot().getByRole<HTMLButtonElement>("button", { name: "Download" }).disabled).toBe(false);
    vi.mocked(api.voiceRepo).mockRejectedValueOnce(NEEDS_TOKEN);
    await act(async () => useVoice.getState().refreshRepo(REPO));
    await flush();
    const button = foot().getByRole<HTMLButtonElement>("button", { name: "Download" });
    expect(button.disabled).toBe(true);
    // Its reason, said beside it and read with it: shorter than the line over the page, which
    // says the whole sentence once (Task VB).
    const why = document.getElementById(button.getAttribute("aria-describedby") ?? "");
    expect(why?.textContent).toBe(TOKEN_REASON);
    expect(why?.closest("[data-action-bar]")).not.toBeNull();
    expect(screen.getAllByText(TOKEN_LINE)).toHaveLength(1);
    expect(foot().queryByText(TOKEN_LINE)).toBeNull();
    // Settings closed with a token saved: read again and let through, Download is on again.
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    await act(async () => {
      window.dispatchEvent(new Event("app:settings-closed"));
    });
    await flush();
    expect(foot().getByRole<HTMLButtonElement>("button", { name: "Download" }).disabled).toBe(false);
    expect(foot().queryByText(TOKEN_REASON)).toBeNull();
  });

  it("while a page read before is refused for its terms, Download stays on: accepted on Hugging Face, the download works", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    await openPage();
    vi.mocked(api.voiceRepo).mockRejectedValueOnce({ ...NEEDS_TOKEN, code: "hf_needs_terms", message: "This model's terms are not accepted yet." });
    await act(async () => useVoice.getState().refreshRepo(REPO));
    await flush();
    expect(foot().getByRole<HTMLButtonElement>("button", { name: "Download" }).disabled).toBe(false);
  });

  it("a page read before and refused when read again for its terms says so over the page, with the model's page and Try again (0.3.0 VP2)", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    const panel = await openPage();
    vi.mocked(api.voiceRepo).mockRejectedValueOnce({ ...NEEDS_TOKEN, code: "hf_needs_terms", message: "This model's terms are not accepted yet." });
    await act(async () => useVoice.getState().refreshRepo(REPO));
    await flush();
    const line = panel.getByText("Accept this model's terms on its Hugging Face page first.").closest<HTMLElement>("[data-gate]")!;
    within(line).getByRole("link", { name: "Open the model page" });
    expect(line.closest("[data-action-bar]")).toBeNull();
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    await click(panel.getByRole("button", { name: "Try again" }));
    expect(panel.queryByText("Accept this model's terms on its Hugging Face page first.")).toBeNull();
    foot().getByRole("button", { name: "Download" });
  });

  it("a gated repository read without a token saved shows the gate line in place of Download", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(
      repoDetail({
        repo: "someone/voice-experiments-GGUF",
        gated: true,
        verdict: { kind: "cantRun", reason: "notRead", projector: null },
        pairs: [],
        chosen: null,
      }),
    );
    const panel = await openPage([KOKORO], "someone/voice-experiments-GGUF");
    foot().getByText(TOKEN_LINE);
    foot().getByRole("button", { name: "Open Settings" });
    expect(panel.queryByRole("button", { name: "Download" })).toBeNull();
  });

  it("with a token saved, a gated repository whose files cannot be read asks for the model's terms", async () => {
    ipc.hubTokenStatus.mockResolvedValue({ saved: true, account: "me" });
    vi.mocked(api.voiceRepo).mockResolvedValue(
      repoDetail({
        repo: "someone/voice-experiments-GGUF",
        gated: true,
        verdict: { kind: "cantRun", reason: "notRead", projector: null },
        pairs: [],
        chosen: null,
      }),
    );
    await openPage([KOKORO], "someone/voice-experiments-GGUF");
    foot().getByText("Accept this model's terms on its Hugging Face page first.");
    foot().getByRole("link", { name: "Open the model page" });
  });

  it("a repository that could not be read says why, with Try again", async () => {
    vi.mocked(api.voiceRepo).mockRejectedValueOnce({
      code: "network",
      message: "Hugging Face could not be reached.",
      nextStep: "Check your connection. Everything else in the app works offline.",
      details: "",
    } satisfies ErrorInfo);
    const panel = await openPage();
    panel.getByText("Hugging Face could not be reached.");
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    await click(panel.getByRole("button", { name: "Try again" }));
    foot().getByRole("button", { name: "Download" });
  });

  it("closes with Esc, and Get models stays", async () => {
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    await openPage();
    await act(async () => {
      document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    await flush();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useVoice.getState().detail).toBeNull();
    screen.getByRole("region", { name: "Get models" });
  });
});
