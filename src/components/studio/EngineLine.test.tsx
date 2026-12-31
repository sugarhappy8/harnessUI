// [1.1.0 V8] The Studio engine's line: Cancel while the Windows pack downloads (not while it
// unpacks), drawn in Settings → Studio and, compact, in Get models' header. A cancelled
// download reads as not downloaded, with its button, and as no error.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { LOCAL } from "./fixtures/models";
import type { EngineProgress, EngineStatus } from "./types";

vi.mock("../../lib/ipc", () => ({ isTauri: () => true }));
vi.mock("./api");

const api = await import("./api");
const { EngineLine } = await import("./EngineLine");
const { useStudio } = await import("../../store/studio");

const INITIAL = useStudio.getState();
/** The Windows engine pack: 30 MB to download, 13 MB of it done. */
const PACK = 30_303_000;
const HERE = 13 * 1024 * 1024;

/** The engine as the backend answers it now. */
let held: EngineStatus;
/** The `studio-engine-progress` handler the line listens with. */
let progress: ((p: EngineProgress) => void) | null = null;

const engine = (patch: Partial<EngineStatus>): EngineStatus => ({ ...LOCAL.engine, downloadBytes: PACK, ...patch });

function Line(props: { compact: boolean }) {
  const local = useStudio((s) => s.local)!;
  return <EngineLine engine={local.engine} hasModel={local.installed.length > 0} removable compact={props.compact} />;
}

async function flush() {
  await act(async () => {
    for (let i = 0; i < 10; i++) await Promise.resolve();
  });
}

async function show(state: Partial<EngineStatus>, compact: boolean, models = true) {
  held = engine(state);
  useStudio.setState({ local: { ...LOCAL, engine: held, ...(models ? {} : { installed: [] }) } });
  await act(async () => {
    render(<Line compact={compact} />);
  });
  await flush();
}

async function says(p: Partial<EngineProgress>) {
  await act(async () => progress?.({ done: HERE, total: PACK, unpacking: false, finished: false, error: null, ...p }));
  await flush();
}

async function press(element: HTMLElement) {
  await act(async () => {
    fireEvent.click(element);
  });
  await flush();
}

const CANCEL = "Cancel downloading the Studio engine";
const DOWNLOAD = "Download the Studio engine (30 MB, MIT)";
const cancel = () => screen.getByRole<HTMLButtonElement>("button", { name: CANCEL });
const hasCancel = () => screen.queryByRole("button", { name: CANCEL }) !== null;

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(INITIAL, true);
  progress = null;
  vi.mocked(api.onEngineProgress).mockImplementation(async (handler) => {
    progress = handler;
    return () => {
      progress = null;
    };
  });
  vi.mocked(api.studioEngineStatus).mockImplementation(async () => held);
  vi.mocked(api.studioEngineCancel).mockResolvedValue(undefined);
  vi.mocked(api.studioEngineDownload).mockResolvedValue(undefined);
});

afterEach(cleanup);

describe.each([
  ["Settings → Studio", false],
  ["Get models' header", true],
])("the engine's line in %s", (_where, compact) => {
  it("offers Cancel while it downloads, and asks once however often it is pressed", async () => {
    await show({ state: "downloading", bytesDone: 0 }, compact);
    const button = cancel();
    expect(button.textContent).toBe("Cancel");
    await press(button);
    await press(button);
    expect(api.studioEngineCancel).toHaveBeenCalledTimes(1);
    expect(button.disabled).toBe(true);
    // Still the same button while the download is ending.
    await says({});
    expect(cancel().disabled).toBe(true);
  });

  it("offers no Cancel while it unpacks", async () => {
    await show({ state: "downloading", bytesDone: 0 }, compact);
    await says({ done: PACK, unpacking: true });
    screen.getByText("Studio engine: unpacking…");
    expect(hasCancel()).toBe(false);
  });

  it.each(["builtIn", "installed", "notInstalled", "partial", "unavailable"] as const)(
    "offers no Cancel when the engine is %s",
    async (state) => {
      await show({ state }, compact);
      expect(hasCancel()).toBe(false);
    },
  );

  it("reads a cancelled download as partly downloaded, with its button, and as no error", async () => {
    await show({ state: "downloading", bytesDone: 0 }, compact);
    await says({});
    await press(cancel());
    held = engine({ state: "partial", bytesDone: HERE });
    await says({ finished: true });
    screen.getByText("Studio engine: partly downloaded");
    screen.getByRole("button", { name: DOWNLOAD });
    expect(hasCancel()).toBe(false);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("offers the download again after a cancel, also with no model installed yet", async () => {
    await show({ state: "downloading", bytesDone: 0 }, compact, false);
    await press(cancel());
    held = engine({ state: "notInstalled", bytesDone: null });
    await says({ done: 0, finished: true });
    screen.getByRole("button", { name: DOWNLOAD });
    expect(screen.queryByText(/comes with your first model/)).toBeNull();
  });

  it("can cancel the download that follows a cancelled one", async () => {
    await show({ state: "downloading", bytesDone: 0 }, compact);
    await press(cancel());
    held = engine({ state: "partial", bytesDone: HERE });
    await says({ finished: true });
    held = engine({ state: "downloading", bytesDone: HERE });
    await press(screen.getByRole("button", { name: DOWNLOAD }));
    expect(cancel().disabled).toBe(false);
    await press(cancel());
    expect(api.studioEngineCancel).toHaveBeenCalledTimes(2);
  });

  it("can cancel the next download when the first had already ended as Cancel was pressed", async () => {
    await show({ state: "downloading", bytesDone: 0 }, compact);
    // It ended meanwhile: the read says so, and no `finished` event follows.
    held = engine({ state: "installed", bytesDone: null });
    await press(cancel());
    await act(async () => {
      useStudio.setState({ local: { ...useStudio.getState().local!, engine: engine({ state: "downloading" }) } });
    });
    expect(cancel().disabled).toBe(false);
  });

  it("says why a Cancel could not be sent, and it can be pressed again", async () => {
    vi.mocked(api.studioEngineCancel).mockRejectedValueOnce({
      code: "unexpected",
      message: "The download could not be stopped.",
      nextStep: "Try again.",
      details: "",
    });
    await show({ state: "downloading", bytesDone: 0 }, compact);
    await press(cancel());
    screen.getByText("The download could not be stopped.");
    expect(cancel().disabled).toBe(false);
  });

  it("offers no Cancel while a removal reads as downloading", async () => {
    vi.mocked(api.studioEngineRemove).mockReturnValue(new Promise(() => {}));
    await show({ state: "installed" }, compact);
    await press(screen.getByRole("button", { name: "Remove" }));
    await press(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remove" }));
    await act(async () => {
      useStudio.setState({ local: { ...useStudio.getState().local!, engine: engine({ state: "downloading" }) } });
    });
    screen.getByText("Studio engine: downloading…");
    expect(hasCancel()).toBe(false);
  });
});
