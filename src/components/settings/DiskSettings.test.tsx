// [0.7.0 B19] Tests for Settings -> Models and disk and relative last-used wording.
import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { DiskSettings } from "./DiskSettings";
import { DISK_WORDS, lastUsedWords } from "../../lib/words";
import * as ipc from "../../lib/ipc";
import type { DiskOverview } from "../../lib/types";

vi.mock("../../lib/ipc", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/ipc")>();
  return {
    ...actual,
    diskOverview: vi.fn(),
    listInstalledModels: vi.fn(async () => []),
  };
});

const SAMPLE: DiskOverview = {
  modelsDir: "/models",
  freeBytes: 50_000_000_000,
  totalBytes: 8_000_000_000,
  otherBytes: 120_000_000,
  groups: [
    {
      kind: "chat",
      bytes: 4_000_000_000,
      items: [
        {
          id: "1",
          name: "Qwen3-8B",
          sizeBytes: 4_000_000_000,
          shared: false,
          outside: false,
          lastUsedAt: Date.now(),
          lastUseRecorded: true,
          inUse: true,
          lora: false,
          upscaler: false,
        },
        {
          id: "2",
          name: "Imported.gguf",
          sizeBytes: 2_000_000_000,
          shared: false,
          outside: true,
          lastUsedAt: null,
          lastUseRecorded: true,
          inUse: false,
          lora: false,
          upscaler: false,
        },
      ],
    },
    {
      kind: "pictures",
      bytes: 3_880_000_000,
      items: [
        {
          id: "flux",
          name: "FLUX.1 schnell",
          sizeBytes: 3_880_000_000,
          shared: true,
          outside: false,
          lastUsedAt: Date.now() - 86_400_000,
          lastUseRecorded: true,
          inUse: false,
          lora: false,
          upscaler: false,
        },
      ],
    },
    { kind: "voice", bytes: 0, items: [] },
    {
      kind: "speech",
      bytes: 0,
      items: [
        {
          id: "asr",
          name: "Qwen3 ASR",
          sizeBytes: 500_000_000,
          shared: false,
          outside: false,
          lastUsedAt: null,
          lastUseRecorded: false,
          inUse: false,
          lora: false,
          upscaler: false,
        },
      ],
    },
  ],
};

describe("DiskSettings (0.7.0 B19)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(ipc.diskOverview).mockResolvedValue(SAMPLE);
  });

  it("renders total, free space, shared/outside/in-use badges, other files, and Not recorded", async () => {
    render(<DiskSettings />);
    await waitFor(() => expect(screen.getByText(/Qwen3-8B/)).toBeTruthy());
    expect(screen.getByText(DISK_WORDS.inUse)).toBeTruthy();
    expect(screen.getByText(DISK_WORDS.shared)).toBeTruthy();
    expect(screen.getByText(DISK_WORDS.elsewhere)).toBeTruthy();
    expect(screen.getByText(DISK_WORDS.other)).toBeTruthy();
    expect(screen.getByText(new RegExp(DISK_WORDS.lastUsed.notRecorded))).toBeTruthy();
  });

  it("formats lastUsedWords across day/week/month/year/never/notRecorded ranges", () => {
    const now = new Date(2026, 11, 18, 12, 0, 0).getTime();
    const day = 86_400_000;
    expect(lastUsedWords(now, true, now)).toBe("Today");
    expect(lastUsedWords(now - day, true, now)).toBe("Yesterday");
    expect(lastUsedWords(now - 3 * day, true, now)).toBe("3 days ago");
    expect(lastUsedWords(now - 21 * day, true, now)).toBe("3 weeks ago");
    expect(lastUsedWords(now - 90 * day, true, now)).toBe("3 months ago");
    expect(lastUsedWords(now - 400 * day, true, now)).toBe("Over a year ago");
    expect(lastUsedWords(null, true, now)).toBe("Never");
    expect(lastUsedWords(now, false, now)).toBe("Not recorded");
  });
});
