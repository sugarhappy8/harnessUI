import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { article, CANT_OPEN, cantOpenCardTip, cantOpenReason, refusedFileWords, updateLine } from "./words";
import type { UpdateStatus } from "./types";
import { APP_NAME } from "./app";

// The one set of words for a model whose kind this version of the app cannot open yet. Every
// screen that shows such a model (the search card, the repository page, Installed, Compare)
// takes its words from here, so the owner reads the same few true sentences everywhere.

/** Every plain string in the block, with the functions called on a sample. */
function everyPhrase(): string[] {
  const out: string[] = [];
  const walk = (value: unknown) => {
    if (typeof value === "string") out.push(value);
    else if (typeof value === "function") out.push(String((value as (a: string) => unknown)("sample")));
    else if (value && typeof value === "object") Object.values(value).forEach(walk);
  };
  walk(CANT_OPEN);
  out.push(cantOpenCardTip("sample"));
  return out;
}

describe("the words for a model this version can't open yet", () => {
  it("says what is wrong, and that nothing is wrong with the person's computer", () => {
    expect(CANT_OPEN.short).toBe("Can't open yet");
    expect(CANT_OPEN.title).toBe("This version can't open this model yet");
    expect(CANT_OPEN.body.before("sample") + "sample" + CANT_OPEN.body.after).toBe(
      `It is a “sample” model. The model runner in this version of ${APP_NAME} does not know that kind yet. Nothing is wrong with your computer.`,
    );
    // A file with no kind has a next step of its own: no update changes what it is.
    expect(CANT_OPEN.noKind).toBe(
      "This file does not say what kind of model it is, so this version can't open it. Pick another file.",
    );
  });

  it("says what to do next, and promises only what is true", () => {
    expect(CANT_OPEN.next).toBe(
      `Newer versions of ${APP_NAME} come with a newer model runner, and the model may work then. Download is switched off until then.`,
    );
    expect(CANT_OPEN.check).toBe("Check for updates");
    // "may work", never "will": nobody knows what a later version knows.
    for (const text of everyPhrase()) expect(text).not.toMatch(/\bwill (work|open|load)\b/i);
  });

  it("names no memory figure and offers no download for a model that cannot open", () => {
    expect(CANT_OPEN.memory).toBe("Memory use is worked out once this version can open the model.");
    expect(CANT_OPEN.compareFit).toBe("Not checked. This version can't open this model yet.");
    // A file with no kind is not "yet" either.
    expect(CANT_OPEN.compareNoKind).toBe("Not checked. This file does not say what kind of model it is.");
    for (const text of everyPhrase()) expect(text).not.toMatch(/download anyway|fits|too large/i);
  });

  it("puts the kind's name, which is the file's own text, between two halves of a sentence", () => {
    expect(CANT_OPEN.row.before + "sample" + CANT_OPEN.row.after).toBe(
      `Can't open yet: this version of ${APP_NAME} does not know the “sample” kind of model. A newer version may open it.`,
    );
    expect(cantOpenCardTip("sample")).toBe(
      `From the listing: this version of ${APP_NAME} may not know this kind of model (“sample”). Open it to check.`,
    );
  });

  it("words what an update check found, for a model that still cannot open", () => {
    expect(CANT_OPEN.latest("0.2.1")).toBe(
      "You have the latest version (0.2.1). It can't open this model yet, so check again later.",
    );
    expect(CANT_OPEN.noUpdates).toBe(
      "This copy can't update itself. New versions are on the project's GitHub releases page.",
    );
    expect(CANT_OPEN.checking).toBe("Checking for updates…");
  });

  it("tells the person which button to click again, on the page that has that button", () => {
    const failed: UpdateStatus = {
      configured: true,
      autoCheck: false,
      currentVersion: "0.2.1",
      checking: false,
      checked: false,
      downloading: null,
      available: null,
      ready: null,
      error: "Could not reach github.com.",
    };
    // Settings keeps its own words ...
    expect(updateLine(failed)).toBe("Could not reach github.com. Click Check now to try again.");
    // ... and a page whose button is named otherwise names it.
    expect(updateLine(failed, CANT_OPEN.tryAgain)).toBe(
      "Could not reach github.com. Click Check for updates to try again.",
    );
    expect(CANT_OPEN.readyHint).toBe("Close this window and use the update box.");
  });

  // 0.3.0 Voice (design 6.3): a speech model of a family Voice runs says where it goes; every
  // other speech or sound model keeps "nothing in this app uses it" (the backend's `speech_why`
  // decides which a kind gets, one test row per kind).
  it("sends a voice model to Voice, and keeps the old sentence for the speech models Voice can't run", () => {
    expect(`${CANT_OPEN.voice.title}. ${CANT_OPEN.voice.body}`).toBe("This is a voice model. Get it in Voice.");
    expect(CANT_OPEN.voice.short).toBe("Not for chat");
    expect(CANT_OPEN.openVoice).toBe("Open Voice");
    expect(`${CANT_OPEN.speech.title}. ${CANT_OPEN.speech.body}`).toBe(
      "This is a speech or sound model. It can't chat, and nothing in this app uses it.",
    );
    // The header, the picker and a file's row say the same as the page's box.
    expect(cantOpenReason("voice")).toBe("This is a voice model");
    expect(refusedFileWords("voice")).toEqual({
      short: "Not for chat",
      title: "This is a voice model",
      line: "This is a voice model.",
    });
    expect(refusedFileWords("unknownKind")?.line).toBe("This version can't open this model yet.");
    expect(refusedFileWords("opens")).toBeNull();
    expect(CANT_OPEN.compareWhy.voice).toBe("Not checked. It is not a chat model.");
  });

  it("has no jargon, no exclamation mark and no raw identifier on screen", () => {
    for (const text of everyPhrase()) {
      expect(text.trim().length, text).toBeGreaterThan(0);
      expect(text, text).not.toMatch(/llama|architecture|gguf|engine|\bbuild\b|backend|_|!/i);
    }
  });
});

// D7: the box read "It is a “inkling2” model". A kind's name is whatever its maker called it, so
// the article follows how the name is said, for every kind the app really knows of.

/** The kinds the model runner of this version knows (`catalog/llama-architectures.txt`). */
const RUNNER_KINDS = readFileSync(resolve(process.cwd(), "catalog/llama-architectures.txt"), "utf8")
  .split("\n")
  .map((line) => line.trim())
  .filter((line) => line && !line.startsWith("#"));

/** The picture, video and speech kinds the app tells apart (`DIFFUSION` and `SPEECH` in
 *  `crates/models/src/arch.rs`), as that file lists them. */
const OTHER_KINDS = [
  ...["flux", "sd1", "sdxl", "sd3", "wan", "ltxv", "hunyuan-video", "qwen_image", "lumina2", "chroma"],
  ...["kokoro", "tiny-voca", "zonos3", "moshi", "qwen3tts", "pockettts", "wavtokenizer-dec", "whisper", "parakeet"],
  ...["canary", "canary_qwen", "audiocpp", "asr", "qwen3_asr", "cohere_asr", "gigaam", "gigaam_zap", "funasr_nano"],
  ...["granite_speech", "sortformer", "silero_vad", "qwen3-tts", "higgs_tts", "breeze-tts-2", "omnivoice-lm", "magpietts"],
];

/** Every one of those kinds that is said with "an": a vowel sound first, or spelled out from a
 *  letter whose name starts with one ("an M-P-T", "an R-W-K-V 7", "an S-D-X-L"). Each other
 *  kind takes "a" ("a eurobert" and "a xing4_0" too). */
const SAID_WITH_AN = [
  ...["mpt", "orion", "internlm2", "xverse", "olmo", "olmo2", "olmoe", "openelm", "arctic"],
  ...["exaone", "exaone4", "exaone-moe", "rwkv6", "rwkv6qwen2", "rwkv7", "arwkv7", "arcee", "afmoe"],
  ...["ernie4_5", "ernie4_5-moe", "ergo", "hy_v3", "hy_v4", "hy_v4_flash", "lfm2", "lfm2moe", "lfm3", "apertus"],
  ...["hrm_text", "rnd1", "eagle3", "inkling2", "inkling2_loop"],
  ...["sd1", "sdxl", "sd3", "ltxv", "audiocpp", "asr", "omnivoice-lm"],
];

describe("the article before a kind's name", () => {
  const kinds = [...new Set([...RUNNER_KINDS, ...OTHER_KINDS])];

  it("is right for every kind the app knows of", () => {
    expect(RUNNER_KINDS.length).toBeGreaterThan(150);
    const wrong = kinds.filter((kind) => article(kind) !== (SAID_WITH_AN.includes(kind) ? "an" : "a"));
    expect(wrong).toEqual([]);
    // The list above names real kinds only.
    expect(SAID_WITH_AN.filter((kind) => !kinds.includes(kind))).toEqual([]);
  });

  it("reads a name it has never seen the way a person would say it", () => {
    for (const kind of ["inkling3_loop", "ultravox", "xlm-roberta", "llm", "f5", "h2o-danube", "8bit", "nllb", "Olmo3"]) {
      expect(article(kind), kind).toBe("an");
    }
    for (const kind of ["futurearch", "unet", "unified-io", "one-for-all", "1bit", "t5gemma", "k3", "Llama5", "  qwen9 ", ""]) {
      expect(article(kind), kind).toBe("a");
    }
  });

  it("is what the box says before the kind", () => {
    expect(CANT_OPEN.body.before("inkling3_loop")).toBe("It is an “");
    expect(CANT_OPEN.body.before("futurearch")).toBe("It is a “");
  });
});
