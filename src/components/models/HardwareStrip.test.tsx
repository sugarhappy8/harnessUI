import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import type { HardwareLine } from "../../lib/types";

const ipcMock = vi.hoisted(() => ({
  thisComputer: vi.fn<() => Promise<HardwareLine>>(),
}));
vi.mock("../../lib/ipc", () => ipcMock);

const { HardwareStrip, hardwareChips } = await import("./HardwareStrip");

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
});
