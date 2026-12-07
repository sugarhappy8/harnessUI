import { describe, expect, it } from "vitest";
import { changesToReplace } from "./replyChanges";
import type { ChangedFile, MessageDto } from "./types";

let nextId = 1;
function msg(role: "user" | "assistant", extra: Partial<MessageDto> = {}): MessageDto {
  return {
    id: nextId++,
    parentId: null,
    role,
    text: "x",
    reasoning: null,
    status: "complete",
    modelRef: null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: null,
    error: null,
    createdAt: 0,
    siblingIds: [],
    imageIds: [],
    documents: [],
    toolCalls: [],
    toolResult: null,
    ...extra,
  };
}
const file = (path: string, over: Partial<ChangedFile> = {}): ChangedFile => ({
  path,
  name: path.split("/").pop() ?? path,
  change: "edited",
  copy: true,
  trashed: false,
  undone: false,
  ...over,
});
const changed = (files: ChangedFile[], undone = false) => ({ files, others: [], undone });
const call = (name: string) => ({ id: `c${nextId++}`, name, arguments: {}, recovered: false });

describe("changesToReplace", () => {
  it("regenerate lists only the reply that ends at the clicked message", () => {
    const u1 = msg("user");
    const a1 = msg("assistant", { changes: changed([file("/w/old.txt")]) });
    const u2 = msg("user");
    const a2 = msg("assistant", { changes: changed([file("/w/a.txt")]), toolCalls: [call("run_command")] });
    const a3 = msg("assistant", { toolCalls: [call("read_file"), call("run_command")] });
    const r = changesToReplace([u1, a1, u2, a2, a3], 4, "regenerate");
    expect(r.files.map((f) => f.path)).toEqual(["/w/a.txt"]);
    expect(r.commands).toBe(2);
  });

  it("ignores a reply without changes, an undone reply and undone files", () => {
    expect(changesToReplace([msg("user"), msg("assistant")], 1, "regenerate")).toEqual({ files: [], others: [], commands: 0 });
    const undone = msg("assistant", { changes: changed([file("/w/a")], true) });
    expect(changesToReplace([msg("user"), undone], 1, "regenerate").files).toEqual([]);
    const some = msg("assistant", { changes: changed([file("/w/a", { undone: true }), file("/w/b")]) });
    expect(changesToReplace([msg("user"), some], 1, "regenerate").files.map((f) => f.path)).toEqual(["/w/b"]);
  });

  it("edit and resend takes every later reply, once for each path", () => {
    const u1 = msg("user");
    const a1 = msg("assistant", { changes: changed([file("/w/a"), file("/w/b")]), toolCalls: [call("run_command")] });
    const u2 = msg("user");
    const a2 = msg("assistant", { changes: changed([file("/w/b"), file("/w/c")]), toolCalls: [call("run_command")] });
    const list = [u1, a1, u2, a2];
    const r = changesToReplace(list, 0, "edit");
    expect(r.files.map((f) => f.path)).toEqual(["/w/a", "/w/b", "/w/c"]);
    expect(r.commands).toBe(2);
    expect(changesToReplace(list, 2, "edit").files.map((f) => f.path)).toEqual(["/w/b", "/w/c"]);
  });

  it("carries folder deletes and moves, even when no file changed", () => {
    const u = msg("user");
    const a = msg("assistant", {
      changes: {
        files: [],
        others: [
          { kind: "folderDeleted", path: "/w/old", to: null },
          { kind: "moved", path: "/w/x", to: "/w/y" },
        ],
        undone: false,
      },
    });
    const r = changesToReplace([u, a], 1, "regenerate");
    expect(r.files).toEqual([]);
    expect(r.others.map((o) => o.path)).toEqual(["/w/old", "/w/x"]);
    expect(changesToReplace([u, a], 0, "edit").others).toHaveLength(2);
  });

  it("gives nothing for an unanswered message or a bad index", () => {
    const u = msg("user");
    expect(changesToReplace([u], 0, "edit")).toEqual({ files: [], others: [], commands: 0 });
    expect(changesToReplace([u], 0, "regenerate")).toEqual({ files: [], others: [], commands: 0 });
    expect(changesToReplace([u], 5, "edit")).toEqual({ files: [], others: [], commands: 0 });
  });
});
