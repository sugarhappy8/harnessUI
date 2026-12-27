// [0.6.5 B14/C5] Single action list for the composer's "+" menu and "/" list.
import type { McpPromptInfo, SavedPrompt, SkillDto } from "../lib/types";
import { COMPOSER_ACTION_WORDS, SAVED_PROMPT_WORDS } from "../lib/words";

import { REVERSE_WORKFLOWS } from "./composer/reverseWorkflows";

export type ComposerActionKind =
  | { kind: "attach" }
  | { kind: "folder" }
  | { kind: "tools" }
  | { kind: "instructions" }
  | { kind: "skill"; skill: SkillDto }
  | { kind: "reverseWorkflow"; prompt: string }
  | { kind: "prompt"; prompt: SavedPrompt; isPersona: boolean }
  | { kind: "mcp"; prompt: McpPromptInfo };

export interface ComposerActionRow {
  id: string;
  group: string;
  label: string;
  hint: string;
  badge?: string;
  keywords: string[];
  action: ComposerActionKind;
}

export interface ComposerActionsContext {
  skills: readonly SkillDto[];
  skillsOn: boolean;
  /** [0.6.7] True when the Reverse engineering (rea) tools are enabled in this chat. */
  reverseOn?: boolean;
  savedPrompts?: readonly SavedPrompt[];
  mcpPrompts?: readonly McpPromptInfo[];
  /** Optional map from modelRef -> human label for persona hints. */
  modelLabels?: ReadonlyMap<string, string>;
}

/** True when a saved prompt starts a new chat (sets its own model, instructions or tools; an empty
 *  list of tools is a choice too: none). */
export function isPersonaPrompt(p: SavedPrompt): boolean {
  return Boolean(p.modelRef || (p.systemPrompt && p.systemPrompt.trim().length > 0) || Array.isArray(p.tools));
}

/** The sentence inserted at the start of the message box for a skill. */
export function skillSentence(name: string): string {
  return `Use the ${name} skill for this. `;
}

function promptSnippet(text: string): string {
  const flat = text.replace(/\s+/g, " ").trim();
  const chars = [...flat];
  if (chars.length <= 80) return flat;
  return `${chars.slice(0, 80).join("")}…`;
}

function modelShortName(ref: string, modelLabels?: ReadonlyMap<string, string>): string {
  const mapped = modelLabels?.get(ref);
  if (mapped) return mapped;
  if (ref.startsWith("local:")) {
    const rest = ref.slice("local:".length);
    const parts = rest.split(/[\\/]/);
    return parts[parts.length - 1] || rest;
  }
  const parts = ref.split(":");
  return parts[parts.length - 1] || ref;
}

/** Builds the ordered "/" list: actions, skills, saved prompts, then MCP prompts. */
export function composerActions(ctx: ComposerActionsContext): ComposerActionRow[] {
  const rows: ComposerActionRow[] = [
    {
      id: "attach",
      group: COMPOSER_ACTION_WORDS.groupActions,
      label: COMPOSER_ACTION_WORDS.attach,
      hint: COMPOSER_ACTION_WORDS.attachHint,
      keywords: ["attach", "file", "image", "picture", "pdf", "document", "upload"],
      action: { kind: "attach" },
    },
    {
      id: "folder",
      group: COMPOSER_ACTION_WORDS.groupActions,
      label: COMPOSER_ACTION_WORDS.folder,
      hint: COMPOSER_ACTION_WORDS.folderHint,
      keywords: ["folder", "directory", "approve", "workspace", "files"],
      action: { kind: "folder" },
    },
    {
      id: "tools",
      group: COMPOSER_ACTION_WORDS.groupActions,
      label: COMPOSER_ACTION_WORDS.tools,
      hint: COMPOSER_ACTION_WORDS.toolsHint,
      keywords: ["tools", "mcp", "panel", "switches"],
      action: { kind: "tools" },
    },
    {
      id: "instructions",
      group: COMPOSER_ACTION_WORDS.groupActions,
      label: COMPOSER_ACTION_WORDS.instructions,
      hint: COMPOSER_ACTION_WORDS.instructionsHint,
      keywords: ["instructions", "system", "prompt", "chat"],
      action: { kind: "instructions" },
    },
  ];

  if (ctx.skillsOn) {
    for (const skill of ctx.skills) {
      if (!skill.enabled) continue;
      rows.push({
        id: `skill:${skill.name}`,
        group: COMPOSER_ACTION_WORDS.groupSkills,
        label: skill.name,
        hint: skill.description || COMPOSER_ACTION_WORDS.skillHint,
        keywords: ["skill", skill.name, skill.description ?? ""],
        action: { kind: "skill", skill },
      });
    }
  }

  if (ctx.reverseOn) {
    for (const wf of REVERSE_WORKFLOWS) {
      rows.push({
        id: `reverse:${wf.id}`,
        group: "Reverse engineering (rea)",
        label: wf.label,
        hint: wf.hint,
        keywords: wf.keywords,
        action: { kind: "reverseWorkflow", prompt: wf.prompt },
      });
    }
  }

  for (const prompt of ctx.savedPrompts ?? []) {
    const persona = isPersonaPrompt(prompt);
    const hint = persona
      ? prompt.modelRef
        ? SAVED_PROMPT_WORDS.startsNewChatWith(modelShortName(prompt.modelRef, ctx.modelLabels))
        : SAVED_PROMPT_WORDS.startsNewChat
      : promptSnippet(prompt.text);
    rows.push({
      id: `prompt:${prompt.id}`,
      group: COMPOSER_ACTION_WORDS.groupSavedPrompts,
      label: prompt.name,
      hint,
      badge: persona ? SAVED_PROMPT_WORDS.startsNewChat : undefined,
      keywords: ["prompt", "saved", prompt.name, prompt.text.slice(0, 120)],
      action: { kind: "prompt", prompt, isPersona: persona },
    });
  }

  for (const mcp of ctx.mcpPrompts ?? []) {
    const label = mcp.title?.trim() || mcp.name;
    rows.push({
      id: `mcp:${mcp.server}:${mcp.name}`,
      group: COMPOSER_ACTION_WORDS.groupMcpFrom(mcp.server),
      label,
      hint: mcp.description?.trim() ?? "",
      keywords: ["mcp", mcp.server, mcp.name, label, mcp.description ?? ""],
      action: { kind: "mcp", prompt: mcp },
    });
  }

  return rows;
}

/** The `/query` just before the caret, or null when `/` is inside a word/path (`src/lib`, `and/or`). */
export function slashQueryAt(text: string, caret: number): { start: number; query: string } | null {
  const before = text.slice(0, caret);
  const match = /(^|\s)\/([^\s/]*)$/.exec(before);
  const query = match?.[2];
  if (query === undefined) return null;
  return { start: before.length - query.length - 1, query };
}

/** Removes the `/query` slice `[start, caret)` from `text`, keeping surrounding spacing tidy. */
export function removeSlashQuery(text: string, start: number, caret: number): { text: string; caret: number } {
  const before = text.slice(0, start);
  const after = text.slice(caret);
  return { text: before + after, caret: start };
}

/** Filters composer actions by case-insensitive substring match on label, keywords, and hint. */
export function filterActions(rows: readonly ComposerActionRow[], query: string): ComposerActionRow[] {
  const q = query.trim().toLowerCase();
  if (!q) return [...rows];
  return rows.filter((row) => {
    if (row.label.toLowerCase().includes(q)) return true;
    if (row.keywords.some((k) => k.toLowerCase().includes(q))) return true;
    return false;
  });
}
