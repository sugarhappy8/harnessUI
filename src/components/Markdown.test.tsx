import { describe, expect, it, afterEach, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Markdown } from "./Markdown";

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
});
