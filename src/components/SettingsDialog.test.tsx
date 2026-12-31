import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";

import type { ExportProgress } from "../lib/types";

let tauriMode = false;
const exportAllChatsMock = vi.fn();
let progressHandler: ((p: ExportProgress) => void) | null = null;
const dialogOpenMock = vi.fn();

// The sections' own pages are not under test here: each is a stub, so only the dialog's
// frame (its size, the section list and its scrolling) is rendered.
vi.mock("../lib/ipc", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/ipc")>();
  return {
    ...actual,
    isTauri: () => tauriMode,
    appInfo: vi.fn(async () => ({ name: "harnessUI", version: "0.6.5", commit: "", os: "linux", arch: "x86_64" })),
    getSetting: vi.fn(async () => null),
    setSetting: vi.fn(async () => undefined),
    firstRunInfo: vi.fn(async () => ({ catalogDate: null, catalogBuiltIn: true, catalogStale: false })),
    updateState: vi.fn(async () => ({ kind: "idle" })),
    hubTokenStatus: vi.fn(async () => ({ saved: false })),
    hubClearToken: vi.fn(async () => undefined),
    getHfEndpoint: vi.fn(async () => null),
    onUpdateState: vi.fn(async () => () => {}),
    exportAllChats: (...args: unknown[]) => exportAllChatsMock(...args),
    onExportProgress: vi.fn(async (cb: (p: ExportProgress) => void) => {
      progressHandler = cb;
      return () => {
        if (progressHandler === cb) progressHandler = null;
      };
    }),
  };
});
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: (...args: unknown[]) => dialogOpenMock(...args),
  save: vi.fn(async () => null),
}));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn(async () => undefined) }));
vi.mock("./PermissionsSettings", () => ({ PermissionsSettings: () => <p>permissions page</p>, AuditLogView: () => <p>audit page</p> }));
vi.mock("./NetworkContacts", () => ({ NetworkContacts: () => <p>network page</p> }));
vi.mock("./McpSettings", () => ({ McpSettings: () => <p>mcp page</p> }));
vi.mock("./SkillsSettings", () => ({ SkillsSettings: () => <p>skills page</p> }));
vi.mock("./BrowserSettings", () => ({ BrowserSettings: () => <p>browser page</p> }));
vi.mock("./ComputerSettings", () => ({ ComputerSettings: () => <p>computer page</p> }));
vi.mock("./GitSettings", () => ({ GitSettings: () => <p>git page</p> }));
vi.mock("./SearchSettings", () => ({ SearchSettings: () => <p>search page</p> }));
vi.mock("./evals/Benchmarks", () => ({ Benchmarks: () => <p>benchmarks page</p> }));
vi.mock("./evals/ModelCheck", () => ({ ModelCheck: () => <p>model check page</p> }));
vi.mock("./settings/UsageStats", () => ({ UsageStats: () => <p>usage page</p> }));
vi.mock("./settings/LocalModels", () => ({ LocalModels: () => <p>local models page</p> }));
vi.mock("./settings/OtherApps", () => ({ OtherApps: () => <p>other apps page</p> }));
vi.mock("./settings/Reverse", () => ({ Reverse: () => <p>reverse page</p> }));
vi.mock("./settings/Notifications", () => ({ Notifications: () => null }));
vi.mock("./settings/SameCallLimit", () => ({ SameCallLimit: () => null }));
vi.mock("./settings/StudioSettings", () => ({ StudioSettings: () => <p>studio page</p> }));
vi.mock("./settings/LibrarySettings", () => ({ LibrarySettings: () => <p>library page</p> }));
// Voice's page, with a voice's name box open as *Manage voices* opens it.
vi.mock("./settings/VoiceSettings", () => ({
  VoiceSettings: () => (
    <div>
      <p>voice page</p>
      <div data-voice-rename>
        <input aria-label="New name for Mira" />
      </div>
    </div>
  ),
}));

// jsdom has none of what Radix Select measures and captures with.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.setPointerCapture ??= () => {};
Element.prototype.releasePointerCapture ??= () => {};
Element.prototype.scrollIntoView ??= () => {};

const { SettingsDialog } = await import("./SettingsDialog");
const { SETTINGS_GROUPS, SETTINGS_SECTIONS } = await import("./settings/sections");
const { useExportAll } = await import("../lib/chatExport");
const { EXPORT_WORDS, SETTINGS_NAV_WORDS } = await import("../lib/words");

const SECTIONS = SETTINGS_SECTIONS.map((s) => s.label);

const classes = (el: HTMLElement) => el.className.split(/\s+/);

async function open(initialTab = "skills", onOpenChange: (open: boolean) => void = () => undefined) {
  await act(async () => {
    render(<SettingsDialog open onOpenChange={onOpenChange} initialTab={initialTab} />);
  });
  return screen.getByRole("dialog");
}

describe("Settings: the section list stays inside the dialog and scrolls", () => {
  afterEach(() => cleanup());

  // [1.1.0 V5] The Enter on the Settings button, or on a menu's row, can still be held as the dialog
  // opens on its Close.
  it("is not closed by the held key that opened it, only by a press of its own", async () => {
    await open();
    const close = screen.getByRole("button", { name: "Close settings" });
    expect(document.activeElement).toBe(close);
    for (const key of ["Enter", " "]) expect(fireEvent.keyDown(close, { key, repeat: true }), key).toBe(false);
    expect(fireEvent.keyDown(close, { key: "Enter" })).toBe(true);
  });

  it("bounds the dialog to the window's height", async () => {
    const dialog = await open();
    // Tall enough for the dialog at the default window size (1200 x 800). In a shorter
    // window it shrinks, leaving 4.5rem above and below: nothing is drawn past its bottom
    // edge. (The chat's header bar is drawn under every dialog: `#root` is its own stacking
    // layer in styles.css, checked by the settings-pages end-to-end scenario.)
    expect(classes(dialog)).toContain("max-h-[86vh]");
    expect(classes(dialog)).toContain("h-[48rem]");
    expect(classes(dialog)).not.toContain("h-[40rem]");
    expect(classes(dialog)).not.toContain("h-[34rem]");
  });

  // [0.5.0 E1.1] As Models (ModelsDialog.test.tsx): in a window under 28rem high, which only a zoom
  // makes (480 px at 150% is 320), it leaves 1.5rem above and below, not 4.5rem.
  it("leaves 1.5rem above and below in a window under 28rem high (a zoomed one)", async () => {
    const dialog = await open();
    expect(classes(dialog)).toContain("[@media(max-height:28rem)]:max-h-[calc(100vh-3rem)]");
  });

  it("lists every section inside a list that scrolls when the window is short", async () => {
    const dialog = await open();
    const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
    expect(within(list).getAllByRole("tab").map((t) => t.textContent)).toEqual(SECTIONS);
    // [0.6.0 B15.1] With four group headings and the search box above, the list scrolls at 1200x800
    // too, and keeps min-h-0 overflow-y-auto so every section stays reachable.
    expect(classes(list)).toContain("min-h-0");
    expect(classes(list)).toContain("overflow-y-auto");
    expect(classes(list)).toContain("gap-0.5");
    // Wide enough that "Reverse engineering" fits on one line with its icon in most fonts.
    expect(classes(list)).toContain("w-56");
    expect(classes(list)).not.toContain("w-44");
    // The column div holds the search box and list, and its parent row is the part that shrinks.
    const col = list.parentElement as HTMLElement;
    expect(classes(col)).toEqual(expect.arrayContaining(["flex", "min-h-0", "flex-col"]));
    const row = col.parentElement as HTMLElement;
    expect(classes(row)).toEqual(expect.arrayContaining(["flex", "min-h-0", "flex-1"]));
  });

  it("shows the four headings, hidden from screen readers", async () => {
    const dialog = await open();
    const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
    for (const g of SETTINGS_GROUPS) {
      const heading = list.querySelector(`[data-settings-group="${g.id}"]`) as HTMLElement;
      expect(heading).toBeTruthy();
      expect(heading.textContent).toBe(g.label);
      expect(heading.getAttribute("aria-hidden")).toBe("true");
    }
  });

  it("keeps every tab name", async () => {
    const dialog = await open();
    const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
    expect(within(list).getAllByRole("tab").map((t) => t.textContent)).toEqual(SETTINGS_SECTIONS.map((s) => s.label));
  });

  it("opens on Studio's page, after Hugging Face", async () => {
    const dialog = await open("studio");
    expect(within(dialog).getByRole("tab", { name: "Studio" }).getAttribute("aria-selected")).toBe("true");
    expect(within(dialog).getByText("studio page")).toBeTruthy();
    const labels = SETTINGS_SECTIONS.map((s) => s.label);
    expect(labels.indexOf("Studio")).toBe(labels.indexOf("Hugging Face") + 1);
  });

  it("closes when a page opens Studio (Settings → Studio's Get models)", async () => {
    const onOpenChange = vi.fn();
    await open("studio", onOpenChange);
    await act(async () => {
      window.dispatchEvent(new CustomEvent("app:open-studio", { detail: "local" }));
    });
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("opens on Voice's page, after Studio", async () => {
    const dialog = await open("voice");
    expect(within(dialog).getByRole("tab", { name: "Voice" }).getAttribute("aria-selected")).toBe("true");
    expect(within(dialog).getByText("voice page")).toBeTruthy();
    const labels = SETTINGS_SECTIONS.map((s) => s.label);
    expect(labels.indexOf("Voice")).toBe(labels.indexOf("Studio") + 1);
  });

  it("Escape in a voice's name box on Voice's page leaves Settings open; elsewhere it closes Settings", async () => {
    const onOpenChange = vi.fn();
    const dialog = await open("voice", onOpenChange);
    await act(async () => {
      fireEvent.keyDown(within(dialog).getByRole("textbox", { name: "New name for Mira" }), { key: "Escape" });
    });
    expect(onOpenChange).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.keyDown(within(dialog).getByRole("tab", { name: "Voice" }), { key: "Escape" });
    });
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("opens on the last section, which is reachable in the list", async () => {
    const dialog = await open("diagnostics");
    const last = within(dialog).getByRole("tab", { name: "Diagnostics" });
    expect(last.getAttribute("aria-selected")).toBe("true");
    expect(within(dialog).getByText("benchmarks page")).toBeTruthy();
  });

  it("filters the tabs as you type", async () => {
    const dialog = await open("general");
    const search = within(dialog).getByRole("searchbox", { name: SETTINGS_NAV_WORDS.search });
    fireEvent.change(search, { target: { value: "microphone" } });
    const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
    expect(within(list).getAllByRole("tab").map((t) => t.textContent)).toEqual(["Voice"]);
  });

  it("hides a heading with no match left", async () => {
    const dialog = await open("general");
    const search = within(dialog).getByRole("searchbox", { name: SETTINGS_NAV_WORDS.search });
    fireEvent.change(search, { target: { value: "microphone" } });
    const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
    expect(list.querySelector('[data-settings-group="models"]')).toBeTruthy();
    expect(list.querySelector('[data-settings-group="basics"]')).toBeNull();
    expect(list.querySelector('[data-settings-group="agent"]')).toBeNull();
    expect(list.querySelector('[data-settings-group="advanced"]')).toBeNull();
  });

  it("opens the first match on Enter", async () => {
    const dialog = await open("general");
    const search = within(dialog).getByRole("searchbox", { name: SETTINGS_NAV_WORDS.search });
    fireEvent.change(search, { target: { value: "microphone" } });
    fireEvent.keyDown(search, { key: "Enter" });
    expect(within(dialog).getByText("voice page")).toBeTruthy();
    expect(within(dialog).getByRole("tab", { name: "Voice" }).getAttribute("aria-selected")).toBe("true");
  });

  it("says when nothing matches", async () => {
    const dialog = await open("general");
    const search = within(dialog).getByRole("searchbox", { name: SETTINGS_NAV_WORDS.search });
    fireEvent.change(search, { target: { value: "zzznomatch" } });
    const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
    expect(within(list).queryAllByRole("tab")).toHaveLength(0);
    const status = within(dialog).getByRole("status");
    expect(status.textContent).toBe(SETTINGS_NAV_WORDS.noMatch("zzznomatch"));
    expect(list.contains(status)).toBe(false);
  });

  it("clears the search with Escape and stays open", async () => {
    const onOpenChange = vi.fn();
    const dialog = await open("general", onOpenChange);
    const search = within(dialog).getByRole("searchbox", { name: SETTINGS_NAV_WORDS.search }) as HTMLInputElement;
    fireEvent.change(search, { target: { value: "micro" } });
    await act(async () => {
      fireEvent.keyDown(search, { key: "Escape" });
    });
    expect(search.value).toBe("");
    expect(onOpenChange).not.toHaveBeenCalled();
    // Second Escape closes the dialog.
    await act(async () => {
      fireEvent.keyDown(search, { key: "Escape" });
    });
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("offers a section drop-down for a small window", async () => {
    const dialog = await open("general");
    const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
    const pickerWrap = dialog.querySelector("[data-settings-picker]") as HTMLElement;
    const col = list.parentElement as HTMLElement;
    const search = within(dialog).getByRole("searchbox", { name: SETTINGS_NAV_WORDS.search });
    expect(classes(pickerWrap)).toContain("min-[800px]:hidden");
    expect(classes(list)).toContain("max-[800px]:hidden");
    expect(classes(col).some((c) => c.endsWith(":hidden"))).toBe(false);
    expect(classes(search).some((c) => c.endsWith(":hidden"))).toBe(false);

    const combo = within(pickerWrap).getByRole("combobox", { name: SETTINGS_NAV_WORDS.sectionPicker });
    fireEvent.pointerDown(combo, { button: 0, ctrlKey: false, pointerType: "mouse" });
    fireEvent.click(screen.getByRole("option", { name: "Voice" }));
    expect(within(dialog).getByText("voice page")).toBeTruthy();
  });

  it("searches in a small window too", async () => {
    const dialog = await open("general");
    const search = within(dialog).getByRole("searchbox", { name: SETTINGS_NAV_WORDS.search });
    fireEvent.change(search, { target: { value: "microphone" } });
    const combo = within(dialog).getByRole("combobox", { name: SETTINGS_NAV_WORDS.sectionPicker });
    fireEvent.pointerDown(combo, { button: 0, ctrlKey: false, pointerType: "mouse" });
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["Voice"]);
    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(search, { key: "Enter" });
    expect(within(dialog).getByText("voice page")).toBeTruthy();
  });

  it("lets the dialog use nearly the whole height in a small window", async () => {
    const dialog = await open("general");
    const c = classes(dialog);
    expect(c).toContain("max-[800px]:h-[calc(100vh-1.5rem)]");
    expect(c).toContain("max-[800px]:max-h-[calc(100vh-1.5rem)]");
    expect(c).toContain("[@media(max-height:559px)]:h-[calc(100vh-1.5rem)]");
    expect(c).toContain("[@media(max-height:559px)]:max-h-[calc(100vh-1.5rem)]");
  });
});

// jsdom does no layout: a short window is drawn here by hand. The list sits 49 px down the
// dialog and shows 200 px; each row is 32 px tall, 34 px apart, after the list's 12 px padding.
const LIST_TOP = 49;
const SHOWN = 200;
const ROW = 32;
const rowTop = (i: number) => 12 + i * 34;

function layout(el: HTMLElement) {
  const role = el.getAttribute("role");
  if (role === "tab") {
    const list = el.closest('[role="tablist"]');
    const tabs = list ? [...list.querySelectorAll('[role="tab"]')] : [];
    const i = tabs.indexOf(el);
    return { offsetTop: LIST_TOP + rowTop(i), offsetHeight: ROW, clientHeight: ROW };
  }
  if (role === "tablist") return { offsetTop: LIST_TOP, offsetHeight: SHOWN, clientHeight: SHOWN };
  return { offsetTop: 0, offsetHeight: 0, clientHeight: 0 };
}

describe("Settings: opening on a section shows its row in the list", () => {
  const props = ["offsetTop", "offsetHeight", "clientHeight"] as const;
  const saved = props.map((p) => [p, Object.getOwnPropertyDescriptor(HTMLElement.prototype, p)] as const);
  beforeEach(() => {
    for (const p of props) {
      Object.defineProperty(HTMLElement.prototype, p, {
        configurable: true,
        get(this: HTMLElement) {
          return layout(this)[p];
        },
      });
    }
  });
  afterEach(() => {
    cleanup();
    for (const [p, d] of saved) {
      if (d) Object.defineProperty(HTMLElement.prototype, p, d);
      else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[p];
    }
  });

  function shown(list: HTMLElement, name: string) {
    const i = SECTIONS.indexOf(name);
    return list.scrollTop <= rowTop(i) && rowTop(i) + ROW <= list.scrollTop + SHOWN;
  }

  it.each(["Diagnostics", "Audit log", "Permissions", "Browser"])(
    "scrolls %s into view when the dialog opens on it in a short window",
    async (name) => {
      const value = { Diagnostics: "diagnostics", "Audit log": "audit", Permissions: "permissions", Browser: "browser" }[name];
      const dialog = await open(value);
      const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
      expect(within(list).getByRole("tab", { name }).getAttribute("aria-selected")).toBe("true");
      expect(shown(list, name)).toBe(true);
    },
  );

  it("leaves the list at the top when the chosen section is already in view", async () => {
    const dialog = await open("general");
    const list = within(dialog).getByRole("tablist", { name: "Settings sections" });
    expect(list.scrollTop).toBe(0);
    expect(shown(list, "General")).toBe(true);
  });

  it("General → Text size keeps the choice and sets the root size (0.5.0 E1.2 / B16.3)", async () => {
    window.localStorage.removeItem("textSize");
    document.documentElement.style.fontSize = "";
    try {
      const dialog = await open("general");
      const group = within(dialog).getByRole("group", { name: "Text size" });
      expect(within(group).getByRole("button", { name: "100%" }).getAttribute("aria-pressed")).toBe("true");
      fireEvent.click(within(group).getByRole("button", { name: "125%" }));
      expect(within(group).getByRole("button", { name: "125%" }).getAttribute("aria-pressed")).toBe("true");
      expect(document.documentElement.style.fontSize).toBe("125%");
      expect(window.localStorage.getItem("textSize")).toBe("125");
    } finally {
      window.localStorage.removeItem("textSize");
      document.documentElement.style.fontSize = "";
    }
  });

  it("draws the theme, text size, and steps per turn as chips (0.6.5 B16.3)", async () => {
    tauriMode = true;
    try {
      const dialog = await open("general");
      const theme = within(dialog).getByRole("group", { name: "Theme" });
      const themeButtons = within(theme).getAllByRole("button");
      expect(themeButtons).toHaveLength(3);
      expect(themeButtons.filter((b) => b.getAttribute("aria-pressed") === "true")).toHaveLength(1);
      const steps = within(dialog).getByRole("group", { name: "Steps per turn" });
      expect(within(steps).getAllByRole("button")).toHaveLength(4);
    } finally {
      tauriMode = false;
    }
  });

  it("has Usage and speed on Diagnostics, beside the checks (1.1.0 V3)", async () => {
    const dialog = await open("diagnostics");
    const page = dialog.querySelector<HTMLElement>('[data-settings-page="diagnostics"]')!;
    expect(within(page).getByText("usage page")).toBeTruthy();
    expect(within(page).getByRole("button", { name: "Run backend check" })).toBeTruthy();
    expect(within(page).getByText("benchmarks page")).toBeTruthy();
  });

  it("starts every page with its title and one sentence (0.6.5 B16.2)", async () => {
    for (const s of SETTINGS_SECTIONS) {
      const dialog = await open(s.value);
      const page = dialog.querySelector<HTMLElement>(`[data-settings-page="${s.value}"]`);
      expect(page, s.value).not.toBeNull();
      const header = page!.querySelector("header");
      expect(header?.querySelector("h2")?.textContent).toBe(s.label);
      expect(header?.querySelector("p")?.textContent?.trim().length).toBeGreaterThan(0);
      cleanup();
    }
  });
});

describe("[0.5.0 C2.2] General → Your chats and data", () => {
  beforeEach(() => {
    tauriMode = true;
    exportAllChatsMock.mockReset();
    dialogOpenMock.mockReset();
    progressHandler = null;
    useExportAll.setState({ running: false, progress: null, report: null, error: null });
  });

  afterEach(() => {
    tauriMode = false;
    cleanup();
    useExportAll.setState({ running: false, progress: null, report: null, error: null });
  });

  it("exports all chats into the chosen folder and says how many", async () => {
    dialogOpenMock.mockResolvedValue("/home/me/Documents");
    exportAllChatsMock.mockResolvedValue({
      folder: "/home/me/Documents/harnessUI chats 2026-12-15",
      saved: 40,
      failed: [],
    });

    await open("general");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.exportAll }));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.chooseFolder }));
    });

    expect(dialogOpenMock).toHaveBeenCalledWith({ directory: true, multiple: false });
    expect(exportAllChatsMock).toHaveBeenCalledWith(
      "markdown",
      { attachments: true, reasoning: false, tools: false },
      expect.objectContaining({ allFolder: EXPORT_WORDS.file.allFolder }),
      "/home/me/Documents",
    );
    expect(await screen.findByText("Saved 40 chats to /home/me/Documents/harnessUI chats 2026-12-15.")).toBeTruthy();
  });

  it("names a chat that could not be exported", async () => {
    dialogOpenMock.mockResolvedValue("/home/me/Documents");
    exportAllChatsMock.mockResolvedValue({
      folder: "/home/me/Documents/harnessUI chats 2026-12-15",
      saved: 39,
      failed: [{ chatId: 7, title: "Trip plans" }],
    });

    await open("general");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.exportAll }));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.chooseFolder }));
    });

    expect(await screen.findByText("Saved 39 chats to /home/me/Documents/harnessUI chats 2026-12-15.")).toBeTruthy();
    expect(screen.getByText("These could not be saved: Trip plans.")).toBeTruthy();
  });

  it("shows the progress while all chats are exported", async () => {
    dialogOpenMock.mockResolvedValue("/home/me/Documents");
    let resolveExport!: (v: unknown) => void;
    exportAllChatsMock.mockReturnValue(
      new Promise((resolve) => {
        resolveExport = resolve;
      }),
    );

    await open("general");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.exportAll }));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.chooseFolder }));
    });

    await act(async () => {
      progressHandler?.({ done: 12, total: 40 });
    });

    expect(await screen.findByText("Saving chats: 12 of 40")).toBeTruthy();
    expect((screen.getByRole("button", { name: EXPORT_WORDS.exportAll }) as HTMLButtonElement).disabled).toBe(true);

    await act(async () => {
      resolveExport({ folder: "/home/me/Documents/harnessUI chats 2026-12-15", saved: 40, failed: [] });
    });
    expect(await screen.findByText("Saved 40 chats to /home/me/Documents/harnessUI chats 2026-12-15.")).toBeTruthy();
  });

  it("shows the running export or its result again when Settings is reopened", async () => {
    useExportAll.setState({
      running: true,
      progress: { done: 30, total: 40 },
      report: null,
      error: null,
    });
    const { rerender } = render(<SettingsDialog open onOpenChange={() => {}} initialTab="general" />);
    expect(screen.getByText("Saving chats: 30 of 40")).toBeTruthy();

    // Close and reopen while still running.
    rerender(<SettingsDialog open={false} onOpenChange={() => {}} initialTab="general" />);
    rerender(<SettingsDialog open onOpenChange={() => {}} initialTab="general" />);
    expect(screen.getByText("Saving chats: 30 of 40")).toBeTruthy();

    // Finish, close and reopen: shows saved line and failed titles.
    await act(async () => {
      useExportAll.setState({
        running: false,
        progress: null,
        report: {
          folder: "/home/me/Documents/harnessUI chats 2026-12-15",
          saved: 39,
          failed: [{ chatId: 7, title: "Trip plans" }],
        },
        error: null,
      });
    });
    rerender(<SettingsDialog open={false} onOpenChange={() => {}} initialTab="general" />);
    rerender(<SettingsDialog open onOpenChange={() => {}} initialTab="general" />);
    expect(screen.getByText("Saved 39 chats to /home/me/Documents/harnessUI chats 2026-12-15.")).toBeTruthy();
    expect(screen.getByText("These could not be saved: Trip plans.")).toBeTruthy();
  });

  it("General has Back up my data and Restore from a backup", async () => {
    await open("general");
    expect(screen.getByRole("button", { name: EXPORT_WORDS.backup })).toBeTruthy();
    expect(screen.getByRole("button", { name: EXPORT_WORDS.restore })).toBeTruthy();
  });
});

describe("Settings: links that open another page, or leave Settings", () => {
  afterEach(() => cleanup());
  const link = (name: string, detail?: string) =>
    act(async () => {
      window.dispatchEvent(new CustomEvent(name, { detail }));
    });

  it("a link to the page Settings was opened on shows it again, with the whole list", async () => {
    const dialog = await open("library");
    await act(async () => {
      fireEvent.change(within(dialog).getByRole("searchbox"), { target: { value: "voice" } });
    });
    await act(async () => {
      fireEvent.mouseDown(within(dialog).getByRole("tab", { name: "Voice" }), { button: 0 });
    });
    expect(screen.getByText("voice page")).toBeTruthy();
    // The app asks for the page it already has: nothing changes in `initialTab`.
    await link("app:open-settings", "library");
    expect(screen.getByText("library page")).toBeTruthy();
    expect(screen.queryByText("voice page")).toBeNull();
    expect(within(dialog).getAllByRole("tab")).toHaveLength(SECTIONS.length);
  });

  it("closes when a page opens Voice, so the views read their settings again", async () => {
    const onOpenChange = vi.fn();
    await open("voice", onOpenChange);
    await link("app:open-voice");
    expect(onOpenChange).toHaveBeenCalledTimes(1);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("opens again with the whole list after a link closed it", async () => {
    let shown = true;
    const change = (next: boolean) => {
      shown = next;
    };
    const view = render(<SettingsDialog open onOpenChange={change} initialTab="library" />);
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "studio" } });
    expect(screen.getAllByRole("tab").length).toBeLessThan(SECTIONS.length);
    await link("app:open-studio");
    expect(shown).toBe(false);
    await act(async () => view.rerender(<SettingsDialog open={false} onOpenChange={change} initialTab="library" />));
    await act(async () => view.rerender(<SettingsDialog open onOpenChange={change} initialTab="library" />));
    expect((screen.getByRole("searchbox") as HTMLInputElement).value).toBe("");
    expect(screen.getAllByRole("tab")).toHaveLength(SECTIONS.length);
  });

  it("says so when the Hugging Face token could not be removed, and keeps saying it is saved", async () => {
    const ipc = await import("../lib/ipc");
    vi.mocked(ipc.hubTokenStatus).mockResolvedValue({ saved: true } as never);
    vi.mocked(ipc.hubClearToken).mockRejectedValueOnce({
      code: "keychain",
      message: "The token could not be removed from the system keychain.",
      nextStep: "Unlock the keychain and try again.",
      details: "",
    });
    await open("huggingface");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    });
    expect(screen.getByRole("alert").textContent).toContain("The token could not be removed from the system keychain.");
    expect(screen.getByText("A token is saved.")).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    });
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByText("A token is saved.")).toBeNull();
  });
});
