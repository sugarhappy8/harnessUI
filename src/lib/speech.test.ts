// What a reply is read aloud as (0.3.0 Task W4, design 6.6): its markdown as plain words, cut into
// sentences, and the sentences of a reply still being written that can be read already (never
// half of one until the reply ends).
import { describe, expect, it } from "vitest";
import { MAX_SPEAK_CHARS, readySentences, sentenceList, sentences, speechText } from "./speech";
import { READ_ALOUD } from "./words";

describe("speechText: a reply's markdown as the plain words that are read", () => {
  it("drops the marks and keeps the words", () => {
    expect(speechText("This is **bold**, *slanted*, ~~struck~~ and `npm install`.")).toBe(
      "This is bold, slanted, struck and npm install.",
    );
  });

  it("reads a heading, a paragraph, a quote and each list item as a line of its own", () => {
    const md = "# Lisbon in March\n\nPack layers.\n\n> Bring a coat.\n\n- Trams\n- Pastries\n\n1. Arrive\n2. Explore";
    expect(speechText(md)).toBe("Lisbon in March\nPack layers.\nBring a coat.\nTrams\nPastries\nArrive\nExplore");
  });

  it('reads a code block as "Code block." and a table as "Table."', () => {
    const md = "Run this:\n\n```bash\nnpm run build\nnpm test\n```\n\n| Day | Plan |\n| --- | --- |\n| Mon | Belém |\n\nThat is all.";
    expect(speechText(md)).toBe("Run this:\nCode block.\nTable.\nThat is all.");
  });

  it("reads a code block that is still open as a code block, and an indented one too", () => {
    expect(speechText("Here:\n\n```js\nconst a = 1;")).toBe("Here:\nCode block.");
    expect(speechText("Here:\n\n    let x = 2;\n\nDone.")).toBe("Here:\nCode block.\nDone.");
  });

  it("reads a link by its words, and a picture by its description", () => {
    expect(speechText("See [the tram map](https://example.com/map) and ![a yellow tram](tram.png).")).toBe(
      "See the tram map and a yellow tram.",
    );
    expect(speechText("[Docs][docs]\n\n[docs]: https://example.com")).toBe("Docs");
  });

  it("reads a bare address as its site's name, never letter by letter (Task WW1)", () => {
    expect(speechText("See https://example.com/docs/guide?ref=abc")).toBe("See example.com");
    expect(speechText("Sources: https://www.bbc.co.uk/news/123, <https://docs.rs/tokio/latest>.")).toBe("Sources: bbc.co.uk, docs.rs.");
    expect(speechText("Go to www.lisboa.pt/tram or [https://carris.pt/en](https://carris.pt/en).")).toBe("Go to lisboa.pt or carris.pt.");
    // An address with no site's name in it is a link.
    expect(speechText("Open http://127.0.0.1:8080/x now.")).toBe(`Open ${READ_ALOUD.link} now.`);
    // A link with words of its own is still read by them; an email address as written.
    expect(speechText("[the map](https://example.com/map) or ask me@example.com")).toBe("the map or ask me@example.com");
  });

  it("reads no HTML: tags are dropped, and a block of HTML is left out", () => {
    expect(speechText("A <b>bold</b> word.")).toBe("A bold word.");
    expect(speechText("<div>hidden</div>\n\nShown.")).toBe("Shown.");
  });

  it("leaves out the source numbers of an answer, and a thematic break", () => {
    expect(speechText("Lisbon has seven hills [1, 2]. Trams climb them [3].\n\n---\n\nEnd.")).toBe(
      "Lisbon has seven hills. Trams climb them.\nEnd.",
    );
  });

  it("joins the lines of one paragraph, and keeps a hard break as a line", () => {
    expect(speechText("One line\nwraps here.")).toBe("One line wraps here.");
    expect(speechText("Roses are red,  \nviolets are blue.")).toBe("Roses are red,\nviolets are blue.");
  });

  it("drops the marks of a reply cut off before they close", () => {
    expect(speechText("This is **very")).toBe("This is very");
    expect(speechText("Use `npm")).toBe("Use npm");
    expect(speechText("##")).toBe("");
  });

  it("reads inline code as it is written: its marks and brackets are its words (0.3.0 VP2)", () => {
    expect(speechText("Multiply with `a*b*c` here.")).toBe("Multiply with a*b*c here.");
    expect(speechText("Pass `**kwargs` and `*args`.")).toBe("Pass **kwargs and *args.");
    expect(speechText("Write `[1]` for the first source [1].")).toBe("Write [1] for the first source.");
    expect(speechText("`# not a heading` and `__init__`")).toBe("# not a heading and __init__");
    // The marks of the words around it still go; a line ending inside it is a space.
    expect(speechText("**Run** `x_y` *now*.")).toBe("Run x_y now.");
    expect(speechText("Call `a\n.b()` once.")).toBe("Call a .b() once.");
  });

  it("gives nothing for a reply with nothing to read", () => {
    expect(speechText("")).toBe("");
    expect(speechText("```\ncode only\n```")).toBe("Code block.");
    expect(speechText("<br>")).toBe("");
  });
});

describe("sentences: plain words cut where a voice pauses", () => {
  it("cuts at the end of each sentence and at each line", () => {
    expect(sentences("Hello there. How are you? I am fine! Thanks…\nNext line")).toEqual([
      "Hello there.",
      "How are you?",
      "I am fine!",
      "Thanks…",
      "Next line",
    ]);
  });

  it("does not cut inside a number, before a lower-case word, or after a closing quote's sentence", () => {
    expect(sentences("Version 3.14 is out, e.g. today. Then more.")).toEqual(["Version 3.14 is out, e.g. today.", "Then more."]);
    expect(sentences('He said "Go." Then he left.')).toEqual(['He said "Go."', "Then he left."]);
  });

  it("keeps a title, an initial and a word of single letters in its sentence, as the voice engine does (Task WW1)", () => {
    expect(sentences("Dr. Smith said hi. The U.S. Army agreed.")).toEqual(["Dr. Smith said hi.", "The U.S. Army agreed."]);
    expect(sentences("Mr. Costa and Mrs. Costa met Prof. Lee. They talked.")).toEqual(["Mr. Costa and Mrs. Costa met Prof. Lee.", "They talked."]);
    expect(sentences("It was Benfica vs. Porto. Benfica won.")).toEqual(["It was Benfica vs. Porto.", "Benfica won."]);
    expect(sentences("Visit a city, e.g. Paris. Then rest.")).toEqual(["Visit a city, e.g. Paris.", "Then rest."]);
    expect(sentences("See Fig. 3 for the route. It is short.")).toEqual(["See Fig. 3 for the route.", "It is short."]);
    // On purpose, as the engine: a cut inside "10 a.m." would be worse than a long sentence.
    expect(sentences("We met at 10 a.m. Then we left.")).toEqual(["We met at 10 a.m. Then we left."]);
    expect(sentences("J. K. Rowling wrote it. So did I. Then A. A. Milne did.")).toEqual([
      "J. K. Rowling wrote it.",
      "So did I.",
      "Then A. A. Milne did.",
    ]);
    // "No." only before a number, "etc." only before a small letter; a title after a bracket.
    expect(sentences("See No. 5 for more. No. That is wrong.")).toEqual(["See No. 5 for more.", "No.", "That is wrong."]);
    expect(sentences("We sold pens, etc. Then we left. (Dr. Who) came.")).toEqual(["We sold pens, etc.", "Then we left.", "(Dr. Who) came."]);
  });

  it("marks each sentence that starts a line of the reply, where the voice may pause longer (Task WW1)", () => {
    expect(sentenceList("Dr. Smith said hi. The U.S. Army agreed.\nNext line.")).toEqual([
      { text: "Dr. Smith said hi.", startsLine: true },
      { text: "The U.S. Army agreed.", startsLine: false },
      { text: "Next line.", startsLine: true },
    ]);
  });

  it("cuts after the full stops of Chinese and Japanese, which take no space", () => {
    expect(sentences("你好。今天很好！明天呢？")).toEqual(["你好。", "今天很好！", "明天呢？"]);
  });

  it("cuts after the Arabic question mark and the Hindi full stops as after a full stop, when a space follows (Task WW3)", () => {
    expect(sentences("أين كنت؟ كنت في البيت. شكرا")).toEqual(["أين كنت؟", "كنت في البيت.", "شكرا"]);
    expect(sentences("नमस्ते। आप कैसे हैं? ठीक है॥ अच्छा।")).toEqual(["नमस्ते।", "आप कैसे हैं?", "ठीक है॥", "अच्छा।"]);
    // With no space after it, as after a full stop, the mark ends nothing.
    expect(sentences("क।ख")).toEqual(["क।ख"]);
    // A reply being written is read a sentence at a time, not held back to its end.
    expect(readySentences("नमस्ते। आप कैसे", false)).toEqual(["नमस्ते।"]);
    expect(readySentences("أين كنت؟ كنت في", false)).toEqual(["أين كنت؟"]);
  });

  it("cuts a long sentence at an Arabic comma or semicolon, or a full-width semicolon, as at a comma", () => {
    const long = Array.from({ length: 100 }, () => "كلمة كلمة كلمة كلمة كلمة كلمة").join("، ") + ".";
    const cut = sentences(long);
    expect(cut.length).toBeGreaterThan(1);
    for (const s of cut.slice(0, -1)) expect(s.endsWith("،")).toBe(true);
    const wide = Array.from({ length: 200 }, () => "今天天气很好").join("；") + "。";
    for (const s of sentences(wide).slice(0, -1)) expect(s.endsWith("；")).toBe(true);
  });

  it("leaves out what has no words in it", () => {
    expect(sentences("—\n…\nWords.")).toEqual(["Words."]);
  });

  it("cuts a sentence longer than one request at a comma, then at a space, and never makes a piece too long", () => {
    const clause = "and then the tram climbed the hill slowly";
    const long = Array.from({ length: 80 }, () => clause).join(", ") + ".";
    const cut = sentences(long);
    expect(cut.length).toBeGreaterThan(1);
    for (const s of cut) expect(s.length).toBeLessThanOrEqual(MAX_SPEAK_CHARS);
    expect(cut.join(" ").replace(/\s+/g, " ")).toBe(long);
    const word = "x".repeat(MAX_SPEAK_CHARS + 500);
    for (const s of sentences(word)) expect(s.length).toBeLessThanOrEqual(MAX_SPEAK_CHARS);
    expect(sentences(word).join("")).toBe(word);
  });
});

describe("readySentences: what of a reply being written can be read now", () => {
  it("holds back the last sentence until more comes, and gives it once the reply ends", () => {
    expect(readySentences("Lisbon is hilly. Trams help", false)).toEqual(["Lisbon is hilly."]);
    // A full stop at the very end is not yet the end of the sentence: "3." may become "3.5".
    expect(readySentences("Lisbon is hilly. Trams help.", false)).toEqual(["Lisbon is hilly."]);
    expect(readySentences("Lisbon is hilly. Trams help.", true)).toEqual(["Lisbon is hilly.", "Trams help."]);
  });

  it("never reads half a sentence as the reply grows, and each sentence once", () => {
    const reply = "Lisbon is hilly. Trams help a lot.\n\nPack **light** shoes. Bring a coat.";
    const heard: string[] = [];
    let read = 0;
    for (let n = 1; n <= reply.length; n++) {
      const ready = readySentences(reply.slice(0, n), false);
      heard.push(...ready.slice(read));
      read = Math.max(read, ready.length);
    }
    heard.push(...readySentences(reply, true).slice(read));
    expect(heard).toEqual(["Lisbon is hilly.", "Trams help a lot.", "Pack light shoes.", "Bring a coat."]);
  });

  it("holds back a table being written, so its pipes are never read, then reads it as a table", () => {
    expect(readySentences("Here is the plan.\n\n| Day | Plan |\n| --- |", false)).toEqual(["Here is the plan."]);
    expect(readySentences("Here is the plan.\n\n| Day | Plan |\n| --- | --- |\n| Mon | Belém |", false)).toEqual([
      "Here is the plan.",
    ]);
    expect(readySentences("Here is the plan.\n\n| Day | Plan |\n| --- | --- |\n| Mon | Belém |\n\nEnjoy", false)).toEqual([
      "Here is the plan.",
      "Table.",
    ]);
  });

  it("reads an open code block only once the reply goes on after it, or ends", () => {
    expect(readySentences("Run this:\n\n```\nnpm test", false)).toEqual(["Run this:"]);
    expect(readySentences("Run this:\n\n```\nnpm test", true)).toEqual(["Run this:", "Code block."]);
  });

  it("gives nothing for nothing", () => {
    expect(readySentences("", false)).toEqual([]);
    expect(readySentences("", true)).toEqual([]);
  });
});
