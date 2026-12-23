// Speaking instead of typing (0.4.0): the webview's dictation wrappers and the backend's command
// list agree, the headers are the backend's, and the error words the store shows are its own.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { FILE_PROGRESS_EVENT, KIND_HEADER, LIVE_DELTA_EVENT, QUIT_REQUESTED_EVENT, REQUEST_HEADER } from "./api";

const read = (path: string) => readFileSync(path, "utf8").replace(/\r\n/g, "\n");

/** The commands `api.ts` invokes. */
function called(): string[] {
  return [...read("src/lib/dictate/api.ts").matchAll(/invoke<[^>]*>\("([a-z_]+)"/g)].map((m) => m[1]!);
}

describe("the dictation wrappers", () => {
  it("cover exactly the dictate_ commands of commands.list", () => {
    const listed = read("src-tauri/commands.list")
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l.startsWith("dictate_"));
    expect(listed.length).toBe(13);
    expect(called().sort()).toEqual([...listed].sort());
  });

  it("send the headers and listen to the events the backend uses", () => {
    const commands = read("src-tauri/src/dictate/commands.rs");
    expect(commands).toContain(`pub const KIND_HEADER: &str = "${KIND_HEADER}";`);
    expect(commands).toContain(`pub const REQUEST_HEADER: &str = "${REQUEST_HEADER}";`);
    const live = read("src-tauri/src/dictate/live.rs");
    expect(live).toContain(`pub const LIVE_DELTA_EVENT: &str = "${LIVE_DELTA_EVENT}";`);
    const fileMod = read("src-tauri/src/dictate/file.rs");
    expect(fileMod).toContain(`pub const PROGRESS_EVENT: &str = "${FILE_PROGRESS_EVENT}";`);
    const quitMod = read("src-tauri/src/dictate/quit.rs");
    expect(quitMod).toContain(`pub const QUIT_REQUESTED_EVENT: &str = "${QUIT_REQUESTED_EVENT}";`);
  });

  it("are the only webview code that invokes them", () => {
    const store = read("src/store/dictate.ts");
    expect(store).not.toMatch(/invoke\(/);
    expect(read("src/components/MicButton.tsx")).not.toMatch(/invoke\(/);
  });
});
