import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { CatalogListEntry, ErrorInfo, RepoView, SearchPage } from "../../lib/types";

// [0.4.0 B5] Models → Browse leads with the app's own list for this computer.

const ipcMock = vi.hoisted(() => ({
  isTauri: () => true,
  hubSearch: vi.fn<(text: string, sort: string, all: boolean) => Promise<SearchPage>>(),
  hubSearchNext: vi.fn(),
  hubRepo: vi.fn<(repo: string, ctx: number | null) => Promise<RepoView>>(),
  startDownload: vi.fn(),
  catalogList: vi.fn<(ctx: number | null) => Promise<CatalogListEntry[]>>(),
  startCatalogDownload: vi.fn<(id: string) => Promise<string>>(),
  thisComputer: vi.fn<() => Promise<import("../../lib/types").HardwareLine>>(),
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

function entry(id: string, extra: Partial<CatalogListEntry> = {}): CatalogListEntry {
  return {
    catalog: {
      id,
      name: `Model ${id}`,
      summary: `About ${id}.`,
      source: null,
      goodAt: ["chat"],
      publisher: "Example Labs",
      parameters: 4e9,
      activeParameters: null,
      languages: [],
      released: null,
      capabilities: ["tools"],
      license: null,
    },
    repo: `example/${id}-GGUF`,
    file: `${id}.gguf`,
    quant: "Q4_K_M",
    sizeBytes: 2.5e9,
    fit: null,
    installedPath: null,
    results: [],
    fits: true,
    topPick: false,
    licenceId: "apache-2.0",
    ...extra,
  };
}

const LIST = [entry("a", { topPick: true }), entry("b"), entry("c", { fits: false }), entry("d", { installedPath: "/m/d.gguf" })];

async function show(onStarted = vi.fn()) {
  render(<Browse onStarted={onStarted} />);
  await act(async () => {
    await new Promise((r) => setTimeout(r, 5));
  });
  return onStarted;
}

beforeEach(() => {
  ipcMock.hubSearch.mockResolvedValue({ items: [], next: null });
  ipcMock.catalogList.mockResolvedValue(LIST);
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("Browse's Recommended for this computer", () => {
  it("leads with the models that fit, the top pick first and marked once", async () => {
    await show();
    expect(screen.getByRole("heading", { name: "Recommended for this computer" })).toBeTruthy();
    const cards = [...document.querySelectorAll<HTMLElement>("[data-recommended]")];
    expect(cards.map((c) => c.dataset.recommended)).toEqual(["a", "b", "d"]);
    expect(screen.getAllByText("Top pick")).toHaveLength(1);
    expect(within(cards[0]!).getByText("Top pick")).toBeTruthy();
    expect(cards[0]!.textContent).toContain("2.5 GB");
    expect(cards[0]!.textContent).toContain("Free for any use, including commercial");
    expect(cards[0]!.textContent).toContain("Good at");
  });

  it("shows an installed model as Installed, without Download", async () => {
    await show();
    const d = document.querySelector<HTMLElement>('[data-recommended="d"]')!;
    expect(within(d).getByText("Installed")).toBeTruthy();
    expect(within(d).queryByRole("button", { name: "Download" })).toBeNull();
  });

  it("Download starts the catalog download, then moves to Downloads", async () => {
    ipcMock.startCatalogDownload.mockResolvedValue("g1");
    const onStarted = await show();
    const a = document.querySelector<HTMLElement>('[data-recommended="a"]')!;
    await act(async () => fireEvent.click(within(a).getByRole("button", { name: "Download" })));
    expect(ipcMock.startCatalogDownload).toHaveBeenCalledWith("a");
    expect(onStarted).toHaveBeenCalledTimes(1);
  });

  it("says why a download did not start and keeps the card", async () => {
    ipcMock.startCatalogDownload.mockRejectedValue({ code: "disk_full", message: "Not enough room.", nextStep: "Free some space.", details: "" });
    const onStarted = await show();
    const a = document.querySelector<HTMLElement>('[data-recommended="a"]')!;
    await act(async () => fireEvent.click(within(a).getByRole("button", { name: "Download" })));
    expect(onStarted).not.toHaveBeenCalled();
    expect(within(a).getByText("Not enough room.")).toBeTruthy();
    expect(within(a).getByRole("button", { name: "Download" })).toBeTruthy();
  });

  it("Details opens the repository's page", async () => {
    ipcMock.hubRepo.mockRejectedValue({ code: "network", message: "Offline.", nextStep: "", details: "" });
    await show();
    const a = document.querySelector<HTMLElement>('[data-recommended="a"]')!;
    await act(async () => fireEvent.click(within(a).getByRole("button", { name: "Details" })));
    expect(ipcMock.hubRepo.mock.calls[0]?.[0]).toBe("example/a-GGUF");
  });

  it("typing hides it and the list becomes Found on Hugging Face", async () => {
    await show();
    expect(screen.getByRole("heading", { name: "Popular on Hugging Face" })).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText(/Search models/), { target: { value: "qwen" } });
    expect(screen.queryByRole("heading", { name: "Recommended for this computer" })).toBeNull();
    await act(async () => {
      await new Promise((r) => setTimeout(r, 450));
    });
    expect(screen.getByRole("heading", { name: "Found on Hugging Face" })).toBeTruthy();
  });

  it("still shows the search list when the catalog list cannot be read", async () => {
    ipcMock.catalogList.mockRejectedValue(new Error("nope"));
    ipcMock.hubSearch.mockResolvedValue({
      items: [{ id: "someone/alpha-GGUF", downloads: 10, likes: 1, gated: "no", license: null, lastModified: null, pipelineTag: null }],
      next: null,
    });
    await show();
    expect(screen.queryByRole("heading", { name: "Recommended for this computer" })).toBeNull();
    expect(screen.getByText("someone/alpha-GGUF")).toBeTruthy();
  });

  it("says so when nothing fits", async () => {
    ipcMock.catalogList.mockResolvedValue([entry("c", { fits: false })]);
    await show();
    expect(screen.getByText(/None of the recommended models fits/)).toBeTruthy();
  });

  it("shows four, with Show N more and Show fewer", async () => {
    ipcMock.catalogList.mockResolvedValue(["a", "b", "c", "d", "e", "f"].map((id) => entry(id)));
    await show();
    expect(document.querySelectorAll("[data-recommended]")).toHaveLength(4);
    fireEvent.click(screen.getByRole("button", { name: "Show 2 more" }));
    expect(document.querySelectorAll("[data-recommended]")).toHaveLength(6);
    fireEvent.click(screen.getByRole("button", { name: "Show fewer" }));
    expect(document.querySelectorAll("[data-recommended]")).toHaveLength(4);
  });

  it("shows this computer above the recommendations", async () => {
    ipcMock.thisComputer.mockResolvedValue({
      device: "AMD Radeon RX 7600",
      graphicsBytes: 8 * 1024 ** 3,
      sharedMemory: false,
      ramBytes: 32 * 1024 ** 3,
      freeDiskBytes: 500e9,
    });
    await show();
    const strip = screen.getByRole("list", { name: "This computer" });
    expect(strip.textContent).toContain("AMD Radeon RX 7600 · 8 GB graphics memory");
    const heading = screen.getByRole("heading", { name: "Recommended for this computer" });
    expect(strip.compareDocumentPosition(heading) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("uses Studio's card look and keeps its words", async () => {
    await show();
    const a = document.querySelector<HTMLElement>('[data-recommended="a"]')!;
    expect(a.className).toContain("rounded-2xl");
    expect(a.className).toContain("bg-surface");
    expect(a.className).toContain("shadow-soft");
    expect(a.parentElement?.className).toContain("grid");
    expect(within(a).getByText("Top pick")).toBeTruthy();
    expect(within(a).getByRole("button", { name: "Download" }).className).toContain("btn-primary");
  });

  it("filters recommended models by plain-English goal chips when multiple categories exist", async () => {
    ipcMock.catalogList.mockResolvedValue([
      entry("everyday", {
        catalog: { ...entry("everyday").catalog, goodAt: ["chat"], capabilities: ["tools"] },
        sizeBytes: 3e9,
      }),
      entry("coder", {
        catalog: { ...entry("coder").catalog, goodAt: ["coding"], capabilities: ["thinking"] },
        sizeBytes: 8e9,
      }),
      entry("seer", {
        catalog: { ...entry("seer").catalog, goodAt: ["chat"], capabilities: ["vision"] },
        sizeBytes: 6e9,
      }),
    ]);
    await show();
    expect(document.querySelectorAll("[data-recommended]")).toHaveLength(3);
    fireEvent.click(screen.getByRole("button", { name: "Coding" }));
    expect([...document.querySelectorAll<HTMLElement>("[data-recommended]")].map((el) => el.dataset.recommended)).toEqual([
      "coder",
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Vision" }));
    expect([...document.querySelectorAll<HTMLElement>("[data-recommended]")].map((el) => el.dataset.recommended)).toEqual([
      "seer",
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Fast & light" }));
    expect([...document.querySelectorAll<HTMLElement>("[data-recommended]")].map((el) => el.dataset.recommended)).toEqual([
      "everyday",
    ]);
  });
});
