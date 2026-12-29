// [0.6.5 B17.2] Shared "This computer" hardware strip used by Models → Browse, Studio's Get models,
// and Voice's Get models.
import { useEffect, useState } from "react";
import { Gpu, HardDrive, MemoryStick, Monitor, type LucideIcon } from "lucide-react";
import { formatBytes } from "../../lib/format";
import * as ipc from "../../lib/ipc";
import type { HardwareLine } from "../../lib/types";
import { capacityGb, GET_MODELS, HARDWARE_STRIP_WORDS } from "../../lib/words";

/**
 * This computer in short facts: the graphics card and its memory (on shared memory, the computer's
 * memory with it, never the graphics working set; without one, "Processor only"), the computer's
 * memory, and the models folder's free disk. A figure not known is left out.
 */
export function hardwareChips(h: HardwareLine): { icon: LucideIcon; text: string }[] {
  const chips: { icon: LucideIcon; text: string }[] = [];
  if (h.sharedMemory) {
    chips.push({ icon: Gpu, text: h.ramBytes === null ? h.device : GET_MODELS.shared(h.device, capacityGb(h.ramBytes)) });
  } else {
    chips.push(
      h.graphicsBytes === null
        ? { icon: Monitor, text: GET_MODELS.processorOnly }
        : { icon: Gpu, text: GET_MODELS.gpu(h.device, capacityGb(h.graphicsBytes)) },
    );
    if (h.ramBytes !== null) chips.push({ icon: MemoryStick, text: GET_MODELS.ram(capacityGb(h.ramBytes)) });
  }
  if (h.freeDiskBytes !== null) chips.push({ icon: HardDrive, text: GET_MODELS.freeDisk(formatBytes(h.freeDiskBytes)) });
  return chips;
}

/** One call per mount to `this_computer` when `enabled`; `null` until it answers or if it fails. */
export function useThisComputer(enabled = true): HardwareLine | null {
  const [hardware, setHardware] = useState<HardwareLine | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    let call: (() => Promise<HardwareLine>) | undefined;
    try {
      call = ipc.thisComputer;
    } catch {
      return;
    }
    if (typeof call !== "function") return;
    Promise.resolve(call())
      .then((h) => {
        if (alive && h) setHardware(h);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [enabled]);
  return enabled ? hardware : null;
}

/** Plain-English recommendation for what model sizes run smoothly on this computer. */
export function hardwareFitHint(h: HardwareLine): string | null {
  const usableBytes = h.sharedMemory
    ? h.ramBytes ?? h.graphicsBytes
    : h.graphicsBytes ?? h.ramBytes;
  if (usableBytes === null || usableBytes <= 0) return null;
  // Rounded as its chip shows it: a "24 GB" card reports a little less than 24 GiB.
  const gb = Math.round(usableBytes / 1024 ** 3);
  if (gb >= 24) return "Great for large 14B–32B models (or split bigger ones across 2 computers).";
  if (gb >= 12) return "Great for 7B–14B everyday & coding models.";
  if (gb >= 6) return "Best with fast 3B–8B models.";
  return "Best with compact 1B–4B models.";
}

/**
 * Shared "This computer" strip: a card with its facts side by side. When `hardware` is passed (as in Studio's Get
 * models, which already has `local.hardware`), draws it directly without an extra IPC call;
 * otherwise queries `this_computer` once on mount and stays hidden until it answers.
 */
export function HardwareStrip(props: { hardware?: HardwareLine | null; showGuidance?: boolean }) {
  const loaded = useThisComputer(props.hardware === undefined);
  const hardware = props.hardware !== undefined ? props.hardware : loaded;
  if (!hardware) return null;
  const hint = props.showGuidance ? hardwareFitHint(hardware) : null;
  return (
    <div className="slab enter-fade space-y-1 rounded-xl px-4 py-3">
      <ul aria-label={HARDWARE_STRIP_WORDS.label} className="flex flex-wrap gap-x-5 gap-y-1.5">
        {hardwareChips(hardware).map(({ icon: Icon, text }) => (
          <li
            key={text}
            className="inline-flex items-center gap-2 text-sm font-medium"
          >
            <Icon size={16} aria-hidden className="icon-glass shrink-0 text-accent" />
            {text}
          </li>
        ))}
      </ul>
      {hint && (
        <p data-hardware-guidance className="text-xs text-fg-muted">
          {hint}
        </p>
      )}
    </div>
  );
}
