import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ErrorInfo, SearchPage } from "../../lib/types";

// A gated model's error in Models → Browse (0.3.0 F4): "Add a Hugging Face token in Settings →
// Hugging Face." comes with the button that opens that page, as Studio's gate line has.

const ipcMock = vi.hoisted(() => ({
  isTauri: () => true,
  hubSearch: vi.fn<(text: string, sort: string, all: boolean) => Promise<SearchPage>>(),
  hubSearchNext: vi.fn(),
  hubRepo: vi.fn(),
  startDownload: vi.fn(),
}));
vi.mock("../../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("../../store/app", () => ({ toErrorInfo: (e: unknown) => e as ErrorInfo }));

const { Browse } = await import("./Browse");

/** Browse once its first search has failed with `error`: the banner that says so. */
async function failed(error: ErrorInfo): Promise<HTMLElement> {
  ipcMock.hubSearch.mockRejectedValue(error);
  render(<Browse onStarted={() => undefined} />);
  await act(async () => {
    await new Promise((r) => setTimeout(r, 5));
  });
  return screen.getByRole("alert");
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("a gated model's error in Browse", () => {
  it("has Open Settings, which opens Settings on its Hugging Face page", async () => {
    const opened: unknown[] = [];
    const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-settings", onOpen);
    try {
      const banner = await failed({
        code: "hf_needs_token",
        message: "This model is gated.",
        nextStep: "Add a Hugging Face token in Settings → Hugging Face.",
        details: "",
      });
      within(banner).getByText("Add a Hugging Face token in Settings → Hugging Face.");
      fireEvent.click(within(banner).getByRole("button", { name: "Open Settings" }));
      expect(opened).toEqual(["huggingface"]);
    } finally {
      window.removeEventListener("app:open-settings", onOpen);
    }
  });

  it("no other error has it", async () => {
    const banner = await failed({
      code: "hf_rate_limited",
      message: "Hugging Face is limiting requests from this network.",
      nextStep: "Wait a minute, then try again.",
      details: "",
    });
    within(banner).getByText("Wait a minute, then try again.");
    expect(within(banner).queryByRole("button", { name: "Open Settings" })).toBeNull();
  });
});
