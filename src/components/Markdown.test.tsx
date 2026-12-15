import { describe, expect, it, afterEach } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { Markdown } from "./Markdown";

afterEach(cleanup);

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
});
