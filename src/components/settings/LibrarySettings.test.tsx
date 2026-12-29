// [0.6.5 C1.7] Tests for Settings → Library and reusable LibraryFolderList.
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { LibraryChangedEvent, LibraryStatus } from "../../lib/types";
import { LIBRARY_WORDS } from "../../lib/words";

let changedListener: ((ev: LibraryChangedEvent) => void) | null = null;
const libraryStatusMock = vi.fn();
const libraryAddFolderMock = vi.fn();
const libraryRemoveFolderMock = vi.fn();
const librarySetPausedMock = vi.fn();
const libraryRescanMock = vi.fn();
const libraryFilesMock = vi.fn();
const libraryDeleteIndexMock = vi.fn();
const libraryModelDownloadMock = vi.fn();
const libraryModelRemoveMock = vi.fn();

vi.mock("../../lib/ipc", () => ({
  libraryStatus: (...a: unknown[]) => libraryStatusMock(...a),
  libraryAddFolder: (...a: unknown[]) => libraryAddFolderMock(...a),
  libraryRemoveFolder: (...a: unknown[]) => libraryRemoveFolderMock(...a),
  librarySetPaused: (...a: unknown[]) => librarySetPausedMock(...a),
  libraryRescan: (...a: unknown[]) => libraryRescanMock(...a),
  libraryFiles: (...a: unknown[]) => libraryFilesMock(...a),
  libraryDeleteIndex: (...a: unknown[]) => libraryDeleteIndexMock(...a),
  libraryModelDownload: (...a: unknown[]) => libraryModelDownloadMock(...a),
  libraryModelRemove: (...a: unknown[]) => libraryModelRemoveMock(...a),
  onLibraryChanged: vi.fn(async (cb: (ev: LibraryChangedEvent) => void) => {
    changedListener = cb;
    return () => {
      if (changedListener === cb) changedListener = null;
    };
  }),
}));

const { LibrarySettings } = await import("./LibrarySettings");

function makeStatus(overrides: Partial<LibraryStatus> = {}): LibraryStatus {
  return {
    libraryId: 1,
    model: { state: "notOffered" },
    reranker: { state: "notOffered" },
    folders: [
      { id: 10, name: "Work", path: "/home/me/Documents/Work", ready: 812, skipped: 10, failed: 4, missing: false },
      { id: 11, name: "Notes", path: "/home/me/Notes", ready: 95, skipped: 0, failed: 0, missing: false },
    ],
    state: "reading",
    done: 120,
    total: 900,
    passages: 4200,
    lastCheckedAt: Date.now() - 120_000,
    ...overrides,
  };
}

describe("LibrarySettings (0.6.5 C1.7)", () => {
  afterEach(() => {
    cleanup();
    changedListener = null;
    vi.clearAllMocks();
  });

  it("renders folders, reading progress, pause/resume, skipped files, and confirmed removal", async () => {
    const initial = makeStatus();
    libraryStatusMock.mockResolvedValue(initial);
    librarySetPausedMock.mockResolvedValue(makeStatus({ state: "paused" }));
    libraryFilesMock.mockImplementation(async (filter: string) =>
      filter === "skipped"
        ? [{ docId: 1, folderName: "Work", relPath: "scan.pdf", kind: "pdf", state: "skipped", reason: "scanned" }]
        : [],
    );
    libraryRemoveFolderMock.mockResolvedValue(undefined);
    libraryDeleteIndexMock.mockResolvedValue(undefined);

    await act(async () => {
      render(<LibrarySettings />);
    });

    expect(screen.getByText(LIBRARY_WORDS.intro)).toBeTruthy();
    expect(screen.getByText(LIBRARY_WORDS.privacy)).toBeTruthy();
    expect(screen.getByText(LIBRARY_WORDS.noOffer)).toBeTruthy();
    expect(screen.getByText("Work")).toBeTruthy();
    expect(screen.getByText("Notes")).toBeTruthy();
    expect(screen.getByText(LIBRARY_WORDS.reading(120, 900))).toBeTruthy();
    expect(screen.getByText(LIBRARY_WORDS.skipped(14))).toBeTruthy();

    // Pause reading
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: LIBRARY_WORDS.pause }));
    });
    expect(librarySetPausedMock).toHaveBeenCalledWith(true);
    expect(screen.getByText(LIBRARY_WORDS.paused)).toBeTruthy();

    // Show skipped files
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: LIBRARY_WORDS.showWhich }));
    });
    expect(libraryFilesMock).toHaveBeenCalledWith("skipped", 0, 200, 1);
    expect(screen.getByText("Work/scan.pdf")).toBeTruthy();
    expect(screen.getByText(LIBRARY_WORDS.reason.scanned)).toBeTruthy();

    // Remove folder asks first, then confirms
    const removeButtons = screen.getAllByRole("button", { name: LIBRARY_WORDS.remove });
    fireEvent.click(removeButtons[0]!);
    const removePrompt = screen.getByText(LIBRARY_WORDS.removeAsk("Work")).closest("div")!;
    const confirmRemoveBtn = Array.from(removePrompt.querySelectorAll("button")).find(
      (b) => b.textContent === LIBRARY_WORDS.remove,
    )!;
    await act(async () => {
      fireEvent.click(confirmRemoveBtn);
    });
    expect(libraryRemoveFolderMock).toHaveBeenCalledWith(10);

    // Delete the index asks first, then confirms
    fireEvent.click(screen.getByRole("button", { name: LIBRARY_WORDS.deleteIndex }));
    expect(screen.getByText(LIBRARY_WORDS.deleteIndexAsk)).toBeTruthy();
    const confirmDeleteBtn = screen.getAllByRole("button", { name: LIBRARY_WORDS.deleteIndex }).at(-1)!;
    await act(async () => {
      fireEvent.click(confirmDeleteBtn);
    });
    expect(libraryDeleteIndexMock).toHaveBeenCalled();
  });

  it("shows offered embedding model download button and live library-changed updates", async () => {
    libraryStatusMock.mockResolvedValue(
      makeStatus({
        model: { state: "offered", name: "bge-m3", size: 350_000_000 },
        reranker: { state: "offered", name: "bge-reranker", size: 120_000_000 },
        state: "needsModel",
      }),
    );
    libraryModelDownloadMock.mockResolvedValue("grp-1");

    await act(async () => {
      render(<LibrarySettings />);
    });

    expect(screen.getByText(LIBRARY_WORDS.needsModel)).toBeTruthy();
    const getButtons = screen.getAllByRole("button", { name: /Get the library model/ });
    expect(getButtons.length).toBe(2);

    await act(async () => {
      fireEvent.click(getButtons[0]!);
    });
    expect(libraryModelDownloadMock).toHaveBeenCalledWith("embed");

    // Live progress event updates counters without refetching until idle.
    await act(async () => {
      changedListener?.({ state: "reading", done: 42, total: 100 });
    });
    expect(screen.getByText(LIBRARY_WORDS.reading(42, 100))).toBeTruthy();
  });

  it("follows the model's download to its end, then has the folders read", async () => {
    vi.useFakeTimers();
    try {
      libraryStatusMock.mockResolvedValue(makeStatus({ model: { state: "downloading", pct: 0 }, state: "needsModel" }));
      libraryRescanMock.mockResolvedValue(
        makeStatus({ model: { state: "ready", name: "bge-m3", size: 350_000_000, dev: false }, state: "needsModel" }),
      );
      await act(async () => {
        render(<LibrarySettings />);
      });
      expect(screen.getByText(LIBRARY_WORDS.gettingModel(0))).toBeTruthy();
      libraryStatusMock.mockResolvedValue(makeStatus({ model: { state: "downloading", pct: 60 }, state: "needsModel" }));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(3000);
      });
      expect(screen.getByText(LIBRARY_WORDS.gettingModel(60))).toBeTruthy();
      expect(libraryRescanMock).not.toHaveBeenCalled();
      libraryStatusMock.mockResolvedValue(
        makeStatus({ model: { state: "ready", name: "bge-m3", size: 350_000_000, dev: false }, state: "needsModel" }),
      );
      await act(async () => {
        await vi.advanceTimersByTimeAsync(3000);
      });
      expect(screen.getByText("bge-m3")).toBeTruthy();
      const asked = libraryStatusMock.mock.calls.length;
      await act(async () => {
        await vi.advanceTimersByTimeAsync(30_000);
      });
      // Asked for no more, and the reading started once.
      expect(libraryStatusMock.mock.calls.length).toBe(asked);
      expect(libraryRescanMock).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("a download that does not move is asked for less and less often, and never has the folders looked through", async () => {
    vi.useFakeTimers();
    try {
      libraryStatusMock.mockResolvedValue(makeStatus({ reranker: { state: "downloading", pct: 40 } }));
      await act(async () => {
        render(<LibrarySettings />);
      });
      libraryStatusMock.mockClear();
      await act(async () => {
        await vi.advanceTimersByTimeAsync(5 * 60_000);
      });
      const asked = libraryStatusMock.mock.calls;
      expect(asked.length).toBeGreaterThan(5);
      expect(asked.length).toBeLessThan(25);
      // The second word is "and look through the folders again if the last look is old".
      expect(asked.every(([, rescan]) => rescan === false)).toBe(true);
      // It moves again: it is followed closely again.
      libraryStatusMock.mockImplementation(async () =>
        makeStatus({ reranker: { state: "downloading", pct: libraryStatusMock.mock.calls.length % 100 } }),
      );
      await act(async () => {
        await vi.advanceTimersByTimeAsync(20_000);
      });
      libraryStatusMock.mockClear();
      await act(async () => {
        await vi.advanceTimersByTimeAsync(20_000);
      });
      expect(libraryStatusMock.mock.calls.length).toBeGreaterThanOrEqual(7);
    } finally {
      vi.useRealTimers();
    }
  });

  it("a read that failed leaves no shape of what never comes, also once its message is dismissed", async () => {
    libraryStatusMock.mockRejectedValue({ kind: "other", message: "The library could not be read." });
    const { container } = render(<LibrarySettings />);
    expect(container.querySelector(".skeleton")).not.toBeNull();
    fireEvent.click(await screen.findByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/could not be read/)).toBeNull();
    expect(container.querySelector(".skeleton")).toBeNull();
  });

  it("the end of a check asks for no other one", async () => {
    libraryStatusMock.mockResolvedValue(makeStatus());
    await act(async () => {
      render(<LibrarySettings />);
    });
    libraryStatusMock.mockClear();
    await act(async () => {
      changedListener?.({ state: "idle", done: 3, total: 3 });
    });
    // The second word is "and look through the folders again if the last look is old".
    expect(libraryStatusMock.mock.calls).toEqual([[undefined, false]]);
  });

  it("says that the model could not start, and how many files wait", async () => {
    const model = { state: "ready", name: "bge-m3", size: 350_000_000, dev: false } as const;
    const waiting = makeStatus({ model, state: "needsModel", done: 5, total: 8 });
    libraryStatusMock.mockResolvedValue(waiting);
    libraryRescanMock.mockResolvedValue(waiting);
    await act(async () => {
      render(<LibrarySettings />);
    });
    // The model has only just come, and reading has not begun.
    expect(screen.queryByText(LIBRARY_WORDS.cannotStart(3))).toBeNull();
    await act(async () => {
      changedListener?.({ state: "needsModel", done: 5, total: 8, cannotStart: true });
    });
    expect(screen.getByText(LIBRARY_WORDS.cannotStart(3))).toBeTruthy();
    await act(async () => {
      changedListener?.({ state: "reading", done: 5, total: 8 });
    });
    expect(screen.queryByText(LIBRARY_WORDS.cannotStart(3))).toBeNull();
  });

  it("lists every failed file, page by page, after the skipped ones", async () => {
    libraryStatusMock.mockResolvedValue(makeStatus());
    const all = (state: "skipped" | "failed", n: number) =>
      Array.from({ length: n }, (_, i) => ({
        docId: (state === "failed" ? 10_000 : 0) + i,
        folderName: "Work",
        relPath: `${state}-${i}.pdf`,
        kind: "pdf",
        state,
        reason: null,
      }));
    const files = { skipped: all("skipped", 250), failed: all("failed", 350) };
    libraryFilesMock.mockImplementation(async (filter: "skipped" | "failed", offset: number, limit: number) =>
      files[filter].slice(offset, offset + limit),
    );
    await act(async () => {
      render(<LibrarySettings />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: LIBRARY_WORDS.showWhich }));
    });
    for (let i = 0; i < 2; i++) {
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Show more" }));
      });
    }
    expect(screen.getByText("Work/skipped-249.pdf")).toBeTruthy();
    expect(screen.getByText("Work/failed-349.pdf")).toBeTruthy();
    expect(document.querySelectorAll("li p.break-all")).toHaveLength(600);
    expect(screen.queryByRole("button", { name: "Show more" })).toBeNull();
  });
});
