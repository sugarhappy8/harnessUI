import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CONNECT } from "../../lib/words";
import { useApp } from "../../store/app";
import { useConnect } from "../../store/connect";
import { SplitLoadPickerBar, SplitLoadSettingsCard, setActiveSplitPeer } from "./SplitLoadControl";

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

  it("shows no estimated shares for a split the engine worked out itself", async () => {
    const { container } = render(
      <SplitLoadSettingsCard loaded split={{ state: "active", peerName: "Mac Mini" }} onRestart={() => undefined} />,
    );
    await act(async () => undefined);
    expect(screen.getByText(CONNECT.splitActiveFitted("Mac Mini"))).toBeTruthy();
    expect(container.textContent).not.toMatch(/\d%/);
  });

  it("asks for a restart only while the loaded model was started with another choice", async () => {
    vi.spyOn(useConnect.getState(), "setDeviceAllowed").mockImplementation((args) => {
      useConnect.setState((s) => ({
        status: {
          ...s.status!,
          devices: s.status!.devices.map((d) => (d.id === args.id ? { ...d, ...args } : d)),
        },
      }));
      return Promise.resolve(useConnect.getState().status!);
    });
    const runtime = (state: string) =>
      act(() => useApp.setState({ runtime: { state } as never }));
    const before = useApp.getState().runtime;
    try {
      runtime("ready");
      render(<SplitLoadSettingsCard loaded split={null} onRestart={() => undefined} />);
      const toggle = async () => {
        await act(async () => {
          fireEvent.click(screen.getByLabelText(new RegExp(CONNECT.splitPickerToggle("Mac Mini"))));
        });
      };
      const hint = () => screen.queryByText(CONNECT.splitPickerReloadHint);
      useConnect.setState((s) => ({
        status: { ...s.status!, devices: s.status!.devices.filter((d) => d.id === "peer-2") },
      }));
      await act(async () => undefined);

      await toggle();
      expect(hint()).toBeTruthy();
      await toggle(); // put back
      expect(hint()).toBeNull();

      await toggle();
      expect(hint()).toBeTruthy();
      // Restarted from another control.
      runtime("starting");
      runtime("ready");
      expect(hint()).toBeNull();
    } finally {
      useApp.setState({ runtime: before });
    }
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
