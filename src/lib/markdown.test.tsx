import { describe, expect, it } from "vitest";
import { render, within } from "@testing-library/react";
import { Markdown } from "../components/Markdown";

describe("Markdown safety", () => {
  it("renders raw HTML in model output as text, not as elements", () => {
    const { container } = render(<Markdown text={'<img src=x onerror="alert(1)"> <script>alert(2)</script>'} />);
    expect(container.querySelector("img")).toBeNull();
    expect(container.querySelector("script")).toBeNull();
  });

  it("does not load remote images", () => {
    const { container } = render(<Markdown text={"![leak](https://evil.example/p.png?secret=1)"} />);
    expect(container.querySelector("img")).toBeNull();
    expect(container.textContent).toContain("image not loaded");
  });

  it("does not render images from any URL in model text", () => {
    // react-markdown's URL sanitiser drops data: URLs; that is stricter than needed and fine.
    const { container } = render(<Markdown text={"![ok](data:image/png;base64,iVBORw0KGgo=)"} />);
    expect(container.querySelector("img[src^='http']")).toBeNull();
  });

  it("links never become anchors that navigate the app", () => {
    const { container } = render(<Markdown text={"[click](https://example.com/a) [js](javascript:alert(1))"} />);
    expect(container.querySelector("a")).toBeNull();
    expect(container.textContent).toContain("click");
    expect(container.textContent).toContain("js");
  });
});

describe("Markdown code highlighting", () => {
  it("highlights a fenced block that names a language, as elements", () => {
    const { container } = render(<Markdown text={"```js\nconst x = 'a'; // note\n```"} />);
    expect(container.querySelector("pre code.hljs.language-js")).not.toBeNull();
    expect(container.querySelector("span.hljs-keyword")?.textContent).toBe("const");
    expect(container.querySelector("span.hljs-string")?.textContent).toBe("'a'");
    expect(container.querySelector("span.hljs-comment")?.textContent).toBe("// note");
    expect(container.textContent).toContain("const x = 'a'; // note");
  });

  it("does not guess the language of a block without a tag", () => {
    const { container } = render(<Markdown text={"```\nconst x = 1;\n```"} />);
    expect(container.querySelector("[class*='hljs']")).toBeNull();
    expect(container.textContent).toContain("const x = 1;");
  });

  it("shows a block in an unknown language as plain text", () => {
    const { container } = render(<Markdown text={"```no-such-language\nconst x = 1;\n```"} />);
    expect(container.querySelector("[class*='hljs-']")).toBeNull();
    expect(container.textContent).toContain("const x = 1;");
  });

  it("leaves inline code alone", () => {
    const { container } = render(<Markdown text={"Use `const x = 1` here."} />);
    expect(container.querySelector("[class*='hljs']")).toBeNull();
  });

  it("keeps HTML inside a highlighted block as text", () => {
    const { container } = render(
      <Markdown text={"```html\n<script>alert(1)</script><img src=x onerror=\"alert(2)\">\n```"} />,
    );
    expect(container.querySelector("span.hljs-tag")).not.toBeNull();
    expect(container.querySelector("script")).toBeNull();
    expect(container.querySelector("img")).toBeNull();
    expect(container.textContent).toContain("<script>alert(1)</script>");
  });
});

// [0.3.0 C2] How an answer's blocks are framed. What is pinned here is what a reader relies on:
// the language a block was given (and no made-up word when it was given none), the button that
// copies it, and that wide code and wide tables scroll inside their own frame, never the chat.
describe("Markdown blocks (0.3.0 C2)", () => {
  /** A code block's frame: the box that holds its header line and its `pre`. */
  const frameOf = (container: HTMLElement) => container.querySelector("pre")!.parentElement as HTMLElement;

  it("names the language the fence gave in the block's header line, beside Copy code", () => {
    const { container } = render(<Markdown text={"```rust\nlet x = 1;\n```"} />);
    const header = frameOf(container).firstElementChild as HTMLElement;
    expect(header.nextElementSibling?.tagName).toBe("PRE");
    expect(header.querySelector("[data-code-language]")?.textContent).toBe("rust");
    expect(header.contains(within(container).getByRole("button", { name: "Copy code" }))).toBe(true);
  });

  it("names nothing when the fence gave no language, and still offers Copy code", () => {
    const { container } = render(<Markdown text={"```\n[ ] 08:10 Train\n```"} />);
    const header = frameOf(container).firstElementChild as HTMLElement;
    expect(header.querySelector("[data-code-language]")).toBeNull();
    // Only the button's words: no stand-in word such as "code" for a language nobody gave.
    expect(header.textContent).toBe("Copy code");
    expect(header.contains(within(container).getByRole("button", { name: "Copy code" }))).toBe(true);
  });

  it("scrolls a long line of code inside its block", () => {
    const { container } = render(<Markdown text={"```\n" + "x".repeat(400) + "\n```"} />);
    expect(container.querySelector("pre")!.className).toContain("overflow-x-auto");
    // The frame cuts nothing off the page: the block's own scrolling takes the long line.
    expect(frameOf(container).className).toContain("overflow-hidden");
  });

  it("puts a table in a frame of its own that scrolls sideways", () => {
    const { container } = render(<Markdown text={"| a | b |\n| --- | --- |\n| 1 | 2 |"} />);
    const table = container.querySelector("table")!;
    const frame = table.parentElement as HTMLElement;
    expect(frame.className).toContain("overflow-x-auto");
    expect(frame.className).toContain("max-w-full");
    // Cells keep their words whole, so a wide table scrolls instead of breaking words apart.
    expect(table.className).toContain("wrap-normal");
    expect(container.querySelectorAll("th")).toHaveLength(2);
    expect(container.querySelectorAll("td")).toHaveLength(2);
  });

  it("keeps the side a table's column is set to", () => {
    const { container } = render(<Markdown text={"| Item | Price | Note |\n| :-- | --: | :-: |\n| Tea | 3.50 | hot |"} />);
    const sides = (cells: NodeListOf<Element>) => [...cells].map((c) => c.className.split(" ").filter((k) => /^text-(left|center|right)$/.test(k)));
    expect(sides(container.querySelectorAll("th"))).toEqual([["text-left"], ["text-right"], ["text-center"]]);
    expect(sides(container.querySelectorAll("td"))).toEqual([["text-left"], ["text-right"], ["text-center"]]);
    // A column the table does not set starts at the left, its heading too.
    const plain = render(<Markdown text={"| a |\n| --- |\n| 1 |"} />).container;
    expect(sides(plain.querySelectorAll("th"))).toEqual([["text-left"]]);
    expect(sides(plain.querySelectorAll("td"))).toEqual([[]]);
  });

  it("draws every heading level as a heading, never as plain text", () => {
    const { container } = render(<Markdown text={"# a\n\n## b\n\n### c\n\n#### d\n\n##### e\n\n###### f"} />);
    const scale = ["text-view-title", "text-title", "text-section", "text-section", "text-section", "text-section"];
    scale.forEach((size, i) => {
      const heading = container.querySelector(`h${i + 1}`)!;
      expect(heading.className.split(" "), `h${i + 1}`).toContain(size);
    });
  });

  it("numbers a list that goes on after a paragraph from where it was, not from 1 again", () => {
    // Models often break a numbered list with a paragraph: "2." must still read 2.
    const { container } = render(<Markdown text={"1. Feed the starter.\n\nThen wait.\n\n2. Mix the dough.\n3. Fold it."} />);
    const lists = [...container.querySelectorAll("ol")];
    expect(lists).toHaveLength(2);
    expect(lists[0]!.start).toBe(1);
    expect(lists[1]!.start).toBe(2);
  });

  it("lets a paragraph, a heading and a list in a right-to-left language read from the right", () => {
    // Each takes its direction from its own first letters (`dir="auto"`), so Arabic or Hebrew
    // reads right to left beside English in one answer, and a word in English inside an Arabic
    // sentence stays where it was written.
    const text = "## المجموعة\n\nتأخذ المسار كاملاً من السطر `path` بالتأكيد.\n\n- حرف واحد\n- سطر كامل\n\n1. أولاً\n\nIn English: one or more.";
    const { container } = render(<Markdown text={text} />);
    for (const block of container.querySelectorAll("h2, p, ul, ol")) {
      expect(block.getAttribute("dir"), block.tagName).toBe("auto");
    }
    // Code always reads left to right, also inside an Arabic sentence, and is left out when the
    // sentence's own direction is found: a list item that starts with `\S+` and goes on in
    // Arabic still reads from the right.
    const mixed = render(<Markdown text={"- `\\S+` تعني حرفاً واحداً\n\n```\nGET /api\n```"} />).container;
    const codes = [...mixed.querySelectorAll("code")];
    expect(codes).toHaveLength(2);
    for (const code of codes) expect(code.getAttribute("dir")).toBe("ltr");
    // A list's bullets sit in its padding at its start, which is the right for a list that
    // reads from the right: never outside the column.
    for (const list of container.querySelectorAll("ul, ol")) {
      expect(list.className.split(" ")).toContain("ps-6");
      expect(list.className.split(" ")).not.toContain("pl-6");
    }
  });
});

// WW2 R2-21: a wide code block or table scrolls inside its own frame, and only a pointer could
// scroll it: WebKit, which Tauri uses on macOS and Linux, does not let the keyboard reach a box
// that scrolls. Each is a named region the keyboard can reach, with the focus ring.
describe("Markdown blocks that scroll, for the keyboard (WW2 R2-21)", () => {
  it("lets the keyboard reach a code block's code", () => {
    const { container } = render(<Markdown text={"```\n" + "x".repeat(400) + "\n```"} />);
    const code = within(container).getByRole("region", { name: "Code" });
    expect(code).toBe(container.querySelector("pre"));
    expect(code.tabIndex).toBe(0);
    expect(code.className).toContain("focus-visible:ring-2");
    // Copy code still copies the code alone.
    expect(code.textContent).toBe("x".repeat(400) + "\n");
  });

  // Task WW4 (P-7): every code block was a region named "Code", so a list of regions read
  // "Code, Code, Code"; its head line already shows the fence's language.
  it("names a code block's region with the fence's language, as its head line shows it, and Code alone without one (Task WW4, P-7)", () => {
    const { container } = render(<Markdown text={"```rust\nfn main() {}\n```\n\n```\nplain\n```"} />);
    const regions = within(container).getAllByRole("region");
    expect(regions.map((r) => r.getAttribute("aria-label"))).toEqual(["Code, rust", "Code"]);
    expect(container.querySelector("[data-code-language]")!.textContent).toBe("rust");
  });

  it("lets the keyboard reach a table's frame", () => {
    const { container } = render(<Markdown text={"| a | b |\n| --- | --- |\n| 1 | 2 |"} />);
    const frame = within(container).getByRole("region", { name: "Table" });
    expect(frame).toBe(container.querySelector("table")!.parentElement);
    expect(frame.tabIndex).toBe(0);
    expect(frame.className).toContain("focus-visible:ring-2");
  });
});
