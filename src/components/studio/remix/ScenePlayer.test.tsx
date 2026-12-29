import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Tooltip } from "radix-ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useRemix } from "../../../store/remix";
import { useStudio } from "../../../store/studio";
import * as api from "../api";
import { detectMediaMime } from "../results";
import type { RemixClip } from "../types";
import { ScenePlayer } from "./ScenePlayer";

vi.mock("../api");

const INITIAL_REMIX = useRemix.getState();
const INITIAL_STUDIO = useStudio.getState();

function makeClip(overrides: Partial<RemixClip> = {}): RemixClip {
  return {
    id: "clip-1",
    projectId: "proj-1",
    position: 0,
    runId: "run-1",
    outputId: "out-mp4",
    label: "Hero shot",
    trimStartMs: 0,
    trimEndMs: 2000,
    muted: false,
    notes: "",
    createdAt: 1000,
    ...overrides,
  };
}

describe("detectMediaMime", () => {
  it("detects MP4 ftyp, WebM EBML, Ogg, PNG, JPEG, WebP, and GIF headers", () => {
    const mp4 = new Uint8Array([0, 0, 0, 0x18, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6f, 0x6d]);
    const webm = new Uint8Array([0x1a, 0x45, 0xdf, 0xa3, 0x9f, 0x42]);
    const ogg = new Uint8Array([0x4f, 0x67, 0x67, 0x53, 0x00]);
    const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    const jpg = new Uint8Array([0xff, 0xd8, 0xff, 0xe0]);
    const webp = new Uint8Array([0x52, 0x49, 0x46, 0x46, 0, 0, 0, 0, 0x57, 0x45, 0x42, 0x50]);
    const gif = new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61]);

    expect(detectMediaMime(mp4, "video/webm")).toBe("video/mp4");
    expect(detectMediaMime(webm, "video/mp4")).toBe("video/webm");
    expect(detectMediaMime(ogg)).toBe("video/ogg");
    expect(detectMediaMime(png)).toBe("image/png");
    expect(detectMediaMime(jpg)).toBe("image/jpeg");
    expect(detectMediaMime(webp)).toBe("image/webp");
    expect(detectMediaMime(gif)).toBe("image/gif");
    expect(detectMediaMime(new Uint8Array([1, 2, 3]), "video/webm")).toBe("video/webm");
  });
});

describe("ScenePlayer's shots", () => {
  const origPlay = HTMLMediaElement.prototype.play;
  const origPause = HTMLMediaElement.prototype.pause;

  beforeEach(() => {
    vi.clearAllMocks();
    useRemix.setState(INITIAL_REMIX, true);
    useStudio.setState(INITIAL_STUDIO, true);
    HTMLMediaElement.prototype.play = vi.fn().mockResolvedValue(undefined);
    HTMLMediaElement.prototype.pause = vi.fn();
  });

  afterEach(() => {
    cleanup();
    HTMLMediaElement.prototype.play = origPlay;
    HTMLMediaElement.prototype.pause = origPause;
  });

  function player(clips: RemixClip[]) {
    render(
      <Tooltip.Provider>
        <ScenePlayer clips={clips} onAddFromGallery={() => undefined} onNotice={() => undefined} onError={() => undefined} />
      </Tooltip.Provider>,
    );
  }

  const two = [makeClip(), makeClip({ id: "clip-2", outputId: "out-2", label: "Second", trimEndMs: null })];

  it("says why a shot cannot be shown, and stops playing at it", async () => {
    vi.mocked(api.studioOutputBytes).mockImplementation(async (id) => {
      if (id === "out-2") throw { code: "not_found", message: "That result is gone.", nextStep: "", details: "" };
      return new ArrayBuffer(8);
    });
    player(two);
    await waitFor(() => expect(document.querySelector("video")).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: "Play scene" }));
    fireEvent.ended(document.querySelector("video")!);
    await screen.findByText("That result is gone.");
    expect(screen.queryByText("Loading shot…")).toBeNull();
    expect(screen.getByRole("button", { name: "Play scene" })).toBeTruthy();
  });

  it("can be paused while the next shot is still being read", async () => {
    vi.mocked(api.studioOutputBytes).mockImplementation((id) =>
      id === "out-2" ? new Promise(() => undefined) : Promise.resolve(new ArrayBuffer(8)),
    );
    player(two);
    await waitFor(() => expect(document.querySelector("video")).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: "Play scene" }));
    fireEvent.ended(document.querySelector("video")!);
    await screen.findByText("Loading shot…");
    fireEvent.click(screen.getByRole("button", { name: "Pause scene" }));
    expect(screen.getByRole("button", { name: "Play scene" })).toBeTruthy();
  });

  it("another shot's bar starts empty, and so does the first one's on the way back", async () => {
    vi.mocked(api.studioOutputBytes).mockResolvedValue(new ArrayBuffer(8));
    player(two);
    await waitFor(() => expect(document.querySelector("video")).toBeTruthy());
    const video = document.querySelector("video")!;
    video.currentTime = 1.6;
    fireEvent.timeUpdate(video);
    const filled = (n: number) =>
      screen.getByRole("button", { name: `Jump to shot ${n}` }).querySelector("span")!.style.transform;
    expect(filled(1)).toBe("scaleX(0.8)");
    fireEvent.click(screen.getByRole("button", { name: "Next shot" }));
    expect(filled(2)).toBe("scaleX(0)");
    fireEvent.click(screen.getByRole("button", { name: "Previous shot" }));
    expect(filled(1)).toBe("scaleX(0)");
  });
});

describe("ScenePlayer replay", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useRemix.setState(INITIAL_REMIX, true);
    useStudio.setState(INITIAL_STUDIO, true);
    const mp4Bytes = new Uint8Array([0, 0, 0, 0x18, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6f, 0x6d]);
    vi.mocked(api.studioOutputBytes).mockResolvedValue(mp4Bytes.buffer);
  });

  afterEach(cleanup);

  it("allows replaying the last clip after ended without getting stuck on advancePending", async () => {
    const origPlay = HTMLMediaElement.prototype.play;
    const origPause = HTMLMediaElement.prototype.pause;
    const origCreateObjectURL = URL.createObjectURL;
    const origRevokeObjectURL = URL.revokeObjectURL;
    const createdBlobs: Blob[] = [];

    URL.createObjectURL = vi.fn((blob: Blob) => {
      createdBlobs.push(blob);
      return `blob:mock-${createdBlobs.length}`;
    });
    URL.revokeObjectURL = vi.fn();
    const playSpy = vi.fn().mockResolvedValue(undefined);
    HTMLMediaElement.prototype.play = playSpy;
    HTMLMediaElement.prototype.pause = vi.fn();

    try {
      render(
        <Tooltip.Provider>
          <ScenePlayer
            clips={[makeClip()]}
            onAddFromGallery={() => undefined}
            onNotice={() => undefined}
            onError={() => undefined}
          />
        </Tooltip.Provider>,
      );

      await waitFor(() => expect(document.querySelector("video")).toBeTruthy());
      expect(createdBlobs.some((b) => b.type === "video/mp4")).toBe(true);

      const video = document.querySelector("video")!;
      Object.defineProperty(video, "readyState", { value: 2, configurable: true });
      fireEvent.click(screen.getByRole("button", { name: "Play scene" }));
      expect(playSpy).toHaveBeenCalledTimes(1);

      // Simulate reaching trimEndMs / end of the final clip.
      video.currentTime = 2.0;
      fireEvent.timeUpdate(video);
      fireEvent.ended(video);

      // Replaying must reset to trimStartMs and call play() cleanly.
      fireEvent.click(screen.getByRole("button", { name: "Play scene" }));
      expect(video.currentTime).toBe(0);
      expect(playSpy).toHaveBeenCalledTimes(2);
    } finally {
      HTMLMediaElement.prototype.play = origPlay;
      HTMLMediaElement.prototype.pause = origPause;
      URL.createObjectURL = origCreateObjectURL;
      URL.revokeObjectURL = origRevokeObjectURL;
    }
  });
});
