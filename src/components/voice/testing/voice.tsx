// What the tests of Voice's view and its parts share (0.3.0 Task W1): the answers to the reads
// Voice makes when it is first shown, the handlers its events are given, a few steps to let
// promises settle, and Voice shown. vi.mock works per test file, so each file mocks
// "../../lib/ipc", "./api" and "../studio/api" itself before it imports this module.
// Task W2 adds a menu opened as a pointer opens it, and the sound jsdom lacks (`fakeSound`).
// Task W3 adds the canvas jsdom lacks (`fakeCanvas`), for the waveforms of *Make a voice*.
import { useEffect, type ReactNode } from "react";
import { act, fireEvent, render } from "@testing-library/react";
import { vi } from "vitest";
import type { DownloadGroup } from "../../../lib/types";
import { useStudio } from "../../../store/studio";
import { followVoice } from "../../../store/voice";
import { UiProviders } from "../../ui/UiProviders";
import * as api from "../api";
import type { Voice, VoiceClip, VoiceEngineStatus, VoiceModels, VoicePrefs } from "../types";
import { VoiceView } from "../VoiceView";
import { CHATTERBOX, ENGINE, KOKORO, models, PREFS, QWEN, SOPRANO, VOICES } from "./fixtures";

// Radix positions tooltips with ResizeObserver, which jsdom does not have.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

/** Lets the promises waiting now settle. */
export async function flush() {
  await act(async () => {
    for (let i = 0; i < 10; i++) await Promise.resolve();
  });
}

/** Clicks `el`, then lets what it started settle. */
export async function click(el: HTMLElement) {
  await act(async () => {
    fireEvent.click(el);
  });
  await flush();
}

/** The handlers Voice gave its three events, once it follows them; `fire` calls one as the
 *  backend's event would. */
export const heard: {
  engine?: (s: VoiceEngineStatus) => void;
  clip?: (c: VoiceClip) => void;
  modelsChanged?: () => void;
} = {};

/** What the backend has saved, as the five reads answer; each key left out is the fixture's. */
export interface Saved {
  models: VoiceModels;
  voices: Voice[];
  prefs: VoicePrefs;
  engine: VoiceEngineStatus;
  clips: VoiceClip[];
  next: string | null;
}

/** Sets what the reads answer and what the events are given. */
export function answers(saved: Partial<Saved> = {}) {
  vi.mocked(api.voiceModels).mockResolvedValue(saved.models ?? models());
  vi.mocked(api.voiceVoices).mockResolvedValue(saved.voices ?? VOICES);
  vi.mocked(api.voicePrefs).mockResolvedValue(saved.prefs ?? PREFS);
  vi.mocked(api.voiceEngineStatus).mockResolvedValue(saved.engine ?? ENGINE);
  vi.mocked(api.voiceClips).mockResolvedValue({ clips: saved.clips ?? [], next: saved.next ?? null });
  vi.mocked(api.voiceSetPrefs).mockImplementation(async (patch) => ({ ...(saved.prefs ?? PREFS), ...patch }));
  // A model loaded once for its voices: one never loaded turns out to have none of its own.
  // (Any of the fixtures' models: a test may install one after Voice is shown.)
  vi.mocked(api.voiceModelPrepare).mockImplementation(async (id) => {
    const model = [...(saved.models ?? models()).installed, KOKORO, CHATTERBOX, QWEN, SOPRANO].find((m) => m.id === id);
    if (!model) throw new Error(`no model ${id}`);
    return { ...model, voices: model.voices ?? [] };
  });
  vi.mocked(api.onVoiceEngine).mockImplementation(async (handler) => {
    heard.engine = handler;
    return () => undefined;
  });
  vi.mocked(api.onVoiceClip).mockImplementation(async (handler) => {
    heard.clip = handler;
    return () => undefined;
  });
  vi.mocked(api.onVoiceModelsChanged).mockImplementation(async (handler) => {
    heard.modelsChanged = handler;
    return () => undefined;
  });
}

/** Follows Voice's events while it is drawn, as App does (Task WW3, R3-26: outside Voice). */
function AsApp(props: { children: ReactNode }) {
  useEffect(() => followVoice(), []);
  return props.children;
}

/** Voice shown, as App draws it once its button is pressed, with `saved` as the backend reads
 *  it; `adjust` changes an answer after they are set (a read that fails once). */
export async function showVoice(saved: Partial<Saved> = {}, adjust?: () => void) {
  answers(saved);
  adjust?.();
  useStudio.getState().showVoice();
  await act(async () => {
    render(
      <UiProviders>
        <AsApp>
          <VoiceView />
        </AsApp>
      </UiProviders>,
    );
  });
  await flush();
}

/** Opens a Radix menu from its button, as a pointer does (jsdom sends no pointer events on a
 *  click). */
export async function openMenu(trigger: HTMLElement) {
  await act(async () => {
    fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false });
  });
  await flush();
}

/** Lets a timer of `ms` run out, with what it starts. */
export async function wait(ms: number) {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, ms));
  });
}

/** The sound jsdom lacks (Task W2): `blob:` URLs, each "blob:clip-n" in the order made, and an
 *  `<audio>` that plays: `play` and `pause` flip the element's `paused` and send its event, as
 *  a browser does. `loaded` gives an element its length, as its metadata would; `at` moves its
 *  time on, as playing does; `end` plays it out. `restore` puts jsdom back. */
export function fakeSound() {
  const sounding = new WeakSet<HTMLMediaElement>();
  const made: string[] = [];
  const revoked: string[] = [];
  const original = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };
  URL.createObjectURL = vi.fn(() => {
    made.push(`blob:clip-${made.length + 1}`);
    return made[made.length - 1]!;
  });
  URL.revokeObjectURL = vi.fn((url: string) => {
    revoked.push(url);
  });
  const paused = vi.spyOn(HTMLMediaElement.prototype, "paused", "get").mockImplementation(function (this: HTMLMediaElement) {
    return !sounding.has(this);
  });
  const play = vi.spyOn(HTMLMediaElement.prototype, "play").mockImplementation(async function (this: HTMLMediaElement) {
    sounding.add(this);
    this.dispatchEvent(new Event("play"));
  });
  const pause = vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(function (this: HTMLMediaElement) {
    if (!sounding.has(this)) return;
    sounding.delete(this);
    this.dispatchEvent(new Event("pause"));
  });
  const load = vi.spyOn(HTMLMediaElement.prototype, "load").mockImplementation(() => undefined);
  return {
    made,
    revoked,
    play,
    pause,
    load,
    /** The element has read its sound: it is `seconds` long. */
    async loaded(audio: HTMLMediaElement, seconds: number) {
      Object.defineProperty(audio, "duration", { value: seconds, configurable: true });
      await act(async () => {
        audio.dispatchEvent(new Event("loadedmetadata"));
      });
    },
    /** Playing has reached `seconds`. */
    async at(audio: HTMLMediaElement, seconds: number) {
      audio.currentTime = seconds;
      await act(async () => {
        audio.dispatchEvent(new Event("timeupdate"));
      });
    },
    /** The sound played to its end. */
    async end(audio: HTMLMediaElement) {
      sounding.delete(audio);
      await act(async () => {
        audio.dispatchEvent(new Event("pause"));
        audio.dispatchEvent(new Event("ended"));
      });
    },
    restore() {
      URL.createObjectURL = original.create;
      URL.revokeObjectURL = original.revoke;
      for (const spy of [paused, play, pause, load]) spy.mockRestore();
    },
  };
}

/** One bar a waveform drew: where (in the canvas's own pixels) and in which colour. */
export interface Drawn {
  x: number;
  width: number;
  colour: string;
}

/** The canvas jsdom lacks (Task W3): a 2D context that keeps each bar drawn (`fillRect`) with
 *  the colour it was drawn in. `drawings` holds one list of bars per time the canvas was
 *  cleared and drawn again, the newest last; `restore` puts jsdom back. */
export function fakeCanvas() {
  const drawings: Drawn[][] = [];
  const original = HTMLCanvasElement.prototype.getContext;
  const context = {
    fillStyle: "" as string,
    setTransform: vi.fn(),
    scale: vi.fn(),
    clearRect: vi.fn(() => {
      drawings.push([]);
    }),
    fillRect: vi.fn((x: number, _y: number, width: number) => {
      if (drawings.length === 0) drawings.push([]);
      drawings[drawings.length - 1]!.push({ x, width, colour: String(context.fillStyle) });
    }),
  };
  HTMLCanvasElement.prototype.getContext = vi.fn(() => context) as unknown as typeof original;
  return {
    drawings,
    /** The bars of the newest drawing. */
    last: (): Drawn[] => drawings[drawings.length - 1] ?? [],
    restore() {
      HTMLCanvasElement.prototype.getContext = original;
    },
  };
}

/** What `ipc.onDownloadProgress` is mocked with: keeps the handler in `to.download`. */
export function downloadListener(to: { download?: (g: DownloadGroup) => void }) {
  return async (handler: (g: DownloadGroup) => void) => {
    to.download = handler;
    return () => undefined;
  };
}
