import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { PackInfo, PackProgress } from "../lib/types";

const ipcMock = vi.hoisted(() => ({
  listPacks: vi.fn<() => Promise<PackInfo[]>>(),
  removePack: vi.fn<(id: string, olderOnly?: boolean) => Promise<void>>(async () => undefined),
  onPackProgress: vi.fn<(f: (p: PackProgress) => void) => Promise<() => void>>(async () => () => undefined),
  downloadPack: vi.fn(async () => undefined),
  cancelPackDownload: vi.fn(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const { BackendDownloads } = await import("./BackendDownloads");

function pack(patch: Partial<PackInfo> = {}): PackInfo {
  return {
    id: "cuda",
    title: "NVIDIA CUDA 13",
    backend: "cuda",
    requirements: "NVIDIA RTX 30 series or newer",
    licenseName: "NVIDIA licence",
    licenseUrl: "https://example.org/licence",
    downloadBytes: 653_269_378,
    state: "notInstalled",
    bytesDone: 0,
    olderBytes: 0,
    available: true,
    reason: null,
    ...patch,
  };
}

async function show(packs: PackInfo[]) {
  ipcMock.listPacks.mockResolvedValue(packs);
  await act(async () => {
    render(<BackendDownloads onChanged={() => undefined} />);
  });
}

beforeEach(() => {
  ipcMock.removePack.mockClear();
});
afterEach(cleanup);

// In the app the box is tauri-plugin-dialog's: window.confirm returns a Promise of the answer,
// not the answer. Remove waits for it.
describe("removing an installed backend", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("keeps it when the app's confirm box is answered Cancel", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(false);
    await show([pack({ state: "installed" })]);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove NVIDIA CUDA 13" }));
    });
    expect(confirm).toHaveBeenCalledWith("Remove the NVIDIA CUDA 13 backend? You can download it again later.");
    expect(ipcMock.removePack).not.toHaveBeenCalled();
  });

  it("removes it once when the app's confirm box is answered OK", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(true);
    await show([pack({ state: "installed" })]);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove NVIDIA CUDA 13" }));
    });
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(ipcMock.removePack).toHaveBeenCalledTimes(1);
    expect(ipcMock.removePack).toHaveBeenCalledWith("cuda");
  });
});

describe("cancelling a download", () => {
  it("says so when the download could not be cancelled", async () => {
    ipcMock.cancelPackDownload.mockRejectedValueOnce({
      code: "pack_cancel_failed",
      message: "The download could not be cancelled.",
      nextStep: "Try again.",
      details: "",
    });
    await show([pack({ state: "downloading" })]);
    expect(screen.queryByRole("alert")).toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    });
    expect(ipcMock.cancelPackDownload).toHaveBeenCalledWith("cuda");
    expect(screen.getByRole("alert").textContent).toContain("The download could not be cancelled.");
  });
});

describe("a download from an older build of the app", () => {
  it("says nothing when there is none", async () => {
    await show([pack()]);
    expect(screen.queryByText(/older/i)).toBeNull();
    expect(screen.queryByRole("button", { name: /old/i })).toBeNull();
  });

  /** An app update moves the build; the folder carries it. Nothing says why the pick fails. */
  it("says it can't be used and to download it again, when the new build is not there", async () => {
    await show([pack({ olderBytes: 700_000_000 })]);
    expect(
      screen.getByText(/download on this computer is from an older version of the app, so it can't be used/i),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Download" })).toBeTruthy();
  });

  it("offers to remove the old one, and removes only the older builds", async () => {
    await show([pack({ olderBytes: 700_000_000 })]);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove the old NVIDIA CUDA 13 download" }));
    });
    expect(ipcMock.removePack).toHaveBeenCalledWith("cuda", true);
    // The list is asked again so the line goes.
    expect(ipcMock.listPacks.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it("says what the old one still takes when the new build is installed, and keeps Remove for the new one", async () => {
    await show([pack({ state: "installed", olderBytes: 1_000_000_000 })]);
    expect(screen.getByText(/older download from before the update still takes up 1\.0 GB/i)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Remove the old NVIDIA CUDA 13 download" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Remove NVIDIA CUDA 13" })).toBeTruthy();
  });
});

/** The line under the ROCm row, word for word (PACKS.rocmVsVulkan in words.ts). */
const ROCM_LINE = "Vulkan is usually faster for replies on this card; ROCm mostly helps long prompts and Inkling 2.";

/** The ROCm pack as llama.lock.json lists it; offered unless the test says otherwise. */
function rocm(patch: Partial<PackInfo> = {}): PackInfo {
  return pack({
    id: "rocm",
    title: "AMD ROCm (RX 9000 series)",
    backend: "rocm",
    requirements: "AMD Radeon RX 9000 series (gfx1200/gfx1201) on Windows 11 25H2 with a current Adrenalin driver",
    licenseName: "llama.cpp MIT; ROCm components MIT, BSD-2-Clause, Apache-2.0 with LLVM exception, NCSA",
    licenseUrl: "https://rocm.docs.amd.com/en/latest/about/license.html",
    downloadBytes: 697_776_569,
    ...patch,
  });
}

describe("the ROCm download", () => {
  it("explains Vulkan and ROCm under the ROCm download", async () => {
    // The line sits under the ROCm row in every state the pack can be in, and never under CUDA's row.
    for (const state of ["notInstalled", "partial", "downloading", "installed"] as const) {
      await show([pack(), rocm({ state })]);
      const cudaRow = screen.getByText("NVIDIA CUDA 13").closest("li") as HTMLElement;
      const rocmRow = screen.getByText("AMD ROCm (RX 9000 series)").closest("li") as HTMLElement;
      expect(within(rocmRow).getByText(ROCM_LINE)).toBeTruthy();
      expect(within(cudaRow).queryByText(ROCM_LINE)).toBeNull();
      cleanup();
    }
  });
});

describe("starting a download", () => {
  async function accept() {
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Download" }));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept and download" }));
    });
  }

  it("is not shown as running when it ended before the command's answer", async () => {
    let tell: (p: PackProgress) => void = () => undefined;
    ipcMock.onPackProgress.mockImplementationOnce(async (f) => {
      tell = f;
      return () => undefined;
    });
    ipcMock.downloadPack.mockImplementationOnce(async () => {
      tell({
        id: "cuda",
        done: 0,
        total: 653_269_378,
        unpacking: false,
        finished: true,
        error: { code: "pack", message: "The folder's path is too long.", nextStep: "", details: "" },
      });
    });
    await show([pack()]);
    await accept();
    expect(ipcMock.downloadPack).toHaveBeenCalledWith("cuda", true);
    expect(screen.getByRole("alert").textContent).toContain("The folder's path is too long.");
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    expect(screen.getByRole("button", { name: "Download" })).toBeTruthy();
  });

  it("is not shown as running when the command was refused", async () => {
    ipcMock.downloadPack.mockRejectedValueOnce({ code: "bad", message: "It was refused.", nextStep: "", details: "" });
    await show([pack()]);
    await accept();
    expect(screen.getByRole("alert").textContent).toContain("It was refused.");
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.getByRole("button", { name: "Download" })).toBeTruthy();
  });
});
