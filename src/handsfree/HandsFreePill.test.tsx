import { act, cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi, beforeEach } from "vitest";
import { HandsFreePill } from "./HandsFreePill";
import handsfreePage from "../../handsfree.html?raw";
import type { HandsFreeStatus } from "../lib/types";
import * as ipc from "../lib/ipc";
import { DEFAULT_HANDSFREE_STATUS } from "../store/handsfree";
import { setListenerFactory } from "../lib/talk/listener";
import type { VadEvent } from "../lib/talk/vad";

afterEach(() => {
  cleanup();
  setListenerFactory(null);
});

const tauriListeners = new Map<string, (e: { payload: unknown }) => void>();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: (e: { payload: unknown }) => void) => {
    tauriListeners.set(String(name), cb);
    return () => {
      tauriListeners.delete(String(name));
    };
  }),
}));

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    handsfreeStartTask: vi.fn(),
    handsfreeStatus: vi.fn(),
    onHandsFreeState: vi.fn(() => Promise.resolve(() => undefined)),
    handsfreeRequestPermissions: vi.fn(),
    handsfreeSteer: vi.fn(),
    handsfreeStop: vi.fn(),
    handsfreePause: vi.fn(),
    handsfreeResume: vi.fn(),
    handsfreeNextGuide: vi.fn(),
    handsfreeConfirmAction: vi.fn(),
    handsfreeLoadVisionModel: vi.fn(),
    handsfreePrepareVoice: vi.fn(() => Promise.resolve({} as never)),
    handsfreeInstallVoice: vi.fn(),
    handsfreeOpenMain: vi.fn(() => Promise.resolve()),
    handsfreeResize: vi.fn(() => Promise.resolve()),
    handsfreeClose: vi.fn(() => Promise.resolve()),
    handsfreeVoiceStart: vi.fn(() => Promise.resolve()),
    handsfreeVoiceAppend: vi.fn(() => Promise.resolve()),
    handsfreeVoiceCommit: vi.fn(() => Promise.resolve("")),
    handsfreeVoiceCancel: vi.fn(() => Promise.resolve()),
    handsfreeVoiceTranscribe: vi.fn(() => Promise.resolve("")),
    handsfreeSpeak: vi.fn(() => Promise.resolve(new ArrayBuffer(0))),
    handsfreeSpeakCancel: vi.fn(() => Promise.resolve()),
  };
});

const readyStatus: HandsFreeStatus = {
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
  speechReady: true,
  speechModelName: "Qwen3-ASR 0.6B",
  speechLoaded: true,
  voiceReady: true,
  voiceModelName: "Kokoro Fast",
  voiceLoaded: true,
};

describe("HandsFreePill", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("submits a goal with chosen mode and speed from the compact mode toggle", async () => {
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
    fireEvent.click(screen.getByRole("button", { name: /Starting mode: Do it/ }));
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "Show me settings" } });
    fireEvent.submit(input.closest("form")!);

    await waitFor(() => {
      expect(ipc.handsfreeStartTask).toHaveBeenCalledWith("Show me settings", "guide", "balanced");
    });
    expect(await screen.findByText("Highlighting Settings")).toBeTruthy();
  });

  it("shows opt-in confirmation bar when backend returns confirming phase", async () => {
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

  it("never shows an automatic macOS permissions drawer on open", () => {
    render(
      <HandsFreePill
        initialStatus={{
          ...readyStatus,
          screenRecordingGranted: false,
          accessibilityGranted: false,
        }}
        embedded
      />,
    );
    expect(screen.queryByRole("region", { name: "Needs macOS permissions" })).toBeNull();
    expect(screen.queryByText(/Request permissions/)).toBeNull();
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

  it("toggles models tray and installs missing voice or speech model in one click", async () => {
    vi.mocked(ipc.handsfreeInstallVoice).mockResolvedValue(readyStatus);
    render(
      <HandsFreePill
        initialStatus={{
          ...readyStatus,
          voiceReady: false,
          voiceModelName: null,
          voiceOfferName: "Kokoro Fast",
          voiceOfferBytes: 340_000_000,
          speechReady: false,
          speechModelName: null,
          speechOfferName: "Qwen3-ASR 0.6B",
          speechOfferBytes: 640_000_000,
        }}
        embedded
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Models & speed" }));
    expect(screen.getByText("Microphone")).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: "Get voice" }));
    await waitFor(() => {
      expect(ipc.handsfreeInstallVoice).toHaveBeenCalledWith("voice");
    });
  });

  it("auto-submits spoken transcript via VAD listener with mic isolation enabled", async () => {
    let emitVad!: (e: VadEvent) => void;
    let capturedOpts: Record<string, unknown> | undefined;
    setListenerFactory(async (onEvent, opts) => {
      emitVad = onEvent;
      capturedOpts = opts as Record<string, unknown>;
      return {
        setStrict: vi.fn(),
        pauseHearing: vi.fn(),
        close: vi.fn(),
      };
    });
    vi.mocked(ipc.handsfreeVoiceCommit).mockResolvedValue("Open Safari");
    vi.mocked(ipc.handsfreeStartTask).mockResolvedValue({
      ...readyStatus,
      phase: "acting",
      goal: "Open Safari",
      caption: "Opening Safari",
    });

    render(<HandsFreePill initialStatus={readyStatus} embedded />);
    fireEvent.click(screen.getByRole("button", { name: "Start voice input" }));
    await waitFor(() => expect(emitVad).toBeDefined());

    expect(capturedOpts?.autoGainControl).toBe(false);
    expect(capturedOpts?.avoidLoopback).toBe(true);

    emitVad({ type: "start" });
    emitVad({ type: "end", audio: new Int16Array(16_000) });

    await waitFor(() => {
      expect(ipc.handsfreeStartTask).toHaveBeenCalledWith("Open Safari", "act", "balanced");
    });
  });

  it("shows Open macOS Settings button only inside error strip when permissions_required occurs", async () => {
    vi.mocked(ipc.handsfreeRequestPermissions).mockResolvedValue(readyStatus);
    render(
      <HandsFreePill
        initialStatus={{
          ...readyStatus,
          phase: "error",
          caption: "Screen Recording permission is needed to see your screen.",
          error: "Screen Recording denied",
          errorCode: "permissions_required",
        }}
        embedded
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Open macOS Settings" }));
    await waitFor(() => {
      expect(ipc.handsfreeRequestPermissions).toHaveBeenCalledWith("all", true);
    });
  });

  it("stops active voice listening when clicking the close button", async () => {
    const close = vi.fn();
    setListenerFactory(async () => ({
      setStrict: vi.fn(),
      pauseHearing: vi.fn(),
      close,
    }));

    render(<HandsFreePill initialStatus={readyStatus} />);
    fireEvent.click(screen.getByRole("button", { name: "Start voice input" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Stop listening" })).toBeTruthy());

    fireEvent.click(screen.getByRole("button", { name: "Close Hands free" }));
    await waitFor(() => {
      expect(close).toHaveBeenCalledTimes(1);
      expect(ipc.handsfreeClose).toHaveBeenCalledTimes(1);
    });
  });

  it("stops active voice listening on handsfree-closed event and keeps idle mode/speed toggles on background state events", async () => {
    let emitState!: (s: HandsFreeStatus) => void;
    vi.mocked(ipc.onHandsFreeState).mockImplementation(async (cb) => {
      emitState = cb;
      return () => undefined;
    });
    vi.mocked(ipc.handsfreeStatus).mockResolvedValue(readyStatus);
    vi.mocked(ipc.handsfreeStartTask).mockResolvedValue({ ...readyStatus, phase: "guiding" });

    const close = vi.fn();
    setListenerFactory(async () => ({
      setStrict: vi.fn(),
      pauseHearing: vi.fn(),
      close,
    }));

    render(<HandsFreePill />);
    await waitFor(() => expect(ipc.handsfreeStatus).toHaveBeenCalled());

    // Switch pill locally to Guide while idle.
    fireEvent.click(screen.getByRole("button", { name: /Starting mode: Do it/ }));
    expect(screen.getByRole("button", { name: /Starting mode: Guide me/ })).toBeTruthy();

    // Background idle voice-warm event reports default mode "act" -> must NOT clobber user's toggle.
    emitState({ ...readyStatus, mode: "act", speed: "turbo", voiceLoading: true });
    await waitFor(() => expect(screen.getByRole("button", { name: /Starting mode: Guide me/ })).toBeTruthy());

    // Start listening, then receive handsfree-closed from global shortcut toggle.
    fireEvent.click(screen.getByRole("button", { name: "Start voice input" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Stop listening" })).toBeTruthy());
    await waitFor(() => expect(tauriListeners.has("handsfree-closed")).toBe(true));
    tauriListeners.get("handsfree-closed")?.({ payload: null });
    await waitFor(() => expect(close).toHaveBeenCalledTimes(1));
  });

  it("draws its page on a see-through body", () => {
    // The unlayered `body` rule of styles.css beats a Tailwind utility; `body.overlay-body` does not lose.
    expect(handsfreePage).toMatch(/<body class="overlay-body">/);
  });

  it("dismissing a local error leaves the running task alone", async () => {
    vi.mocked(ipc.handsfreeConfirmAction).mockRejectedValue("Could not answer");
    render(
      <HandsFreePill
        initialStatus={{
          ...readyStatus,
          phase: "confirming",
          pendingConfirmation: {
            id: "c1",
            summary: "Type",
            reason: "Asks first.",
            targetApp: "Terminal",
            actionKind: "type",
          },
        }}
        embedded
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Allow once" }));
    expect(await screen.findByText("Could not answer")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText("Could not answer")).toBeNull();
    expect(ipc.handsfreeStop).not.toHaveBeenCalled();
  });

  it("dismissing a failed run clears it", () => {
    vi.mocked(ipc.handsfreeStop).mockResolvedValue(readyStatus);
    render(<HandsFreePill initialStatus={{ ...readyStatus, phase: "error", error: "Broke" }} embedded />);
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(ipc.handsfreeStop).toHaveBeenCalledTimes(1);
  });

  it("stops a run when the pill is closed on it", async () => {
    vi.mocked(ipc.handsfreeStop).mockResolvedValue(readyStatus);
    render(<HandsFreePill initialStatus={{ ...readyStatus, phase: "guiding", caption: "Here" }} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Close Hands free" }));
    });
    expect(ipc.handsfreeStop).toHaveBeenCalledTimes(1);
    expect(ipc.handsfreeClose).toHaveBeenCalledTimes(1);
  });

  it("stops a task that was sent and has not begun when the pill is closed on it", async () => {
    vi.mocked(ipc.handsfreeStop).mockResolvedValue(readyStatus);
    let answer!: (s: HandsFreeStatus) => void;
    vi.mocked(ipc.handsfreeStartTask).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    render(<HandsFreePill initialStatus={readyStatus} />);
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "Open Notes" } });
    fireEvent.submit(input.closest("form")!);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Close Hands free" }));
    });
    expect(ipc.handsfreeStop).toHaveBeenCalledTimes(1);
    // Answered (stopped): nothing is left to stop.
    await act(async () => answer(readyStatus));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Close Hands free" }));
    });
    expect(ipc.handsfreeStop).toHaveBeenCalledTimes(1);
  });

  it("does not read the last task's result out again after a start that was refused", async () => {
    const done: HandsFreeStatus = { ...readyStatus, phase: "done", goal: "Open Notes", caption: "Notes is open." };
    vi.mocked(ipc.handsfreeStatus).mockImplementation(async () => ({ ...done }));
    vi.mocked(ipc.handsfreeStartTask).mockRejectedValue({ code: "vision_required", message: "Load a vision model first." });
    render(<HandsFreePill />);
    await waitFor(() => expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(1));
    const submit = async (goal: string) => {
      const input = screen.getByRole("textbox");
      fireEvent.change(input, { target: { value: goal } });
      await act(async () => void fireEvent.submit(input.closest("form")!));
    };
    await submit("Open Mail");
    expect(screen.getByText("Load a vision model first.")).toBeTruthy();
    const read = vi.mocked(ipc.handsfreeStatus).mock.calls.length;
    await act(async () => void fireEvent.focus(window));
    expect(ipc.handsfreeStatus).toHaveBeenCalledTimes(read + 1);
    expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(1);
    // Taken, the same goal with the same result is read out.
    vi.mocked(ipc.handsfreeStartTask).mockResolvedValue({ ...done });
    await submit("Open Notes");
    expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(2);
  });

  it("reads the answer to a new instruction out once when its state event comes first", async () => {
    let emit!: (status: HandsFreeStatus) => void;
    vi.mocked(ipc.onHandsFreeState).mockImplementationOnce(async (cb) => {
      emit = cb;
      return () => undefined;
    });
    const acting: HandsFreeStatus = { ...readyStatus, phase: "acting", goal: "Open Notes", caption: "Opening Notes" };
    const adjusting: HandsFreeStatus = { ...acting, caption: "Got it — adjusting course…" };
    vi.mocked(ipc.handsfreeStatus).mockImplementation(async () => ({ ...acting }));
    render(<HandsFreePill />);
    await waitFor(() => expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(1));
    let answer!: (status: HandsFreeStatus) => void;
    vi.mocked(ipc.handsfreeSteer).mockImplementation(() => new Promise((done) => (answer = done)));
    const steer = async (text: string) => {
      const input = screen.getByRole("textbox");
      fireEvent.change(input, { target: { value: text } });
      await act(async () => void fireEvent.submit(input.closest("form")!));
      await act(async () => emit({ ...adjusting }));
      await act(async () => answer({ ...adjusting }));
      // Nothing waits behind it either: a refused or finished clip starts the next one.
      await act(async () => new Promise((done) => setTimeout(done, 0)));
    };
    await steer("Use the other folder");
    expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(2);
    expect(ipc.handsfreeSpeak).toHaveBeenLastCalledWith(expect.any(String), adjusting.caption);
    // The same words for another instruction are read out again.
    await steer("No, the first one");
    expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(3);
  });

  it("reads again whether a vision model is loaded when it gets the focus back", async () => {
    vi.mocked(ipc.handsfreeStatus).mockResolvedValue({ ...readyStatus, supportsVision: false });
    render(<HandsFreePill />);
    expect(await screen.findByText("Needs a vision model")).toBeTruthy();
    vi.mocked(ipc.handsfreeStatus).mockResolvedValue(readyStatus);
    fireEvent.focus(window);
    await waitFor(() => expect(screen.queryByText("Needs a vision model")).toBeNull());
  });

  it("shows live words without writing them over what was typed", async () => {
    let emitVad!: (e: VadEvent) => void;
    setListenerFactory(async (onEvent) => {
      emitVad = onEvent;
      return { setStrict: vi.fn(), pauseHearing: vi.fn(), close: vi.fn() };
    });
    vi.mocked(ipc.handsfreeStatus).mockResolvedValue(readyStatus);
    render(<HandsFreePill />);
    fireEvent.click(screen.getByRole("button", { name: "Start voice input" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Stop listening" })).toBeTruthy());
    act(() => emitVad({ type: "start" }));
    const id = vi.mocked(ipc.handsfreeVoiceStart).mock.calls[0]![0];
    act(() => tauriListeners.get("dictate-live-delta")!({ payload: { id, text: "open the" } }));
    const box = screen.getByRole<HTMLInputElement>("textbox");
    expect(box.placeholder).toBe("open the");
    expect(box.value).toBe("");

    act(() => emitVad({ type: "cancel" }));
    expect(box.placeholder).not.toBe("open the");
    expect(box.value).toBe("");
    expect(screen.queryByRole("button", { name: "Run" })).toBeNull();
  });

  it("shows physical microphones beyond index 4 even when 4 loopback devices exist", async () => {
    const { HandsFreeModelsTray } = await import("./HandsFreeModelsTray");
    render(
      <HandsFreeModelsTray
        status={readyStatus}
        mode="act"
        speed="balanced"
        visionModels={[]}
        loadingModelPath={null}
        installingKind={null}
        microphones={[
          { deviceId: "l1", groupId: "g1", label: "Stereo Mix", hasLabel: true, isDefault: false, isLoopback: true },
          { deviceId: "l2", groupId: "g2", label: "VB-Cable", hasLabel: true, isDefault: false, isLoopback: true },
          { deviceId: "l3", groupId: "g3", label: "VoiceMeeter Output", hasLabel: true, isDefault: false, isLoopback: true },
          { deviceId: "l4", groupId: "g4", label: "Wave Link System", hasLabel: true, isDefault: false, isLoopback: true },
          { deviceId: "p1", groupId: "g5", label: "Shure SM7B Microphone", hasLabel: true, isDefault: false, isLoopback: false },
        ]}
        selectedMicId="p1"
        onSelectMic={vi.fn()}
        onModeChange={vi.fn()}
        onSpeedChange={vi.fn()}
        onLoadVision={vi.fn()}
        onBrowseModels={vi.fn()}
        onInstallVoice={vi.fn()}
        onOpenVoiceSettings={vi.fn()}
      />,
    );
    expect(screen.getByRole("button", { name: "Shure SM7B Microphone" })).toBeTruthy();
  });

  it("handles instant voice stop/pause commands locally while steering longer instructions", async () => {
    let emitVad: ((e: VadEvent) => void) | null = null;
    setListenerFactory(async (cb) => {
      emitVad = cb;
      return {
        close: vi.fn(),
        setStrict: vi.fn(),
        pauseHearing: vi.fn(),
      };
    });
    vi.mocked(ipc.handsfreeStop).mockResolvedValue({ ...readyStatus, phase: "idle" });
    vi.mocked(ipc.handsfreeSteer).mockResolvedValue({ ...readyStatus, phase: "acting", goal: "Open Finder" });
    vi.mocked(ipc.handsfreeVoiceStart).mockResolvedValue(undefined);
    vi.mocked(ipc.handsfreeVoiceCommit).mockResolvedValue("stop clicking that icon and open settings");

    render(
      <HandsFreePill
        initialStatus={{ ...readyStatus, phase: "acting", goal: "Open Finder", caption: "Working" }}
        embedded
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Start voice input" }));
    await waitFor(() => expect(emitVad).not.toBeNull());

    // Long steering instruction must still call handsfreeSteer while active.
    emitVad!({ type: "start" });
    emitVad!({ type: "end", audio: new Int16Array(16_000) });
    await waitFor(() =>
      expect(ipc.handsfreeSteer).toHaveBeenCalledWith("stop clicking that icon and open settings"),
    );
    expect(ipc.handsfreeStop).not.toHaveBeenCalled();

    // Exact short "stop" command executes locally without calling handsfreeSteer again.
    vi.mocked(ipc.handsfreeSteer).mockClear();
    vi.mocked(ipc.handsfreeVoiceCommit).mockResolvedValue("stop");
    emitVad!({ type: "start" });
    emitVad!({ type: "end", audio: new Int16Array(16_000) });
    await waitFor(() => expect(ipc.handsfreeStop).toHaveBeenCalledTimes(1));
    expect(ipc.handsfreeSteer).not.toHaveBeenCalled();
  });

  it("records submitted goals and re-runs them from Recent chips in the tray", async () => {
    const { clearRecentGoals } = await import("./recentGoals");
    clearRecentGoals();
    vi.mocked(ipc.handsfreeStartTask).mockResolvedValue({
      ...readyStatus,
      phase: "idle",
    });

    render(<HandsFreePill initialStatus={readyStatus} previewTrayOpen embedded />);
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "Open System Settings" } });
    fireEvent.submit(input.closest("form")!);
    await waitFor(() =>
      expect(ipc.handsfreeStartTask).toHaveBeenCalledWith("Open System Settings", "act", "balanced"),
    );

    vi.mocked(ipc.handsfreeStartTask).mockClear();
    const chip = await screen.findByRole("button", { name: "Open System Settings" });
    fireEvent.click(chip);
    await waitFor(() =>
      expect(ipc.handsfreeStartTask).toHaveBeenCalledWith("Open System Settings", "act", "balanced"),
    );
    clearRecentGoals();
  });

  it("says on its button and its line what it does, and stands still while it waits for the person", () => {
    const at = (phase: HandsFreeStatus["phase"]) => {
      const { container, unmount } = render(<HandsFreePill initialStatus={{ ...DEFAULT_HANDSFREE_STATUS, phase, stepIndex: 6, maxSteps: 24 }} />);
      const sill = container.querySelector<HTMLElement>(".hf-sill");
      const seen = {
        tone: container.querySelector<HTMLElement>(".voice-orb")!.dataset.tone,
        done: sill?.style.getPropertyValue("--done"),
        going: sill?.hasAttribute("data-going"),
      };
      unmount();
      return seen;
    };
    expect(at("thinking")).toEqual({ tone: "work", done: "0.25", going: true });
    expect(at("acting")).toEqual({ tone: "act", done: "0.25", going: true });
    expect(at("guiding")).toEqual({ tone: "work", done: "0.25", going: false });
    expect(at("done")).toEqual({ tone: "done", done: "1", going: false });
    expect(at("idle")).toEqual({ tone: "ready", done: undefined, going: undefined });
  });
});
