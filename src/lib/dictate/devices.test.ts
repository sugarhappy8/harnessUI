import { afterEach, describe, expect, it, vi } from "vitest";
import {
  isLoopbackAudioInput,
  listMicrophones,
  pickPhysicalMicrophone,
  sortMicrophones,
  type MicrophoneDevice,
} from "./devices";
import { openMicrophone } from "./recorder";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("isLoopbackAudioInput", () => {
  it("flags common Windows, macOS, and Linux loopback/system-audio devices", () => {
    const loopbacks = [
      "Stereo Mix (Realtek(R) Audio)",
      "What U Hear (Sound Blaster)",
      "BlackHole 2ch",
      "Soundflower (2ch)",
      "CABLE Output (VB-Audio Virtual Cable)",
      "VoiceMeeter Output",
      "Monitor of Built-in Audio Analog Stereo",
      "Wave Link System",
      "SteelSeries Sonar - Game",
      "SteelSeries Sonar - Gaming",
      "SteelSeries Sonar - Media",
      "SteelSeries Sonar - Stream",
      "Focusrite Loop-back",
      "GoXLR Broadcast Stream Mix",
      "Loopback Audio",
      "Background Music",
      "Desktop Audio",
      "OBS Virtual Camera Audio",
      "Elgato Stream Mix",
      "iShowU Audio Capture",
      "Steam Streaming Speakers",
    ];
    for (const label of loopbacks) {
      expect(isLoopbackAudioInput(label), label).toBe(true);
    }
  });

  it("allows real physical microphones", () => {
    const mics = [
      "MacBook Air Microphone",
      "USB Microphone",
      "AirPods Pro",
      "Blue Yeti",
      "Elgato Wave:3",
      "Wave Link MicrophoneFX",
      "NVIDIA Broadcast",
      "SteelSeries Sonar - Microphone",
      "Realtek Microphone Array",
    ];
    for (const label of mics) {
      expect(isLoopbackAudioInput(label), label).toBe(false);
    }
  });
});

describe("listMicrophones and pickPhysicalMicrophone", () => {
  it("marks the real device matching synthetic default and skips loopback defaults", async () => {
    vi.stubGlobal("navigator", {
      mediaDevices: {
        enumerateDevices: vi.fn().mockResolvedValue([
          {
            kind: "audioinput",
            deviceId: "default",
            groupId: "g-loop",
            label: "Default - Stereo Mix (Realtek(R) Audio)",
          },
          {
            kind: "audioinput",
            deviceId: "loop-1",
            groupId: "g-loop",
            label: "Stereo Mix (Realtek(R) Audio)",
          },
          {
            kind: "audioinput",
            deviceId: "line-1",
            groupId: "g-line",
            label: "Line In",
          },
          {
            kind: "audioinput",
            deviceId: "mic-1",
            groupId: "g-mic",
            label: "USB Microphone",
          },
          {
            kind: "audiooutput",
            deviceId: "spk-1",
            groupId: "g-spk",
            label: "Speakers",
          },
        ]),
      },
    });

    const devices = await listMicrophones();
    expect(devices).toHaveLength(3);
    expect(devices.find((d) => d.deviceId === "loop-1")?.isDefault).toBe(true);
    expect(devices.find((d) => d.deviceId === "loop-1")?.isLoopback).toBe(true);
    expect(devices.every((d) => d.hasLabel)).toBe(true);

    const chosen = pickPhysicalMicrophone(devices);
    expect(chosen?.deviceId).toBe("mic-1");

    const explicit = pickPhysicalMicrophone(devices, "loop-1");
    expect(explicit?.deviceId).toBe("loop-1");
  });

  it("filters empty pre-permission deviceId entries and marks hasLabel false when labels are empty", async () => {
    vi.stubGlobal("navigator", {
      mediaDevices: {
        enumerateDevices: vi.fn().mockResolvedValue([
          { kind: "audioinput", deviceId: "", groupId: "", label: "" },
          { kind: "audioinput", deviceId: "mic-raw", groupId: "", label: "" },
        ]),
      },
    });

    const devices = await listMicrophones();
    expect(devices).toHaveLength(1);
    expect(devices[0]?.deviceId).toBe("mic-raw");
    expect(devices[0]?.hasLabel).toBe(false);
    expect(devices[0]?.label).toBe("Microphone 1");
  });

  it("treats the first real device as OS default when no synthetic default exists (macOS WKWebView)", async () => {
    vi.stubGlobal("navigator", {
      mediaDevices: {
        enumerateDevices: vi.fn().mockResolvedValue([
          { kind: "audioinput", deviceId: "bh-2ch", groupId: "g1", label: "BlackHole 2ch" },
          { kind: "audioinput", deviceId: "mb-mic", groupId: "g2", label: "MacBook Air Microphone" },
        ]),
      },
    });

    const devices = await listMicrophones();
    expect(devices[0]?.isDefault).toBe(true);
    expect(devices[0]?.isLoopback).toBe(true);
    expect(pickPhysicalMicrophone(devices)?.deviceId).toBe("mb-mic");
  });

  it("matches localized Windows default prefix to its underlying loopback device", async () => {
    vi.stubGlobal("navigator", {
      mediaDevices: {
        enumerateDevices: vi.fn().mockResolvedValue([
          {
            kind: "audioinput",
            deviceId: "default",
            groupId: "g-other",
            label: "Standard - Stereo Mix (Realtek(R) Audio)",
          },
          {
            kind: "audioinput",
            deviceId: "loop-de",
            groupId: "g-loop",
            label: "Stereo Mix (Realtek(R) Audio)",
          },
          {
            kind: "audioinput",
            deviceId: "mic-de",
            groupId: "g-mic",
            label: "Blue Yeti",
          },
        ]),
      },
    });

    const devices = await listMicrophones();
    expect(devices.find((d) => d.deviceId === "loop-de")?.isDefault).toBe(true);
    expect(pickPhysicalMicrophone(devices)?.deviceId).toBe("mic-de");
  });

  it("sortMicrophones places default physical mic first, other physical mics next, loopback last", () => {
    const unsorted: MicrophoneDevice[] = [
      { deviceId: "l1", groupId: "g1", label: "BlackHole 2ch", hasLabel: true, isDefault: false, isLoopback: true },
      { deviceId: "p1", groupId: "g2", label: "Line In", hasLabel: true, isDefault: false, isLoopback: false },
      { deviceId: "p2", groupId: "g3", label: "Blue Yeti", hasLabel: true, isDefault: false, isLoopback: false },
      { deviceId: "p3", groupId: "g4", label: "MacBook Air Microphone", hasLabel: true, isDefault: true, isLoopback: false },
    ];
    expect(sortMicrophones(unsorted).map((d) => d.deviceId)).toEqual(["p3", "p2", "p1", "l1"]);
  });

  it("returns null (use OS default) when OS default is already a physical mic", () => {
    const devices: MicrophoneDevice[] = [
      {
        deviceId: "mic-1",
        groupId: "g1",
        label: "MacBook Air Microphone",
        hasLabel: true,
        isDefault: true,
        isLoopback: false,
      },
      {
        deviceId: "bh-1",
        groupId: "g2",
        label: "BlackHole 2ch",
        hasLabel: true,
        isDefault: false,
        isLoopback: true,
      },
    ];
    expect(pickPhysicalMicrophone(devices)).toBeNull();
  });
});

describe("openMicrophone loopback avoidance", () => {
  it("automatically switches away from a loopback OS default before opening stream", async () => {
    const makeStream = (id: string, label: string) => {
      const track = {
        label,
        stop: vi.fn(),
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        getSettings: () => ({ deviceId: id }),
      };
      return {
        track,
        stream: {
          getTracks: () => [track],
          getAudioTracks: () => [track],
        },
      };
    };

    const micStream = makeStream("usb-mic", "USB Microphone");
    const getUserMedia = vi.fn().mockResolvedValue(micStream.stream);
    const enumerateDevices = vi.fn().mockResolvedValue([
      {
        kind: "audioinput",
        deviceId: "default",
        groupId: "g-loop",
        label: "Default - BlackHole 2ch",
      },
      {
        kind: "audioinput",
        deviceId: "bh-2ch",
        groupId: "g-loop",
        label: "BlackHole 2ch",
      },
      {
        kind: "audioinput",
        deviceId: "usb-mic",
        groupId: "g-usb",
        label: "USB Microphone",
      },
    ]);

    class FakeContext {
      sampleRate = 48_000;
      state: AudioContextState = "running";
      audioWorklet = { addModule: vi.fn().mockResolvedValue(undefined) };
      close = vi.fn().mockResolvedValue(undefined);
      resume = vi.fn().mockResolvedValue(undefined);
      createMediaStreamSource() {
        return { connect: vi.fn(), disconnect: vi.fn() };
      }
    }
    class FakeNode {
      port = { onmessage: null };
      disconnect = vi.fn();
    }

    vi.stubGlobal("navigator", {
      mediaDevices: { getUserMedia, enumerateDevices },
      platform: "MacIntel",
    });
    vi.stubGlobal("AudioContext", FakeContext);
    vi.stubGlobal("AudioWorkletNode", FakeNode);

    const onDeviceResolved = vi.fn();
    const mic = await openMicrophone(() => undefined, {
      avoidLoopback: true,
      autoGainControl: false,
      onDeviceResolved,
    });

    expect(getUserMedia).toHaveBeenCalledTimes(1);
    expect(getUserMedia).toHaveBeenCalledWith({
      audio: {
        channelCount: 1,
        echoCancellation: true,
        noiseSuppression: true,
        autoGainControl: false,
        deviceId: { exact: "usb-mic" },
      },
    });
    expect(onDeviceResolved).toHaveBeenCalledWith({
      deviceId: "usb-mic",
      label: "USB Microphone",
      skippedLoopbackLabel: "BlackHole 2ch",
    });
    mic.close();
  });

  it("reopens on a physical mic post-open when labels were hidden before permission", async () => {
    const loopTrack = {
      label: "Stereo Mix (Realtek(R) Audio)",
      stop: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      getSettings: () => ({ deviceId: "loop-1" }),
    };
    const micTrack = {
      label: "Blue Yeti",
      stop: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      getSettings: () => ({ deviceId: "yeti-1" }),
    };
    const getUserMedia = vi
      .fn()
      .mockResolvedValueOnce({
        getTracks: () => [loopTrack],
        getAudioTracks: () => [loopTrack],
      })
      .mockResolvedValueOnce({
        getTracks: () => [micTrack],
        getAudioTracks: () => [micTrack],
      });
    const enumerateDevices = vi
      .fn()
      // First call before permission: labels are empty.
      .mockResolvedValueOnce([
        { kind: "audioinput", deviceId: "default", groupId: "", label: "" },
        { kind: "audioinput", deviceId: "yeti-1", groupId: "", label: "" },
      ])
      // Second call after permission: real labels are visible.
      .mockResolvedValueOnce([
        {
          kind: "audioinput",
          deviceId: "loop-1",
          groupId: "g1",
          label: "Stereo Mix (Realtek(R) Audio)",
        },
        { kind: "audioinput", deviceId: "yeti-1", groupId: "g2", label: "Blue Yeti" },
      ]);

    class FakeContext {
      sampleRate = 48_000;
      state: AudioContextState = "running";
      audioWorklet = { addModule: vi.fn().mockResolvedValue(undefined) };
      close = vi.fn().mockResolvedValue(undefined);
      resume = vi.fn().mockResolvedValue(undefined);
      createMediaStreamSource() {
        return { connect: vi.fn(), disconnect: vi.fn() };
      }
    }
    class FakeNode {
      port = { onmessage: null };
      disconnect = vi.fn();
    }

    vi.stubGlobal("navigator", {
      mediaDevices: { getUserMedia, enumerateDevices },
      platform: "Win32",
    });
    vi.stubGlobal("AudioContext", FakeContext);
    vi.stubGlobal("AudioWorkletNode", FakeNode);

    const onDeviceResolved = vi.fn();
    const mic = await openMicrophone(() => undefined, {
      avoidLoopback: true,
      autoGainControl: false,
      onDeviceResolved,
    });

    expect(loopTrack.stop).toHaveBeenCalledTimes(1);
    expect(getUserMedia).toHaveBeenCalledTimes(2);
    expect(getUserMedia).toHaveBeenLastCalledWith({
      audio: {
        channelCount: 1,
        echoCancellation: true,
        noiseSuppression: true,
        autoGainControl: false,
        deviceId: { exact: "yeti-1" },
      },
    });
    expect(onDeviceResolved).toHaveBeenCalledWith({
      deviceId: "yeti-1",
      label: "Blue Yeti",
      skippedLoopbackLabel: "Stereo Mix (Realtek(R) Audio)",
    });
    mic.close();
  });

  it("stops acquired tracks if signal aborts while getUserMedia is pending", async () => {
    const track = {
      label: "USB Microphone",
      stop: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      getSettings: () => ({ deviceId: "usb-1" }),
    };
    let resolveMedia!: (s: MediaStream) => void;
    const getUserMedia = vi.fn(
      () => new Promise<MediaStream>((res) => { resolveMedia = res; }),
    );
    vi.stubGlobal("navigator", {
      mediaDevices: {
        getUserMedia,
        enumerateDevices: vi.fn().mockResolvedValue([]),
      },
    });

    const ctrl = new AbortController();
    const pending = openMicrophone(() => undefined, {
      avoidLoopback: true,
      signal: ctrl.signal,
    });

    await vi.waitFor(() => expect(getUserMedia).toHaveBeenCalledTimes(1));
    ctrl.abort(new DOMException("cancelled", "AbortError"));
    resolveMedia({
      getTracks: () => [track],
      getAudioTracks: () => [track],
    } as unknown as MediaStream);

    await expect(pending).rejects.toThrow();
    expect(track.stop).toHaveBeenCalledTimes(1);
  });

  it("post-open loopback guard ignores a stale OS default flag and switches to a physical mic", async () => {
    const loopTrack = {
      label: "BlackHole 2ch",
      stop: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      getSettings: () => ({ deviceId: "bh-2ch" }),
    };
    const micTrack = {
      label: "MacBook Air Microphone",
      stop: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      getSettings: () => ({ deviceId: "mb-mic" }),
    };
    const getUserMedia = vi
      .fn()
      .mockResolvedValueOnce({
        getTracks: () => [loopTrack],
        getAudioTracks: () => [loopTrack],
      })
      .mockResolvedValueOnce({
        getTracks: () => [micTrack],
        getAudioTracks: () => [micTrack],
      });
    const enumerateDevices = vi
      .fn()
      // First call before permission: no labels.
      .mockResolvedValueOnce([
        { kind: "audioinput", deviceId: "mb-mic", groupId: "", label: "" },
        { kind: "audioinput", deviceId: "bh-2ch", groupId: "", label: "" },
      ])
      // Second call after opening BlackHole: first entry is physical mic (treated as default).
      .mockResolvedValueOnce([
        { kind: "audioinput", deviceId: "mb-mic", groupId: "g1", label: "MacBook Air Microphone" },
        { kind: "audioinput", deviceId: "bh-2ch", groupId: "g2", label: "BlackHole 2ch" },
      ]);

    class FakeContext {
      sampleRate = 48_000;
      state: AudioContextState = "running";
      audioWorklet = { addModule: vi.fn().mockResolvedValue(undefined) };
      close = vi.fn().mockResolvedValue(undefined);
      resume = vi.fn().mockResolvedValue(undefined);
      createMediaStreamSource() {
        return { connect: vi.fn(), disconnect: vi.fn() };
      }
    }
    class FakeNode {
      port = { onmessage: null };
      disconnect = vi.fn();
    }

    vi.stubGlobal("navigator", {
      mediaDevices: { getUserMedia, enumerateDevices },
    });
    vi.stubGlobal("AudioContext", FakeContext);
    vi.stubGlobal("AudioWorkletNode", FakeNode);

    const onDeviceResolved = vi.fn();
    const mic = await openMicrophone(() => undefined, {
      avoidLoopback: true,
      autoGainControl: false,
      onDeviceResolved,
    });

    expect(loopTrack.stop).toHaveBeenCalledTimes(1);
    expect(getUserMedia).toHaveBeenCalledTimes(2);
    expect(onDeviceResolved).toHaveBeenCalledWith({
      deviceId: "mb-mic",
      label: "MacBook Air Microphone",
      skippedLoopbackLabel: "BlackHole 2ch",
    });
    mic.close();
  });
});

describe("voice microphone preference helpers", () => {
  it("persists, trims, clears, and broadcasts voice mic selection", async () => {
    const {
      VOICE_MIC_EVENT,
      VOICE_MIC_STORAGE_KEY,
      loadVoiceMicId,
      saveVoiceMicId,
    } = await import("./devices");
    const events: (string | null)[] = [];
    const listener = (e: Event) => events.push((e as CustomEvent<string | null>).detail);
    window.addEventListener(VOICE_MIC_EVENT, listener);
    try {
      saveVoiceMicId("  usb-mic-1  ");
      expect(localStorage.getItem(VOICE_MIC_STORAGE_KEY)).toBe("usb-mic-1");
      expect(loadVoiceMicId()).toBe("usb-mic-1");
      saveVoiceMicId("   ");
      expect(localStorage.getItem(VOICE_MIC_STORAGE_KEY)).toBeNull();
      expect(loadVoiceMicId()).toBeNull();
      expect(events).toEqual(["usb-mic-1", null]);
    } finally {
      window.removeEventListener(VOICE_MIC_EVENT, listener);
    }
  });
});

