// The keyboard shortcut sheet, with Studio's viewer keys (0.1.0 Task B9). Since 0.5.0 B20.3 it is
// in groups under headings, with each key drawn as a key cap, and it shows ⌘ on a Mac.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";

const ipcMock = vi.hoisted(() => ({ isTauri: vi.fn(() => false), stopHotkeyStatus: vi.fn() }));
vi.mock("../lib/ipc", () => ipcMock);
// The one Mac check, switched by a test. The sheet hands it to the key writer as it is.
const platform = vi.hoisted(() => ({ mac: false }));
vi.mock("../lib/shortcut", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/shortcut")>();
  return {
    ...real,
    get isMac() {
      return platform.mac;
    },
  };
});

const { ShortcutsDialog } = await import("./ShortcutsDialog");

beforeEach(() => {
  platform.mac = false;
  ipcMock.isTauri.mockReturnValue(false);
  ipcMock.stopHotkeyStatus.mockReset();
});
afterEach(cleanup);

async function open() {
  await act(async () => {
    render(<ShortcutsDialog open onOpenChange={() => undefined} />);
  });
}

/** The text of each row of the group's table, a row's keys first and then what they do. */
function rowsOf(group: string): (string | null)[] {
  return within(screen.getByRole("table", { name: group }))
    .getAllByRole("row")
    .map((row) => row.textContent);
}

describe("ShortcutsDialog", () => {
  // 0.3.0 Voice: its shortcut is listed after Studio's.
  it("lists Voice's shortcut after Studio's", async () => {
    await open();
    const rows = screen.getAllByRole("row").map((row) => row.textContent);
    const studio = rows.indexOf("Ctrl+GStudio");
    expect(studio).toBeGreaterThan(-1);
    expect(rows[studio + 1]).toBe("Ctrl+JVoice");
  });

  // 0.4.0 B2: speaking instead of typing.
  it("lists the keys to hold to speak instead of typing", async () => {
    await open();
    const rows = screen.getAllByRole("row").map((row) => row.textContent);
    expect(rows).toContain("Ctrl+Shift+SpaceHold to speak instead of typing");
  });

  it("lists the keys of Studio's viewer", async () => {
    await open();
    expect(rowsOf("In Studio's viewer")).toEqual([
      "← →Previous or next result",
      "FStar or unstar",
      "RSame settings and seed (Shift R: same settings, new result)",
      "AAnimate a picture",
      "SSave as…",
      "CCopy a picture",
      "DelDelete",
      "SpacePlay or pause a video",
      "EscClose the viewer (never stops a Studio job)",
    ]);
  });

  // 0.5.0 B20.3
  it("groups the shortcuts under headings", async () => {
    await open();
    const headings = screen.getAllByRole("heading", { level: 3 }).map((h) => h.textContent);
    expect(headings).toEqual(["Anywhere", "Chat", "Studio", "Voice and Talk", "In Studio's viewer"]);
    // Each heading names the table under it.
    for (const name of headings) expect(screen.getByRole("table", { name: name ?? "" })).toBeTruthy();
    expect(screen.getAllByRole("table")).toHaveLength(5);
  });

  it("puts every key the app answers anywhere under Anywhere, and the chat's own under Chat", async () => {
    await open();
    expect(rowsOf("Anywhere")).toEqual([
      "Ctrl+PQuick actions and model switcher",
      "Ctrl+MModels",
      "Ctrl+GStudio",
      "Ctrl+JVoice",
      "Ctrl+,Settings",
      "Ctrl+/This list",
      // [0.5.0 E1.1] The zoom keys the main window answers: Tauri's, not the app's own.
      "Ctrl++Make text bigger",
      "Ctrl+-Make text smaller",
      "Ctrl+0Normal text size",
      "not setStop from anywhere, even when another app is in front (change it in Settings)",
    ]);
    expect(rowsOf("Chat")).toEqual([
      "Ctrl+NNew chat",
      "Ctrl+KSearch chats",
      "Ctrl+FFind in this chat",
      "Ctrl+LFocus the message box",
      "Ctrl+BShow or hide the chat list",
      "EnterSend (Shift+Enter: new line)",
      "Ctrl+Shift+SpaceHold to speak instead of typing",
      // [1.1.0 V7] Esc stops the reply with the focus in the chat, and closes the panel with it in the panel.
      "EscStop the reply and any running tool, with the focus in the chat",
      "EscClose the panel, with the focus in it",
    ]);
  });

  it("lists Studio's Enter, Voice's Ctrl Enter and Talk's Esc", async () => {
    await open();
    expect(rowsOf("Studio")).toEqual(["EnterCreate a picture or video"]);
    expect(rowsOf("Voice and Talk")).toEqual(["Ctrl+EnterMake the clip", "EscEnd Talk"]);
  });

  it("draws each key as a key cap, joined by +", async () => {
    await open();
    const row = screen.getByText("Show or hide the chat list").closest("tr") as HTMLElement;
    const caps = Array.from(row.querySelectorAll("kbd"));
    expect(caps.map((k) => k.textContent)).toEqual(["Ctrl", "B"]);
    expect(row.textContent).toBe("Ctrl+BShow or hide the chat list");
    // A chord of three: three caps, two plus signs between them.
    const chord = screen.getByText(/^Hold to speak instead of typing$/).closest("tr") as HTMLElement;
    expect(Array.from(chord.querySelectorAll("kbd")).map((k) => k.textContent)).toEqual(["Ctrl", "Shift", "Space"]);
    expect(chord.textContent).toBe("Ctrl+Shift+SpaceHold to speak instead of typing");
    // A single key is a single cap, with no plus.
    const enter = screen.getByText("Create a picture or video").closest("tr") as HTMLElement;
    expect(Array.from(enter.querySelectorAll("kbd")).map((k) => k.textContent)).toEqual(["Enter"]);
  });

  it("shows ⌘ on a Mac", async () => {
    platform.mac = true;
    await open();
    const rows = screen.getAllByRole("row").map((row) => row.textContent ?? "");
    expect(rows.length).toBeGreaterThan(20);
    for (const row of rows) expect(row).not.toContain("Ctrl");
    expect(rowsOf("Anywhere")).toContain("⌘+GStudio");
    expect(rowsOf("Chat")).toContain("⌘+⇧+SpaceHold to speak instead of typing");
    expect(rowsOf("Voice and Talk")[0]).toBe("⌘+EnterMake the clip");
    const row = screen.getByText("Show or hide the chat list").closest("tr") as HTMLElement;
    expect(Array.from(row.querySelectorAll("kbd")).map((k) => k.textContent)).toEqual(["⌘", "B"]);
  });

  // 0.5.0 E1.1: Tauri's zoom keys for the main window (zoomHotkeysEnabled), which the app does not
  // handle itself, are listed so a person can find them.
  it("lists bigger, smaller and normal text size", async () => {
    await open();
    const anywhere = rowsOf("Anywhere");
    const first = anywhere.indexOf("Ctrl++Make text bigger");
    expect(first).toBeGreaterThan(-1);
    // The three together and in this order, ahead of the stop hotkey's row, which ends the group.
    expect(anywhere.slice(first, first + 3)).toEqual([
      "Ctrl++Make text bigger",
      "Ctrl+-Make text smaller",
      "Ctrl+0Normal text size",
    ]);
    expect(anywhere.at(-1)).toMatch(/^not setStop from anywhere/);
    // Each is the modifier and one key, drawn as two key caps: the plus and the minus are caps too.
    const caps = (what: string) =>
      Array.from((screen.getByText(what).closest("tr") as HTMLElement).querySelectorAll("kbd")).map((k) => k.textContent);
    expect(caps("Make text bigger")).toEqual(["Ctrl", "+"]);
    expect(caps("Make text smaller")).toEqual(["Ctrl", "-"]);
    expect(caps("Normal text size")).toEqual(["Ctrl", "0"]);
    // Only under Anywhere.
    for (const group of ["Chat", "Studio", "Voice and Talk", "In Studio's viewer"])
      expect(rowsOf(group).some((r) => r?.includes("text"))).toBe(false);
  });

  it("writes the text size keys with ⌘ on a Mac", async () => {
    platform.mac = true;
    await open();
    expect(rowsOf("Anywhere")).toEqual(
      expect.arrayContaining(["⌘++Make text bigger", "⌘+-Make text smaller", "⌘+0Normal text size"]),
    );
  });

  it("keeps the stop hotkey under Anywhere, as key caps", async () => {
    ipcMock.isTauri.mockReturnValue(true);
    ipcMock.stopHotkeyStatus.mockResolvedValue({ accelerator: "Control+Alt+Backspace", registered: true, error: null });
    await open();
    const anywhere = rowsOf("Anywhere");
    expect(anywhere.at(-1)).toBe("Control+Alt+BackspaceStop from anywhere, even when another app is in front (change it in Settings)");
    const row = screen.getByText(/^Stop from anywhere/).closest("tr") as HTMLElement;
    expect(Array.from(row.querySelectorAll("kbd")).map((k) => k.textContent)).toEqual(["Control", "Alt", "Backspace"]);
    // Only there: no other group has it.
    for (const group of ["Chat", "Studio", "Voice and Talk", "In Studio's viewer"])
      expect(rowsOf(group).some((r) => r?.includes("Stop from anywhere"))).toBe(false);
  });

  it("says not set when the stop hotkey could not be registered", async () => {
    ipcMock.isTauri.mockReturnValue(true);
    ipcMock.stopHotkeyStatus.mockResolvedValue({ accelerator: "Control+Alt+Backspace", registered: false, error: "busy" });
    await open();
    expect(rowsOf("Anywhere").at(-1)).toBe("not setStop from anywhere, even when another app is in front (change it in Settings)");
    const row = screen.getByText(/^Stop from anywhere/).closest("tr") as HTMLElement;
    expect(row.querySelectorAll("kbd")).toHaveLength(0);
  });
});
