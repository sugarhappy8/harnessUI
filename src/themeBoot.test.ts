import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { createContext, runInContext } from "node:vm";
import { afterEach, describe, expect, it, vi } from "vitest";
import { applyTheme } from "./lib/theme";

// public/theme-boot.js (R3-27): a classic script in index.html's <head> that sets the theme
// chosen in the app on <html> before the first paint, so the startup animation and the app's
// first frame are in the chosen colours, not the system's. It runs first in the page, before the
// app's module, so it also freezes Object.prototype first, as the module's first import does.
//
// It is run here as the page runs it: a classic script, in a realm of its own (so the freeze is
// the page's, not the test's), with this window's storage and document.
const source = readFileSync(resolve(__dirname, "../public/theme-boot.js"), "utf8");

function page() {
  return createContext({ window, document });
}

function boot(realm = page()) {
  runInContext(source, realm, { filename: "theme-boot.js" });
  return realm;
}

const frozen = (realm: object) => runInContext("Object.isFrozen(Object.prototype)", realm) as boolean;

const root = document.documentElement;

afterEach(() => {
  vi.restoreAllMocks();
  root.removeAttribute("data-theme");
  window.localStorage.clear();
});

describe("the theme set before the first paint", () => {
  it.each(["dark", "light"])("sets %s when it was chosen in the app, under the app's own key", (choice) => {
    // Chosen in Settings: the app keeps it where the boot script reads it.
    applyTheme(choice as "dark" | "light");
    root.removeAttribute("data-theme");
    boot();
    expect(root.getAttribute("data-theme")).toBe(choice);
  });

  it.each([["system"], [null], ["purple"]])("leaves the system's colours for %j", (stored) => {
    if (stored !== null) window.localStorage.setItem("theme", stored);
    boot();
    expect(root.hasAttribute("data-theme")).toBe(false);
  });

  it("leaves the system's colours, and throws nothing, when storage cannot be read", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(() => boot()).not.toThrow();
    expect(root.hasAttribute("data-theme")).toBe(false);
  });

  // It runs before the app's module, whose first import freezes Object.prototype
  // (src/lib/freeze.ts): nothing in the page may run before that freeze, so it freezes first.
  it("freezes the page's Object.prototype before it reads anything, and still sets the theme", () => {
    const realm = page();
    let frozenWhenRead: boolean | undefined;
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      frozenWhenRead = frozen(realm);
      return "dark";
    });
    boot(realm);
    expect(frozenWhenRead).toBe(true);
    expect(frozen(realm)).toBe(true);
    expect(root.getAttribute("data-theme")).toBe("dark");
    // The realm is the page's own: the test's objects are untouched.
    expect(Object.isFrozen(Object.prototype)).toBe(false);
  });
});
