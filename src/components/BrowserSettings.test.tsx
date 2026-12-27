import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { AgentBrowserProgress, BrowserStatus, OwnBrowserStatus } from "../lib/types";

let statusNow: BrowserStatus;
let onProgress: (p: AgentBrowserProgress) => void = () => undefined;

const ipcMock = vi.hoisted(() => ({
  browserStatus: vi.fn<() => Promise<BrowserStatus>>(),
  setBrowserSettings: vi.fn(async () => undefined),
  chooseBrowserPath: vi.fn(async () => null),
  downloadAgentBrowser: vi.fn(async () => undefined),
  cancelAgentBrowserDownload: vi.fn(async () => undefined),
  removeAgentBrowser: vi.fn(async () => undefined),
  clearBrowserSignins: vi.fn(async () => undefined),
  onAgentBrowserProgress: vi.fn(async (h: (p: AgentBrowserProgress) => void) => {
    onProgress = h;
    return () => undefined;
  }),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { BrowserSettings } = await import("./BrowserSettings");

const NOT_FOUND =
  "The browser tool needs Chrome, Edge, Brave, Vivaldi or Chromium, and none was found. Install Google Chrome or Microsoft Edge, or download a browser for the agent in Settings → Browser.";
const DOWNLOAD = "Download a browser for the agent (about 200 MB)";

function own(over: Partial<OwnBrowserStatus> = {}): OwnBrowserStatus {
  return {
    offered: true,
    state: "notInstalled",
    version: null,
    pinnedVersion: "157.0.8103.50",
    downloadBytes: 196583703,
    bytesDone: 0,
    inUse: false,
    ...over,
  };
}

function status(over: Partial<BrowserStatus> = {}): BrowserStatus {
  return {
    settings: { path: null, loopbackPort: false, allowPrivateNetworks: false, strictSites: [] },
    found: null,
    kind: null,
    unavailable: NOT_FOUND,
    running: false,
    own: own(),
    ...over,
  };
}

async function show() {
  await act(async () => {
    render(<BrowserSettings />);
  });
}

describe("BrowserSettings: the agent's own browser", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    statusNow = status();
    ipcMock.browserStatus.mockImplementation(async () => statusNow);
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("offers the download when no browser is found and says what it is", async () => {
    await show();
    expect(screen.getByText(NOT_FOUND)).toBeTruthy();
    expect(screen.getByText(/Safari cannot be driven by the agent/)).toBeTruthy();
    expect(screen.getByText(/Chrome for Testing/)).toBeTruthy();
    expect(screen.getByText(/does not update itself/)).toBeTruthy();
    expect(screen.getByText(/install Google Chrome or Microsoft\s+Edge/)).toBeTruthy();
    // The path control stays.
    expect(screen.getByRole("button", { name: "Choose a browser…" })).toBeTruthy();
    statusNow = status({ own: own({ state: "downloading" }) });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: DOWNLOAD }));
    });
    expect(ipcMock.downloadAgentBrowser).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: DOWNLOAD })).toBeNull();
    expect(screen.getByRole("progressbar", { name: "Browser download" })).toBeTruthy();
  });

  it("offers nothing where the backend does not offer it", async () => {
    statusNow = status({ own: own({ offered: false, downloadBytes: 0 }) });
    await show();
    expect(screen.getByText(NOT_FOUND)).toBeTruthy();
    expect(screen.queryByText("A browser for the agent")).toBeNull();
    expect(screen.queryByRole("button", { name: /Download a browser/ })).toBeNull();
  });

  it("offers nothing when a browser is installed", async () => {
    statusNow = status({ found: "/Applications/Google Chrome.app", kind: "Google Chrome", unavailable: null });
    await show();
    expect(screen.getByText("Google Chrome")).toBeTruthy();
    expect(screen.queryByText("A browser for the agent")).toBeNull();
  });

  it("shows progress, lets the download be stopped, and then shows it installed", async () => {
    statusNow = status({ own: own({ state: "downloading" }) });
    await show();
    await act(async () => {
      onProgress({ done: 98291851, total: 196583703, unpacking: false, finished: false, error: null });
    });
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("50");
    expect(screen.getByText("98 MB of 197 MB")).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    });
    expect(ipcMock.cancelAgentBrowserDownload).toHaveBeenCalledTimes(1);
    await act(async () => {
      onProgress({ done: 196583703, total: 196583703, unpacking: true, finished: false, error: null });
    });
    expect(screen.getByText("Checking and unpacking…")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
    statusNow = status({
      found: "/data/agent-browser/157.0.8103.50/chrome",
      kind: "The agent's own browser (Chrome for Testing)",
      unavailable: null,
      own: own({ state: "installed", version: "157.0.8103.50", inUse: true }),
    });
    await act(async () => {
      onProgress({ done: 0, total: 196583703, unpacking: false, finished: true, error: null });
    });
    expect(screen.getByText("Installed (version 157.0.8103.50).")).toBeTruthy();
    expect(screen.getByText("The agent uses this browser.")).toBeTruthy();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it("shows why a download failed", async () => {
    statusNow = status({ own: own({ state: "downloading" }) });
    await show();
    statusNow = status();
    await act(async () => {
      onProgress({
        done: 0,
        total: 196583703,
        unpacking: false,
        finished: true,
        error: {
          code: "checksum_mismatch",
          message: "The downloaded browser does not match its pinned checksum, so it was not installed.",
          nextStep: "Try again.",
          details: "",
        },
      });
    });
    expect(screen.getByText(/does not match its pinned checksum/)).toBeTruthy();
    expect(screen.getByRole("button", { name: DOWNLOAD })).toBeTruthy();
  });

  it("removes the installed browser after asking", async () => {
    statusNow = status({
      found: "/Applications/Google Chrome.app",
      kind: "Google Chrome",
      unavailable: null,
      own: own({ state: "installed", version: "157.0.8103.50" }),
    });
    await show();
    // Installed but another browser is used: still shown, so it can be removed.
    expect(screen.getByText("Not in use: Google Chrome is used instead.")).toBeTruthy();
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    });
    expect(ipcMock.removeAgentBrowser).not.toHaveBeenCalled();
    confirm.mockReturnValue(true);
    statusNow = status({ found: "/Applications/Google Chrome.app", kind: "Google Chrome", unavailable: null });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    });
    expect(ipcMock.removeAgentBrowser).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("A browser for the agent")).toBeNull();
  });

  // In the app the box is tauri-plugin-dialog's: window.confirm returns a Promise of the
  // answer, not the answer. Remove waits for it.
  it("keeps the installed browser when the app's confirm box is answered Cancel", async () => {
    statusNow = status({ own: own({ state: "installed", version: "157.0.8103.50" }) });
    await show();
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(false);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    });
    expect(confirm).toHaveBeenCalledWith("Remove the agent's browser? You can download it again later.");
    expect(ipcMock.removeAgentBrowser).not.toHaveBeenCalled();
  });

  it("removes the installed browser once when the app's confirm box is answered OK", async () => {
    statusNow = status({ own: own({ state: "installed", version: "157.0.8103.50" }) });
    await show();
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(true);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    });
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(ipcMock.removeAgentBrowser).toHaveBeenCalledTimes(1);
  });

  it("continues or deletes a stopped download", async () => {
    statusNow = status({ own: own({ state: "partial", bytesDone: 50_000_000 }) });
    await show();
    expect(screen.getByRole("button", { name: "Continue the download (50 MB of 197 MB done)" })).toBeTruthy();
    vi.spyOn(window, "confirm").mockReturnValue(true);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Delete the partial download" }));
    });
    expect(ipcMock.removeAgentBrowser).toHaveBeenCalledTimes(1);
  });

  it("does not offer the download while a chosen path is set", async () => {
    statusNow = status({
      settings: { path: "/gone/browser", loopbackPort: false, allowPrivateNetworks: false, strictSites: [] },
      unavailable: "The browser chosen in Settings (/gone/browser) was not found.",
    });
    await show();
    expect(screen.queryByText("A browser for the agent")).toBeNull();
    expect(screen.getByRole("button", { name: "Use the installed one" })).toBeTruthy();
  });

  it("shows the browser's path with hidden and right-to-left characters as codes", async () => {
    statusNow = status({ found: "/opt/X-\u202Eemorhc/chrome", kind: "Google Chrome", unavailable: null });
    await show();
    const found = screen.getByText("/opt/X-\\u{202E}emorhc/chrome");
    expect(found.tagName).toBe("BDI");
    expect(found.getAttribute("dir")).toBe("ltr");
    expect(new XMLSerializer().serializeToString(document.body)).not.toContain("\u202E");
    cleanup();
    statusNow = status({
      settings: { path: "/opt/X-\u202Eemorhc", loopbackPort: false, allowPrivateNetworks: false, strictSites: [] },
      unavailable: "The browser chosen in Settings (/opt/X-\u202Eemorhc) was not found.",
    });
    await show();
    expect(screen.getByText("The browser chosen in Settings (/opt/X-\\u{202E}emorhc) was not found.")).toBeTruthy();
    expect(new XMLSerializer().serializeToString(document.body)).not.toContain("\u202E");
  });
});

// [0.5.0 E8.3] The downloaded browser is older than the one this app comes with.
describe("BrowserSettings: an out-of-date downloaded browser", () => {
  const OLD_LINE = "The agent's browser is out of date (version 150.0.0.0; this app comes with 157.0.8103.50).";
  const UPDATE = "Download the new version";
  const READY = "The new browser is ready.";

  function installed(version: string, over: Partial<OwnBrowserStatus> = {}): BrowserStatus {
    return status({
      found: `/data/agent-browser/${version}/chrome`,
      kind: "The agent's own browser (Chrome for Testing)",
      unavailable: null,
      own: own({ state: "installed", version, inUse: true, ...over }),
    });
  }

  beforeEach(() => {
    vi.clearAllMocks();
    statusNow = installed("150.0.0.0");
    ipcMock.browserStatus.mockImplementation(async () => statusNow);
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("says the downloaded browser is old and offers one download", async () => {
    await show();
    expect(screen.getByText("Installed (version 150.0.0.0).")).toBeTruthy();
    expect(screen.getByText(OLD_LINE)).toBeTruthy();
    // One button, and nothing that tells the person to remove the browser and start again.
    expect(screen.getAllByRole("button", { name: UPDATE })).toHaveLength(1);
    expect(screen.queryByText(/remove this\s+one and download again/)).toBeNull();
    expect(screen.queryByText(READY)).toBeNull();
    expect(ipcMock.downloadAgentBrowser).not.toHaveBeenCalled();
    // The line is in the same text size as the page's other lines, not a small note.
    expect(screen.getByText(OLD_LINE).className).not.toMatch(/text-xs/);
    // The download is the one command the page already had.
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UPDATE }));
    });
    expect(ipcMock.downloadAgentBrowser).toHaveBeenCalledTimes(1);
    expect(ipcMock.removeAgentBrowser).not.toHaveBeenCalled();
  });

  it("says nothing when the downloaded browser is the pinned one", async () => {
    statusNow = installed("157.0.8103.50");
    await show();
    expect(screen.getByText("Installed (version 157.0.8103.50).")).toBeTruthy();
    expect(screen.queryByText(/out of date/)).toBeNull();
    expect(screen.queryByRole("button", { name: UPDATE })).toBeNull();
    expect(screen.queryByText(READY)).toBeNull();
    // What is always there stays.
    expect(screen.getByRole("button", { name: "Remove" })).toBeTruthy();
  });

  it("compares the versions as numbers, so a newer build is never called old", async () => {
    const cases: [string, boolean][] = [
      ["99.0.1.2", true], // as text "99" sorts after "157"
      ["157.0.8103.9", true], // as text "9" sorts after "50"
      ["156.99.99999.999", true],
      ["157.0.8103.50", false],
      ["157.0.8103.100", false], // newer, though the text differs
      ["158.0.0.0", false],
      ["200.1", false],
    ];
    for (const [version, old] of cases) {
      statusNow = installed(version);
      await show();
      expect(screen.queryAllByRole("button", { name: UPDATE }).length, version).toBe(old ? 1 : 0);
      expect(screen.queryByText(/out of date/) !== null, version).toBe(old);
      cleanup();
    }
  });

  it("offers nothing where the backend does not offer the download", async () => {
    statusNow = installed("150.0.0.0", { offered: false, downloadBytes: 0 });
    await show();
    expect(screen.getByText("Installed (version 150.0.0.0).")).toBeTruthy();
    expect(screen.queryByText(/out of date/)).toBeNull();
    expect(screen.queryByRole("button", { name: UPDATE })).toBeNull();
  });

  it("says so while another browser is used and the downloaded one is old", async () => {
    statusNow = {
      ...installed("150.0.0.0", { inUse: false }),
      found: "/Applications/Google Chrome.app",
      kind: "Google Chrome",
    };
    await show();
    expect(screen.getByText("Not in use: Google Chrome is used instead.")).toBeTruthy();
    expect(screen.getByText(OLD_LINE)).toBeTruthy();
    expect(screen.getAllByRole("button", { name: UPDATE })).toHaveLength(1);
  });

  it("shows the download going, then says the new browser is ready", async () => {
    await show();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UPDATE }));
    });
    // At once: the button is the "Downloading…" state and cannot be pressed twice.
    const busy = screen.getByRole("button", { name: "Downloading…" });
    expect(busy.hasAttribute("disabled")).toBe(true);
    expect(screen.queryByRole("button", { name: UPDATE })).toBeNull();
    // The old build stays installed (and in use) while the new one downloads.
    expect(screen.getByText(OLD_LINE)).toBeTruthy();
    // A browser that is running cannot be removed from under the download.
    expect(screen.getByRole("button", { name: "Remove" }).hasAttribute("disabled")).toBe(true);
    await act(async () => {
      onProgress({ done: 98291851, total: 196583703, unpacking: false, finished: false, error: null });
    });
    expect(screen.getByRole("progressbar", { name: "Browser download" }).getAttribute("aria-valuenow")).toBe("50");
    expect(screen.getByText("98 MB of 197 MB")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
    await act(async () => {
      onProgress({ done: 196583703, total: 196583703, unpacking: true, finished: false, error: null });
    });
    expect(screen.getByText("Checking and unpacking…")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
    // Finished: the page asks again and finds the pinned build.
    statusNow = installed("157.0.8103.50");
    await act(async () => {
      onProgress({ done: 0, total: 196583703, unpacking: false, finished: true, error: null });
    });
    expect(screen.getByText("Installed (version 157.0.8103.50).")).toBeTruthy();
    expect(screen.getByText(READY)).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe(READY);
    expect(screen.queryByText(/out of date/)).toBeNull();
    expect(screen.queryByRole("button", { name: UPDATE })).toBeNull();
    expect(screen.queryByRole("button", { name: "Downloading…" })).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.getByRole("button", { name: "Remove" }).hasAttribute("disabled")).toBe(false);
  });

  it("goes back to the button when the download is stopped", async () => {
    await show();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UPDATE }));
    });
    await act(async () => {
      onProgress({ done: 98291851, total: 196583703, unpacking: false, finished: false, error: null });
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    });
    expect(ipcMock.cancelAgentBrowserDownload).toHaveBeenCalledTimes(1);
    // A stop ends the download without an error and the old build is still the one installed.
    await act(async () => {
      onProgress({ done: 0, total: 196583703, unpacking: false, finished: true, error: null });
    });
    expect(screen.getByText(OLD_LINE)).toBeTruthy();
    expect(screen.getAllByRole("button", { name: UPDATE })).toHaveLength(1);
    expect(screen.queryByText(READY)).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it("shows why the download failed and offers it again", async () => {
    await show();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UPDATE }));
    });
    await act(async () => {
      onProgress({
        done: 0,
        total: 196583703,
        unpacking: false,
        finished: true,
        error: {
          code: "network",
          message: "The browser download was interrupted.",
          nextStep: "Check your connection and try again; it continues where it stopped.",
          details: "",
        },
      });
    });
    expect(screen.getByText(/The browser download was interrupted/)).toBeTruthy();
    expect(screen.getByText(OLD_LINE)).toBeTruthy();
    expect(screen.getAllByRole("button", { name: UPDATE })).toHaveLength(1);
    expect(screen.queryByText(READY)).toBeNull();
  });

  it("shows why the download could not start and offers it again", async () => {
    ipcMock.downloadAgentBrowser.mockRejectedValueOnce({
      code: "bad_request",
      message: "A browser download is not offered on this computer.",
      nextStep: "",
      details: "",
    });
    await show();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UPDATE }));
    });
    expect(screen.getByText(/A browser download is not offered on this computer/)).toBeTruthy();
    expect(screen.getAllByRole("button", { name: UPDATE })).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "Downloading…" })).toBeNull();
  });

  it("says each chat has its own browser and offers Clear saved sign-ins", async () => {
    statusNow = status({ found: "/usr/bin/google-chrome", kind: "Google Chrome", unavailable: null });
    const confirmSpy = vi.spyOn(window, "confirm").mockReturnValueOnce(false).mockReturnValueOnce(true);
    await show();
    expect(
      screen.getByText(/Each chat gets its own browser in memory, so cookies and sign-ins in one chat are never seen in another/),
    ).toBeTruthy();
    const clearBtn = screen.getByRole("button", { name: "Clear saved sign-ins" });
    // Cancelling the confirm dialog does nothing.
    await act(async () => {
      fireEvent.click(clearBtn);
    });
    expect(confirmSpy).toHaveBeenCalledTimes(1);
    expect(ipcMock.clearBrowserSignins).not.toHaveBeenCalled();
    // Confirming clears saved sign-ins and shows the confirmation note.
    await act(async () => {
      fireEvent.click(clearBtn);
    });
    expect(confirmSpy).toHaveBeenCalledTimes(2);
    expect(ipcMock.clearBrowserSignins).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("status").textContent).toContain("Saved sign-ins were cleared.");
  });
});

describe("BrowserSettings: strict sites not saved yet", () => {
  const box = () => screen.getByLabelText("Strict sites", { selector: "textarea" }) as HTMLTextAreaElement;
  beforeEach(() => {
    vi.clearAllMocks();
    statusNow = status();
    statusNow.settings.strictSites = ["https://bank.example"];
    ipcMock.browserStatus.mockImplementation(async () => ({ ...statusNow, settings: { ...statusNow.settings } }));
    ipcMock.setBrowserSettings.mockImplementation((async (next: BrowserStatus["settings"]) => {
      statusNow = { ...statusNow, settings: next };
    }) as never);
  });
  afterEach(cleanup);

  it("stay in the box when something else on the page changes, and are shown as stored once saved", async () => {
    await show();
    expect(box().value).toBe("https://bank.example");
    fireEvent.change(box(), { target: { value: "https://bank.example https://mail.example" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("switch", { name: /Allow pages on private networks/ }));
    });
    expect(ipcMock.setBrowserSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({ allowPrivateNetworks: true, strictSites: ["https://bank.example"] }),
    );
    expect(box().value).toBe("https://bank.example https://mail.example");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Save strict sites" }));
    });
    expect(statusNow.settings.strictSites).toEqual(["https://bank.example", "https://mail.example"]);
    expect(box().value).toBe("https://bank.example\nhttps://mail.example");
  });
});
