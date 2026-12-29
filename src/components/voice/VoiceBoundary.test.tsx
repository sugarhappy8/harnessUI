// Voice's error boundary (0.3.0 Task W1): what Voice shows lives in its store, which outlives the
// boundary, so Try again would draw the same failure. The notice has *Back to Voice*, which
// leaves Get models and closes every dialog; leaving Voice from the sidebar and coming back does
// the same.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("../../lib/ipc", () => ({ isTauri: () => false }));
vi.mock("./api");
vi.mock("../studio/api");

const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { UiProviders } = await import("../ui/UiProviders");
const { VoiceBoundary } = await import("./VoiceBoundary");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

/** A page of Voice whose Get models cannot be drawn. */
function Page() {
  const getModels = useVoice((s) => s.getModelsOpen);
  if (getModels) throw new TypeError("Cannot read properties of undefined (reading 'pairs')");
  return <p>Voice's page</p>;
}

let quiet: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useStudio.getState().showVoice();
  quiet = vi.spyOn(console, "error").mockImplementation(() => {});
});
afterEach(() => {
  cleanup();
  quiet.mockRestore();
});

/** Voice inside its boundary, with Get models opened and failing to draw. */
function brokenGetModels() {
  render(
    <UiProviders>
      <nav>sidebar</nav>
      <VoiceBoundary>
        <Page />
      </VoiceBoundary>
    </UiProviders>,
  );
  act(() => useVoice.getState().showGetModels(true));
  expect(screen.getByRole("alert", { name: "Voice couldn't be shown." })).toBeTruthy();
  expect(screen.getByText("sidebar")).toBeTruthy();
}

it("Back to Voice leaves Get models, and Voice draws again", () => {
  brokenGetModels();
  // Try again draws the same store, which throws again: the notice is back.
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(screen.getByRole("alert", { name: "Voice couldn't be shown." })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Back to Voice" }));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(useVoice.getState().getModelsOpen).toBe(false);
  expect(screen.getByText("Voice's page")).toBeTruthy();
});

it("leaving Voice from the sidebar and coming back draws Voice again", () => {
  brokenGetModels();
  act(() => useStudio.getState().showChat());
  act(() => useStudio.getState().showVoice());
  expect(screen.queryByRole("alert")).toBeNull();
  expect(useVoice.getState().getModelsOpen).toBe(false);
  expect(screen.getByText("Voice's page")).toBeTruthy();
});

it("Back to Voice closes the dialog that cannot be drawn, and any page or other dialog open, and Voice draws again (Task WW3, R3-25)", () => {
  /** A page of Voice whose open dialog cannot be drawn. */
  function DialogPage() {
    const open = useVoice((s) => s.makeVoiceOpen || s.voicesOpen || s.addFilesOpen || s.detail !== null);
    if (open) throw new TypeError("Cannot read properties of undefined (reading 'parts')");
    return <p>Voice's page</p>;
  }
  render(
    <UiProviders>
      <VoiceBoundary>
        <DialogPage />
      </VoiceBoundary>
    </UiProviders>,
  );
  for (const open of [
    { makeVoiceOpen: true },
    { voicesOpen: true },
    { addFilesOpen: true },
    { detail: "ggml-org/chatterbox-turbo-GGUF", detailError: { code: "network", message: "", nextStep: "", details: "" } },
  ]) {
    act(() => useVoice.setState(open));
    expect(screen.getByRole("alert", { name: "Voice couldn't be shown." })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Back to Voice" }));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText("Voice's page")).toBeTruthy();
    const now = useVoice.getState();
    expect([now.makeVoiceOpen, now.voicesOpen, now.addFilesOpen, now.detail, now.detailError]).toEqual([false, false, false, null, null]);
  }
});

it.each(["transcribe", "books", "getModels"] as const)("Back to Voice leaves the full view that cannot be drawn: %s", (view) => {
  function FullViewPage() {
    if (useVoice((s) => s.fullView) !== null) throw new TypeError("Cannot read properties of undefined (reading 'segments')");
    return <p>Voice's page</p>;
  }
  render(
    <UiProviders>
      <VoiceBoundary>
        <FullViewPage />
      </VoiceBoundary>
    </UiProviders>,
  );
  const crash = () => {
    act(() => useVoice.getState().showFullView(view));
    expect(screen.getByRole("alert", { name: "Voice couldn't be shown." })).toBeTruthy();
  };
  const back = () => {
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText("Voice's page")).toBeTruthy();
    expect(useVoice.getState()).toMatchObject({ fullView: null, getModelsOpen: false });
  };
  crash();
  fireEvent.click(screen.getByRole("button", { name: "Back to Voice" }));
  back();
  crash();
  act(() => useStudio.getState().showChat());
  act(() => useStudio.getState().showVoice());
  back();
});
