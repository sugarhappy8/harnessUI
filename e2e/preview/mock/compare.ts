// The answers of Compare answers (0.7.0 C10) for `?compare=reasoning` (1.1.0 V7): a column that
// shows its reasoning, and one that has only its reasoning so far, for a screenshot. Not part of
// the app; see README.md. Without the flag `answer_with` writes nothing, as before (ipc.ts).
import type { TurnStreamEvent } from "../../../src/lib/types";

/** The first model's reasoning, then its words (each piece is one event). */
const FIRST_REASONING = [
  "The question asks how to split the work. ",
  "I will name the two parts the queue needs, ",
  "then say which one runs first and why. ",
  "A scheduler that picks the next job keeps the workers busy. ",
  "Workers only run the jobs they are given, one at a time. ",
  "That is the order to explain.",
];
const FIRST_WORDS = [
  "Split the queue into two parts. ",
  "The scheduler picks the next job and keeps the order. ",
  "The workers take one job at a time and report back. ",
  "Start with the scheduler, then add the workers.",
];
/** The second model's reasoning: it is never followed by words, so the run waits there. */
const SECOND_REASONING = [
  "Start from the same question. ",
  "Keep the answer short, and check that every step is needed before writing the list. ",
  "The list should name the file that changes first, ",
  "and what a worker must not do while a job runs.",
];

/** Answers so far in this page: the first one is written in full, each later one stops at its reasoning. */
let answers = 0;

/** `answer_with` for `?compare=reasoning`: streams the answer's reasoning, and for the first
 *  answer its words and the saved message; the next answers keep to their reasoning. */
export function answerWithPreview(channel: { onmessage: (e: TurnStreamEvent) => void }): Promise<void> {
  const index = answers;
  answers += 1;
  const send = (e: TurnStreamEvent) => channel.onmessage(e);
  const pause = () => new Promise<void>((resolve) => window.setTimeout(resolve, 120));
  return (async () => {
    for (const text of index === 0 ? FIRST_REASONING : SECOND_REASONING) {
      await pause();
      send({ type: "reasoning", text });
    }
    if (index > 0) return new Promise<void>(() => undefined);
    for (const text of FIRST_WORDS) {
      await pause();
      send({ type: "content", text });
    }
    send({ type: "messageSaved", messageId: 9000 + index, role: "assistant" });
    send({ type: "finished", status: "done", message: null });
  })();
}
