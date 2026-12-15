// [0.5.0 B5.3] Short-window Talk caption: last user message and the live or stored reply.
import { describe, expect, it } from "vitest";
import { lastExchange } from "./caption";

describe("lastExchange (0.5.0 B5.3)", () => {
  it("returns nulls on an empty chat", () => {
    expect(lastExchange([], null, 1)).toEqual({ said: null, reply: null });
  });

  it("picks the last user message and the reply after it, collapsing whitespace", () => {
    const messages = [
      { role: "user", text: "First question" },
      { role: "assistant", text: "First answer" },
      { role: "user", text: "Second\n  question\twith  spaces" },
      { role: "assistant", text: "Second\nanswer  here" },
    ] as const;
    expect(lastExchange(messages, null, 1)).toEqual({
      said: "Second question with spaces",
      reply: "Second answer here",
    });
  });

  it("prefers the live reply for the active chat over stored replies", () => {
    const messages = [
      { role: "user", text: "What time is it?" },
      { role: "assistant", text: "Old reply" },
    ] as const;
    expect(lastExchange(messages, { chatId: 5, text: "It is\n  noon now." }, 5)).toEqual({
      said: "What time is it?",
      reply: "It is noon now.",
    });
    // Live generation in another chat is ignored.
    expect(lastExchange(messages, { chatId: 9, text: "Other chat" }, 5)).toEqual({
      said: "What time is it?",
      reply: "Old reply",
    });
  });

  it("returns null reply when no assistant reply follows the newest user message yet", () => {
    const messages = [
      { role: "user", text: "Earlier" },
      { role: "assistant", text: "Earlier answer" },
      { role: "user", text: "Newest question" },
    ] as const;
    expect(lastExchange(messages, null, 1)).toEqual({
      said: "Newest question",
      reply: null,
    });
  });
});
