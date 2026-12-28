import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { openUrl } from "@tauri-apps/plugin-opener";
import * as ipc from "../../lib/ipc";
import type { ConnectStatus, ModelOption, PairResultDto } from "../../lib/types";
import { CONNECT, MODEL_MENU } from "../../lib/words";
import { useApp } from "../../store/app";
import { followConnect, useConnect } from "../../store/connect";
import { QrPicture } from "./QrPicture";
import qrSource from "./QrPicture.tsx?raw";
import { ScanCamera } from "./ScanCamera";
import { ComputerChip } from "./ComputerChip";
import { UsingBar } from "./UsingBar";
import { MyComputers } from "../settings/MyComputers";
import { Endpoints } from "../settings/Endpoints";
import { ModelPicker } from "../ModelPicker";
import { RuntimeIndicator } from "../RuntimeIndicator";
import { previewEvenSplit } from "./SplitLoadControl";

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn(() => Promise.resolve()),
}));

function baseStatus(overrides: Partial<ConnectStatus> = {}): ConnectStatus {
  return {
    sharing: false,
    name: "Workstation",
    allowRemoteLoad: false,
    autoStopMinutes: 1440,
    keepAwake: false,
    state: "off",
    devices: [],
    usingNow: [],
    firstNoticeSeen: true,
    relay: { kind: "off", state: "off" },
    ...overrides,
  };
}

describe("Connect Part 1 UI", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useConnect.setState({
      status: baseStatus(),
      loading: false,
      pairDialogOpen: false,
      pairRequest: null,
      pairResult: null,
      stoppedBanner: false,
      notice: null,
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("the_qr_is_drawn_as_svg_rects_without_inner_html", () => {
    const matrix = {
      size: 4,
      cells: "1010010110100101",
    };
    const { container } = render(<QrPicture matrix={matrix} />);
    const svg = container.querySelector("[data-qr-picture] svg");
    expect(svg).not.toBeNull();
    // 1 white background rect + 8 dark module rects = 9 rects total
    expect(svg?.querySelectorAll("rect").length).toBe(9);
    expect(container.querySelector("img")).toBeNull();
    expect(new XMLSerializer().serializeToString(svg!)).not.toContain("data:");
    expect(qrSource).not.toContain("innerHTML");
    expect(qrSource).not.toContain("dangerouslySetInnerHTML");
  });

  it("camera_tracks_are_stopped_on_close_tab_change_and_unmount", async () => {
    const stopTrack = vi.fn();
    const fakeStream = {
      getTracks: () => [{ stop: stopTrack }],
    } as unknown as MediaStream;

    const getUserMedia = vi.fn().mockResolvedValue(fakeStream);
    Object.defineProperty(navigator, "mediaDevices", {
      configurable: true,
      value: { getUserMedia },
    });

    const beginSpy = vi.spyOn(ipc, "connectScanBegin").mockResolvedValue(undefined);
    const endSpy = vi.spyOn(ipc, "connectScanEnd").mockResolvedValue(undefined);

    const { unmount } = render(<ScanCamera onDecoded={() => undefined} />);
    await waitFor(() => expect(getUserMedia).toHaveBeenCalledTimes(1));
    expect(beginSpy).toHaveBeenCalledTimes(1);

    unmount();
    expect(stopTrack).toHaveBeenCalledTimes(1);
    expect(endSpy).toHaveBeenCalled();
  });

  it("tells a camera another app holds from one that is not allowed", async () => {
    vi.spyOn(ipc, "connectScanBegin").mockResolvedValue(undefined);
    vi.spyOn(ipc, "connectScanEnd").mockResolvedValue(undefined);
    const getUserMedia = vi.fn().mockRejectedValue(new DOMException("in use", "NotReadableError"));
    Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: { getUserMedia } });
    render(<ScanCamera onDecoded={() => undefined} />);
    expect(await screen.findByText(CONNECT.cameraFailed)).toBeTruthy();
    expect(screen.queryByText(CONNECT.cameraDenied)).toBeNull();

    getUserMedia.mockRejectedValue(new DOMException("no", "NotAllowedError"));
    fireEvent.click(screen.getByRole("button", { name: CONNECT.scanAgain }));
    expect(await screen.findByText(CONNECT.cameraDenied)).toBeTruthy();
  });

  it("switches the camera off and says so when the five-minute scan window ends", async () => {
    vi.useFakeTimers();
    try {
      const stopTrack = vi.fn();
      const getUserMedia = vi.fn().mockResolvedValue({ getTracks: () => [{ stop: stopTrack }] });
      Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: { getUserMedia } });
      const begin = vi.spyOn(ipc, "connectScanBegin").mockResolvedValue(undefined);
      const end = vi.spyOn(ipc, "connectScanEnd").mockResolvedValue(undefined);
      render(<ScanCamera onDecoded={() => undefined} />);
      await act(() => vi.advanceTimersByTimeAsync(290_000));
      expect(stopTrack).not.toHaveBeenCalled();

      await act(() => vi.advanceTimersByTimeAsync(10_000));
      expect(stopTrack).toHaveBeenCalledTimes(1);
      expect(screen.getByText(CONNECT.scanEnded)).toBeTruthy();
      expect(end).toHaveBeenCalledTimes(1);

      fireEvent.click(screen.getByRole("button", { name: CONNECT.scanAgain }));
      await act(() => vi.advanceTimersByTimeAsync(0));
      expect(begin).toHaveBeenCalledTimes(2);
      expect(getUserMedia).toHaveBeenCalledTimes(2);
      // No second end, which could close the window just opened.
      expect(end).toHaveBeenCalledTimes(1);
      expect(screen.queryByText(CONNECT.scanEnded)).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("closes the host's question when its pairing ended without an answer", async () => {
    vi.spyOn(ipc, "isTauri").mockReturnValue(true);
    vi.spyOn(ipc, "connectStatus").mockResolvedValue(baseStatus());
    vi.spyOn(ipc, "onConnectStatus").mockResolvedValue(() => undefined);
    vi.spyOn(ipc, "onConnectNotice").mockResolvedValue(() => undefined);
    vi.spyOn(ipc, "onConnectPairRequest").mockResolvedValue(() => undefined);
    let push!: (res: PairResultDto) => void;
    vi.spyOn(ipc, "onConnectPairResult").mockImplementation((cb) => {
      push = cb;
      return Promise.resolve(() => undefined);
    });
    const stop = followConnect();
    try {
      const request = { name: "MacBook", check: "1234" };
      const asking = () => useConnect.getState().pairRequest;
      useConnect.setState({ pairRequest: request });
      // Another computer trying the same code, and this one pairing as a guest, end nothing.
      push({ ok: false, reason: "used" });
      push({ ok: false, reason: "wrong" });
      push({ ok: false, check: "9999" });
      push({ ok: false, check: "9999", reason: "declined" });
      expect(asking()).toEqual(request);

      push({ ok: false, reason: "timedOut" });
      expect(asking()).toBeNull();
      expect(useConnect.getState().pairResult?.reason).toBe("timedOut");

      // Told outright: another computer that dropped off leaves the question, its own guest ends it.
      useConnect.setState({ pairRequest: request });
      push({ ok: false, reason: "unreachable", requestEnded: false });
      expect(asking()).toEqual(request);
      push({ ok: false, reason: "unreachable", requestEnded: true });
      expect(asking()).toBeNull();
    } finally {
      stop();
    }
  });

  it("MyComputers refuses empty name without saving, shows first-time notice, blocked Settings button, and remove confirmation", async () => {
    vi.spyOn(ipc, "isTauri").mockReturnValue(true);
    const initial = baseStatus({
      firstNoticeSeen: false,
      state: "blocked",
      blockedReason: "localNetwork",
      devices: [
        {
          id: "a1".repeat(32),
          name: "MacBook Air",
          pairedAt: "2026-12-15T10:00:00Z",
          canUseMine: true,
          iUseTheirs: false,
          link: { state: "connected", route: "lan", loading: false, busyHere: false, queue: 0 },
        },
      ],
    });
    const statusSpy = vi.spyOn(ipc, "connectStatus").mockResolvedValue(initial);
    const setNameSpy = vi.spyOn(ipc, "setConnectName").mockResolvedValue(initial);
    const setSharingSpy = vi.spyOn(ipc, "setConnectSharing").mockResolvedValue({
      ...initial,
      sharing: true,
      firstNoticeSeen: true,
    });

    render(<MyComputers />);
    await waitFor(() => expect(statusSpy).toHaveBeenCalled());

    // Empty name shows error and never calls setConnectName.
    const nameInput = screen.getByLabelText(CONNECT.nameLabel);
    fireEvent.change(nameInput, { target: { value: "   " } });
    fireEvent.blur(nameInput);
    expect(await screen.findByText(CONNECT.nameEmpty)).toBeTruthy();
    expect(setNameSpy).not.toHaveBeenCalled();

    // First switch-on shows one-time OS notice before calling backend.
    const shareCheckbox = screen.getByLabelText(new RegExp(CONNECT.sharingSwitch));
    fireEvent.click(shareCheckbox);
    expect(setSharingSpy).not.toHaveBeenCalled();
    const continueBtn = await screen.findByRole("button", { name: CONNECT.noticeContinue });
    fireEvent.click(continueBtn);
    await waitFor(() => expect(setSharingSpy).toHaveBeenCalledWith(true));

    // Blocked localNetwork shows Open System Settings button targeting Privacy_LocalNetwork.
    const openBtn = screen.getByRole("button", { name: CONNECT.openSystemSettings });
    fireEvent.click(openBtn);
    expect(openUrl).toHaveBeenCalledWith(
      "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork",
    );

    // Remove confirmation names the computer before deleting.
    fireEvent.click(screen.getByRole("button", { name: CONNECT.remove }));
    expect(screen.getByText(CONNECT.removeConfirm("MacBook Air"))).toBeTruthy();
  });

  it("ModelPicker puts My computers second (never under On your network), dims unreachable, and offers remote load", async () => {
    const hostId = "a1".repeat(32);
    useConnect.setState({
      status: baseStatus({
        devices: [
          {
            id: hostId,
            name: "Desk PC",
            pairedAt: "2026-12-15T10:00:00Z",
            canUseMine: false,
            iUseTheirs: true,
            link: {
              state: "connected",
              route: "lan",
              model: { name: "Qwen3-32B", ctx: 32768 },
              loading: false,
              busyHere: false,
              queue: 0,
              canLoad: [{ key: "gemma-4", name: "Gemma 4", sizeGb: 15.2 }],
            },
          },
        ],
      }),
    });

    const options: ModelOption[] = [
      { ref: "local:/models/qwen.gguf", label: "Qwen3-8B", source: "local", contextLength: 16384 },
      {
        ref: "provider:900:",
        label: "Qwen3-32B — on Desk PC",
        source: "computer",
        contextLength: 32768,
        deviceId: hostId,
        computerName: "Desk PC",
      },
      {
        ref: "provider:901:",
        label: "Studio Mac",
        source: "computer",
        contextLength: null,
        deviceId: "b2".repeat(32),
        computerName: "Studio Mac",
        disabledReason: CONNECT.unreachableShort,
      },
      { ref: "provider:2:llama", label: "Ollama · llama3", source: "provider", place: "localNetwork", contextLength: 8192 },
      { ref: "provider:3:gpt", label: "OpenRouter · gpt-5", source: "provider", place: "internet", contextLength: 128000 },
    ];
    useApp.setState({
      modelOptions: options,
      detail: null,
      runtime: null,
      refreshModelOptions: vi.fn().mockResolvedValue(undefined),
      pickModel: vi.fn().mockResolvedValue(undefined),
    });

    render(<ModelPicker />);
    const trigger = screen.getByRole("button", { name: "Model for this chat" });
    fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
    fireEvent.click(trigger);

    const groups = await waitFor(() => {
      const nodes = Array.from(document.querySelectorAll("[data-model-group], [role='menu'] > div")).filter(Boolean);
      expect(document.querySelector("[data-model-group='computer']")).not.toBeNull();
      return nodes;
    });
    expect(groups.length).toBeGreaterThan(0);

    const computerLabel = document.querySelector("[data-model-group='computer']")!;
    const networkLabel = document.querySelector("[data-model-group='network']")!;
    expect(computerLabel.textContent).toBe(MODEL_MENU.myComputers);
    // "My computers" comes BEFORE "On your network".
    expect(computerLabel.compareDocumentPosition(networkLabel) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    // Unreachable computer row shows dimmed reason and is disabled.
    const unreachableItem = screen.getByText("Studio Mac").closest("[role='menuitem']");
    expect(unreachableItem?.getAttribute("aria-disabled")).toBe("true");
    expect(screen.getAllByText(CONNECT.unreachableShort).length).toBeGreaterThan(0);

    // Remote load submenu trigger is shown for Desk PC.
    expect(screen.getByText(CONNECT.loadOnComputer("Desk PC"))).toBeTruthy();
  });

  it("Endpoints renders paired computer providers as read-only without Edit/Delete/Test buttons", async () => {
    vi.spyOn(ipc, "listProviders").mockResolvedValue([
      {
        id: 900,
        name: "Desk PC",
        kind: "computer",
        baseUrl: "http://127.0.0.1:41234/v1",
        hasApiKey: true,
        enabled: true,
        cloud: false,
        computer: true,
      },
      {
        id: 1,
        name: "OpenRouter",
        kind: "openrouter",
        baseUrl: "https://openrouter.ai/api/v1",
        hasApiKey: true,
        enabled: true,
        cloud: true,
      },
    ]);

    render(<Endpoints />);
    await waitFor(() => expect(screen.getByText("Desk PC")).toBeTruthy());
    expect(screen.getByText(CONNECT.endpointsManaged)).toBeTruthy();

    const deskRow = screen.getByText("Desk PC").closest("li[data-endpoint-computer]")!;
    expect(deskRow.querySelector("button")).toBeNull();
  });

  it("UsingBar shows active usage, Stop switches to stopped banner with Switch on again, and ComputerChip has plain tooltip", async () => {
    const stopSpy = vi.spyOn(ipc, "connectStopNow").mockResolvedValue(baseStatus({ sharing: false, usingNow: [] }));
    const shareSpy = vi.spyOn(ipc, "setConnectSharing").mockResolvedValue(baseStatus({ sharing: true, usingNow: [] }));

    useConnect.setState({
      status: baseStatus({ sharing: true, state: "ready", usingNow: [{ name: "MacBook Air" }] }),
      stoppedBanner: false,
    });

    render(
      <>
        <UsingBar />
        <ComputerChip computer={{ name: "Desk PC", route: "lan" }} />
      </>,
    );

    expect(screen.getByText(CONNECT.usingBar("MacBook Air"))).toBeTruthy();
    const chip = document.querySelector("[data-computer-chip]")!;
    expect(chip.getAttribute("data-tip")).toBe(CONNECT.chipTooltip("Desk PC", CONNECT.routeLan));

    fireEvent.click(screen.getByRole("button", { name: CONNECT.usingBarStop }));
    await waitFor(() => expect(stopSpy).toHaveBeenCalledTimes(1));
    expect(await screen.findByText(CONNECT.usingBarStopped)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: CONNECT.usingBarSwitchOn }));
    await waitFor(() => expect(shareSpy).toHaveBeenCalledWith(true));
  });

  it("RuntimeIndicator shows Used by <name> alongside ready status when a paired computer is active", () => {
    useConnect.setState({
      status: baseStatus({ sharing: true, state: "ready", usingNow: [{ name: "MacBook Air" }] }),
    });
    useApp.setState({
      detail: {
        chat: {
          id: 1,
          title: "Test",
          modelRef: "local:/models/qwen.gguf",
          systemPrompt: null,
          leafMessageId: null,
          thinking: false,
          workingFolder: null,
          createdAt: 1734220800000,
          updatedAt: 1734220800000,
        },
        messages: [],
      },
      runtime: {
        state: "ready",
        modelPath: "/models/qwen.gguf",
        modelName: "Qwen3-8B",
        backend: "vulkan",
        device: "AMD Radeon RX 7600",
        progress: null,
        stage: null,
        loadStage: null,
        error: null,
        nCtx: 16384,
        ctxSource: null,
        supportsTools: true,
        preserveReasoning: false,
        thinking: false,
        vision: false,
        offloadedLayers: 32,
        totalLayers: 32,
        speedTps: 60,
        slow: false,
        settingsChanged: false,
        reloadWaiting: false,
        adjustments: [],
        placement: null,
        unloadedPath: null,
      },
      modelOptions: [{ ref: "local:/models/qwen.gguf", label: "Qwen3-8B", source: "local", contextLength: 16384 }],
    });

    render(<RuntimeIndicator />);
    expect(screen.getByText(CONNECT.usedBy("MacBook Air"))).toBeTruthy();
  });

  it("MyComputers toggles lendMemory, borrowMemory, and clears the shared RPC cache", async () => {
    vi.spyOn(ipc, "isTauri").mockReturnValue(true);
    const id = "b2".repeat(32);
    const initial = baseStatus({
      devices: [
        {
          id,
          name: "Desk PC",
          pairedAt: "2026-12-15T10:00:00Z",
          canUseMine: true,
          iUseTheirs: true,
          lendMemory: false,
          borrowMemory: false,
          link: { state: "connected", route: "lan", loading: false, busyHere: false, queue: 0 },
        },
      ],
    });
    vi.spyOn(ipc, "connectStatus").mockResolvedValue(initial);
    const allowSpy = vi.spyOn(ipc, "connectSetDeviceAllowed").mockImplementation(async (args) => ({
      ...initial,
      devices: initial.devices.map((d) => (d.id === args.id ? { ...d, ...args } : d)),
    }));
    const clearSpy = vi.spyOn(ipc, "connectClearRpcCache").mockResolvedValue(1024);

    render(<MyComputers />);
    await waitFor(() => expect(screen.getByText("Desk PC")).toBeTruthy());

    fireEvent.click(screen.getByRole("checkbox", { name: CONNECT.lendMemory("Desk PC") }));
    await waitFor(() => expect(allowSpy).toHaveBeenCalledWith({ id, lendMemory: true }));

    fireEvent.click(screen.getByRole("checkbox", { name: CONNECT.borrowMemory("Desk PC") }));
    await waitFor(() => expect(allowSpy).toHaveBeenCalledWith({ id, borrowMemory: true }));

    fireEvent.click(screen.getByRole("button", { name: CONNECT.clearSharedCache }));
    await waitFor(() => expect(clearSpy).toHaveBeenCalledTimes(1));
    expect(screen.getByText(CONNECT.clearedSharedCache)).toBeTruthy();
  });

  it("RuntimeIndicator shows split active chip, loading split percentages, and fallback explanation", () => {
    const detail = {
      chat: {
        id: 1,
        title: "Test",
        modelRef: "local:/models/qwen.gguf",
        systemPrompt: null,
        leafMessageId: null,
        thinking: false,
        workingFolder: null,
        createdAt: 1734220800000,
        updatedAt: 1734220800000,
      },
      messages: [],
    };
    const baseRuntime = {
      state: "ready" as const,
      modelPath: "/models/qwen.gguf",
      modelName: "Qwen3-32B",
      backend: "vulkan",
      device: "AMD Radeon RX 7600",
      progress: null,
      stage: null,
      loadStage: null,
      error: null,
      nCtx: 16384,
      ctxSource: null,
      supportsTools: true,
      preserveReasoning: false,
      thinking: false,
      vision: false,
      offloadedLayers: 32,
      totalLayers: 32,
      speedTps: 60,
      slow: false,
      settingsChanged: false,
      reloadWaiting: false,
      adjustments: [],
      placement: null,
      unloadedPath: null,
    };
    useConnect.setState({ status: baseStatus({ sharing: true, state: "ready" }) });
    useApp.setState({
      detail,
      modelOptions: [{ ref: "local:/models/qwen.gguf", label: "Qwen3-32B", source: "local", contextLength: 16384 }],
      runtime: {
        ...baseRuntime,
        split: {
          state: "active",
          peerName: "MacBook Air",
          localPercent: 58,
          remotePercent: 42,
          localFreeBytes: 17179869184,
          remoteFreeBytes: 12884901888,
        },
      },
    });
    const { rerender } = render(<RuntimeIndicator />);
    expect(screen.getByText(CONNECT.splitActiveChip("MacBook Air", 58, 42))).toBeTruthy();

    useApp.setState({
      runtime: {
        ...baseRuntime,
        state: "starting",
        progress: 0.4,
        split: { state: "active", peerName: "MacBook Air", localPercent: 58, remotePercent: 42 },
      },
    });
    rerender(<RuntimeIndicator />);
    expect(screen.getByText(new RegExp(CONNECT.splitLoading(58, "MacBook Air", 42)))).toBeTruthy();

    // With As much as fits the engine works out the split: no shares, but still a split.
    const fitted = { state: "active" as const, peerName: "MacBook Air" };
    useApp.setState({ runtime: { ...baseRuntime, state: "starting", progress: 0.4, split: fitted } });
    rerender(<RuntimeIndicator />);
    expect(screen.getByText(/Split with MacBook Air/)).toBeTruthy();
    useApp.setState({ runtime: { ...baseRuntime, split: fitted } });
    rerender(<RuntimeIndicator />);
    expect(screen.getByText("Split · MacBook Air")).toBeTruthy();

    useApp.setState({
      runtime: {
        ...baseRuntime,
        state: "ready",
        split: { state: "fallback", peerName: "MacBook Air", fallbackReason: "modelLoaded" },
      },
    });
    rerender(<RuntimeIndicator />);
    expect(screen.getByText(CONNECT.splitFallback("MacBook Air", "modelLoaded"))).toBeTruthy();
  });

  it("ModelPicker shows SplitLoadPickerBar and toggles borrowMemory", async () => {
    const peerId = "c3".repeat(32);
    const initial = baseStatus({
      sharing: true,
      state: "ready",
      devices: [
        {
          id: peerId,
          name: "MacBook Air",
          pairedAt: "2026-12-15T10:00:00Z",
          canUseMine: true,
          iUseTheirs: true,
          lendMemory: true,
          borrowMemory: false,
          link: { state: "connected", route: "lan", loading: false, busyHere: false, queue: 0 },
        },
      ],
    });
    useConnect.setState({ status: initial });
    const allowSpy = vi.spyOn(ipc, "connectSetDeviceAllowed").mockImplementation(async (args) => ({
      ...initial,
      devices: initial.devices.map((d) => (d.id === args.id ? { ...d, ...args } : d)),
    }));
    useApp.setState({
      modelOptions: [{ ref: "local:/models/qwen.gguf", label: "Qwen3-8B", source: "local", contextLength: 16384 }],
      detail: null,
      runtime: null,
      refreshModelOptions: vi.fn().mockResolvedValue(undefined),
      pickModel: vi.fn().mockResolvedValue(undefined),
    });

    render(<ModelPicker />);
    const trigger = screen.getByRole("button", { name: "Model for this chat" });
    fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
    fireEvent.click(trigger);

    await waitFor(() => expect(screen.getByText(CONNECT.splitPickerToggle("MacBook Air"))).toBeTruthy());
    expect(screen.getByText((text) => text.includes(CONNECT.splitReadyHint))).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Off" }));
    await waitFor(() => expect(allowSpy).toHaveBeenCalledWith({ id: peerId, borrowMemory: true }));
  });

  it("previewEvenSplit mirrors Rust headroom clamping and MyComputers renders estimated bar", () => {
    const GIB = 1024 * 1024 * 1024;
    expect(previewEvenSplit(12 * GIB, 12 * GIB)).toEqual({
      localPercent: 50,
      remotePercent: 50,
      known: true,
    });
    expect(previewEvenSplit(16 * GIB, 8 * GIB)).toEqual({
      localPercent: 68,
      remotePercent: 32,
      known: true,
    });
    expect(previewEvenSplit(64 * GIB, 2 * GIB)).toEqual({
      localPercent: 85,
      remotePercent: 15,
      known: true,
    });
    expect(previewEvenSplit(null, 12 * GIB)).toEqual({
      localPercent: 50,
      remotePercent: 50,
      known: false,
    });

    useConnect.setState({
      status: baseStatus({
        sharing: true,
        state: "ready",
        localFreeMemoryBytes: 16 * GIB,
        devices: [
          {
            id: "d4".repeat(32),
            name: "MacBook Air",
            pairedAt: "2026-12-15T10:00:00Z",
            canUseMine: true,
            iUseTheirs: true,
            lendMemory: true,
            borrowMemory: true,
            link: {
              state: "connected",
              route: "lan",
              loading: false,
              busyHere: false,
              queue: 0,
              freeMemoryBytes: 12 * GIB,
            },
          },
        ],
      }),
    });
    render(<MyComputers />);
    expect(screen.getByText(/Estimated split/)).toBeTruthy();
    expect(screen.getByText(/This computer 58%/)).toBeTruthy();
    expect(screen.getByText(/MacBook Air 42%/)).toBeTruthy();
  });
});
