import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { ConnectStatus } from "../../lib/types";
import { CONNECT } from "../../lib/words";
import { useConnect } from "../../store/connect";
import { MyComputers } from "./MyComputers";

vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

const FULL_ID = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

function makeStatus(overrides: Partial<ConnectStatus> = {}): ConnectStatus {
  return {
    sharing: false,
    name: "MacBook Air",
    allowRemoteLoad: false,
    autoStopMinutes: 1440,
    keepAwake: false,
    state: "off",
    relay: { kind: "off", region: null, url: null, state: "off", failure: null },
    thisId: FULL_ID,
    devices: [],
    usingNow: [],
    firstNoticeSeen: true,
    relayNoticeSeen: false,
    ...overrides,
  };
}

describe("MyComputers (0.6.5 CN2.3)", () => {
  const setRelayMock = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    setRelayMock.mockImplementation(async (args) => {
      const cur = useConnect.getState().status ?? makeStatus();
      const next: ConnectStatus = {
        ...cur,
        relayNoticeSeen: true,
        relay: {
          kind: args.kind,
          region: args.region ?? null,
          url: args.url ?? null,
          state: args.kind === "off" ? "off" : "ready",
          failure: null,
        },
      };
      useConnect.setState({ status: next });
      return next;
    });
    useConnect.setState({
      status: makeStatus(),
      loading: false,
      pairDialogOpen: false,
      pairRequest: null,
      pairResult: null,
      stoppedBanner: false,
      notice: null,
      refresh: vi.fn().mockResolvedValue(null),
      setRelay: setRelayMock,
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("switching_on_anywhere_shows_what_the_relay_sees_once", async () => {
    render(<MyComputers />);
    const toggle = screen.getByRole("switch", { name: new RegExp(CONNECT.relaySwitch) });
    fireEvent.click(toggle);

    expect(screen.getByText(CONNECT.relayNoticeTitle)).toBeTruthy();
    expect(screen.getByText(CONNECT.relayNoticeBody)).toBeTruthy();
    expect(setRelayMock).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: CONNECT.noticeContinue }));
    expect(screen.queryByText(CONNECT.relayNoticeTitle)).toBeNull();

    // Switching off and back on does not show the notice a second time.
    fireEvent.click(screen.getByRole("switch", { name: new RegExp(CONNECT.relaySwitch) }));
    fireEvent.click(screen.getByRole("switch", { name: new RegExp(CONNECT.relaySwitch) }));
    expect(screen.queryByText(CONNECT.relayNoticeTitle)).toBeNull();
  });

  it("own_relay_field_refuses_http", () => {
    useConnect.setState({ status: makeStatus({ relayNoticeSeen: true }) });
    render(<MyComputers />);
    fireEvent.click(screen.getByRole("switch", { name: new RegExp(CONNECT.relaySwitch) }));
    fireEvent.click(screen.getByRole("radio", { name: CONNECT.relayKindOwn }));

    const input = screen.getByLabelText(CONNECT.relayUrlLabel);
    fireEvent.change(input, { target: { value: "http://relay.example.com" } });
    expect(screen.getByRole("alert").textContent).toBe(CONNECT.relayBadAddress);

    fireEvent.click(screen.getByRole("button", { name: CONNECT.relaySave }));
    expect(setRelayMock).not.toHaveBeenCalled();
  });

  it("a_region_must_be_chosen_before_n0_switches_on", () => {
    useConnect.setState({ status: makeStatus({ relayNoticeSeen: true }) });
    render(<MyComputers />);
    fireEvent.click(screen.getByRole("switch", { name: new RegExp(CONNECT.relaySwitch) }));

    // Region starts empty (nothing pre-chosen); saving refuses with plain message.
    const select = screen.getByRole("combobox", { name: CONNECT.relayRegionLabel });
    expect(select.textContent).toContain(CONNECT.relayRegionPlaceholder);

    fireEvent.click(screen.getByRole("button", { name: CONNECT.relaySave }));
    expect(screen.getByRole("alert").textContent).toBe(CONNECT.relayChooseRegionFirst);
    expect(setRelayMock).not.toHaveBeenCalled();

    // Picking Europe then saving calls setRelay with euc1.
    fireEvent.pointerDown(select, { button: 0, ctrlKey: false, pointerType: "mouse" });
    fireEvent.click(document.querySelector('[role="option"][data-value="euc1"]')!);
    fireEvent.click(screen.getByRole("button", { name: CONNECT.relaySave }));
    expect(setRelayMock).toHaveBeenCalledWith({ kind: "n0", region: "euc1" });
  });

  it("shows_the_saved_relay_when_the_page_opens", () => {
    useConnect.setState({
      status: makeStatus({
        relayNoticeSeen: true,
        relay: { kind: "own", region: null, url: "https://relay.example.com", state: "ready", failure: null },
      }),
    });
    const { unmount } = render(<MyComputers />);
    expect((screen.getByRole("radio", { name: CONNECT.relayKindOwn }) as HTMLInputElement).getAttribute("aria-checked")).toBe("true");
    expect((screen.getByLabelText(CONNECT.relayUrlLabel) as HTMLInputElement).value).toBe("https://relay.example.com");
    unmount();

    useConnect.setState({
      status: makeStatus({
        relayNoticeSeen: true,
        relay: { kind: "n0", region: "euc1", url: null, state: "ready", failure: null },
      }),
    });
    render(<MyComputers />);
    expect(screen.getByRole("combobox", { name: CONNECT.relayRegionLabel }).textContent).toContain(CONNECT.relayRegionEuc1);
  });

  it("names_only_controls_that_are_on_the_page", () => {
    expect(CONNECT.pairGuideStep2).toContain(CONNECT.pairButton);
    expect(CONNECT.splitFallback("Desk", "notAllowed")).toContain(CONNECT.canUseMine);
  });

  it("this_computers_id_copies_in_full", async () => {
    render(<MyComputers />);
    const copyBtn = screen.getByRole("button", { name: CONNECT.copy });
    fireEvent.click(copyBtn);

    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(FULL_ID);
    });
    expect(FULL_ID).toHaveLength(64);
    expect(screen.getByRole("button", { name: CONNECT.copied })).toBeTruthy();
  });

  it("the_same_relay_offer_needs_a_yes", async () => {
    useConnect.setState({
      status: makeStatus({
        relayNoticeSeen: true,
        devices: [
          {
            id: "11".repeat(32),
            name: "Gaming PC",
            pairedAt: "2026-12-16T00:00:00Z",
            canUseMine: false,
            iUseTheirs: true,
            relay: "https://euc1-1.relay.n0.iroh.link",
            link: { state: "connected", route: "lan", loading: false, busyHere: false, queue: 0 },
          },
        ],
      }),
    });
    render(<MyComputers />);
    expect(screen.getByText(CONNECT.sameRelayOffer("Gaming PC"))).toBeTruthy();
    expect(setRelayMock).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: CONNECT.useSameRelay }));
    await waitFor(() => {
      expect(setRelayMock).toHaveBeenCalledWith({ kind: "n0", region: "euc1" });
    });
  });

  it("windows_public_profile_shows_steps_and_check_again_refreshes", async () => {
    const refreshMock = vi.fn().mockResolvedValue(null);
    useConnect.setState({
      status: makeStatus({
        sharing: true,
        state: "blocked",
        blockedReason: "publicProfile",
      }),
      refresh: refreshMock,
    });
    render(<MyComputers />);
    expect(screen.getByText(CONNECT.blockedPublicProfile)).toBeTruthy();
    for (const step of CONNECT.blockedPublicSteps) {
      expect(screen.getByText(step)).toBeTruthy();
    }
    expect(screen.getByText(CONNECT.stateNeedsNetworkFix)).toBeTruthy();
    const checkBtn = screen.getByRole("button", { name: CONNECT.blockedCheckAgain });
    refreshMock.mockClear();
    fireEvent.click(checkBtn);
    await waitFor(() => expect(refreshMock).toHaveBeenCalledTimes(1));
  });

  it("says ready only while something listens", () => {
    useConnect.setState({ status: makeStatus({ sharing: true, state: "off" }), refresh: vi.fn().mockResolvedValue(null) });
    const { container } = render(<MyComputers />);
    const pill = () => container.querySelector("[data-connect-status-pill]")?.textContent;
    expect(pill()).toBe(CONNECT.stateNotRunning);
    act(() => useConnect.setState({ status: makeStatus({ sharing: true, state: "ready" }) }));
    expect(pill()).toBe(CONNECT.stateReady);
    act(() => useConnect.setState({ status: makeStatus({}) }));
    expect(pill()).toBe(CONNECT.stateOff);
  });
});
