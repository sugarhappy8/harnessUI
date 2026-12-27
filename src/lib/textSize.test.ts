import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { applyTextSize, loadTextSize, TEXT_SIZES } from "./textSize";

describe("textSize (0.5.0 E1.2)", () => {
  beforeEach(() => {
    window.localStorage.removeItem("textSize");
    document.documentElement.style.fontSize = "";
  });

  afterEach(() => {
    vi.restoreAllMocks();
    window.localStorage.removeItem("textSize");
    document.documentElement.style.fontSize = "";
  });

  it("offers 90%, 100%, 110%, 125% and 150%, defaulting to 100%", () => {
    expect(TEXT_SIZES).toEqual([90, 100, 110, 125, 150]);
    expect(loadTextSize()).toBe(100);
  });

  it("persists the choice in localStorage and sets documentElement.style.fontSize", () => {
    applyTextSize(125);
    expect(document.documentElement.style.fontSize).toBe("125%");
    expect(window.localStorage.getItem("textSize")).toBe("125");
    expect(loadTextSize()).toBe(125);

    applyTextSize(90);
    expect(document.documentElement.style.fontSize).toBe("90%");
    expect(loadTextSize()).toBe(90);
  });

  it("has the window measured again: the room is counted in rem", () => {
    const measured = vi.fn(() => document.documentElement.style.fontSize);
    window.addEventListener("resize", measured);
    applyTextSize(125);
    window.removeEventListener("resize", measured);
    expect(measured).toHaveReturnedWith("125%");
  });

  it("ignores unknown stored values and handles unavailable storage", () => {
    window.localStorage.setItem("textSize", "250");
    expect(loadTextSize()).toBe(100);
    window.localStorage.setItem("textSize", "abc");
    expect(loadTextSize()).toBe(100);

    const proto = Object.getPrototypeOf(window.localStorage) as Storage;
    vi.spyOn(proto, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(loadTextSize()).toBe(100);
    vi.restoreAllMocks();

    vi.spyOn(proto, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });
    applyTextSize(150);
    expect(document.documentElement.style.fontSize).toBe("150%");
  });

  it("public/theme-boot.js keeps Object.freeze first and applies saved textSize before first paint", () => {
    const boot = readFileSync(resolve(__dirname, "../../public/theme-boot.js"), "utf8");
    expect(boot.startsWith("Object.freeze(Object.prototype);")).toBe(true);
    expect(boot).toContain('localStorage.getItem("textSize")');
    expect(boot).toContain("document.documentElement.style.fontSize");
  });
});
