// Takes the Studio screenshots with Playwright's Chromium, in the light and dark themes, and
// measures each screen.
//
//   node e2e/preview/shoot.mjs [--out DIR] [--base URL] [--only a,b2,t-*,...] [--themes light,dark]
//                              [--scale 2] [--zoom 1.5] [--strict]
//
// The preview dev server must be running (`npm run preview:serve`, see README.md). Each screen
// starts from a fresh page, so one screen's clicks never leak into the next. Every screen is
// driven through the UI the way a person would (clicks, typing), except where a comment says
// otherwise.
//
// After each screen it records the commands the mock did not answer, whether the page scrolls
// sideways, and the body share (the share of visible text characters set at 14 px or more), and
// prints them as a table. With --strict it exits 1 on an unanswered command, any sideways
// scroll, or a body share under 0.5 on a Studio screen (all but i, i2 and x1-x4): design 10.4.
//
// --zoom 1.5 shoots every selected screen as the app looks at 150%: the zoom keys (Ctrl or Cmd
// with + - 0), or a person's text size, as a webview draws page zoom. The page is laid out in a
// window `zoom` times smaller and drawn `zoom` times larger, so a screen's size (its viewport, or
// 1280x800) is still the window's, as the picture is, and the page sees what it sees there:
// `innerWidth`, the media queries and `vw` and `vh` follow the smaller window, and rem and px are
// bigger on the picture. (A `zoom` style on the root element is not the same: Chromium scales
// `vw` and `vh` with it, so a box of `92vh` is taller than the window and every dialog looks cut
// off.) Pictures taken so get "-zoom150" at the end of their name; the E1 screens below set their
// own zoom and are named for it.
import path from "node:path";
import fs from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const here = path.dirname(fileURLToPath(import.meta.url));

// Playwright is not a dependency: a global install, or PLAYWRIGHT_PATH.
let playwright;
try {
  playwright = require("playwright");
} catch {
  playwright = require(process.env.PLAYWRIGHT_PATH || "/opt/node22/lib/node_modules/playwright");
}

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 ? args[i + 1] : fallback;
};
const STRICT = args.includes("--strict");
const REPO = path.resolve(here, "../..");
const OUT = path.resolve(opt("out", path.join(REPO, ".cache/preview/after")));
const BASE = opt("base", `http://127.0.0.1:${process.env.PREVIEW_PORT || 5199}/e2e/preview/index.html`);
const ONLY = opt("only", "") ? opt("only", "").split(",") : null;
const THEMES = opt("themes", "light,dark").split(",");
const SCALE = Number(opt("scale", "2"));
const ZOOM = Number(opt("zoom", "1"));
if (!(ZOOM >= 0.25 && ZOOM <= 5)) throw new Error(`--zoom ${opt("zoom", "")}: a factor from 0.25 to 5, as 1.5 for 150%`);
const PROMPT = "A paper boat on a rain puddle, macro photo, shallow depth of field";
/** Screens that are not Studio's own (Settings, the chat screen): no body-share rule. */
const NOT_STUDIO = new Set(["i", "i2", "i3", "i4", "i5", "i6", "x1", "x2", "x3"]);

fs.mkdirSync(OUT, { recursive: true });

const settle = (page, ms = 700) => page.waitForTimeout(ms);

async function open(page, query = "view=studio") {
  await page.goto(`${BASE}?${query}`, { waitUntil: "networkidle" });
  // [0.5.0 E1.1] The chat list may be folded: a window narrower than 616 px for the page (a small
  // window at a big zoom) starts without it, and Show chats is on the chat's top bar.
  // (`attached`: the chat is mounted, hidden, under Studio, and its Show chats comes first.)
  await page.waitForSelector("[data-studio-view], nav[aria-label='Chat history'], button[aria-label^='Show chats']", { state: "attached" });
  // Tiles read their pictures once near the screen; the pictures are drawn on a canvas.
  await settle(page, 1200);
}

/** [0.5.0 E1.1] The chat list, shown with the button a person presses when a window too narrow for
 *  it (a zoomed one) has folded it: Show chats on the chat's top bar, the list button of Studio's
 *  and Voice's. Nothing happens where the list is shown. */
async function showList(page) {
  if (await page.locator("nav[aria-label='Chat history']").count()) return;
  // (`:visible`: under Studio the chat is mounted, hidden, with its own Show chats.)
  await page.locator("button[aria-label^='Show chats']:visible, button[aria-label='Show or hide the chat list']:visible").first().click();
  await page.waitForSelector("nav[aria-label='Chat history']");
  await settle(page, 400);
}

/** Opens a chat from the chat list. A chat's row is its own button; its Rename and Delete
 *  buttons are named after the chat too, so the row is found by its `data-chat-row`. It is pressed
 *  near its left edge: with `?projects=1` a row has five buttons, and once they show the middle of
 *  the row is one of them. */
async function openChat(page, title) {
  await showList(page);
  await page.locator("[data-chat-row]", { hasText: title }).click({ position: { x: 24, y: 14 } });
}

/** Studio's middle column scrolled to its top (the card stream opens at its bottom). */
const mainToTop = (page) =>
  page.locator("[data-studio-view] main").evaluate((el) => {
    el.scrollTop = 0;
  });

const typePrompt = (page) => page.getByRole("textbox", { name: "Prompt" }).fill(PROMPT);

/** The model sheet, opened from the composer's model chip. */
async function openSheet(page) {
  await page.locator("[data-model-chip] button").click();
  await settle(page, 600);
}

/** A model's row or Recent tile in the open model sheet. */
const sheetRow = (page, name) => page.getByRole("dialog", { name: "Choose a model" }).getByRole("button", { name }).first();

async function openLocalModels(page) {
  await page.getByRole("button", { name: "Get models" }).click();
  await settle(page, 700);
}

/** The side panel, opened from the composer's Settings. */
async function openSettings(page) {
  await page.getByRole("button", { name: "Settings", exact: true }).last().click();
  await settle(page, 500);
}

/** The app's Settings, from the sidebar's gear: the first "Settings" button on the page (the
 *  composer's own Settings, which opens Studio's side panel, comes after it since Task U3). */
async function openAppSettings(page) {
  // [0.5.0 E1.1] Where a zoomed window has folded the chat list there is no gear to press: the key.
  if (!(await page.locator("nav[aria-label='Chat history']").count())) {
    await page.keyboard.press("ControlOrMeta+,");
    return;
  }
  await page.getByRole("button", { name: "Settings", exact: true }).first().click();
}

/** The Models dialog, from the list's button, or by its key where a zoomed window folded the list. */
async function openModelsDialog(page) {
  if (!(await page.locator("nav[aria-label='Chat history']").count())) {
    await page.keyboard.press("ControlOrMeta+m");
    return;
  }
  await page.getByRole("button", { name: "Models" }).click();
}

/** Hugging Face searched from Get models' field, at the top of the view (Task U5). */
async function search(page, words) {
  const box = page.getByRole("searchbox", { name: "Search Hugging Face" });
  await box.fill(words);
  await box.press("Enter");
  await settle(page, 700);
}

/** A result opened from its card's heading button: its detail panel slides over the right half
 *  (Task U6). */
async function openResult(page, repo) {
  await page.getByRole("article", { name: repo, exact: true }).getByRole("button", { name: repo, exact: true }).click();
  await settle(page, 900);
}

/** A catalog model's detail panel, opened from its card's Download (Task U6). */
async function openCatalogPanel(page, name) {
  await page.getByRole("article", { name }).getByRole("button", { name: "Download" }).click();
  await settle(page, 900);
}

const SCREENS = [
  {
    id: "a",
    name: "a-main-view",
    run: async (page) => {
      await open(page);
      await typePrompt(page);
      await settle(page, 600);
    },
  },
  {
    id: "b",
    name: "b-model-picker-open",
    run: async (page) => {
      await open(page);
      await openSheet(page);
    },
  },
  {
    id: "b2",
    name: "b2-after-switching-model",
    run: async (page) => {
      await open(page);
      await typePrompt(page);
      // A setting changed first, so the switch has something to say about it.
      await page.getByRole("button", { name: /^How many/ }).click();
      await settle(page, 300);
      await page.getByRole("menuitemradio", { name: "2", exact: true }).click();
      await settle(page, 300);
      await openSheet(page);
      await sheetRow(page, /^Nano Banana 2\.1(?! Pro)/).click();
      await settle(page, 900);
    },
  },
  {
    id: "c0",
    name: "c0-studio-menu",
    run: async (page) => {
      await open(page);
      await page.getByRole("button", { name: "Studio menu" }).click();
      await settle(page, 500);
    },
  },
  {
    id: "c",
    name: "c-get-local-models",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await mainToTop(page);
      await settle(page, 300);
    },
  },
  {
    id: "c2",
    name: "c2-get-local-models-as-opened",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
    },
  },
  {
    id: "l",
    name: "l-get-models-narrow-900x650",
    viewport: { width: 900, height: 650 },
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
    },
  },
  {
    id: "m",
    name: "m-get-models-loras",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await page.getByRole("group", { name: "Show" }).getByRole("button", { name: "LoRAs" }).click();
      await settle(page, 700);
    },
  },
  {
    id: "d",
    name: "d-hf-search-results",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await search(page, "z-image");
    },
  },
  {
    id: "d2",
    name: "d2-hf-result-supported",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await search(page, "z-image");
      await openResult(page, "leejet/Z-Image-Turbo-GGUF");
    },
  },
  {
    id: "d3",
    name: "d3-hf-result-not-supported",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await search(page, "z-image");
      await openResult(page, "Tongyi-MAI/Z-Image-Turbo");
    },
  },
  {
    id: "e0",
    name: "e0-local-notice-before-first-download",
    run: async (page) => {
      // The catalog card's Download opens its detail panel (Task U6); the panel's Download shows
      // the note first, over the panel.
      await open(page, "view=studio&notice=0");
      await openLocalModels(page);
      await mainToTop(page);
      await openCatalogPanel(page, "Z-Image Turbo");
      await page.getByRole("dialog", { name: "Z-Image Turbo" }).getByRole("button", { name: "Download" }).click();
      await settle(page, 700);
    },
  },
  {
    id: "e",
    // The file name stays so the pair lines up: since Task U6 the review before a download is
    // the detail panel (here Z-Image Turbo's, the model 0.1.2's confirmation was shot for).
    name: "e-download-dialog",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await mainToTop(page);
      await openCatalogPanel(page, "Z-Image Turbo");
    },
  },
  {
    id: "e2",
    name: "e2-downloading-row",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await mainToTop(page);
      await openCatalogPanel(page, "Z-Image Turbo");
      await page.getByRole("dialog", { name: "Z-Image Turbo" }).getByRole("button", { name: "Download" }).click();
      await settle(page, 900);
      // The panel shows the download too; closed, the card does.
      await page.keyboard.press("Escape");
      await settle(page, 500);
      await mainToTop(page);
      await settle(page, 300);
    },
  },
  {
    id: "p",
    name: "p-download-indicator",
    run: async (page) => {
      // Z-Image Turbo's download started from its detail panel, then Back to the results.
      await open(page);
      await openLocalModels(page);
      await mainToTop(page);
      await openCatalogPanel(page, "Z-Image Turbo");
      await page.getByRole("dialog", { name: "Z-Image Turbo" }).getByRole("button", { name: "Download" }).click();
      await settle(page, 700);
      await page.keyboard.press("Escape");
      await settle(page, 400);
      await page.getByRole("button", { name: "Back" }).click();
      await settle(page, 500);
      // Not through the UI: the backend's `download-progress` events for two more of Studio's
      // downloads, an SDXL model that has just finished and a LoRA still downloading.
      await page.evaluate(async () => {
        const base = { fileCount: 1, error: null, unverified: false, checking: false };
        await window.__preview.emit("download-progress", {
          ...base,
          id: "group-sdxl",
          repo: "stabilityai/stable-diffusion-xl-base-1.0",
          label: "sd_xl_base_1.0",
          bytesDone: 6_938_078_334,
          bytesTotal: 6_938_078_334,
          status: "done",
          bytesPerSecond: null,
          generatorKind: "image",
          genModelId: "hf:stabilityai/stable-diffusion-xl-base-1.0:sd_xl_base_1.0.safetensors",
        });
        await window.__preview.emit("download-progress", {
          ...base,
          id: "group-lora",
          repo: "nerijs/pixel-art-xl",
          label: "pixel-art-xl-lcm",
          bytesDone: 61_000_000,
          bytesTotal: 170_000_000,
          status: "downloading",
          bytesPerSecond: 9_500_000,
          generatorKind: null,
          genModelId: null,
          loraId: "hf:nerijs/pixel-art-xl:pixel-art-xl-lcm.safetensors",
        });
      });
      await settle(page, 600);
      await page.locator("[data-download-indicator]").click();
      await settle(page, 600);
    },
  },
  {
    id: "e3",
    name: "e3-detail-many-quantisations",
    run: async (page) => {
      // Wan 2.2 A14B: 15 quantisations of a high-noise and a low-noise model.
      await open(page);
      await openLocalModels(page);
      await page.getByRole("group", { name: "Show" }).getByRole("button", { name: "Video" }).click();
      await settle(page, 500);
      await search(page, "wan 2.2");
      await openResult(page, "QuantStack/Wan2.2-T2V-A14B-GGUF");
    },
  },
  {
    id: "e4",
    name: "e4-detail-openrail-model-type",
    run: async (page) => {
      // SDXL: one file, an OpenRAIL licence (amber) and two model types.
      await open(page);
      await openLocalModels(page);
      await search(page, "sdxl");
      await openResult(page, "stabilityai/stable-diffusion-xl-base-1.0");
    },
  },
  {
    id: "e5",
    name: "e5-detail-narrow-900x650",
    viewport: { width: 900, height: 650 },
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await search(page, "z-image");
      await openResult(page, "leejet/Z-Image-Turbo-GGUF");
    },
  },
  {
    id: "f",
    name: "f-advanced-panel",
    run: async (page) => {
      await open(page);
      await openSettings(page);
      await page.getByRole("button", { name: /^Advanced/ }).click();
      await settle(page, 500);
    },
  },
  {
    id: "f2",
    name: "f2-advanced-panel-full-height",
    // Wide enough for the side panel to be docked (from 1400 px), so it can be shot whole.
    viewport: { width: 1440, height: 1640 },
    element: "[data-studio-panel]",
    run: async (page) => {
      await open(page);
      await openSettings(page);
      await page.getByRole("button", { name: /^Advanced/ }).click();
      await settle(page, 500);
    },
  },
  {
    id: "lr",
    name: "l-loras",
    run: async (page) => {
      // SDXL picked from the model chip, then two LoRAs added from the composer's LoRAs button:
      // the panel opens on its LoRAs. One is for SDXL, the other for Z-Image ("may not fit").
      await open(page);
      await openSheet(page);
      await sheetRow(page, /^sd_xl_base_1\.0/).click();
      await settle(page, 500);
      await page.locator("[data-loras-button]").click();
      await settle(page, 600);
      const panel = page.getByRole("dialog", { name: "Settings" });
      for (const name of ["pixel-art-xl", "anime-style-v2"]) {
        await panel.getByRole("button", { name: "Add", exact: true }).click();
        await settle(page, 300);
        await page.getByRole("menuitem", { name: new RegExp(name) }).click();
        await settle(page, 400);
      }
      // The first one a little weaker: its slider moved with the keyboard.
      const strength = panel.getByRole("slider", { name: "Strength of pixel-art-xl" });
      await strength.focus();
      for (let i = 0; i < 4; i++) await strength.press("ArrowLeft");
      await strength.blur();
      await page.locator('[data-settings-section="loras"]').evaluate((el) => el.scrollIntoView({ block: "start" }));
      await settle(page, 500);
    },
  },
  {
    id: "mf",
    name: "m-model-files",
    run: async (page) => {
      // The untested model (flux-dev-copy, set up by hand as SDXL), its Files section in view,
      // with another model type picked: its plan shows before anything downloads (fix round 1).
      await open(page);
      await openSheet(page);
      await sheetRow(page, /^flux-dev-copy/).click();
      await settle(page, 500);
      await openSettings(page);
      const files = page.locator('[data-settings-section="files"]');
      await files.evaluate((el) => el.scrollIntoView({ block: "start" }));
      await settle(page, 300);
      await files.getByRole("combobox", { name: "Model type" }).click();
      await settle(page, 300);
      await page.getByRole("option", { name: /^Z-Image/ }).click();
      await settle(page, 700);
      await files.evaluate((el) => el.scrollIntoView({ block: "start" }));
      await settle(page, 500);
    },
  },
  {
    id: "g",
    name: "g-gallery-grid",
    run: async (page) => {
      await open(page);
      await page.getByRole("button", { name: "Grid" }).click();
      await settle(page, 600);
      await mainToTop(page);
      await settle(page, 900);
    },
  },
  {
    id: "g2",
    name: "g2-gallery-grid-as-opened",
    run: async (page) => {
      await open(page);
      await page.getByRole("button", { name: "Grid" }).click();
      await settle(page, 1200);
    },
  },
  {
    id: "g3",
    name: "g3-gallery-grid-select",
    run: async (page) => {
      // Select mode (Task U9): a box on every tile, two ticked, and the bar of actions.
      await open(page);
      await page.getByRole("button", { name: "Grid" }).click();
      await settle(page, 600);
      await page.getByRole("button", { name: "Select", exact: true }).click();
      await settle(page, 400);
      for (const id of ["coast-o2", "coast-o3"]) {
        await page.locator(`[data-output-tile="${id}"] [role=checkbox]`).click();
        await settle(page, 200);
      }
      await settle(page, 600);
    },
  },
  {
    id: "g4",
    name: "g4-gallery-grid-tile-actions",
    run: async (page) => {
      // A tile's actions and its prompt, shown as the keyboard reaches it (Task U9).
      await open(page);
      await page.getByRole("button", { name: "Grid" }).click();
      await settle(page, 600);
      await page.locator('[data-output-tile="coast-o2"] button').first().focus();
      await page.keyboard.press("Tab");
      await settle(page, 600);
    },
  },
  {
    id: "h",
    name: "h-viewer",
    run: async (page) => {
      await open(page);
      await page.getByRole("button", { name: "Grid" }).click();
      await settle(page, 600);
      await mainToTop(page);
      await settle(page, 600);
      await page.locator('[data-output-tile="coast-o2"] button').first().click();
      await settle(page, 1200);
    },
  },
  {
    id: "i",
    name: "i-settings-studio",
    run: async (page) => {
      await open(page);
      await openAppSettings(page);
      await settle(page, 500);
      await page.getByRole("tab", { name: "Studio" }).click();
      await settle(page, 700);
    },
  },
  {
    id: "i2",
    name: "i2-settings-studio-lower",
    run: async (page) => {
      await open(page);
      await openAppSettings(page);
      await settle(page, 500);
      await page.getByRole("tab", { name: "Studio" }).click();
      await settle(page, 600);
      await page.locator("[role=dialog] div.overflow-y-auto.p-5").evaluate((el) => {
        el.scrollTop = el.scrollHeight;
      });
      await settle(page, 300);
    },
  },
  // [0.5.0 E10.2] Settings → Local models, MCP servers, Diagnostics, and Computer use with realistic mock data.
  {
    id: "i3",
    name: "i3-settings-local-models",
    run: async (page) => {
      await open(page, "");
      await openAppSettings(page);
      await settle(page, 400);
      await page.getByRole("tab", { name: "Local models" }).click();
      await settle(page, 600);
    },
  },
  {
    id: "i4",
    name: "i4-settings-mcp",
    run: async (page) => {
      await open(page, "");
      await openAppSettings(page);
      await settle(page, 400);
      await page.getByRole("tab", { name: "MCP servers" }).click();
      await settle(page, 600);
    },
  },
  {
    id: "i5",
    name: "i5-settings-diagnostics",
    run: async (page) => {
      await open(page, "");
      await openAppSettings(page);
      await settle(page, 400);
      await page.getByRole("tab", { name: "Diagnostics" }).click();
      await settle(page, 600);
    },
  },
  {
    id: "i6",
    name: "i6-settings-computer",
    run: async (page) => {
      await open(page, "");
      await openAppSettings(page);
      await settle(page, 400);
      await page.getByRole("tab", { name: "Computer use" }).click();
      await settle(page, 600);
    },
  },
  {
    id: "j",
    name: "j-main-view-narrow-900x650",
    viewport: { width: 900, height: 650 },
    run: async (page) => {
      await open(page);
      await typePrompt(page);
      await settle(page, 600);
    },
  },
  {
    id: "k",
    name: "k-video-tab",
    run: async (page) => {
      await open(page);
      await page.getByRole("tab", { name: "Video" }).click();
      await settle(page, 1200);
    },
  },
  {
    id: "o",
    name: "o-inpainting-inputs",
    run: async (page) => {
      await open(page);
      // The SDXL inpainting model, picked from the composer's model chip: its zones show.
      await openSheet(page);
      await sheetRow(page, /^sd_xl_inpainting_0\.1/).click();
      await settle(page, 500);
      await page.getByRole("textbox", { name: "Prompt" }).fill("A red door in a whitewashed wall");
      await settle(page, 600);
    },
  },
  {
    id: "z1",
    name: "z1-first-use-empty",
    run: async (page) => {
      await open(page, "view=studio&empty=1");
    },
  },
  {
    id: "z3",
    name: "z3-no-models-empty",
    run: async (page) => {
      // Nothing installed and nothing in the catalog fits: Get models first, the cloud second.
      await open(page, "view=studio&empty=1&fits=0");
    },
  },
  {
    id: "z5",
    name: "z5-no-video-models",
    run: async (page) => {
      // Picture models installed, no video model installed or fitting: the Video tab's card names
      // its kind, never "No models on this computer yet" (U9 fix round 1).
      await open(page, "view=studio&empty=1&pictures=1");
      await page.getByRole("tab", { name: "Video" }).click();
      await settle(page, 900);
    },
  },
  {
    id: "z4",
    name: "z4-first-use-opens-model",
    run: async (page) => {
      // First use: the card's button opens the model that fits in Get models' detail panel.
      await open(page, "view=studio&empty=1");
      await page.getByRole("main").getByRole("button", { name: /^Get FLUX\.2 klein/ }).click();
      await settle(page, 900);
    },
  },
  {
    id: "z2",
    name: "z2-first-use-model-picker",
    run: async (page) => {
      await open(page, "view=studio&empty=1");
      await openSheet(page);
    },
  },
  {
    id: "n",
    name: "n-import-dialog",
    run: async (page) => {
      // Add a model file from the model sheet's foot; the mocked file chooser answers at once.
      await open(page);
      await openSheet(page);
      await page.getByRole("dialog", { name: "Choose a model" }).getByRole("button", { name: "Add a model file" }).click();
      await settle(page, 900);
    },
  },
  {
    id: "q",
    name: "q-model-sheet-narrow",
    viewport: { width: 900, height: 650 },
    run: async (page) => {
      await open(page);
      await openSheet(page);
    },
  },
  {
    id: "x1",
    name: "x1-chat-screen-for-comparison",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 1000);
    },
  },
  {
    id: "x2",
    name: "x2-chat-model-menu-for-comparison",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 800);
      await page.getByRole("button", { name: "Model for this chat" }).click();
      await settle(page, 600);
    },
  },
  {
    id: "x3",
    name: "x3-models-dialog-for-comparison",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await openModelsDialog(page);
      await settle(page, 900);
    },
  },
];

// [0.4.1 T5] Talk: the Talk button beside the mic, and the talk panel in each phase, at the three
// sizes the plan names. "needs" is driven through the UI (no speech model and no voice model,
// then the Talk button); the phases after it need a microphone, so the page sets the store as
// Talk would (`__preview.showTalk`, main.tsx). These run with motion on, so the circle shows its
// size for the level (`still`: the reduced-motion look, colour only).
const TALK_SIZES = [
  { tag: "1200", viewport: { width: 1200, height: 800 } },
  { tag: "1024", viewport: { width: 1024, height: 768 } },
  { tag: "720", viewport: { width: 720, height: 480 } },
];
const TALK_STATES = [
  {
    id: "t-button",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.getByRole("button", { name: "Talk with the model" }).hover();
      await settle(page, 300);
    },
  },
  {
    id: "t-needs",
    run: async (page) => {
      await open(page, "dictate=none&voice=none");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.getByRole("button", { name: "Talk with the model" }).click();
      await page.waitForSelector("[data-need]");
      await settle(page, 600);
    },
  },
  ...["listening", "hearing", "thinking", "speaking", "waiting", "paused", "failed"].map((phase) => ({
    id: `t-${phase}`,
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.evaluate((p) => window.__preview.showTalk(p), phase);
      await settle(page, 900);
    },
  })),
  // [0.5.0 A10] Listening in a chat set to Full access, and to Allow all: the warning line and
  // Ask first for this chat under the one line. The chat is put in the mode as the header's menu
  // does it (`showTalk`'s second argument), so the header and the panel agree.
  ...[
    ["fullaccess", "fullAccess"],
    ["allowall", "allowAll"],
  ].map(([tag, mode]) => ({
    id: `t-listening-${tag}`,
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.evaluate(([p, m]) => window.__preview.showTalk(p, m), ["listening", mode]);
      await settle(page, 900);
    },
  })),
  // [0.5.0 A10] Talk started on the first screen, before any chat is open: the first words will make
  // the chat, in the mode every chat starts in (`?approval=`), so the line shows that mode, with no
  // button (there is no chat to put back in Ask first yet).
  ...[
    ["fullaccess", "fullAccess"],
    ["allowall", "allowAll"],
  ].map(([tag, mode]) => ({
    id: `t-listening-nochat-${tag}`,
    run: async (page) => {
      await open(page, `approval=${mode}`);
      await settle(page, 600);
      await page.evaluate(() => window.__preview.showTalk("listening"));
      await settle(page, 900);
    },
  })),
  {
    // [0.5.0 A8.1] Talk heard a short "Okay" and dropped it as made up: the notice shows in place
    // of the line for 2.5 s, on screen only.
    id: "t-notcaught",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.evaluate(() => window.__preview.showTalk("notCaught"));
      await settle(page, 900);
    },
  },
  {
    id: "t-hearing-still",
    still: true,
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.evaluate(() => window.__preview.showTalk("hearing"));
      await settle(page, 600);
    },
  },
];
for (const state of TALK_STATES) {
  for (const size of TALK_SIZES) {
    SCREENS.push({
      id: `${state.id}-${size.tag}`,
      name: `${state.id}-${size.tag}`,
      viewport: size.viewport,
      motion: !state.still,
      run: state.run,
    });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("t-")) NOT_STUDIO.add(screen.id);

// [0.5.0 A4] The Models dialog, opened as x3 opens it, at each of the three sizes. The dialog is
// 38rem tall; in a 720x480 window it must shrink, so that its title and Close models stay on
// screen. The run throws when Close models is off-screen: that is a failed screen (r.error), and
// --strict exits 1 for it.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `x4-${size.tag}`,
    name: `x4-models-dialog-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await openModelsDialog(page);
      await settle(page, 900);
      const box = await page.getByRole("button", { name: "Close models" }).boundingBox();
      if (!box) throw new Error("Close models is not visible");
      // The page's own window: the screen's size, unless the run is zoomed (--zoom).
      const high = page.viewportSize().height;
      if (box.y < 0 || box.y + box.height > high) {
        throw new Error(`Close models is off-screen: top ${Math.round(box.y)}, bottom ${Math.round(box.y + box.height)}, window ${high} px high`);
      }
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("x4-")) NOT_STUDIO.add(screen.id);

// [0.5.0 A3.2] A reply that broke after some text (code `cut_off`): the newest reply's box offers
// Continue and Regenerate, in a notice. Its chat is "Vulkan or ROCm on a 7600?", whose older reply
// failed and keeps the plain box. At the three sizes, both themes. Continue ignores clicks for
// 700 ms after it appears, so the shot waits until it is armed.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `a3-cutoff-${size.tag}`,
    name: `a3-cutoff-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Vulkan or ROCm on a 7600?");
      // The chat opens at its bottom, where the model gate and the message box take most of a
      // 720x480 window: the newest reply's Continue is scrolled into view (the release branch
      // before A3.2 has none, so its shot stays at the bottom).
      const continueButton = page.getByRole("button", { name: "Continue", exact: true });
      if (await continueButton.count()) await continueButton.scrollIntoViewIfNeeded();
      await settle(page, 1000);
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("a3-")) NOT_STUDIO.add(screen.id);

// [0.5.0 B20.3] The shortcut sheet, opened with Ctrl+/ (⌘/ on the Mac) as a person does, as a Windows computer and
// as a Mac, at the three sizes. The app's one Mac check (src/lib/shortcut.ts) reads
// navigator.platform when the page loads, so each of these screens sets it with an init script,
// which runs before the page's own scripts: "Win32" or "MacIntel". Both are set, never left to the
// machine the shots are taken on (Chromium on a Mac says "MacIntel" by itself). No other screen
// sets it. `--only 'y20-shortcuts-*'` takes all six; `--only 'y20-shortcuts-mac-*'` the Mac's.
const SHEET_PLATFORMS = [
  { tag: "", platform: "Win32" },
  { tag: "mac-", platform: "MacIntel" },
];
for (const { tag, platform } of SHEET_PLATFORMS) {
  for (const size of TALK_SIZES) {
    SCREENS.push({
      id: `y20-shortcuts-${tag}${size.tag}`,
      name: `y20-shortcuts-${tag}${size.tag}`,
      viewport: size.viewport,
      platform,
      run: async (page) => {
        await open(page, "");
        await openChat(page, "Refactor the download queue");
        await settle(page, 600);
        // The app's own modifier: Command on a Mac, where Control opens nothing.
        await page.keyboard.press(platform === "MacIntel" ? "Meta+/" : "Control+/");
        await page.getByRole("dialog", { name: "Keyboard shortcuts" }).waitFor();
        await settle(page, 500);
      },
    });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("y20-")) NOT_STUDIO.add(screen.id);

// [0.5.0 A6] The chat list past its first 500 chats. `?chats=734` makes the mock hold that many
// (mock/data.ts), so the sidebar asks for 500, says "Search 734 chats" in the search box, and ends
// its list with *Show older chats*. Each press adds 200: the second one brings the last of them,
// and the row goes. Shot as Windows ("Ctrl+K") and as a Mac ("⌘K", set as y20-shortcuts sets it)
// at the three sizes. `--only 'a6-*'` takes all nine.
/** The chat list (`nav`, the part of the sidebar that scrolls) at its end. */
const chatListToEnd = (page) =>
  page.getByRole("navigation", { name: "Chat history" }).evaluate((el) => {
    el.scrollTop = el.scrollHeight;
  });
const A6_SCREENS = [
  {
    id: "a6-older",
    platform: "Win32",
    run: async (page) => {
      await open(page, "chats=734");
      await page.locator("[data-show-older]").waitFor();
      await chatListToEnd(page);
      await settle(page, 400);
    },
  },
  {
    id: "a6-older-mac",
    platform: "MacIntel",
    run: async (page) => {
      await open(page, "chats=734");
      await page.locator("[data-show-older]").waitFor();
      await chatListToEnd(page);
      await settle(page, 400);
    },
  },
  {
    id: "a6-all",
    platform: "Win32",
    run: async (page) => {
      await open(page, "chats=734");
      // 500 -> 700 -> all 734: the row is still there after the first press, and gone after the second.
      for (const rows of [700, 734]) {
        await chatListToEnd(page);
        await page.locator("[data-show-older]").click();
        await page.waitForFunction(
          (n) => document.querySelectorAll("[data-chat-row]").length === n,
          rows,
        );
      }
      await page.locator("[data-show-older]").waitFor({ state: "detached" });
      // The pointer is still where the row was; take it off so the last chat does not show as hovered.
      await page.mouse.move(1, 1);
      await chatListToEnd(page);
      await settle(page, 400);
    },
  },
];
for (const state of A6_SCREENS) {
  for (const size of TALK_SIZES) {
    SCREENS.push({
      id: `${state.id}-${size.tag}`,
      name: `${state.id}-${size.tag}`,
      viewport: size.viewport,
      platform: state.platform,
      run: state.run,
    });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("a6-")) NOT_STUDIO.add(screen.id);

// [0.5.0 F3.3] Settings -> General -> Model catalog after Refresh catalog finds a release whose
// catalog is made for a newer harnessUI (`?catalog=newer-app`), at the three sizes: the refusal's
// two sentences in the notice under the button, scrolled into view. `--only 'f3-catalog-*'`.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `f3-catalog-newer-app-${size.tag}`,
    name: `f3-catalog-newer-app-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "catalog=newer-app");
      await openAppSettings(page);
      await settle(page, 500);
      const section = page.getByRole("region", { name: "Model catalog" });
      await section.getByRole("button", { name: "Refresh catalog" }).click();
      const notice = section.getByRole("alert");
      await notice.waitFor({ timeout: 5000 });
      await notice.scrollIntoViewIfNeeded();
      await settle(page, 400);
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("f3-")) NOT_STUDIO.add(screen.id);

// [0.5.0 E1.1] The app at 150%, as the zoom keys (Ctrl or Cmd with + - 0) and the text size draw
// it: the page is laid out in a window 1.5 times smaller (the smallest window, 720x480, is 480x320
// for the page) and drawn 1.5 times larger (--zoom at the top). Each state is taken at the three
// sizes of the plan, as `e1-zoom150-<state>-<size>`, as a Windows computer (the keys are Ctrl).
// A run notes what a person needs and cannot reach, and the table fails for it under --strict
// (the picture is still taken): the close button of a dialog (which is then pressed, and the dialog
// opened again for the picture), the chat header's Whole computer, Full access and Cloud mark, the
// message box and its Send, Studio's and Voice's Get models and Create, the Panel's Close (and,
// where it covers the chat, the keyboard on its tab and back on the Panel button after Close), the
// room Studio's pictures and Voice's clips have, a tile's box in Select mode, the room the messages
// keep above the gate's Load and Continue and above the line that says a model's server turned the
// tools down (`toolsrefused`, A7.2: the message box with its hint under it, Send and Try tools
// again are in the window too), and the first run's heading and last button. The states
// `sysprompt`, `undo`, `confirmrun` and `reverse` open the dialogs that are taller than a small
// zoomed window (the System prompt, the question before Undo file changes with a long list, Make
// this video?, and Reverse engineering's download question) and note that their title and both
// buttons are on screen. At the end of every state, each open dialog is wholly inside the window
// and none scrolls with nothing in it to scroll to (`slideover`, Studio's settings panel with
// Advanced open, is where that shows). `--only 'e1-*'`.
const ZOOM_150 = 1.5;

/** Notes, for the table, what is wrong with the screen. */
const note = (page, text) => (page.notes ??= []).push(text);

/** Notes, for the table, that `locator` is not wholly inside the page's own window: what a person
 *  needs, cut off by the edge of a zoomed one. */
async function insideWindow(page, locator, what) {
  const box = await locator.boundingBox();
  if (!box) {
    note(page, `${what} is not on screen`);
    return;
  }
  const { width, height } = page.viewportSize();
  if (box.x < -0.5 || box.y < -0.5 || box.x + box.width > width + 0.5 || box.y + box.height > height + 0.5) {
    note(
      page,
      `${what} is cut off: ${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)} in a window of ${width}x${height}`,
    );
  }
}

/** Notes, for the table, that Studio's pictures have under 160 px of the window's height when
 *  scrolled to: what scrolls them (their own scroller, or in a short window the column with the
 *  composer) is measured, so a layout change cannot shrink it unseen. With the composer held
 *  under them they had 31 px at 150% in the smallest window. */
async function picturesRoom(page) {
  const room = await page.evaluate(() => {
    const column = document.querySelector("[data-results]");
    if (!column) return null;
    const box = getComputedStyle(column).overflowY !== "visible" ? column : column.querySelector("main");
    return box ? box.clientHeight : null;
  });
  if (room === null) note(page, "Studio's results are not on screen");
  else if (room < 160) note(page, `Studio's pictures have ${Math.round(room)} px of the window's height, under 160 px`);
}

/** Each dialog that is open (its own box: not a popover, which is not `fixed`) is wholly inside the
 *  window, whatever it is: a dialog taller than the window was cut off at both edges. And none
 *  scrolls with nothing in it to scroll to: a dialog that is a scroll container, and all of whose
 *  children end inside its box, yet has room to scroll (the `sr-only` labels in a column's body,
 *  placed against the dialog, reached past its bottom and made the Studio settings panel scroll by
 *  178 px, its header sliding away, beside the scrollbar of its body). */
async function dialogsInsideWindow(page) {
  const open = await page.evaluate(() =>
    [...document.querySelectorAll('[role="dialog"], [role="alertdialog"]')]
      .filter((d) => d.getAttribute("data-state") !== "closed" && getComputedStyle(d).position === "fixed")
      .map((d) => {
        const r = d.getBoundingClientRect();
        const label = d.getAttribute("aria-labelledby");
        const name = (label && document.getElementById(label)?.textContent) || d.getAttribute("aria-label") || "a dialog";
        const scrolls = ["auto", "scroll"].includes(getComputedStyle(d).overflowY);
        const lowest = Math.max(0, ...[...d.children].map((k) => k.getBoundingClientRect().bottom));
        const idle = scrolls && d.scrollHeight > d.clientHeight + 1 && lowest <= r.bottom + 1 ? d.scrollHeight - d.clientHeight : 0;
        return { name, x: r.x, y: r.y, width: r.width, height: r.height, idle };
      }),
  );
  const { width, height } = page.viewportSize();
  for (const d of open) {
    if (d.x < -0.5 || d.y < -0.5 || d.x + d.width > width + 0.5 || d.y + d.height > height + 0.5) {
      note(
        page,
        `the dialog "${d.name}" is cut off: ${Math.round(d.x)},${Math.round(d.y)} ${Math.round(d.width)}x${Math.round(d.height)} in a window of ${width}x${height}`,
      );
    }
    if (d.idle) note(page, `the dialog "${d.name}" scrolls ${d.idle} px with nothing in it to scroll to`);
  }
}

/** A dialog's close button (or Cancel) is in the window, and pressing it closes the dialog; the
 *  dialog is then opened again (`reopen`) for the picture. `role` is "alertdialog" for a question. */
async function closesAndReopens(page, { close, dialog, reopen, role = "dialog" }) {
  const button = page.getByRole("button", { name: close, exact: true });
  await insideWindow(page, button, close);
  try {
    await button.click({ timeout: 3000 });
  } catch {
    // A person cannot press a button that is outside the window either (it is noted above): Esc
    // closes the dialog, so the picture of what is left can still be taken.
    note(page, `${close} could not be pressed`);
    await page.keyboard.press("Escape");
  }
  await page.getByRole(role, { name: dialog }).waitFor({ state: "hidden" });
  await reopen();
  await page.getByRole(role, { name: dialog }).waitFor();
  await settle(page, 600);
}

/** A dialog taller than a small zoomed window: its title and the buttons it names are on screen
 *  (they are what a person reads and presses, the words between them may scroll), and its Cancel
 *  (`close`) closes it; it is then opened again for the picture. */
async function keepsItsEnds(page, { role = "dialog", title, buttons, close, reopen }) {
  const dialog = page.getByRole(role, { name: title });
  await dialog.waitFor();
  await settle(page, 500);
  await insideWindow(page, dialog.getByText(title, { exact: true }).first(), `the title "${title}"`);
  for (const name of buttons) {
    await insideWindow(page, dialog.getByRole("button", { name, exact: true }), `"${name}" of "${title}"`);
  }
  await closesAndReopens(page, { close, dialog: title, reopen, role });
}

const ZOOM_STATES = [
  {
    id: "chat",
    run: async (page) => {
      // The widest header there is: Whole computer, Full access and the Cloud mark.
      await open(page, "approval=fullAccess&cloud=1");
      await openChat(page, "Refactor the download queue");
      await settle(page, 800);
      await insideWindow(page, page.getByText("Whole computer", { exact: true }).first(), "Whole computer");
      await insideWindow(page, page.getByText("Full access", { exact: true }).first(), "Full access");
      await insideWindow(page, page.locator("[data-cloud-mark]"), "the Cloud mark");
      await insideWindow(page, page.getByRole("button", { name: "Send", exact: true }), "Send");
    },
  },
  {
    // A chat whose model is not the one loaded: the gate above the message box. In a short window
    // (28rem high or less for the page) Load and Continue are one row, and the messages above keep a
    // line or two of room.
    id: "gate",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Lisbon in March");
      await settle(page, 800);
      await insideWindow(page, page.locator("#composer"), "the message box");
      await insideWindow(page, page.getByRole("button", { name: "Send", exact: true }), "Send");
      await insideWindow(page, page.getByRole("button", { name: /^Load / }), "Load");
      await insideWindow(page, page.getByRole("button", { name: /^Continue with / }), "Continue");
      const room = await page.locator("[data-chat-scroller]").evaluate((el) => el.getBoundingClientRect().height);
      if (room < 32) note(page, `the messages have ${Math.round(room)} px of room above the gate, under a line (32 px)`);
    },
  },
  {
    // [0.5.0 A7.2] A chat on a model whose server turned the tools of connected servers down
    // (`?toolsrefused=1`): the line above the message box stays until Try tools again. In a short
    // window (28rem high or less for the page) the sentence and its button are one row, and the
    // messages above keep a line or two of room, as for the gate.
    id: "toolsrefused",
    run: async (page) => {
      await open(page, "toolsrefused=1");
      await openChat(page, "Refactor the download queue");
      await settle(page, 800);
      await insideWindow(page, page.locator("#composer"), "the message box");
      // The box with what is under it (its hint): the line must not push it past the window.
      await insideWindow(page, page.locator("main [data-composer]"), "the message box with the line under it");
      await insideWindow(page, page.getByRole("button", { name: "Send", exact: true }), "Send");
      await insideWindow(page, page.getByRole("button", { name: "Try tools again", exact: true }), "Try tools again");
      const room = await page.locator("[data-chat-scroller]").evaluate((el) => el.getBoundingClientRect().height);
      if (room < 32) note(page, `the messages have ${Math.round(room)} px of room above the tools line, under a line (32 px)`);
    },
  },
  {
    id: "tools",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Vulkan or ROCm");
      await settle(page, 800);
      await insideWindow(page, page.locator("#composer"), "the message box");
      await insideWindow(page, page.getByRole("button", { name: "Send", exact: true }), "Send");
      await insideWindow(page, page.getByRole("button", { name: /^Load / }), "Load");
      await insideWindow(page, page.getByRole("button", { name: /^Continue with / }), "Continue");
    },
  },
  {
    id: "panel",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.getByRole("button", { name: "Panel", exact: true }).click();
      await settle(page, 900);
      await insideWindow(page, page.getByRole("button", { name: "Close the panel" }), "Close the panel");
      // Where the Panel covers the chat (a page under 680 px wide), the chat under it is off the
      // page for the keys and for a screen reader: Tab and Shift+Tab never land in it. Opening the
      // Panel puts the keyboard on its selected tab, and Close gives it back to the Panel button,
      // never the page, with Reduce motion on as here (the harness's default).
      if (page.viewportSize().width < 680) {
        const tabName = await page.evaluate(() =>
          document.activeElement?.getAttribute("role") === "tab" ? document.activeElement.textContent : null,
        );
        if (!tabName) note(page, "opening the Panel over the chat left the keyboard off its tabs");
        const inert = await page.locator("#composer").evaluate((el) => el.closest("[inert]") !== null);
        if (!inert) note(page, "the chat under the Panel is not inert");
        const inChat = () =>
          page.evaluate(() => {
            const at = document.activeElement;
            return at?.closest("[data-composer], [data-chat-scroller]") ? (at.id || at.getAttribute("aria-label") || at.tagName) : null;
          });
        for (const key of ["Tab", "Shift+Tab"]) {
          for (let i = 0; i < 14; i++) {
            await page.keyboard.press(key);
            const where = await inChat();
            if (where) note(page, `${key} reached "${where}" in the chat under the Panel`);
          }
        }
        await page.getByRole("button", { name: "Close the panel" }).focus();
        await page.keyboard.press("Enter");
        const back = await page.evaluate(() => {
          const at = document.activeElement;
          return at && at !== document.body ? at.getAttribute("aria-label") || at.textContent?.trim() || at.tagName : "the page";
        });
        if (back !== "Panel") note(page, `Close gave the keyboard to ${back}, not the Panel button`);
        // Opened again for the picture.
        await page.getByRole("button", { name: "Panel", exact: true }).click();
        await settle(page, 900);
        await page.evaluate(() => document.activeElement?.blur?.());
      }
    },
  },
  {
    id: "welcome",
    run: async (page) => {
      await open(page, "");
      await settle(page, 600);
      await insideWindow(page, page.getByRole("button", { name: "Send", exact: true }), "Send");
    },
  },
  {
    // The list a person shows with Show chats where the window folded it.
    id: "list",
    run: async (page) => {
      await open(page, "");
      await showList(page);
      await settle(page, 600);
      await insideWindow(page, page.getByRole("button", { name: "Models" }), "Models");
      await insideWindow(page, page.getByRole("button", { name: "Settings", exact: true }).first(), "Settings");
    },
  },
  {
    id: "studio",
    run: async (page) => {
      await open(page);
      await settle(page, 500);
      await insideWindow(page, page.getByRole("button", { name: "Get models" }), "Get models");
      await insideWindow(page, page.getByRole("button", { name: "Create", exact: true }), "Create");
      await picturesRoom(page);
      // The newest card, scrolled to, shows at least 120 px of itself; then back to where it opened.
      const seen = await page.evaluate(() => {
        const cards = document.querySelectorAll("[data-run-card]");
        const card = cards[cards.length - 1];
        if (!card) return null;
        // What scrolls the cards (as picturesRoom), scrolled so the card starts at its top.
        const column = document.querySelector("[data-results]");
        const box = getComputedStyle(column).overflowY !== "visible" ? column : column.querySelector("main");
        const was = box.scrollTop;
        const top = box.getBoundingClientRect().top;
        box.scrollTop += card.getBoundingClientRect().top - top;
        const r = card.getBoundingClientRect();
        const shown = Math.min(r.bottom, window.innerHeight, box.getBoundingClientRect().bottom) - Math.max(r.top, top);
        box.scrollTop = was;
        return shown;
      });
      if (seen !== null && seen < 120) note(page, `the newest card shows ${Math.round(seen)} px of itself when scrolled to, under 120 px`);
    },
  },
  {
    // The grid in Select mode: the pictures have room, and a tile's box can be clicked (the bar of
    // actions held at the top covered the strip of tiles that showed at 150% in the smallest window).
    id: "studiogrid",
    run: async (page) => {
      await open(page);
      await page.getByRole("button", { name: "Grid" }).click();
      await settle(page, 600);
      await picturesRoom(page);
      await page.getByRole("button", { name: "Select", exact: true }).click();
      await settle(page, 400);
      for (const id of ["coast-o2", "coast-o3"]) {
        try {
          await page.locator(`[data-output-tile="${id}"] [role=checkbox]`).click({ timeout: 3000 });
        } catch {
          note(page, `the box of the tile ${id} cannot be clicked in Select mode`);
        }
        await settle(page, 200);
      }
      // In a short window the bar scrolls with the tiles: it is reached by scrolling back to it.
      const bar = page.getByRole("toolbar", { name: "Selection" });
      await bar.scrollIntoViewIfNeeded();
      await settle(page, 300);
      await insideWindow(page, bar, "the Selection bar");
    },
  },
  {
    id: "voice",
    run: async (page) => {
      await open(page, "");
      await page.keyboard.press("ControlOrMeta+j");
      await page.getByRole("heading", { name: "Voice", level: 1 }).waitFor();
      await settle(page, 1000);
      await insideWindow(page, page.getByRole("button", { name: "Get models" }), "Get models");
      await insideWindow(page, page.getByRole("button", { name: "Create", exact: true }), "Create");
      // The clips keep the room they have at 150% in the smallest window, 75 px (a known limit:
      // the composer stays on screen under them, and they scroll in what is left), so a layout
      // change cannot shrink it unseen.
      const room = await page.locator("[data-voice-view] main").evaluate((el) => el.clientHeight);
      if (room < 64) note(page, `Voice's clips have ${Math.round(room)} px of the window's height, under 64 px`);
    },
  },
  {
    id: "models",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      const keys = () => page.keyboard.press("ControlOrMeta+m");
      await keys();
      await page.getByRole("dialog", { name: "Models" }).waitFor();
      await closesAndReopens(page, { close: "Close models", dialog: "Models", reopen: keys });
    },
  },
  {
    id: "settings",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      const keys = () => page.keyboard.press("ControlOrMeta+,");
      await keys();
      await page.getByRole("dialog", { name: "Settings" }).waitFor();
      await closesAndReopens(page, { close: "Close settings", dialog: "Settings", reopen: keys });
    },
  },
  {
    id: "shortcuts",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      const keys = () => page.keyboard.press("ControlOrMeta+/");
      await keys();
      const dialog = page.getByRole("dialog", { name: "Keyboard shortcuts" });
      await dialog.waitFor();
      // The three zoom rows are in the sheet (it scrolls; the picture shows its top).
      for (const row of ["Make text bigger", "Make text smaller", "Normal text size"]) {
        await dialog.getByText(row, { exact: true }).waitFor({ state: "attached" });
      }
      await closesAndReopens(page, { close: "Close", dialog: "Keyboard shortcuts", reopen: keys });
    },
  },
  {
    // The chat's System prompt: a title, a text box and two buttons; the text box gives way.
    id: "sysprompt",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      const reopen = () => page.getByRole("button", { name: "System prompt", exact: true }).click();
      await reopen();
      await keepsItsEnds(page, { title: "System prompt for this chat", buttons: ["Close", "Cancel", "Save"], close: "Cancel", reopen });
    },
  },
  {
    // *Undo file changes* on a reply that changed twelve files (`?changes=12`): the question and its
    // list; the list scrolls, the title and both buttons stay.
    id: "undo",
    run: async (page) => {
      await open(page, "changes=12");
      await openChat(page, "Vulkan or ROCm");
      await settle(page, 800);
      // The chat opens at its bottom, and the reply that changed the files is above the newest one
      // (A3.2's Continue notice takes room under it): the button is scrolled to, as a person does.
      // (It shows on hover: then pressed where it is.)
      const reopen = async () => {
        const undo = page.getByRole("button", { name: /Undo file changes/ });
        await undo.scrollIntoViewIfNeeded();
        await settle(page, 400); // (the chat scrolls smoothly: the press is where the button ends up)
        await undo.click({ force: true });
      };
      await reopen();
      await keepsItsEnds(page, {
        role: "alertdialog",
        title: "Undo this reply's file changes?",
        buttons: ["Keep changes", "Undo changes"],
        close: "Keep changes",
        reopen,
      });
    },
  },
  {
    // Studio's question before a cloud video: about ten lines of words and a tick box.
    id: "confirmrun",
    run: async (page) => {
      await open(page);
      await page.getByRole("tab", { name: /Video/ }).click();
      await settle(page, 500);
      await openSheet(page);
      await sheetRow(page, /Veo 3.1/).click();
      await settle(page, 500);
      await typePrompt(page);
      await settle(page, 400);
      const reopen = () => page.getByRole("button", { name: "Create", exact: true }).click();
      await reopen();
      await keepsItsEnds(page, { role: "alertdialog", title: "Make this video?", buttons: ["Cancel", "Make video"], close: "Cancel", reopen });
    },
  },
  {
    // Studio's settings panel (a SlideOver: a column as tall as the window, its body scrolls), with
    // Advanced opened (its long list of controls, which the `sr-only` descriptions are among): its
    // title and Close are in the window, and it does not scroll as a whole (the check at the end of
    // each state notes a dialog that does).
    id: "slideover",
    run: async (page) => {
      await open(page);
      await settle(page, 500);
      const reopen = async () => {
        await openSettings(page);
        // (Advanced stays open once opened: it is a saved preference, and a second press closes it.)
        const advanced = page.getByRole("button", { name: /^Advanced/ });
        if ((await advanced.getAttribute("aria-expanded")) !== "true") await advanced.click();
        await settle(page, 400);
      };
      await reopen();
      await keepsItsEnds(page, { title: "Settings", buttons: ["Close"], close: "Close", reopen });
    },
  },
  {
    // Settings → Reverse engineering → Download: the longest of the questions (terms and four licence
    // links), over the Settings dialog.
    id: "reverse",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.keyboard.press("ControlOrMeta+,");
      const settings = page.getByRole("dialog", { name: "Settings" });
      await settings.waitFor();
      await settings.getByRole("tab", { name: "Reverse engineering" }).click();
      await settle(page, 700);
      const reopen = () => settings.locator("li").filter({ hasText: "Ghidra" }).first().getByRole("button", { name: /Download/ }).click();
      await reopen();
      await keepsItsEnds(page, {
        role: "alertdialog",
        title: "Download rea and Ghidra?",
        buttons: ["Cancel", "Accept and download"],
        close: "Cancel",
        reopen,
      });
    },
  },
  {
    // First run is a card taller than a zoomed window: it starts at the top and scrolls.
    id: "firstrun",
    run: async (page) => {
      await page.goto(`${BASE}?firstrun=models`, { waitUntil: "networkidle" });
      await page.getByRole("heading", { level: 1 }).waitFor();
      await settle(page, 900);
      await insideWindow(page, page.getByRole("heading", { level: 1 }), "the first run's heading");
      const last = page.getByRole("button", { name: "Use Ollama, LM Studio or another server" });
      await last.scrollIntoViewIfNeeded();
      await insideWindow(page, last, "the first run's last button");
      await page.locator(".app-backdrop").evaluate((el) => {
        el.scrollTop = 0;
      });
      await settle(page, 300);
    },
  },
];
for (const state of ZOOM_STATES) {
  for (const size of TALK_SIZES) {
    SCREENS.push({
      id: `e1-zoom150-${state.id}-${size.tag}`,
      name: `e1-zoom150-${state.id}-${size.tag}`,
      viewport: size.viewport,
      zoom: ZOOM_150,
      platform: "Win32",
      run: async (page) => {
        await state.run(page);
        await dialogsInsideWindow(page);
      },
    });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("e1-")) NOT_STUDIO.add(screen.id);

// [0.5.0 A8.2] Settings -> Voice -> Talk -> *How long a pause ends my turn*, at the three sizes: as
// the page opens (Normal chosen), and after a click on Long (the mock answers voice_set_prefs). The
// page is scrolled so that the Talk section is at the top; a build without it (the "before" run)
// has none, and its Voice engine section, which the Talk section sits above, is at the top instead.
// `--only 'a8-pause-*'` takes all six.
for (const size of TALK_SIZES) {
  const openTalkSettings = async (page) => {
    await open(page, "");
    await openAppSettings(page);
    await settle(page, 500);
    await page.getByRole("tab", { name: "Voice", exact: true }).click();
    await settle(page, 700);
    await page.locator("#voice-talk, #voice-engine").first().evaluate((el) => {
      el.scrollIntoView({ block: "start" });
      // A little of what is above it, so that the heading is not at the very edge, but only where
      // the page can still scroll: at the end of it, the shot shows the end, as the app does.
      let box = el.parentElement;
      while (box && box.scrollHeight <= box.clientHeight) box = box.parentElement;
      if (box && box.scrollTop + box.clientHeight < box.scrollHeight - 2) box.scrollTop -= 16;
    });
    await settle(page, 300);
  };
  SCREENS.push({
    id: `a8-pause-${size.tag}`,
    name: `a8-pause-${size.tag}`,
    viewport: size.viewport,
    run: openTalkSettings,
  });
  SCREENS.push({
    id: `a8-pause-long-${size.tag}`,
    name: `a8-pause-long-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await openTalkSettings(page);
      await page.getByRole("radio", { name: "Long" }).click();
      await settle(page, 400);
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("a8-")) NOT_STUDIO.add(screen.id);

// [0.5.0 E1.3] The dark borders (--border, --border-strong): the chat, Settings and a card list
// (Get models' catalog cards), at the three sizes, in both themes. `--only 'e13-*'`, before and
// after the change, so the lines can be compared. The chat and Settings are not Studio's own.
const E13_SCREENS = [
  {
    id: "e13-chat",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 1000);
    },
  },
  {
    id: "e13-settings",
    run: async (page) => {
      await open(page);
      await openAppSettings(page);
      await settle(page, 700);
    },
  },
  {
    id: "e13-cards",
    run: async (page) => {
      await open(page);
      await openLocalModels(page);
      await mainToTop(page);
      await settle(page, 300);
    },
  },
];
for (const size of TALK_SIZES) {
  for (const screen of E13_SCREENS) {
    SCREENS.push({
      id: `${screen.id}-${size.tag}`,
      name: `${screen.id}-${size.tag}`,
      viewport: size.viewport,
      run: screen.run,
    });
  }
}
for (const screen of SCREENS) if (/^e13-(chat|settings)-/.test(screen.id)) NOT_STUDIO.add(screen.id);

// [0.5.0 B21.2] The Panel's Artifacts tab remembers the open artifact. `?artifacts=1` gives the first
// chat three documents (mock/artifacts.ts). The screen opens the Panel, opens the second artifact,
// goes to the Task tab and back to Artifacts: the second one is still open. Before this change the
// tab came back on the first. At the three sizes; `--only 'b21-*'` takes all three.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `b21-artifacts-${size.tag}`,
    name: `b21-artifacts-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "artifacts=1");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.getByRole("button", { name: "Panel", exact: true }).click();
      const artifacts = page.getByRole("list", { name: "Artifacts of this chat" });
      await artifacts.waitFor();
      await artifacts.getByRole("button", { name: /^Retry rules/ }).click();
      // The artifact's own title (its document may repeat it as a heading of its own, below).
      await page.getByRole("heading", { name: "Retry rules" }).first().waitFor();
      await page.getByRole("tab", { name: "Task" }).click();
      await settle(page, 300);
      await page.getByRole("tab", { name: "Artifacts" }).click();
      await artifacts.waitFor();
      await settle(page, 600);
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("b21-")) NOT_STUDIO.add(screen.id);

// [0.5.0 D5.1] Settings → Local models → Backend downloads: the list with the CUDA and ROCm packs,
// the ROCm line under its row, at the three sizes. The Settings dialog is opened from its sidebar
// and its Local models tab is clicked, as a person would. `--only 'd51-*'`. Settings is not
// Studio's own screen: no body-share rule.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `d51-downloads-${size.tag}`,
    name: `d51-downloads-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page);
      await openAppSettings(page);
      await settle(page, 500);
      await page.getByRole("tab", { name: "Local models", exact: true }).click();
      await settle(page, 700);
      // A build without the list (the "before" run on main) has no such heading: the tab is shot as it is.
      const heading = page.getByRole("heading", { name: "Backend downloads", exact: true });
      if ((await heading.count()) > 0) await heading.evaluate((el) => el.scrollIntoView({ block: "start" }));
      await settle(page, 400);
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("d51-")) NOT_STUDIO.add(screen.id);

// [0.5.0 B3.3] A chat that no longer fits the model's memory: an amber notice under its newest
// reply, with Summarise and continue in a new chat as the one main button, Start a new chat and
// Model settings as links, and Regenerate quiet under it. The chat is "Vulkan or ROCm on a 7600?",
// ended at the reply that no longer fitted (`toolong=1`; its cut-off reply of A3.2 comes after it
// otherwise) and on the model that is loaded (`loaded=long`), so no card asks to load it. With
// --strict the run throws when the screen is not what it says (not a notice, no main Summarise, a
// second main button, the notice cut off at a side): that is a failed screen (r.error), and --strict
// exits 1 for it. Without it the screen is shot as it is, so the same screen can be taken on a build
// from before the change (the "before" run). At the three sizes; `--only 'b3-*'` takes all three.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `b3-toolong-${size.tag}`,
    name: `b3-toolong-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "loaded=long&toolong=1");
      await openChat(page, "Vulkan or ROCm on a 7600?");
      await page.getByText("This chat no longer fits in what the model can remember.").waitFor({ timeout: 4000 });
      // Shot where the chat opens, at its bottom (scrolled up, the app's "Jump to the latest message"
      // floats over the notice). A small window with the chat list shown (before 0.5.0 B1.2 folds it)
      // shows less than the notice and its Regenerate: the notice's first line is under the header.
      await settle(page, 1000);
      if (!STRICT) return;
      const seen = await page.evaluate(() => {
        const notice = document.querySelector("main [role='status'] [data-memory-actions]")?.closest("[role='status']");
        if (!notice) return { notice: false };
        const box = notice.getBoundingClientRect();
        const main = [...document.querySelectorAll("main .btn-primary")].filter(
          (b) => b.getAttribute("aria-label") !== "Send" && !(b.getAttribute("type") === "submit" && b.closest("form")),
        );
        return {
          notice: true,
          inside: box.left >= 0 && box.right <= window.innerWidth,
          main: main.map((b) => b.textContent.trim()),
          links: [...notice.querySelectorAll("[data-memory-actions] button")]
            .filter((b) => getComputedStyle(b).textDecorationLine === "underline")
            .map((b) => b.textContent.trim()),
          alerts: document.querySelectorAll("main [role='alert']").length,
        };
      });
      if (!seen.notice) throw new Error("the too-long reply has no notice with its buttons inside it");
      if (!seen.inside) throw new Error("the notice is cut off at a side of the window");
      if (seen.main.join("|") !== "Summarise and continue in a new chat")
        throw new Error(`the one main button should be Summarise, found: ${seen.main.join(", ") || "none"}`);
      if (seen.links.join("|") !== "Start a new chat|Model settings")
        throw new Error(`the links should be Start a new chat and Model settings, found: ${seen.links.join(", ") || "none"}`);
      if (seen.alerts) throw new Error("a red alert is drawn in the chat");
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("b3-")) NOT_STUDIO.add(screen.id);

// [0.5.0 A7.2] The line above the message box while the server of the chat's model has turned the
// tools of connected servers down: "Refactor the download queue", on a model of an endpoint whose
// server did (`toolsrefused=1`), with Try tools again; and the same chat after Try tools again,
// when the line is gone and the message box has the keyboard. With --strict the run throws when the
// screen is not what it says (no line, no button, the line or its button cut off at a side or
// under the header, text under 14 px, the line below the message box, a line that stays after the
// button, the keyboard not in the message box): that is a failed screen (r.error). Without it the
// screens are shot as they are, so the same ones can be taken on a build from before the change
// (the "before" run: the chat is on the local model there, with no line). At the three sizes;
// `--only 'a7-*'` takes all six. The line at 150% (one row with its button in a short window, and the
// room the messages keep above it) is the `toolsrefused` state of the `e1-zoom150-*` screens above.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `a7-toolsoff-${size.tag}`,
    name: `a7-toolsoff-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "toolsrefused=1");
      await openChat(page, "Refactor the download queue");
      await settle(page, 1000);
      if (!STRICT) return;
      const seen = await page.evaluate(() => {
        const line = document.querySelector("main [data-tools-refused]");
        if (!line) return { line: false };
        const box = line.getBoundingClientRect();
        const composer = document.querySelector("main [data-composer]")?.getBoundingClientRect();
        const buttons = [...line.querySelectorAll("button")].map((b) => {
          const r = b.getBoundingClientRect();
          return {
            text: b.textContent.trim(),
            inside: r.left >= 0 && r.right <= window.innerWidth && r.top >= 0 && r.bottom <= window.innerHeight,
            size: parseFloat(getComputedStyle(b).fontSize),
          };
        });
        return {
          line: true,
          inside: box.left >= 0 && box.right <= window.innerWidth && box.top >= 0 && box.bottom <= window.innerHeight,
          aboveBox: !!composer && box.bottom <= composer.top + 1,
          inHeader: !!line.closest("header"),
          size: parseFloat(getComputedStyle(line).fontSize),
          buttons,
        };
      });
      if (!seen.line) throw new Error("the chat on the refused model has no tools line above its message box");
      if (seen.inHeader) throw new Error("the tools line is in the header");
      if (!seen.inside) throw new Error("the tools line is cut off at a side, or is off the screen");
      if (!seen.aboveBox) throw new Error("the tools line is not above the message box");
      if (seen.size < 14) throw new Error(`the tools line is set at ${seen.size} px, under 14`);
      if (seen.buttons.map((b) => b.text).join("|") !== "Try tools again")
        throw new Error(`the line's one button should be Try tools again, found: ${seen.buttons.map((b) => b.text).join(", ") || "none"}`);
      if (!seen.buttons[0].inside) throw new Error("Try tools again is cut off or off the screen");
      if (seen.buttons[0].size < 14) throw new Error(`Try tools again is set at ${seen.buttons[0].size} px, under 14`);
    },
  });
  SCREENS.push({
    id: `a7-toolsagain-${size.tag}`,
    name: `a7-toolsagain-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "toolsrefused=1");
      await openChat(page, "Refactor the download queue");
      await settle(page, 800);
      const again = page.getByRole("button", { name: "Try tools again", exact: true });
      // A build from before the change has no such button: the screen is shot as it is.
      if ((await again.count()) === 0) {
        if (STRICT) throw new Error("the chat on the refused model has no Try tools again");
        return;
      }
      await again.click();
      await settle(page, 800);
      if (!STRICT) return;
      if ((await page.locator("main [data-tools-refused]").count()) > 0) throw new Error("the tools line stays after Try tools again");
      // The button went away with the line: the message box takes the keyboard's place.
      const focused = await page.evaluate(() => document.activeElement?.id ?? "");
      if (focused !== "composer") throw new Error(`the keyboard should be in the message box, it is in: ${focused || "elsewhere"}`);
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("a7-")) NOT_STUDIO.add(screen.id);

// [0.5.0 E2.1] The delete question for a chat in the list, opened from that chat's Delete button, at
// the three sizes: its words say what the audit log keeps. `--only 'e21-*'`. Not Studio's own
// screen: no body-share rule.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `e21-delete-${size.tag}`,
    name: `e21-delete-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "");
      await settle(page, 400);
      await page.getByRole("button", { name: "Delete Refactor the download queue" }).click();
      await page.getByRole("alertdialog", { name: "Delete this chat?" }).waitFor();
      await settle(page, 500);
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("e21-")) NOT_STUDIO.add(screen.id);

// [0.5.0 B18.1] Models -> Installed (`?cantopen=1`: the first model is a catalog model, the third one
// has a very long file name): each row is titled by its model's name, with only the size and what
// it can do beside it, and the file's own facts under Details. `y18-installed-*`: the first row's
// Details open, beside two shut ones. `y18-installed-long-*`: the third row's Details open, a
// 75-letter file name that must wrap inside the row. At the three sizes: `--only 'y18-*'`. With
// --strict a run throws when the screen is not what it says (no catalog name for the first row,
// a quantization or a file name beside a size, a fold that is not open, text cut off at a side of
// the dialog): that is a failed screen (r.error). Without it the screen is shot as it is, so the
// same screen can be taken on a build from before the change (the "before" run). Not Studio's own
// screens: no body-share rule.
for (const size of TALK_SIZES) {
  for (const which of ["", "long-"]) {
    SCREENS.push({
      id: `y18-installed-${which}${size.tag}`,
      name: `y18-installed-${which}${size.tag}`,
      viewport: size.viewport,
      run: async (page) => {
        await open(page, "cantopen=1");
        await openChat(page, "Refactor the download queue");
        await settle(page, 600);
        await openModelsDialog(page);
        await page.getByRole("button", { name: /^Delete / }).first().waitFor();
        await settle(page, 600);
        // The row whose Details is opened: the first (a catalog model), or the third (a long name).
        // Found by its Delete button, which a build from before the change has as well.
        const rows = page.getByRole("dialog", { name: "Models" }).locator("li:has(button[aria-label^='Delete '])");
        const row = rows.nth(which ? 2 : 0);
        // A build from before the change has no Details: the screen is shot as it is.
        if ((await row.locator("[data-model-details]").count()) > 0) {
          await row.locator("[data-model-details] summary").click();
          await settle(page, 300);
        }
        await row.scrollIntoViewIfNeeded();
        await settle(page, 300);
        if (!STRICT) return;
        const seen = await page.evaluate(() => {
          const dialog = document.querySelector("[role='dialog']");
          const box = dialog.getBoundingClientRect();
          const list = [...dialog.querySelectorAll("li:has([data-model-name])")];
          return {
            titles: list.map((li) => li.querySelector("[data-model-name]").textContent),
            beside: list.map((li) => li.querySelector("[data-model-badges]")?.textContent ?? ""),
            open: list.map((li) => !!li.querySelector("[data-model-details]")?.open),
            facts: list.map((li) => li.querySelector("[data-model-details]")?.textContent ?? ""),
            cut: list.some((li) => {
              const d = li.querySelector("[data-model-details]");
              if (!d) return false;
              const r = d.getBoundingClientRect();
              return r.left < box.left || r.right > box.right;
            }),
          };
        });
        if (seen.titles[0] !== "Qwen3 8B") throw new Error(`the first row should be titled Qwen3 8B, found: ${seen.titles[0]}`);
        if (seen.beside.some((b) => /Q\d|\.gguf|GGUF|\//.test(b))) {
          throw new Error(`a file's facts are beside a size: ${seen.beside.join(" | ")}`);
        }
        const at = which ? 2 : 0;
        if (!seen.open[at]) throw new Error("the row's Details is not open");
        if (seen.open.filter(Boolean).length !== 1) throw new Error("more than one Details is open");
        if (!/tokens, about/.test(seen.facts[at]) || !/\.gguf/.test(seen.facts[at])) {
          throw new Error(`Details is missing the file name or the token count: ${seen.facts[at]}`);
        }
        if (seen.cut) throw new Error("Details is cut off at a side of the dialog");
      },
    });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("y18-")) NOT_STUDIO.add(screen.id);

// [0.5.0 E10.1] A panel's notice with its Details open, and Copy details under the text. The forced
// error (`real=1&crash=detail`) makes a model's page throw while it is drawn; Details is opened as
// a person opens it. At the three sizes, both themes. `--only 'e10-*'`, before and after the change.
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `e10-crash-details-${size.tag}`,
    name: `e10-crash-details-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "view=studio&real=1&crash=detail");
      await openLocalModels(page);
      await search(page, "qwen image uncensored");
      await openResult(page, "ChrisColeTech/qwen-image-edit-uncensored-GGUF");
      await page.getByRole("alert", { name: "This model's page couldn't be shown." }).locator("summary").click();
      await settle(page, 600);
    },
  });
}

// [0.5.0 E8.3] Settings -> Browser, the browser downloaded for the agent, at the three sizes. The mock
// installs an older build than the app comes with (`?browser=old`, the default: 150.0.0.0 against
// 157.0.8103.50), so the page says it is out of date and offers *Download the new version*:
// - e83-browser-old: the line and the button, as the page opens;
// - e83-browser-downloading: after a press, with the download held at 40% (`&browserdownload=hold`):
//   the button reads "Downloading…" and the bar has Stop;
// - e83-browser-done: after a press, once the download has finished: the new version is installed and
//   the page says the new browser is ready;
// - e83-browser-current: the build the app comes with is installed (`?browser=current`): no line.
// The page is scrolled so that the card "A browser for the agent" is at the top. A build without the
// button (the "before" run) shows its own line, or nothing, in it.
// `--only 'e83-*'` takes all twelve. Settings is not Studio's own screen: no body-share rule.
const E83_SCREENS = [
  {
    id: "e83-browser-old",
    query: "",
    run: async () => {},
  },
  {
    id: "e83-browser-downloading",
    query: "browserdownload=hold",
    run: async (page) => {
      await page.getByRole("button", { name: "Download the new version" }).click();
      await page.getByRole("progressbar", { name: "Browser download" }).waitFor({ timeout: 5000 });
      await settle(page, 400);
    },
  },
  {
    id: "e83-browser-done",
    query: "",
    run: async (page) => {
      await page.getByRole("button", { name: "Download the new version" }).click();
      await page.getByText("The new browser is ready.").waitFor({ timeout: 10000 });
      await settle(page, 400);
    },
  },
  {
    id: "e83-browser-current",
    query: "browser=current",
    run: async () => {},
  },
];
for (const size of TALK_SIZES) {
  for (const screen of E83_SCREENS) {
    SCREENS.push({
      id: `${screen.id}-${size.tag}`,
      name: `${screen.id}-${size.tag}`,
      viewport: size.viewport,
      run: async (page) => {
        await open(page, screen.query);
        await openAppSettings(page);
        await settle(page, 500);
        await page.getByRole("tab", { name: "Browser", exact: true }).click();
        await settle(page, 700);
        await screen.run(page);
        await page.locator("section[aria-labelledby='own-browser-title']").evaluate((el) => {
          el.scrollIntoView({ block: "start" });
          // A little of what is above the card, so that its edge is not at the very edge, but only
          // where the page can still scroll.
          let box = el.parentElement;
          while (box && box.scrollHeight <= box.clientHeight) box = box.parentElement;
          if (box && box.scrollTop + box.clientHeight < box.scrollHeight - 2) box.scrollTop -= 16;
        });
        await settle(page, 300);
      },
    });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("e83-")) NOT_STUDIO.add(screen.id);

// [0.5.0 D1.1] Settings for this model with its new row, Faster replies, right under Keep the model in
// memory. It is opened as a person opens it: the chat's "Model for this chat" menu, then the settings
// button of the first model in it (`?modelsettings=1` gives the panel its facts, mock/modelSettings.ts).
// The panel is scrolled so that the row is in view with Keep the model in memory above it (a build
// without the row, the "before" run, is shot at Keep the model in memory alone):
// - d11-settings-<size>: as it opens, the row at Same as default (Off);
// - d11-settings-on-<size>: Faster replies chosen On, which the loaded model has to restart for:
//   Save is on and Apply and restart is offered.
// With --strict the run notes what is wrong (the row missing or not right under Keep the model in
// memory, the panel or its buttons cut off at a side or at the bottom, the panel's own scroll going
// sideways); the picture is still taken and the table fails. `--only 'd11-*'` takes all six. Drawn as
// the owner's Windows computer draws it (the mock's graphics card is an RX 9070 XT). The panel is not
// Studio's own screen: no body-share rule.
async function openModelSettingsPanel(page) {
  await open(page, "modelsettings=1");
  await openChat(page, "Refactor the download queue");
  await page.getByRole("button", { name: "Model for this chat" }).click();
  await settle(page, 300);
  await page.getByRole("menuitem", { name: /^Settings for this model: / }).first().click();
  await page.getByRole("dialog", { name: "Settings for this model" }).waitFor({ timeout: 5000 });
  await page.getByLabel("Keep the model in memory").waitFor({ timeout: 5000 });
  await settle(page, 500);
}

/** The panel's scroll brought to the row, or to Keep the model in memory when this build has no row. */
async function showFasterReplies(page) {
  const row = page.getByLabel("Faster replies");
  const target = (await row.count()) > 0 ? row : page.getByLabel("Keep the model in memory");
  await target.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await settle(page, 300);
}

/** What --strict checks of the open panel (see above). */
async function checkModelSettingsPanel(page, { expect: choice }) {
  const panel = page.getByRole("dialog", { name: "Settings for this model" });
  await insideWindow(page, panel, "Settings for this model");
  for (const name of ["Reset to defaults", "Save"]) await insideWindow(page, page.getByRole("button", { name, exact: true }), name);
  await insideWindow(page, page.getByRole("button", { name: /^(Apply and restart|Load with these settings)$/ }), "its main button");
  const seen = await page.evaluate(() => {
    const selects = [...document.querySelectorAll("[role='dialog'] select")];
    const keep = selects.findIndex((el) => el.id === "model-keep-in-memory");
    const row = selects.findIndex((el) => el.id === "model-faster-replies");
    const field = document.getElementById("model-faster-replies");
    const label = field?.parentElement?.querySelector("label");
    const scroller = field?.closest(".overflow-y-auto");
    const box = field?.getBoundingClientRect();
    const view = scroller?.getBoundingClientRect();
    return {
      row: row >= 0,
      under: row >= 0 && row === keep + 1,
      label: label?.textContent?.trim() ?? null,
      value: field ? field.options[field.selectedIndex].textContent : null,
      inView: !!box && !!view && box.top >= view.top - 0.5 && box.bottom <= view.bottom + 0.5,
      sideways: !!scroller && scroller.scrollWidth > scroller.clientWidth + 1,
    };
  });
  if (!seen.row) return note(page, "Settings for this model has no Faster replies row");
  if (!seen.under) note(page, "the Faster replies row is not right under Keep the model in memory");
  if (seen.label !== "Faster replies") note(page, `the row's label is ${JSON.stringify(seen.label)}`);
  if (seen.value !== choice) note(page, `the row shows ${JSON.stringify(seen.value)}, not ${JSON.stringify(choice)}`);
  if (!seen.inView) note(page, "the Faster replies row is not wholly in view in the panel");
  if (seen.sideways) note(page, "the panel scrolls sideways");
}

for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `d11-settings-${size.tag}`,
    name: `d11-settings-${size.tag}`,
    viewport: size.viewport,
    platform: "Win32",
    run: async (page) => {
      await openModelSettingsPanel(page);
      await showFasterReplies(page);
      if (STRICT) await checkModelSettingsPanel(page, { expect: "Same as default (Off)" });
    },
  });
  SCREENS.push({
    id: `d11-settings-on-${size.tag}`,
    name: `d11-settings-on-${size.tag}`,
    viewport: size.viewport,
    platform: "Win32",
    run: async (page) => {
      await openModelSettingsPanel(page);
      // A build without the row (the "before" run) has nothing to choose: the panel is shot as it is.
      const row = page.getByLabel("Faster replies");
      if ((await row.count()) > 0) {
        await row.selectOption("on");
        // The panel asks for the facts of the unsaved choice a moment later (150 ms).
        await settle(page, 600);
      }
      await showFasterReplies(page);
      if (STRICT) {
        await checkModelSettingsPanel(page, { expect: "On" });
        const apply = page.getByRole("button", { name: "Apply and restart" });
        if (!(await apply.isEnabled())) note(page, "Apply and restart is off after Faster replies was chosen On");
        if (!(await page.getByRole("button", { name: "Save", exact: true }).isEnabled())) note(page, "Save is off after a change");
      }
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("d11-")) NOT_STUDIO.add(screen.id);

// [0.5.0 C2.2] Chat export screens: More -> Export chat…, Export this chat, PDF browser fallback on
// Mac, and Settings -> General -> Your chats and data (idle, running with ?export=slow, done).
for (const size of TALK_SIZES) {
  SCREENS.push({
    id: `c2-header-${size.tag}`,
    name: `c2-header-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 500);
      await page.getByRole("button", { name: "More for this chat" }).click();
      await settle(page, 300);
    },
  });
  SCREENS.push({
    id: `c2-export-${size.tag}`,
    name: `c2-export-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 500);
      await page.getByRole("button", { name: "More for this chat" }).click();
      await settle(page, 250);
      await page.getByRole("menuitem", { name: "Export chat…" }).click();
      await settle(page, 350);
    },
  });
  SCREENS.push({
    id: `c2-export-pdf-${size.tag}`,
    name: `c2-export-pdf-${size.tag}`,
    viewport: size.viewport,
    platform: "MacIntel",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 500);
      await page.getByRole("button", { name: "More for this chat" }).click();
      await settle(page, 250);
      await page.getByRole("menuitem", { name: "Export chat…" }).click();
      await settle(page, 300);
      await page.getByRole("radio", { name: /^PDF/ }).click();
      await page.getByRole("button", { name: "Export…" }).click();
      await settle(page, 400);
    },
  });
  SCREENS.push({
    id: `c2-data-${size.tag}`,
    name: `c2-data-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "");
      await openAppSettings(page);
      await settle(page, 400);
      await page.getByRole("tab", { name: "General" }).click();
      await settle(page, 300);
      await page.locator('section[aria-label="Your chats and data"]').scrollIntoViewIfNeeded();
      await settle(page, 300);
    },
  });
  SCREENS.push({
    id: `c2-data-running-${size.tag}`,
    name: `c2-data-running-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "export=slow");
      await openAppSettings(page);
      await settle(page, 400);
      await page.getByRole("tab", { name: "General" }).click();
      await settle(page, 300);
      await page.getByRole("button", { name: "Export all chats…" }).click();
      await settle(page, 250);
      await page.getByRole("button", { name: "Choose a folder…" }).click();
      await settle(page, 800);
      await page.locator('section[aria-label="Your chats and data"]').scrollIntoViewIfNeeded();
      await settle(page, 250);
    },
  });
  SCREENS.push({
    id: `c2-data-done-${size.tag}`,
    name: `c2-data-done-${size.tag}`,
    viewport: size.viewport,
    run: async (page) => {
      await open(page, "");
      await openAppSettings(page);
      await settle(page, 400);
      await page.getByRole("tab", { name: "General" }).click();
      await settle(page, 300);
      await page.getByRole("button", { name: "Export all chats…" }).click();
      await settle(page, 250);
      await page.getByRole("button", { name: "Choose a folder…" }).click();
      await settle(page, 2400);
      await page.locator('section[aria-label="Your chats and data"]').scrollIntoViewIfNeeded();
      await settle(page, 250);
    },
  });
}
for (const screen of SCREENS) if (screen.id.startsWith("c2-")) NOT_STUDIO.add(screen.id);

// [1.1.0 V5] The chat's model menu, with Unload in the loaded model's row, at the three sizes:
// - v5-picker: as it opens, on the chat whose model (Qwen3 8B) is loaded;
// - v5-long: the loaded model is the one with the long file name (`loaded=long`): a cut name, the
//   gear, and Unload under them;
// - v5-filter: "qwen" typed in the filter, where Enter now picks the first match;
// - v5-keys: the arrow keys on Unload, under its row (a build without it, the "before" run, goes
//   on to the next model);
// - v5-asks: Enter on Unload while a reply is being written (the mock's `model_busy` says one is),
//   so the app asks first;
// - v5-header-asks: the same question from the header's menu (also in a "before" run).
// With --strict the run notes an Unload cut off at the window's edge or missed by the arrow keys,
// and a menu that scrolls sideways. `--only 'v5-*'` takes them all. Not Studio's own screens: no
// body-share rule.
async function openModelMenu(page, query = "", chat = "Refactor the download queue") {
  await open(page, query);
  await openChat(page, chat);
  await settle(page, 600);
  await page.getByRole("button", { name: "Model for this chat" }).click();
  await page.getByRole("menu").waitFor();
  await settle(page, 500);
}
const unloadRow = (page) => page.getByRole("menuitem", { name: /^Unload / });
/** What --strict checks of the open menu. */
async function checkModelMenu(page) {
  if (await unloadRow(page).count()) await insideWindow(page, unloadRow(page), "Unload in the model's row");
  const sideways = await page.getByRole("menu").evaluate((el) => el.scrollWidth > el.clientWidth);
  if (sideways) note(page, "the model menu scrolls sideways");
}
/** Down the menu from its button to the loaded model's Unload, by keyboard: the first model (the
 *  loaded one), its gear, then Unload under them. */
async function arrowToUnload(page) {
  // The menu moves the focus a moment after a key, so each press is given its moment.
  for (let i = 0; i < 3; i++) {
    await page.keyboard.press("ArrowDown");
    await settle(page, 150);
  }
  await settle(page, 400);
}
const V5_SCREENS = [
  { id: "v5-picker", run: (page) => openModelMenu(page) },
  { id: "v5-long", run: (page) => openModelMenu(page, "loaded=long", "Vulkan or ROCm on a 7600?") },
  {
    id: "v5-filter",
    run: async (page) => {
      await openModelMenu(page);
      await page.getByRole("textbox", { name: "Filter models in this list" }).fill("qwen");
      await settle(page, 400);
    },
  },
  {
    id: "v5-keys",
    run: async (page) => {
      await openModelMenu(page);
      await arrowToUnload(page);
      const on = await page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? "");
      if ((await unloadRow(page).count()) && !/^Unload /.test(on)) note(page, `the arrow keys stopped on "${on}", not on Unload`);
    },
  },
  {
    id: "v5-asks",
    run: async (page) => {
      await openModelMenu(page);
      await arrowToUnload(page);
      await page.keyboard.press("Enter");
      await page.getByText("A reply is being written.").waitFor({ timeout: 4000 });
      await settle(page, 500);
    },
  },
  {
    id: "v5-header-asks",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      // A narrow header folds its model line, and the menu, behind its "Model ready" button.
      const menu = page.getByRole("button", { name: "Model menu" }).first();
      if (!(await menu.isVisible())) await page.getByRole("button", { name: "Model ready" }).click();
      await menu.click();
      await page.getByRole("menuitem", { name: /Unload to free memory/ }).click();
      await page.getByText("A reply is being written.").waitFor({ timeout: 4000 });
      await settle(page, 500);
    },
  },
];
for (const state of V5_SCREENS) {
  for (const size of TALK_SIZES) {
    SCREENS.push({
      id: `${state.id}-${size.tag}`,
      name: `${state.id}-${size.tag}`,
      viewport: size.viewport,
      run: async (page) => {
        await state.run(page);
        if (!state.id.endsWith("asks")) await checkModelMenu(page);
      },
    });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("v5-")) NOT_STUDIO.add(screen.id);

// [1.1.0 V2] Archive in the chat list, at the three sizes, in both themes (`--only 'v2-*'`): a row's
// actions with Archive (`v2-row`, and `v2-project-row` with projects, where a row has five), the
// chat's More menu (`v2-more`), the Archived switch once a chat is archived (`v2-switch`), and the
// archived view: the list, a row's Unarchive, a search, none left, and the More menu of an archived
// chat. With --strict a run throws when the screen is not what it says (no switch, a row's actions
// over its title, the search box's hint cut off, the focus on the page after a row went).
const v2Hover = async (page, title) => {
  await showList(page);
  // Over the title: where a row has five buttons, the middle of the row is one of them once they show.
  await page.locator("[data-chat-row]", { hasText: title }).first().hover({ position: { x: 24, y: 14 } });
  await settle(page, 400);
};
const v2Archive = async (page, title) => {
  await v2Hover(page, title);
  await page.getByRole("button", { name: `Archive ${title}` }).first().click();
  await settle(page, 600);
};
const v2Turn = async (page) => {
  await page.getByRole("switch", { name: "Archived" }).click();
  await settle(page, 600);
};
/** A row whose actions are over its title, the box's hint wider than the box, or the switch wider
 *  than the list: each is said. */
const v2Check = async (page) => {
  if (!STRICT) return;
  const wrong = await page.evaluate(() => {
    const out = [];
    const nav = document.querySelector("nav[aria-label='Chat history']");
    const box = document.querySelector("aside[aria-label='Chats'] input");
    const wall = document.querySelector("aside[aria-label='Chats']").getBoundingClientRect();
    const canvas = document.createElement("canvas").getContext("2d");
    const style = getComputedStyle(box);
    canvas.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    const hint = canvas.measureText(box.placeholder).width;
    if (!box.value && hint > box.clientWidth + 1) out.push(`the search box's hint is cut off (${hint} > ${box.clientWidth}): ${box.placeholder}`);
    const sw = document.querySelector("[role='switch']");
    if (sw && sw.getBoundingClientRect().right > wall.right) out.push("the Archived switch is cut off");
    for (const row of nav.querySelectorAll("li.group")) {
      const chat = row.querySelector("[data-chat-row]");
      if (!chat || !chat.matches(":hover")) continue;
      const actions = chat.parentElement.lastElementChild.getBoundingClientRect();
      const title = chat.querySelector("span > span").getBoundingClientRect();
      if (title.right > actions.left + 1) out.push("a row's actions cover its title");
      if (actions.right > wall.right) out.push("a row's actions are cut off");
    }
    return out;
  });
  if (wrong.length) throw new Error(wrong.join("; "));
};
/** After a row goes, the focus is on a control of the list, never on the page. */
const v2Focus = async (page, want) => {
  if (!STRICT) return;
  const on = await page.evaluate((selector) => document.activeElement?.matches(selector) ?? false, want);
  if (!on) throw new Error(`the focus should be on ${want}`);
};
const V2_SCREENS = [
  {
    id: "v2-row",
    run: async (page) => {
      await open(page, "");
      await v2Hover(page, "Vulkan or ROCm on a 7600?");
      await page.getByRole("button", { name: "Archive Vulkan or ROCm on a 7600?" }).waitFor();
      await v2Check(page);
    },
  },
  {
    id: "v2-project-row",
    run: async (page) => {
      await open(page, "projects=1");
      await v2Hover(page, "Autumn trip packing list");
      await page.getByRole("button", { name: "Archive Autumn trip packing list" }).waitFor();
      await v2Check(page);
    },
  },
  {
    id: "v2-more",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await settle(page, 600);
      await page.getByRole("button", { name: "More for this chat" }).click();
      await page.getByRole("menuitem", { name: "Archive" }).waitFor();
      await settle(page, 400);
    },
  },
  {
    id: "v2-switch",
    run: async (page) => {
      await open(page, "");
      await v2Archive(page, "Regex for nginx access logs");
      await v2Focus(page, "[data-chat-row]");
      await page.getByRole("switch", { name: "Archived" }).waitFor();
      await v2Check(page);
    },
  },
  {
    id: "v2-archived",
    run: async (page) => {
      await open(page, "projects=1");
      await v2Archive(page, "Sourdough schedule");
      await v2Archive(page, "Regex for nginx access logs");
      await v2Turn(page);
      await page.getByRole("button", { name: "Unarchive Sourdough schedule" }).waitFor({ state: "attached" });
      if (STRICT && (await page.locator("[data-projects-section]").count())) throw new Error("the archived view shows the projects");
      await v2Check(page);
    },
  },
  {
    id: "v2-archived-row",
    run: async (page) => {
      await open(page, "");
      await v2Archive(page, "Regex for nginx access logs");
      await v2Turn(page);
      await v2Hover(page, "Regex for nginx access logs");
      await page.getByRole("button", { name: "Unarchive Regex for nginx access logs" }).waitFor();
      await v2Check(page);
    },
  },
  {
    id: "v2-archived-search",
    run: async (page) => {
      await open(page, "");
      await v2Archive(page, "Sourdough schedule");
      await v2Archive(page, "Regex for nginx access logs");
      await v2Turn(page);
      await page.getByRole("textbox", { name: "Search archived chats" }).fill("sour");
      await settle(page, 600);
      await v2Check(page);
    },
  },
  {
    id: "v2-archived-empty",
    run: async (page) => {
      await open(page, "");
      await v2Archive(page, "Regex for nginx access logs");
      await v2Turn(page);
      await v2Hover(page, "Regex for nginx access logs");
      await page.getByRole("button", { name: "Unarchive Regex for nginx access logs" }).click();
      await page.getByText("No archived chats.").waitFor();
      await settle(page, 500);
      await v2Focus(page, "[role='switch']");
      await v2Check(page);
    },
  },
  {
    // Every chat archived, one at a time by its row's own button: the list says so (and not that
    // there are none), the switch leads to them and the focus is on New chat.
    id: "v2-all-archived",
    run: async (page) => {
      await open(page, "");
      // (A window under 800 px starts with the list folded.)
      await showList(page);
      const rows = page.locator("[data-chat-row]");
      while (await rows.count()) await v2Archive(page, await rows.first().locator("span > span").first().textContent());
      await page.getByRole("switch", { name: "Archived" }).waitFor();
      if (STRICT) {
        await page.getByText("All chats are archived.").waitFor({ timeout: 3000 });
        const newChat = page.getByRole("button", { name: "New chat", exact: true });
        if (!(await newChat.evaluate((el) => el === document.activeElement))) throw new Error("the focus should be on New chat");
      }
      await v2Check(page);
    },
  },
  {
    id: "v2-archived-more",
    run: async (page) => {
      await open(page, "");
      await openChat(page, "Refactor the download queue");
      await v2Archive(page, "Refactor the download queue");
      await v2Turn(page);
      await page.getByRole("button", { name: "More for this chat" }).click();
      await page.getByRole("menuitem", { name: "Unarchive" }).waitFor();
      await settle(page, 400);
    },
  },
];
for (const state of V2_SCREENS) {
  for (const size of TALK_SIZES) {
    SCREENS.push({ id: `${state.id}-${size.tag}`, name: `${state.id}-${size.tag}`, viewport: size.viewport, run: state.run });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("v2-")) NOT_STUDIO.add(screen.id);

// [1.1.0 V3] Settings, Diagnostics: Usage and speed, at the three sizes, in both themes (`--only
// 'v3-*'`): the last 30 days as it opens (`v3-usage`) and all time (`v3-all`), more models than the
// table's box holds (`v3-many`), nothing recorded (`v3-none`), the first count under way (`v3-slow`)
// and one that failed (`v3-fail`). With --strict a run throws when the table does not scroll inside
// its card, or the card is wider than the page.
async function v3Usage(page, query = "") {
  await open(page, query);
  await openAppSettings(page);
  await settle(page, 400);
  // (A narrow window lists the sections in a menu, not in tabs.)
  const tab = page.getByRole("tab", { name: "Diagnostics" });
  if (await tab.count()) await tab.click();
  else {
    await page.getByRole("combobox", { name: "Settings section" }).click();
    await page.getByRole("option", { name: "Diagnostics" }).click();
  }
  const card = page.getByRole("region", { name: "Usage and speed" });
  await card.waitFor();
  await settle(page, 600);
  await card.evaluate((el) => el.scrollIntoView({ block: "start" }));
  await settle(page, 300);
  return card;
}
/** The table's box is inside the card and whole on the page, and with `higher` its rows scroll in it. */
async function v3Check(card, higher = false) {
  if (!STRICT) return;
  const wrong = await card.evaluate((el, more) => {
    const out = [];
    let page = el.parentElement;
    while (page && getComputedStyle(page).overflowY !== "auto") page = page.parentElement;
    if (page.scrollWidth > page.clientWidth) out.push("the page scrolls sideways");
    const box = el.querySelector("table").parentElement;
    if (box.getBoundingClientRect().right > el.getBoundingClientRect().right + 1) out.push("the table is wider than its card");
    if (box.clientHeight > page.clientHeight) out.push("the table's box is higher than the page");
    if (more && box.scrollHeight <= box.clientHeight) out.push("the table does not scroll in its box");
    return out;
  }, higher);
  if (wrong.length) throw new Error(wrong.join("; "));
}
const V3_SCREENS = [
  { id: "v3-usage", run: async (page) => v3Check(await v3Usage(page)) },
  {
    id: "v3-all",
    run: async (page) => {
      const card = await v3Usage(page);
      await card.getByRole("button", { name: "All time" }).click();
      await settle(page, 400);
      await v3Check(card);
    },
  },
  {
    id: "v3-many",
    run: async (page) => {
      const card = await v3Usage(page, "usage=many");
      await card.locator("table").evaluate((el) => el.parentElement.scrollBy(0, 60));
      await settle(page, 300);
      await v3Check(card, true);
    },
  },
  { id: "v3-none", run: (page) => v3Usage(page, "usage=none") },
  { id: "v3-slow", run: (page) => v3Usage(page, "usage=slow") },
  { id: "v3-fail", run: (page) => v3Usage(page, "usage=fail") },
];
for (const state of V3_SCREENS) {
  for (const size of TALK_SIZES) {
    SCREENS.push({ id: `${state.id}-${size.tag}`, name: `${state.id}-${size.tag}`, viewport: size.viewport, run: state.run });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("v3-")) NOT_STUDIO.add(screen.id);

// [1.1.0 V4] The command palette, at the three sizes, in both themes (`--only 'v4-*'`): as it opens,
// the open chat's actions, the chats a search finds with the words around it, the same search while
// it is still looked for (`?chatsearch=slow`) and once it failed (`=fail`), the personas, and the
// dialogs it opens (Export, a persona's blanks), which keep the keyboard. With --strict a run throws
// when what is selected, or what has the focus, is not what it should be.
async function v4Palette(page, query, words) {
  await open(page, query);
  await openChat(page, "Refactor the download queue");
  await settle(page, 600);
  await page.keyboard.press("ControlOrMeta+p");
  await page.locator("[data-command-palette]").waitFor();
  await page.keyboard.type(words);
  await settle(page, 700);
}
const v4Selected = async (page, want) => {
  const row = await page.locator("[data-palette-item][aria-selected='true']").getAttribute("data-palette-item");
  if (STRICT && row !== want) throw new Error(`${want} should be selected, not ${row}`);
};
/** Enter opened a dialog named `title`, and the keyboard is in it. */
const v4Opened = async (page, title) => {
  const dialog = page.getByRole("dialog", { name: title });
  await dialog.waitFor();
  await settle(page, 400);
  if (STRICT && !(await dialog.evaluate((el) => el.contains(document.activeElement)))) throw new Error(`the focus should be in "${title}"`);
};
const V4_SCREENS = [
  { id: "v4-open", run: (page) => v4Palette(page, "personas=1", "") },
  { id: "v4-chat", run: (page) => v4Palette(page, "", "this chat") },
  {
    // Only a message has the word, no title.
    id: "v4-found",
    run: async (page) => {
      await v4Palette(page, "", "fado");
      await v4Selected(page, "chat:6");
    },
  },
  {
    id: "v4-found-many",
    run: async (page) => {
      await v4Palette(page, "", "the queue");
      await v4Selected(page, "chat:7");
    },
  },
  {
    id: "v4-searching",
    run: async (page) => {
      await v4Palette(page, "chatsearch=slow", "fado");
      await page.getByText("Searching your chats…").waitFor();
    },
  },
  {
    id: "v4-failed",
    run: async (page) => {
      await v4Palette(page, "chatsearch=fail", "sourdough");
      await page.getByText("Your chats could not be searched.").waitFor();
      await v4Selected(page, "chat:2");
    },
  },
  {
    id: "v4-personas",
    run: async (page) => {
      await v4Palette(page, "personas=1", "persona");
      await v4Selected(page, "prompt:sp_reviewer");
    },
  },
  {
    id: "v4-blanks",
    run: async (page) => {
      await v4Palette(page, "personas=1", "letter writer");
      await page.keyboard.press("Enter");
      await v4Opened(page, "Letter writer");
    },
  },
  {
    // Enter is held down here: the presses it goes on to make do not close the dialog.
    id: "v4-export",
    run: async (page) => {
      await v4Palette(page, "", "export chat");
      for (let press = 0; press < 5; press++) await page.keyboard.down("Enter");
      await v4Opened(page, "Export this chat");
      await page.keyboard.up("Enter");
    },
  },
];
for (const state of V4_SCREENS) {
  for (const size of TALK_SIZES) {
    SCREENS.push({ id: `${state.id}-${size.tag}`, name: `${state.id}-${size.tag}`, viewport: size.viewport, run: state.run });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("v4-")) NOT_STUDIO.add(screen.id);

// [1.1.0 V6] Saved prompts and personas (`?personas=1`): the list and the question before a
// prompt is deleted (also for a name as long as one can be, with no space to break at: a run notes
// a question that runs out sideways), the "+" menu's personas, a persona's blanks from it, and
// starting one whose model is not loaded (the question, since a reply is being written) or is
// gone. At the three sizes, both themes; `--only 'v6-*'` takes all of them, before and after the
// change (before it, "+" lists no persona, so those screens show the menu as it was, and the
// blanks come from "/").
/** 60 characters, the longest name a saved prompt can have. */
const V6_LONG_NAME = "Translate_into_French_and_keep_every_technical_term_as_it_is";
async function v6Chat(page, query = "personas=1") {
  await open(page, query);
  await openChat(page, "Refactor the download queue");
  await settle(page, 600);
}
async function v6Plus(page) {
  await page.getByRole("button", { name: "Add to this message" }).click();
  await settle(page, 300);
  const personas = page.getByRole("menuitem", { name: "Start a persona" });
  if (await personas.count()) {
    await personas.press("ArrowRight");
    await settle(page, 400);
  }
}
/** The "/" list's row for `words`, chosen with Enter. */
async function v6Slash(page, words) {
  const box = page.getByRole("combobox", { name: "Message" });
  await box.click();
  await box.pressSequentially(`/${words}`);
  await settle(page, 500);
  await box.press("Enter");
  await settle(page, 900);
}
async function v6Prompts(page) {
  await open(page, "personas=1");
  await openAppSettings(page);
  await settle(page, 400);
  // (A narrow window lists the sections in a menu, not in tabs.)
  const tab = page.getByRole("tab", { name: "Saved prompts" });
  if (await tab.count()) await tab.click();
  else {
    await page.getByRole("combobox", { name: "Settings section" }).click();
    await page.getByRole("option", { name: "Saved prompts" }).click();
  }
  await settle(page, 600);
}
const V6_SCREENS = [
  { id: "v6-list", run: v6Prompts },
  {
    id: "v6-delete",
    run: async (page) => {
      await v6Prompts(page);
      await page.getByRole("button", { name: "Delete Translate" }).click();
      await settle(page, 500);
    },
  },
  {
    id: "v6-delete-long",
    run: async (page) => {
      await v6Prompts(page);
      await page.getByRole("button", { name: "Edit Translate" }).click();
      await page.locator("#saved-prompt-name").fill(V6_LONG_NAME);
      await page.getByRole("button", { name: "Save" }).click();
      await settle(page, 600);
      await page.getByRole("button", { name: `Delete ${V6_LONG_NAME}` }).click();
      await settle(page, 500);
      const out = await page.getByRole("alertdialog").evaluate((el) => el.scrollWidth - el.clientWidth);
      if (out > 0) note(page, `the question runs ${out}px out sideways`);
    },
  },
  {
    id: "v6-plus",
    run: async (page) => {
      await v6Chat(page);
      await v6Plus(page);
    },
  },
  {
    id: "v6-plus-none",
    run: async (page) => {
      await v6Chat(page, "");
      await v6Plus(page);
    },
  },
  {
    id: "v6-blanks",
    run: async (page) => {
      await v6Chat(page);
      await v6Plus(page);
      const letter = page.getByRole("menuitem", { name: /Letter writer/ });
      if (await letter.count()) {
        await letter.click();
      } else {
        await page.keyboard.press("Escape");
        await v6Slash(page, "Letter");
      }
      await settle(page, 600);
    },
  },
  {
    id: "v6-model",
    run: async (page) => {
      await v6Chat(page);
      await v6Slash(page, "reviewer");
    },
  },
  {
    id: "v6-gone",
    run: async (page) => {
      await v6Chat(page);
      await v6Slash(page, "translator");
    },
  },
];
for (const size of TALK_SIZES) {
  for (const screen of V6_SCREENS) {
    SCREENS.push({ id: `${screen.id}-${size.tag}`, name: `${screen.id}-${size.tag}`, viewport: size.viewport, run: screen.run });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("v6-")) NOT_STUDIO.add(screen.id);

// [1.1.0 V7] Compare answers, opened on the chat's message as a person opens it (its Compare
// button), with `?compare=reasoning` (mock/compare.ts): the first answer has its reasoning and its
// words, the second has only its reasoning so far, and its column must not look empty or stuck.
// `v7-compare-open` also opens the first column's reasoning. At the three sizes. At 720 x 480 the
// second column is below the fold: the sheet scrolls to it (where both columns show, nothing moves).
async function v7Compare(page) {
  await open(page, "compare=reasoning");
  await openChat(page, "Refactor the download queue");
  await settle(page, 600);
  await page.getByRole("button", { name: "Compare", exact: true }).last().click();
  await settle(page, 500);
  await page.getByRole("button", { name: "Compare answers", exact: true }).click();
  await settle(page, 2500);
  await page.getByRole("dialog", { name: "Compare answers" }).locator("section[aria-label]").nth(1).scrollIntoViewIfNeeded();
  await settle(page, 300);
}
const V7_SCREENS = [
  { id: "v7-compare", run: v7Compare },
  {
    id: "v7-compare-open",
    run: async (page) => {
      await v7Compare(page);
      // Looked for in the dialog: the chat behind it may have a stored reply's thinking too.
      const fold = page.getByRole("dialog", { name: "Compare answers" }).getByText("Thinking", { exact: true });
      if (await fold.count()) await fold.first().click();
      await settle(page, 400);
    },
  },
];
for (const size of TALK_SIZES) {
  for (const screen of V7_SCREENS) {
    SCREENS.push({ id: `${screen.id}-${size.tag}`, name: `${screen.id}-${size.tag}`, viewport: size.viewport, run: screen.run });
  }
}
for (const screen of SCREENS) if (screen.id.startsWith("v7-")) NOT_STUDIO.add(screen.id);

// [1.1.0 V8] Studio Remix (the ingredients bin, the visual bible) and the Studio engine's line
// while the Windows pack downloads (`?engine=`), at the three sizes. `v8-base-*` also run on a build
// from before the change; `v8-new-*` are the states the change adds. `--only 'v8-*'`.
async function openRemix(page) {
  await open(page);
  await page.getByRole("tab", { name: "Remix" }).click();
  await page.locator("[data-remix-ingredient]").first().waitFor();
  await settle(page, 1200);
}
const v8Card = (page, name) => page.locator("[data-remix-ingredient]", { hasText: `@${name}` });
const v8Bible = (page) => page.getByRole("button", { name: "Visual bible", exact: true });
async function v8EngineInModels(page, query) {
  await open(page, `view=studio&${query}`);
  await openLocalModels(page);
  await mainToTop(page);
  await settle(page, 300);
}
async function v8EngineInSettings(page, query) {
  await open(page, `view=studio&${query}`);
  await openAppSettings(page);
  await settle(page, 400);
  // A narrow Settings has its pages in a menu, not in tabs.
  if (await page.getByRole("tab", { name: "Studio" }).count()) await page.getByRole("tab", { name: "Studio" }).click();
  else {
    await page.getByRole("dialog").getByRole("combobox").click();
    await page.getByRole("option", { name: "Studio" }).click();
  }
  await settle(page, 500);
  await page.getByRole("dialog").getByText(/^Studio engine:/).first().scrollIntoViewIfNeeded();
  await settle(page, 300);
}
const V8_SCREENS = [
  { id: "v8-base-remix", run: openRemix },
  {
    id: "v8-base-active",
    run: async (page) => {
      await openRemix(page);
      await v8Card(page, "Maya").locator("button[aria-pressed]").click();
      await v8Card(page, "RainyAlley").locator("button[aria-pressed]").click();
      await page.mouse.move(1, 1);
      await settle(page, 400);
    },
  },
  {
    id: "v8-base-bible",
    run: async (page) => {
      await openRemix(page);
      await v8Bible(page).click();
      await settle(page, 500);
    },
  },
  { id: "v8-base-engine-models", run: (page) => v8EngineInModels(page, "engine=downloading") },
  { id: "v8-base-engine-partial", run: (page) => v8EngineInModels(page, "engine=partial") },
  { id: "v8-base-engine-settings", settings: true, run: (page) => v8EngineInSettings(page, "engine=downloading") },
  { id: "v8-new-engine-unpacking", run: (page) => v8EngineInModels(page, "engine=unpacking") },
  {
    id: "v8-new-long-name",
    // The bar stays where it is while the name box is open, however long the name (noted).
    run: async (page) => {
      await openRemix(page);
      const at = async () => {
        const box = await page.locator("[data-remix-view]").getByText("New project").boundingBox();
        return `${Math.round(box.x)},${Math.round(box.y)}`;
      };
      await page.getByRole("button", { name: "Rename project" }).click();
      await page.getByRole("textbox", { name: "Project name" }).fill("A very long project name that goes on and on past the picker");
      await page.keyboard.press("Enter");
      await settle(page, 400);
      const closed = await at();
      await page.getByRole("button", { name: "Rename project" }).click();
      await settle(page, 200);
      const open = await at();
      if (open !== closed) note(page, `the bar moved as the name box opened: New project at ${closed}, then ${open}`);
      await page.keyboard.press("Escape");
      await page.mouse.move(1, 1);
      await settle(page, 400);
    },
  },
  {
    id: "v8-new-delete-unsaved",
    run: async (page) => {
      await openRemix(page);
      // The delete button shows with two projects or more.
      await page.locator("[data-remix-view]").getByText("New project").click();
      await page.getByRole("textbox", { name: "New project" }).fill("Desert Bloom");
      await page.keyboard.press("Enter");
      await settle(page, 400);
      await v8Bible(page).click();
      await settle(page, 400);
      await page.getByRole("textbox", { name: "Visual bible" }).fill("Hand-held 16mm, pale morning fog, soft greens");
      await page.getByRole("button", { name: "Delete project" }).click();
      await page.getByRole("alertdialog", { name: 'Delete project "Desert Bloom"?' }).waitFor();
      await settle(page, 400);
    },
  },
  {
    id: "v8-new-cancelled",
    run: async (page) => {
      await v8EngineInModels(page, "engine=downloading");
      await page.getByRole("button", { name: "Cancel downloading the Studio engine" }).click();
      await settle(page, 500);
    },
  },
  {
    id: "v8-new-rename",
    run: async (page) => {
      await openRemix(page);
      await v8Card(page, "Maya").hover();
      await page.getByRole("button", { name: "Rename Maya" }).click();
      await settle(page, 300);
    },
  },
  {
    id: "v8-new-role",
    run: async (page) => {
      await openRemix(page);
      await page.getByRole("button", { name: "Role of Maya: Character" }).click();
      await settle(page, 400);
    },
  },
  {
    id: "v8-new-project",
    run: async (page) => {
      await openRemix(page);
      await page.getByRole("button", { name: "Rename project" }).click();
      await settle(page, 300);
    },
  },
  {
    id: "v8-new-mention",
    run: async (page) => {
      await openRemix(page);
      await page.getByRole("textbox", { name: "Shot prompt" }).fill("@Maya walks through the neon rain");
      await v8Card(page, "Maya").hover();
      await page.getByRole("button", { name: "Rename Maya" }).click();
      await page.getByRole("textbox", { name: "New name for Maya" }).fill("Mia");
      await page.keyboard.press("Enter");
      await settle(page, 600);
    },
  },
  {
    id: "v8-new-bible-question",
    run: async (page) => {
      await openRemix(page);
      await v8Bible(page).click();
      await settle(page, 400);
      await page.getByRole("textbox", { name: "Visual bible" }).fill("Hand-held 16mm, pale morning fog, soft greens");
      await v8Bible(page).click();
      await page.getByRole("alertdialog", { name: "Save the changes to the visual bible?" }).waitFor();
      await settle(page, 400);
    },
  },
];
for (const state of V8_SCREENS) {
  for (const size of TALK_SIZES) {
    SCREENS.push({ id: `${state.id}-${size.tag}`, name: `${state.id}-${size.tag}`, viewport: size.viewport, run: state.run });
    // Settings is not Studio's own screen: no body-share rule.
    if (state.settings) NOT_STUDIO.add(`${state.id}-${size.tag}`);
  }
}

/** Sideways scroll and body share, read in the page. */
const measure = (page) =>
  page.evaluate(() => {
    const sideways = document.scrollingElement.scrollWidth > window.innerWidth;
    let total = 0;
    let body = 0;
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const text = node.textContent.replace(/\s+/g, " ").trim();
      const el = node.parentElement;
      if (!text || !el || ["SCRIPT", "STYLE"].includes(el.tagName)) continue;
      const box = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      if (box.width === 0 || box.height === 0 || style.visibility === "hidden" || style.display === "none") continue;
      if (box.bottom < 0 || box.right < 0 || box.top > window.innerHeight || box.left > window.innerWidth) continue;
      total += text.length;
      if (parseFloat(style.fontSize) >= 14) body += text.length;
    }
    return { sideways, share: total ? body / total : 1, chars: total };
  });

(async () => {
  const browser = await playwright.chromium.launch();
  const written = [];
  const problems = [];
  const rows = [];
  for (const theme of THEMES) {
    for (const screen of SCREENS) {
      // An id ending in "*" takes every screen whose id starts with what comes before it.
      if (ONLY && !ONLY.some((o) => (o.endsWith("*") ? screen.id.startsWith(o.slice(0, -1)) : o === screen.id))) continue;
      // [0.5.0 E1.1] A page zoomed to `zoom` in a window of `size`: laid out in a window `zoom`
      // times smaller, drawn `zoom` times larger (see --zoom at the top).
      const zoom = screen.zoom ?? ZOOM;
      const size = screen.viewport ?? { width: 1280, height: 800 };
      const context = await browser.newContext({
        viewport: { width: Math.round(size.width / zoom), height: Math.round(size.height / zoom) },
        deviceScaleFactor: SCALE * zoom,
        colorScheme: theme,
        reducedMotion: screen.motion ? "no-preference" : "reduce",
      });
      // [0.5.0 A8.3, B4.2] Suppress first-use tips on unrelated preview screens unless a screen sets `freshTips: true`.
      if (!screen.freshTips) {
        await context.addInitScript(() => {
          window.localStorage.setItem("harnessui.composerTipSeen", "1");
          window.localStorage.setItem("harnessui.talkTipSeen", "1");
        });
      }
      // A screen drawn as another computer would draw it (see y20-shortcuts above).
      if (screen.platform) {
        await context.addInitScript((value) => {
          Object.defineProperty(Navigator.prototype, "platform", { get: () => value, configurable: true });
        }, screen.platform);
      }
      const page = await context.newPage();
      page.on("pageerror", (e) => problems.push(`${screen.name} (${theme}): ${e.message}`));
      const row = { id: screen.id, theme, unhandled: [], sideways: false, share: NaN, error: null };
      try {
        await screen.run(page);
        const zoomed = screen.zoom === undefined && ZOOM !== 1 ? `-zoom${Math.round(ZOOM * 100)}` : "";
        const file = path.join(OUT, `${screen.name}${zoomed}-${theme}.png`);
        if (screen.element) await page.locator(screen.element).screenshot({ path: file });
        else await page.screenshot({ path: file });
        written.push(file);
        row.unhandled = await page.evaluate(() => [...window.__preview.unhandled]);
        const m = await measure(page);
        row.sideways = m.sideways;
        row.share = m.share;
        if (row.unhandled.length) problems.push(`${screen.name} (${theme}): unhandled ${row.unhandled.join(", ")}`);
        // [0.5.0 E1.1] What the run found wrong (note): the picture is taken, the table fails.
        if (page.notes?.length) {
          row.error = page.notes.join("; ");
          problems.push(`${screen.name} (${theme}): ${row.error}`);
        }
      } catch (e) {
        row.error = e.message.split("\n")[0];
        problems.push(`${screen.name} (${theme}): ${row.error}`);
      }
      rows.push(row);
      await context.close();
    }
  }
  await browser.close();
  for (const f of written) console.log(f);

  console.log("\nscreen  theme  unanswered commands  sideways scroll  body share");
  for (const r of rows) {
    const share = Number.isNaN(r.share) ? "n/a" : `${Math.round(r.share * 100)}%`;
    console.log(
      `${r.id.padEnd(7)} ${r.theme.padEnd(6)} ${(r.unhandled.join(", ") || "none").padEnd(20)} ${(r.sideways ? "YES" : "no").padEnd(16)} ${r.error ? `ERROR ${r.error}` : share}`,
    );
  }
  if (problems.length) console.log(`\n${problems.join("\n")}`);

  if (STRICT) {
    const failed = rows.filter(
      (r) => r.error || r.unhandled.length || r.sideways || (!NOT_STUDIO.has(r.id) && !(r.share >= 0.5)),
    );
    if (failed.length || problems.length) {
      console.log(`\n--strict: ${failed.length} screen(s) failed`);
      process.exit(1);
    }
  }
})();
