import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { useWindowAppearance } from "./useWindowAppearance";

function Probe() {
  useWindowAppearance();
  return null;
}

describe("useWindowAppearance", () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
    document.documentElement.style.fontSize = "";
  });

  afterEach(() => {
    cleanup();
  });

  it("applies theme and text size on mount and reacts to storage events", () => {
    window.localStorage.setItem("theme", "dark");
    window.localStorage.setItem("textSize", "125");
    render(<Probe />);
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    expect(document.documentElement.style.fontSize).toBe("125%");

    act(() => {
      window.localStorage.setItem("theme", "light");
      window.dispatchEvent(new StorageEvent("storage", { key: "theme", newValue: "light" }));
    });
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");

    act(() => {
      window.localStorage.setItem("textSize", "150");
      window.dispatchEvent(new StorageEvent("storage", { key: "textSize", newValue: "150" }));
    });
    expect(document.documentElement.style.fontSize).toBe("150%");
  });
});
