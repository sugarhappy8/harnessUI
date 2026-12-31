// [0.6.0 B15.1, B15.2] Tests for Settings section ordering, grouping, and keyword search.
import { describe, expect, it } from "vitest";
import { matchSections, SETTINGS_GROUPS, SETTINGS_SECTIONS } from "./sections";

describe("settings sections (0.6.0 B15)", () => {
  it("lists every page once, in its group, in order", () => {
    const values = SETTINGS_SECTIONS.map((s) => s.value);
    expect(new Set(values).size).toBe(values.length);
    const groupOrder = SETTINGS_GROUPS.map((g) => g.id);
    expect(groupOrder).toEqual(["basics", "models", "agent", "advanced"]);
    let lastIdx = -1;
    for (const s of SETTINGS_SECTIONS) {
      const idx = groupOrder.indexOf(s.group);
      expect(idx).toBeGreaterThanOrEqual(lastIdx);
      lastIdx = idx;
    }
    expect(values[0]).toBe("general");
    expect(values[values.length - 1]).toBe("diagnostics");
    expect(values.indexOf("library")).toBe(values.indexOf("search") + 1);
    expect(values.indexOf("myComputers")).toBe(values.indexOf("endpoints") + 1);
    expect(values.indexOf("network")).toBe(values.indexOf("audit") + 1);
  });

  it("finds the pages the plan names", () => {
    expect(matchSections("microphone")).toEqual(["voice"]);
    expect(matchSections("hotkey")).toEqual(["permissions"]);
    expect(matchSections("dark")).toEqual(["general"]);
    expect(matchSections("notifications")).toEqual(["general"]);
    expect(matchSections("contacted")).toEqual(["network"]);
    expect(matchSections("privacy")).toEqual(["network"]);
    expect(matchSections("pair")).toEqual(["myComputers"]);
    expect(matchSections("MacBook")).toEqual(["myComputers"]);
    expect(matchSections("split")).toEqual(["myComputers"]);
    expect(matchSections("firewall")).toEqual(["myComputers"]);
    expect(matchSections("pdf")).toEqual(["library"]);
    const tokenMatches = matchSections("token");
    expect(tokenMatches).toEqual(expect.arrayContaining(["runtime", "endpoints", "huggingface"]));
  });

  it("finds Usage and speed on Diagnostics (1.1.0 V3)", () => {
    expect(matchSections("usage")).toEqual(["diagnostics"]);
    expect(matchSections("tokens per")).toEqual(["diagnostics"]);
    expect(matchSections("speed")).toEqual(["diagnostics"]);
    expect(matchSections("statistics")).toEqual(["diagnostics"]);
  });

  it("returns every page for an empty query and none for nonsense", () => {
    expect(matchSections("")).toEqual(SETTINGS_SECTIONS.map((s) => s.value));
    expect(matchSections("   ")).toEqual(SETTINGS_SECTIONS.map((s) => s.value));
    expect(matchSections("zzzxxyyqqnotasetting")).toEqual([]);
  });
});
