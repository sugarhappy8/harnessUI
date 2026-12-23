import { describe, expect, it } from "vitest";
import contract from "./contract.json";
import ipcSource from "../../lib/ipc.ts?raw";
import typesBarrel from "../../lib/types.ts?raw";
import typesSource from "../../lib/types/connect.ts?raw";
import commandsList from "../../../src-tauri/commands.list?raw";

describe("Connect Parts 1 & 2 wire contract (webview half, CN1.9 + CN2.1)", () => {
  it("lists all 20 commands in src/lib/ipc.ts and src-tauri/commands.list", () => {
    const names = Object.keys(contract.commands);
    expect(names).toHaveLength(20);
    const listed = new Set(
      commandsList
        .split(/\r?\n/)
        .map((l) => l.trim())
        .filter((l) => l && !l.startsWith("#")),
    );
    for (const name of names) {
      expect(ipcSource, `missing invoke for ${name} in src/lib/ipc.ts`).toContain(`"${name}"`);
      expect(listed.has(name), `missing ${name} in src-tauri/commands.list`).toBe(true);
    }
  });

  it("listens to all 3 Connect events in src/lib/ipc.ts", () => {
    const events = Object.keys(contract.events);
    expect(events).toHaveLength(3);
    for (const event of events) {
      expect(ipcSource, `missing listen for ${event} in src/lib/ipc.ts`).toContain(`"${event}"`);
    }
  });

  it("declares every contract enum and its exact union members in src/lib/types.ts", () => {
    expect(typesBarrel).toContain('export * from "./types/connect"');
    for (const [enumName, values] of Object.entries(contract.enums)) {
      expect(typesSource, `missing type ${enumName}`).toContain(`export type ${enumName}`);
      for (const value of values) {
        expect(typesSource, `missing member ${value} of ${enumName}`).toContain(`"${value}"`);
      }
    }
  });
});
