import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import type { HardwareLine } from "../../lib/types";

const ipcMock = vi.hoisted(() => ({
  thisComputer: vi.fn<() => Promise<HardwareLine>>(),
}));
vi.mock("../../lib/ipc", () => ipcMock);

const { HardwareStrip, hardwareChips, hardwareFitHint } = await import("./HardwareStrip");

describe("HardwareStrip (0.6.5 B17.2)", () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("shows the same chips as Studio", () => {
    const gpu: HardwareLine = {
      device: "AMD Radeon RX 7600",
      graphicsBytes: 8 * 1024 ** 3,
      sharedMemory: false,
      ramBytes: 32 * 1024 ** 3,
      freeDiskBytes: 500e9,
    };
    const { unmount } = render(<HardwareStrip hardware={gpu} />);
    const list = screen.getByRole("list", { name: "This computer" });
    expect(within(list).getAllByRole("listitem").map((li) => li.textContent)).toEqual(
      hardwareChips(gpu).map((c) => c.text),
    );
    expect(list.textContent).toContain("AMD Radeon RX 7600 · 8 GB graphics memory");
    expect(list.textContent).toContain("32 GB memory");
    expect(list.textContent).toContain("500.0 GB free");
    unmount();

    const mac: HardwareLine = {
      device: "Apple M3",
      graphicsBytes: 12 * 1024 ** 3,
      sharedMemory: true,
      ramBytes: 16 * 1024 ** 3,
      freeDiskBytes: 120e9,
    };
    const { unmount: unmountMac } = render(<HardwareStrip hardware={mac} />);
    const macList = screen.getByRole("list", { name: "This computer" });
    expect(macList.textContent).toContain("Apple M3 · 16 GB shared memory");
    expect(macList.textContent).toContain("120.0 GB free");
    unmountMac();

    const cpu: HardwareLine = {
      device: "Processor",
      graphicsBytes: null,
      sharedMemory: false,
      ramBytes: 16 * 1024 ** 3,
      freeDiskBytes: null,
    };
    render(<HardwareStrip hardware={cpu} />);
    const cpuList = screen.getByRole("list", { name: "This computer" });
    expect(cpuList.textContent).toContain("Processor only");
    expect(cpuList.textContent).toContain("16 GB memory");
  });

  it("returns plain-English guidance tiers when showGuidance is enabled", () => {
    const big: HardwareLine = {
      device: "RTX 4090",
      graphicsBytes: 24 * 1024 ** 3,
      sharedMemory: false,
      ramBytes: 64 * 1024 ** 3,
      freeDiskBytes: 500e9,
    };
    expect(hardwareFitHint(big)).toContain("14B–32B");

    // Drivers report a little less than the card's name says; the chip beside it says 24 GB, 12 GB.
    expect(hardwareFitHint({ ...big, graphicsBytes: 24_564 * 1024 ** 2 })).toContain("14B–32B");
    expect(hardwareFitHint({ ...big, graphicsBytes: 12_282 * 1024 ** 2 })).toContain("7B–14B");

    const mid: HardwareLine = { ...big, graphicsBytes: 12 * 1024 ** 3 };
    expect(hardwareFitHint(mid)).toContain("7B–14B");

    const entry: HardwareLine = { ...big, graphicsBytes: 8 * 1024 ** 3 };
    expect(hardwareFitHint(entry)).toContain("3B–8B");

    const compact: HardwareLine = { ...big, graphicsBytes: 4 * 1024 ** 3 };
    expect(hardwareFitHint(compact)).toContain("1B–4B");

    const { container } = render(<HardwareStrip hardware={mid} showGuidance />);
    expect(container.querySelector("[data-hardware-guidance]")?.textContent).toBe(
      "Great for 7B–14B everyday & coding models.",
    );
  });
});
