import { describe, expect, it } from "vitest";
import type { MessageDto } from "./types";
import { canBranchFrom, newestBranchPoint } from "./branchFrom";

function message(id: number, over: Partial<MessageDto> = {}): MessageDto {
  return {
    id,
    parentId: id > 1 ? id - 1 : null,
    role: "assistant",
    text: "",
    reasoning: null,
    status: "complete",
    modelRef: null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: null,
    error: null,
    createdAt: 0,
    siblingIds: [id],
    imageIds: [],
    documents: [],
    toolCalls: [],
    toolResult: null,
    ...over,
  };
}
const question = (id: number) => message(id, { role: "user", text: "Q" });
const reply = (id: number, over: Partial<MessageDto> = {}) => message(id, { text: "A", ...over });
const toolStep = (id: number) =>
  message(id, { toolCalls: [{ id: `c${id}`, name: "read_file", arguments: {}, recovered: false }] });

describe("branching a chat (1.1.0 V4)", () => {
  it("is from a reply that has ended, whole, stopped or failed, while none is written", () => {
    expect(canBranchFrom(reply(2), false)).toBe(true);
    expect(canBranchFrom(reply(2, { status: "stopped" }), false)).toBe(true);
    expect(canBranchFrom(reply(2, { status: "error" }), false)).toBe(true);
    expect(canBranchFrom(reply(2, { status: "streaming" }), false)).toBe(false);
    expect(canBranchFrom(reply(2), true)).toBe(false);
    expect(canBranchFrom(question(1), false)).toBe(false);
  });

  it("finds the newest one that shows, past a question, a reply being written and steps that only call tools", () => {
    expect(newestBranchPoint([question(1), reply(2), question(3), reply(4)], false)).toBe(4);
    expect(newestBranchPoint([question(1), reply(2), question(3)], false)).toBe(2);
    expect(newestBranchPoint([question(1), reply(2), question(3), reply(4, { status: "streaming" })], false)).toBe(2);
    expect(newestBranchPoint([question(1), reply(2), question(3), toolStep(4)], false)).toBe(2);
    expect(newestBranchPoint([question(1), reply(2)], true)).toBeNull();
    expect(newestBranchPoint([question(1)], false)).toBeNull();
    expect(newestBranchPoint([], false)).toBeNull();
  });
});
