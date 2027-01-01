// [0.6.0 B15] Single list of Settings pages, their groups, display order, and search keywords.
import {
  DISK_WORDS,
  HANDS_FREE,
  LIBRARY_WORDS,
  NETWORK_CONTACTS,
  QUICK_ASK,
  SAVED_PROMPT_WORDS,
  SCHEDULES,
  SETTINGS_NAV_WORDS,
  STUDIO_NAV,
  VOICE_NAV,
} from "../../lib/words";

export type SettingsGroup = "basics" | "models" | "agent" | "advanced";

export type SettingsSection =
  | "general"
  | "prompts"
  | "schedules"
  | "quickAsk"
  | "handsFree"
  | "runtime"
  | "endpoints"
  | "huggingface"
  | "studio"
  | "voice"
  | "disk"
  | "permissions"
  | "browser"
  | "computer"
  | "git"
  | "search"
  | "library"
  | "mcp"
  | "skills"
  | "reverse"
  | "otherApps"
  | "myComputers"
  | "audit"
  | "network"
  | "diagnostics";

export interface SectionInfo {
  value: SettingsSection;
  label: string;
  group: SettingsGroup;
  keywords: readonly string[];
}

export const SETTINGS_GROUPS: readonly { id: SettingsGroup; label: string }[] = [
  { id: "basics", label: SETTINGS_NAV_WORDS.groups.basics },
  { id: "models", label: SETTINGS_NAV_WORDS.groups.models },
  { id: "agent", label: SETTINGS_NAV_WORDS.groups.agent },
  { id: "advanced", label: SETTINGS_NAV_WORDS.groups.advanced },
];

export const SETTINGS_SECTIONS: readonly SectionInfo[] = [
  {
    value: "general",
    label: "General",
    group: "basics",
    keywords: [
      "theme",
      "dark",
      "light",
      "text size",
      "bigger text",
      "font",
      "zoom",
      "version",
      "about",
      "steps",
      "turn",
      "same call",
      "repeats",
      "loop",
      "notifications",
      "sounds",
      "system prompt",
      "updates",
      "catalog",
      "export",
      "chats",
      "data",
    ],
  },
  {
    value: "prompts",
    label: SAVED_PROMPT_WORDS.tab,
    group: "basics",
    keywords: ["saved prompts", "prompts", "templates", "blanks", "persona", "slash", "starters"],
  },
  {
    value: "schedules",
    label: SCHEDULES.title,
    group: "basics",
    keywords: ["schedule", "scheduled", "repeat", "daily", "weekly", "weekdays", "automation", "tasks"],
  },
  {
    value: "quickAsk",
    label: QUICK_ASK.title,
    group: "basics",
    keywords: ["quick ask", "floating", "shortcut", "global shortcut", "clipboard", "popup"],
  },
  {
    value: "handsFree",
    label: HANDS_FREE.title,
    group: "basics",
    keywords: [
      "hands free",
      "handsfree",
      "skydive",
      "voice",
      "vision",
      "guide",
      "guide me",
      "do it",
      "autopilot",
      "screen",
      "overlay",
      "shortcut",
      "floating",
    ],
  },
  {
    value: "runtime",
    label: "Local models",
    group: "models",
    keywords: [
      "engine",
      "graphics card",
      "gpu",
      "cuda",
      "vulkan",
      "rocm",
      "metal",
      "default model",
      "context",
      "tokens",
      "remember",
      "faster replies",
    ],
  },
  {
    value: "endpoints",
    label: "Endpoints",
    group: "models",
    keywords: ["server", "api key", "url", "ollama", "lm studio", "openai", "context size", "tokens"],
  },
  {
    value: "myComputers",
    label: "My computers",
    group: "models",
    keywords: [
      "pair",
      "other computer",
      "macbook",
      "mac",
      "pc",
      "windows",
      "share",
      "share load",
      "split",
      "two computers",
      "memory",
      "vram",
      "ram",
      "graphics card",
      "qr",
      "firewall",
      "public",
      "private",
      "lan",
      "home network",
      "relay",
    ],
  },
  {
    value: "huggingface",
    label: "Hugging Face",
    group: "models",
    keywords: ["token", "download", "mirror", "gated"],
  },
  {
    value: "studio",
    label: STUDIO_NAV.name,
    group: "models",
    keywords: ["pictures", "images", "video", "lora", "cloud", "price", "spending", "gallery"],
  },
  {
    value: "voice",
    label: VOICE_NAV.name,
    group: "models",
    keywords: ["microphone", "mic", "talk", "dictate", "speech", "read aloud", "voices", "pause"],
  },
  {
    value: "disk",
    label: DISK_WORDS.title,
    group: "models",
    keywords: ["disk", "space", "storage", "size", "remove", "delete", "folder", "free"],
  },
  {
    value: "permissions",
    label: "Permissions",
    group: "agent",
    keywords: [
      "hotkey",
      "stop",
      "ask first",
      "allow all",
      "full access",
      "approvals",
      "folders",
      "terminal",
      "environment",
    ],
  },
  {
    value: "browser",
    label: "Browser",
    group: "agent",
    keywords: ["web pages", "chrome", "sign-ins"],
  },
  {
    value: "computer",
    label: "Computer use",
    group: "agent",
    keywords: ["screen", "mouse", "keyboard", "click"],
  },
  {
    value: "git",
    label: "Git",
    group: "agent",
    keywords: ["commit", "push", "repository"],
  },
  {
    value: "search",
    label: "Search",
    group: "agent",
    keywords: ["web", "search engine"],
  },
  {
    value: "library",
    label: LIBRARY_WORDS.navName,
    group: "agent",
    keywords: ["documents", "files", "folder", "pdf", "word", "notes", "index", "library"],
  },
  {
    value: "mcp",
    label: "MCP servers",
    group: "agent",
    keywords: ["plugins", "servers", "tools"],
  },
  {
    value: "skills",
    label: "Skills",
    group: "agent",
    keywords: ["instructions"],
  },
  {
    value: "reverse",
    label: "Reverse engineering",
    group: "advanced",
    keywords: ["binary", "disassemble", "programs", "ghidra"],
  },
  {
    value: "otherApps",
    label: "Other apps",
    group: "advanced",
    keywords: ["coding apps", "share"],
  },
  {
    value: "audit",
    label: "Audit log",
    group: "advanced",
    keywords: ["log", "history", "record"],
  },
  {
    value: "network",
    label: NETWORK_CONTACTS.tab,
    group: "advanced",
    keywords: ["network", "contacts", "internet", "offline", "privacy", "connections", "hosts"],
  },
  {
    value: "diagnostics",
    label: "Diagnostics",
    group: "advanced",
    keywords: [
      "logs",
      "report",
      "debug",
      "backend check",
      "benchmark",
      "usage",
      "statistics",
      "speed",
      "tokens per second",
      "replies",
    ],
  },
];

const SECTION_SET = new Set<string>(SETTINGS_SECTIONS.map((s) => s.value));

export function isSettingsSection(value: string | undefined): value is SettingsSection {
  return value !== undefined && SECTION_SET.has(value);
}

/** Matches sections by label or keyword substring (case-insensitive); empty query returns all. */
export function matchSections(query: string): SettingsSection[] {
  const q = query.trim().toLowerCase();
  if (!q) return SETTINGS_SECTIONS.map((s) => s.value);
  return SETTINGS_SECTIONS.filter(
    (s) => s.label.toLowerCase().includes(q) || s.keywords.some((k) => k.toLowerCase().includes(q)),
  ).map((s) => s.value);
}
