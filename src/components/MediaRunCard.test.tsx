import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { mediaRunCardExtra, parseMediaLink } from "./MediaRunCard";
import type { ToolCallView } from "./ToolCallCard";

vi.mock("./studio/api", () => ({
  studioRun: vi.fn(),
  studioOutputBytes: vi.fn(),
  onStudioProgress: vi.fn(() => Promise.resolve(() => {})),
}));

vi.mock("./voice/api", () => ({
  voiceClip: vi.fn(),
  voiceClipBytes: vi.fn(),
  onVoiceClip: vi.fn(() => Promise.resolve(() => {})),
}));

import * as studioApi from "./studio/api";
import * as voiceApi from "./voice/api";

function makeCall(overrides: Partial<ToolCallView>): ToolCallView {
  return {
    callId: "c1",
    name: "make_picture",
    arguments: { prompt: "a lighthouse" },
    recovered: false,
    status: "ok",
    text: "Started making a picture in Studio (run r-123). It will show in this chat when it is ready.",
    ...overrides,
  };
}

describe("MediaRunCard (0.7.0 C6)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("parses run and clip IDs from the anchored first line across restarts", () => {
    expect(parseMediaLink("Started making a picture in Studio (run abc-123).\nMore text")).toEqual({
      kind: "run",
      id: "abc-123",
    });
    expect(parseMediaLink("Started making a voice clip in Voice (clip cl-9).")).toEqual({
      kind: "clip",
      id: "cl-9",
    });
    expect(parseMediaLink("Something else entirely")).toBeNull();
  });

  it("renders a working Studio card for a make_picture result", async () => {
    vi.mocked(studioApi.studioRun).mockResolvedValue({
      id: "r-123",
      seq: 1,
      kind: "image",
      runsOn: "local",
      providerId: null,
      providerName: "This computer",
      providerHost: "",
      upstream: null,
      model: "klein",
      modelLabel: "Klein",
      prompt: "a lighthouse",
      params: {},
      extra: {},
      routing: null,
      refs: [],
      status: "running",
      watching: true,
      stale: false,
      remoteId: null,
      progress: 0.5,
      estimateUsd: 0,
      costUsd: null,
      error: null,
      createdAt: 1,
      startedAt: 1,
      finishedAt: null,
      outputs: [],
      queuePosition: null,
      eta: null,
      local: null,
    });
    render(<>{mediaRunCardExtra(makeCall({}))}</>);
    await waitFor(() => {
      expect(screen.getByText(/Making picture in Studio · 50%/)).toBeTruthy();
    });
    expect(screen.getByRole("button", { name: /Open in Studio/i })).toBeTruthy();
  });

  it("renders a working Voice card for a make_voice_clip result", async () => {
    vi.mocked(voiceApi.voiceClip).mockResolvedValue({
      id: "cl-42",
      seq: 1,
      text: "Hello world",
      firstLine: "Hello world",
      modelId: "m1",
      modelName: "Chatterbox",
      voiceLabel: "Sam",
      state: "working",
      piecesDone: 1,
      piecesTotal: 3,
      seconds: 2.0,
      error: null,
      notes: [],
      createdAt: "2026-01-01T00:00:00.000Z",
    });
    render(
      <>
        {mediaRunCardExtra(
          makeCall({
            name: "make_voice_clip",
            text: "Started making a voice clip in Voice (clip cl-42).",
          }),
        )}
      </>,
    );
    await waitFor(() => {
      expect(screen.getByText(/Making voice clip · 1 of 3/)).toBeTruthy();
    });
  });

  it("returns null on error tool results", () => {
    expect(mediaRunCardExtra(makeCall({ status: "error" }))).toBeNull();
  });
});
