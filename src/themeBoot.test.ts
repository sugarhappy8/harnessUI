import { afterEach, describe, expect, it, vi } from "vitest";
import { applyTheme } from "./lib/theme";

// public/theme-boot.js (R3-27): a classic script in index.html's <head> that sets the theme
// chosen in the app on <html> before the first paint, so the startup animation and the app's
// first frame are in the chosen colours, not the system's. It is run here as the page runs it,
// once per test (a new address each time, so it is not taken from the module cache).
let runs = 0;
async function boot() {
  runs += 1;
  await import(/* @vite-ignore */ `../public/theme-boot.js?run=${runs}`);
}

const root = document.documentElement;

afterEach(() => {
  vi.restoreAllMocks();
  root.removeAttribute("data-theme");
  window.localStorage.clear();
});

describe("the theme set before the first paint", () => {
  it.each(["dark", "light"])("sets %s when it was chosen in the app, under the app's own key", async (choice) => {
    // Chosen in Settings: the app keeps it where the boot script reads it.
    applyTheme(choice as "dark" | "light");
    root.removeAttribute("data-theme");
    await boot();
    expect(root.getAttribute("data-theme")).toBe(choice);
  });

  it.each([["system"], [null], ["purple"]])("leaves the system's colours for %j", async (stored) => {
    if (stored !== null) window.localStorage.setItem("theme", stored);
    await boot();
    expect(root.hasAttribute("data-theme")).toBe(false);
  });

  it("leaves the system's colours, and throws nothing, when storage cannot be read", async () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    await boot();
    expect(root.hasAttribute("data-theme")).toBe(false);
  });
});
