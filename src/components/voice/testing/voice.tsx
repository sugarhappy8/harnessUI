// What the tests of Voice's view and its parts share (0.3.0 Task W1): the answers to the reads
// Voice makes when it is first shown, the handlers its events are given, a few steps to let
// promises settle, and Voice shown. vi.mock works per test file, so each file mocks
// "../../lib/ipc", "./api" and "../studio/api" itself before it imports this module.
import { act, fireEvent, render } from "@testing-library/react";
import { vi } from "vitest";
import type { DownloadGroup } from "../../../lib/types";
import { useStudio } from "../../../store/studio";
import { UiProviders } from "../../ui/UiProviders";
import * as api from "../api";
import type { VoiceClip, VoiceEngineStatus, VoiceModels, VoicePrefs } from "../types";
import { VoiceView } from "../VoiceView";
import { ENGINE, models, PREFS, VOICES } from "./fixtures";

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
  prefs: VoicePrefs;
  engine: VoiceEngineStatus;
  clips: VoiceClip[];
  next: string | null;
}

/** Sets what the reads answer and what the events are given. */
export function answers(saved: Partial<Saved> = {}) {
  vi.mocked(api.voiceModels).mockResolvedValue(saved.models ?? models());
  vi.mocked(api.voiceVoices).mockResolvedValue(VOICES);
  vi.mocked(api.voicePrefs).mockResolvedValue(saved.prefs ?? PREFS);
  vi.mocked(api.voiceEngineStatus).mockResolvedValue(saved.engine ?? ENGINE);
  vi.mocked(api.voiceClips).mockResolvedValue({ clips: saved.clips ?? [], next: saved.next ?? null });
  vi.mocked(api.voiceSetPrefs).mockImplementation(async (patch) => ({ ...(saved.prefs ?? PREFS), ...patch }));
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

/** Voice shown, as App draws it once its button is pressed, with `saved` as the backend reads
 *  it; `adjust` changes an answer after they are set (a read that fails once). */
export async function showVoice(saved: Partial<Saved> = {}, adjust?: () => void) {
  answers(saved);
  adjust?.();
  useStudio.getState().showVoice();
  await act(async () => {
    render(
      <UiProviders>
        <VoiceView />
      </UiProviders>,
    );
  });
  await flush();
}

/** What `ipc.onDownloadProgress` is mocked with: keeps the handler in `to.download`. */
export function downloadListener(to: { download?: (g: DownloadGroup) => void }) {
  return async (handler: (g: DownloadGroup) => void) => {
    to.download = handler;
    return () => undefined;
  };
}
