// Takes the Studio screenshots with Playwright's Chromium, in the light and dark themes, and
// measures each screen.
//
//   node e2e/preview/shoot.mjs [--out DIR] [--base URL] [--only a,b2,t-*,...] [--themes light,dark]
//                              [--scale 2] [--strict]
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
const PROMPT = "A paper boat on a rain puddle, macro photo, shallow depth of field";
/** Screens that are not Studio's own (Settings, the chat screen): no body-share rule. */
const NOT_STUDIO = new Set(["i", "i2", "x1", "x2", "x3"]);

fs.mkdirSync(OUT, { recursive: true });

const settle = (page, ms = 700) => page.waitForTimeout(ms);

async function open(page, query = "view=studio") {
  await page.goto(`${BASE}?${query}`, { waitUntil: "networkidle" });
  await page.waitForSelector("[data-studio-view], nav[aria-label='Chat history']");
  // Tiles read their pictures once near the screen; the pictures are drawn on a canvas.
  await settle(page, 1200);
}

/** Opens a chat from the chat list. A chat's row is its own button; its Rename and Delete
 *  buttons are named after the chat too, so the row is found by its `data-chat-row`. */
async function openChat(page, title) {
  await page.locator("[data-chat-row]", { hasText: title }).click();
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
const openAppSettings = (page) => page.getByRole("button", { name: "Settings", exact: true }).first().click();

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
      await page.getByRole("button", { name: "Models" }).click();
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
      await page.getByRole("button", { name: "Models" }).click();
      await settle(page, 900);
      const box = await page.getByRole("button", { name: "Close models" }).boundingBox();
      if (!box) throw new Error("Close models is not visible");
      if (box.y < 0 || box.y + box.height > size.viewport.height) {
        throw new Error(`Close models is off-screen: top ${Math.round(box.y)}, bottom ${Math.round(box.y + box.height)}, window ${size.viewport.height} px high`);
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

// [0.5.0 B20.3] The shortcut sheet, opened with Ctrl+/ as a person does, as a Windows computer and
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
        await page.keyboard.press("Control+/");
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
// `--only 'a7-*'` takes all six.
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
      const context = await browser.newContext({
        viewport: screen.viewport ?? { width: 1280, height: 800 },
        deviceScaleFactor: SCALE,
        colorScheme: theme,
        reducedMotion: screen.motion ? "no-preference" : "reduce",
      });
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
        const file = path.join(OUT, `${screen.name}-${theme}.png`);
        if (screen.element) await page.locator(screen.element).screenshot({ path: file });
        else await page.screenshot({ path: file });
        written.push(file);
        row.unhandled = await page.evaluate(() => [...window.__preview.unhandled]);
        const m = await measure(page);
        row.sideways = m.sideways;
        row.share = m.share;
        if (row.unhandled.length) problems.push(`${screen.name} (${theme}): unhandled ${row.unhandled.join(", ")}`);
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
