import { describe, expect, it } from "vitest";
import {
  BOX_CHIP,
  BOX_CHIP_ICON,
  BOX_CHIP_WORD,
  BOX_HINT,
  BOX_HINT_END,
  BOX_HINT_START,
  CHAT_COLUMN,
} from "./chatStyles";

describe("chatStyles (0.5.0 B12, B4)", () => {
  it("B12: CHAT_COLUMN is a whole Tailwind literal max-w-[45rem]", () => {
    expect(CHAT_COLUMN).toBe("max-w-[45rem]");
  });

  it("B4.1: BOX_CHIP keeps a circle under 44rem and expands with its word from 44rem", () => {
    const chipTokens = BOX_CHIP.split(/\s+/);
    expect(chipTokens).toContain("w-8");
    expect(chipTokens).toContain("justify-center");
    expect(chipTokens).toContain("@min-[44rem]/box:w-auto");
    expect(chipTokens).not.toContain("px-0");

    expect(BOX_CHIP_WORD.split(/\s+/)).toEqual(["hidden", "@min-[44rem]/box:inline"]);

    const iconTokens = BOX_CHIP_ICON.split(/\s+/);
    expect(iconTokens).toContain("contents");
    expect(iconTokens).toContain("@min-[44rem]/box:grid");
    expect(iconTokens).toContain("@min-[44rem]/box:size-4");
    expect(iconTokens).toContain("@min-[44rem]/box:shrink-0");
    expect(iconTokens).toContain("@min-[44rem]/box:place-items-center");
  });

  it("B4.3: BOX_HINT wraps below 36rem and stays one line from 36rem with a non-shrinking end", () => {
    const hintTokens = BOX_HINT.split(/\s+/);
    expect(hintTokens).toContain("text-center");
    expect(hintTokens).toContain("text-balance");
    expect(hintTokens).toContain("@min-[36rem]/box:flex");
    expect(hintTokens).toContain("@min-[36rem]/box:justify-center");
    expect(hintTokens).toContain("@min-[36rem]/box:whitespace-nowrap");

    expect(BOX_HINT_START.split(/\s+/)).toEqual(["min-w-0", "@min-[36rem]/box:truncate"]);
    expect(BOX_HINT_END.split(/\s+/)).toContain("@min-[36rem]/box:shrink-0");
  });
});
