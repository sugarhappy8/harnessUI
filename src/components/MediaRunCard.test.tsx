import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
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
import { MEDIA_CARD } from "../lib/words";
import { useApp } from "../store/app";
import { useStudio } from "../store/studio";
import { RUN } from "./studio/fixtures/models";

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
  afterEach(cleanup);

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

  const voiceCall = () =>
    makeCall({ name: "make_voice_clip", text: "Started making a voice clip in Voice (clip cl-42)." });

  it("says a deleted picture, video or clip is gone, and that one could not be read, with no spinner", async () => {
    vi.mocked(studioApi.studioRun).mockResolvedValue(null);
    vi.mocked(voiceApi.voiceClip).mockResolvedValue(null);
    const view = render(
      <>
        {mediaRunCardExtra(makeCall({}))}
        {mediaRunCardExtra(makeCall({ name: "make_clip" }))}
        {mediaRunCardExtra(voiceCall())}
      </>,
    );
    await screen.findByText(MEDIA_CARD.pictureGone);
    await screen.findByText(MEDIA_CARD.videoGone);
    await screen.findByText(MEDIA_CARD.clipGone);
    expect(view.container.querySelector(".animate-spin")).toBeNull();
    view.unmount();
    vi.mocked(studioApi.studioRun).mockRejectedValue(new Error("no"));
    vi.mocked(voiceApi.voiceClip).mockRejectedValue(new Error("no"));
    render(
      <>
        {mediaRunCardExtra(makeCall({}))}
        {mediaRunCardExtra(voiceCall())}
      </>,
    );
    await screen.findByText(MEDIA_CARD.pictureUnread);
    await screen.findByText(MEDIA_CARD.clipUnread);
  });

  it("says why Send to chat failed", async () => {
    vi.mocked(studioApi.studioRun).mockResolvedValue(RUN);
    vi.mocked(studioApi.studioOutputBytes).mockReturnValue(new Promise(() => undefined));
    const before = useStudio.getState().sendToChat;
    const why = { code: "missing", message: "The file is gone.", nextStep: "", details: "" };
    useStudio.setState({ sendToChat: vi.fn(() => Promise.reject(why)) });
    render(<>{mediaRunCardExtra(makeCall({}))}</>);
    fireEvent.click(await screen.findByRole("button", { name: "Send to chat" }));
    await waitFor(() => expect(useApp.getState().error).toMatchObject(why));
    useStudio.setState({ sendToChat: before });
    useApp.setState({ error: null });
  });

  it("returns null on error tool results", () => {
    expect(mediaRunCardExtra(makeCall({ status: "error" }))).toBeNull();
  });
});
