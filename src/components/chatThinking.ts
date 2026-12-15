// [0.5.0 B1.1] Shared Thinking toggle used by both the wide header button and the compact More menu.
import * as ipc from "../lib/ipc";
import { toErrorInfo, useApp } from "../store/app";

export function setThinking(chatId: number, next: boolean): void {
  const { openChat, showError } = useApp.getState();
  void ipc
    .setChatThinking(chatId, next)
    .then(() => openChat(chatId))
    .catch((e) => showError(toErrorInfo(e)));
}
