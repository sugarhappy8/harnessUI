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
});
