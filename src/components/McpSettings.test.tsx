import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listMcpServers: vi.fn(async () => []),
  onMcpChanged: vi.fn(async () => () => undefined),
  onMcpSignIn: vi.fn(async () => () => undefined),
  mcpSignIn: vi.fn(async () => ({ authorizationHost: "auth.example.com" })),
  mcpCancelSignIn: vi.fn(async () => undefined),
  mcpSignOut: vi.fn(async () => undefined),
  getSetting: vi.fn<(key: string) => Promise<unknown>>(),
  setSetting: vi.fn<(key: string, value: unknown) => Promise<void>>(async () => undefined),
  previewMcpConfig: vi.fn(async () => [] as unknown[]),
  restartMcpServer: vi.fn<(name: string) => Promise<void>>(async () => undefined),
  removeMcpServer: vi.fn<(name: string) => Promise<void>>(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

import { McpSettings } from "./McpSettings";

const NOTE =
  'Your server "reverse" is now called "reverse (yours)", because the app now has a built-in server with that name. It works as before, with the same settings.';

describe("McpSettings: servers renamed at start (0.0.6)", () => {
  beforeEach(() => {
    ipcMock.getSetting.mockReset();
    ipcMock.setSetting.mockClear();
  });
  afterEach(cleanup);

  it("says once which saved servers have a new name, until the owner closes the note", async () => {
    ipcMock.getSetting.mockResolvedValue([{ from: "reverse", to: "reverse (yours)" }]);
    render(<McpSettings />);
    expect(await screen.findByText(NOTE)).toBeTruthy();
    expect(ipcMock.getSetting).toHaveBeenCalledWith("mcpRenamedServers");
    fireEvent.click(screen.getByRole("button", { name: "OK" }));
    expect(screen.queryByText(NOTE)).toBeNull();
    expect(ipcMock.setSetting).toHaveBeenCalledWith("mcpRenamedServers", []);
  });

  it("says when some of a renamed server's tools were switched off", async () => {
    ipcMock.getSetting.mockResolvedValue([
      { from: "reverse", to: "reverse (yours)", toolsOff: true },
      { from: "coding_apps", to: "coding_apps (yours)" },
    ]);
    render(<McpSettings />);
    expect(
      await screen.findByText(
        'Your server "reverse" is now called "reverse (yours)", because the app now has a built-in server with that name. It works as before, with the same settings, but some of its tools were switched off because their names changed too. Switch them on again in a chat\'s Tools panel.',
      ),
    ).toBeTruthy();
    expect(
      screen.getByText(
        'Your server "coding_apps" is now called "coding_apps (yours)", because the app now has a built-in server with that name. It works as before, with the same settings.',
      ),
    ).toBeTruthy();
    expect(screen.queryByText(NOTE)).toBeNull();
  });

  it("shows nothing when no server was renamed", async () => {
    ipcMock.getSetting.mockResolvedValue(null);
    render(<McpSettings />);
    expect(await screen.findByRole("button", { name: "Add servers" })).toBeTruthy();
    await Promise.resolve();
    expect(screen.queryByRole("status")).toBeNull();
    expect(ipcMock.setSetting).not.toHaveBeenCalled();
  });
});

// A configuration pasted from elsewhere can hide a right-to-left override in the program's path
// or arguments; the command shows with it as a code, the way the approval cards show it.
describe("McpSettings: programs with hidden and right-to-left characters", () => {
  beforeEach(() => {
    ipcMock.getSetting.mockReset();
    ipcMock.getSetting.mockResolvedValue(null);
  });
  afterEach(() => {
    cleanup();
    ipcMock.listMcpServers.mockReset();
    ipcMock.listMcpServers.mockResolvedValue([]);
  });

  it("shows a saved server's command with them as codes", async () => {
    ipcMock.listMcpServers.mockResolvedValue([
      {
        id: 1,
        name: "files",
        kind: "stdio",
        state: { type: "stopped" },
        enabled: true,
        builtin: false,
        summary: "/opt/X-\u202Etxt.exe --root /tmp",
        protocolVersion: null,
        stderrTail: [],
        toolCount: 0,
      },
    ] as never);
    render(<McpSettings />);
    const command = await screen.findByText("/opt/X-\\u{202E}txt.exe --root /tmp");
    expect(command.tagName).toBe("BDI");
    expect(command.getAttribute("dir")).toBe("ltr");
    expect(command.parentElement?.getAttribute("title")).toBe("/opt/X-\\u{202E}txt.exe --root /tmp");
    expect(new XMLSerializer().serializeToString(document.body)).not.toContain("\u202E");
  });

  it("shows a pasted server's command with them as codes before it is added", async () => {
    ipcMock.previewMcpConfig.mockResolvedValue([
      {
        name: "files",
        kind: "stdio",
        summary: "npx -y X-\u202Egnp.exe",
        exists: false,
        findings: [],
        envKeys: [],
        headerKeys: [],
      },
    ]);
    render(<McpSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Add servers" }));
    fireEvent.change(screen.getByLabelText(/Paste a configuration/), { target: { value: "{}" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Check" }));
    });
    const command = screen.getByText("npx -y X-\\u{202E}gnp.exe");
    expect(command.tagName).toBe("BDI");
    expect(command.getAttribute("dir")).toBe("ltr");
    expect(new XMLSerializer().serializeToString(document.body)).not.toContain("\u202E");
  });
});

// In the app the box is tauri-plugin-dialog's: window.confirm returns a Promise of the answer,
// not the answer. Remove waits for it.
describe("McpSettings: removing a server", () => {
  beforeEach(() => {
    ipcMock.removeMcpServer.mockClear();
    ipcMock.getSetting.mockReset();
    ipcMock.getSetting.mockResolvedValue(null);
    ipcMock.listMcpServers.mockResolvedValue([
      {
        id: 1,
        name: "files",
        kind: "stdio",
        state: { type: "stopped" },
        enabled: true,
        builtin: false,
        summary: "npx -y files-server",
        protocolVersion: null,
        stderrTail: [],
        toolCount: 0,
      },
    ] as never);
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    ipcMock.listMcpServers.mockReset();
    ipcMock.listMcpServers.mockResolvedValue([]);
  });

  it("keeps the server when the app's confirm box is answered Cancel", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(false);
    render(<McpSettings />);
    const remove = await screen.findByRole("button", { name: "Remove" });
    await act(async () => {
      fireEvent.click(remove);
    });
    expect(confirm).toHaveBeenCalledWith("Remove files? Its saved secrets are deleted from the keychain.");
    expect(ipcMock.removeMcpServer).not.toHaveBeenCalled();
  });

  it("removes the server once when the app's confirm box is answered OK", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(true);
    render(<McpSettings />);
    const remove = await screen.findByRole("button", { name: "Remove" });
    await act(async () => {
      fireEvent.click(remove);
    });
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(ipcMock.removeMcpServer).toHaveBeenCalledTimes(1);
    expect(ipcMock.removeMcpServer).toHaveBeenCalledWith("files");
  });
});

// [0.0.7 P6] Listening for server changes starts asynchronously: a listener that starts after
// the page closed (React's development mode mounts every effect twice) is stopped at once.
describe("McpSettings: listening for server changes (0.0.7 P6)", () => {
  afterEach(() => {
    cleanup();
    ipcMock.onMcpChanged.mockImplementation(async () => () => undefined);
  });

  it("stops a listener that starts after the page closed, and keeps the newest", async () => {
    const { StrictMode } = await import("react");
    ipcMock.getSetting.mockResolvedValue(null);
    const started: { unlisten: ReturnType<typeof vi.fn<() => undefined>>; ready: () => void }[] = [];
    ipcMock.onMcpChanged.mockImplementation(
      () =>
        new Promise<() => undefined>((resolve) => {
          const unlisten = vi.fn<() => undefined>();
          started.push({ unlisten, ready: () => resolve(unlisten) });
        }),
    );
    render(
      <StrictMode>
        <McpSettings />
      </StrictMode>,
    );
    expect(started).toHaveLength(2);
    await act(async () => {
      for (const s of started) s.ready();
    });
    expect(started[0]!.unlisten).toHaveBeenCalledTimes(1);
    expect(started[1]!.unlisten).not.toHaveBeenCalled();
    cleanup();
    expect(started[1]!.unlisten).toHaveBeenCalledTimes(1);
  });
});

describe("McpSettings: restarting a server", () => {
  const server = (name: string, enabled: boolean) => ({
    id: 1,
    name,
    kind: "stdio",
    state: { type: "stopped" },
    enabled,
    builtin: false,
    summary: "npx files",
    protocolVersion: null,
    stderrTail: [],
    toolCount: 0,
  });
  afterEach(() => {
    cleanup();
    ipcMock.listMcpServers.mockReset();
    ipcMock.listMcpServers.mockResolvedValue([]);
  });

  it("is offered for one that is on, and not for one that is off", async () => {
    ipcMock.getSetting.mockResolvedValue(null);
    ipcMock.listMcpServers.mockResolvedValue([server("on", true), server("off", false)] as never);
    render(<McpSettings />);
    const [on, off] = (await screen.findAllByRole("button", { name: "Restart" })) as HTMLButtonElement[];
    expect(off!.disabled).toBe(true);
    expect(on!.disabled).toBe(false);
    await act(async () => {
      fireEvent.click(on!);
    });
    expect(ipcMock.restartMcpServer).toHaveBeenCalledWith("on");
  });
});
