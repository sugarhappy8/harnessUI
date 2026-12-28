import { createContext, isValidElement, memo, useContext, useMemo, useRef, useState, type ReactNode } from "react";
import { Check, ChevronDown, ChevronUp, Copy, WrapText } from "lucide-react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import rehypeHighlight from "rehype-highlight";
import { AlertDialog } from "radix-ui";
import { openUrl } from "@tauri-apps/plugin-opener";
import { isTauri } from "../lib/ipc";
import { CHAT_WORDS } from "../lib/words";
import { CITATION_ELEMENT, remarkCitations } from "./sources/citations";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";
import { Tip } from "./ui/Tip";

// How an answer's blocks look since 0.3.0 Task C2, on the section's grey page: headings on the
// app's type scale; a table and a code block each in a frame of its own (`surface` inside, a
// quiet `bg-subtle` head: the table's header row, the block's line with its language and Copy
// code), which is also what scrolls when the content is wider than the column; a quote behind a
// rule in the accent. Only class names: nothing here measures the page or runs an effect, since
// a reply being written is drawn again many times a second.

/** Shows a link's real destination and opens it in the system browser only after
 *  the user confirms (ARCHITECTURE.md 13.2). Model output never navigates the app. */
export function SafeLink(props: { href?: string; children?: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  const [notOpened, setNotOpened] = useState(false);
  let host = "";
  let display = props.href ?? "";
  let allowed: boolean;
  try {
    const url = new URL(props.href ?? "");
    allowed = url.protocol === "https:" || url.protocol === "http:";
    host = url.hostname; // URL() already converts non-ASCII hosts to punycode.
    display = url.href;
  } catch {
    allowed = false;
  }
  if (!allowed) return <span className="underline decoration-dotted">{props.children}</span>;
  return (
    <AlertDialog.Root
      open={open}
      onOpenChange={(next) => {
        setNotOpened(false);
        setOpen(next);
      }}
    >
      <AlertDialog.Trigger asChild>
        <button type="button" className="rounded-sm text-left text-accent underline underline-offset-2 hover:text-fg">
          {props.children}
        </button>
      </AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="dialog-overlay fixed inset-0" />
        <AlertDialog.Content className="fixed top-1/2 left-1/2 w-[32rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-pop">
          <AlertDialog.Title className="mb-2 font-semibold">Open this link?</AlertDialog.Title>
          <AlertDialog.Description className="mb-1 text-sm text-fg-muted">
            It opens in your web browser. Host:
          </AlertDialog.Description>
          <p className="mb-2 font-mono text-base font-semibold break-all">{host}</p>
          <p className="mb-4 font-mono text-xs break-all text-fg-muted">{display}</p>
          {notOpened && (
            <p role="alert" className="mb-4 text-sm text-danger">
              {CHAT_WORDS.linkNotOpened}
            </p>
          )}
          <div className="flex justify-end gap-2">
            <AlertDialog.Cancel className={SECONDARY_BUTTON}>Cancel</AlertDialog.Cancel>
            <AlertDialog.Action
              className={`${PRIMARY_BUTTON} ${FOCUS_RING}`}
              onClick={() => {
                if (!isTauri()) return;
                // Refused or failed: the question comes back and says so, with the address in it.
                openUrl(display).catch(() => {
                  setNotOpened(true);
                  setOpen(true);
                });
              }}
            >
              Open in browser
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/** Images in model output load only from data: or blob: URLs, so a model cannot leak
 *  data through an image request. Anything else is shown as text. */
function SafeImage(props: { src?: string | Blob; alt?: string }) {
  const src = typeof props.src === "string" ? props.src : "";
  if (src.startsWith("data:image/") || src.startsWith("blob:")) {
    return <img src={src} alt={props.alt ?? ""} className="max-w-full rounded-xl border border-border" />;
  }
  return <span className="text-fg-muted">[image not loaded: {props.alt || "remote image"}]</span>;
}

const COLLAPSIBLE_CODE_LINES = 24;

function nodeText(node: ReactNode): string {
  if (node == null || typeof node === "boolean") return "";
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(nodeText).join("");
  if (isValidElement<{ children?: ReactNode }>(node)) return nodeText(node.props.children);
  return "";
}

function countLines(text: string): number {
  if (!text) return 0;
  const trimmed = text.endsWith("\n") ? text.slice(0, -1) : text;
  if (!trimmed) return 0;
  return trimmed.split("\n").length;
}

/** A fenced code block: a head line with the language the fence gave (nothing when it gave
 *  none), line count, soft-wrap toggle, collapse toggle for long blocks, and a button that copies
 *  the code as written, then the code itself. */
function CodeBlock(props: { children?: ReactNode }) {
  const ref = useRef<HTMLPreElement>(null);
  const [copied, setCopied] = useState(false);
  const [wrap, setWrap] = useState(false);
  const [collapsed, setCollapsed] = useState(false);
  const child = props.children;
  const className = isValidElement<{ className?: string }>(child) ? (child.props.className ?? "") : "";
  const language = /language-([\w+#.-]+)/.exec(className)?.[1] ?? null;
  const rawText = useMemo(() => nodeText(child), [child]);
  const lines = useMemo(() => countLines(rawText), [rawText]);
  const canCollapse = lines >= COLLAPSIBLE_CODE_LINES;
  const showWrap = language !== null || lines > 1 || rawText.length > 60;

  async function copy() {
    const text = ref.current?.textContent ?? rawText;
    try {
      if (isTauri()) await writeText(text);
      else await navigator.clipboard.writeText(text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  }
  return (
    <div className="my-3 overflow-hidden rounded-xl border border-border bg-bg-subtle">
      <div className="flex min-h-8 flex-wrap items-center gap-1.5 border-b border-border py-1 pr-1.5 pl-3 text-meta">
        {language !== null && (
          <span data-code-language className="truncate font-mono">
            {language}
          </span>
        )}
        {lines > 1 && (
          <span
            data-code-lines
            className="rounded-full bg-bg-muted px-1.5 py-0.5 text-xs text-fg-muted tabular-nums"
          >
            {lines} lines
          </span>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-1">
          {showWrap && (
            <button
              type="button"
              aria-pressed={wrap}
              onClick={() => setWrap((w) => !w)}
              className={`inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 hover:bg-bg-muted hover:text-fg ${
                wrap ? "bg-accent/12 text-accent" : ""
              } ${FOCUS_RING}`}
            >
              <WrapText size={12} aria-hidden />
              {wrap ? "Unwrap" : "Wrap"}
            </button>
          )}
          {canCollapse && (
            <button
              type="button"
              aria-expanded={!collapsed}
              onClick={() => setCollapsed((c) => !c)}
              className={`inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
            >
              {collapsed ? <ChevronDown size={12} aria-hidden /> : <ChevronUp size={12} aria-hidden />}
              {collapsed ? "Expand" : "Collapse"}
            </button>
          )}
          <button
            type="button"
            onClick={() => void copy()}
            className={`inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-0.5 hover:bg-bg-muted hover:text-fg ${
              copied ? "text-success" : ""
            } ${FOCUS_RING}`}
          >
            {copied ? <Check size={12} aria-hidden className="text-success" /> : <Copy size={12} aria-hidden />}
            {copied ? "Copied" : "Copy code"}
          </button>
        </div>
      </div>
      {/* [WW2 R2-21] It scrolls when a line is long: the keyboard can reach it and scroll it
          (WebKit, which Tauri uses on macOS and Linux, does not let it reach a box that scrolls).
          [WW4] Named with the fence's language, as the head line shows it, so a list of regions
          tells the blocks apart. */}
      {collapsed ? (
        <button
          type="button"
          onClick={() => setCollapsed(false)}
          className={`flex w-full items-center justify-center gap-1.5 bg-surface px-3 py-2.5 text-xs text-fg-muted hover:bg-bg-muted/60 hover:text-fg ${FOCUS_RING}`}
        >
          <ChevronDown size={13} aria-hidden />
          Show all {lines} lines
        </button>
      ) : (
        <pre
          ref={ref}
          role="region"
          aria-label={CHAT_WORDS.codeIn(language)}
          tabIndex={0}
          className={`bg-surface p-3 font-mono text-[0.84375rem] leading-[1.7] focus-visible:ring-inset ${
            wrap ? "whitespace-pre-wrap break-words" : "overflow-x-auto"
          } ${FOCUS_RING}`}
        >
          {props.children}
        </pre>
      )}
    </div>
  );
}

/** What an answer's citations are checked against: the sources a web search stored for
 *  the chat (their numbers, with title and site for the tooltip), and what a click does. */
export interface Citations {
  sources: ReadonlyMap<number, { title: string; site: string }>;
  onOpen: (n: number) => void;
}

const CitationContext = createContext<Citations | null>(null);

/** One `[n]` of an answer. With a source of that number: a small chip that opens it.
 *  Without one: the text as it was written, marked as pointing nowhere. */
function Citation(props: { n: number; children?: ReactNode }) {
  const citations = useContext(CitationContext);
  const source = citations?.sources.get(props.n);
  if (!citations || !source) {
    return (
      <Tip content="No such source">
        <span
          className="underline decoration-dotted decoration-fg-muted underline-offset-2"
          data-citation-missing={props.n}
        >
          {props.children}
        </span>
      </Tip>
    );
  }
  const label = source.title ? `${source.title} — ${source.site}` : source.site;
  return (
    <Tip content={label}>
      <button
        type="button"
        data-citation={props.n}
        aria-label={`Source ${props.n}: ${label}`}
        onClick={() => citations.onOpen(props.n)}
        className="mx-0.5 inline-flex h-[1.35em] min-w-[1.35em] items-center justify-center rounded-md border border-border bg-bg-muted px-1 align-baseline text-[0.72em] leading-none font-medium text-accent tabular-nums hover:border-accent"
      >
        {props.n}
      </button>
    </Tip>
  );
}

/** A heading of an answer: on the app's type scale, with no gap above it when it comes first. */
const HEADING = "first:mt-0";

/** The side a table's column is set to, as its own alignment row says (`:--`, `:-:`, `--:`).
 *  The renderer hands it over as a `text-align` style; it is drawn with the matching class. */
const ALIGN: Record<string, string> = { left: "text-left", center: "text-center", right: "text-right" };
const sideOf = (style: React.CSSProperties | undefined) => ALIGN[String(style?.textAlign ?? "")];

/** Serializes table rows as tab-separated values, collapsing embedded tabs/newlines to spaces. */
export function serializeTableTsv(rows: readonly (readonly string[])[]): string {
  return rows
    .map((row) => row.map((cell) => cell.replace(/[\t\r\n]+/g, " ")).join("\t"))
    .join("\n");
}

/** Serializes table rows as RFC-4180 CSV. */
export function serializeTableCsv(rows: readonly (readonly string[])[]): string {
  const escape = (cell: string) =>
    /[",\r\n]/.test(cell) ? `"${cell.replace(/"/g, '""')}"` : cell;
  return rows.map((row) => row.map(escape).join(",")).join("\n");
}

function extractTableRows(table: HTMLTableElement): string[][] {
  return Array.from(table.querySelectorAll("tr")).map((tr) =>
    Array.from(tr.querySelectorAll("th, td")).map((cell) => cell.textContent?.trim() ?? ""),
  );
}

/** A Markdown table framed with Copy CSV / Copy table actions and keyboard-scrollable body. */
function TableBlock(props: { children?: ReactNode }) {
  const tableRef = useRef<HTMLTableElement>(null);
  const [copiedKind, setCopiedKind] = useState<"tsv" | "csv" | null>(null);

  async function copy(kind: "tsv" | "csv") {
    const table = tableRef.current;
    if (!table) return;
    const rows = extractTableRows(table);
    const text = kind === "csv" ? serializeTableCsv(rows) : serializeTableTsv(rows);
    try {
      if (isTauri()) await writeText(text);
      else await navigator.clipboard.writeText(text);
      setCopiedKind(kind);
      setTimeout(() => setCopiedKind((cur) => (cur === kind ? null : cur)), 1500);
    } catch {
      setCopiedKind(null);
    }
  }

  return (
    <div className="my-3 w-fit max-w-full overflow-hidden rounded-xl border border-border bg-surface">
      <div className="flex min-h-8 items-center gap-1.5 border-b border-border bg-bg-subtle py-1 pr-1.5 pl-3 text-meta">
        <span>{CHAT_WORDS.table}</span>
        <div className="ml-auto flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={() => void copy("csv")}
            className={`inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-0.5 hover:bg-bg-muted hover:text-fg ${
              copiedKind === "csv" ? "text-success" : ""
            } ${FOCUS_RING}`}
          >
            {copiedKind === "csv" ? <Check size={12} aria-hidden className="text-success" /> : <Copy size={12} aria-hidden />}
            {copiedKind === "csv" ? "Copied CSV" : "Copy CSV"}
          </button>
          <button
            type="button"
            onClick={() => void copy("tsv")}
            className={`inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-0.5 hover:bg-bg-muted hover:text-fg ${
              copiedKind === "tsv" ? "text-success" : ""
            } ${FOCUS_RING}`}
          >
            {copiedKind === "tsv" ? <Check size={12} aria-hidden className="text-success" /> : <Copy size={12} aria-hidden />}
            {copiedKind === "tsv" ? "Copied" : "Copy table"}
          </button>
        </div>
      </div>
      {/* [WW2 R2-21] The keyboard can reach a wide table's frame and scroll it, as a code block's. */}
      <div
        role="region"
        aria-label={CHAT_WORDS.table}
        tabIndex={0}
        className={`max-w-full overflow-x-auto focus-visible:ring-inset ${FOCUS_RING}`}
      >
        <table ref={tableRef} className="text-sm wrap-normal">
          {props.children}
        </table>
      </div>
    </div>
  );
}

const components: Components = {
  a: ({ href, children }) => <SafeLink href={href}>{children}</SafeLink>,
  // Only the citation plugin makes this element (raw HTML in an answer stays text).
  [CITATION_ELEMENT]: (props: { children?: ReactNode; "data-cite"?: string }) => {
    const n = Number(props["data-cite"]);
    return Number.isInteger(n) && n > 0 ? <Citation n={n}>{props.children}</Citation> : <>{props.children}</>;
  },
  img: ({ src, alt }) => <SafeImage src={src} alt={alt} />,
  pre: ({ children }) => <CodeBlock>{children}</CodeBlock>,
  // Code reads left to right, also inside a sentence in Arabic or Hebrew; its own `dir` also
  // leaves it out when a paragraph or a list finds its direction from its words.
  code: ({ children, className }) => (
    <code dir="ltr" className={(className ?? "") + " rounded-md bg-bg-muted px-1 py-0.5 font-mono text-[0.84375rem]"}>
      {children}
    </code>
  ),
  // A table in a frame of its own, as wide as the table needs and never wider than the column:
  // a wide one scrolls sideways inside the frame. Its cells keep their words whole
  // (`wrap-normal`; the chat's text breaks long words, which would squeeze a table's columns to
  // a letter each instead of letting it scroll). A heading stays on one line, and one cell is
  // never wider than 28rem: a word longer than that (an address, a hash) breaks inside it. A
  // column keeps the side the table set it to (numbers at the right).
  table: ({ children }) => <TableBlock>{children}</TableBlock>,
  thead: ({ children }) => <thead className="bg-bg-subtle">{children}</thead>,
  th: ({ children, style }) => (
    <th className={`border-b border-border px-3 py-2 font-semibold whitespace-nowrap ${sideOf(style) ?? "text-left"}`}>
      {children}
    </th>
  ),
  td: ({ children, style }) => (
    <td className={`max-w-[28rem] border-t border-border px-3 py-2 align-top wrap-break-word ${sideOf(style) ?? ""}`}>
      {children}
    </td>
  ),
  // Paragraphs, headings and lists take their direction from their own first letters
  // (`dir="auto"`): Arabic or Hebrew reads from the right beside English in one answer. A list's
  // bullets sit in the padding at its start (`ps-6`), the right for a list that reads from the
  // right. A numbered list goes on from the number it was given (`start`), as when a paragraph
  // breaks it.
  ul: ({ children }) => (
    <ul dir="auto" className="my-2 list-disc ps-6 marker:text-fg-muted">
      {children}
    </ul>
  ),
  ol: ({ children, start }) => (
    <ol dir="auto" start={start} className="my-2 list-decimal ps-6 marker:text-fg-muted">
      {children}
    </ol>
  ),
  li: ({ children }) => <li className="my-0.5">{children}</li>,
  p: ({ children }) => (
    <p dir="auto" className="my-2 first:mt-0 last:mb-0">
      {children}
    </p>
  ),
  h1: ({ children }) => (
    <h1 dir="auto" className={`${HEADING} mt-5 mb-2 text-view-title`}>
      {children}
    </h1>
  ),
  h2: ({ children }) => (
    <h2 dir="auto" className={`${HEADING} mt-5 mb-2 text-title`}>
      {children}
    </h2>
  ),
  h3: ({ children }) => (
    <h3 dir="auto" className={`${HEADING} mt-4 mb-1.5 text-section`}>
      {children}
    </h3>
  ),
  h4: ({ children }) => (
    <h4 dir="auto" className={`${HEADING} mt-3 mb-1 text-section text-fg-muted`}>
      {children}
    </h4>
  ),
  h5: ({ children }) => (
    <h5 dir="auto" className={`${HEADING} mt-3 mb-1 text-section text-fg-muted`}>
      {children}
    </h5>
  ),
  h6: ({ children }) => (
    <h6 dir="auto" className={`${HEADING} mt-3 mb-1 text-section text-fg-muted`}>
      {children}
    </h6>
  ),
  hr: () => <hr className="my-4 border-border" />,
  blockquote: ({ children }) => (
    <blockquote className="my-3 rounded-r-lg border-l-2 border-accent/40 bg-surface/60 px-3 py-1 text-fg-muted">
      {children}
    </blockquote>
  ),
};

// Built once: react-markdown runs its plugins on every render, which happens on each
// streamed chunk. Only fenced blocks that name a language are highlighted (no guessing).
const highlight = rehypeHighlight({ detect: false });

/** Code highlighting as tokens (ARCHITECTURE.md 14, 18): the highlighter adds hast
 *  spans with hljs-* classes, which react-markdown renders as React elements, so no
 *  HTML string is ever built. An unknown language stays plain text, and a highlighter
 *  failure leaves the code plain instead of breaking the message. */
function safeHighlight(): ReturnType<typeof rehypeHighlight> {
  return (tree, file) => {
    try {
      highlight(tree, file);
    } catch {
      // The code stays plain text.
    }
  };
}

/** Markdown rendered to React elements. Raw HTML in the source is shown as text,
 *  never parsed (react-markdown's default; no rehype-raw).
 *
 *  With `citations` (an answer in a chat whose sources are known), `[n]` in running text
 *  becomes a chip for source n, or is marked when the chat has no such source. Without
 *  it, `[n]` is the plain text it is. */
export const Markdown = memo(function Markdown(props: { text: string; citations?: Citations }) {
  const citations = props.citations;
  const remarkPlugins = useMemo(() => {
    if (!citations) return [remarkGfm];
    const known = (n: number) => citations.sources.has(n);
    return [remarkGfm, [remarkCitations, { known }] as [typeof remarkCitations, { known: (n: number) => boolean }]];
  }, [citations]);
  return (
    <CitationContext.Provider value={citations ?? null}>
      <ReactMarkdown
        remarkPlugins={remarkPlugins}
        rehypePlugins={[safeHighlight]}
        components={components}
        skipHtml={false}
      >
        {props.text}
      </ReactMarkdown>
    </CitationContext.Provider>
  );
});
