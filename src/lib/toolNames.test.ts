import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { TOOL_NAMES } from "./words";

/** The `name` and `group` of each entry of the app's tool catalog. */
function catalog(): [string, string][] {
  const source = readFileSync("src-tauri/src/tool_catalog.rs", "utf8");
  const body = source.slice(source.indexOf("pub const ENTRIES"));
  return [...body.matchAll(/name: "([a-z_0-9]+)",\s*group: "([a-z_]+)"/gu)].map((m) => [m[1] ?? "", m[2] ?? ""]);
}

describe("every built-in tool has a plain name for its card (0.4.0 A2)", () => {
  it("covers the whole catalog, in the catalog's own groups", () => {
    const entries = catalog();
    expect(entries.length).toBeGreaterThan(80);
    for (const [name, group] of entries) {
      expect(Object.hasOwn(TOOL_NAMES, name), `${name} has no plain name in words.ts`).toBe(true);
      expect(TOOL_NAMES[name]?.kind, name).toBe(group);
    }
  });

  it("names nothing the catalog does not have", () => {
    const names = new Set(catalog().map(([name]) => name));
    for (const key of Object.keys(TOOL_NAMES)) expect(names.has(key), key).toBe(true);
  });
});
