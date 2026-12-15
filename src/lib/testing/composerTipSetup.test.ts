import { describe, expect, it } from "vitest";
import { COMPOSER_TIP_KEY } from "../../components/ComposerTip";

describe("composerTipSetup (0.5.0 B4.2)", () => {
  it("marks the tip seen before each test", () => {
    expect(window.localStorage.getItem(COMPOSER_TIP_KEY)).toBe("1");
  });
});
