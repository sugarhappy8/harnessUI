import { describe, expect, it } from "vitest";
import { APPROVAL_CHOICES, TOOL_CARD, TOOL_NAMES, toolLook } from "./words";

/** No identifier on screen: no snake_case, no lower-case backend name, no exclamation mark. */
function plain(text: string) {
  expect(text.trim().length).toBeGreaterThan(0);
  expect(text).not.toMatch(/_/);
  expect(text).not.toMatch(/\b(vulkan|cuda|rocm|metal|cpu|gpu)\b/);
  expect(text).not.toMatch(/!/);
}

describe("tool names and approval words (0.4.0 A2)", () => {
  it("names a built-in tool in plain words, and an MCP tool by its title or its raw name", () => {
    expect(toolLook("read_file")).toEqual({ kind: "files", name: "Read a file" });
    expect(toolLook("run_command", "Ignored")).toEqual({ kind: "terminal", name: "Run a command" });
    expect(toolLook("gh__create_issue", "Create an issue")).toEqual({ kind: "mcp", name: "Create an issue" });
    expect(toolLook("gh__create_issue")).toEqual({ kind: "mcp", name: "gh__create_issue" });
    expect(toolLook("mystery")).toEqual({ kind: "other", name: "mystery" });
    for (const odd of ["constructor", "__proto__", "toString"]) {
      expect(toolLook(odd).name).toBe(odd);
    }
  });

  it("keeps every plain name plain, short, unique and free of the raw name", () => {
    const seen = new Set<string>();
    for (const [raw, { name }] of Object.entries(TOOL_NAMES)) {
      plain(name);
      expect(name.length, name).toBeLessThanOrEqual(40);
      expect(seen.has(name), `${name} is used twice`).toBe(false);
      seen.add(name);
      expect(name).not.toContain(raw);
    }
  });

  it("says why a call failed in one line", () => {
    expect(TOOL_CARD.failureReason("Exit code 2 (0.4 s)\nmake: *** [all] Error 2")).toBe(
      "Stopped with exit code 2: make: *** [all] Error 2",
    );
    expect(TOOL_CARD.failureReason("Exit code 1 (0.4 s)")).toBe("Stopped with exit code 1");
    expect(TOOL_CARD.failureReason("\n  No such file: a.txt  \nmore text")).toBe("No such file: a.txt");
    expect(TOOL_CARD.failureReason("[Shortened: 3 of 9 lines]\nIt broke")).toBe("It broke");
    expect(TOOL_CARD.failureReason("Exit code -1073741819 (0.3 s)\nloading plugin.dll")).toBe(
      "Stopped with exit code -1073741819: loading plugin.dll",
    );
    expect(TOOL_CARD.failureReason("Exit code 1 (9.0 s)\nerror: it broke\n[output beyond 1 MiB was not kept]")).toBe(
      "Stopped with exit code 1: error: it broke",
    );
    const long = TOOL_CARD.failureReason("x".repeat(500)) ?? "";
    expect(long.length).toBe(160);
    expect(long.endsWith("…")).toBe(true);
    expect(TOOL_CARD.failureReason("")).toBeNull();
    expect(TOOL_CARD.failureReason("  \n ")).toBeNull();
  });

  it("puts the reply's speed in a tooltip, in words first", () => {
    expect(TOOL_CARD.speedTip(40.6)).toBe("Speed: about 30 words a second (40.6 tokens/s)");
  });

  it("words the approval card's two answers for the chat", () => {
    const a = APPROVAL_CHOICES;
    expect(a.tool.label).toBe("Allow this tool in this chat");
    expect(a.everything.label).toBe("Allow everything in this chat");
    for (const text of [a.tool.label, a.tool.help, a.everything.label, a.everything.help]) plain(text);
    // The scripts that click by a piece of a button's text must not find these in a help line.
    for (const help of [a.tool.help, a.everything.help]) {
      expect(help).not.toContain("Allow once");
      expect(help).not.toContain(a.tool.label);
      expect(help).not.toContain(a.everything.label);
    }
  });
});
