// [0.8.8] Microphone enumeration, loopback/system-audio detection, and Hands Free mic preference.

export interface MicrophoneDevice {
  deviceId: string;
  groupId: string;
  label: string;
  hasLabel: boolean;
  isDefault: boolean;
  isLoopback: boolean;
}

export interface PickMicrophoneOptions {
  /** Skip the OS-default pass-through (used when the opened default was already detected as loopback). */
  ignoreDefault?: boolean;
  /** Exclude a specific deviceId (e.g., the loopback device that was just opened). */
  excludeDeviceId?: string | null;
}

export const HANDSFREE_MIC_STORAGE_KEY = "harnessui.handsfree.micDeviceId";
export const HANDSFREE_MIC_EVENT = "handsfree-mic-changed";

const LOOPBACK_PATTERN =
  /\b(?:stereo\s*mix|what\s*u\s*hear|wave\s*out|waveout|rec\.?\s*playback|loop-?back|blackhole|soundflower|vb-audio|vb-cable|hi-fi\s*cable|cable(?:-[a-d])?\s*output|voicemeeter|virtual\s*audio|virtual\s*cable|monitor\s*of|desktop\s*audio|system\s*audio|background\s*music|broadcast\s*stream\s*mix|wave\s*link\s*(?:system|stream|monitor|browser|game|music|sfx|aux)|sonar\s*-\s*(?:game|gaming|media|chat|aux|stream)|screencapture|ndi\s*audio|obs\s*virtual|mix\s*minus|pc\s*audio|ishowu|soundiphon|rogue\s*amoeba|existential\s*audio|steam\s*streaming\s*(?:microphone|speakers)|virtual\s*desktop\s*audio)\b|elgato.*stream/i;

const PHYSICAL_MIC_PREF_PATTERN =
  /\b(?:mic|microphone|headset|airpods|built-in|array|yeti|shure|rode|blue|hyperx|fifine|at2020|scarlett|focusrite|macbook|webcam|usb)\b/i;

/** Returns true when an audio input label matches a known virtual/system-audio loopback source. */
export function isLoopbackAudioInput(label: string): boolean {
  const trimmed = label.trim();
  if (!trimmed) return false;
  return LOOPBACK_PATTERN.test(trimmed);
}

/** Enumerates available audio input devices, resolving synthetic `"default"` / `"communications"` entries. */
export async function listMicrophones(): Promise<MicrophoneDevice[]> {
  const media = typeof navigator !== "undefined" ? navigator.mediaDevices : undefined;
  if (!media?.enumerateDevices) return [];
  let raw: MediaDeviceInfo[];
  try {
    raw = await media.enumerateDevices();
  } catch {
    return [];
  }
  const inputs = raw.filter(
    (d) => d.kind === "audioinput" && d.deviceId.trim().length > 0,
  );
  if (inputs.length === 0) return [];

  const syntheticDefault = inputs.find((d) => d.deviceId === "default");
  const seenIds = new Set<string>();
  const realInputs: MediaDeviceInfo[] = [];
  for (const d of inputs) {
    if (d.deviceId === "default" || d.deviceId === "communications") continue;
    if (seenIds.has(d.deviceId)) continue;
    seenIds.add(d.deviceId);
    realInputs.push(d);
  }

  if (realInputs.length === 0) {
    const entry = syntheticDefault ?? inputs[0]!;
    const rawLabel = entry.label.trim();
    const label = rawLabel || "Default microphone";
    return [
      {
        deviceId: entry.deviceId,
        groupId: entry.groupId ?? "",
        label,
        hasLabel: rawLabel.length > 0,
        isDefault: true,
        isLoopback: isLoopbackAudioInput(rawLabel),
      },
    ];
  }

  let matchedDefaultIndex = -1;
  if (!syntheticDefault) {
    // macOS WKWebView/Safari omits a synthetic "default" entry; the first device is the OS default.
    matchedDefaultIndex = 0;
  } else {
    const defaultGroupId = syntheticDefault.groupId ?? "";
    const rawDef = (syntheticDefault.label ?? "").trim();
    const strippedKnown = rawDef
      .replace(/^\s*(?:default|communications)\s*[-–—:]\s*/i, "")
      .trim()
      .toLowerCase();
    const sepMatch = rawDef.match(/\s*[-–—:]\s*(.+)$/);
    const strippedGeneric = sepMatch ? sepMatch[1]!.trim().toLowerCase() : "";

    const candidates = [strippedKnown, strippedGeneric].filter((s) => s.length > 0);
    if (candidates.length > 0) {
      matchedDefaultIndex = realInputs.findIndex((d) => {
        const real = d.label.trim().toLowerCase();
        return real.length > 0 && candidates.includes(real);
      });
    }
    if (matchedDefaultIndex === -1 && defaultGroupId) {
      matchedDefaultIndex = realInputs.findIndex((d) => d.groupId === defaultGroupId);
    }
    if (matchedDefaultIndex === -1 && candidates.length > 0) {
      matchedDefaultIndex = realInputs.findIndex((d) => {
        const real = d.label.trim().toLowerCase();
        return (
          real.length > 0 &&
          candidates.some((c) => real === c || real.endsWith(c))
        );
      });
    }
  }

  return realInputs.map((d, idx) => {
    const rawLabel = d.label.trim();
    const label = rawLabel || `Microphone ${idx + 1}`;
    return {
      deviceId: d.deviceId,
      groupId: d.groupId ?? "",
      label,
      hasLabel: rawLabel.length > 0,
      isDefault: idx === matchedDefaultIndex,
      isLoopback: isLoopbackAudioInput(rawLabel),
    };
  });
}

/** Orders physical microphones first (OS default, then named mics), with loopback sources last. */
export function sortMicrophones(devices: readonly MicrophoneDevice[]): MicrophoneDevice[] {
  return devices
    .map((device, index) => ({ device, index }))
    .sort((a, b) => {
      if (a.device.isLoopback !== b.device.isLoopback) {
        return a.device.isLoopback ? 1 : -1;
      }
      if (!a.device.isLoopback) {
        if (a.device.isDefault !== b.device.isDefault) {
          return a.device.isDefault ? -1 : 1;
        }
        const aPref = PHYSICAL_MIC_PREF_PATTERN.test(a.device.label);
        const bPref = PHYSICAL_MIC_PREF_PATTERN.test(b.device.label);
        if (aPref !== bPref) {
          return aPref ? -1 : 1;
        }
      }
      return a.index - b.index;
    })
    .map((item) => item.device);
}

/**
 * Selects the microphone to open:
 * - Honors `preferredDeviceId` if present in `devices`.
 * - Returns `null` when the OS default exists and is not a loopback/system-audio input (unless `ignoreDefault`).
 * - Otherwise picks the best physical non-loopback microphone (preferring mic/headset/airpods/built-in/array/etc.).
 */
export function pickPhysicalMicrophone(
  devices: readonly MicrophoneDevice[],
  preferredDeviceId?: string | null,
  opts?: PickMicrophoneOptions,
): MicrophoneDevice | null {
  const pref = preferredDeviceId?.trim();
  if (pref) {
    const exact = devices.find((d) => d.deviceId === pref);
    if (exact) return exact;
  }

  if (!opts?.ignoreDefault) {
    const osDefault = devices.find((d) => d.isDefault);
    if (osDefault && !osDefault.isLoopback) {
      return null;
    }
  }

  const exclude = opts?.excludeDeviceId?.trim() || null;
  const candidates = devices.filter(
    (d) => !d.isLoopback && (!exclude || d.deviceId !== exclude),
  );
  if (candidates.length === 0) return null;

  const preferred = candidates.find((d) => PHYSICAL_MIC_PREF_PATTERN.test(d.label));
  return preferred ?? candidates[0] ?? null;
}

export function loadHandsFreeMicId(): string | null {
  try {
    if (typeof localStorage === "undefined") return null;
    const raw = localStorage.getItem(HANDSFREE_MIC_STORAGE_KEY);
    const trimmed = raw?.trim();
    return trimmed ? trimmed : null;
  } catch {
    return null;
  }
}

export function saveHandsFreeMicId(deviceId: string | null): void {
  const normalized = deviceId?.trim() || null;
  try {
    if (typeof localStorage !== "undefined") {
      if (normalized) {
        localStorage.setItem(HANDSFREE_MIC_STORAGE_KEY, normalized);
      } else {
        localStorage.removeItem(HANDSFREE_MIC_STORAGE_KEY);
      }
    }
  } catch {
    // Ignore storage errors in restricted contexts / jsdom.
  }
  try {
    if (typeof window !== "undefined") {
      window.dispatchEvent(
        new CustomEvent<string | null>(HANDSFREE_MIC_EVENT, { detail: normalized }),
      );
    }
  } catch {
    // Ignore event dispatch failures in non-browser environments.
  }
}

export const VOICE_MIC_STORAGE_KEY = "harnessui.voice.micDeviceId";
export const VOICE_MIC_EVENT = "voice-mic-changed";

export function loadVoiceMicId(): string | null {
  try {
    if (typeof localStorage === "undefined") return null;
    const raw = localStorage.getItem(VOICE_MIC_STORAGE_KEY);
    const trimmed = raw?.trim();
    return trimmed ? trimmed : null;
  } catch {
    return null;
  }
}

export function saveVoiceMicId(deviceId: string | null): void {
  const normalized = deviceId?.trim() || null;
  try {
    if (typeof localStorage !== "undefined") {
      if (normalized) {
        localStorage.setItem(VOICE_MIC_STORAGE_KEY, normalized);
      } else {
        localStorage.removeItem(VOICE_MIC_STORAGE_KEY);
      }
    }
  } catch {
    // Ignore storage errors in restricted contexts / jsdom.
  }
  try {
    if (typeof window !== "undefined") {
      window.dispatchEvent(
        new CustomEvent<string | null>(VOICE_MIC_EVENT, { detail: normalized }),
      );
    }
  } catch {
    // Ignore event dispatch failures in non-browser environments.
  }
}
