import { afterEach, describe, expect, it } from "vitest";
import { exportWords, failedTitles } from "./chatExport";
import { useToolTitles } from "./toolTitles";
import { TOOL_NAMES, toolLook } from "./words";

describe("[0.5.0 C2.2] chatExport helpers", () => {
  afterEach(() => {
    useToolTitles.setState({ titles: {} });
  });

  it("names built-in tools as their cards do", () => {
    const words = exportWords();
    for (const name of Object.keys(TOOL_NAMES)) {
      expect(words.toolNames[name]).toBe(toolLook(name).name);
    }
  });

  it("names an MCP tool by its server's title", () => {
    useToolTitles.setState({ titles: { "mcp__github__list_issues": "GitHub" } });
    const words = exportWords();
    expect(words.toolNames["mcp__github__list_issues"]).toBe(
      toolLook("mcp__github__list_issues", "GitHub").name,
    );
    expect(words.toolNames["mcp__github__list_issues"]).toContain("GitHub");
  });

  it("joins five failed titles and counts the rest", () => {
    const five = [1, 2, 3, 4, 5].map((n) => ({ chatId: n, title: `Chat ${n}` }));
    expect(failedTitles(five)).toBe("Chat 1, Chat 2, Chat 3, Chat 4, Chat 5");

    const eight = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => ({ chatId: n, title: `Chat ${n}` }));
    expect(failedTitles(eight)).toBe("Chat 1, Chat 2, Chat 3, Chat 4, Chat 5, and 3 more");
  });
});
