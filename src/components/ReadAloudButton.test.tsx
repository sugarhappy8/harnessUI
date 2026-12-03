// [Task WW1, R1-8] Why a reply could not be read aloud, under the reply: a fault whose fix is in
// Voice (a model whose files are gone, one that can't use the voice asked for, a voice whose
// recording can't be read, a model that can't run) offers Open Voice beside Try again, and opens
// Voice without the "get a voice model" line, which would be wrong there. No voice model at all
// keeps Open Voice with that line; a fault Voice cannot fix keeps Try again alone.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ErrorInfo } from "../lib/types";

vi.mock("../lib/ipc", () => ({ isTauri: () => false }));
vi.mock("./voice/api");

const { useReadAloud } = await import("../store/readAloud");
const { useVoice } = await import("../store/voice");
const { ReadAloudNote } = await import("./ReadAloudButton");

const READ = useReadAloud.getState();
const VOICE = useVoice.getState();

/** The engine's words for each fault whose fix is in Voice (src-tauri/src/voice/errors.rs). */
const IN_VOICE: ErrorInfo[] = [
  {
    code: "voice_engine_failed",
    message: "This voice model's files could not be found.",
    nextStep: "Delete the model in Voice and get it again.",
    details: "a file of the voice model is missing",
  },
  {
    code: "voice_needs_voice",
    message: "This model has no voices of its own.",
    nextStep: "Pick a voice made from your audio.",
    details: "the model has no built-in voices",
  },
  {
    code: "voice_not_cloning",
    message: "This model can't use your voices.",
    nextStep: "Pick a model that clones, or one of its own voices.",
    details: "the model does not clone",
  },
  {
    code: "voice_audio_unreadable",
    message: "The recording this voice was made from could not be read.",
    nextStep: "Make the voice again from your audio.",
    details: "",
  },
  {
    code: "voice_cant_run",
    message: "This model is for songs, not speech.",
    nextStep: "Pick another voice model.",
    details: "",
  },
];

let opened: unknown[];
const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);

beforeEach(() => {
  useReadAloud.setState(READ, true);
  useVoice.setState(VOICE, true);
  opened = [];
  window.addEventListener("app:open-voice", onOpen);
});
afterEach(() => {
  cleanup();
  window.removeEventListener("app:open-voice", onOpen);
});

/** The note under stored reply 7, failed with `error`. */
function failedWith(error: ErrorInfo, onRetry = vi.fn()) {
  useReadAloud.setState({ failed: { "7": error } });
  render(<ReadAloudNote readKey={7} onRetry={onRetry} />);
  return { banner: within(screen.getByRole("alert")), onRetry };
}

describe("a reply that could not be read aloud", () => {
  it.each(IN_VOICE.map((e) => [e.code, e] as const))("%s, whose fix is in Voice, offers Open Voice beside Try again", (_code, error) => {
    const { banner, onRetry } = failedWith(error);
    banner.getByText(error.message);
    banner.getByText(error.nextStep);
    act(() => fireEvent.click(banner.getByRole("button", { name: "Try again" })));
    expect(onRetry).toHaveBeenCalledTimes(1);
    act(() => fireEvent.click(banner.getByRole("button", { name: "Open Voice" })));
    // Voice as it was left, and no "Get a voice model to read replies aloud." line there.
    expect(opened).toEqual([null]);
    expect(useVoice.getState().getModelsWhy).toBeNull();
  });

  it("with no voice model at all, offers Open Voice, which says why there", () => {
    const { banner } = failedWith({ code: "voice_no_model", message: "Get a voice model to read replies aloud.", nextStep: "", details: "" });
    expect(banner.queryByRole("button", { name: "Try again" })).toBeNull();
    act(() => fireEvent.click(banner.getByRole("button", { name: "Open Voice" })));
    expect(opened).toHaveLength(1);
    expect(useVoice.getState().getModelsWhy).toBe("Get a voice model to read replies aloud.");
  });

  it("a fault Voice cannot fix offers Try again alone", () => {
    const { banner } = failedWith({ code: "read_aloud_cant_play", message: "This sound could not be played.", nextStep: "", details: "" });
    banner.getByRole("button", { name: "Try again" });
    expect(banner.queryByRole("button", { name: "Open Voice" })).toBeNull();
  });
});
