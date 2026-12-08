// Reading a reply aloud in the chat (0.3.0 Task W4, design 6.6): a reply is read as its plain
// words, sentence by sentence through `voice_speak` (with Settings → Voice's model, voice and
// speed), the next piece asked for while the current one plays, never more than one request
// takes (2,000 characters); one reply at a time, and one sound in the whole app; stopping cancels
// what is on its way; a failure is said under the reply, and no voice model opens Voice. With
// *Read replies aloud* on, a reply being written is read as its sentences arrive, never half of
// one, and a new send, Stop, a chat switch or leaving the chat stops it.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatDetail, MessageDto, TurnStreamEvent } from "../lib/types";

let emit: (e: TurnStreamEvent) => void = () => undefined;

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  getChat: vi.fn(),
  listChats: vi.fn(async () => []),
  sendMessage: vi.fn(),
  stopGeneration: vi.fn(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("../components/voice/api");

const api = await import("../components/voice/api");
const { models, PREFS } = await import("../components/voice/testing/fixtures");
const { READ_ALOUD } = await import("../lib/words");
const { useApp } = await import("./app");
const { useStudio } = await import("./studio");
const { playbackStarted, useVoice } = await import("./voice");
const readAloudTalk = await import("./readAloud");
const { followReplies, LIVE, readAloudAudio, readAloudLevel, readState, retryLive, useReadAloud } = readAloudTalk;
const { wav } = await import("../lib/testing/wav");
type ReadingEnd = import("./readAloud").ReadingEnd;

/** Each `voice_speak` asked, in order, answered when the test says. */
interface Asked {
  id: string;
  text: string;
  model: string | null;
  voice: unknown;
  answer(bytes?: ArrayBuffer): void;
  refuse(error: unknown): void;
}
let asked: Asked[] = [];
const said = () => asked.map((a) => a.text);
/** Each sentence asked for, in order, whatever the pieces it went in: the sentences of one line
 *  go in a piece with a space between them, the lines with a line break. */
const sentencesSaid = () => asked.flatMap((a) => a.text.split(/\n|(?<=[.!?…]) (?=\S)/u));

// The sound jsdom lacks: an `<audio>` that plays when asked and ends when the test says, and the
// `blob:` addresses made for each sound and let go.
let made: string[] = [];
let revoked: string[] = [];
const sounding = new WeakSet<HTMLMediaElement>();
const original = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };
let refusePlay: DOMException | null = null;

async function flush() {
  for (let i = 0; i < 30; i++) await Promise.resolve();
}

const audio = () => readAloudAudio()!;
async function ended() {
  sounding.delete(audio());
  audio().dispatchEvent(new Event("ended"));
  await flush();
}

const chat = (id: number, messages: MessageDto[] = []): ChatDetail => ({
  chat: {
    id,
    title: `Chat ${id}`,
    modelRef: "local:/m.gguf",
    systemPrompt: null,
    leafMessageId: null,
    createdAt: 0,
    updatedAt: 0,
    thinking: true,
    workingFolder: null,
  },
  messages,
});

function message(id: number, role: "user" | "assistant", text: string): MessageDto {
  return {
    id,
    parentId: id - 1,
    role,
    text,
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
    mentions: [],
  };
}

/** What the backend has stored for chat 1, as `get_chat` answers. */
let stored = chat(1);

const ENGINE_STOPPED = {
  code: "voice_engine_failed",
  message: "The voice engine stopped while it was speaking.",
  nextStep: "Try again. If it keeps happening, try a smaller model.",
  details: "",
};

let unfollow: () => void = () => undefined;

beforeEach(() => {
  asked = [];
  made = [];
  revoked = [];
  refusePlay = null;
  vi.mocked(api.voiceSpeak).mockImplementation(
    (id, text, model, voice) =>
      new Promise<ArrayBuffer>((resolve, reject) => {
        asked.push({ id, text, model, voice, answer: (bytes?: ArrayBuffer) => resolve(bytes ?? new ArrayBuffer(8)), refuse: reject });
      }),
  );
  vi.mocked(api.voiceSpeakCancel).mockResolvedValue(undefined);
  URL.createObjectURL = vi.fn(() => {
    made.push(`blob:read-${made.length + 1}`);
    return made[made.length - 1]!;
  });
  URL.revokeObjectURL = vi.fn((url: string) => void revoked.push(url));
  vi.spyOn(HTMLMediaElement.prototype, "paused", "get").mockImplementation(function (this: HTMLMediaElement) {
    return !sounding.has(this);
  });
  vi.spyOn(HTMLMediaElement.prototype, "play").mockImplementation(async function (this: HTMLMediaElement) {
    if (refusePlay) throw refusePlay;
    sounding.add(this);
    this.dispatchEvent(new Event("play"));
  });
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(function (this: HTMLMediaElement) {
    sounding.delete(this);
  });
  stored = chat(1);
  ipcMock.getChat.mockImplementation(async () => stored);
  ipcMock.sendMessage.mockImplementation((_opts: unknown, onEvent: (e: TurnStreamEvent) => void) => {
    emit = onEvent;
    return new Promise<void>(() => undefined);
  });
  ipcMock.stopGeneration.mockClear();
  useVoice.setState({ prefs: { ...PREFS, defaultModelId: "catalog:kokoro-82m" }, models: null, getModelsWhy: null });
  useApp.setState({ activeChatId: 1, detail: stored, generation: null, runningTurn: null, error: null });
  useStudio.setState({ view: "chat" });
  useReadAloud.setState({ reading: null, playing: false, failed: {} });
});

afterEach(() => {
  unfollow();
  unfollow = () => undefined;
  useReadAloud.getState().stop();
  URL.createObjectURL = original.create;
  URL.revokeObjectURL = original.revoke;
  vi.restoreAllMocks();
});

const REPLY = [
  "Lisbon sits on seven hills above the Tagus, and its old trams climb most of them all day long.",
  "Pack shoes that grip, because the pavements are polished stone and they shine after rain.",
  "Belém is a short tram ride west, with its tower, its monastery and the famous custard tarts.",
  "Alfama is the oldest quarter, a maze of narrow lanes, stairs and small squares with views.",
  "In the evening, find a small restaurant in Mouraria and listen to fado over a long dinner.",
  "Buy a rechargeable travel card at any metro station, since it works on trams and buses too.",
];

describe("reading a reply aloud", () => {
  it("reads its plain words, sentence by sentence, with Settings → Voice's model and voice, the next piece asked while the current one plays", async () => {
    useReadAloud.getState().play(5, `## Lisbon\n\n${REPLY.join(" ")}\n\n\`\`\`bash\ncurl x\n\`\`\``);
    await flush();
    expect(readState(useReadAloud.getState(), 5)).toBe("loading");
    // The voice starts soon: the first piece is a sentence, not the whole reply.
    expect(said()).toEqual(["Lisbon"]);
    // Model and voice left to the backend: Settings → Voice's.
    expect(asked[0]!.model).toBeNull();
    expect(asked[0]!.voice).toBeNull();
    asked[0]!.answer();
    await flush();
    expect(readState(useReadAloud.getState(), 5)).toBe("playing");
    expect(audio().paused).toBe(false);
    // The next piece is on its way while the first plays.
    expect(asked).toHaveLength(2);
    for (let i = 1; asked[i]; i++) {
      asked[i]!.answer();
      await flush();
      await ended();
    }
    await ended();
    expect(sentencesSaid()).toEqual(["Lisbon", ...REPLY, READ_ALOUD.codeBlock]);
    // Done: the button is back to Read aloud, and nothing is kept.
    expect(readState(useReadAloud.getState(), 5)).toBe("idle");
    expect(revoked.sort()).toEqual([...made].sort());
  });

  it("never asks for more than one request takes (2,000 characters), however long the reply", async () => {
    const long = Array.from({ length: 60 }, (_, i) => `Sentence number ${i + 1} is here to make this reply far longer than one request can take.`).join(" ");
    useReadAloud.getState().play(5, long);
    for (let i = 0; i < 40 && asked[i]; i++) {
      await flush();
      asked[i]!.answer();
      await flush();
      await ended();
    }
    expect(asked.length).toBeGreaterThan(2);
    for (const a of asked) expect(a.text.length).toBeLessThanOrEqual(2000);
    expect(sentencesSaid().join(" ")).toBe(long);
  });

  it("puts a space between the sentences of one paragraph and a line break between lines, so the engine cuts only where the reply does (Task WW1)", async () => {
    useReadAloud.getState().play(5, "Dr. Smith said hi. The U.S. Army agreed. They met at noon.\n\nThen they left.");
    await flush();
    for (let i = 0; asked[i]; i++) {
      asked[i]!.answer();
      await flush();
      await ended();
    }
    expect(said()).toEqual(["Dr. Smith said hi.", "The U.S. Army agreed. They met at noon.\nThen they left."]);
  });

  it("plays at the read-aloud speed of Settings → Voice, and follows a change while it reads", async () => {
    useVoice.setState({ prefs: { ...PREFS, readSpeed: 1.25 } });
    useReadAloud.getState().play(5, REPLY.join(" "));
    await flush();
    asked[0]!.answer();
    await flush();
    expect(audio().playbackRate).toBe(1.25);
    useVoice.setState({ prefs: { ...PREFS, readSpeed: 0.75 } });
    expect(audio().playbackRate).toBe(0.75);
  });

  it("stopping stops the sound, cancels the piece on its way, and lets every sound go", async () => {
    useReadAloud.getState().play(5, REPLY.join(" "));
    await flush();
    asked[0]!.answer();
    await flush();
    expect(asked).toHaveLength(2);
    useReadAloud.getState().stop();
    await flush();
    expect(audio().paused).toBe(true);
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked[1]!.id);
    expect(readState(useReadAloud.getState(), 5)).toBe("idle");
    expect(revoked).toEqual(made);
    // The cancelled request answers as cancelled: that is no failure.
    asked[1]!.refuse({ code: "voice_cancelled", message: "Stopped.", nextStep: "", details: "" });
    await flush();
    expect(readState(useReadAloud.getState(), 5)).toBe("idle");
    expect(useReadAloud.getState().failed).toEqual({});
  });

  it("reads one reply at a time: another reply's button stops the first", async () => {
    useReadAloud.getState().play(5, REPLY.join(" "));
    await flush();
    useReadAloud.getState().play(7, "Another reply.");
    await flush();
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked[0]!.id);
    expect(readState(useReadAloud.getState(), 5)).toBe("idle");
    expect(readState(useReadAloud.getState(), 7)).toBe("loading");
    expect(said()).toEqual([REPLY[0], "Another reply."]);
  });

  it("plays one sound in the whole app: reading pauses a Voice clip, and a clip starting stops the reading", async () => {
    const pauseClip = vi.fn();
    playbackStarted(pauseClip);
    useReadAloud.getState().play(5, REPLY.join(" "));
    await flush();
    expect(pauseClip).toHaveBeenCalled();
    asked[0]!.answer();
    await flush();
    playbackStarted(vi.fn());
    await flush();
    expect(audio().paused).toBe(true);
    expect(readState(useReadAloud.getState(), 5)).toBe("idle");
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked[1]!.id);
  });

  it("says a failure under the reply in the engine's words, and Try again reads it again", async () => {
    useReadAloud.getState().play(5, REPLY.join(" "));
    await flush();
    asked[0]!.refuse(ENGINE_STOPPED);
    await flush();
    expect(readState(useReadAloud.getState(), 5)).toBe("error");
    expect(useReadAloud.getState().failed["5"]).toEqual(ENGINE_STOPPED);
    useReadAloud.getState().play(5, REPLY.join(" "));
    await flush();
    expect(readState(useReadAloud.getState(), 5)).toBe("loading");
    expect(useReadAloud.getState().failed["5"]).toBeUndefined();
  });

  it("T5 I1: says how loud the piece playing is, from its WAV, at the element's time; 0 when nothing plays", async () => {
    expect(readAloudLevel()).toBe(0);
    let time = 0;
    useReadAloud.getState().play(5, "One sentence.");
    await flush();
    // 20 ms at 0.5, then 20 ms of silence.
    asked[0]!.answer(wav([...Array.from({ length: 480 }, (_, i) => (i % 2 ? 0.5 : -0.5)), ...new Array<number>(480).fill(0)]));
    await flush();
    vi.spyOn(audio(), "currentTime", "get").mockImplementation(() => time);
    expect(readAloudLevel()).toBeCloseTo(0.5, 2);
    time = 0.03;
    expect(readAloudLevel()).toBeCloseTo(0, 3);
    await ended();
    expect(readAloudLevel()).toBe(0);
  });

  it("T5 I1: a sound that is not plain 16-bit PCM has no level (null) while it plays", async () => {
    useReadAloud.getState().play(5, "One sentence.");
    await flush();
    asked[0]!.answer(wav([0, 0, 0, 0], { format: 3 }));
    await flush();
    expect(readAloudLevel()).toBeNull();
    await ended();
    expect(readAloudLevel()).toBe(0);
  });

  it("T5 N2: bytes the envelope cannot read still play; the level is unknown (null)", async () => {
    useReadAloud.getState().play(5, "One sentence.");
    await flush();
    // Not an ArrayBuffer: a DataView over it throws. The reading must not fail for its level.
    asked[0]!.answer(new Uint8Array(64).fill(7) as unknown as ArrayBuffer);
    await flush();
    expect(readState(useReadAloud.getState(), 5)).toBe("playing");
    expect(readAloudLevel()).toBeNull();
    await ended();
    expect(readAloudLevel()).toBe(0);
  });

  it("T5 I1: reading aloud plays through the <audio> element alone: no audio context is made", async () => {
    const made = vi.fn();
    vi.stubGlobal(
      "AudioContext",
      class {
        constructor() {
          made();
        }
      },
    );
    useReadAloud.getState().play(5, "One sentence.");
    await flush();
    asked[0]!.answer(wav(new Array<number>(960).fill(0.2)));
    await flush();
    readAloudLevel();
    await ended();
    expect(made).not.toHaveBeenCalled();
    vi.unstubAllGlobals();
  });

  it("says when the sound cannot be played", async () => {
    refusePlay = new DOMException("no", "NotSupportedError");
    useReadAloud.getState().play(5, "One sentence.");
    await flush();
    asked[0]!.answer();
    await flush();
    expect(readState(useReadAloud.getState(), 5)).toBe("error");
    expect(useReadAloud.getState().failed["5"]?.message).toBe(READ_ALOUD.cantPlay);
  });

  it("with no voice model, opens Voice and says why there, and reads nothing", async () => {
    const opened = vi.fn();
    window.addEventListener("app:open-voice", opened);
    useReadAloud.getState().play(5, "One sentence.");
    await flush();
    asked[0]!.refuse({ code: "voice_no_model", message: "No voice model.", nextStep: "", details: "" });
    await flush();
    expect(opened).toHaveBeenCalledTimes(1);
    expect(useVoice.getState().getModelsWhy).toBe(READ_ALOUD.noModel);
    expect(readState(useReadAloud.getState(), 5)).toBe("idle");
    // Known to have no model at all: Voice opens at once, and nothing is asked.
    useVoice.setState({ models: { ...models(), installed: [] } });
    asked = [];
    useReadAloud.getState().play(5, "One sentence.");
    await flush();
    expect(opened).toHaveBeenCalledTimes(2);
    expect(asked).toEqual([]);
    window.removeEventListener("app:open-voice", opened);
  });

  it("says so for a reply with no words to read", async () => {
    useReadAloud.getState().play(5, "<br>");
    await flush();
    expect(asked).toEqual([]);
    expect(useReadAloud.getState().failed["5"]?.message).toBe(READ_ALOUD.nothing);
  });
});

describe("Read replies aloud: the reply being written", () => {
  async function send() {
    void useApp.getState().send("Plan a day in Lisbon", null);
    await flush();
    emit({ type: "started", userMessageId: 4 });
    await flush();
  }

  it("is off at first: a reply being written is not read", async () => {
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "Lisbon is hilly. Trams help a lot. " });
    await flush();
    expect(asked).toEqual([]);
  });

  it("reads whole sentences as they arrive, never half of one, and the rest when the reply ends; then the stored reply shows the reading", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    unfollow = followReplies();
    await send();
    for (const piece of ["Lisbon is", " hilly. Tr", "ams help a", " lot. Pack **li", "ght** sh"]) {
      emit({ type: "content", text: piece });
      await flush();
    }
    expect(said()).toEqual(["Lisbon is hilly."]);
    expect(readState(useReadAloud.getState(), LIVE)).toBe("loading");
    asked[0]!.answer();
    await flush();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("playing");
    expect(said()).toEqual(["Lisbon is hilly.", "Trams help a lot."]);
    emit({ type: "content", text: "oes." });
    stored = chat(1, [message(4, "user", "Plan a day in Lisbon"), message(5, "assistant", "Lisbon is hilly. Trams help a lot. Pack **light** shoes.")]);
    emit({ type: "messageSaved", messageId: 5, role: "assistant" });
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(useApp.getState().generation).toBeNull();
    // The stored reply's own button shows it being read now.
    expect(readState(useReadAloud.getState(), 5)).toBe("playing");
    asked[1]!.answer();
    await flush();
    await ended();
    expect(said()).toEqual(["Lisbon is hilly.", "Trams help a lot.", "Pack light shoes."]);
    asked[2]!.answer();
    await flush();
    await ended();
    await ended();
    expect(readState(useReadAloud.getState(), 5)).toBe("idle");
  });

  // Task FW1 (Task VP2's review): its last queued sentences had no Stop: the reading left the
  // reply being written and went under no button.
  it("a reply that ends with nothing stored: what was queued is read to its end under the reply being written's Stop reading, then the reading ends", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two sentences here. Three" });
    await flush();
    asked[0]!.answer();
    await flush();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("playing");
    // It ends, and the chat as stored holds no reply for it.
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(useApp.getState().generation).toBeNull();
    // The sentences already queued are still read, under the reply being written's button...
    expect(readState(useReadAloud.getState(), LIVE)).toBe("playing");
    asked[1]!.answer();
    await flush();
    await ended();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("playing");
    asked[2]!.answer();
    await flush();
    await ended();
    expect(sentencesSaid()).toEqual(["One sentence here.", "Two sentences here.", "Three"]);
    await ended();
    // ...and then it is over: nothing is asked or played any more, and the button goes.
    expect(useReadAloud.getState().reading).toBeNull();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("idle");
    expect(asked).toHaveLength(3);
    expect(audio().paused).toBe(true);
  });

  it("a reply that ends with nothing stored: its Stop reading stops what is left of the queue", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two sentences here. Three" });
    await flush();
    asked[0]!.answer();
    await flush();
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    useReadAloud.getState().stop();
    await flush();
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked[1]!.id);
    expect(readState(useReadAloud.getState(), LIVE)).toBe("idle");
    expect(asked).toHaveLength(2);
  });

  it("a reply that ends with nothing stored: a failure of what is left is not said under a reply that is gone", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two sentences here. Three" });
    await flush();
    asked[0]!.answer();
    await flush();
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    asked[1]!.refuse(ENGINE_STOPPED);
    await flush();
    await ended();
    expect(useReadAloud.getState().reading).toBeNull();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("idle");
  });

  it("a reply that ends with nothing stored never moves its reading onto an older reply (0.3.0 VP2)", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    stored = chat(1, [message(2, "user", "Hello"), message(3, "assistant", "Hello there. How can I help?")]);
    useApp.setState({ detail: stored });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    asked[0]!.answer();
    await flush();
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(readState(useReadAloud.getState(), 3)).toBe("idle");
    // It stays the reply being written's while what was queued is read (Task FW1).
    expect(readState(useReadAloud.getState(), LIVE)).toBe("playing");
  });

  it("drops an attempt the app threw away, and reads the one that replaced it", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "Thrown away text. More of it" });
    await flush();
    expect(said()).toEqual(["Thrown away text."]);
    emit({ type: "discarded" });
    await flush();
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked[0]!.id);
    emit({ type: "content", text: "Fresh start. Then" });
    await flush();
    expect(said()).toEqual(["Thrown away text.", "Fresh start."]);
  });

  it("stops when Stop is pressed, and reads nothing more of that reply", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    void useApp.getState().stop(1);
    await flush();
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked[0]!.id);
    expect(readState(useReadAloud.getState(), LIVE)).toBe("idle");
    emit({ type: "content", text: " sentences. Three." });
    emit({ type: "finished", status: "stopped", message: null });
    await flush();
    expect(said()).toEqual(["One sentence here."]);
  });

  it("stops at a new send, also the reading of an older reply", async () => {
    unfollow = followReplies();
    useReadAloud.getState().play(3, REPLY.join(" "));
    await flush();
    await send();
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked[0]!.id);
    expect(readState(useReadAloud.getState(), 3)).toBe("idle");
  });

  it("stops when another chat is opened", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    useApp.setState({ activeChatId: 2, detail: chat(2) });
    await flush();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("idle");
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(asked[0]!.id);
  });

  it("stops when the chat is left for Studio or Voice", async () => {
    unfollow = followReplies();
    useReadAloud.getState().play(3, REPLY.join(" "));
    await flush();
    useStudio.getState().showVoice();
    await flush();
    expect(readState(useReadAloud.getState(), 3)).toBe("idle");
  });

  it("says a failure under the reply being written; Try again reads it from its start", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    asked[0]!.refuse(ENGINE_STOPPED);
    await flush();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("error");
    // Failed, it stops following: the next sentences do not hide the failure.
    emit({ type: "content", text: " sentences here. Three" });
    await flush();
    expect(asked).toHaveLength(1);
    retryLive();
    await flush();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("loading");
    expect(said()).toEqual(["One sentence here.", "One sentence here."]);
  });

  // Task WW1 (R2-11): the failure was dropped once the reply was stored, so a person who looked
  // away while it was written never learnt why nothing was read.
  it("moves a failure while the reply is written to the stored reply once it ends, with its words", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    stored = chat(1, [message(3, "assistant", "An older reply.")]);
    useApp.setState({ detail: stored });
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    asked[0]!.refuse(ENGINE_STOPPED);
    await flush();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("error");
    emit({ type: "content", text: " sentences here." });
    stored = chat(1, [
      message(3, "assistant", "An older reply."),
      message(4, "user", "Plan a day in Lisbon"),
      message(5, "assistant", "One sentence here. Two sentences here."),
    ]);
    emit({ type: "messageSaved", messageId: 5, role: "assistant" });
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(useApp.getState().generation).toBeNull();
    // Under the stored reply, not under the reply being written (gone) nor an older one.
    expect(readState(useReadAloud.getState(), LIVE)).toBe("idle");
    expect(readState(useReadAloud.getState(), 3)).toBe("idle");
    expect(readState(useReadAloud.getState(), 5)).toBe("error");
    expect(useReadAloud.getState().failed["5"]).toEqual(ENGINE_STOPPED);
    expect(asked).toHaveLength(1);
  });
});

describe("Talk mode (0.4.1): talkFollow, onReadingStarted, onReadingEnded", () => {
  const { talkFollow, onReadingStarted, onReadingEnded } = readAloudTalk;
  let starts: number[] = [];
  let ends: ReadingEnd[] = [];
  let unhear: (() => void)[] = [];

  beforeEach(() => {
    starts = [];
    ends = [];
    unhear = [onReadingStarted((c) => starts.push(c)), onReadingEnded((e) => ends.push(e))];
  });
  afterEach(() => {
    for (const u of unhear) u();
    talkFollow(false);
  });

  async function send() {
    void useApp.getState().send("Plan a day in Lisbon", null);
    await flush();
    emit({ type: "started", userMessageId: 4 });
    await flush();
  }
  async function finish(text: string | null) {
    stored = chat(1, [message(4, "user", "Plan a day in Lisbon"), ...(text === null ? [] : [message(5, "assistant", text)])]);
    if (text !== null) emit({ type: "messageSaved", messageId: 5, role: "assistant" });
    emit({ type: "finished", status: "complete", message: null });
    await flush();
  }

  it("reads the reply being written with Read replies aloud off, says when its sound starts, and when it was read to its end", async () => {
    talkFollow(true);
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "Lisbon is hilly. Trams" });
    await flush();
    expect(said()).toEqual(["Lisbon is hilly."]);
    expect(starts).toEqual([]);
    asked[0]!.answer();
    await flush();
    expect(starts).toEqual([1]);
    emit({ type: "content", text: " help." });
    await finish("Lisbon is hilly. Trams help.");
    await ended();
    expect(ends).toEqual([]);
    asked[1]!.answer();
    await flush();
    await ended();
    expect(ends).toEqual([{ chatId: 1, how: "read", error: null }]);
    // Said once.
    expect(starts).toEqual([1]);
  });

  it("a reply that ends with no words at all: nothing read", async () => {
    talkFollow(true);
    unfollow = followReplies();
    await send();
    await finish(null);
    expect(asked).toEqual([]);
    expect(ends).toEqual([{ chatId: 1, how: "nothing", error: null }]);
  });

  it("says a voice failure, with the engine's words", async () => {
    talkFollow(true);
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    asked[0]!.refuse(ENGINE_STOPPED);
    await flush();
    expect(ends).toEqual([{ chatId: 1, how: "failed", error: ENGINE_STOPPED }]);
    // Once: the end of the reply says nothing more.
    await finish("One sentence here. Two.");
    expect(ends).toHaveLength(1);
  });

  it("says it was stopped by stop(), before the sound started and while it plays", async () => {
    talkFollow(true);
    unfollow = followReplies();
    await send();
    useReadAloud.getState().stop();
    expect(ends).toEqual([{ chatId: 1, how: "stopped", error: null }]);
    await finish("Late words.");
    expect(ends).toHaveLength(1);
    expect(asked).toEqual([]);

    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    asked[0]!.answer();
    await flush();
    useReadAloud.getState().stop();
    expect(ends).toEqual([
      { chatId: 1, how: "stopped", error: null },
      { chatId: 1, how: "stopped", error: null },
    ]);
  });

  it("says how the reading ended before the state says nothing is read (Talk decides first)", async () => {
    talkFollow(true);
    unfollow = followReplies();
    let readingThen: unknown = "unset";
    unhear.push(onReadingEnded(() => (readingThen = useReadAloud.getState().reading)));
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    asked[0]!.refuse(ENGINE_STOPPED);
    await flush();
    expect(readingThen).toBe(LIVE);
    expect(useReadAloud.getState().reading).toBeNull();
  });

  it("says it was stopped by Stop", async () => {
    talkFollow(true);
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    void useApp.getState().stop(1);
    await flush();
    expect(ends).toEqual([{ chatId: 1, how: "stopped", error: null }]);
  });

  it("an attempt thrown away is not the end: the one that replaces it is read and ends the reading", async () => {
    talkFollow(true);
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "Thrown away text. More of it" });
    await flush();
    emit({ type: "discarded" });
    await flush();
    expect(ends).toEqual([]);
    emit({ type: "content", text: "Fresh start." });
    await finish("Fresh start.");
    for (const a of asked.slice(1)) a.answer();
    await flush();
    await ended();
    expect(ends).toEqual([{ chatId: 1, how: "read", error: null }]);
  });

  it("keeps reading when Read replies aloud is turned off meanwhile", async () => {
    useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
    talkFollow(true);
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    useVoice.setState({ prefs: { ...PREFS, readAloud: false } });
    await flush();
    expect(readState(useReadAloud.getState(), LIVE)).toBe("loading");
    expect(ends).toEqual([]);
  });

  it("with Talk off nothing is said, and a reply is read only with the setting on (0.4.0 as it was)", async () => {
    unfollow = followReplies();
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await finish("One sentence here. Two.");
    expect(asked).toEqual([]);
    expect(ends).toEqual([]);
    expect(starts).toEqual([]);
  });

  it("a reply not on screen (Talk on, the chat left) ends with nothing read once it ends", async () => {
    talkFollow(true);
    unfollow = followReplies();
    useStudio.setState({ view: "voice" });
    await send();
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    expect(asked).toEqual([]);
    await finish("One sentence here. Two.");
    expect(ends).toEqual([{ chatId: 1, how: "nothing", error: null }]);
  });
});
