// [0.5.0 B1.1, 0.6.0 C18] Shared Thinking level menu helpers used by both the wide header button and compact More menu.
import * as ipc from "../lib/ipc";
import type { Chat, ChatThinkingLevel } from "../lib/types";
import { THINKING_HEADER } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";

export type ThinkingMenuKey = "off" | "short" | "medium" | "long" | "model";

export function thinkingMenuKey(chat: Pick<Chat, "thinking" | "thinkingLevel">): ThinkingMenuKey {
  if (!chat.thinking) return "off";
  if (chat.thinkingLevel === "short" || chat.thinkingLevel === "medium" || chat.thinkingLevel === "long") {
    return chat.thinkingLevel;
  }
  return "model";
}

export function thinkingLevelWord(key: ThinkingMenuKey, lowForOff: boolean): string {
  switch (key) {
    case "off":
      return lowForOff ? THINKING_HEADER.low : THINKING_HEADER.off;
    case "short":
      return THINKING_HEADER.short;
    case "medium":
      return THINKING_HEADER.medium;
    case "long":
      return THINKING_HEADER.long;
    case "model":
      return THINKING_HEADER.modelSetting;
  }
}

/** Draws the chat again with its new choice, unless another chat was opened meanwhile. */
async function reopen(chatId: number): Promise<void> {
  const { activeChatId, openChat } = useApp.getState();
  if (activeChatId === chatId) await openChat(chatId);
}

export function setThinking(chatId: number, next: boolean): void {
  const { showError } = useApp.getState();
  void ipc
    .setChatThinking(chatId, next)
    .then(() => reopen(chatId))
    .catch((e) => showError(toErrorInfo(e)));
}

export function setThinkingLevel(chatId: number, level: ChatThinkingLevel): void {
  const { showError } = useApp.getState();
  void ipc
    .setChatThinkingLevel(chatId, level)
    .then(() => reopen(chatId))
    .catch((e) => showError(toErrorInfo(e)));
}

