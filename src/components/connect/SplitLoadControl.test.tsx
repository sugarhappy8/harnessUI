import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useConnect } from "../../store/connect";
import { SplitLoadPickerBar, setActiveSplitPeer } from "./SplitLoadControl";

describe("SplitLoadControl (FE-H15)", () => {
  beforeEach(() => {
    useConnect.setState({
      status: {
        localFreeMemoryBytes: 8_000_000_000,
        devices: [
          {
            id: "peer-1",
            name: "Desktop PC",
            borrowMemory: false,
            link: { state: "ready", freeMemoryBytes: 16_000_000_000 },
          },
          {
            id: "peer-2",
            name: "Mac Mini",
            borrowMemory: true,
            link: { state: "ready", freeMemoryBytes: 16_000_000_000 },
          },
        ],
      } as never,
    });
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders inline alert when toggling split-load rejects", async () => {
    vi.spyOn(useConnect.getState(), "setDeviceAllowed").mockRejectedValue(new Error("Peer unreachable"));
    render(<SplitLoadPickerBar filterQuery="" />);
    fireEvent.click(screen.getByRole("button", { name: "On" }));
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByRole("alert").textContent).toContain("Peer unreachable");
  });

  it("attempts rollback of previously enabled peer if enabling new peer fails", async () => {
    const spy = vi
      .spyOn(useConnect.getState(), "setDeviceAllowed")
      .mockResolvedValueOnce(undefined as never)
      .mockRejectedValueOnce(new Error("Enable failed"))
      .mockResolvedValueOnce(undefined as never);

    const devices = useConnect.getState().status!.devices;
    await expect(setActiveSplitPeer(devices, "peer-1", true)).rejects.toThrow("Enable failed");
    expect(spy).toHaveBeenNthCalledWith(1, { id: "peer-2", borrowMemory: false });
    expect(spy).toHaveBeenNthCalledWith(2, { id: "peer-1", borrowMemory: true });
    expect(spy).toHaveBeenNthCalledWith(3, { id: "peer-2", borrowMemory: true });
  });
});
