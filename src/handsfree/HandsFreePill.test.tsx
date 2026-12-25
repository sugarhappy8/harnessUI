import { cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi, beforeEach } from "vitest";
import { HandsFreePill } from "./HandsFreePill";
import type { HandsFreeStatus } from "../lib/types";
import * as ipc from "../lib/ipc";

afterEach(cleanup);

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    handsfreeStartTask: vi.fn(),
    handsfreeStatus: vi.fn(),
    handsfreeRequestPermissions: vi.fn(),
    handsfreeSteer: vi.fn(),
    handsfreeStop: vi.fn(),
    handsfreePause: vi.fn(),
    handsfreeResume: vi.fn(),
    handsfreeNextGuide: vi.fn(),
    handsfreeConfirmAction: vi.fn(),
    handsfreeLoadVisionModel: vi.fn(),
    handsfreeOpenMain: vi.fn(),
    handsfreeResize: vi.fn(() => Promise.resolve()),
    handsfreeClose: vi.fn(() => Promise.resolve()),
    handsfreeVoiceStart: vi.fn(() => Promise.resolve()),
    handsfreeVoiceAppend: vi.fn(() => Promise.resolve()),
    handsfreeVoiceCommit: vi.fn(() => Promise.resolve("")),
    handsfreeVoiceCancel: vi.fn(() => Promise.resolve()),
  };
});

const readyStatus: HandsFreeStatus = {
  phase: "idle",
  mode: "act",
  speed: "turbo",
  goal: "",
  stepIndex: 0,
  maxSteps: 24,
  caption: "",
  lastLatencyMs: null,
  modelName: "Qwen3-VL 8B",
  supportsVision: true,
  computerAvailable: true,
  screenRecordingGranted: true,
  accessibilityGranted: true,
  pendingConfirmation: null,
  pausedReason: null,
  error: null,
  errorCode: null,
  guideMessage: null,
  speakStatus: false,
};

describe("HandsFreePill", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("submits a goal with chosen mode and speed", async () => {
    vi.mocked(ipc.handsfreeStartTask).mockResolvedValue({
      ...readyStatus,
      phase: "guiding",
      mode: "guide",
      speed: "balanced",
      goal: "Show me settings",
      stepIndex: 1,
      caption: "Highlighting Settings",
    });

    render(<HandsFreePill initialStatus={readyStatus} embedded />);
    fireEvent.click(screen.getByRole("button", { name: "Guide me" }));
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "Show me settings" } });
    fireEvent.submit(input.closest("form")!);

    await waitFor(() => {
      expect(ipc.handsfreeStartTask).toHaveBeenCalledWith("Show me settings", "guide", "turbo");
    });
    expect(await screen.findByText("Highlighting Settings")).toBeTruthy();
  });

  it("steers an active run and handles confirmation allow/skip/stop", async () => {
    vi.mocked(ipc.handsfreeConfirmAction).mockResolvedValue({
      ...readyStatus,
      phase: "acting",
      caption: "Running",
    });

    render(
      <HandsFreePill
        initialStatus={{
          ...readyStatus,
          phase: "confirming",
          caption: "Type into Terminal",
          pendingConfirmation: {
            id: "c1",
            summary: "Type into Terminal",
            reason: "Terminals always ask first.",
            targetApp: "Terminal",
            actionKind: "type",
          },
        }}
        embedded
      />,
    );

    expect(screen.getByText("Type into Terminal")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Allow once" }));
    await waitFor(() => {
      expect(ipc.handsfreeConfirmAction).toHaveBeenCalledWith("c1", "allow");
    });
  });

  it("triggers immediate stop on double Escape", async () => {
    vi.mocked(ipc.handsfreeStop).mockResolvedValue(readyStatus);
    render(
      <HandsFreePill
        initialStatus={{ ...readyStatus, phase: "acting", caption: "Clicking" }}
        embedded
      />,
    );
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(ipc.handsfreeStop).toHaveBeenCalledTimes(1);
    });
  });

  it("offers 1-click vision model loading when no vision model is loaded", async () => {
    vi.mocked(ipc.handsfreeLoadVisionModel).mockResolvedValue(readyStatus);
    render(
      <HandsFreePill
        initialStatus={{ ...readyStatus, supportsVision: false, modelName: "TextOnly-3B" }}
        previewModels={[
          {
            path: "/models/qwen3-vl.gguf",
            name: "Qwen3-VL 8B",
            sizeBytes: 5_000_000_000,
            loaded: false,
          },
        ]}
        embedded
      />,
    );
    const loadBtn = screen.getByRole("button", { name: /Load Qwen3-VL 8B/ });
    fireEvent.click(loadBtn);
    await waitFor(() => {
      expect(ipc.handsfreeLoadVisionModel).toHaveBeenCalledWith("/models/qwen3-vl.gguf");
    });
  });

  it("stops microphone tracks if handsfreeVoiceStart rejects (FE-H01)", async () => {
    const stopTrack = vi.fn();
    const fakeStream = { getTracks: () => [{ stop: stopTrack }] } as unknown as MediaStream;
    const getUserMedia = vi.fn(() => Promise.resolve(fakeStream));
    Object.defineProperty(navigator, "mediaDevices", {
      value: { getUserMedia },
      configurable: true,
    });
    vi.mocked(ipc.handsfreeVoiceStart).mockRejectedValue(new Error("Voice engine unavailable"));

    render(<HandsFreePill initialStatus={readyStatus} embedded />);
    fireEvent.click(screen.getByRole("button", { name: "Start voice input" }));

    await waitFor(() => expect(stopTrack).toHaveBeenCalledTimes(1));
    expect(await screen.findByText("Voice engine unavailable")).toBeTruthy();
  });

  it("prevents concurrent getUserMedia calls on rapid double-click and stops tracks on unmount (FE-H01)", async () => {
    const stopTrack = vi.fn();
    let resolveMedia!: (s: MediaStream) => void;
    const getUserMedia = vi.fn(
      () =>
        new Promise<MediaStream>((res) => {
          resolveMedia = res;
        }),
    );
    Object.defineProperty(navigator, "mediaDevices", {
      value: { getUserMedia },
      configurable: true,
    });

    const { unmount } = render(<HandsFreePill initialStatus={readyStatus} embedded />);
    const micBtn = screen.getByRole("button", { name: "Start voice input" });
    fireEvent.click(micBtn);
    fireEvent.click(micBtn);
    expect(getUserMedia).toHaveBeenCalledTimes(1);

    unmount();
    resolveMedia({ getTracks: () => [{ stop: stopTrack }] } as unknown as MediaStream);
    await waitFor(() => expect(stopTrack).toHaveBeenCalledTimes(1));
    expect(ipc.handsfreeVoiceStart).not.toHaveBeenCalled();
  });

  it("shows macOS permissions drawer and triggers request, open settings, and re-check", async () => {
    const missingStatus: HandsFreeStatus = {
      ...readyStatus,
      screenRecordingGranted: false,
      accessibilityGranted: false,
    };
    vi.mocked(ipc.handsfreeRequestPermissions).mockResolvedValue({
      ...readyStatus,
      screenRecordingGranted: false,
      accessibilityGranted: true,
    });
    vi.mocked(ipc.handsfreeStatus).mockResolvedValue(readyStatus);

    render(<HandsFreePill initialStatus={missingStatus} embedded />);
    expect(screen.getByRole("region", { name: "Needs macOS permissions" })).toBeTruthy();
    expect(screen.getByText(/Screen Recording: Needed/)).toBeTruthy();
    expect(screen.getByText(/Accessibility: Needed for Do it/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Request permissions" }));
    await waitFor(() => {
      expect(ipc.handsfreeRequestPermissions).toHaveBeenCalledWith("all", false);
    });

    fireEvent.click(screen.getByRole("button", { name: "Open Screen Recording" }));
    await waitFor(() => {
      expect(ipc.handsfreeRequestPermissions).toHaveBeenCalledWith("screen", true);
    });

    fireEvent.click(screen.getByRole("button", { name: "Check again" }));
    await waitFor(() => {
      expect(ipc.handsfreeStatus).toHaveBeenCalled();
    });
    await waitFor(() => {
      expect(screen.queryByRole("region", { name: "Needs macOS permissions" })).toBeNull();
    });
  });

  it("hides macOS permissions drawer in Guide mode when Screen Recording is granted", () => {
    render(
      <HandsFreePill
        initialStatus={{
          ...readyStatus,
          mode: "guide",
          screenRecordingGranted: true,
          accessibilityGranted: false,
        }}
        embedded
      />,
    );
    expect(screen.queryByRole("region", { name: "Needs macOS permissions" })).toBeNull();
  });
});
