// [0.5.0 B20.3] Keys written the way this computer writes them (⌘ on a Mac, Ctrl elsewhere), and
// the one Mac check the whole app asks.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { shortcut, shortcutKeys } from "./shortcut";

function setPlatform(value: string) {
  Object.defineProperty(navigator, "platform", { value, configurable: true });
}

afterEach(() => {
  // The own property shadows jsdom's getter; removing it brings that back.
  delete (navigator as { platform?: string }).platform;
  vi.resetModules();
});

describe("shortcut()", () => {
  it("writes keys the Mac way", () => {
    expect(shortcut("Mod+B", true)).toBe("⌘B");
    expect(shortcut("Mod+Shift+Space", true)).toBe("⌘⇧Space");
    expect(shortcut("Mod+Alt+K", true)).toBe("⌘⌥K");
    expect(shortcutKeys("Mod+Enter", true)).toEqual(["⌘", "Enter"]);
    expect(shortcutKeys("Mod+Shift+Space", true)).toEqual(["⌘", "⇧", "Space"]);
  });

  it("writes keys the Windows way", () => {
    expect(shortcut("Mod+B", false)).toBe("Ctrl+B");
    expect(shortcut("Mod+Shift+Space", false)).toBe("Ctrl+Shift+Space");
    expect(shortcut("Mod+Alt+K", false)).toBe("Ctrl+Alt+K");
    expect(shortcutKeys("Mod+Enter", false)).toEqual(["Ctrl", "Enter"]);
  });

  it("leaves a key that is not a modifier as it is written, on either computer", () => {
    for (const mac of [true, false]) {
      expect(shortcut("Enter", mac)).toBe("Enter");
      expect(shortcut("Esc", mac)).toBe("Esc");
      expect(shortcutKeys("Del", mac)).toEqual(["Del"]);
      // Alternatives written as one key cap stay one: they are not a chord.
      expect(shortcutKeys("← →", mac)).toEqual(["← →"]);
    }
  });

  it("reads a comma, a slash and the plus key as keys, not as separators", () => {
    expect(shortcut("Mod+,", false)).toBe("Ctrl+,");
    expect(shortcut("Mod+,", true)).toBe("⌘,");
    expect(shortcut("Mod+/", true)).toBe("⌘/");
    expect(shortcutKeys("Mod++", false)).toEqual(["Ctrl", "+"]);
    expect(shortcut("Mod++", true)).toBe("⌘+");
  });
});

describe("the one Mac check", () => {
  it("is asked of the computer when the app starts, and the key writers follow it", async () => {
    setPlatform("MacIntel");
    vi.resetModules();
    const mac = await import("./shortcut");
    expect(mac.isMac).toBe(true);
    expect(mac.shortcut("Mod+K")).toBe("⌘K");
    expect(mac.shortcutKeys("Mod+K")).toEqual(["⌘", "K"]);

    setPlatform("Win32");
    vi.resetModules();
    const windows = await import("./shortcut");
    expect(windows.isMac).toBe(false);
    expect(windows.shortcut("Mod+K")).toBe("Ctrl+K");
    expect(windows.shortcutKeys("Mod+K")).toEqual(["Ctrl", "K"]);
  });

  it("can be asked again where a screen must follow the platform it is shown on", async () => {
    setPlatform("Linux x86_64");
    vi.resetModules();
    const m = await import("./shortcut");
    expect(m.isMacNow()).toBe(false);
    setPlatform("MacIntel");
    expect(m.isMacNow()).toBe(true);
    // The value read at the start does not move.
    expect(m.isMac).toBe(false);
  });

  it("is the only place in the app that reads navigator.platform", () => {
    const root = resolve(__dirname, "..");
    const found: string[] = [];
    const walk = (dir: string) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const path = join(dir, entry.name);
        if (entry.isDirectory()) walk(path);
        else if (/\.tsx?$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name) && readFileSync(path, "utf8").includes("navigator.platform"))
          found.push(relative(root, path).split("\\").join("/"));
      }
    };
    walk(root);
    expect(found).toEqual(["lib/shortcut.ts"]);
  });
});
