import { afterEach, describe, expect, it, vi } from "vitest";
import {
  isLoopbackAudioInput,
  listMicrophones,
  pickPhysicalMicrophone,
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
      "SteelSeries Sonar - Media",
      "Loopback Audio",
      "Background Music",
      "Desktop Audio",
      "OBS Virtual Camera Audio",
      "Elgato Stream Mix",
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

    const chosen = pickPhysicalMicrophone(devices);
    expect(chosen?.deviceId).toBe("mic-1");

    const explicit = pickPhysicalMicrophone(devices, "loop-1");
    expect(explicit?.deviceId).toBe("loop-1");
  });

  it("returns null (use OS default) when OS default is already a physical mic", () => {
    const devices: MicrophoneDevice[] = [
      {
        deviceId: "mic-1",
        groupId: "g1",
        label: "MacBook Air Microphone",
        isDefault: true,
        isLoopback: false,
      },
      {
        deviceId: "bh-1",
        groupId: "g2",
        label: "BlackHole 2ch",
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
});
