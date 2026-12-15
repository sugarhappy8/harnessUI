import fs from "node:fs";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PAGE_HEAD, printHtml } from "./printPage";
import { enforceTrustedTypes } from "./testing/trustedTypes";

function makePage(body = "<p>Hello</p>"): string {
  return `${PAGE_HEAD}<title>Chat</title></head><body>${body}</body></html>`;
}

function attachMockPrint(
  onPrint: (win: Window) => void,
  triggerAfterPrint = true,
): () => void {
  const origAppend = document.body.appendChild.bind(document.body);
  const spy = vi.spyOn(document.body, "appendChild").mockImplementation(<T extends Node>(node: T): T => {
    if (node instanceof HTMLIFrameElement) {
      node.addEventListener(
        "load",
        () => {
          const win = node.contentWindow;
          if (win) {
            win.print = () => {
              onPrint(win);
              if (triggerAfterPrint) {
                win.dispatchEvent(new Event("afterprint"));
              }
            };
          }
        },
        { capture: true, once: true },
      );
    }
    return origAppend(node);
  });
  return () => spy.mockRestore();
}

describe("[0.5.0 C2.2] printPage", () => {
  afterEach(() => {
    for (const f of document.querySelectorAll("iframe")) f.remove();
  });

  it("removes the iframe after printing", async () => {
    let printed = false;
    const restore = attachMockPrint(() => {
      printed = true;
    });
    try {
      const result = await printHtml(makePage());
      expect(result).toBe("printed");
      expect(printed).toBe(true);
      expect(document.querySelectorAll("iframe")).toHaveLength(0);
    } finally {
      restore();
    }
  });

  it("returns unsupported when print throws", async () => {
    const restore = attachMockPrint(() => {
      throw new Error("no print dialog");
    }, false);
    try {
      const result = await printHtml(makePage());
      expect(result).toBe("unsupported");
      expect(document.querySelectorAll("iframe")).toHaveLength(0);
    } finally {
      restore();
    }
  });

  it("sets the page through its own Trusted Types policy", async () => {
    const tt = enforceTrustedTypes();
    const before = tt.violations.length;
    const restore = attachMockPrint(() => {});
    try {
      const result = await printHtml(makePage("<p>Trusted</p>"));
      expect(result).toBe("printed");
      expect(tt.violations.slice(before)).toEqual([]);
    } finally {
      restore();
      tt.stop();
    }
  });

  it("makes its policy once", async () => {
    const restore = attachMockPrint(() => {});
    try {
      expect(await printHtml(makePage("<p>One</p>"))).toBe("printed");
      expect(await printHtml(makePage("<p>Two</p>"))).toBe("printed");
    } finally {
      restore();
    }
  });

  it("refuses a page that does not start with the export's head", async () => {
    await expect(printHtml("<html><body><script>alert(1)</script></body></html>")).rejects.toThrow();
    expect(document.querySelectorAll("iframe")).toHaveLength(0);
  });

  it("uses the same page head as chat_export.rs", () => {
    const rustPath = path.resolve(process.cwd(), "src-tauri/src/chat_export.rs");
    const rust = fs.readFileSync(rustPath, "utf8");
    const match = rust.match(/pub const PAGE_HEAD: &str = "((?:[^"\\]|\\[\s\S])*)";/);
    expect(match).not.toBeNull();
    const unwrapped = match![1]!.replace(/\\\r?\n[ \t]*/g, "");
    const rustHead = JSON.parse(`"${unwrapped}"`) as string;
    expect(PAGE_HEAD).toBe(rustHead);
  });
});
