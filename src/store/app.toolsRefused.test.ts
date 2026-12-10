// [0.5.0 A7] The models whose server turned the tools of connected servers down, as the app says
// them. The window reads the list once it listens (it may have been reloaded after a reply found a
// server turning the tools down), and takes the list the app sends each time it changes (a reply
// found one, *Try tools again*, an endpoint saved or deleted). The app keeps the list in memory
// only, so nothing here is saved.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ErrorInfo } from "../lib/types";

type Listener = { handler: (models: string[]) => void; ready: () => void; unlisten: () => void };
type Answer = { resolve: (models: string[]) => void; reject: (error: unknown) => void };

const listeners = vi.hoisted(() => [] as Listener[]);
const answers = vi.hoisted(() => [] as Answer[]);

const ipcMock = vi.hoisted(() => ({
  isTauri: () => true,
  /** Starts listening when the test says so, as Tauri's `listen` does (asynchronously). Tauri calls
   *  the handler from before `listen` resolves until the listener is removed. */
  onToolsRefusalChanged: vi.fn(
    (handler: (models: string[]) => void) =>
      new Promise<() => void>((resolve) => {
        const unlisten = vi.fn();
        listeners.push({ handler, unlisten, ready: () => resolve(unlisten) });
      }),
  ),
  toolsRefusedModels: vi.fn(() => new Promise<string[]>((resolve, reject) => answers.push({ resolve, reject }))),
  toolsRefusalForget: vi.fn<(modelRef: string) => Promise<void>>(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { followToolsRefused, useApp } = await import("./app");

const A = "remote:3:llama3.2";
const B = "remote:4:qwen3";

async function flush() {
  for (let i = 0; i < 5; i++) await Promise.resolve();
}

beforeEach(() => {
  listeners.length = 0;
  answers.length = 0;
  ipcMock.onToolsRefusalChanged.mockClear();
  ipcMock.toolsRefusedModels.mockClear();
  ipcMock.toolsRefusalForget.mockClear();
  useApp.setState({ toolsRefused: [], error: null });
});

describe("following the models whose server turned the tools down", () => {
  it("starts with none, so no line shows before the app has said", () => {
    // The store as it is made (beforeEach sets its own empty list, which says nothing about this).
    expect(useApp.getInitialState().toolsRefused).toEqual([]);
  });

  it("reads the list once it listens, and takes each list the app sends after it", async () => {
    const stop = followToolsRefused();
    // The list is asked for only once listening has started, so a change in between is not missed.
    expect(ipcMock.toolsRefusedModels).not.toHaveBeenCalled();
    listeners[0]!.ready();
    await flush();
    expect(ipcMock.toolsRefusedModels).toHaveBeenCalledTimes(1);
    answers[0]!.resolve([A]);
    await flush();
    expect(useApp.getState().toolsRefused).toEqual([A]);
    // The app sends the list as it is now: a model added, then Try tools again for one of them.
    listeners[0]!.handler([A, B]);
    expect(useApp.getState().toolsRefused).toEqual([A, B]);
    listeners[0]!.handler([B]);
    expect(useApp.getState().toolsRefused).toEqual([B]);
    listeners[0]!.handler([]);
    expect(useApp.getState().toolsRefused).toEqual([]);
    stop();
    expect(listeners[0]!.unlisten).toHaveBeenCalledTimes(1);
  });

  it("keeps what the app said while its answer was on the way, which is newer than the answer", async () => {
    followToolsRefused();
    listeners[0]!.ready();
    await flush();
    // Forgotten while the read was out: the read, made before it, still says the old list.
    listeners[0]!.handler([]);
    answers[0]!.resolve([A]);
    await flush();
    expect(useApp.getState().toolsRefused).toEqual([]);
  });

  it("ignores what a follower hears or is answered after it was stopped", async () => {
    // React's development mode starts every effect, stops it and starts it again, before any
    // listener has started.
    const stopFirst = followToolsRefused();
    stopFirst();
    const stopSecond = followToolsRefused();
    expect(listeners).toHaveLength(2);
    listeners[0]!.ready();
    listeners[1]!.ready();
    await flush();
    expect(listeners[0]!.unlisten).toHaveBeenCalledTimes(1);
    expect(listeners[1]!.unlisten).not.toHaveBeenCalled();
    // The one that runs is answered; the stopped one never asked.
    expect(ipcMock.toolsRefusedModels).toHaveBeenCalledTimes(1);
    answers[0]!.resolve([A]);
    await flush();
    expect(useApp.getState().toolsRefused).toEqual([A]);
    // Tauri calls a handler until its listener is removed: the stopped one hears an old event.
    listeners[0]!.handler([B]);
    expect(useApp.getState().toolsRefused).toEqual([A]);
    stopSecond();
    expect(listeners[1]!.unlisten).toHaveBeenCalledTimes(1);
    listeners[1]!.handler([]);
    expect(useApp.getState().toolsRefused).toEqual([A]);
  });

  it("says nothing and shows no line when the list cannot be read", async () => {
    followToolsRefused();
    listeners[0]!.ready();
    await flush();
    answers[0]!.reject(new Error("no answer"));
    await flush();
    expect(useApp.getState().toolsRefused).toEqual([]);
    expect(useApp.getState().error).toBeNull();
    // It still follows what the app says afterwards.
    listeners[0]!.handler([A]);
    expect(useApp.getState().toolsRefused).toEqual([A]);
  });
});

describe("Try tools again", () => {
  const failed: ErrorInfo = { code: "unexpected", message: "Could not do that.", nextStep: "Try again.", details: "" };

  it("asks the app to forget the model, and takes out that model alone once it has", async () => {
    useApp.setState({ toolsRefused: [A, B] });
    const done = useApp.getState().forgetToolsRefusal(A);
    expect(ipcMock.toolsRefusalForget).toHaveBeenCalledWith(A);
    // Not before the app has answered: the line stays until the refusal is forgotten.
    expect(useApp.getState().toolsRefused).toEqual([A, B]);
    await expect(done).resolves.toBe(true);
    expect(useApp.getState().toolsRefused).toEqual([B]);
  });

  it("keeps the line and shows the error when the app could not forget it, and never rejects", async () => {
    useApp.setState({ toolsRefused: [A] });
    ipcMock.toolsRefusalForget.mockRejectedValueOnce(failed);
    await expect(useApp.getState().forgetToolsRefusal(A)).resolves.toBe(false);
    expect(useApp.getState().toolsRefused).toEqual([A]);
    expect(useApp.getState().error).toEqual(failed);
  });
});
