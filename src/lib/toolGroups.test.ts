import { describe, expect, it } from "vitest";
import type { MessageDto, ToolCallDto } from "./types";
import { drawsMessage, stepPart, toolRuns } from "./toolGroups";

function step(id: number, over: Partial<MessageDto> = {}): MessageDto {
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

function call(id: string, name = "read_file"): ToolCallDto {
  return { id, name, arguments: { path: `${id}.txt` }, recovered: false };
}

describe("toolGroups (0.6.5 B7)", () => {
  it("groups two or more calls with no text between them, across steps", () => {
    const steps: MessageDto[] = [
      step(1, { role: "user", text: "Check the project" }),
      step(2, { toolCalls: [call("c1")] }),
      step(3, { role: "tool", toolResult: { callId: "c1", name: "read_file", status: "ok", text: "a", imageCount: 0 } }),
      step(4, { toolCalls: [call("c2"), call("c3")] }),
      step(5, { toolCalls: [call("c4")] }),
      step(6, { text: "All done." }),
    ];
    expect(drawsMessage(steps[0]!)).toBe(true);
    expect(drawsMessage(steps[1]!)).toBe(false);
    expect(drawsMessage(steps[5]!)).toBe(true);

    const runs = toolRuns(steps, []);
    expect(runs).toEqual([{ firstMessageId: 2, callIds: ["c1", "c2", "c3", "c4"] }]);
    expect(stepPart(runs, steps[1]!)).toEqual({ kind: "start", run: runs[0] });
    expect(stepPart(runs, steps[3]!)).toEqual({ kind: "inRun" });
    expect(stepPart(runs, steps[4]!)).toEqual({ kind: "inRun" });
    expect(stepPart(runs, steps[5]!)).toEqual({ kind: "own" });
  });

  it("ends a run at reply text, at thinking and at a user message", () => {
    const steps: MessageDto[] = [
      step(1, { role: "user", text: "Go" }),
      step(2, { toolCalls: [call("c1")] }),
      step(3, { toolCalls: [call("c2")] }),
      step(4, { text: "Halfway", toolCalls: [call("c3")] }),
      step(5, { toolCalls: [call("c4")] }),
      step(6, { reasoning: "Thinking hard", toolCalls: [call("c5")] }),
      step(7, { toolCalls: [call("c6")] }),
      step(8, { role: "user", text: "Next" }),
      step(9, { toolCalls: [call("c7")] }),
      step(10, { toolCalls: [call("c8")] }),
    ];
    const runs = toolRuns(steps, []);
    expect(runs).toEqual([
      { firstMessageId: 2, callIds: ["c1", "c2"] },
      { firstMessageId: 4, callIds: ["c3", "c4"] },
      { firstMessageId: 6, callIds: ["c5", "c6"] },
      { firstMessageId: 9, callIds: ["c7", "c8"] },
    ]);
  });

  it("leaves a single call alone", () => {
    const steps: MessageDto[] = [
      step(1, { role: "user", text: "Read one file" }),
      step(2, { toolCalls: [call("c1")] }),
      step(3, { text: "Here it is." }),
    ];
    const runs = toolRuns(steps, []);
    expect(runs).toEqual([]);
    expect(stepPart(runs, steps[1]!)).toEqual({ kind: "own" });
  });

  it("adds live calls to the run that reaches the end", () => {
    const steps: MessageDto[] = [
      step(1, { role: "user", text: "Work" }),
      step(2, { toolCalls: [call("c1")] }),
    ];
    expect(toolRuns(steps, ["c2"])).toEqual([{ firstMessageId: 2, callIds: ["c1", "c2"] }]);

    const afterText: MessageDto[] = [
      step(1, { role: "user", text: "Work" }),
      step(2, { text: "Starting now." }),
    ];
    expect(toolRuns(afterText, ["c1", "c2"])).toEqual([{ firstMessageId: null, callIds: ["c1", "c2"] }]);
    expect(toolRuns(afterText, ["c1"])).toEqual([]);
  });
});
