import { cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi, beforeEach } from "vitest";
import { HandsFreeSettings } from "./HandsFreeSettings";
import * as ipc from "../../lib/ipc";

afterEach(cleanup);

vi.mock("../../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../../lib/ipc")>("../../lib/ipc");
  return {
    ...actual,
    handsfreeSettings: vi.fn(),
    handsfreeSetSettings: vi.fn(),
    handsfreeSetHotkey: vi.fn(),
    handsfreeOpen: vi.fn(() => Promise.resolve({} as never)),
    handsfreeRequestPermissions: vi.fn(),
    handsfreeStatus: vi.fn(() =>
      Promise.resolve({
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
      }),
    ),
  };
});

describe("HandsFreeSettings", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(ipc.handsfreeSettings).mockResolvedValue({
      shortcut: null,
      defaultMode: "act",
      speed: "turbo",
      pauseOnMouseMove: true,
      confirmSensitive: true,
      speakStatus: false,
      customInstructions: "",
    });
    vi.mocked(ipc.handsfreeSetSettings).mockImplementation(async (s) => s);
    vi.mocked(ipc.handsfreeSetHotkey).mockImplementation(async (combo) => ({
      shortcut: combo,
      defaultMode: "act",
      speed: "turbo",
      pauseOnMouseMove: true,
      confirmSensitive: true,
      speakStatus: false,
      customInstructions: "",
    }));
  });

  it("loads settings, applies a quick shortcut preset, and updates mode", async () => {
    render(<HandsFreeSettings />);
    await waitFor(() => {
      expect(ipc.handsfreeSettings).toHaveBeenCalled();
    });
    fireEvent.click(screen.getByRole("button", { name: "Alt+Space" }));
    await waitFor(() => {
      expect(ipc.handsfreeSetHotkey).toHaveBeenCalledWith("Alt+Space");
    });
    fireEvent.click(screen.getByRole("button", { name: /Guide me/ }));
    await waitFor(() => {
      expect(ipc.handsfreeSetSettings).toHaveBeenCalledWith(
        expect.objectContaining({ defaultMode: "guide" }),
      );
    });
  });

  it("opens the floating pill when clicking Open Hands free", async () => {
    render(<HandsFreeSettings />);
    fireEvent.click(screen.getByRole("button", { name: "Open Hands free" }));
    await waitFor(() => {
      expect(ipc.handsfreeOpen).toHaveBeenCalled();
    });
  });

  it("rolls back optimistic mode change when handsfreeSetSettings rejects (A6)", async () => {
    vi.mocked(ipc.handsfreeSetSettings).mockRejectedValue({
      code: "fail",
      message: "Could not save setting",
      nextStep: "",
      details: "",
    });
    render(<HandsFreeSettings />);
    await waitFor(() => expect(ipc.handsfreeSettings).toHaveBeenCalled());

    const doItBtn = screen.getByRole("button", { name: /Do it/ });
    const guideBtn = screen.getByRole("button", { name: /Guide me/ });
    expect(doItBtn.getAttribute("aria-pressed")).toBe("true");

    fireEvent.click(guideBtn);
    await waitFor(() => expect(screen.getByText("Could not save setting")).toBeTruthy());
    expect(doItBtn.getAttribute("aria-pressed")).toBe("true");
    expect(guideBtn.getAttribute("aria-pressed")).toBe("false");
  });

  it("ignores stale out-of-order handsfreeSetSettings responses (A6)", async () => {
    const base = {
      shortcut: null,
      defaultMode: "act" as const,
      speed: "turbo" as const,
      pauseOnMouseMove: true,
      confirmSensitive: true,
      speakStatus: false,
      customInstructions: "",
    };
    let resolveFirst!: (v: typeof base) => void;
    let resolveSecond!: (v: typeof base) => void;
    let callCount = 0;
    vi.mocked(ipc.handsfreeSetSettings).mockImplementation(() => {
      callCount += 1;
      return new Promise((res) => {
        if (callCount === 1) resolveFirst = res as typeof resolveFirst;
        else resolveSecond = res as typeof resolveSecond;
      });
    });

    render(<HandsFreeSettings />);
    await waitFor(() => expect(ipc.handsfreeSettings).toHaveBeenCalled());

    fireEvent.click(screen.getByRole("button", { name: /Guide me/ }));
    fireEvent.click(screen.getByRole("button", { name: /Do it/ }));

    resolveSecond({ ...base, defaultMode: "act" });
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Do it/ }).getAttribute("aria-pressed")).toBe("true");
    });

    // Older first response arrives late with "guide" — must be ignored.
    resolveFirst({ ...base, defaultMode: "guide" as never });
    await Promise.resolve();
    expect(screen.getByRole("button", { name: /Do it/ }).getAttribute("aria-pressed")).toBe("true");
  });

  it("shows Request permissions in Readiness when macOS permissions are missing", async () => {
    const missing = {
      phase: "idle" as const,
      mode: "act" as const,
      speed: "turbo" as const,
      goal: "",
      stepIndex: 0,
      maxSteps: 24,
      caption: "",
      lastLatencyMs: null,
      modelName: "Qwen3-VL 8B",
      supportsVision: true,
      computerAvailable: true,
      screenRecordingGranted: false,
      accessibilityGranted: false,
      pendingConfirmation: null,
      pausedReason: null,
      error: null,
      errorCode: null,
      guideMessage: null,
      speakStatus: false,
    };
    vi.mocked(ipc.handsfreeStatus).mockResolvedValueOnce(missing);
    vi.mocked(ipc.handsfreeRequestPermissions).mockResolvedValue({
      ...missing,
      screenRecordingGranted: true,
      accessibilityGranted: true,
    });

    render(<HandsFreeSettings />);
    const btn = await screen.findByRole("button", { name: "Request permissions" });
    fireEvent.click(btn);
    await waitFor(() => {
      expect(ipc.handsfreeRequestPermissions).toHaveBeenCalledWith("all", false);
    });
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Request permissions" })).toBeNull();
    });
  });
});
