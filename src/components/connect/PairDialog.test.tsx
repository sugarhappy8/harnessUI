import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import * as ipc from "../../lib/ipc";
import type { ConnectStatus } from "../../lib/types";
import { CONNECT } from "../../lib/words";
import { useConnect } from "../../store/connect";
import { PairDialog } from "./PairDialog";

vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../../lib/ipc", () => ({
  isTauri: () => true,
  connectPairOpen: vi.fn(),
  connectPairCancel: vi.fn().mockResolvedValue(undefined),
  connectPairListNearby: vi.fn().mockResolvedValue([]),
  connectPairWithQr: vi.fn(),
  connectPairWithCode: vi.fn(),
  connectScanBegin: vi.fn().mockResolvedValue(undefined),
  connectScanFrame: vi.fn().mockResolvedValue({ text: null }),
  connectScanEnd: vi.fn().mockResolvedValue(undefined),
  setConnectRelay: vi.fn(),
}));

const THIS_ID = "f0e1d2c3b4a5968778695a4b3c2d1e0ff0e1d2c3b4a5968778695a4b3c2d1e0f";
const WINDOW_TEXT = "HUI1-AEBAGBAFAYDQQCIKBMGA2DQPCAIREEYUCULBOGAZDINRYHI6D2";

function baseStatus(overrides: Partial<ConnectStatus> = {}): ConnectStatus {
  return {
    sharing: true,
    name: "Workstation",
    allowRemoteLoad: false,
    autoStopMinutes: 1440,
    keepAwake: false,
    state: "ready",
    relay: { kind: "off", region: null, url: null, state: "off", failure: null },
    thisId: THIS_ID,
    devices: [],
    usingNow: [],
    firstNoticeSeen: true,
    relayNoticeSeen: false,
    ...overrides,
  };
}

describe("PairDialog (0.6.5 CN2.11)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useConnect.setState({
      status: baseStatus(),
      pairDialogOpen: true,
      pairRequest: null,
      pairResult: null,
      setRelay: vi.fn().mockResolvedValue(baseStatus()),
      closePairDialog: () => useConnect.setState({ pairDialogOpen: false }),
      clearPairResult: () => useConnect.setState({ pairResult: null }),
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("copy_code_copies_the_window_text", async () => {
    vi.mocked(ipc.connectPairOpen).mockResolvedValue({
      qr: { size: 21, cells: "0".repeat(441) },
      text: WINDOW_TEXT,
      code: "123 456",
      expiresAt: Math.floor(Date.now() / 1000) + 300,
    });

    render(<PairDialog />);
    fireEvent.click(screen.getByRole("button", { name: new RegExp(CONNECT.chooseShow) }));

    const copyBtn = await screen.findByRole("button", { name: CONNECT.copyCode });
    fireEvent.click(copyBtn);

    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(WINDOW_TEXT);
    });
    expect(screen.getByRole("button", { name: CONNECT.copied })).toBeTruthy();
  });

  it("paste_tab_refuses_text_that_is_not_ours", () => {
    render(<PairDialog />);
    fireEvent.click(screen.getByRole("button", { name: new RegExp(CONNECT.chooseJoin) }));
    fireEvent.click(screen.getByRole("tab", { name: CONNECT.pasteTab }));

    const box = screen.getByLabelText(CONNECT.pasteInputLabel);
    fireEvent.change(box, { target: { value: "not a harnessUI code" } });
    fireEvent.click(screen.getByRole("button", { name: CONNECT.pairAction }));

    expect(screen.getByRole("alert").textContent).toBe(CONNECT.pasteNotOurs);
    expect(ipc.connectPairWithQr).not.toHaveBeenCalled();
  });

  it("paste_field_is_emptied_on_close", () => {
    const { rerender } = render(<PairDialog />);
    fireEvent.click(screen.getByRole("button", { name: new RegExp(CONNECT.chooseJoin) }));
    fireEvent.click(screen.getByRole("tab", { name: CONNECT.pasteTab }));

    const box = screen.getByLabelText(CONNECT.pasteInputLabel) as HTMLTextAreaElement;
    fireEvent.change(box, { target: { value: WINDOW_TEXT } });
    expect(box.value).toBe(WINDOW_TEXT);

    // Close dialog via Cancel button
    fireEvent.click(screen.getAllByRole("button", { name: CONNECT.cancel })[0]!);
    useConnect.setState({ pairDialogOpen: true });
    rerender(<PairDialog />);

    fireEvent.click(screen.getByRole("button", { name: new RegExp(CONNECT.chooseJoin) }));
    fireEvent.click(screen.getByRole("tab", { name: CONNECT.pasteTab }));
    const boxAgain = screen.getByLabelText(CONNECT.pasteInputLabel) as HTMLTextAreaElement;
    expect(boxAgain.value).toBe("");
  });

  it("typed_tab_says_same_network_when_none_found", async () => {
    vi.mocked(ipc.connectPairListNearby).mockResolvedValue([]);
    render(<PairDialog />);
    fireEvent.click(screen.getByRole("button", { name: new RegExp(CONNECT.chooseJoin) }));
    fireEvent.click(screen.getByRole("tab", { name: CONNECT.typeTab }));

    expect(await screen.findByText(CONNECT.typedSameNetworkLine)).toBeTruthy();
  });

  it("own_relay_reminder_shows_this_id", () => {
    useConnect.setState({
      status: baseStatus({
        relay: {
          kind: "own",
          region: null,
          url: "https://relay.example.com",
          state: "ready",
          failure: null,
        },
      }),
    });
    render(<PairDialog />);
    expect(screen.getByText(CONNECT.ownRelayReminder)).toBeTruthy();
    expect(screen.getByText(THIS_ID)).toBeTruthy();
  });
});
