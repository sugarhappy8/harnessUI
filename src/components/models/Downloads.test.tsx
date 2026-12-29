import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { DownloadGroup } from "../../lib/types";
import { LOCAL } from "../studio/fixtures/models";
import type { LocalModels } from "../studio/types";

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn(async () => () => undefined),
  pauseDownload: vi.fn(async () => undefined),
  resumeDownload: vi.fn(async () => undefined),
  cancelDownload: vi.fn(async () => undefined),
}));
vi.mock("../../lib/ipc", () => ipcMock);

// Task FW1: Studio's local models, as the Studio store reads them (`studio_local_models`).
const apiMock = vi.hoisted(() => ({ studioLocalModels: vi.fn<() => Promise<LocalModels>>() }));
vi.mock("../studio/api", async (original) => ({ ...(await original<object>()), ...apiMock }));

const { Downloads } = await import("./Downloads");
const { useStudio } = await import("../../store/studio");

describe("Models → Downloads", () => {
  afterEach(cleanup);
  // In most of these Studio has no model installed.
  beforeEach(() => {
    apiMock.studioLocalModels.mockReset().mockResolvedValue({ ...LOCAL, installed: [] });
  });

  it("shows the repo and file names with hidden and right-to-left characters as codes", async () => {
    ipcMock.listDownloads.mockResolvedValue([
      {
        id: "d1",
        repo: "someone/\u202Eevil-GGUF",
        label: "X-\u202Efuug.Q4_K_M.gguf",
        fileCount: 1,
        bytesDone: 0,
        bytesTotal: 1_000_000_000,
        status: "queued",
        error: null,
        bytesPerSecond: null,
        unverified: false,
      },
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    const name = screen.getByText("someone/\\u{202E}evil-GGUF · X-\\u{202E}fuug.Q4_K_M.gguf");
    expect(name.tagName).toBe("BDI");
    expect(name.getAttribute("dir")).toBe("ltr");
    expect(new XMLSerializer().serializeToString(document.body)).not.toContain("\u202E");
  });

  // 0.3.0 (known item D15, fix round 1): two files of one repository get one model name.
  it("two downloads of one name each say what tells them apart under it; one of its own says nothing more", async () => {
    const repo = "chatrlabs/Qwen-Image-2.1-Uncensored-Omni-Quantized";
    const base: Omit<DownloadGroup, "id"> = {
      repo,
      label: "Qwen-Image-2.1-Uncensored-Omni-Quantized (BF16)",
      fileCount: 3,
      bytesDone: 0,
      bytesTotal: 1_000_000_000,
      status: "queued",
      error: null,
      bytesPerSecond: null,
      unverified: false,
      generatorKind: "image",
    };
    ipcMock.listDownloads.mockResolvedValue([
      { ...base, id: "a", genModelId: `hf:${repo}:qwen-image-2.1-step90000-BF16.gguf` },
      { ...base, id: "b", genModelId: `hf:${repo}:qwen-image-2.1-step90000-BF16/diffusion_pytorch_model.safetensors` },
      { ...base, id: "c", label: "Qwen-Image-2.1-Uncensored-Omni-Quantized (Q4_0)", genModelId: `hf:${repo}:qwen-image-2.1-step90000-Q4_0.gguf` },
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    const rows = screen.getAllByRole("listitem");
    const said = within(rows[0]!).getByText("Top folder");
    expect(said.closest("[data-apart]")!.className).toContain("text-fg-muted");
    within(rows[1]!).getByText("Folder: qwen-image-2.1-step90000-BF16");
    expect(rows[2]!.querySelector("[data-apart]")).toBeNull();
  });

  // Task M1 (Task F8's minor): a long name was cut at its end, so two files of one repository
  // that differ only there (their quantisation) read the same.
  it("cuts long names that differ at their end in their middle, each whole in its tooltip and read whole", async () => {
    const repo = "QuantStack/Qwen-Image-Edit-2509-Uncensored-Abliterated-Lightning-GGUF";
    const label = (quant: string) => `Qwen-Image-Edit-2509-Uncensored-Abliterated-Lightning-GGUF (${quant})`;
    const group = (id: string, quant: string): DownloadGroup => ({
      id,
      repo,
      label: label(quant),
      fileCount: 1,
      bytesDone: 0,
      bytesTotal: 1_000_000_000,
      status: "queued",
      error: null,
      bytesPerSecond: null,
      unverified: false,
      generatorKind: "image",
      genModelId: `hf:${repo}:${quant}.gguf`,
    });
    ipcMock.listDownloads.mockResolvedValue([group("a", "Q5_K_M"), group("b", "Q6_K"), { ...group("c", "x"), repo: "", label: "chroma.gguf" }]);
    await act(async () => {
      render(<Downloads />);
    });
    const rows = screen.getAllByRole("listitem");
    const line = (row: HTMLElement) => row.querySelector<HTMLElement>("[data-cut]")!;
    /** What a name's line draws: its words but those only a screen reader hears. */
    const drawn = (row: HTMLElement) => {
      const copy = line(row).cloneNode(true) as HTMLElement;
      copy.querySelectorAll(".sr-only").forEach((n) => n.remove());
      return copy.textContent ?? "";
    };
    const [a, b] = [drawn(rows[0]!), drawn(rows[1]!)];
    expect(a).not.toBe(b);
    expect(a).toMatch(/^QuantStack\/.*….*Q5_K_M\)$/u);
    expect(b).toMatch(/^QuantStack\/.*….*Q6_K\)$/u);
    for (const [i, quant] of ["Q5_K_M", "Q6_K"].entries()) {
      const whole = `${repo} · ${label(quant)}`;
      expect(line(rows[i]!).getAttribute("title")).toBe(whole);
      // A screen reader reads it whole.
      expect(within(rows[i]!).getByText(whole).className).toContain("sr-only");
    }
    // A name with room for it is as it was.
    expect(drawn(rows[2]!)).toBe("chroma.gguf");
    expect(line(rows[2]!).getAttribute("title")).toBe("chroma.gguf");
  });

  it("[0.0.7 P6b] says when it is checking a file, with no time left to wait", async () => {
    ipcMock.listDownloads.mockResolvedValue([
      {
        id: "d2",
        repo: "someone/sample-GGUF",
        label: "Q8_0",
        fileCount: 2,
        bytesDone: 4_000_000_000,
        bytesTotal: 13_000_000_000,
        status: "downloading",
        error: null,
        bytesPerSecond: 500_000_000,
        unverified: false,
        checking: true,
      },
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    expect(screen.getByText(/· checking the file…$/)).toBeTruthy();
    expect(screen.queryByText(/downloading/)).toBeNull();
    expect(screen.queryByText(/left/)).toBeNull();
    // It can still be paused or cancelled.
    expect(screen.getByRole("button", { name: "Pause" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
  });

  it("[0.0.7 P6b] says when a download is being cancelled, and offers only Cancel", async () => {
    ipcMock.listDownloads.mockResolvedValue([
      {
        id: "d3",
        repo: "someone/sample-GGUF",
        label: "Q4_K_M",
        fileCount: 1,
        bytesDone: 2_000_000_000,
        bytesTotal: 4_000_000_000,
        status: "cancelling",
        error: null,
        bytesPerSecond: null,
        unverified: false,
      },
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    expect(screen.getByText(/· cancelling…$/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Pause" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
    // A cancel that did not finish in time can be asked for again.
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
  });

  it("a picture or video model's download says so", async () => {
    const group = (id: string, generatorKind: DownloadGroup["generatorKind"]): DownloadGroup => ({
      id,
      repo: "someone/sample-GGUF",
      label: id,
      fileCount: 3,
      bytesDone: 0,
      bytesTotal: 4_000_000_000,
      status: "queued",
      error: null,
      bytesPerSecond: null,
      unverified: false,
      generatorKind,
    });
    ipcMock.listDownloads.mockResolvedValue([
      group("clip", "video"),
      group("still", "image"),
      group("edit", "image-edit"),
      group("chat", null),
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    const rowOf = (id: string) => screen.getByText(`someone/sample-GGUF · ${id}`).closest("li") as HTMLElement;
    within(rowOf("clip")).getByText("Video model");
    within(rowOf("still")).getByText("Picture model");
    within(rowOf("edit")).getByText("Picture model");
    expect(within(rowOf("chat")).queryByText(/model$/)).toBeNull();
  });

  // 0.3.0 Voice: a voice model's download says so, and is told apart by the voice model it adds
  // (F8's rule: the id of the model a group adds, `genModelId ?? loraId ?? voiceModelId`). Its id
  // names no file in a repository, so two downloads of one voice model say nothing more.
  it("a voice model's download says so", async () => {
    const group = (id: string, patch: Partial<DownloadGroup>): DownloadGroup => ({
      id,
      repo: "ggml-org/Kokoro-82M-GGUF",
      label: "Kokoro 82M",
      fileCount: 2,
      bytesDone: 0,
      bytesTotal: 270_230_752,
      status: "queued",
      error: null,
      bytesPerSecond: null,
      unverified: false,
      ...patch,
    });
    ipcMock.listDownloads.mockResolvedValue([
      group("again", { voiceModelId: "catalog:kokoro-82m-f32" }),
      group("first", { voiceModelId: "catalog:kokoro-82m-f32", status: "cancelled" }),
      group("chat", { label: "Kokoro-82M-F32.gguf", fileCount: 1 }),
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    const rows = screen.getAllByRole("listitem");
    for (const row of rows.slice(0, 2)) {
      within(row).getByText("Voice model");
      expect(row.querySelector("[data-apart]")).toBeNull();
    }
    expect(within(rows[2]!).queryByText(/model$/)).toBeNull();
  });

  // Task X1: voice models from a search are named after their repository and the backbone's
  // quantisation, and their id (`repo:<hash>`) names no file. The group carries its pair's paths,
  // so two of one name each say what tells them apart: the backbone's place, or the speech
  // part's when both have one backbone. One pair downloaded twice is one model.
  it("two searched voice models of one name each say what tells them apart; one pair twice says nothing", async () => {
    const repo = "someone/Kokoro-82M-GGUF";
    const group = (id: string, patch: Partial<DownloadGroup>): DownloadGroup => ({
      id,
      repo,
      label: "Kokoro 82M Q8_0",
      fileCount: 2,
      bytesDone: 0,
      bytesTotal: 270_230_752,
      status: "queued",
      error: null,
      bytesPerSecond: null,
      unverified: false,
      voiceBackbone: "Kokoro-82M-Q8_0.gguf",
      ...patch,
    });
    ipcMock.listDownloads.mockResolvedValue([
      group("f16", { voiceModelId: "repo:00112233aabbccdd", voiceMmproj: "mmproj-Kokoro-82M-F16.gguf" }),
      group("f32", { voiceModelId: "repo:44556677eeff0011", voiceMmproj: "mmproj-Kokoro-82M-F32.gguf" }),
      group("again", { voiceModelId: "repo:44556677eeff0011", voiceMmproj: "mmproj-Kokoro-82M-F32.gguf", status: "cancelled" }),
      group("folder", { voiceModelId: "repo:8899aabbccddeeff", voiceBackbone: "v2/Kokoro-82M-Q8_0.gguf", voiceMmproj: "v2/mmproj.gguf", label: "Kokoro 82M Q4_0" }),
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    const rows = screen.getAllByRole("listitem");
    within(rows[0]!).getByText("File: mmproj-Kokoro-82M-F16.gguf");
    within(rows[1]!).getByText("File: mmproj-Kokoro-82M-F32.gguf");
    within(rows[2]!).getByText("File: mmproj-Kokoro-82M-F32.gguf");
    expect(rows[3]!.querySelector("[data-apart]")).toBeNull();
  });

  it("two searched voice models of one name with backbones in two folders say their folders", async () => {
    const repo = "someone/Soprano-GGUF";
    const group = (id: string, backbone: string, mmproj: string): DownloadGroup => ({
      id,
      repo,
      label: "Soprano 80M Q8_0",
      fileCount: 2,
      bytesDone: 0,
      bytesTotal: 100_000_000,
      status: "queued",
      error: null,
      bytesPerSecond: null,
      unverified: false,
      voiceModelId: `repo:${id.padEnd(16, "0")}`,
      voiceBackbone: backbone,
      voiceMmproj: mmproj,
    });
    ipcMock.listDownloads.mockResolvedValue([
      group("a", "v1/Soprano-Q8_0.gguf", "v1/mmproj.gguf"),
      group("b", "v1.1/Soprano-Q8_0.gguf", "v1.1/mmproj.gguf"),
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    const rows = screen.getAllByRole("listitem");
    within(rows[0]!).getByText("Folder: v1");
    within(rows[1]!).getByText("Folder: v1.1");
  });

  it("a Studio import shows its name like a downloaded model, with no empty repository before it", async () => {
    // A model file added from this computer whose set-up downloads its extra files: the group
    // has no repository of its own (the backend's import group), only the model's name.
    ipcMock.listDownloads.mockResolvedValue([
      {
        id: "imported",
        repo: "",
        label: "chroma.gguf",
        fileCount: 2,
        bytesDone: 0,
        bytesTotal: 5_000_000_000,
        status: "queued",
        error: null,
        bytesPerSecond: null,
        unverified: false,
        generatorKind: "image",
        genModelId: "local:" + "d".repeat(64),
      },
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    const name = screen.getByText("chroma.gguf");
    expect(name.tagName).toBe("BDI");
    expect(name.textContent).toBe("chroma.gguf");
    expect(screen.queryByText(/^\s*·/)).toBeNull();
    within(name.closest("li") as HTMLElement).getByText("Picture model");
  });

  it("[0.3.0 F4] a gated model's failed download has Open Settings, on the Hugging Face page", async () => {
    const failed = (id: string, code: string, message: string, nextStep: string): DownloadGroup => ({
      id,
      repo: "someone/sample-GGUF",
      label: id,
      fileCount: 1,
      bytesDone: 0,
      bytesTotal: 4_000_000_000,
      status: "error",
      error: { code, message, nextStep, details: "" },
      bytesPerSecond: null,
      unverified: false,
    });
    ipcMock.listDownloads.mockResolvedValue([
      failed(
        "gated",
        "hf_needs_token",
        "This model is gated.",
        "Add a Hugging Face token in Settings → Hugging Face, then resume the download.",
      ),
      failed("full", "disk_full", "The disk is full.", "Free some space, then resume the download."),
    ]);
    const opened: unknown[] = [];
    const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-settings", onOpen);
    try {
      await act(async () => {
        render(<Downloads />);
      });
      const rowOf = (id: string) => screen.getByText(`someone/sample-GGUF · ${id}`).closest("li") as HTMLElement;
      const gated = rowOf("gated");
      within(gated).getByText(
        "This model is gated. Add a Hugging Face token in Settings → Hugging Face, then resume the download.",
      );
      fireEvent.click(within(gated).getByRole("button", { name: "Open Settings" }));
      expect(opened).toEqual(["huggingface"]);
      // Resume is still there for afterwards, and no other failure sends the person to Settings.
      within(gated).getByRole("button", { name: "Resume" });
      within(rowOf("full")).getByText("The disk is full. Free some space, then resume the download.");
      expect(within(rowOf("full")).queryByRole("button", { name: "Open Settings" })).toBeNull();
    } finally {
      window.removeEventListener("app:open-settings", onOpen);
    }
  });

  // Task FW1 (Task M1's review): on a first open, before Studio was opened, nothing had read
  // Studio's local models, so a download of an installed model said nothing of what tells it
  // from another installed one of its name until Studio was opened once.
  it("on a first open, reads Studio's local models so a download of an installed model says what tells it apart", async () => {
    const [first, ...others] = LOCAL.installed;
    const twin = { ...first!, apart: { folder: "fp8" } };
    apiMock.studioLocalModels.mockReset().mockResolvedValue({ ...LOCAL, installed: [twin, ...others] });
    useStudio.setState({ local: null, loaded: false });
    const draftsBefore = useStudio.getState().drafts;
    ipcMock.listDownloads.mockResolvedValue([
      {
        id: "extra",
        repo: "",
        label: "flux.gguf",
        fileCount: 2,
        bytesDone: 0,
        bytesTotal: 5_000_000_000,
        status: "queued",
        error: null,
        bytesPerSecond: null,
        unverified: false,
        generatorKind: "image",
        genModelId: twin.id,
      },
    ]);
    await act(async () => {
      render(<Downloads />);
    });
    within(screen.getByText("flux.gguf").closest("li") as HTMLElement).getByText("Folder: fp8");
    expect(apiMock.studioLocalModels).toHaveBeenCalledTimes(1);
    // Only the list is read: Studio's own first read still picks each tab's model, from the
    // model used last.
    expect(useStudio.getState().drafts).toBe(draftsBefore);
    expect(useStudio.getState().loaded).toBe(false);
  });

  it("does not read Studio's local models again when Studio has read them", async () => {
    useStudio.setState({ local: LOCAL });
    ipcMock.listDownloads.mockResolvedValue([]);
    await act(async () => {
      render(<Downloads />);
    });
    expect(apiMock.studioLocalModels).not.toHaveBeenCalled();
  });
  it("keeps what a download said while the list was still being read", async () => {
    const group: DownloadGroup = {
      id: "d1",
      repo: "someone/model-GGUF",
      label: "model.gguf",
      fileCount: 1,
      bytesDone: 0,
      bytesTotal: 1_000,
      status: "downloading",
      error: null,
      bytesPerSecond: null,
      unverified: false,
    };
    let tell: (g: DownloadGroup) => void = () => undefined;
    ipcMock.onDownloadProgress.mockImplementationOnce((async (f: (g: DownloadGroup) => void) => {
      tell = f;
      return () => undefined;
    }) as never);
    let answer: (g: DownloadGroup[]) => void = () => undefined;
    ipcMock.listDownloads.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    await act(async () => {
      render(<Downloads />);
    });
    await act(async () => tell({ ...group, status: "done", bytesDone: 1_000 }));
    await act(async () => answer([group, { ...group, id: "d2", label: "other.gguf" }]));
    const rows = screen.getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(within(rows[0]!).queryByRole("button", { name: "Cancel" })).toBeNull();
    expect(within(rows[0]!).getByRole("progressbar").getAttribute("aria-valuenow")).toBe("100");
    expect(within(rows[1]!).getByRole("button", { name: "Cancel" })).toBeTruthy();
  });

  it("reads the list only once it listens, so a download that ends in between is not missed", async () => {
    let listening: () => void = () => undefined;
    ipcMock.onDownloadProgress.mockImplementationOnce(
      () => new Promise((resolve) => (listening = () => resolve(() => undefined))),
    );
    ipcMock.listDownloads.mockReset().mockResolvedValue([]);
    await act(async () => {
      render(<Downloads />);
    });
    expect(ipcMock.listDownloads).not.toHaveBeenCalled();
    await act(async () => listening());
    expect(ipcMock.listDownloads).toHaveBeenCalledTimes(1);
  });

  it("pauses and resumes with one button, which keeps the keyboard, and names its bar", async () => {
    const group = {
      id: "g1",
      repo: "someone/sample-GGUF",
      label: "Q4_K_M",
      fileCount: 1,
      bytesDone: 250,
      bytesTotal: 1000,
      status: "downloading" as const,
      error: null,
      bytesPerSecond: null,
      unverified: false,
    };
    let tell: (g: DownloadGroup) => void = () => undefined;
    ipcMock.onDownloadProgress.mockImplementationOnce((async (f: (g: DownloadGroup) => void) => {
      tell = f;
      return () => undefined;
    }) as never);
    ipcMock.listDownloads.mockResolvedValue([group]);
    await act(async () => {
      render(<Downloads />);
    });
    const button = screen.getByRole("button", { name: "Pause" });
    button.focus();
    const bar = screen.getByRole("progressbar", { name: "someone/sample-GGUF · Q4_K_M" });
    expect(bar.getAttribute("aria-valuenow")).toBe("25");
    await act(async () => {
      tell({ ...group, status: "paused" });
    });
    expect(screen.getByRole("button", { name: "Resume" })).toBe(button);
    expect(document.activeElement).toBe(button);
    expect(bar.getAttribute("data-progress")).toBe("paused");
    await act(async () => {
      tell({ ...group, bytesDone: 1000, status: "done" });
    });
    expect(bar.getAttribute("data-progress")).toBe("done");
    expect(document.querySelector('[data-mark="done"]')!.getAttribute("class")).toContain("mark-draw");
  });
});
