// [0.6.5 C1.6b] Keeps the `library_` commands in src-tauri/commands.list and the
// `library_` invoke wrappers in src/lib/ipc.ts as the exact same set.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const ROOT = resolve(__dirname, "../..");

describe("library command wire parity", () => {
  it("commands.list and src/lib/ipc.ts expose the exact same set of library_ commands", () => {
    const commandsList = readFileSync(resolve(ROOT, "src-tauri/commands.list"), "utf8")
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.startsWith("library_"))
      .sort();

    const ipcSource = readFileSync(resolve(ROOT, "src/lib/ipc.ts"), "utf8");
    const ipcCommands = [...ipcSource.matchAll(/"(library_[a-z0-9_]+)"/g)]
      .map((m) => m[1]!)
      .filter((name, i, arr) => arr.indexOf(name) === i)
      .sort();

    expect(commandsList.length).toBeGreaterThan(0);
    expect(ipcCommands).toEqual(commandsList);
  });
});
