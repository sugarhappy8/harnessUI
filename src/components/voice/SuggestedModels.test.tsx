import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useVoice } from "../../store/voice";
import { VOICE_POLISH } from "../../lib/words";
import { SuggestedModels } from "./SuggestedModels";

describe("SuggestedModels (FE-H10)", () => {
  beforeEach(() => {
    useVoice.setState({
      error: null,
      modelId: null,
      doneDownloads: [],
      models: {
        installed: [],
        suggested: [
          {
            catalogId: "voice-1",
            name: "Test Voice",
            summary: "Natural English",
            sizeBytes: 100_000_000,
            languages: ["en"],
            clones: false,
            installedId: "installed-1",
            downloadGroup: null,
            topPick: true,
            licence: {
              id: "mit",
              name: "MIT",
              url: "https://opensource.org/license/mit",
              sha256: "0".repeat(64),
              badge: "green",
              commercial: "yes",
              revenueLimitUsd: null,
              excludedRegions: [],
            },
          },
        ],
      } as never,
    });
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("surfaces audio.play() rejections via useVoice.getState().fail and attaches once listeners", async () => {
    const speakSpy = vi.spyOn(useVoice.getState(), "speak").mockResolvedValue(new ArrayBuffer(8));
    const failSpy = vi.spyOn(useVoice.getState(), "fail");
    const addSpy = vi.fn();
    const removeSpy = vi.fn();
    const origAudio = globalThis.Audio;
    const origCreate = URL.createObjectURL;
    const origRevoke = URL.revokeObjectURL;
    URL.createObjectURL = vi.fn(() => "blob:fake-wav");
    URL.revokeObjectURL = vi.fn();

    globalThis.Audio = class MockAudio {
      addEventListener = addSpy;
      removeEventListener = removeSpy;
      pause = vi.fn();
      play = vi.fn(() => Promise.reject(new Error("decode failed")));
    } as unknown as typeof Audio;

    try {
      render(<SuggestedModels />);
      fireEvent.click(screen.getByRole("button", { name: VOICE_POLISH.hearSample }));

      await waitFor(() => expect(speakSpy).toHaveBeenCalledTimes(1));
      await waitFor(() => expect(failSpy).toHaveBeenCalledTimes(1));
      expect((failSpy.mock.calls[0]![0] as Error).message).toBe("decode failed");
      expect(addSpy).toHaveBeenCalledWith("ended", expect.any(Function), { once: true });
      expect(addSpy).toHaveBeenCalledWith("error", expect.any(Function), { once: true });
      expect(removeSpy).toHaveBeenCalledWith("ended", expect.any(Function));
      expect(removeSpy).toHaveBeenCalledWith("error", expect.any(Function));
    } finally {
      globalThis.Audio = origAudio;
      URL.createObjectURL = origCreate;
      URL.revokeObjectURL = origRevoke;
    }
  });
});
