import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ErrorInfo, HardwareLine, RepoView, SearchPage } from "../../lib/types";

const ipcMock = vi.hoisted(() => ({
  isTauri: () => true,
  hubSearch: vi.fn<(text: string, sort: string, all: boolean) => Promise<SearchPage>>(),
  hubSearchNext: vi.fn<(next: string) => Promise<SearchPage>>(),
  hubRepo: vi.fn<(repo: string, ctx: number | null) => Promise<RepoView>>(),
  catalogList: vi.fn(async () => []),
  thisComputer: vi.fn<() => Promise<HardwareLine>>(),
  startDownload: vi.fn(),
}));
vi.mock("../../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("../../store/app", () => ({
  toErrorInfo: (e: unknown) =>
    typeof e === "object" && e !== null && "code" in e
      ? (e as ErrorInfo)
      : { code: "unexpected", message: String(e), nextStep: "", details: "" },
}));

const { Browse } = await import("./Browse");

async function show() {
  render(<Browse onStarted={() => undefined} />);
  await act(async () => {
    await new Promise((r) => setTimeout(r, 10));
  });
}

describe("Models → Browse Show chips and GGUF link (0.6.5 B17.3)", () => {
  beforeEach(() => {
    ipcMock.hubSearch.mockResolvedValue({
      items: [{ id: "someone/alpha-GGUF", downloads: 10, likes: 1, gated: "no", license: null, lastModified: null, pipelineTag: null }],
      next: null,
    });
    ipcMock.thisComputer.mockResolvedValue({
      device: "AMD Radeon RX 7600",
      graphicsBytes: 8 * 1024 ** 3,
      sharedMemory: false,
      ramBytes: 32 * 1024 ** 3,
      freeDiskBytes: 500e9,
    });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("offers Chat, Voice and Pictures instead of the GGUF checkbox", async () => {
    await show();
    expect(screen.queryByRole("checkbox")).toBeNull();
    const group = screen.getByRole("group", { name: "Show" });
    const buttons = within(group).getAllByRole("button");
    expect(buttons.map((b) => b.textContent)).toEqual(["Chat", "Voice", "Pictures"]);
    expect(buttons[0]!.getAttribute("aria-pressed")).toBe("true");
  });

  it("sends you to Voice's Get models from the Voice chip", async () => {
    const details: unknown[] = [];
    const onVoice = (e: Event) => details.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-voice", onVoice);
    try {
      await show();
      fireEvent.click(within(screen.getByRole("group", { name: "Show" })).getByRole("button", { name: "Voice" }));
      expect(screen.getByText("Models that speak or listen are found and kept in Voice.")).toBeTruthy();
      expect(screen.queryByRole("textbox", { name: "Search Hugging Face" })).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Open Voice's Get models" }));
      expect(details).toEqual(["models"]);
    } finally {
      window.removeEventListener("app:open-voice", onVoice);
    }
  });

  it("sends you to Studio from the Pictures chip", async () => {
    const details: unknown[] = [];
    const onStudio = (e: Event) => details.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-studio", onStudio);
    try {
      await show();
      fireEvent.click(within(screen.getByRole("group", { name: "Show" })).getByRole("button", { name: "Pictures" }));
      expect(screen.getByText("Picture and video models are found and kept in Studio.")).toBeTruthy();
      expect(screen.queryByRole("textbox", { name: "Search Hugging Face" })).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Open Studio's Get models" }));
      expect(details).toEqual(["local"]);
    } finally {
      window.removeEventListener("app:open-studio", onStudio);
    }
  });

  it("shows every GGUF repository from the link", async () => {
    await show();
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith("", "downloads", false);
    fireEvent.click(screen.getByRole("button", { name: "Show every GGUF repository" }));
    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith("", "downloads", true);
    fireEvent.click(screen.getByRole("button", { name: "Show chat models only" }));
    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith("", "downloads", false);
  });
});
