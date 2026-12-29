import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import * as ipc from "../../lib/ipc";
import type { ConnectStatus, PairResultDto, PairWindowDto } from "../../lib/types";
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

/** Reads a code as soon as it is drawn, as a camera still pointed at the other screen does. */
const camera = vi.hoisted(() => ({ mounts: 0, text: null as string | null }));
vi.mock("./ScanCamera", async () => {
  const { useEffect } = await import("react");
  return {
    ScanCamera: ({ onDecoded }: { onDecoded: (text: string) => void }) => {
      useEffect(() => {
        camera.mounts += 1;
        if (camera.text !== null) onDecoded(camera.text);
        // eslint-disable-next-line react-hooks/exhaustive-deps
      }, []);
      return <div data-testid="camera" />;
    },
  };
});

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
    camera.mounts = 0;
    camera.text = null;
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

  function shownWindow(): PairWindowDto {
    return {
      qr: { size: 21, cells: "0".repeat(441) },
      text: WINDOW_TEXT,
      code: "123 456",
      expiresAt: Math.floor(Date.now() / 1000) + 300,
    };
  }

  function deferred<T>() {
    let resolve!: (value: T) => void;
    const promise = new Promise<T>((r) => (resolve = r));
    return { promise, resolve };
  }

  const push = (res: PairResultDto) => act(() => useConnect.setState({ pairResult: res }));
  const join = () =>
    fireEvent.click(screen.getByRole("button", { name: new RegExp(CONNECT.chooseJoin) }));
  const show = () =>
    fireEvent.click(screen.getByRole("button", { name: new RegExp(CONNECT.chooseShow) }));
  const cancel = () =>
    fireEvent.click(screen.getAllByRole("button", { name: CONNECT.cancel }).at(-1)!);

  it("a refused scan keeps its answer on screen until the user scans again", async () => {
    camera.text = WINDOW_TEXT;
    vi.mocked(ipc.connectPairWithQr).mockResolvedValue({
      ok: false,
      reason: "relay_needed",
      relay: "https://relay.example.com",
    });
    render(<PairDialog />);
    join();
    expect(await screen.findByRole("button", { name: CONNECT.useSameRelay })).toBeTruthy();
    await act(async () => {
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(camera.mounts).toBe(1);
    expect(ipc.connectPairWithQr).toHaveBeenCalledTimes(1);

    vi.mocked(ipc.connectPairWithQr).mockResolvedValue({ ok: false, reason: "declined" });
    fireEvent.click(screen.getByRole("button", { name: CONNECT.scanAgain }));
    expect((await screen.findByRole("alert")).textContent).toBe(CONNECT.refusalDeclined);
    expect(camera.mounts).toBe(2);
    expect(screen.queryByTestId("camera")).toBeNull();
  });

  it("a code whose window closed is taken off the host's screen", async () => {
    vi.mocked(ipc.connectPairOpen).mockResolvedValue(shownWindow());
    const { container } = render(<PairDialog />);
    show();
    await screen.findByText("123 456");

    // A wrong try, or a computer that dropped off before the question, leaves the code working.
    push({ ok: false, reason: "wrong" });
    push({ ok: false, reason: "timedOut" });
    expect(container.ownerDocument.querySelector("[data-pair-code]")).not.toBeNull();

    act(() => useConnect.setState({ pairRequest: { name: "MacBook", check: "1234" } }));
    act(() => useConnect.setState({ pairRequest: null }));
    push({ ok: false, reason: "declined" });
    expect(screen.queryByText("123 456")).toBeNull();
    expect(screen.getByRole("alert").textContent).toBe(CONNECT.hostDeclined);

    fireEvent.click(screen.getByRole("button", { name: CONNECT.showNewCode }));
    expect(await screen.findByText("123 456")).toBeTruthy();
    expect(ipc.connectPairOpen).toHaveBeenCalledTimes(2);

    // Yet another computer that drops off while this one is asked leaves the code and the question.
    act(() => useConnect.setState({ pairRequest: { name: "MacBook", check: "1234" } }));
    for (const reason of ["unreachable", "timedOut"] as const) {
      push({ ok: false, reason, requestEnded: false });
      expect(screen.getByText("123 456")).toBeTruthy();
    }
    push({ ok: false, reason: "timedOut", requestEnded: true });
    expect(screen.queryByText("123 456")).toBeNull();
    expect(screen.getByRole("alert").textContent).toBe(CONNECT.hostTimedOut);
  });

  it("cancel while the other computer decides cancels, and the late answer is dropped", async () => {
    const answer = deferred<PairResultDto>();
    camera.text = WINDOW_TEXT;
    vi.mocked(ipc.connectPairWithQr).mockReturnValue(answer.promise);
    render(<PairDialog />);
    join();
    await waitFor(() => expect(ipc.connectPairWithQr).toHaveBeenCalled());
    cancel();
    expect(ipc.connectPairCancel).toHaveBeenCalledTimes(1);

    await act(async () => answer.resolve({ ok: true, name: "Desk" }));
    act(() => useConnect.setState({ pairDialogOpen: true }));
    expect(screen.queryByRole("button", { name: CONNECT.done })).toBeNull();
    expect(screen.getByRole("button", { name: new RegExp(CONNECT.chooseJoin) })).toBeTruthy();
  });

  it("cancel while the other relay is being set never starts the pairing", async () => {
    const set = deferred<ConnectStatus>();
    useConnect.setState({ setRelay: () => set.promise });
    camera.text = WINDOW_TEXT;
    vi.mocked(ipc.connectPairWithQr).mockResolvedValue({
      ok: false,
      reason: "relay_needed",
      relay: "https://relay.example.com",
    });
    render(<PairDialog />);
    join();
    fireEvent.click(await screen.findByRole("button", { name: CONNECT.useSameRelay }));
    cancel();
    await act(async () => set.resolve(baseStatus()));
    expect(ipc.connectPairWithQr).toHaveBeenCalledTimes(1);
  });

  it("a code that arrives after the dialog closed is cancelled and never shown", async () => {
    const opened = deferred<PairWindowDto>();
    vi.mocked(ipc.connectPairOpen).mockReturnValue(opened.promise);
    render(<PairDialog />);
    show();
    cancel();
    expect(ipc.connectPairCancel).toHaveBeenCalledTimes(1);
    expect(ipc.connectPairCancel).toHaveBeenLastCalledWith();

    // Opened again and joining: only the code nobody sees is closed, not this pairing.
    camera.text = WINDOW_TEXT;
    vi.mocked(ipc.connectPairWithQr).mockReturnValue(new Promise(() => undefined));
    act(() => useConnect.setState({ pairDialogOpen: true }));
    join();
    await waitFor(() => expect(ipc.connectPairWithQr).toHaveBeenCalled());
    await act(async () => opened.resolve(shownWindow()));
    expect(ipc.connectPairCancel).toHaveBeenCalledTimes(2);
    expect(ipc.connectPairCancel).toHaveBeenLastCalledWith(true);
    cancel();
    expect(ipc.connectPairCancel).toHaveBeenLastCalledWith();

    vi.mocked(ipc.connectPairOpen).mockReturnValue(new Promise(() => undefined));
    act(() => useConnect.setState({ pairDialogOpen: true }));
    show();
    expect(screen.queryByText("123 456")).toBeNull();
  });

  it("a new attempt or tab starts without the previous attempt's pushed result", async () => {
    vi.mocked(ipc.connectPairWithQr).mockReturnValue(new Promise(() => undefined));
    render(<PairDialog />);
    join();
    push({ ok: false, reason: "declined", check: "1234" });
    fireEvent.click(screen.getByRole("tab", { name: CONNECT.pasteTab }));
    expect(screen.queryByRole("alert")).toBeNull();

    push({ ok: false, reason: "declined", check: "1234" });
    fireEvent.change(screen.getByLabelText(CONNECT.pasteInputLabel), { target: { value: WINDOW_TEXT } });
    fireEvent.click(screen.getByRole("button", { name: CONNECT.pairAction }));
    expect(screen.queryByText("1234")).toBeNull();
    push({ ok: false, check: "5678" });
    expect(screen.getByText("5678")).toBeTruthy();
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
