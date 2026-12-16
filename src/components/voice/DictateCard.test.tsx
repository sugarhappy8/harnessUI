// [0.4.0 B2] Voice → Get models: the speech model's card. Its name, what it is for, its licence
// and size; Download; the download's progress; Installed with Remove, which asks first; and no
// card at all while the catalog offers no speech model.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { DictateStatus } from "../../lib/dictate/types";
import type { DownloadGroup } from "../../lib/types";

const dictateApi = vi.hoisted(() => ({
  KIND_HEADER: "x-dictate-kind",
  REQUEST_HEADER: "x-dictate-request",
  dictateStatus: vi.fn<() => Promise<DictateStatus>>(),
  dictateDownload: vi.fn<(catalogId: string) => Promise<string>>(),
  dictateRemove: vi.fn<() => Promise<void>>(),
  dictateTranscribe: vi.fn(),
  dictateCancel: vi.fn(),
  dictateLiveStart: vi.fn(),
  dictateLiveAppend: vi.fn(),
  dictateLiveCommit: vi.fn(),
  dictateLiveCancel: vi.fn(),
  onDictateLiveDelta: vi.fn(async () => () => {}),
}));
vi.mock("../../lib/dictate/api", () => dictateApi);
vi.mock("../../lib/ipc", () => ({ isTauri: () => true, pauseDownload: vi.fn(), resumeDownload: vi.fn(), cancelDownload: vi.fn() }));

const { DictateSection, dictateDownloadOf } = await import("./DictateCard");
const { APACHE } = await import("./testing/fixtures");
const { useDictate } = await import("../../store/dictate");
const { useDownloads } = await import("../../store/downloads");
const { DICTATE } = await import("../../lib/words");
const { UiProviders } = await import("../ui/UiProviders");

const OFFER = {
  catalogId: "qwen3-asr-0.6b-q8",
  name: "Qwen3-ASR 0.6B",
  why: "Turns your speech into text, in many languages",
  languagesNote: "30 languages, English and Chinese among them",
  sizeBytes: 1_019_142_080,
  repo: "ggml-org/Qwen3-ASR-0.6B-GGUF",
  licence: APACHE,
};
const MISSING: DictateStatus = { offer: OFFER, installed: null, downloadGroup: null };
const READY: DictateStatus = { ...MISSING, installed: { catalogId: OFFER.catalogId, name: OFFER.name } };

function group(patch: Partial<DownloadGroup> = {}): DownloadGroup {
  return {
    id: "g1",
    repo: OFFER.repo,
    label: OFFER.name,
    fileCount: 2,
    bytesDone: 300_000_000,
    bytesTotal: OFFER.sizeBytes,
    status: "downloading",
    error: null,
    bytesPerSecond: 9_000_000,
    unverified: false,
    ...patch,
  };
}

async function show(status: DictateStatus) {
  dictateApi.dictateStatus.mockResolvedValue(status);
  await act(async () => {
    render(
      <UiProviders>
        <DictateSection />
      </UiProviders>,
    );
  });
}

let confirm: ReturnType<typeof vi.spyOn>;

beforeEach(() => {
  vi.clearAllMocks();
  useDictate.setState({ status: null, phase: "idle", where: null, seconds: 0, notice: null });
  useDownloads.setState({ groups: [] });
  confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
});

afterEach(() => {
  cleanup();
  confirm.mockRestore();
});

describe("the speech model's card", () => {
  it("shows the model's name, what it is for, its languages, licence and size, and Download", async () => {
    await show(MISSING);
    screen.getByRole("heading", { name: DICTATE.card.title });
    const card = screen.getByRole("article", { name: OFFER.name });
    expect(card.textContent).toContain(OFFER.why);
    expect(card.textContent).toContain(OFFER.languagesNote);
    expect(card.textContent).toContain(DICTATE.card.from(OFFER.repo));
    expect(card.textContent).toContain("1.0 GB");
    dictateApi.dictateDownload.mockResolvedValue("g1");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.card.download })));
    expect(dictateApi.dictateDownload).toHaveBeenCalledWith(OFFER.catalogId);
  });

  it("shows the download's progress from the downloads of its repository", async () => {
    await show({ ...MISSING, downloadGroup: "g1" });
    act(() => useDownloads.setState({ groups: [group()] }));
    expect(screen.queryByRole("button", { name: DICTATE.card.download })).toBeNull();
    expect(document.querySelector("[data-download-state]")).not.toBeNull();
    expect(dictateDownloadOf([group({ status: "done" })], OFFER, null)).toBeNull();
    expect(dictateDownloadOf([group({ repo: "someone/else", id: "g2" })], OFFER, null)).toBeNull();
  });

  it("once installed says so, and Remove asks first", async () => {
    await show(READY);
    const card = screen.getByRole("article", { name: OFFER.name });
    expect(card.textContent).toContain(DICTATE.card.installed);
    confirm.mockReturnValue(false);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.card.remove })));
    expect(confirm).toHaveBeenCalledWith(DICTATE.card.removeQuestion);
    expect(dictateApi.dictateRemove).not.toHaveBeenCalled();
    confirm.mockReturnValue(true);
    dictateApi.dictateRemove.mockResolvedValue(undefined);
    dictateApi.dictateStatus.mockResolvedValue(MISSING);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: DICTATE.card.remove })));
    expect(dictateApi.dictateRemove).toHaveBeenCalledTimes(1);
    screen.getByRole("button", { name: DICTATE.card.download });
  });

  it("is not there while no speech model is offered", async () => {
    await show({ offer: null, installed: null, downloadGroup: null });
    expect(screen.queryByRole("heading", { name: DICTATE.card.title })).toBeNull();
    expect(screen.queryByRole("article")).toBeNull();
  });
});
