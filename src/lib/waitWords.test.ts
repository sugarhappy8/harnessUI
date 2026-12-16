// [0.6.0 B6] Tests for waitLine, secondsLeft, and toolsJustRun.
import { describe, expect, it } from "vitest";
import type { MessageDto } from "./types";
import type { LiveTool } from "../store/app";
import { secondsLeft, toolsJustRun, waitLine } from "./waitWords";
import { CHAT_WORDS } from "./words";

function msg(id: number, role: MessageDto["role"], extra: Partial<MessageDto> = {}): MessageDto {
  return {
    id,
    parentId: id > 1 ? id - 1 : null,
    role,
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
    ...extra,
  };
}

describe("waitWords (0.6.0 B6)", () => {
  it("says Reading your message before any tool, and Reading what the tool found after one", () => {
    expect(waitLine({ loading: false, secondsLeft: null, reasoning: false, toolsDone: 0 })).toBe(
      "Reading your message",
    );
    expect(waitLine({ loading: false, secondsLeft: null, reasoning: false, toolsDone: 1 })).toBe(
      "Reading what the tool found",
    );
  });

  it("says Reading the results of 3 tools after three", () => {
    expect(waitLine({ loading: false, secondsLeft: null, reasoning: false, toolsDone: 3 })).toBe(
      "Reading the results of 3 tools",
    );
  });

  it("says Thinking while thinking is written", () => {
    expect(waitLine({ loading: false, secondsLeft: null, reasoning: true, toolsDone: 2 })).toBe("Thinking");
    expect(waitLine({ loading: true, secondsLeft: 20, reasoning: true, toolsDone: 2 })).toBe("Loading the model");
  });

  it("gives no estimate before 10 % and 2 s, then a rounded one", () => {
    // Under 10%
    expect(
      secondsLeft(
        [
          [0, 0.02],
          [3000, 0.09],
        ],
        null,
      ),
    ).toBeNull();
    // Under 2 s
    expect(
      secondsLeft(
        [
          [0, 0.02],
          [1500, 0.25],
        ],
        null,
      ),
    ).toBeNull();
    // 0.05 -> 0.25 in 4 s = 0.05/s -> 0.75 left = 15 s
    expect(
      secondsLeft(
        [
          [1000, 0.05],
          [5000, 0.25],
        ],
        null,
      ),
    ).toBe(15);
    // 0.0 -> ignored (< 0.01), first sample >= 0.01 is [2000, 0.02], at [6000, 0.22] => 0.05/s => 15.6s -> 15
    expect(
      secondsLeft(
        [
          [0, 0.0],
          [2000, 0.02],
          [6000, 0.22],
        ],
        null,
      ),
    ).toBe(15);
  });

  it("hides an estimate that jumps up by half or more", () => {
    // Rate yields ~30 s; lastShown was 20 s -> 30 >= 20 * 1.5 -> null
    expect(
      secondsLeft(
        [
          [0, 0.05],
          [3000, 0.135],
        ],
        20,
      ),
    ).toBeNull();
    // Rate yields ~25 s; lastShown was 20 s -> 25 < 30 -> shown
    expect(
      secondsLeft(
        [
          [0, 0.05],
          [3000, 0.15],
        ],
        20,
      ),
    ).toBe(25);
  });

  it("says about 1 minute left from 60 to 89 seconds, and minutes after", () => {
    // 0.05 -> 0.15 in 8.5 s => rate 0.1/8.5, left 0.85 => 72.25 s -> 60 s -> "About 1 minute left"
    const s1 = secondsLeft(
      [
        [0, 0.05],
        [8500, 0.15],
      ],
      null,
    );
    expect(s1).toBe(60);
    expect(CHAT_WORDS.wait.left(s1!)).toBe("About 1 minute left");
    expect(CHAT_WORDS.wait.left(60)).toBe("About 1 minute left");
    expect(CHAT_WORDS.wait.left(89)).toBe("About 1 minute left");
    expect(CHAT_WORDS.wait.left(90)).toBe("About 2 minutes left");
    expect(CHAT_WORDS.wait.left(120)).toBe("About 2 minutes left");
    expect(CHAT_WORDS.wait.left(20)).toBe("About 20 seconds left");
  });

  it("counts this turn's stored results and finished live tools, not earlier turns'", () => {
    const messages: MessageDto[] = [
      msg(1, "user", { text: "old" }),
      msg(2, "assistant", {
        toolCalls: [{ id: "old1", name: "read_file", arguments: {}, recovered: false }],
      }),
      msg(3, "tool", { toolResult: { callId: "old1", name: "read_file", status: "ok", text: "ok", imageCount: 0 } }),
      msg(4, "assistant", { text: "old answer" }),
      msg(5, "user", { text: "new" }),
      msg(6, "assistant", {
        toolCalls: [
          { id: "c1", name: "read_file", arguments: {}, recovered: false },
          { id: "c2", name: "search_web", arguments: {}, recovered: false },
        ],
      }),
      msg(7, "tool", { toolResult: { callId: "c1", name: "read_file", status: "ok", text: "ok", imageCount: 0 } }),
    ];
    const live: LiveTool[] = [
      { callId: "c1", name: "read_file", arguments: {}, recovered: false, status: "ok", decision: null, text: "ok", durationMs: 10, progress: "" },
      { callId: "c2", name: "search_web", arguments: {}, recovered: false, status: "ok", decision: null, text: "done", durationMs: 12, progress: "" },
      { callId: "c3", name: "list_dir", arguments: {}, recovered: false, status: "running", decision: null, text: "", durationMs: null, progress: "" },
    ];
    // since = 4 -> turn started after message 4. Stored c1 + finished live c2 (c1 deduplicated, c3 still running) = 2.
    expect(toolsJustRun(messages, 4, live)).toBe(2);
    // Before any tool in new turn: earlier turn's tool is not counted.
    expect(toolsJustRun(messages.slice(0, 5), 4, [])).toBe(0);
    expect(toolsJustRun(messages.slice(0, 5), null, [])).toBe(0);
  });
});
