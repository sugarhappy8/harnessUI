// [0.8.8] Microphone enumeration, loopback/system-audio detection, and Hands Free mic preference.

export interface MicrophoneDevice {
  deviceId: string;
  groupId: string;
  label: string;
  isDefault: boolean;
  isLoopback: boolean;
}

export const HANDSFREE_MIC_STORAGE_KEY = "harnessui.handsfree.micDeviceId";
export const HANDSFREE_MIC_EVENT = "handsfree-mic-changed";

const LOOPBACK_PATTERN =
  /\b(?:stereo\s*mix|what\s*u\s*hear|wave\s*out|waveout|rec\.?\s*playback|loopback|blackhole|soundflower|vb-cable|cable\s*output|voicemeeter|virtual\s*audio|virtual\s*cable|monitor\s*of|desktop\s*audio|system\s*audio|background\s*music|wave\s*link\s*system|wave\s*link\s*stream|wave\s*link\s*monitor|sonar\s*-\s*(?:game|media|chat|aux)|screencapture|ndi\s*audio|obs\s*virtual|mix\s*minus|pc\s*audio)\b|elgato.*stream/i;

const PHYSICAL_MIC_PREF_PATTERN = /\b(?:mic|microphone|headset|airpods|built-in|array)\b/i;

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
  const inputs = raw.filter((d) => d.kind === "audioinput");
  if (inputs.length === 0) return [];

  const syntheticDefault = inputs.find((d) => d.deviceId === "default");
  const realInputs = inputs.filter(
    (d) => d.deviceId !== "default" && d.deviceId !== "communications",
  );

  if (realInputs.length === 0) {
    const entry = syntheticDefault ?? inputs[0]!;
    const label = entry.label.trim() || "Default microphone";
    return [
      {
        deviceId: entry.deviceId,
        groupId: entry.groupId ?? "",
        label,
        isDefault: true,
        isLoopback: isLoopbackAudioInput(label),
      },
    ];
  }

  const defaultGroupId = syntheticDefault?.groupId ?? "";
  const defaultLabel = (syntheticDefault?.label ?? "")
    .replace(/^\s*(?:default|communications)\s*[-–—:]\s*/i, "")
    .trim()
    .toLowerCase();

  let matchedDefaultIndex = -1;
  if (syntheticDefault) {
    if (defaultLabel) {
      matchedDefaultIndex = realInputs.findIndex(
        (d) => d.label.trim().toLowerCase() === defaultLabel,
      );
    }
    if (matchedDefaultIndex === -1 && defaultGroupId) {
      matchedDefaultIndex = realInputs.findIndex(
        (d) => d.groupId === defaultGroupId,
      );
    }
  }

  return realInputs.map((d, idx) => {
    const label = d.label.trim() || `Microphone ${idx + 1}`;
    return {
      deviceId: d.deviceId,
      groupId: d.groupId ?? "",
      label,
      isDefault: idx === matchedDefaultIndex,
      isLoopback: isLoopbackAudioInput(label),
    };
  });
}

/**
 * Selects the microphone to open:
 * - Honors `preferredDeviceId` if present in `devices`.
 * - Returns `null` when the OS default exists and is not a loopback/system-audio input.
 * - Otherwise picks the best physical non-loopback microphone (preferring mic/headset/airpods/built-in/array).
 */
export function pickPhysicalMicrophone(
  devices: readonly MicrophoneDevice[],
  preferredDeviceId?: string | null,
): MicrophoneDevice | null {
  const pref = preferredDeviceId?.trim();
  if (pref) {
    const exact = devices.find((d) => d.deviceId === pref);
    if (exact) return exact;
  }

  const osDefault = devices.find((d) => d.isDefault);
  if (osDefault && !osDefault.isLoopback) {
    return null;
  }

  const candidates = devices.filter((d) => !d.isLoopback);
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
