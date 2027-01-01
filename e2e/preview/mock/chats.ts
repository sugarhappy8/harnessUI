// The chats the mocked backend holds, one per state of the chat screen (0.3.0 Task C2), and a
// reply that is written piece by piece when a message is sent.
//
// By chat (the sidebar's titles, mock/data.ts `CHATS`):
//   7 "Refactor the download queue"   a short exchange (mock/data.ts `chatDetail`, as before).
//                                     `?toolsrefused=1`: it is on a model of an endpoint whose server
//                                     turned the tools of connected servers down (0.5.0 A7.2)
//   6 "Lisbon in March: 4-day plan"   several turns; a long reply with headings, lists, a wide
//                                     table and a small one with a column set to the right, a
//                                     quote, a link and inline code; code blocks with a language
//                                     and without; a reply by a model the list does not hold, and
//                                     one stored before replies kept their model
//   5 "Vulkan or ROCm on a 7600?"     tool calls (done, failed), a reply's thinking, a reply that
//                                     no longer fitted (its notice and the choices that go with
//                                     it), then a reply cut off part-way (Continue and
//                                     Regenerate, 0.5.0 A3.2). `?toolong=1`: it ends at the reply
//                                     that no longer fitted (0.5.0 B3.3)
//   4 "Regex for nginx access logs"   what must not break the column: a very long word, a wide
//                                     table, a long line of code, right-to-left and mixed text
//   3 "Summarise the release notes"   the person's messages with a picture, a document and a
//                                     mention; a message with several versions
//   2 "Sourdough schedule"            a chat with no message yet
//
// Sending a message (or Regenerate) stores it and writes `REPLY` back in small pieces, as the app
// does. `?hold=1`: the reply stops part of the way and stays "being written", for a screenshot.
// `?unstored=1` (Task FW1): the reply is written to its end and nothing is stored for it, so the
// chat as stored holds no reply for it (with *Read replies aloud* on, what was queued is still
// read, under the reply being written's Stop reading).
//
// The message box's states (0.3.0 Task C3): `@` finds the files of `MENTIONS`. `?gap=1`: the app
// never answers whether a message's mentions can be read, so a message with a mention stays on
// its way (the gap between Enter and the message in the chat). `?refuse=1`: the app refuses every
// message, as it does when it cannot take one (the box keeps it, the chat says why).
// `?agent=run`: a reply first runs a command (with `hold=1` it keeps running). `?agent=ask`: a
// reply first asks to write a file, with an approval card, and goes on when it is answered.
// `?agent=many`: a reply runs three tools in a row (read, search, command); with `hold=1` the last
// tool keeps running, and with `hold=tools` all three finish and the reply waits before its first
// word.
// `?changes=12` (0.5.0 E1.1): the reply of *Vulkan or ROCm on a 7600?* changed that many files (two
// without it), so *Undo file changes* asks its question over a long list of them.
import { emit } from "@tauri-apps/api/event";
import type {
  ApprovalRequest,
  ChangedFile,
  ChatDetail,
  ErrorInfo,
  MentionCheck,
  MentionHit,
  MentionInput,
  MentionSearch,
  MessageDto,
  TurnStreamEvent,
} from "../../../src/lib/types";
import { chatDetail, CHATS } from "./data";

const MODEL_PATH = "/home/me/models/Qwen3-8B-Q4_K_M.gguf";
const QWEN = `local:${MODEL_PATH}`;
/** A model the chat's list does not hold (its endpoint was removed): named by its id. */
const GONE = "remote:9:anthropic/claude-sonnet-4.5";

const minutes = (n: number) => n * 60_000;

type Draft = Partial<MessageDto> & Pick<MessageDto, "id" | "role" | "text">;

/** A chat's messages: each answers the one before it, one minute apart. */
function thread(endsAt: number, drafts: Draft[]): MessageDto[] {
  return drafts.map((d, i) => ({
    parentId: i === 0 ? null : (drafts[i - 1]?.id ?? null),
    reasoning: null,
    status: "complete",
    modelRef: d.role === "assistant" ? QWEN : null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: d.role === "assistant" ? 40.6 : null,
    error: null,
    createdAt: endsAt - minutes(drafts.length - i),
    siblingIds: [d.id],
    imageIds: [],
    documents: [],
    toolCalls: [],
    toolResult: null,
    ...d,
  }));
}

const LISBON_PLAN = `# Lisbon in four days

March is mild (about 12 to 18 °C) and quiet, so you can walk most of it. Buy a \`Viva Viagem\` card at the first metro station: it works on trams, buses and the ferry.

## The plan at a glance

| Day | Morning | Afternoon | Evening |
| --- | --- | --- | --- |
| 1 | Alfama and the castle | Tram 28, the cathedral | Fado dinner |
| 2 | Belém: the tower and the monastery | Pastéis de Belém, MAAT | Sunset by the river |
| 3 | Day trip to Sintra | Pena Palace, Quinta da Regaleira | Back by 19:30 |
| 4 | Time Out Market | LX Factory, bookshops | Miradouro da Graça |

## Day by day

### Day 1: Alfama

- Start at **Miradouro de Santa Luzia** before the tour groups arrive.
- Walk up to the castle; the walls open at 09:00.
- Lunch near the cathedral, then ride tram 28 *towards* Estrela, not back.

### Day 2: Belém

1. Take tram 15E from Praça da Figueira.
2. See the monastery first; the queue is shortest before 10:00.
3. Eat the custard tarts warm, with cinnamon.

> If it rains, swap day 2 and day 4: the market and the bookshops are indoors.

## What it costs

| A day | Cost |
| :-- | --: |
| Food | 30 € |
| Trams, buses and the ferry | 7 € |
| One museum | 12 € |
| Coffee and a custard tart | 6 € |

That is about 55 € a day. The city's own guide has the opening hours: [visitlisboa.com](https://www.visitlisboa.com/en).`;

const LISBON_DAY_3 = `Here is day 3 as plain text:

\`\`\`
[ ] 08:10  Train from Rossio to Sintra (40 min)
[ ] 09:15  Bus 434 to Pena Palace
[ ] 12:30  Lunch in the old town
[ ] 14:00  Quinta da Regaleira
[ ] 18:40  Train back to Rossio
\`\`\`

And the trains, for your trip app:

\`\`\`json
{
  "line": "Sintra",
  "from": "Rossio",
  "departures": ["08:10", "08:40", "09:10"],
  "return": ["18:10", "18:40", "19:10"],
  "minutes": 40
}
\`\`\`

The \`departures\` are the weekday times; check them the day before.`;

const GPU_ANSWER = `For llama.cpp on an RX 7600, **Vulkan** is the one to use:

- It works with the stock driver, so there is nothing to install.
- Your notes measured 41 tokens a second with it, against 38 with ROCm.
- ROCm does not list the 7600 as supported, and broke after your last driver update.

I could not run \`vulkaninfo\` here, so the driver version is still unknown.`;

/** A word with no place to break it: a file's SHA-512, 128 characters. */
const LONG_WORD = "9f2c7a1e4b6d4c1a8e0f2d3b5a7c9e11".repeat(4);
const LONG_PATH = `/api/v1/downloads/qwen3-8b-q4_k_m.gguf?sha512=${LONG_WORD}`;

const REGEX_ANSWER = `Use one named group for each field. This is the whole expression on one line:

\`\`\`python
LINE = re.compile(r'^(?P<ip>\\S+) \\S+ (?P<user>\\S+) \\[(?P<time>[^\\]]+)\\] "(?P<method>[A-Z]+) (?P<path>\\S+) (?P<proto>[^"]+)" (?P<status>\\d{3}) (?P<bytes>\\d+|-) "(?P<referer>[^"]*)" "(?P<agent>[^"]*)"$')
\`\`\`

What each group takes:

| Group | Pattern | Takes | From your line | Can be empty | Notes |
| --- | --- | --- | --- | --- | --- |
| \`ip\` | \`\\S+\` | the client's address | 203.0.113.7 | no | also an IPv6 address |
| \`time\` | \`[^\\]]+\` | everything inside the brackets | 30/Nov/2026:06:25:14 +0000 | no | parse it with \`%d/%b/%Y:%H:%M:%S %z\` |
| \`path\` | \`\\S+\` | the path with its query | ${LONG_PATH} | no | split the query off with \`urlsplit\` |
| \`status\` | \`\\d{3}\` | the status code | 206 | no | |
| \`bytes\` | \`\\d+\\|-\` | the size sent | 1048576 | yes, as \`-\` | |

The path has no space in it, so \`\\S+\` is enough. The file's own check is one long word, \`${LONG_WORD}\`, and stays whole: ${LONG_WORD}`;

const ARABIC_QUESTION = "هل يمكنك شرح المجموعة path بالعربية؟ وماذا تعني S+\\ هنا؟";

const ARABIC_ANSWER = `بالتأكيد. المجموعة \`path\` تأخذ المسار كاملاً من السطر:

- \`\\S+\` تعني حرفاً واحداً أو أكثر ليس مسافة.
- المسار في nginx لا يحتوي على مسافات، لذلك يكفي هذا النمط.
- مثال: \`GET /api/v1/downloads HTTP/1.1\` يعطي \`/api/v1/downloads\`.

In English: \`\\S+\` is one or more characters that are not a space.`;

const NOTES_SUMMARY = `0.1.2 is about getting models into Studio:

1. Hugging Face search reads a repository's files and says whether Studio can run it.
2. A download can be paused, and picks up where it stopped.
3. LoRAs are listed with the model type they fit.

Nothing in them changes how a chat works.`;

const TOO_LONG: ErrorInfo = {
  code: "context_full",
  message: "This chat no longer fits in what the model can remember.",
  nextStep: "Start a new chat, or let the model remember more in Model settings.",
  details: "",
};

/** [0.5.0 A3.2] A reply that broke after some text (A3.1 stores it as `cut_off`): the text that
 *  arrived is kept, and the error says why it stopped and that Continue picks it up from there. */
const CUT_OFF_ANSWER = `Run the benchmark with the Vulkan build first, then with the ROCm one, and keep both logs. The two numbers that matter are the last lines of each:

- the speed of the prompt, in tokens a second,
- the speed of the answer, in tokens a second, and the`;

const CUT_OFF: ErrorInfo = {
  code: "cut_off",
  message: "The reply was cut off: the model engine stopped.",
  nextStep: "Choose Continue to pick up where it stopped, or regenerate to start again.",
  details: "the model stream ended before the reply was finished",
};

/** `?toolong=1` (0.5.0 B3.3): *Vulkan or ROCm on a 7600?* ends at its reply that no longer fitted, so
 *  that is its newest reply and offers Summarise (the notice offers it under the newest reply only).
 *  Left out, the question and the reply cut off part-way (A3.2) come after it. */
const TOO_LONG_LAST = new URLSearchParams(location.search).get("toolong") === "1";

/** `?toolname=long`: the first tool of *Vulkan or ROCm on a 7600?* has a long name of one word,
 *  as a tool of an MCP server has, so its card's header must cut the name, not its status (WW2). */
const NOTES_TOOL = new URLSearchParams(location.search).get("toolname") === "long" ? "github__list_pull_requests_for_repository" : "read_file";

/** The files the reply of *Vulkan or ROCm on a 7600?* changed: two, or `?changes=<n>` of them (the
 *  first two as ever, then made-up notes, created, edited and deleted in turn). */
function changedFiles(): ChangedFile[] {
  const wanted = Number(new URLSearchParams(location.search).get("changes") ?? 2);
  const files: ChangedFile[] = [
    { path: "/home/me/docs/gpu-notes.md", name: "gpu-notes.md", change: "edited", copy: true, trashed: false, undone: false },
    { path: "/home/me/docs/old-log.txt", name: "old-log.txt", change: "deleted", copy: true, trashed: true, undone: false },
  ];
  const kinds = ["created", "edited", "deleted"] as const;
  for (let i = files.length; i < wanted; i++) {
    const name = `benchmark-notes-${i - 1}.md`;
    const change = kinds[i % kinds.length]!;
    files.push({ path: `/home/me/docs/benchmarks/${name}`, name, change, copy: change !== "created", trashed: change === "deleted", undone: false });
  }
  return files.slice(0, Math.max(1, wanted));
}

const BUILDERS: Record<number, (endsAt: number) => MessageDto[]> = {
  6: (t) =>
    thread(t, [
      { id: 601, role: "user", text: "I have four days in Lisbon in March. Can you plan them? I like food, viewpoints and a bit of history." },
      { id: 602, role: "assistant", text: LISBON_PLAN, tokensPerSecond: 39.8 },
      { id: 603, role: "user", text: "Can you give me day 3 as a checklist I can paste into my notes, and the trains as JSON?" },
      { id: 604, role: "assistant", text: LISBON_DAY_3, modelRef: GONE, tokensPerSecond: 61.3 },
      { id: 605, role: "user", text: "Perfect, thanks!" },
      // Stored before replies kept their model: only the mark shows.
      { id: 606, role: "assistant", text: "You're welcome. Have a good trip, and bring a light rain jacket.", modelRef: null, tokensPerSecond: null },
    ]),
  5: (t) =>
    thread(t, [
      { id: 501, role: "user", text: "Which is faster for llama.cpp on my RX 7600: Vulkan or ROCm? Read my notes in the docs folder first." },
      {
        id: 502,
        role: "assistant",
        text: "I'll read your notes first.",
        toolCalls: [{ id: "call_notes", name: NOTES_TOOL, arguments: { path: "docs/gpu-notes.md" }, recovered: false }],
        // 0.4.0 B1: what this reply changed, for the "Undo file changes" row.
        changes: {
          files: changedFiles(),
          others: [],
          undone: false,
        },
      },
      {
        id: 503,
        role: "tool",
        text: "",
        toolResult: {
          callId: "call_notes",
          name: NOTES_TOOL,
          status: "ok",
          text: "# GPU notes\n\nVulkan: 41.2 tokens/s (Qwen3 8B, Q4_K_M, all 37 layers)\nROCm 6.2: 38.0 tokens/s, broke after the driver update of 12 Nov\n",
          imageCount: 0,
        },
      },
      {
        id: 504,
        role: "assistant",
        text: "",
        toolCalls: [{ id: "call_info", name: "run_command", arguments: { command: "vulkaninfo --summary" }, recovered: false }],
      },
      {
        id: 505,
        role: "tool",
        text: "",
        toolResult: { callId: "call_info", name: "run_command", status: "error", text: "sh: 1: vulkaninfo: not found\n(exit code 127)", imageCount: 0 },
      },
      {
        id: 506,
        role: "assistant",
        text: GPU_ANSWER,
        reasoning: "The notes give both numbers. Vulkan is faster and needs no set-up. The command failed, so I cannot name the driver.",
      },
      { id: 507, role: "user", text: "Now run the same benchmark with both and show me the full log." },
      { id: 508, role: "assistant", text: "", status: "error", error: TOO_LONG, tokensPerSecond: null },
      ...(TOO_LONG_LAST
        ? []
        : [
            // [0.5.0 A3.2] The newest reply broke after some text: its box offers Continue and Regenerate.
            { id: 509, role: "user" as const, text: "Just the last 40 lines of each log, then." },
            { id: 510, role: "assistant" as const, text: CUT_OFF_ANSWER, status: "error" as const, error: CUT_OFF, tokensPerSecond: null },
          ]),
    ]),
  4: (t) =>
    thread(t, [
      {
        id: 401,
        role: "user",
        text: `How do I match an nginx access log line and pull out the path? This is one of mine:\n203.0.113.7 - - [30/Nov/2026:06:25:14 +0000] "GET ${LONG_PATH} HTTP/1.1" 206 1048576 "-" "curl/8.9.1"`,
      },
      { id: 402, role: "assistant", text: REGEX_ANSWER },
      { id: 403, role: "user", text: ARABIC_QUESTION },
      { id: 404, role: "assistant", text: ARABIC_ANSWER },
    ]),
  3: (t) =>
    thread(t, [
      { id: 301, role: "user", text: "What is in this picture?", imageIds: [31] },
      { id: 302, role: "assistant", text: "A red fox, curled up asleep in the snow, with soft light behind it." },
      {
        id: 303,
        role: "user",
        text: "Summarise the release notes in three points.",
        siblingIds: [300, 303],
        documents: [{ id: 32, name: "release-notes-0.1.2.pdf" }],
        mentions: [
          { attachmentId: 33, label: "CHANGELOG.md", kind: "file", path: "/home/me/harnessUI/CHANGELOG.md", startLine: 1, endLine: 120, truncated: true },
        ],
      },
      { id: 304, role: "assistant", text: NOTES_SUMMARY, siblingIds: [304] },
    ]),
  2: () => [],
};

/** `?toolsrefused=1` (0.5.0 A7.2): *Refactor the download queue* is on `llama3.2`, a model of an
 *  endpoint on this computer's network (endpoint 3, no Cloud mark), whose server turned the tools of
 *  connected servers down. The app then remembers the model (`tools_refused_models` answers it), so
 *  the chat says so above its message box, with *Try tools again*. Left out, the chat is on the
 *  local model as before and no server has refused. */
const TOOLS_REFUSED = new URLSearchParams(location.search).get("toolsrefused") === "1";
const REFUSED_MODEL = "remote:3:llama3.2";
/** The models the mocked app remembers as refused to start with (`tools_refused_models`). */
export const REFUSED_MODELS: readonly string[] = TOOLS_REFUSED ? [REFUSED_MODEL] : [];

/** The chats made so far, kept so a sent message stays in its chat. */
const made = new Map<number, ChatDetail>();

const query = new URLSearchParams(location.search);
const holdParam = query.get("hold");
const hold = holdParam === "1";
const holdTools = holdParam === "tools";
const gap = query.get("gap") === "1";
const refuse = query.get("refuse") === "1";
const agent = query.get("agent");
const unstored = query.get("unstored") === "1";
/** `?longchat=1000` (0.6.5 D6.1): seeds chat 7 with that many messages (including tool steps and
 *  20 branches), and streams a reply with 300 saved steps via `messageSaved`. */
const longchatCount = Math.max(0, Number(query.get("longchat") || "0") || 0);
const longchatSteps = Math.max(1, Number(query.get("steps") || "300") || 300);

function buildLongChat(endsAt: number, count: number): MessageDto[] {
  const drafts: Draft[] = [];
  for (let i = 0; i < count; i++) {
    const id = 10_000 + i;
    const mod = i % 4;
    const branched = i > 0 && i % 50 === 0;
    const siblingIds = branched ? [id - 10_000 + 90_000, id] : [id];
    if (mod === 0) {
      drafts.push({ id, role: "user", text: `Step ${Math.floor(i / 4) + 1}: check module ${i % 17}.`, siblingIds });
    } else if (mod === 1) {
      drafts.push({
        id,
        role: "assistant",
        text: "",
        toolCalls: [{ id: `long_call_${id}`, name: "read_file", arguments: { path: `src/mod_${i % 17}.ts` }, recovered: false }],
        tokensPerSecond: null,
        siblingIds,
      });
    } else if (mod === 2) {
      drafts.push({
        id,
        role: "tool",
        text: "",
        toolResult: {
          callId: `long_call_${id - 1}`,
          name: "read_file",
          status: "ok",
          text: `// src/mod_${(i - 1) % 17}.ts\nexport const n = ${i};\n`,
          imageCount: 0,
        },
        siblingIds,
      });
    } else {
      drafts.push({
        id,
        role: "assistant",
        text: `Checked module ${(i - 3) % 17} (turn ${Math.floor(i / 4) + 1}); invariants hold.`,
        siblingIds,
      });
    }
  }
  return thread(endsAt, drafts);
}

/** The mock's own record of chat `id`, made the first time it is asked for. */
function kept(id: number): ChatDetail {
  let detail = made.get(id);
  if (!detail) {
    const build = BUILDERS[id];
    const plain = chatDetail(id);
    const summary = CHATS.find((c) => c.id === id);
    const messages =
      longchatCount > 0 && id === 7
        ? buildLongChat(summary?.updatedAt ?? Date.now(), longchatCount)
        : build && summary
          ? build(summary.updatedAt)
          : plain.messages;
    detail = { ...plain, chat: { ...plain.chat, leafMessageId: messages[messages.length - 1]?.id ?? null }, messages };
    // [0.5.0 A7.2] The chat and each reply of it name the model of the endpoint.
    if (TOOLS_REFUSED && id === 7) {
      detail = {
        ...detail,
        chat: { ...detail.chat, modelRef: REFUSED_MODEL },
        messages: detail.messages.map((m) => (m.modelRef ? { ...m, modelRef: REFUSED_MODEL } : m)),
      };
    }
    made.set(id, detail);
  }
  return detail;
}

/** What `get_chat` answers: a new object each time, as the app's answer is. */
export function chatFor(id: number): ChatDetail {
  const detail = kept(id);
  return { ...detail, chat: { ...detail.chat }, messages: [...detail.messages] };
}

/** [1.1.0 V4] What `list_chats` finds in the messages of chat `id`, as the app does: the words
 *  around the search in the newest message with every word of it, or null. A chat that has no
 *  messages of its own here (all but the ones above, and those written in) is not looked in. */
export function snippetIn(id: number, search: string): string | null {
  if (!BUILDERS[id] && !made.has(id)) return null;
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const text = kept(id)
    .messages.map((m) => m.text)
    .findLast((t) => words.every((w) => t.toLowerCase().includes(w)));
  if (text === undefined) return null;
  const places = [search.trim().toLowerCase(), ...words].map((w) => text.toLowerCase().indexOf(w));
  const start = Math.max(0, (places.find((at) => at >= 0) ?? 0) - 30);
  const end = start + 100;
  return `${start > 0 ? "…" : ""}${text.slice(start, end).replace(/\s+/g, " ")}${end < text.length ? "…" : ""}`;
}

/** [1.1.0 V4] What `fork_chat` does: chat `newId` gets copies of the messages of `id` up to `upTo`,
 *  with ids of their own (above 1000, as those of every chat made here). */
export function branchInto(newId: number, id: number, upTo: number) {
  const from = kept(id);
  const path = from.messages.slice(0, from.messages.findIndex((m) => m.id === upTo) + 1);
  const messages = path.map((m, i) => {
    const copy = newId * 1000 + i;
    return { ...m, id: copy, parentId: i === 0 ? null : copy - 1, siblingIds: [copy] };
  });
  made.set(newId, { ...from, chat: { ...from.chat, id: newId, leafMessageId: messages.at(-1)?.id ?? null }, messages });
}

/** Updates a reply's undone flag in the preview mock so Undo -> Redo round-trips like the app. */
export function setReplyUndone(chatId: number, firstMessageId: number, undone: boolean) {
  const detail = kept(chatId);
  detail.messages = detail.messages.map((m) =>
    m.id === firstMessageId && m.changes
      ? {
          ...m,
          changes: {
            ...m.changes,
            undone,
            files: m.changes.files.map((f) => ({ ...f, undone })),
          },
        }
      : m,
  );
}

/** [0.6.5 D6.2] What `get_messages_after` answers: messages strictly after `afterId` on the
 *  current path, or a `pathChanged` error if `afterId` is not on the path. */
export function messagesAfter(id: number, afterId: number): { messages: MessageDto[]; parentSiblingIds: number[] } {
  const detail = kept(id);
  const idx = detail.messages.findIndex((m) => m.id === afterId);
  if (idx === -1) {
    throw {
      code: "pathChanged",
      message: "The chat's branch changed while reading new messages.",
      nextStep: "",
      details: "",
    };
  }
  return {
    messages: detail.messages.slice(idx + 1),
    parentSiblingIds: [...(detail.messages[idx]?.siblingIds ?? [afterId])],
  };
}

// ---- a reply being written ----------------------------------------------------------------------

/** What every sent message is answered with. */
const REPLY = `Here is a schedule that fits a working day.

## The day before

1. **08:00** Feed the starter: 20 g starter, 40 g flour, 40 g water.
2. **18:00** Mix the dough and let it rest for 30 minutes.
3. **18:30 to 21:30** Fold it four times, 45 minutes apart.

| Step | When | How long |
| --- | --- | --- |
| Feed | 08:00 | 10 hours |
| Bulk rise | 18:30 | 3 to 4 hours |
| Cold proof | 22:00 | overnight |

> The dough is ready to shape when it has grown by half and wobbles like jelly.

## Baking day

Heat the oven to \`250 °C\` with the pot inside, then:

\`\`\`text
20 min  lid on   250 °C
25 min  lid off  220 °C
\`\`\`

Let it cool for an hour before you cut it.`;

/** `?hold=1`: how much of `REPLY` is written before it stops and stays being written. */
const HOLD_AT = REPLY.indexOf("## Baking day") + 40;

/** The reply on its way: ended by `stopReply`. */
let writing: { stop(): void } | null = null;

// ---- the message box ----------------------------------------------------------------------------

const FOLDER = "/home/me/harnessUI";
/** What `@` finds in the chat's folder. */
const MENTIONS: MentionHit[] = [
  { kind: "file", label: "src/store/drafts.ts", path: `${FOLDER}/src/store/drafts.ts` },
  {
    kind: "function",
    label: "src/store/drafts.ts#editDraft",
    path: `${FOLDER}/src/store/drafts.ts`,
    symbol: "editDraft",
    line: 41,
    endLine: 58,
  },
  { kind: "file", label: "src/components/Composer.tsx", path: `${FOLDER}/src/components/Composer.tsx` },
  { kind: "file", label: "CHANGELOG.md", path: `${FOLDER}/CHANGELOG.md` },
];

/** `search_mentions`: the files and definitions whose label holds `text`. */
export function searchMentions(text: string): MentionSearch {
  const hits = MENTIONS.filter((h) => h.label.toLowerCase().includes(text.toLowerCase()));
  return { hits, indexing: false, files: 214, folders: 1 };
}

/** `resolve_mentions`: each mention can be read; with `?gap=1` the answer never comes. */
export function resolveMentions(mentions: MentionInput[]): Promise<MentionCheck[]> {
  if (gap) return new Promise(() => undefined);
  return Promise.resolve(
    mentions.map((m) => ({
      label: m.symbol ? `${m.path}#${m.symbol}` : m.path,
      kind: m.kind ?? "file",
      startLine: 1,
      endLine: 60,
      totalLines: 60,
      truncated: false,
    })),
  );
}

/** `?refuse=1`: why the app does not take a message (the app's words for a chat whose pinned
 *  text no longer fits). */
const REFUSED: ErrorInfo = {
  code: "pinned_do_not_fit",
  message: "The pinned text does not fit in what the model can remember.",
  nextStep: "Unpin something, or give the model more memory in Model settings.",
  details: "",
};

// ---- a reply that calls a tool first (`?agent=`) ------------------------------------------------

/** The answer to the approval card a reply waits for. */
let answer: ((decision: string) => void) | null = null;

/** `resolve_approval`: the card's answer goes to the reply that asked. */
export function answerApproval(decision: string) {
  answer?.(decision);
  answer = null;
}

const NOTES_FILE = "/home/me/notes/sourdough.md";
const NOTES_TEXT = "# Sourdough schedule\n\n08:00  feed the starter\n18:00  mix, rest 30 min\n18:30  four folds, 45 min apart\n22:00  shape, then the fridge overnight\n";
const TEST_LOG = [
  "> harnessui@0.3.0 test",
  "> vitest run src/store",
  "",
  " ✓ src/store/drafts.test.ts (14 tests) 61ms",
  " ✓ src/store/app.test.ts (88 tests) 412ms",
  " ✓ src/store/voice.test.ts (31 tests) 209ms",
].join("\n");

/** A tool the reply calls before it answers: what it is, and what it gives back. */
interface Call {
  callId: string;
  name: string;
  arguments: Record<string, unknown>;
  /** Its output, line by line while it runs. */
  lines: string[];
  /** The approval card it waits for first, if any. */
  ask: Omit<ApprovalRequest, "chatId"> | null;
}

const CALLS: Record<string, Call> = {
  run: {
    callId: "call_tests",
    name: "run_command",
    arguments: { command: "npm test -- src/store" },
    lines: TEST_LOG.split("\n"),
    ask: null,
  },
  ask: {
    callId: "call_write",
    name: "write_file",
    arguments: { path: NOTES_FILE, content: NOTES_TEXT },
    lines: [`Wrote ${NOTES_FILE} (${NOTES_TEXT.length} bytes).`],
    ask: {
      id: "ask-write",
      callId: "call_write",
      server: "files",
      tool: "write_file",
      summary: `Create ${NOTES_FILE} (${NOTES_TEXT.length} bytes)`,
      preview: NOTES_TEXT.trimEnd()
        .split("\n")
        .map((l) => `+${l}`)
        .join("\n"),
      card: "grantable",
      reason: "normal",
    },
  },
  internet: {
    callId: "call_curl",
    name: "run_command",
    arguments: { command: "curl -I https://example.com", internet: true },
    lines: ["HTTP/2 200", "content-type: text/html; charset=UTF-8"],
    ask: {
      id: "ask-internet",
      callId: "call_curl",
      server: "terminal",
      tool: "run_command",
      summary: "Run command: curl -I https://example.com",
      preview: "curl -I https://example.com",
      card: "onceOnly",
      reason: "needsInternet",
    },
  },
};

/** [0.6.5 B7.1] Three consecutive tools for `?agent=many` (read, search, command). */
const MANY_CALLS: Call[] = [
  {
    callId: "call_many_read",
    name: "read_file",
    arguments: { path: "src/lib/layout.ts" },
    lines: ["export function useWide(): boolean { return true; }"],
    ask: null,
  },
  {
    callId: "call_many_search",
    name: "search_files",
    arguments: { query: "useWide" },
    lines: ["src/components/ChatView.tsx:54:import { useWide } from '../lib/useWide';"],
    ask: null,
  },
  {
    callId: "call_many_cmd",
    name: "run_command",
    arguments: { command: "npm test -- src/store" },
    lines: TEST_LOG.split("\n"),
    ask: null,
  },
];

/** Runs `call` for chat `chatId` as the app's agent does: started, asked (when it asks),
 *  its output, finished. With `holdHere` it never finishes. Answers its status: "ok" or
 *  "denied". */
async function runTool(
  chatId: number,
  call: Call,
  send: (e: TurnStreamEvent) => void,
  holdHere: boolean = hold,
): Promise<string> {
  send({ type: "toolStarted", callId: call.callId, name: call.name, arguments: call.arguments, recovered: false });
  let decision = "allowOnce";
  if (call.ask) {
    const card: ApprovalRequest = { ...call.ask, chatId };
    decision = await new Promise<string>((resolve) => {
      answer = resolve;
      void emit("approval-request", card);
    });
  }
  const pause = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));
  if (decision === "deny") {
    send({ type: "toolFinished", callId: call.callId, name: call.name, status: "denied", text: "Denied.", decision: "Denied by you", durationMs: 0, ui: null });
    return "denied";
  }
  let output = "";
  for (const line of call.lines) {
    await pause(120);
    output += `${line}\n`;
    send({ type: "toolProgress", callId: call.callId, text: `${line}\n` });
  }
  if (holdHere) await new Promise(() => undefined);
  const decided =
    decision === "allowInternetOnce"
      ? "Allowed once with internet"
      : decision === "allowForChat"
        ? "Allowed for this chat"
        : call.ask
          ? "Allowed once"
          : "Allowed by your settings";
  send({ type: "toolFinished", callId: call.callId, name: call.name, status: "ok", text: output, decision: decided, durationMs: 1840, ui: null });
  return "ok";
}

/** `send_message` and `regenerate`: stores `text` as the person's message (`null`: none, the
 *  reply to the chat's last message is written again), then writes the reply in pieces to
 *  `channel` and stores it. Ends when the reply is stored. */
export function writeReply(
  chatId: number,
  text: string | null,
  channel: { onmessage: (e: TurnStreamEvent) => void },
): Promise<void> {
  // `?refuse=1`: nothing is stored, and the app says why.
  if (refuse) return Promise.reject(REFUSED);
  const detail = kept(chatId);
  let nextId = Math.max(1000, ...detail.messages.map((m) => m.id)) + 1;
  /** Stores a message as the answer to the chat's last one, and gives its id. */
  const store = (m: Omit<Draft, "id">): number => {
    const id = nextId++;
    const [stored] = thread(Date.now() + minutes(1), [{ ...m, id }]);
    const parentId = detail.messages[detail.messages.length - 1]?.id ?? null;
    if (stored) detail.messages = [...detail.messages, { ...stored, parentId }];
    detail.chat = { ...detail.chat, leafMessageId: id };
    return id;
  };
  const userId = text === null ? null : store({ role: "user", text });
  const send = (e: TurnStreamEvent) => channel.onmessage(e);
  send({ type: "started", userMessageId: userId });
  // `?longchat=1000`: stream `longchatSteps` (default 300) saved tool steps via `messageSaved`.
  if (longchatCount > 0) {
    return (async () => {
      let stopped = false;
      writing = {
        stop: () => {
          stopped = true;
        },
      };
      for (let step = 0; step < longchatSteps && !stopped; step++) {
        const callId = `long_step_${step}`;
        const path = `src/step_${step % 25}.ts`;
        send({ type: "toolStarted", callId, name: "read_file", arguments: { path }, recovered: false });
        send({
          type: "toolFinished",
          callId,
          name: "read_file",
          status: "ok",
          text: `Checked ${path} (step ${step + 1}).`,
          decision: "Allowed by your settings",
          durationMs: 2,
          ui: null,
        });
        const asked = store({
          role: "assistant",
          text: "",
          toolCalls: [{ id: callId, name: "read_file", arguments: { path }, recovered: false }],
          tokensPerSecond: null,
        });
        send({ type: "messageSaved", messageId: asked, role: "assistant" });
        const result = store({
          role: "tool",
          text: "",
          toolResult: { callId, name: "read_file", status: "ok", text: `Checked ${path}.`, imageCount: 0 },
        });
        send({ type: "messageSaved", messageId: result, role: "tool" });
        if (step % 10 === 9) {
          await new Promise<void>((r) => window.setTimeout(r, 0));
        }
      }
      if (stopped) {
        writing = null;
        send({ type: "finished", status: "stopped", message: null });
        return;
      }
      await writeText(send, store);
    })();
  }
  // `?agent=many`: three tools in a row; `hold=1` holds on the last tool, `hold=tools` waits
  // after all three finish before the reply's first word.
  if (agent === "many") {
    return (async () => {
      for (let idx = 0; idx < MANY_CALLS.length; idx++) {
        const c = MANY_CALLS[idx]!;
        const status = await runTool(chatId, c, send, hold && idx === MANY_CALLS.length - 1);
        const asked = store({
          role: "assistant",
          text: "",
          toolCalls: [{ id: c.callId, name: c.name, arguments: c.arguments, recovered: false }],
          tokensPerSecond: null,
        });
        send({ type: "messageSaved", messageId: asked, role: "assistant" });
        const output = status === "ok" ? c.lines.join("\n") : "Denied.";
        const result = store({
          role: "tool",
          text: "",
          toolResult: { callId: c.callId, name: c.name, status, text: output, imageCount: 0 },
        });
        send({ type: "messageSaved", messageId: result, role: "tool" });
      }
      if (holdTools) await new Promise(() => undefined);
      await writeText(send, store);
    })();
  }
  // `?agent=`: a tool first, stored as the reply's first step with its result.
  const call = agent ? CALLS[agent] : undefined;
  const first = call
    ? runTool(chatId, call, send).then((status) => {
        const asked = store({
          role: "assistant",
          text: "",
          toolCalls: [{ id: call.callId, name: call.name, arguments: call.arguments, recovered: false }],
          tokensPerSecond: null,
        });
        send({ type: "messageSaved", messageId: asked, role: "assistant" });
        const output = status === "ok" ? call.lines.join("\n") : "Denied.";
        const result = store({
          role: "tool",
          text: "",
          toolResult: { callId: call.callId, name: call.name, status, text: output, imageCount: 0 },
        });
        send({ type: "messageSaved", messageId: result, role: "tool" });
      })
    : Promise.resolve();
  return first.then(() => (holdTools ? new Promise(() => undefined) : writeText(send, store)));
}

/** Writes `REPLY` in pieces through `send` and stores it with `store`; ends when it is stored. */
function writeText(send: (e: TurnStreamEvent) => void, store: (m: Omit<Draft, "id">) => number): Promise<void> {
  return new Promise<void>((resolve) => {
    let at = 0;
    const end = (status: MessageDto["status"]) => {
      window.clearInterval(timer);
      writing = null;
      if (!unstored) {
        const id = store({ role: "assistant", text: REPLY.slice(0, at), status });
        send({ type: "messageSaved", messageId: id, role: "assistant" });
      }
      send({ type: "finished", status, message: null });
      resolve();
    };
    // About 40 pieces a second, a few characters each, as a local model writes.
    const timer = window.setInterval(() => {
      const until = hold ? HOLD_AT : REPLY.length;
      if (at >= until) {
        if (!hold) end("complete");
        return;
      }
      const piece = REPLY.slice(at, Math.min(until, at + 4));
      at += piece.length;
      send({ type: "content", text: piece });
      if (at % 40 < 4) {
        const written = Math.round(at / 4);
        send({ type: "usage", promptTokens: 412, completionTokens: written, tokensPerSecond: 40.6, contextUsed: 412 + written, nCtx: 16384 });
      }
    }, 25);
    writing = { stop: () => end("stopped") };
  });
}

/** `stop_generation`: the reply stops where it is and is stored as stopped. */
export function stopReply() {
  writing?.stop();
}
