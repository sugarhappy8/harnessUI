/**
 * [0.5.0 C2.2] Prints an offline exported chat web page from a hidden sandboxed iframe so the
 * person can choose Save as PDF in the system print dialog.
 *
 * Uses a dedicated Trusted Types policy (`harnessui-export-print`) that accepts only HTML
 * starting with the exact five-line CSP head emitted by `src-tauri/src/chat_export.rs`.
 */

/** Exact five-line head of every exported web page (pinned against `src-tauri/src/chat_export.rs`). */
export const PAGE_HEAD =
  '<!DOCTYPE html>\n' +
  '<html lang="en">\n' +
  '<meta charset="utf-8">\n' +
  '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src data:; style-src \'unsafe-inline\'">\n' +
  '<meta name="referrer" content="no-referrer">\n';

const POLICY_NAME = "harnessui-export-print";
/** Fallback timeout to clean up the hidden print frame if the browser never fires `afterprint`. */
export const PRINT_CLEANUP_MS = 60_000;

type ExportPrintPolicy = { createHTML(input: string): string };
type PolicyFactory = {
  createPolicy(name: string, rules: { createHTML(input: string): string }): ExportPrintPolicy;
};

let policy: ExportPrintPolicy | null = null;
let policyFactory: unknown = null;

function validateExportHtml(html: string): string {
  if (!html.startsWith(PAGE_HEAD)) {
    throw new TypeError("Trusted Types: expected an exported chat page starting with PAGE_HEAD.");
  }
  return html;
}

function toTrustedExportHtml(html: string): string {
  const checked = validateExportHtml(html);
  const factory = (globalThis as { trustedTypes?: PolicyFactory }).trustedTypes;
  if (!factory) return checked;
  if (policy === null || policyFactory !== factory) {
    policy = factory.createPolicy(POLICY_NAME, { createHTML: validateExportHtml });
    policyFactory = factory;
  }
  return policy.createHTML(checked);
}

/**
 * Loads `html` into a hidden sandboxed iframe (`allow-same-origin allow-modals`, no scripts) and
 * invokes `contentWindow.print()`. Resolves `"printed"` once printing completes or `"unsupported"`
 * if printing is unavailable or throws.
 */
export async function printHtml(html: string): Promise<"printed" | "unsupported"> {
  const trusted = toTrustedExportHtml(html);
  return await new Promise((resolve) => {
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-same-origin allow-modals");
    frame.setAttribute("aria-hidden", "true");
    frame.style.position = "fixed";
    frame.style.right = "0";
    frame.style.bottom = "0";
    frame.style.width = "0";
    frame.style.height = "0";
    frame.style.border = "0";

    let cleaned = false;
    let settled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const cleanup = () => {
      if (cleaned) return;
      cleaned = true;
      if (timer !== null) {
        clearTimeout(timer);
        timer = null;
      }
      frame.remove();
    };

    const finish = (outcome: "printed" | "unsupported") => {
      if (settled) return;
      settled = true;
      resolve(outcome);
    };

    frame.addEventListener(
      "load",
      () => {
        const win = frame.contentWindow;
        if (!win || typeof win.print !== "function") {
          cleanup();
          finish("unsupported");
          return;
        }
        const onAfterPrint = () => {
          cleanup();
          finish("printed");
        };
        win.addEventListener("afterprint", onAfterPrint, { once: true });
        timer = setTimeout(() => {
          cleanup();
          finish("printed");
        }, PRINT_CLEANUP_MS);
        try {
          win.print();
          finish("printed");
        } catch {
          win.removeEventListener("afterprint", onAfterPrint);
          cleanup();
          finish("unsupported");
        }
      },
      { once: true },
    );

    // eslint-disable-next-line no-restricted-properties -- validated by the harnessui-export-print Trusted Types policy above.
    frame.srcdoc = trusted;
    document.body.appendChild(frame);
  });
}
