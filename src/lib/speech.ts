// What a reply is read aloud as (0.3.0 Task W4, design 6.6). A reply is markdown: it is read as
// its plain words (no marks, no HTML, a code block as "Code block.", a table as "Table.") through
// the markdown parser the chat already draws replies with, so no new dependency. The words are
// cut into sentences, never longer than one `voice_speak` request takes (Task V7: 2,000
// characters), and a reply still being written gives only the sentences that cannot change any
// more: never half of one until the reply ends.
import type { Nodes, PhrasingContent } from "mdast";
import remarkGfm from "remark-gfm";
import remarkParse from "remark-parse";
import { unified } from "unified";
import { READ_ALOUD } from "./words";

/** The most `voice_speak` reads in one request (Task V7: longer text is refused). */
export const MAX_SPEAK_CHARS = 2000;

const parser = unified().use(remarkParse).use(remarkGfm);

/** A reply's markdown as the plain words that are read: one line per paragraph, heading, quote
 *  or list item; a code block as "Code block." and a table as "Table."; a link as its words and a
 *  picture as its description; no marks, no HTML, no source numbers. */
export function speechText(markdown: string): string {
  if (!markdown.trim()) return "";
  const lines: string[] = [];
  readBlocks(parser.parse(markdown).children, lines);
  return lines
    .map(tidy)
    .filter((line) => line !== "")
    .join("\n");
}

function readBlocks(nodes: readonly Nodes[], lines: string[]): void {
  for (const node of nodes) {
    switch (node.type) {
      case "paragraph":
      case "heading":
      case "tableCell":
        lines.push(...readInline(node.children).split("\n"));
        break;
      case "code":
        lines.push(READ_ALOUD.codeBlock);
        break;
      case "table":
        lines.push(READ_ALOUD.table);
        break;
      // Not read: HTML, a link's definition, a footnote's text, a rule.
      case "html":
      case "definition":
      case "footnoteDefinition":
      case "thematicBreak":
      case "yaml":
        break;
      default:
        if ("children" in node) readBlocks(node.children, lines);
    }
  }
}

/** Hold inline code apart from the words around it (0.3.0 VP2): `tidy` leaves what is between
 *  them as it is written, and takes them out. Characters of Unicode's private use area, which a
 *  reply's text is cleared of first. */
const CODE_OPEN = "\uE000";
const CODE_CLOSE = "\uE001";
const HELD = /[\uE000\uE001]/g;

function readInline(nodes: readonly PhrasingContent[]): string {
  let out = "";
  for (const node of nodes) {
    switch (node.type) {
      case "text":
        // A line break inside a paragraph is a space when read.
        out += node.value.replace(HELD, "").replace(/\s*\n\s*/g, " ");
        break;
      case "inlineCode":
        // A line ending inside a code span is a space (as CommonMark reads it), so the code
        // never spans two lines.
        out += CODE_OPEN + node.value.replace(HELD, "").replace(/\s*\n\s*/g, " ") + CODE_CLOSE;
        break;
      case "break":
        out += "\n";
        break;
      case "link": {
        // Task WW1: a bare address ("https://example.com/docs?ref=abc", "www.lisboa.pt") is read
        // as its site's name, never letter by letter; a link with words of its own, by them.
        const words = readInline(node.children);
        out += BARE_ADDRESS.test(words.trim()) ? siteName(words.trim()) : words;
        break;
      }
      case "image":
      case "imageReference":
        out += node.alt ?? "";
        break;
      case "html":
      case "footnoteReference":
        break;
      default:
        if ("children" in node) out += readInline(node.children);
    }
  }
  return out;
}

/** An address written as it is: a web address, or one that starts "www.". */
const BARE_ADDRESS = /^(?:https?:\/\/|www\.)\S+$/iu;

/** The site's name of a bare address ("bbc.co.uk" of "https://www.bbc.co.uk/news/1"), or "link"
 *  when it has none to say (a number such as "127.0.0.1"). */
function siteName(address: string): string {
  const host = address
    .replace(/^https?:\/\//iu, "")
    .replace(/^[^/?#@]*@/u, "")
    .split(/[/?#:]/u, 1)[0]!
    .replace(/^www\./iu, "");
  return /\p{L}/u.test(host) ? host : READ_ALOUD.link;
}

/** A reply's source numbers ("[1]", "[2, 3]"), as `sources/citations.ts` finds them. */
const CITATION = /\s*\[[1-9]\d{0,2}(?:\s*,\s*[1-9]\d{0,2}){0,5}\]/g;

/** One line's marks that the parser left as text, mostly because a reply being written has not
 *  closed them yet ("**very", "`npm", "[a link](https://exa"). Only the words around inline code
 *  are tidied: inline code is read as it is written (0.3.0 VP2: "`a*b*c`", "`[1]`"). */
function tidy(line: string): string {
  // Words and code by turns: the even pieces are words, the odd ones inline code.
  const pieces = line.split(new RegExp(`${CODE_OPEN}([^${CODE_CLOSE}]*)${CODE_CLOSE}`));
  return pieces
    .map((piece, i) => (i % 2 === 1 ? piece : tidyWords(piece, i === 0)))
    .join("")
    .replace(/\s+/g, " ")
    .trim();
}

/** Words' marks taken out; a heading's marks only at the start of the line (`first`). */
function tidyWords(words: string, first: boolean): string {
  const tidied = words
    .replace(CITATION, "")
    .replace(/!\[/g, "")
    .replace(/\]\(\S*/g, "")
    .replace(/[[\]`|]|~~/g, " ")
    .replace(/[*_]{2,}/g, "")
    .replace(/(^|\s)[*_](?=\S)/g, "$1")
    .replace(/(\S)[*_](?=[\s.,;:!?]|$)/g, "$1")
    .replace(/\s+/g, " ")
    .replace(/ ([.,;:!?])(?=\s|$)/g, "$1");
  return first ? tidied.replace(/^\s*#{1,6}(?=\s|$)/, "") : tidied;
}

// The end of a sentence: a full stop, question or exclamation mark or an ellipsis, with the
// quotes or brackets that close after it, before a space and a word that does not start lower
// case ("e.g. today" and "3.14" are not cut); the Arabic question mark and the Hindi full stops
// (single and double) by the same rule, as the voice engine cuts them (Task WW3); or the full
// stops of Chinese and Japanese, which take no space after them.
const SENTENCE_END = /([.!?…\u061F\u0964\u0965]+["'”’»)\]]*)(?=\s+(\S))|[。！？]+["'”’」』）)]*/gu;
const LOWER = /\p{Ll}/u;
const HAS_WORDS = /[\p{L}\p{N}]/u;

/** One sentence to read, and whether it starts a line of the reply (a paragraph, a heading, a
 *  list item or a line break), where the voice engine pauses: the sentences of one line go to it
 *  with a space between them, so it cuts only where the reply does (Task WW1). */
export interface Sentence {
  text: string;
  startsLine: boolean;
}

/** Plain words cut where a voice pauses: at each line and at the end of each sentence; a sentence
 *  longer than one request is cut at a comma, else at a space. What has no words is left out. */
export function sentences(text: string): string[] {
  return sentenceList(text).map((s) => s.text);
}

/** `sentences`, each marked where a line of the reply starts. The full stop of a title, an
 *  initial or a word of single letters ends no sentence ("Dr. Smith", "J. K. Rowling", "the U.S.
 *  Army"): the voice engine's rules (`crates/voice/src/text.rs`), so the two cut alike. */
export function sentenceList(text: string): Sentence[] {
  const out: Sentence[] = [];
  for (const line of text.split("\n")) {
    const cut: string[] = [];
    let start = 0;
    for (const m of line.matchAll(SENTENCE_END)) {
      if (m[1] !== undefined && m[2] !== undefined && LOWER.test(m[2])) continue;
      if (m[1] === "." && abbreviates(line.slice(start, m.index), line.slice(m.index + 1))) continue;
      const end = m.index + m[0].length;
      cut.push(...splitLong(line.slice(start, end).trim()));
      start = end;
    }
    cut.push(...splitLong(line.slice(start).trim()));
    cut.filter((s) => HAS_WORDS.test(s)).forEach((s, i) => out.push({ text: s, startsLine: i === 0 }));
  }
  return out;
}

/** Words whose full stop ends no sentence: titles and short forms another word always follows,
 *  as `ABBREVIATIONS` in `crates/voice/src/text.rs`. */
const ABBREVIATIONS = new Set(["mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "mt"]);
/** What a word starts after: whitespace, an opening bracket or an opening quote. */
const OPENS = /[\s(["'“‘„«]/u;

/** Whether the full stop between `before` and `after` ends an abbreviation or an initial, and so
 *  no sentence (the engine's `abbreviates`): a title; "No." or "Fig." before a number; "etc."
 *  before a small letter; letters joined by full stops ("e.g", "U.S", "a.m"); or an initial, but
 *  "I" and "A" only beside another ("A. A. Milne"), as "So did I." is a whole sentence. */
function abbreviates(before: string, after: string): boolean {
  let at = before.length;
  while (at > 0 && !OPENS.test(before[at - 1]!)) at--;
  const word = before.slice(at);
  const earlier = before.slice(0, at);
  const next = after.trim().split(/\s/u, 1)[0] ?? "";
  const small = word.toLowerCase();
  if (small === "no" || small === "fig") return /^\p{N}/u.test(next);
  if (small === "etc") return /^\p{Ll}/u.test(next);
  return ABBREVIATIONS.has(small) || dottedLetters(word) || isInitial(word, earlier, next);
}

function dottedLetters(word: string): boolean {
  return word.includes(".") && word.split(".").every((part) => /^\p{L}$/u.test(part));
}

function isInitial(word: string, earlier: string, next: string): boolean {
  if (!/^\p{Lu}$/u.test(word)) return false;
  if (word !== "I" && word !== "A") return true;
  const previous = (earlier.trim().split(/\s+/u).pop() ?? "").replace(/^[(["'“‘„«]+/u, "");
  return CAPITAL_AND_STOP.test(next) || CAPITAL_AND_STOP.test(previous);
}

const CAPITAL_AND_STOP = /^\p{Lu}\.$/u;

/** Where a sentence too long for one request is cut, after the mark: ", " and "; ", the
 *  full-width comma, the ideographic comma and the full-width semicolon (which take no space),
 *  and the Arabic comma and semicolon. */
const COMMAS = [", ", "; ", "，", "、", "；", "\u060C ", "\u061B "];

function splitLong(sentence: string): string[] {
  const out: string[] = [];
  let rest = sentence;
  while (rest.length > MAX_SPEAK_CHARS) {
    const head = rest.slice(0, MAX_SPEAK_CHARS);
    // A comma or a semicolon: Latin, Chinese and Japanese, and Arabic (Task WW3).
    const comma = Math.max(...COMMAS.map((mark) => head.lastIndexOf(mark)));
    let cut: number;
    if (comma > MAX_SPEAK_CHARS / 3) cut = comma + 1;
    else {
      const space = head.lastIndexOf(" ");
      cut = space > 0 ? space : MAX_SPEAK_CHARS;
    }
    out.push(rest.slice(0, cut).trim());
    rest = rest.slice(cut).replace(/^ /, "");
  }
  out.push(rest);
  return out;
}

/** The sentences of a reply that can be read now. Once it has ended (`done`), all of them. While
 *  it is being written, all but the last (which may still grow: "3." may become "3.5"), unless
 *  the reply stands at an empty line (the last paragraph has ended); and a table being written is
 *  held back whole, so its pipes are never read and it is read once as "Table.". */
export function readySentences(markdown: string, done: boolean): string[] {
  return readySentenceList(markdown, done).map((s) => s.text);
}

/** `readySentences`, each marked where a line of the reply starts. */
export function readySentenceList(markdown: string, done: boolean): Sentence[] {
  if (done) return sentenceList(speechText(markdown));
  const lines = markdown.split("\n");
  let keep = lines.length;
  while (keep > 0 && /^\s*\|/.test(lines[keep - 1] ?? "")) keep--;
  const settled = lines.slice(0, keep).join("\n") + (keep < lines.length ? "\n" : "");
  const all = sentenceList(speechText(settled));
  return /\n[ \t]*\n\s*$/.test(settled) ? all : all.slice(0, -1);
}
