import { act, cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi, beforeEach } from "vitest";
import { HandsFreeSettings } from "./HandsFreeSettings";
import * as ipc from "../../lib/ipc";
import { HANDS_FREE } from "../../lib/words";

afterEach(cleanup);

vi.mock("../../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../../lib/ipc")>("../../lib/ipc");
  return {
    ...actual,
    handsfreeSettings: vi.fn(),
    handsfreeSetSettings: vi.fn(),
    handsfreeSetHotkey: vi.fn(),
    handsfreeOpen: vi.fn(() => Promise.resolve({} as never)),
    handsfreeInstallVoice: vi.fn(),
    handsfreeStatus: vi.fn(() =>
      Promise.resolve({
        phase: "idle",
        mode: "act",
        speed: "balanced",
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
        speakStatus: true,
        voiceReady: true,
        voiceModelName: "Kokoro Fast",
        speechReady: true,
        speechModelName: "Qwen3-ASR 0.6B",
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
      speed: "balanced",
      pauseOnMouseMove: true,
      confirmSensitive: false,
      speakStatus: true,
      customInstructions: "",
    });
    vi.mocked(ipc.handsfreeSetSettings).mockImplementation(async (s) => s);
    vi.mocked(ipc.handsfreeSetHotkey).mockImplementation(async (combo) => ({
      shortcut: combo,
      defaultMode: "act",
      speed: "balanced",
      pauseOnMouseMove: true,
      confirmSensitive: false,
      speakStatus: true,
      customInstructions: "",
    }));
  });

  it("loads settings, applies a quick shortcut preset, and updates mode", async () => {
    render(<HandsFreeSettings />);
    await waitFor(() => {
      expect(ipc.handsfreeSettings).toHaveBeenCalled();
    });
    expect(screen.getByLabelText("Microphone")).toBeTruthy();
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

  it("says when the saved shortcut could not be registered, until another one works", async () => {
    vi.mocked(ipc.handsfreeSettings).mockResolvedValue({
      shortcut: "Control+Shift+H",
      shortcutError: "Another app uses that shortcut.",
      defaultMode: "act",
      speed: "balanced",
      pauseOnMouseMove: true,
      confirmSensitive: false,
      speakStatus: true,
      customInstructions: "",
    });
    render(<HandsFreeSettings />);
    expect((await screen.findByRole("alert")).textContent).toBe(HANDS_FREE.shortcutNotWorking);
    fireEvent.click(screen.getByRole("button", { name: "Alt+Space" }));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });

  it("opens the floating capsule when clicking Open Hands free", async () => {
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
      speed: "balanced" as const,
      pauseOnMouseMove: true,
      confirmSensitive: false,
      speakStatus: true,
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

    resolveFirst({ ...base, defaultMode: "guide" as never });
    await Promise.resolve();
    expect(screen.getByRole("button", { name: /Do it/ }).getAttribute("aria-pressed")).toBe("true");
  });

  it("offers 1-click Get voice and Get speech actions in Readiness when missing", async () => {
    const missing = {
      phase: "idle" as const,
      mode: "act" as const,
      speed: "balanced" as const,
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
      speakStatus: true,
      voiceReady: false,
      voiceModelName: null,
      speechReady: false,
      speechModelName: null,
    };
    vi.mocked(ipc.handsfreeStatus).mockResolvedValueOnce(missing);
    vi.mocked(ipc.handsfreeInstallVoice).mockResolvedValue({
      ...missing,
      voiceReady: true,
      voiceModelName: "Kokoro Fast",
      speechReady: true,
      speechModelName: "Qwen3-ASR 0.6B",
    });

    render(<HandsFreeSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Get voice" }));
    await waitFor(() => {
      expect(ipc.handsfreeInstallVoice).toHaveBeenCalledWith("voice");
    });
  });

  it("handles pre-permission empty deviceId entries without crashing SelectField", async () => {
    vi.stubGlobal("navigator", {
      mediaDevices: {
        enumerateDevices: vi.fn().mockResolvedValue([
          { kind: "audioinput", deviceId: "", groupId: "", label: "" },
          { kind: "audioinput", deviceId: "mic-1", groupId: "g1", label: "USB Microphone" },
        ]),
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      },
    });
    render(<HandsFreeSettings />);
    await waitFor(() => expect(ipc.handsfreeSettings).toHaveBeenCalled());
    expect(screen.getByLabelText("Microphone")).toBeTruthy();
    vi.unstubAllGlobals();
  });

  it("shows disconnected saved microphone option and syncs on storage event", async () => {
    const { HANDSFREE_MIC_STORAGE_KEY } = await import("../../lib/dictate/devices");
    localStorage.setItem(HANDSFREE_MIC_STORAGE_KEY, "missing-mic");
    vi.stubGlobal("navigator", {
      mediaDevices: {
        enumerateDevices: vi.fn().mockResolvedValue([
          { kind: "audioinput", deviceId: "mic-1", groupId: "g1", label: "USB Microphone" },
        ]),
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      },
    });

    render(<HandsFreeSettings />);
    await waitFor(() => {
      expect(screen.getByLabelText("Microphone").getAttribute("data-value")).toBe("missing-mic");
    });

    localStorage.setItem(HANDSFREE_MIC_STORAGE_KEY, "mic-1");
    window.dispatchEvent(new StorageEvent("storage", { key: HANDSFREE_MIC_STORAGE_KEY }));
    await waitFor(() => {
      expect(screen.getByLabelText("Microphone").getAttribute("data-value")).toBe("mic-1");
    });

    localStorage.removeItem(HANDSFREE_MIC_STORAGE_KEY);
    vi.unstubAllGlobals();
  });
});

describe("HandsFreeSettings: a voice being downloaded", () => {
  afterEach(() => vi.useRealTimers());

  it("asks for the status until the download has ended", async () => {
    vi.clearAllMocks();
    vi.mocked(ipc.handsfreeSettings).mockResolvedValue({
      shortcut: null,
      defaultMode: "act",
      speed: "balanced",
      pauseOnMouseMove: true,
      confirmSensitive: false,
      speakStatus: true,
      customInstructions: "",
    });
    const status = await ipc.handsfreeStatus();
    vi.mocked(ipc.handsfreeStatus).mockResolvedValue({ ...status, voiceReady: false, voiceModelName: null, voiceDownloading: true });
    vi.useFakeTimers();
    await act(async () => {
      render(<HandsFreeSettings />);
    });
    expect(document.body.textContent).toContain(HANDS_FREE.engineDownloading);
    vi.mocked(ipc.handsfreeStatus).mockResolvedValue(status);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    expect(document.body.textContent).not.toContain(HANDS_FREE.engineDownloading);
    expect(document.body.textContent).toContain("Kokoro Fast");
    const asked = vi.mocked(ipc.handsfreeStatus).mock.calls.length;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(30_000);
    });
    expect(vi.mocked(ipc.handsfreeStatus).mock.calls.length).toBe(asked);
  });
});
