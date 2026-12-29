import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { BackupInspectResult, BackupOverview, BackupProgress, BackupResult } from "../lib/types";
import { EXPORT_WORDS } from "../lib/words";

const ipcMock = vi.hoisted(() => ({
  backupOverview: vi.fn<() => Promise<BackupOverview>>(),
  backupCreate: vi.fn<(includeGallery: boolean) => Promise<BackupResult | null>>(),
  backupInspect: vi.fn<() => Promise<BackupInspectResult | null>>(),
  backupRestore: vi.fn<(token: string) => Promise<void>>(),
  onBackupProgress: vi.fn<(cb: (p: BackupProgress) => void) => Promise<() => void>>(),
  onRestoreProgress: vi.fn<(cb: (p: BackupProgress) => void) => Promise<() => void>>(),
}));

vi.mock("../lib/ipc", () => ipcMock);

const { BackupRestore } = await import("./BackupRestore");

beforeEach(() => {
  vi.clearAllMocks();
  ipcMock.backupOverview.mockResolvedValue({ galleryBytes: 2_500_000, galleryFiles: 4 });
  ipcMock.backupCreate.mockResolvedValue({
    path: "/home/me/Desktop/harnessUI backup 2026-12-16.zip",
    bytes: 5_000_000,
    files: 12,
    missing: 0,
  });
  ipcMock.onBackupProgress.mockResolvedValue(() => {});
  ipcMock.onRestoreProgress.mockResolvedValue(() => {});
});
afterEach(cleanup);

describe("BackupRestore (0.6.5 C2.6)", () => {
  it("shows the backup note before saving", async () => {
    render(<BackupRestore />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.backup }));
    });
    expect(screen.getByText(EXPORT_WORDS.backupNote)).toBeTruthy();
    expect(screen.getByText(EXPORT_WORDS.backupLeavesOut)).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.save }));
    });
    expect(ipcMock.backupCreate).toHaveBeenCalledWith(false);
    expect(await screen.findByRole("status")).toBeTruthy();
  });

  it("leaves the gallery box off each time", async () => {
    render(<BackupRestore />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.backup }));
    });
    const toggle = await screen.findByRole("switch");
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-checked")).toBe("true");

    // Close and reopen -> switch resets to false.
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.cancel }));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.backup }));
    });
    const toggle2 = await screen.findByRole("switch");
    expect(toggle2.getAttribute("aria-checked")).toBe("false");
  });

  it("shows what a backup holds before restoring", async () => {
    ipcMock.backupInspect.mockResolvedValue({
      token: "tok-123",
      info: {
        createdAt: "2026-12-16T12:00:00Z",
        appVersion: "0.6.5",
        chats: 14,
        voices: 2,
        bytes: 4_000_000,
        includesGallery: true,
        tooNew: false,
      },
    });
    render(<BackupRestore />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.restore }));
    });
    expect(await screen.findByText(/14 chats, 2 voices/)).toBeTruthy();
    expect(screen.getByText(EXPORT_WORDS.withGallery)).toBeTruthy();
    expect(screen.getByText(EXPORT_WORDS.restoreAsk)).toBeTruthy();
    expect(screen.getByText(EXPORT_WORDS.restoreSafety)).toBeTruthy();
    expect(screen.getByRole("button", { name: EXPORT_WORDS.restoreButton })).toBeTruthy();
  });

  it("shows the local day the backup was made, as its file name does", async () => {
    const before = process.env.TZ;
    process.env.TZ = "America/New_York";
    try {
      ipcMock.backupInspect.mockResolvedValue({
        token: "tok-123",
        info: {
          createdAt: "2026-12-27T01:00:00.123456789Z",
          appVersion: "0.6.5",
          chats: 14,
          voices: 2,
          bytes: 4_000_000,
          includesGallery: false,
          tooNew: false,
        },
      });
      render(<BackupRestore />);
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.restore }));
      });
      expect((await screen.findByText(/14 chats, 2 voices/)).textContent).toMatch(/\b26\b/);
    } finally {
      if (before === undefined) delete process.env.TZ;
      else process.env.TZ = before;
    }
  });

  it("refuses a backup from a newer version", async () => {
    ipcMock.backupInspect.mockResolvedValue({
      token: "",
      info: {
        createdAt: "2027-01-01T00:00:00Z",
        appVersion: "9.0.0",
        chats: 1,
        voices: 0,
        bytes: 1000,
        includesGallery: false,
        tooNew: true,
      },
    });
    render(<BackupRestore />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.restore }));
    });
    expect(await screen.findByText(EXPORT_WORDS.restoreTooNew)).toBeTruthy();
    expect(screen.queryByRole("button", { name: EXPORT_WORDS.restoreButton })).toBeNull();
  });

  it("says when a file is not a backup", async () => {
    ipcMock.backupInspect.mockRejectedValue({
      code: "backup_broken",
      message: "bad zip",
      nextStep: "",
      details: "",
    });
    render(<BackupRestore />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.restore }));
    });
    expect(await screen.findByText(EXPORT_WORDS.restoreBroken)).toBeTruthy();
    expect(screen.queryByRole("button", { name: EXPORT_WORDS.restoreButton })).toBeNull();
  });

  it("keeps the dialog open while the restore gets ready", async () => {
    let progressCb: ((p: BackupProgress) => void) | null = null;
    ipcMock.onRestoreProgress.mockImplementation(async (cb) => {
      progressCb = cb;
      return () => {};
    });
    ipcMock.backupInspect.mockResolvedValue({
      token: "tok-stay",
      info: {
        createdAt: "2026-12-16T12:00:00Z",
        appVersion: "0.6.5",
        chats: 3,
        voices: 1,
        bytes: 1_000_000,
        includesGallery: false,
        tooNew: false,
      },
    });
    ipcMock.backupRestore.mockReturnValue(new Promise(() => {}));

    render(<BackupRestore />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.restore }));
    });
    await act(async () => {
      fireEvent.click(await screen.findByRole("button", { name: EXPORT_WORDS.restoreButton }));
    });
    await act(async () => {
      progressCb?.({ done: 50, total: 100 });
    });
    await waitFor(() => expect(screen.getByText(EXPORT_WORDS.preparing(50))).toBeTruthy());
    // Cancel/Close is hidden while preparing and Escape does not close the dialog.
    expect(screen.queryByRole("button", { name: EXPORT_WORDS.cancel })).toBeNull();
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(screen.getByRole("dialog")).toBeTruthy();
  });
});
