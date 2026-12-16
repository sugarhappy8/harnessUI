import { describe, expect, it } from "vitest";
import { backtickFence, selectionEditMessage } from "./selectionEdit";

const ARTIFACT = { id: 7, title: "Project notes" };

describe("selectionEditMessage (0.6.0 C16)", () => {
  it("quotes the selection and names the artifact", () => {
    const source = "First line.\nSecond sentence here.\nThird line.";
    const start = source.indexOf("Second sentence here.");
    const msg = selectionEditMessage(
      ARTIFACT,
      source,
      { start, end: start + "Second sentence here.".length },
      { kind: "shorter" },
    );
    expect(msg).toContain("Project notes");
    expect(msg).toContain("7");
    expect(msg).toContain("```\nSecond sentence here.\n```");
    expect(msg).toContain("update_artifact");
    expect(msg).toContain("old_text");
  });

  it("adds the line only when the text is not unique", () => {
    const uniqueSource = "Line one.\nUnique phrase.\nLine three.";
    const uStart = uniqueSource.indexOf("Unique phrase.");
    const uniqueMsg = selectionEditMessage(
      ARTIFACT,
      uniqueSource,
      { start: uStart, end: uStart + "Unique phrase.".length },
      { kind: "fixMistakes" },
    );
    expect(uniqueMsg).not.toContain("line 2");
    expect(uniqueMsg).not.toContain("appears elsewhere");

    const dupSource = "Repeat me\nMiddle line\nRepeat me\nEnd";
    const second = dupSource.lastIndexOf("Repeat me");
    const dupMsg = selectionEditMessage(
      ARTIFACT,
      dupSource,
      { start: second, end: second + "Repeat me".length },
      { kind: "fixMistakes" },
    );
    expect(dupMsg).toContain("line 3");
    expect(dupMsg).toContain("old_text");
  });

  it("uses a longer fence than any backticks inside", () => {
    const inner = "Here is code:\n````ts\nconst x = 1;\n````\nEnd.";
    expect(backtickFence(inner)).toBe("`````");
    const msg = selectionEditMessage(ARTIFACT, inner, { start: 0, end: inner.length }, { kind: "simpler" });
    expect(msg).toContain("`````\n" + inner + "\n`````");
  });

  it("each quick action has its own instruction", () => {
    const source = "One sentence to change.";
    const range = { start: 0, end: source.length };
    const shorter = selectionEditMessage(ARTIFACT, source, range, { kind: "shorter" });
    const simpler = selectionEditMessage(ARTIFACT, source, range, { kind: "simpler" });
    const fix = selectionEditMessage(ARTIFACT, source, range, { kind: "fixMistakes" });
    const translate = selectionEditMessage(ARTIFACT, source, range, { kind: "translate", language: "Spanish" });
    const custom = selectionEditMessage(ARTIFACT, source, range, { kind: "custom", instruction: "Make it formal" });

    const set = new Set([shorter, simpler, fix, translate, custom]);
    expect(set.size).toBe(5);
    expect(translate).toContain("Spanish");
    expect(custom).toContain("Make it formal");
  });
});
