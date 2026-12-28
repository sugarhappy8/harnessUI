import { describe, expect, it, afterEach, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Markdown, serializeTableCsv, serializeTableTsv } from "./Markdown";
import { CHAT_WORDS } from "../lib/words";

const link = vi.hoisted(() => ({ openUrl: vi.fn(), inApp: false }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: link.openUrl }));
vi.mock("../lib/ipc", async (original) => ({
  ...(await original<typeof import("../lib/ipc")>()),
  isTauri: () => link.inApp,
}));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("Markdown (0.5.0 B12)", () => {
  it("B12: draws code blocks at 13.5 px (0.84375rem) with line height 1.7, and inline code at 13.5 px", () => {
    const { container } = render(
      <Markdown text={"Use `alpha()` here.\n\n```ts\nconst x = 1;\n```"} />,
    );
    const pre = container.querySelector("pre");
    expect(pre).toBeTruthy();
    const preClasses = pre!.className.split(/\s+/);
    expect(preClasses).toContain("text-[0.84375rem]");
    expect(preClasses).toContain("leading-[1.7]");

    const inlineCode = [...container.querySelectorAll("code")].find((el) => el.closest("pre") === null);
    expect(inlineCode).toBeTruthy();
    expect(inlineCode!.className.split(/\s+/)).toContain("text-[0.84375rem]");
  });

  it("shows line counts, toggles soft wrap, and collapses long code blocks", () => {
    const longBody = Array.from({ length: 26 }, (_, i) => `const line${i + 1} = ${i + 1};`).join("\n");
    const { container } = render(<Markdown text={`\`\`\`ts\n${longBody}\n\`\`\``} />);

    expect(container.querySelector("[data-code-lines]")?.textContent).toBe("26 lines");

    const wrapBtn = screen.getByRole("button", { name: "Wrap" });
    expect(wrapBtn.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(wrapBtn);
    expect(screen.getByRole("button", { name: "Unwrap" }).getAttribute("aria-pressed")).toBe("true");
    expect(container.querySelector("pre")!.className).toContain("whitespace-pre-wrap");

    const collapseBtn = screen.getByRole("button", { name: "Collapse" });
    expect(collapseBtn.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(collapseBtn);
    expect(container.querySelector("pre")).toBeNull();
    const showAll = screen.getByRole("button", { name: "Show all 26 lines" });
    fireEvent.click(showAll);
    expect(container.querySelector("pre")).toBeTruthy();
  });

  it("says when a link could not be opened, with its address, until it is asked again", async () => {
    link.inApp = true;
    try {
      render(<Markdown text={"[docs](https://example.com/a)"} />);
      const press = (name: string) => act(async () => fireEvent.click(screen.getByRole("button", { name })));
      link.openUrl.mockRejectedValueOnce(new Error("no browser"));
      await press("docs");
      await press("Open in browser");
      expect(link.openUrl).toHaveBeenCalledWith("https://example.com/a");
      expect(screen.getByRole("alert").textContent).toBe(CHAT_WORDS.linkNotOpened);
      expect(screen.getByText("https://example.com/a")).toBeTruthy();

      link.openUrl.mockResolvedValueOnce(undefined);
      await press("Open in browser");
      expect(screen.queryByRole("alertdialog")).toBeNull();
      await press("docs");
      expect(screen.queryByRole("alert")).toBeNull();
    } finally {
      link.inApp = false;
    }
  });

  it("copies code and shows green Copied feedback", async () => {
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(<Markdown text={"```js\nconsole.log(42);\n```"} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Copy code" }));
    });
    expect(writeText).toHaveBeenCalledWith("console.log(42);\n");
    expect(screen.getByRole("button", { name: "Copied" })).toBeTruthy();
  });

  it("serializes tables as TSV and RFC-4180 CSV and copies via header buttons", async () => {
    expect(
      serializeTableTsv([
        ["Name", "Note"],
        ["A", "line1\nline2\tmore"],
      ]),
    ).toBe("Name\tNote\nA\tline1 line2 more");
    expect(
      serializeTableCsv([
        ["Name", "Note"],
        ['Bob "B"', "x, y"],
      ]),
    ).toBe('Name,Note\n"Bob ""B""","x, y"');

    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <Markdown
        text={"| Name | Score |\n| --- | --- |\n| Ada | 10 |\n| Grace, H | 20 |"}
      />,
    );
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Copy table" }));
    });
    expect(writeText).toHaveBeenLastCalledWith("Name\tScore\nAda\t10\nGrace, H\t20");
    expect(screen.getByRole("button", { name: "Copied" })).toBeTruthy();

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Copy CSV" }));
    });
    expect(writeText).toHaveBeenLastCalledWith('Name,Score\nAda,10\n"Grace, H",20');
    expect(screen.getByRole("button", { name: "Copied CSV" })).toBeTruthy();
  });
});
