import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QUICK_ASK } from "../../lib/words";

const ipcMock = vi.hoisted(() => ({
  quickaskSettings: vi.fn(async () => ({ shortcut: null, includeCopied: false })),
  setQuickaskHotkey: vi.fn(async (shortcut: string | null) => ({ shortcut, includeCopied: false })),
}));
vi.mock("../../lib/ipc", () => ipcMock);

const { QuickAskSettings } = await import("./QuickAskSettings");

describe("QuickAskSettings", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("records Option+Space on a Mac, where it types a no-break space", async () => {
    vi.spyOn(window.navigator, "platform", "get").mockReturnValue("MacIntel");
    render(<QuickAskSettings />);
    fireEvent.click(screen.getByRole("button", { name: QUICK_ASK.shortcutRecord }));
    fireEvent.keyDown(window, { code: "AltLeft", key: "Alt", altKey: true });
    expect(ipcMock.setQuickaskHotkey).not.toHaveBeenCalled();
    fireEvent.keyDown(window, { code: "Space", key: "\u00a0", altKey: true });
    await waitFor(() => expect(ipcMock.setQuickaskHotkey).toHaveBeenCalledWith("Alt+Space"));
    expect(await screen.findByText("Alt+Space")).toBeTruthy();
  });

  it("says when the saved shortcut could not be registered", async () => {
    const saved = { shortcut: "Alt+Space", includeCopied: false, shortcutError: "Another app uses that shortcut." };
    ipcMock.quickaskSettings.mockResolvedValueOnce(saved as never);
    render(<QuickAskSettings />);
    expect((await screen.findByRole("alert")).textContent).toBe(QUICK_ASK.shortcutNotWorking);
  });
});
