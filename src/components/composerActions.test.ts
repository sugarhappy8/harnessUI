import { describe, expect, it } from "vitest";
import blanksFixture from "./settings/blanks-cases.json";
import { fillBlanks, parseBlanks } from "./settings/blanks";
import {
  composerActions,
  filterActions,
  isPersonaPrompt,
  removeSlashQuery,
  skillSentence,
  slashQueryAt,
} from "./composerActions";
import type { McpPromptInfo, SavedPrompt, SkillDto } from "../lib/types";

const SKILL: SkillDto = {
  name: "release-notes",
  description: "Draft release notes from git history",
  dir: "/skills/release-notes",
  enabled: true,
  shared: false,
  license: null,
  compatibility: null,
  allowedTools: [],
  warnings: [],
};

const DISABLED_SKILL: SkillDto = {
  ...SKILL,
  name: "old-skill",
  enabled: false,
};

const PLAIN_PROMPT: SavedPrompt = {
  id: "sp_000000000001",
  name: "Translate",
  text: "Translate this into {language}.",
  starterKey: "translate",
};

const PERSONA_PROMPT: SavedPrompt = {
  id: "sp_000000000002",
  name: "Code reviewer",
  text: "Review the diff below.",
  modelRef: "local:/models/qwen3-8b.gguf",
  systemPrompt: "Be concise and cite line numbers.",
  tools: ["read_file"],
};

const MCP_PROMPT: McpPromptInfo = {
  server: "everything",
  name: "simple_prompt",
  title: "Simple prompt",
  description: "A prompt from the everything server",
  arguments: [],
};

describe("composerActions (B14 / C5)", () => {
  it("lists actions, skills, saved prompts, and MCP prompts in order", () => {
    const rows = composerActions({
      skills: [SKILL, DISABLED_SKILL],
      skillsOn: true,
      savedPrompts: [PLAIN_PROMPT, PERSONA_PROMPT],
      mcpPrompts: [MCP_PROMPT],
    });
    expect(rows.map((r) => r.id)).toEqual([
      "attach",
      "folder",
      "tools",
      "instructions",
      "skill:release-notes",
      "prompt:sp_000000000001",
      "prompt:sp_000000000002",
      "mcp:everything:simple_prompt",
    ]);
    expect(rows[5]?.group).toBe("Saved prompts");
    expect(rows[7]?.group).toBe("From everything");
  });

  it("omits skills when skillsOn is false", () => {
    const rows = composerActions({ skills: [SKILL], skillsOn: false });
    expect(rows.some((r) => r.id.startsWith("skill:"))).toBe(false);
  });

  it("marks a persona as Starts a new chat", () => {
    expect(isPersonaPrompt(PLAIN_PROMPT)).toBe(false);
    expect(isPersonaPrompt(PERSONA_PROMPT)).toBe(true);
    // Its own tools alone make it one, also a choice of none.
    expect(isPersonaPrompt({ ...PLAIN_PROMPT, tools: ["read_file"] })).toBe(true);
    expect(isPersonaPrompt({ ...PLAIN_PROMPT, tools: [] })).toBe(true);
    expect(isPersonaPrompt({ ...PLAIN_PROMPT, tools: null })).toBe(false);
    const rows = composerActions({
      skills: [],
      skillsOn: true,
      savedPrompts: [PLAIN_PROMPT, PERSONA_PROMPT],
    });
    const plain = rows.find((r) => r.id === "prompt:sp_000000000001");
    const persona = rows.find((r) => r.id === "prompt:sp_000000000002");
    expect(plain?.badge).toBeUndefined();
    expect(plain?.hint).toBe("Translate this into {language}.");
    expect(persona?.badge).toBe("Starts a new chat");
    expect(persona?.hint).toBe("Starts a new chat with qwen3-8b.gguf");
  });

  it("slashQueryAt triggers at start or after space, not inside words or paths", () => {
    expect(slashQueryAt("/", 1)).toEqual({ start: 0, query: "" });
    expect(slashQueryAt("/fol", 4)).toEqual({ start: 0, query: "fol" });
    expect(slashQueryAt("hello /sk", 9)).toEqual({ start: 6, query: "sk" });
    expect(slashQueryAt("src/lib", 7)).toBeNull();
    expect(slashQueryAt("and/or", 6)).toBeNull();
    expect(slashQueryAt("/a/b", 4)).toBeNull();
  });

  it("removeSlashQuery strips only the /query range", () => {
    expect(removeSlashQuery("hello /fol world", 6, 10)).toEqual({
      text: "hello  world",
      caret: 6,
    });
    expect(removeSlashQuery("/tra", 0, 4)).toEqual({ text: "", caret: 0 });
  });

  it("filterActions matches labels and keywords case-insensitively", () => {
    const rows = composerActions({
      skills: [SKILL],
      skillsOn: true,
      savedPrompts: [PLAIN_PROMPT],
      mcpPrompts: [MCP_PROMPT],
    });
    expect(filterActions(rows, "FOL").map((r) => r.id)).toEqual(["folder"]);
    expect(filterActions(rows, "release").map((r) => r.id)).toEqual(["skill:release-notes"]);
    expect(filterActions(rows, "tra").map((r) => r.id)).toEqual(["prompt:sp_000000000001"]);
    expect(filterActions(rows, "everything").map((r) => r.id)).toEqual(["mcp:everything:simple_prompt"]);
  });

  it("formats the skill sentence", () => {
    expect(skillSentence("release-notes")).toBe("Use the release-notes skill for this. ");
  });
});

describe("saved-prompt blanks shared fixture (C5.2 / C5.3b)", () => {
  for (const tc of blanksFixture.cases) {
    it(tc.name, () => {
      const parsed = parseBlanks(tc.text);
      if (tc.ok) {
        expect(parsed).toEqual({ ok: true, blanks: tc.blanks });
        const values: Record<string, string> = {};
        if (tc.values) {
          for (const [k, v] of Object.entries(tc.values)) {
            if (typeof v === "string") values[k] = v;
          }
        }
        expect(fillBlanks(tc.text, values)).toBe(tc.filled);
      } else {
        expect(parsed).toEqual({ ok: false, error: tc.error });
      }
    });
  }
});
