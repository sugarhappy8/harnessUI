# Added to 0.5.0: Studio grows up

Picture editing and LTX video in the recommended list, painting a mask, bigger pictures and
watching them form, and MP4 video.

- Task: PLAN-studio | T3 | designer | opus | mode: DESIGN ONLY
- Written: 2026-12-10, on `claude/0.5.0-plan` at `18d896e` (the same commit as `claude/0.5.0`).
  Every "today" line cites that commit. Lines about the Studio engine cite the pinned
  `stable-diffusion.cpp` source at commit `532d2c1` (the one `sd.lock.json` pins), as unpacked in
  `.cache/sd/stable-diffusion.cpp-532d2c15c430/` on this Mac; its arm64 `sd-cli` is already built
  there (`build-app-arm64/bin/sd-cli`).
- Items: C7 with F3's Studio half, C8 (C8.1-C8.4), C9 (C9.0-C9.6), C13 (C13.1-C13.5). The owner
  wants the whole kit in one release, so everything here is part of 0.5.0. The kit had C7, C8 and
  C9 in a later Studio release and C13 in the one after it; this plan replaces those entries in
  [design.md, Not in 0.5.0](../design.md#not-in-050) ("F3's Studio entries").
- Tasks: `.cache/added/studio.json` (27 entries, orders 1000-1350).
- Fix round (2026-12-10): the review's points are folded in; the main changes are the
  upscaler install from search (C9.4 split into C9.4, C9.4i, C9.4s and C9.7), whole-file
  previews, the Make bigger size check, the two Top picks on the Pictures tab, the MP4 export
  of several videos, an `ipc.test.ts` case for every new command, and section 9 (fold notes).
- Kit text: `build-kit/sections/C2-more-features.md` (C7, C8, C9, C13),
  `build-kit/sections/F-owner.md` (F3, OD-18, OD-19, OD-20, OD-21, OD-38).

## 1. Summary and shared rules

### 1.1 What is planned

| Item | Tasks | Longest chain inside the item | Item time (chain x 1.2) | Gate | Built now |
|---|---|---|---|---|---|
| C7 + F3's Studio half | 6 | C7.3 4 h, C7.2 1.5 h, C7.4 1 h, F3.8 1 h = 7.5 h | 9 h | safe default (OD-19, OD-20, OD-21); C7.4 and F3.8 wait on the owner's PC runs | 4 of 6 |
| C8 (mask painter, Extend the picture) | 4 | C8.1 2.5 h, C8.2 2.5 h, C8.4 2.5 h = 7.5 h | 9 h | none | 4 of 4 |
| C9 (watch it form, Make bigger) | 11 | C9.4 5 h, C9.4i 3 h, C9.4s 3 h, C9.2 2.5 h, C9.5 2.5 h = 16 h | 19.2 h | safe default (OD-18, OD-21) | 11 of 11 |
| C13 (MP4) | 6 | C13.2 5 h, C13.3 2.5 h, C13.4 7 h = 14.5 h | 17.4 h | safe default (OD-38); C13.5 needs the owner's yes | 5 of 6 |

No item is over 24 hours, so nothing is skipped for time. C13.5 (MP4 as the default for new
videos) is planned in full and waits for OD-38 = "default". C7.4 and F3.8 wait for numbers and
results that only the owner's Windows PC can give.

### 1.2 Rules for every task here

- One branch per lane, cut from `claude/0.5.0`; the main session folds it in. Commits start with
  the task id ("C8.1: ..."). Nothing here touches `.github/workflows/`, the website or signing.
- Tests first: write the named tests, run them, see them fail for the expected reason, then the
  code.
- Words go in `src/lib/words.ts`, in a block whose comment names 0.5.0 and the item, for example
  `// 0.5.0 (C8): painting a mask in Studio.` Never a literal "Ctrl+": keys go through
  `shortcut()` from `src/lib/shortcut.ts` (B20.3, already on the release branch). Rust error words
  stay in `src-tauri/src/studio/errors.rs`.
- A new Studio command goes in: the handler in `src-tauri/src/studio/commands.rs` (or the file
  named) with `crate::commands::only_main_window(window.label())?` first;
  `src-tauri/commands.list`; `src-tauri/capabilities/main.json` (`allow-<name-with-dashes>`);
  `generate_handler!` in `src-tauri/src/lib.rs`; the wrapper in `src/components/studio/api.ts`
  and its types in `src/components/studio/types.ts` (Studio's own api and types files, the
  project rule's "studio api.ts"); a `case` in `e2e/preview/mock/ipc.ts`; and a case in
  `src/lib/ipc.test.ts`. That file holds no Studio case today, so the first task to land opens
  a `describe("Studio commands of 0.5.0")` block that imports the wrappers from
  `../components/studio/api` (the file's `vi.mock("@tauri-apps/api/core")` at its top covers
  them), and each later task adds its case there; each case checks the command name and the
  arguments sent to `invoke`. Studio has no `contract.json`. The test
  `commands::tests::commands_list_matches_capabilities` fails if a place is missed.
- Where a command's Rust half and its TypeScript half are in different tasks (C9.1 and C9.2,
  C9.4b and C9.5), the Rust task registers the command (handler, `commands.list`,
  capabilities, `generate_handler!`) and the TypeScript task adds the wrapper, the types, the
  `ipc.test.ts` case and the mock case. This keeps `api.ts` and `types.ts` in one chain of
  tasks (below) without making the Rust tasks wait.
- Schema steps go at the end of `MIGRATIONS` (`crates/store/src/schema.rs:656-662`, V1-V5 today)
  with the next free number at build time; never a fixed number here. Tests use
  `MIGRATIONS.len()`. A1.1 (the copy before an upgrade) is merged first. Every schema step is T4.
- Model files for the check runs (C7.3, C9.0, C13.1) go in `.cache/models/studio/` of the lane,
  never in `~/harnessUI` (the owner's models) and never in the installed app's data folder. The
  helper deletes them when its task and the tasks that reuse them are done (each task says which).
  Check free disk first: C7.3 needs about 50 GB free plus 30 GB of margin, C9.0 and C13.1 about
  10 GB each. The planning disk log shows the free space falling about 1 GB a minute while the
  lanes build, so check just before downloading, and stop if the margin is not there.
- Engine check runs (C7.3, C9.0, C13.1) use the pinned `sd-cli` directly from
  `.cache/sd/stable-diffusion.cpp-532d2c15c430/build-app-arm64/bin/sd-cli`. They never start the
  app. A run with a large model (C7.3) needs the machine to itself: the main session starts it
  when no other lane is compiling, because 16 GB of shared memory cannot hold a 20B picture model
  beside a Rust build.
- Screenshots for every visible change: before (a worktree of the release branch before the task)
  and after, at 1200x800, 1024x768 and 720x480, light and dark, `node e2e/preview/shoot.mjs
  --strict`; look at every one; never committed.
- Files several of these tasks edit and that are not on the shared-list rule are chained by
  `depends_on`: `e2e/preview/README.md` (C8.2, C9.2, C9.5, C13.3), `SECURITY.md` (C9.1, C9.4b,
  C13.4), `src/components/studio/Viewer.tsx` and `Grid.tsx` (C9.5, C13.3, C13.4),
  `src-tauri/src/studio/commands.rs` and `errors.rs` (C9.1, C9.4b, C13.3),
  `src/components/studio/api.ts` and `types.ts` (C7.1, C9.4, C9.4i, C9.4s, C9.2, C9.5, C13.3),
  `src-tauri/src/dto.rs` (C7.1, C9.1), `src-tauri/src/studio/local_cmd.rs` (C7.1, C9.4, C7.2),
  `src-tauri/src/downloads.rs` (C9.4, C9.4s), `src-tauri/src/studio/import.rs` (C9.4, C9.4i),
  `ModelDetail.tsx`, `ModelCard.tsx` and `GetModels.tsx` (C7.1, C9.4, C9.7),
  `GetModels.test.tsx` (C7.1, C9.7, C7.2), `src/lib/words.test.ts` (C8.3, C9.6),
  `catalog/models.json` and the generated `src/components/studio/fixtures/models.ts`
  (C7.2, C7.4, F3.8; C7.1 and C9.1 must leave the fixture unchanged, which their
  `skip_serializing_if` fields ensure). New mock data for C8, C9 and C13 goes in `e2e/preview/mock/ipc.ts`
  (a shared-list file), not in `mock/data.ts`, which only C7.1 and C7.2 edit. Files other areas
  edit too are in section 9.

### 1.3 How the app rules hold

- Works offline: nothing here adds a network call. Painting, previews, Make bigger and MP4 all
  run on this computer. Model downloads go through the existing pinned, checksummed download path
  of the signed catalog (C7), or, for an upscaler found in Hugging Face search, the same pinned,
  checked file download LoRAs use (C9.4s); both already exist and are already listed in
  ARCHITECTURE.md 13.6. Nothing is fetched until the person presses Download.
- No account and no telemetry: nothing new is sent anywhere.
- Data stays on the computer: masks, previews, bigger pictures and MP4 files are written only to
  the gallery folder, the refs folder, the run's `.partial` folder or a path the person chose in
  a save dialog. Previews are kept in memory and in the run's own `.partial` folder only.
- Secrets in the keychain: no secret is involved.
- Recordings: no recording is involved.
- No codec ships with the app (C13): H.264 and AAC come from the operating system (Media
  Foundation on Windows, AVFoundation on the Mac) through C11.3's `crates/osmedia`.

## 2. C7 with F3's Studio half: a picture-editing model and LTX video in the recommended list

### 2.1 What the person gets

*Studio → Get models* gains an editing Top pick. Get models has a Pictures tab and a Video tab,
and an editing model makes pictures, so its pick sits on the **Pictures** tab, second, after the
picture pick, with its own pill, "Top pick for changing pictures" (Qwen Image Edit 2511, under
OD-19's safe default). The **Video** tab keeps its one Top pick and gains LTX-2.3 distilled,
which makes short clips with sound. One *Download* fetches
the model and every part, each checked against its pinned size and SHA-256. Each card shows the
plain fit note and the licence line the existing rule picks.

### 2.2 Today

- Studio already runs editing models and LTX found through its Hugging Face search: the name rules
  map Qwen Image Edit 2511 (`crates/models/src/sd/matching.rs:182-193`) and LTX-2.3 distilled
  (`matching.rs:321-336`) to their recipes, which exist in `catalog/sd-recipes.json`.
- The hand-picked list has three entries (`catalog/models.json:698-926`) and two tier lists,
  `image` and `video` (`catalog/models.json:927-942`).
- The code knows six families (`GenFamily`, `crates/models/src/gen_catalog.rs:45-64`; `ALL` at
  :68-75). An entry of another family is hidden (test at :1538).
- `GenTiers` has `image` and `video` only (`gen_catalog.rs:653-657`), read by `read_tiers`
  (:1028-1073). `recommended_for` gives one Top pick per list (`src-tauri/src/studio/local_cmd.rs:265-281`).
- An editing entry is shown as a picture model: `media_kind(GenKind::ImageEdit)` is
  `MediaKind::Image` (`src-tauri/src/studio/local.rs:2078-2083`), `LocalEntry` carries only that
  `MediaKind` (`src/components/studio/types.ts:750-768`), and `catalogShown`
  (`src/components/studio/GetModels.tsx:87-89`) lists the tab's picks first, in the order they
  come (the catalog's id order). So one tab shows at most two pills: the kit's "three Top
  picks" are two on Pictures and one on Video.
- The catalog's companion table already pins most parts the two new entries need
  (`catalog/models.json`, `companions.files`): Qwen2.5-VL 7B Q8 and its projector, the Qwen Image
  VAE, Gemma 3 12B (Q8 and Q4_K_M), the LTX-2.3 embeddings connectors and video VAE. It has **no
  LTX-2.3 audio VAE**: `byVersion.ltxav` lists `llm`, `embeddings_connectors` and `vae` only. The
  recipe's `audio_vae` slot is optional ("Audio VAE is optional for silent video",
  `catalog/sd-recipes.json`, `ltx23-distilled`), so clips have sound only if the entry pins that
  file.
- Generator entries carry `tested` as a date string, not F3's object
  (`gen_catalog.rs:586-587`, "The date it last passed the catalog test").
- The release workflow signs the catalog with the repository's key; the owner never signs by hand,
  and "re-signing" means a release that carries a higher `sequence` (F-owner.md, F3 "Today"). F3.4
  (in `tasks-all.json`) raises it to 6 for 0.5.0.

### 2.3 How it works

**Code (C7.1).**
- `GenTiers` gains `#[serde(default)] pub edit: BTreeMap<u64, Vec<String>>`. `read_tiers` reads
  `"edit"` and keeps only entries whose `kind == GenKind::ImageEdit`; any other entry listed there
  is dropped and listed in `hidden` as `tier:edit:<id>` with a new reason constant written like
  its neighbours (`gen_catalog.rs:706-707` are short lowercase phrases, not sentences):
  `NOT_AN_EDIT_MODEL = "a model that doesn't change pictures listed among the editing models"`.
  An editing entry listed under `image` stays (it can make pictures too, which is today's rule).
- `recommended_for` loops over `[&tiers.image, &tiers.video, &tiers.edit]`. The `GenTiers { .. }`
  literal in its tests (`local_cmd.rs:1495`) gains `edit: BTreeMap::new()`.
- Two families: `QwenImageEdit2511` (serde `"qwen-image-edit-2511"`, recipe
  `"qwen-image-edit-2511"`, version `SdVersion::QwenImage`) and `Ltx23Distilled` (serde
  `"ltx-2.3-distilled"`, recipe `"ltx23-distilled"`, version `SdVersion::Ltxav`). `ALL` becomes 8
  long.
- An older app (0.4.x) reading the 0.5.0 catalog ignores `edit` (it reads only two keys) and hides
  the two entries because their family is unknown to it. Nothing breaks. No new test: the
  existing `an_unknown_family_role_or_quirk_hides_only_that_entry` (`gen_catalog.rs:1538`)
  covers it.
- `LocalEntryDto` (`src-tauri/src/dto.rs:1394`) gains `edits: bool`, true for an `ImageEdit`
  entry, sent only when true (`skip_serializing_if = "std::ops::Not::not"`), so the generated
  webview fixture does not change in C7.1 (today's catalog has no editing entry). TypeScript:
  `edits?: boolean` on `LocalEntry`.
- `catalogShown` orders the tab's picks with a pick that does not edit before one that does;
  `ModelCard.tsx` (:427) and `ModelDetail.tsx` (:675) show "Top pick for changing pictures" for
  an editing pick and "Top pick" otherwise.
- `e2e/preview/mock/data.ts` gains one made-up editing entry (recommended) and one made-up LTX
  entry, so both tabs can be shot before the real entries exist; C7.2 removes them when the
  regenerated fixture carries the real ones.

**Measurements (C7.3, this Mac).** With the pinned `sd-cli` and the candidate files, the helper:
1. checks each original repository is not gated (Hugging Face API `gated` field; OD-21) and
   reads the GGUF repository's own licence file at the pinned revision;
2. downloads the new files (the two diffusion GGUFs and the LTX-2.3 audio VAE) plus the companion
   parts the catalog already pins (reused, not re-chosen);
3. makes one 1024x1024 edit and one 49-frame LTX clip at the recipe's default size, and records
   peak memory (the "maximum resident set size" and "peak memory footprint" lines of
   `/usr/bin/time -l`; a helper cannot read Activity Monitor), load time, seconds per step, decode
   time, and whether the result looks right (the helper looks at the PNG and at the WebM's first
   frame);
4. picks the quantisation: the largest one of each model that runs on this 16 GB Mac; if none
   runs, writes that down (the entry then gets `runsOnApple: false` and only the owner's PC
   numbers);
5. writes `docs/dev/0.5.0/c7-measurements.md` (new): the numbers, the chosen files with repo,
   revision, size and SHA-256 computed from the downloaded bytes, and a run sheet for the owner's
   PC half (the same two runs, with Task Manager's Dedicated GPU memory, and where to write the
   numbers), in the style of F3.2's run sheet.

**Entries (C7.2).** One commit that holds only this task, so the owner can drop it before
tagging (OD-19). It is built late, after C9.7 (which edits `local_cmd.rs` and
`GetModels.test.tsx` too), so few commits sit on top of it. One `generators` entry and one
`generatorFamilies` record each, written like `flux2-klein-4b-q4`:
- Qwen Image Edit 2511: `kind: "image-edit"`, `inputs: ["reference"]`; parts `diffusion` (the
  chosen GGUF), `llm` and `llm-vision` (the companion pins), `vae` (the Qwen Image VAE pin);
  licence `apache-2.0` with the bundled text's SHA-256 (the same as the other Apache entries).
- LTX-2.3 distilled: `kind: "video"`, `inputs: ["startFrame", "endFrame"]`; parts `diffusion`,
  `llm` (Gemma 3 12B, the Q4_K_M pin unless C7.3 shows Q8 fits), `embeddings-connectors`, `vae`
  and `audio-vae` (new pin, from the same `unsloth/LTX-2.3-GGUF` revision the companions use);
  licences `ltx-2-community` and `gemma-terms-of-use` (both already in the catalog).
- Defaults (steps, cfg, sampler, frame rule, size multiple) from `catalog/sd-recipes.json`, never
  guessed; `minBuild: 1106`.
- `memory[]` and `speed[]` hold the Mac points from C7.3 (device class `metal-16`); the tier key
  under `edit` and `video` is the usable GB measured, not an estimate. `tested` stays `null` until
  F3.8.
- Ids start with `ltx-` and `qwen-`, so they sort after `flux2-klein-4b-q4` and
  `LOCAL.recommended[0]` in the fixture stays klein (`EmptyStates.test.tsx:18-19` relies on it).
- `sequence` and anything signature-related are never touched (OD-19, OD-20; F3.4 raises the
  sequence once for the whole release).
- The tests that read the real catalog are brought to the new truth, never loosened: the
  fixture `src/components/studio/fixtures/models.ts` is regenerated
  (`STUDIO_WRITE_FIXTURE=1`, the test `the_webview_fixture_is_current`,
  `src-tauri/src/studio/commands.rs:1929-2141`); the exact list of the Pictures tab in
  `GetModels.test.tsx:357-362` and the kind filters in `EmptyStates.test.tsx` name the entries
  that are there now; `the_bundled_starters_are_recommended_one_per_kind`
  (`local_cmd.rs:1758-1785`) keeps exactly one picture pick and one video pick, and gains: the
  editing pick is there exactly when `generatorTiers.edit` has a key at or below 8 GB whose entry
  fits (picks counted by each entry's `GenKind`, looked up by id).

**PC numbers (C7.4, waits).** When the owner hands over the PC sheet, add the RX 9070 XT points
(device class `vulkan-16`) and correct the tier keys if the PC needs more memory than the Mac
showed.

**F3's Studio half (F3.7, F3.8).** F3.1's `scripts/catalog_apply_tested.py` writes `tested`
objects into chat entries only. F3.7 adds a `--generators` mode: it reads a small results file
(one line per entry and computer: id, computer, passed yes/no, date), and for each generator entry
that passed on every computer it was tried on, replaces its `"tested": null` with the later date
as a string, changing no other byte. F3.8 runs it on the owner's results after C7.4 and F3.4.

### 2.4 Words

One new word, in `src/lib/words.ts`, block `// 0.5.0 (C7): the editing Top pick.`:
```ts
export const GET_MODELS_EDIT = { topPickEdit: "Top pick for changing pictures" };
```
The Top pick pill (`GET_MODELS.topPick`, `src/lib/words.ts:2979`), the fit words and the licence
lines exist. Catalog text (shown on the cards):
- `summary` of the edit model: "Changes a picture you add, as you describe it."
- `summary` of LTX: "Short videos with sound, from words or a first picture."

### 2.5 Screens

- `c3` (`c3-get-models-pictures-two-picks`): the Pictures tab with the picture pick first and the
  editing pick second, each with its pill.
- `c3b` (`c3b-get-models-video-ltx`): the Video tab with its pick and the LTX card.
- Both at 1200x800, 1024x768 and 720x480, light and dark; shot by C7.1 with the made-up mock
  entries and again by C7.2 with the real ones. At 720x480 the cards are one column; the longer
  pill must not push the Download button off the card (check the narrow shot).

### 2.6 Decisions

- OD-19 (which edit and LTX model): safe default built, as F-owner.md words it: the entries are
  written on the branch, and nobody asks to sign them until they are chosen. They name Qwen Image
  Edit 2511 and LTX-2.3 distilled, in the one C7.2 commit; nobody touches the sequence or the
  signature. The release job signs `catalog/models.json` as committed (README.md:222,
  ARCHITECTURE.md:1073) and the app compiles it in, so tagging the release ships the entries
  signed. The release PR therefore lists them as "waiting on OD-19": before tagging, the owner
  answers OD-19 or drops the C7.2 commit. If he picks other models, C7.2 is redone with the
  same pattern (new family variants named for the picks).
- OD-20 (sequence rule): yes, by one per release; F3.4 does it once for 0.5.0. C7 adds no bump.
- OD-21 (third-party re-uploads of gated models): original publisher only. C7.3 checks that the
  two original repositories are not gated; the GGUF re-uploads come from the publishers the
  shipped catalog already pins (`unsloth/LTX-2.3-GGUF` for LTX). If an original turns out gated,
  C7.3 stops and the main session asks the owner.

### 2.7 Tests

- `gen_catalog::tests::an_edit_list_keeps_only_edit_entries` (C7.1).
- `gen_catalog::tests::a_catalog_without_an_edit_list_reads_as_before` (C7.1): it parses the real
  catalog, removes the `generatorTiers.edit` key if present, and reads it, so it stays true after
  C7.2 adds an edit list.
- `gen_catalog::tests::each_01x_family_names_its_recipe_and_version` extended with the two
  families (C7.1). It also asserts `match_recipe(version, default facts, [], recipe_id)` returns
  the recipe; for `ltx23-distilled` the name rules (`matching.rs:325-334`) must not first match the
  LTX-2 refusal; the builder confirms this and says so in the PR.
- `local_cmd::tests::the_edit_list_gives_its_own_top_pick` and
  `local_cmd::tests::an_edit_pick_is_marked_as_editing` (C7.1).
- `src/components/studio/GetModels.test.tsx`: `it("the Pictures tab shows the picture pick first and
  the editing pick second, each with its own pill")` (C7.1).
- `gen_catalog::tests::the_catalog_lists_an_edit_top_pick_and_an_ltx_entry` (C7.2): the real
  catalog has an `ImageEdit` entry in `tiers.edit` and an entry of recipe `ltx23-distilled` whose
  parts include `AudioVae`, and both are usable (not in `hidden`) with engine build 1106.
- Python: `scripts/catalog_apply_tested_test.py` gains
  `test_generators_mode_marks_only_passing_entries`, `test_generators_mode_needs_every_computer`
  and `test_generators_mode_changes_no_other_byte` (F3.7).
- C7.2 updates `GetModels.test.tsx`, `EmptyStates.test.tsx` and
  `the_bundled_starters_are_recommended_one_per_kind` to the regenerated fixture (2.3, Entries).
- Preview: screens `c3` and `c3b`.

### 2.8 What this Mac cannot check, and the owner's steps

- The RX 9070 XT numbers (C7.4) and the PC by-hand check: *Get models*, Pictures tab, shows the
  picture pick and the editing pick, and the Video tab lists LTX; download the edit model; add a photo; "make the sky orange"; Create; the sky changes. Download
  LTX; make a clip; it plays with sound.
- The `tested` marks (F3.8) need the owner's runs on both computers.
- Before tagging: the owner answers OD-19 or drops the C7.2 commit.
- If LTX-2.3 or Qwen Image Edit does not run in 16 GB on this Mac, the Mac numbers are "does not
  fit", and the PC alone decides the tier.

### 2.9 Tasks and time

| Id | Tier | What | Depends on | Hours |
|---|---|---|---|---|
| C7.1 | T2 | Edit list, two families, the editing pick and its pill, mock entries, screens `c3`, `c3b` | - | 2.5 |
| C7.3 | T2 | Mac runs, file pins, measurements and the owner's PC sheet | - | 4 (downloads and runs included) |
| C7.2 | T2 | The two catalog entries, the regenerated fixture and the tests that read it, shots again | C7.1, C7.3, C9.7 | 1.5 |
| C7.4 | T1 | The PC numbers (waits on the owner) | C7.2 | 1 |
| F3.7 | T1 | `--generators` mode of the marks script | F3.1 | 1 |
| F3.8 | T1 | Apply the Studio `tested` marks (waits on the owner) | F3.7, C7.4, F3.4 | 1 |

C7.2 is T1 in the kit; it is T2 here because it now also regenerates the fixture, brings three
test files to the new truth and takes screenshots. C9.7 is outside the item (it only orders the
commits). Chain: C7.3 4 h, C7.2 1.5 h, C7.4 1 h, F3.8 1 h = 7.5 h; x 1.2 = 9 h. Not skipped.

## 3. C8: paint a mask on the picture, and Extend the picture

### 3.1 What the person gets

For a model that changes part of a picture (inpainting), the Mask zone gets **Paint the mask**.
It opens a painter over the picture to change: Brush, Eraser, Size (5 to 200 px), Soft edge (0 to
50 px), Invert, Clear, Undo (at least 30 steps), Done, Cancel. Painted parts show as a see-through
accent tint; the saved mask is black and white, white meaning "change this". Done puts a PNG of
the picture's size into the Mask zone; Cancel keeps the old mask. Opening the painter again on a
painted mask continues from the strokes. Keys: B brush, E eraser, [ and ] size, Undo with ⌘Z on a
Mac and Ctrl+Z elsewhere (written by `shortcut("Mod+Z")`), Esc cancels, Enter is Done. Mouse, pen
and touch all paint (pointer events); a two-finger trackpad scroll does not paint (it sends wheel
events, not pointer-down).

**Extend the picture** (C8.4, the kit's later part, built now): on the same models, the zone of
the picture to change gets a second button. Choose how many pixels to add on each side (in steps
of the model's size multiple); the app pads the picture with its edge colours, makes that the new
picture to change, and paints the new border white in the mask, so the model fills it in. No
engine change: the padded picture and its mask go through the same `-i` and `--mask`.

### 3.2 Today

- The Mask zone is a drop zone only: `ZONE_ROLES` includes `"mask"`
  (`src/components/studio/InputZones.tsx:20`), `InputZone` starts at :44 and adds a chosen file
  with `add(fromFiles(files.slice(0, 1)), role, true)` (:56), which ends in `api.studioAddRef`
  (`src/components/studio/api.ts:96`; `useAdding`, `src/components/studio/RefTray.tsx:103-114`).
- The mask reaches the engine as `--mask` (`crates/runtime/src/sd/args.rs:745`), and a mask
  without a picture to change is refused (`args.rs:661-663`; `src-tauri/src/studio/local.rs:1015-1017`).
- The engine resizes the mask and rounds it to black and white (`GenInput::Mask`,
  `crates/models/src/gen_catalog.rs:212-214`), so any size works; the painter still saves at the
  picture's size.
- Tests run in jsdom, which has no canvas: Studio's tests spy on `getContext`
  (`src/components/studio/Viewer.test.tsx:921-924`; `vite.config.ts:39-44`).
- The draft per tab is `Draft` in `src/store/studio.ts:120-136`.

### 3.3 How it works

**The mask math, `src/components/studio/mask.ts` (new file), no React and no canvas** (C8.1).
The kit drew the saved mask on a canvas with `ctx.filter = "blur()"`. That cannot be tested in
jsdom, and `ctx.filter` is missing from older WebKit (the app supports macOS 13.3). So the saved
mask is computed in plain TypeScript:
- `type Stroke = { tool: "brush" | "eraser"; size: number; soft: number; points: { x: number; y: number }[] }`,
  points in picture pixels.
- `screenToPicture(point, rect, width, height)`: a pointer position over the shown picture to
  picture pixels (clamped to the picture).
- `rasterize(strokes, inverted, width, height, scale = 1): Uint8Array`: one byte per pixel, 0 to
  255. Each stroke stamps discs along its points (spacing a quarter of the size); full inside
  `size/2 - soft`, falling linearly to 0 at `size/2`. A brush takes the larger value, an eraser
  lowers to `255 - a`, in stroke order; `inverted` flips every byte last. `scale` draws a smaller
  copy for the on-screen tint.
- `maskPng(strokes, inverted, width, height): Promise<Blob>`: an 8-bit greyscale PNG (signature,
  IHDR, one IDAT compressed with `CompressionStream("deflate")`, IEND; CRC-32 in the file). The
  white parts are 255.
- `undo`, `clear` and the 30-plus step history are plain array operations on `Stroke[]` (keep at
  most 200 strokes; the oldest is folded into a base layer when that is exceeded, so Undo still
  goes back 30 steps).
- Extend (C8.4): `padPlan(width, height, sides, multiple, maxSide)` gives the new size and offsets,
  each side a multiple of `multiple`, refusing a result past `maxSide`; `borderStrokes(plan)` gives
  the mask of the new border (as a `rasterize` input or a direct byte fill).

**The painter, `src/components/studio/MaskPainter.tsx` (new file)** (C8.2), a modal dialog:
```
┌ Paint the part to change ──────────────────────────────── [×] ┐
│ [Brush] [Eraser]  Size ──●──── 40   Soft edge ─●──── 8         │
│ [Invert] [Clear] [Undo]                                        │
│ ┌──────────────────────────────────────────────────────────┐   │
│ │   the picture, with painted parts tinted (accent, 50%)    │   │
│ └──────────────────────────────────────────────────────────┘   │
│ White parts are changed, the rest is kept.  [Cancel] [Done]   │
└────────────────────────────────────────────────────────────────┘
```
- The picture comes from `api.studioRefBytes(sha256)` (`api.ts:68`). Over it, one canvas shows the
  tint: while a stroke is drawn it is drawn live with `arc()` (purely visual); on pointer-up the
  tint is redrawn from `rasterize(..., scale)` so what you see is what is saved.
- Pointer events with `setPointerCapture`; one stroke per pointer-down to pointer-up.
- Done: `maskPng(...)`, wrapped as `new File([blob], "mask.png", { type: "image/png" })` and added
  the way `InputZone` adds a file: `add(fromFiles([file]), "mask", true)`.
- The draft keeps `maskStrokes: { sourceSha256: string; strokes: Stroke[]; inverted: boolean } | null`
  per tab in `src/store/studio.ts`, cleared when the picture to change is replaced or removed, or
  the mask is removed. Opening the painter again continues from them.
- `InputZone` renders **Paint the mask** under the zone when `role === "mask"`, disabled while no
  `source` ref is in the draft, with the hint "Add the picture to change first." Models without a
  mask field have no Mask zone, so no button.
- At 720x480 the dialog takes the whole window; the tool row wraps to two lines; the picture
  scales down to fit between the tool rows and the footer, which stays visible.

**Extend the picture** (C8.4). A button **Extend the picture** in the `source` zone, shown when the
model has a mask field and a picture to change is set. A small dialog: four number fields (Left,
Right, Top, Bottom, each in steps of the model's size multiple, 0 to 512 px) and a preview of the
new frame. Done pads the picture on a canvas (the edge rows and columns stretched outwards with
`drawImage`, no pixel reads), saves it as the new picture to change through `add(..., "source",
true)`, and saves the border mask through `add(..., "mask", true)`; `maskStrokes` is set to the
border so the painter can refine it. A result past the model's largest side is refused with
"The picture would be too big for this model."

### 3.4 Words (block `// 0.5.0 (C8): painting a mask in Studio.`)

```ts
export const MASK_PAINTER = {
  open: "Paint the mask",
  openHint: "Paint over the part of the picture you want changed.",
  needsSource: "Add the picture to change first.",
  title: "Paint the part to change",
  brush: "Brush",
  eraser: "Eraser",
  size: "Size",
  soft: "Soft edge",
  invert: "Invert",
  clear: "Clear",
  undo: "Undo",
  cancel: "Cancel",
  done: "Done",
  foot: "White parts are changed, the rest is kept.",
  keys: (mac: boolean) => `B brush · E eraser · [ ] size · ${shortcut("Mod+Z", mac)} undo`,
  // C8.4
  extend: "Extend the picture",
  extendTitle: "Extend the picture",
  extendHint: "Add space around the picture. The model fills it in.",
  left: "Left",
  right: "Right",
  top: "Top",
  bottom: "Bottom",
  pixels: (n: number) => `${n} px`,
  tooBig: "The picture would be too big for this model.",
  extendFoot: "The new edges are painted in the mask, so only they change.",
};
```

### 3.5 Screens

- `o2` (`o2-mask-paint-button`): the inpainting model (screen `o` already chooses it) with a picture
  to change and the **Paint the mask** button.
- `o3` (`o3-mask-painter-open`, `?mask=1` in the mock): the painter open with a few strokes.
- `o4` (`o4-extend-picture`): the Extend dialog.
- All at 1200x800, 1024x768 and 720x480, light and dark.

### 3.6 Tests

- `src/components/studio/mask.test.ts` (new, C8.1):
  - `it("maps a pointer on a scaled-down picture to picture pixels")`: a 1024x768 picture shown at
    512x384 maps (256, 192) to (512, 384).
  - `it("undo removes only the last stroke")`; `it("undo goes back at least 30 strokes")`.
  - `it("clear empties the strokes and invert is kept separately")`.
  - `it("a brush stroke is white in the middle and soft at its edge")` (bytes of `rasterize`).
  - `it("an eraser stroke removes what a brush painted")`; `it("invert flips every byte")`.
  - `it("a mask PNG is the picture's size")`: `maskPng` for 1024x768 gives a PNG whose IHDR says
    1024 and 768, greyscale 8-bit, with valid CRCs.
  - C8.4: `it("pads the picture and masks only the new border")`,
    `it("refuses an extended picture past the model's largest side")`.
- `src/components/studio/MaskPainter.test.tsx` (new, C8.2): `it("Done adds a PNG in the mask role")`
  (with `studioAddRef` mocked: called once with `mime: "image/png"`, and the draft's mask ref is
  the answer); `it("Cancel leaves the old mask in place")`; `it("keyboard: B, E, [ and ] change the
  tool and size; Escape cancels; Enter is Done")`; `it("opening again continues from the strokes")`.
- `src/components/studio/InputZones.test.tsx` (new, C8.2): `it("shows Paint the mask only for a
  mask field")`; `it("disables Paint the mask until a picture to change is added")`, with the hint;
  C8.4: `it("shows Extend the picture only for models with a mask field")`.
- Store: `src/store/studio.test.ts` (or the store's existing test file): `it("replacing the picture
  to change forgets the painted strokes")`.

### 3.7 What this Mac cannot check, and the owner's steps

- PC: pick an inpainting model; add a photo; paint over a face, erase a bit, Undo, Done; Create;
  only the painted part changes. Try a touch-screen pen if the PC has one.
- The pen and touch paths are tested with synthetic pointer events only. The trackpad check on
  this Mac is the owner's by-hand step (a helper cannot use a real trackpad): two-finger scroll
  does not paint.

### 3.8 Tasks and time

| Id | Tier | What | Depends on | Hours |
|---|---|---|---|---|
| C8.1 | T2 | `mask.ts` and its tests | - | 2.5 |
| C8.3 | T1 | The words | B20.3 | 1 |
| C8.2 | T2 | The painter, the store, the button, preview flag and screens | C8.1, C8.3 | 2.5 |
| C8.4 | T2 | Extend the picture | C8.2 | 2.5 |

Chain: C8.1 2.5 h, C8.2 2.5 h, C8.4 2.5 h = 7.5 h; x 1.2 = 9 h. Not skipped.

## 4. C9: watching a picture form, and Make bigger

### 4.1 What the person gets

- **Watching it form.** While a picture is made on this computer, its run card shows the picture
  forming, updated about every 2 steps and never more than twice a second. Settings → Studio has
  "Show the picture while it's made", on by default. A family the engine cannot preview shows the
  plain progress bar as today. Videos show the plain bar (see 4.2).
- **Make bigger.** The viewer and each grid tile's menu offer **Make bigger**, 2x or 4x. It runs
  on this computer with an installed upscaler, as its own run in the local queue, with progress
  and Stop. The result is a new picture next to the original, named "<original> (4x)". A result
  past 8192 px on a side is refused before the run, and a run whose result is not really bigger
  fails with plain words and keeps nothing.
- **Getting an upscaler.** An upscaler file found through *Get models* search, or added with *Add
  a model file*, is recognised as "Upscaler · makes pictures 4 times bigger" instead of being
  refused, and installs as an upscaler: search gives it a Download button, and *Get models → On
  this computer* lists installed upscalers with Remove. They never appear among picture models.
  Until the owner picks one for the catalog (OD-18), Make bigger works with an upscaler the person
  gets this way; with none installed it explains how and offers **Find an upscaler**.

### 4.2 Today

- The pinned engine has a preview mode: `--preview [none, proj, tae, vae]`, `--preview-path`,
  `--preview-interval` (`crates/runtime/tests/fixtures/sd_help.txt:11-20, :33`), and an upscale
  mode `-M upscale` with `--upscale-model` (:31, :79). The app sends none of them: `-M` is only
  `vid_gen` (`args.rs:688-690`) and `FLAGS` (`args.rs:554-609`) has no preview or upscale flag.
- **For a video the engine turns a `.png` preview path into `.avi`** and writes a preview video,
  not a picture (pinned `examples/cli/main.cpp:734-745`). The kit did not say this. So previews
  are for picture runs only; a video run never gets a preview flag.
- The engine decides by itself whether it can preview with `proj`: it maps latent channels and
  version to a projection table and, when it has none, logs "No latent to RGB projection known
  for this model" and writes nothing (pinned `src/pipeline/diffusion_engine.cpp:2099-2170`). Known:
  FLUX.2-VAE models (klein), LTX-AV, Qwen Image 2.1, Wan (both VAEs), MiniMax H3, SD3, FLUX.1-VAE
  models, SDXL, SD 1.x and 2.x.
- With a single picture the engine writes the preview to the path given, adding `.png` if needed,
  and a `%d` in it would number the files (`main.cpp:404-418`): the app's fixed name holds none.
- **The engine writes that file in place**: it opens the path for writing (which empties it) and
  writes the bytes (`write_binary_file_bytes`, pinned `examples/common/media_io.cpp:176-189`), with
  no temporary file and rename. A reader that polls can see half a PNG.
- A run writes into `<gallery>/.partial/<run>/`; Stop and failures remove the folder
  (`crates/runtime/src/sd/run.rs:152-155`, `remove_run_dir`). Outputs are collected by name
  (`run.rs:447-466`, `output_index`): only `<stem>.<ext>` and `<stem>_<n>.<ext>` count, so a
  `preview.png` beside them is not an output as long as the stem is never `preview`.
- Progress is written and sent only when the run's status changed **and** at least 250 ms passed
  since the last event (`PROGRESS_EVERY`, `src-tauri/src/studio/manager.rs:129`;
  `manager/lane.rs:1184-1205`). `RunDto` and its live part `LocalRunDto` are in
  `src-tauri/src/dto.rs:895-963` and :979-1010.
- **Upscalers today:** only the PiD version is refused as an upscaler (`matching.rs:353`, words
  `src-tauri/src/studio/errors.rs:1369-1370`, `src/lib/words.ts:2661`). An ESRGAN file is never
  detected (`crates/models/src/sd/detect.rs:29`), so today it is labelled `UnknownWeights`, not
  an upscaler (the kit says otherwise). That label also lets a person set it up by hand as an
  untested picture model (*Set it up yourself*, `src-tauri/src/studio/setup_plan.rs:171-174`).
- **What a file is** lives in two enums: `FileKind` (`crates/models/src/sd/inspect.rs:44-64`,
  returned by `inspect`, :115) and the row's `FileLabel` (`crates/models/src/sd/mod.rs:144-170`,
  made by `label_for`, :156). The kit's `ModelKind` does not exist. `FileFacts`
  (`sd/mod.rs:64`) is built as a literal in many places (`sd/setup.rs` tests,
  `sd/companions.rs:631`, `src-tauri/src/studio/setup_plan.rs:256`, `src-tauri/src/hub/compare.rs`),
  so a new field there would touch all of them; a new `FileKind` variant does not.
- **Searched files:** `plan_file` (`setup_plan.rs:136`) plans only a file labelled `Works` and
  refuses the rest; `register_gen_model` (`src-tauri/src/downloads.rs:416`) always writes a
  `gen_models` row. A LoRA, which is not a picture model either, has its own path that fits an
  upscaler: a download group with `lora: Option<LoraGroup>` (`downloads.rs:94`, :150-156),
  `prepare_lora_download` and the commands `studio_loras`, `studio_lora_download`,
  `studio_lora_import`, `studio_lora_delete` (`src-tauri/src/studio/loras.rs:281-690`), and
  installed LoRAs listed with Remove in *Get models* (`GetModels.test.tsx:687-719`).
- The engine's ESRGAN loader (pinned `src/model/upscaler/esrgan.hpp:24-77`) reads `conv_first.*`,
  `body.<n>.rdb*`, `conv_body.*`, `conv_up1.*`, `conv_up2.*`, `conv_hr.*`, `conv_last.*`; old
  `model.0.*` / `model.1.sub.<n>.RDB<k>.conv<j>.0.*` names are converted (pinned
  `src/name_conversion.cpp:1556-1580`). Scale: `conv_up2` present gives 4x, `conv_up1` only gives
  2x.
- **In `-M upscale` the engine cannot be trusted by its exit code**: when it cannot create the
  upscaler it logs "sd_upscaler_create failed", and when the upscale fails it logs "upscale
  failed"; in both cases it goes on, saves the **original** picture and exits 0 (pinned
  `examples/cli/main.cpp:1016-1039`).
- `gen_models.kind` has a CHECK of `image`, `image-edit`, `video` (`crates/store/src/schema.rs:479`,
  rebuilt in V4 at :512) and `creation_runs.kind` one of `image`, `video` (`schema.rs:414`).

### 4.3 How it works: watching it form (C9.0, C9.1, C9.2)

**C9.0, check first, on this Mac.** With the pinned `sd-cli`, run FLUX.2 klein 4B and Z-Image
Turbo (catalog pins; about 9 GB, the Qwen3 4B text encoder shared) at 1024x1024 with and without
`--preview proj --preview-path p.png --preview-interval 2`. Record which write `p.png`, how often
it changes, and the time cost. Write `docs/dev/0.5.0/c9-previews.md` (new). If the cost is over 10%
on this Mac, the setting's default becomes off (C9.1 reads the answer). The PC timing is the
owner's.

**C9.1, the engine call and the backend (Rust only).**
- `SdJob` (`args.rs:395-488`) gains `preview: Option<Preview>`, with
  `pub struct Preview { pub method: PreviewMethod, pub every: u32 }` and
  `pub enum PreviewMethod { Proj, Tae }` (no `Vae`: it decodes the whole picture each time).
- `build_args` adds, at the end of group 7 and before `-o`: `--preview proj|tae`, `--preview-path
  <out_dir>/preview.png`, `--preview-interval <every>`. The path is made from `out_dir` and the
  constant `PREVIEW_FILE = "preview.png"`, and the whole path goes through the same
  `is_numbering_template` check as the output (`args.rs:670-675`). The three flags join `FLAGS`, so
  the pinned-help tests check them. A job with `frames.is_some()` and a preview is refused
  (`ArgsError::PreviewOnVideo`): the engine would write an AVI.
- `out_stem` may never be `preview` (`build_args` refuses it), so the preview never counts as an
  output.
- Method per run, in `src-tauri/src/studio/local.rs` where the job is made (around :1000-1033):
  none for a video, none when the setting is off; `Tae` when the entry has a `tae` part; else
  `Proj` when `proj_preview_known(version)` (a pure function mirroring the engine's table above,
  by `SdVersion`); else none. `every` is 2.
- The lane (`manager/lane.rs`): on each progress tick, if `<out_dir>/preview.png` changed (size
  and modified time), read it (at most 16 MiB; a bigger or unreadable file is ignored) and
  **accept it only when it is whole**: it starts with the 8-byte PNG signature and its last 12
  bytes are the IEND chunk (`00 00 00 00 49 45 4E 44 AE 42 60 82`). A file that is not whole is
  ignored, the last whole preview stays, and the file is read again on a later tick. The
  accepted bytes are kept in memory for that run only.
- A new whole preview bumps `preview_version` and **marks the run as changed**, so it is sent at
  the next tick that is at least `PROGRESS_EVERY` after the last event, even when the status did
  not change. A pending flag keeps a bump that lands inside the 250 ms until the next allowed
  event, so none is lost.
- `LocalRunDto` gains `preview_version: u32` (0 until the first preview), sent only when it is
  not 0 (`skip_serializing_if`), so the generated webview fixture (`LOCAL_RUN`) does not change.
  Stop, failure and the end of the run drop the bytes; the files go with the run folder as today.
- New command `studio_run_preview(run_id: String) -> ArrayBuffer` (a `tauri::ipc::Response` with
  the PNG bytes): the latest whole preview; refuses an unknown run, a finished run or a run with no
  preview yet (`studio_no_preview`, no words shown: the card simply keeps its bar). C9.1
  registers it (handler, `commands.list`, capabilities, `generate_handler!`); C9.2 adds the
  TypeScript half.
- `StudioPrefs` (`src-tauri/src/studio/prefs.rs:111-151`) gains
  `#[serde(default = "yes")] pub show_preview: bool` and the patch field; old prefs read as on.

**C9.2, the run card, the setting and the TypeScript half.**
- `src/components/studio/api.ts`: `studioRunPreview(runId)`; `types.ts`: the local part of a run
  gains `previewVersion?: number` (absent means 0) and `StudioPrefs` gains `showPreview`; a case in
  `src/lib/ipc.test.ts`.
- `src/components/studio/RunCard.tsx`: while `status === "running"` and `local.previewVersion >
  0`, the tile shows the preview picture in place of the waiting tile. It asks for
  `studioRunPreview` only when `previewVersion` changes and at most every 500 ms, makes a `blob:`
  URL, and revokes the old one when it is replaced or the card unmounts. When the run ends, the
  result replaces it as today.
- Settings → Studio (`src/components/settings/StudioSettings.tsx`): a switch with the words below.
- Mock: `?preview=1` makes the mock's running local run carry `previewVersion: 3`, and
  `studio_run_preview` answers a sample picture from `e2e/preview/mock/pictures.ts`.

### 4.4 How it works: Make bigger (C9.4a, C9.4, C9.4i, C9.4s, C9.4b, C9.6, C9.7, C9.5)

C9.3 in the kit is "write the design of Make bigger"; this section is that design, so there is no
separate C9.3 task. The install half follows the LoRA pattern the app already has (4.2), so
nothing about it is new in kind.

- **Detection and labels (C9.4).** `crates/models/src/sd/detect.rs` gains
  `esrgan_scale(index: &TensorIndex) -> Option<u8>`: `Some(4)` or `Some(2)` when the file holds
  the RRDB layout (either naming above) with `conv_up2` (4x) or only `conv_up1` (2x); `None`
  otherwise, and `None` for scale 1 (Studio offers only 2x and 4x). `inspect` returns a **new
  `FileKind::Upscaler { scale }` variant**, checked before the diffusion version, so an ESRGAN
  file is never matched to a recipe. `FileLabel` gains `Upscaler { scale }` (made by
  `label_for`) and the repo verdict gains `Upscaler { scale }`. Every exhaustive match gets an
  arm that keeps an upscaler out of the picture-model paths, with no other change:
  `downloads.rs` `check_main_file` (:275, its kind arms at :294-311) refuses it for a picture-model download;
  `studio/loras.rs:294` words it; `setup_plan.rs` `plan_file` answers `studio_not_supported_yet`
  with the existing `NOT_A_RUNNABLE_FILE`, as it does for a LoRA; `studio/import.rs` keeps
  refusing it (C9.4i changes that); `studio/detect.rs`, `studio/local_cmd.rs:619` and
  `sd/candidates.rs` leave it out of picture candidates. TypeScript: `FileLabel` and `Verdict`
  gain `{ upscaler: { scale: 2 | 4 } }`, and the file row and the repo card show the label
  (no Download button yet). A fixture tensor list (names and shapes only, from a real RealESRGAN
  x4plus and a 2x network converted by the engine's name map) goes in
  `crates/models/tests/fixtures/esrgan_x4_tensors.txt` and `esrgan_x2_tensors.txt` (new files); the
  tests build a fake index from them. The remote reading of a searched repo uses the same
  `inspect`, so a searched `.safetensors` ESRGAN file gets the same label (a `.pth` file is a
  pickle, never read, and stays refused as today).
- **The table (C9.4a, T4).** A new schema step at the end of `MIGRATIONS` adds
  `gen_upscalers (id TEXT PRIMARY KEY, catalog_id TEXT, name TEXT NOT NULL, scale INTEGER NOT NULL
  CHECK (scale IN (2, 4)), file TEXT NOT NULL, size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
  sha256 TEXT NOT NULL, source TEXT NOT NULL CHECK (source IN ('catalog', 'search', 'import')),
  added_at INTEGER NOT NULL)`, with CRUD in `crates/store/src/gen_upscalers.rs` (new file, written
  like `gen_models.rs`). Not `gen_models`: its CHECK would refuse the row, and changing it means
  rebuilding that table a second time. `GenKind` stays as it is.
- **Install from a file, the list (C9.4i).** New file `src-tauri/src/studio/upscalers.rs`, a
  mirror of `loras.rs`: `list_upscalers`, `import_upscaler_file`, `delete_upscaler`,
  `pick_upscaler` (the one named, else the first of that scale, else a 4x one; C9.4b calls it), and the
  commands `studio_upscalers() -> Vec<UpscalerDto>` (`{ id, name, scale, sizeBytes }`) and
  `studio_upscaler_delete(id)`. `import.rs` sends a file labelled `Upscaler` to
  `import_upscaler_file`: the file is copied into the Studio models folder as today and recorded
  in `gen_upscalers` with source `import`, never in `gen_models`. Delete removes the row and the
  file. `CannotRunReason::Upscaler` stays for PiD and for a file whose layout the app cannot
  read, with the same words.
- **An ESRGAN file set up by hand before 0.5.0.** Someone may have set one up through *Set it up
  yourself* as an untested picture model (it was `UnknownWeights`). That row is left as it is:
  installed rows are not inspected again, and its runs fail as they did before. Removing it and
  adding the file again (or downloading it again) now installs it as an upscaler. The CHANGELOG's
  Known limits says so in one line.
- **Install from search (C9.4s).** New command `studio_upscaler_download(repo, commit, file) ->
  String` (the group id) in `upscalers.rs`, a mirror of `studio_lora_download`: it checks the
  read repo labels the file `Upscaler` (else `studio_not_supported_yet`), then starts a download
  group whose `GroupMeta` carries the new `#[serde(default, skip_serializing_if =
  "Option::is_none")] upscaler: Option<UpscalerGroup>` (name, scale, file), so groups saved by
  older versions read as today. The file is pinned to the commit and checked like any Hub file.
  When the group is done, the finish code (`downloads.rs:777-783`: a voice group goes to
  `register_voice_model`, a LoRA group to `register_lora`, anything else to `register_gen_model`;
  and the generator branch at :2560-2568) sends an upscaler group, checked before the
  `else`, to a new `register_upscaler`, which inspects the file again (it must still be an ESRGAN file of that
  scale; if not, it is removed and the download fails through the existing refusal path) and
  records it with source `search`. It never reaches `register_gen_model`. No new error words:
  the refusals reuse existing constructors.
- **The job (C9.4b).** A separate `UpscaleJob { model, input, out_dir, out_stem, backend,
  processor_only, threads }` and `build_upscale_args(job) -> Result<Vec<OsString>, ArgsError>` in
  `args.rs`, giving exactly `-M upscale --upscale-model <file> -i <picture> [--backend <dev>]
  [--threads <n>] -o <out_dir>/<stem>.png --disable-image-metadata --log-level info`, with the
  same path checks as `build_args` and no prompt files. `--upscale-model` joins `FLAGS`. A
  separate job type is safer than a mode inside `SdJob`, which would carry prompt, size and part
  fields that the upscale call must never send. `run.rs` gains `run_upscale`, reusing the same
  process handling, cancel and folder removal; it has no out-of-memory retry (the retry drops
  `--offload-to-cpu`, which the upscaler does not take): an out-of-memory failure is final.
- **The command (C9.4b).** `studio_upscale(output_id: String, scale: u8, upscaler_id: Option<String>)
  -> RunDto` queues a local run. Checks first: the output is a picture in the gallery; `scale` is 2
  or 4; an installed upscaler exists (`upscalers::pick_upscaler`: the one named, else the first
  whose scale matches, else a 4x one); the final size `width x scale` and `height x scale`, and for 2x
  made with a 4x network the 4x intermediate too, are at most 8192 px a side, else refused with
  the words below. The run is stored with `kind: "image"` (the CHECK stays) and `params_json`
  `{ "mode": "upscale", "scale": 4, "sourceOutput": "<id>", "upscaler": "<id>" }`; the lane reads
  `mode` and makes an `UpscaleJob`. No DTO change: the card reads the mode from the params.
- **The result check (C9.4b).** Because the engine exits 0 with the original picture when the
  upscaler fails (4.2), success is judged by the result, not the exit code: after the run, the
  result PNG's width and height (`image::image_dimensions`) must be exactly the network's scale
  times the input's width and height, before any halving. Anything else fails the run with
  `studio_upscale_failed` (words below) and keeps nothing (the run folder is removed as on any
  failure). Only then is a 2x result from a 4x network resized to half in Rust with
  `image::imageops::resize` (Lanczos3). The output is named `"<original stem> (4x).png"` in the
  gallery, next to the original. C9.4b registers the command; C9.5 adds the wrapper.
- **Get models (C9.7).** `src/store/studioLocal.ts` gains `upscalers` (read with
  `studioUpscalers` when Get models opens and after a download finishes or a remove),
  `downloadUpscaler` and `removeUpscaler`, next to the LoRA actions (:238). `ModelDetail.tsx`
  shows Download on a file row labelled upscaler, with the same button and progress as a LoRA
  file. `GetModels.tsx` "On this computer" gets an "Upscalers" group (name, "Makes pictures 4
  times bigger", size, Remove), shown only when one is installed. **Add a model file** must work
  for an upscaler too: today `ImportDialog.tsx` shows Add only for a `works` file, a LoRA or a
  by-hand plan (`canAdd`, `src/components/studio/ImportDialog.tsx:198`), and `inspect_import`
  (`src-tauri/src/studio/import.rs:135`) gives an upscaler no plan and no by-hand types, so the
  person would see "Upscaler" and no Add. C9.7 treats an upscaler label like a LoRA (Add shown,
  the `works` tone, `MAKE_BIGGER.importIsUpscaler`), calls `importModel`, and the store re-reads
  upscalers after an import (`src/store/studioLocal.ts:218-223`).
- **Make bigger (C9.5).** **Make bigger** in `src/components/studio/Viewer.tsx` (next to Save as,
  whose handler is at :382) and in the tile menu of `src/components/studio/Grid.tsx`, for pictures
  only: a small menu with 2x and 4x. A size refusal shows its words under the button. With no
  upscaler installed, the menu shows the "needs an upscaler" words and **Find an upscaler**,
  which opens *Get models* with its search box filled with "esrgan", where C9.7's Download
  installs one. The run card of an upscale run shows the "Making ... bigger" line instead of a
  prompt.
- **Catalog (only when the owner answers OD-18).** A top-level `upscalers` key read by a new
  `gen_catalog::read_upscalers` with the same `check_parts` and `check_licences`, and a first-use
  download with the licence shown. Not built in this plan: no upscaler has been picked, and the
  candidate needs a `.safetensors` re-upload, which OD-21 does not allow without the owner. The
  `catalog_id` column and the `catalog` source are ready for it.

### 4.5 Words (block `// 0.5.0 (C9): watching a picture form, and Make bigger.`)

```ts
export const STUDIO_FORMING = {
  setting: "Show the picture while it's made",
  settingHint: "Studio shows the picture forming every few steps. Turn it off if runs feel slower.",
  alt: "The picture so far",
};
export const MAKE_BIGGER = {
  action: "Make bigger",
  twice: "2x",
  fourTimes: "4x",
  tooBig: "This picture would be too big. Try 2x.",
  tooBigAtAll: "This picture is already too big to make bigger.",
  resultName: (name: string, scale: number) => `${name} (${scale}x)`,
  runLine: (name: string, scale: number) => `Making ${name} ${scale} times bigger`,
  needsUpscaler: "Make bigger needs an upscaler, a small model that adds detail.",
  needsUpscalerHow: "Find one in Get models, or add a model file you already have.",
  findOne: "Find an upscaler",
  upscalers: "Upscalers",
  upscalerLine: (scale: number) => `Makes pictures ${scale} times bigger`,
  importIsUpscaler: "This is an upscaler. Make bigger will use it.",
  remove: "Remove",
};
```
C9.4 adds its own block, `// 0.5.0 (C9.4): an upscaler file's label.`:
```ts
export const UPSCALER_LABEL = {
  file: (scale: number) => `Upscaler · makes pictures ${scale} times bigger`,
  verdict: "Upscaler",
};
```
Rust (`errors.rs`, C9.4b): the two refusals reuse `tooBig` and `tooBigAtAll` as `AppError`
messages (`studio_too_big_to_upscale`); "No upscaler is installed." with the next step "Find one
in Get models, or add a model file you already have." (`studio_no_upscaler`); and "This upscaler
couldn't make the picture bigger." with the next step "Try another upscaler, or remove this one in
Get models." (`studio_upscale_failed`). The unreadable-upscaler words at `words.ts:2661` and
`errors.rs:1370` stay.

### 4.6 Screens

- `r1` (`r1-run-card-forming`, `?preview=1`): a running local card with the preview (C9.2).
- `i` and `i2` (Settings → Studio) are shot again: the new switch (C9.2).
- `c4` (`c4-get-models-upscalers`): *On this computer* with one installed upscaler (C9.7, from
  C9.6's mock answers, no new URL flag).
- `h2` (`h2-viewer-make-bigger-menu`), `h3` (`h3-viewer-make-bigger-no-upscaler`, `?upscalers=0`),
  `g5` (`g5-grid-tile-make-bigger`) (C9.5).
- All at 1200x800, 1024x768 and 720x480, light and dark. At 720x480 the Make bigger menu opens
  upwards when there is no room below, the preview keeps the tile's size (no layout jump), and the
  Upscalers rows keep Remove on the row (the name wraps).

### 4.7 Tests

- `sd::args::tests::a_preview_adds_its_three_flags_last`: `Preview { method: Proj, every: 2 }`
  ends with `--preview proj --preview-path <out>/preview.png --preview-interval 2` before `-o`.
- `sd::args::tests::a_video_job_never_previews` (`PreviewOnVideo`).
- `sd::args::tests::the_output_stem_is_never_the_preview_name`.
- `sd::args::tests::every_flag_build_args_can_emit_is_in_flags` (existing; stays green) and the
  pinned-help test.
- `studio::local::tests::the_preview_method_follows_the_entry`: a `tae` part gives `Tae`; a known
  version gives `Proj`; an unknown one, a video, or the setting off give none.
- Lane tests (`studio::manager`): `a_new_preview_file_bumps_the_version_and_stop_removes_it` (a
  fake engine writes `preview.png` twice; the version goes 1, 2; after Stop the run folder is
  gone); `a_half_written_preview_is_ignored` (the fake engine writes the first half of a PNG: the
  version stays and the last whole preview is still served; then the whole file: the version
  rises); `a_new_preview_is_sent_even_when_the_status_did_not_change`.
- `studio::prefs::tests::old_prefs_show_the_preview`.
- `src/components/studio/RunCard.test.tsx`: `it("shows the preview while running and the result
  when done")`, `it("asks for a new preview only when previewVersion changes")`,
  `it("lets the old picture go when a new one comes")`.
- `src/components/settings/StudioSettings.test.tsx`: `it("turns the forming picture off")`.
- Store: `gen_upscalers` CRUD tests and the schema upgrade test (C9.4a, see the task).
- C9.4: `sd::detect::tests::an_esrgan_file_is_an_upscaler` (4x and 2x fixtures),
  `a_diffusion_file_is_not_an_upscaler`; `sd::tests::an_upscaler_file_is_labelled_upscaler`,
  `a_repo_of_one_upscaler_has_the_upscaler_verdict`; `downloads` test
  `a_picture_model_download_refuses_an_upscaler_file`; `ModelDetail.test.tsx`: `it("an upscaler
  file's row says Upscaler and its scale")`.
- C9.4i: `studio::upscalers::tests::an_imported_upscaler_is_installed_as_an_upscaler`,
  `importing_the_same_upscaler_again_keeps_one_row`, `removing_an_upscaler_removes_its_row_and_file`,
  `the_upscaler_is_picked_by_id_then_scale_then_4x`.
- C9.4s: `studio::upscalers::tests::a_searched_esrgan_file_downloads_as_an_upscaler`,
  `a_file_that_is_not_an_upscaler_is_refused`; `downloads` test
  `an_upscaler_download_records_an_upscaler_row_not_a_model`.
- C9.4b: `sd::args::tests::an_upscale_job_sends_only_its_flags`;
  `studio::local::tests::an_upscale_run_is_stored_as_an_image_run`,
  `a_result_past_8192_is_refused_before_the_run`, `two_x_from_a_four_x_network_is_halved`,
  `an_unchanged_size_result_is_a_failure` (a fake engine that copies its input and exits 0),
  `a_wrong_size_result_is_a_failure`.
- C9.7: `ImportDialog.test.tsx`: `it("an upscaler file can be added as an upscaler")`;
  `ModelDetail.test.tsx`: `it("an upscaler file can be downloaded as an upscaler")`;
  `GetModels.test.tsx`: `it("installed upscalers are listed under On this computer with Remove")`;
  `src/store/studioLocal.test.ts`: `downloadUpscaler` and `removeUpscaler`.
- C9.5: `src/components/studio/Viewer.test.tsx`: `it("Make bigger offers 2x and 4x and refuses past
  8192 px")`, `it("with no upscaler, Make bigger says how to get one")`; `Grid.test.tsx`: `it("a
  picture tile's menu has Make bigger")`.
- `src/lib/ipc.test.ts`, block "Studio commands of 0.5.0": `studioRunPreview` (C9.2),
  `studioUpscalers` and `studioUpscalerDelete` (C9.4i), `studioUpscalerDownload` (C9.4s),
  `studioUpscale` (C9.5).
- `src/lib/words.test.ts`: `it("names a bigger picture after the original")` (C9.6).

### 4.8 Decisions

- OD-18 (which upscaler in the catalog): safe default. Watching it form is built; Make bigger is
  built and tested with fixture tensor lists and works with an upscaler the person adds or
  downloads from search; no catalog entry.
- OD-21: no re-upload is added to the catalog; nothing here pins a third-party copy. A file the
  person picks in search is their choice, as for any searched model today.

### 4.9 What this Mac cannot check, and the owner's steps

- PC: make a FLUX.2 klein picture and watch the card; press Stop halfway; the gallery's `.partial`
  holds nothing for that run. Time a run with and without previews (the done-when's 10% rule on the
  PC); if it is slower than that, the owner says so and the default flips to off.
- PC and Mac: search "esrgan" in *Get models*, download a 4x `.safetensors` upscaler; Make bigger 4x
  on a 1024 picture; the result opens at 4096 px. A helper on this Mac can test the real
  `-M upscale` only with an upscaler file, which no task downloads (OD-18, OD-21); the flags are
  checked against the pinned help and the result check against fake engines.

### 4.10 Tasks and time

| Id | Tier | What | Depends on | Hours |
|---|---|---|---|---|
| C9.0 | T2 | Check runs on this Mac, `c9-previews.md` | - | 2.5 (downloads included) |
| C9.1 | T3 | Preview flags, method, whole-file reads, lane, `studio_run_preview`, setting; Rust only (T4 read) | C9.0, C7.1 | 5 |
| C9.4a | T4 | Schema step `gen_upscalers` and CRUD | A1.1 | 4.5 |
| C9.6 | T1 | Make bigger words and mock answers | C8.3 | 1 |
| C9.4 | T3 | Detection, `FileKind`/`FileLabel` upscaler, every match arm, labels in the UI | C7.1 | 5 |
| C9.4i | T3 | `upscalers.rs`: install from a file, `studio_upscalers`, `studio_upscaler_delete` | C9.4a, C9.4, C9.6 | 3 |
| C9.4s | T3 | `studio_upscaler_download`, the upscaler download group, `register_upscaler` | C9.4i, C9.6 | 3 |
| C9.4b | T3 | Upscale job, `studio_upscale`, lane, size refusals, result check, naming; Rust only (T4 read) | C9.1, C9.4i, C9.6 | 5 |
| C9.2 | T2 | Run card, Settings switch, preview wrapper and types, mock, screens | C9.1, C8.2, C9.4s | 2.5 |
| C9.7 | T2 | Get models: Download on an upscaler file, the Upscalers list, screen `c4` | C9.4s, C9.6 | 2.5 |
| C9.5 | T2 | Make bigger in the viewer and grid, wrapper, screens, docs | C9.4b, C9.6, C9.2, C9.7 | 2.5 |

C9.2 waits for C9.4s only because both edit `src/components/studio/api.ts` (and C9.4i, before
it, `types.ts`); C9.2 and C9.4b then run side by side. Chain: C9.4 5 h, C9.4i 3 h, C9.4s 3 h, C9.2
2.5 h, C9.5 2.5 h = 16 h (the route through C9.7 instead of C9.2 is also 16 h; through C9.4b,
15.5 h; C9.0, C9.1, C9.4b, C9.5, 15 h); x 1.2 = 19.2 h. Not skipped. C7.1, C8.2, C8.3 and A1.1
are outside the item and do not count.

## 5. C13: MP4 videos

### 5.1 What the person gets

A video made on this computer can be saved as `.mp4` from the viewer (**Save as MP4**) and
exported as `.mp4` from the grid's Select bar (**Export as MP4**). The MP4 is H.264 (yuv420p) at
the run's frame rate and plays in Windows' Photos and Media Player, QuickTime, an iPhone and
WhatsApp. When the model made sound (LTX), the MP4 holds it as AAC; otherwise it has no sound
track. Studio keeps making and showing WebM as today (OD-38's safe default). A cloud video over
256 MiB plays in the viewer, streamed from disk, instead of "too big to show".

### 5.2 Today, and what the code changes in the kit's plan

- Local videos come out as WebM (VP8) or, with the Mac quirk, animated WebP
  (`OutputFormat`, `args.rs:370-389`; chosen in `local.rs:1020-1027`). No catalog entry carries the
  WebP quirk today (`catalog/models.json` has no `video-webp-on-mac`), so local videos are WebM on
  both computers.
- The kit planned to make the engine write numbered PNG frames (`-o .../frame_%04d.png`) and to
  keep them for the MP4. The pinned engine shows three things that change that plan:
  1. With a numbering pattern in `-o` the engine writes the frames and **returns before writing
     the sound** (pinned `examples/cli/main.cpp:522-535`): LTX's sound would be lost.
  2. The engine's WebM is **intra-only**: every frame is a WebP-encoded VP8 key frame
     (`encode_sd_image_to_vp8_frame` and `extract_vp8_frame_from_webp`, pinned
     `examples/common/media_io.cpp:384-449`, muxed at :1270-1281), and its sound is plain PCM
     (`A_PCM/INT/LIT`, 16-bit, the model's own rate and channels, :1226-1239).
  3. With an animated WebP output the sound is written beside it as `<stem>.wav` (:552-559, the
     sidecar path at :427-444).
- So the app can read its own WebM in pure Rust: walk the Matroska blocks, wrap each VP8 frame as
  a one-frame WebP and decode it with the `image` crate's WebP decoder (already a dependency with
  `webp`, `src-tauri/Cargo.toml:69`; `image-webp` 0.2.4 in `Cargo.lock`), and take the PCM as it
  is. No numbering pattern, no change to the engine's arguments, no frames on disk, no extra
  setting, and Save as MP4 works for every WebM already in the gallery. The kit's T4 read of the
  `-o` change is no longer needed; the T4 read moves to the WebM reader, which parses a file from
  the gallery folder (any program could have replaced it).
- `build_args` checks the joined output path for a numbering pattern (`args.rs:670-675`), not
  `out_dir` alone as the kit says; this plan does not change it.
- Results are shown from bytes in memory (`studio_output_bytes`,
  `src-tauri/src/studio/commands.rs:149-160`) capped at 256 MiB (`SHOW_CAP`, :52); above it the
  viewer shows `studio_too_big_to_show` (`src/components/studio/Viewer.tsx:223`). Outputs carry
  `size_bytes` (`dto.rs:875`).
- The app already serves one custom scheme, `artifact` (`src-tauri/src/artifacts/protocol.rs:45`,
  registered at `src-tauri/src/lib.rs:138`, checking the webview label at
  `src-tauri/src/artifacts.rs:147`). The CSP's `media-src` is `blob:` only
  (`src-tauri/tauri.conf.json:59`).
- `crates/osmedia` does not exist yet. The Voice plan's C11.3 (`.cache/added/make-and-voice.json`,
  built now, no dependencies) creates it with `Pcm { rate, channels, samples: Vec<f32> }`
  (interleaved), `OsMediaError`, a fake module, and no platform code. Its crate documentation
  records the bindings later tasks use: AVFoundation through `objc2-av-foundation` and
  `objc2-core-media` on macOS, Media Foundation through `windows` 0.62 on Windows. The Voice task
  that adds the first platform code (C11.3-memos) waits on OD-16a, so C13.2 is likely the first
  to add those dependencies.

### 5.3 How it works

**C13.1, reading the engine's video (pure Rust).** `crates/runtime/src/sd/video_read.rs` (new),
with `image` (workspace, features `webp`) added to `crates/runtime/Cargo.toml` (an existing
workspace dependency, no new third-party code):
- `open_video(path) -> Result<VideoSource, VideoReadError>` for the engine's WebM (and animated
  WebP with an optional `<stem>.wav` beside it).
- A minimal EBML reader for what libwebm writes: EBML header (DocType `webm`), Segment, Info
  (TimecodeScale), Tracks (one `V_VP8` video track with pixel width and height; at most one
  `A_PCM/INT/LIT` audio track with rate, channels and bit depth 16), Clusters (Timecode,
  SimpleBlock and BlockGroup/Block). Unknown elements are skipped by size; unknown-size elements,
  lacing, a second video track, a codec other than VP8 or PCM, or any size that runs past the file
  are refused (`VideoReadError::NotStudioVideo`). Caps: 64 MiB per frame, 8192 px a side, 100,000
  frames, 2 GiB of sound; no recursion deeper than the format needs.
- `frames()`: an iterator that decodes one frame at a time (RGBA8) by wrapping the VP8 payload as
  `RIFF....WEBPVP8 ....` and calling the `image` WebP decoder; never all frames in memory.
- `audio() -> Option<Pcm { rate, channels, samples: Vec<i16> }>` and `resample_to_48k(&Pcm) ->
  Pcm` (linear, pure, tested), because Windows' AAC encoder takes only 44.1 or 48 kHz and the LTX
  audio rate is the audio VAE's own.
- `fps`: from the run's stored `fps` parameter, passed in by the caller; the reader also reports
  the block timecodes so a test can check they agree.
- Fixtures, recorded on this Mac with the pinned `sd-cli` and a tiny run of the catalog's pinned
  `wan22-ti2v-5b-fast-q6` entry, the video model the app already runs (the catalog pins no Wan 2.1
  T2V 1.3B diffusion file, only the `wan2.1-t2v-1.3b` family record with its companion parts,
  `catalog/models.json:1161-1195`):
  - diffusion `Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF` at
    `3e8fe5537b1200654868aa24ea8d0f4012fb3a1e`, `FastWan2.2-TI2V-5B-q6_k.gguf`, 4,210,247,200
    bytes, SHA-256 `416a87e30f2328dbefd7666ac90b395ead74f443748ff31c83483ac4ac6121cc`;
  - text encoder `city96/umt5-xxl-encoder-gguf` at `b535255bee98c2b0a59ea7c0ae2dcd0c6657b3b7`,
    `umt5-xxl-encoder-Q5_K_M.gguf`, 4,145,878,880 bytes, SHA-256
    `eaea358bb438c5d211721a4feecc162000e3636e9cb96f51e216f1f44ebd12ce`;
  - VAE `QuantStack/Wan2.2-TI2V-5B-GGUF` at `57437632ddd08bdcbd1508c866aa22e126ed51d2`,
    `VAE/Wan2.2_VAE.safetensors`, 1,409,400,960 bytes, SHA-256
    `e40321bd36b9709991dae2530eb4ac303dd168276980d3e9bc4b6e2b75fed156`.

  About 9.8 GB; the helper checks the size and SHA-256 of the downloaded bytes before use. The
  run: the smallest size the recipe's size multiple allows, 5 frames, 2 steps, 24 fps, into
  `crates/runtime/tests/fixtures/video/` (new): a silent WebM and the same run as animated WebP.
  A text file beside each fixture names the command, the engine build, the three pinned files and
  the date.
- The PCM-track test always uses a WebM built in the test by a test-only EBML writer, clearly
  named `synthetic_pcm_webm`, so its input never depends on another task's files. Optional,
  decided once by the C13.1 builder: if C7.3's LTX files are still in the lane cache and LTX
  runs on this Mac, it also records a 9-frame LTX clip and adds `reads_a_real_ltx_sound_track` in
  the same commit; otherwise the real LTX sound check stays the owner's hand check.

**C13.2 and C13.2w, the encoder (`crates/osmedia`).** In the crate C11.3 creates:
- A trait `Mp4Writer` with `fn write(&mut self, frames: &mut dyn Iterator<Item = Result<RgbaFrame>>,
  fps: u32, width: u32, height: u32, audio: Option<&Pcm>, out: &Path) -> Result<(), OsMediaError>`
  and a fake used by the app's tests. `Pcm` is osmedia's own (f32, interleaved, from C11.3);
  C13.3 converts C13.1's 16-bit samples to it (`s as f32 / 32768.0`), so `osmedia` never depends
  on `runtime`.
- Even width and height are required (H.264 4:2:0); the recipes' size multiples (16 or 32) keep
  them even; odd sizes are refused (`OsMediaError::OddSize`).
- macOS (C13.2): `AVAssetWriter` with `AVVideoCodecTypeH264` and an
  `AVAssetWriterInputPixelBufferAdaptor` (32BGRA buffers), AAC through `kAudioFormatMPEG4AAC` from
  LPCM sample buffers, through the bindings C11.3's crate documentation names
  (`objc2-av-foundation`, `objc2-core-media`, and `objc2-core-video` for the pixel buffers if
  needed). If C13.2 is the first to add them: say why in the PR, `cargo deny check`, then
  `python3 scripts/notices.py`. Tested on this Mac.
- Windows (C13.2w): Media Foundation Sink Writer (`MFCreateSinkWriterFromURL`, output
  `MFVideoFormat_H264`, input `MFVideoFormat_RGB32`) plus an AAC stream (`MFAudioFormat_AAC`,
  48 kHz, 16-bit) when there is sound, through the `windows` 0.62 crate C11.3 names (features
  as C11.3 lists, plus any the sink writer needs, checked with `cargo deny`). This Mac can only
  `cargo check --target x86_64-pc-windows-msvc` it (if the target is installed); the real encode
  runs in CI's Windows job and on the owner's PC.
- Tests: the fake on every OS; a real round trip on macOS (and Windows under `cfg(windows)`) with
  8 small PNG frames (`crates/osmedia/tests/fixtures/frames/`, new) decoded back with `AVAsset` /
  the Media Foundation source reader: 8 frames, the right size, a sound track only when given.

**C13.3, Save as MP4 and Export as MP4.**
- New command `studio_export_mp4(output_id: String, path: String, with_settings: bool) -> String`
  in `src-tauri/src/studio/commands.rs`, next to `studio_export` (:276-289), with the same
  forbidden-folder check. It refuses a non-video output and a cloud video (cloud videos are
  already MP4 or are saved as they came). It opens the gallery file with C13.1's reader, writes the
  MP4 with C13.2's writer into `<gallery>/.partial/mp4-<random>/out.mp4`, then moves it to `path`
  (copy and delete across volumes). On any failure, or if the app quits, the temp folder is
  removed (the existing `.partial` clean-up removes leftovers at start). `with_settings` writes the
  same settings file `studio_export` writes. No frame is ever written to disk.
- The viewer: for a local video, **Save as MP4** next to Save as (`Viewer.tsx:382`), opening the
  save dialog with an `.mp4` filter. While it works the button shows "Making the MP4…"; the result
  shows the existing "saved to" line.
- The grid: **Export as MP4** in the Select bar when every selected tile is a local video. The
  Select bar acts on several tiles through `saveSeveral` (`src/store/studioResults.ts:240-254`:
  one folder picker, one copy per tile under its own file name, a failure does not stop the
  others, the first error is shown after). A new store action `exportSeveralMp4(outputIds)`,
  next to it, keeps the same rules: one folder picker (nothing happens when it is cancelled);
  then, one after another in the order ticked, `studioExportMp4(id, <folder>/<the tile's file
  name with .mp4 in place of its extension>, false)`; a failure does not stop the others; the
  first error is rethrown at the end and shown as today; it returns the folder for the "saved
  to" line. The button shows "Making MP4 2 of 3…" while it works.
- Error words below; next step "Save it as WebM instead, or try again."

**C13.4, big videos stream from disk (T4).**
- A custom scheme `harnessui-media` registered with
  `register_asynchronous_uri_scheme_protocol`, in `src-tauri/src/studio/media_scheme.rs` (new).
  URL: `harnessui-media://localhost/output/<output_id>` (on Windows the webview calls it
  `http://harnessui-media.localhost/output/<output_id>`).
- It serves only from the main webview (`ctx.webview_label() == crate::MAIN_WINDOW`, as
  `artifacts.rs:147` does), only ids that are outputs in the gallery (looked up in the store; the
  path comes from the row, never from the URL), only video mime types, with `Range` support (206
  with `Content-Range`; 416 for a bad range; a full 200 without `Range`), `Accept-Ranges: bytes`,
  `Content-Type` from the row, `Cache-Control: no-store`. Anything else: 400 for a malformed path
  (`..`, `/`, `%2f`, an empty or over-long id), 404 for an unknown id, 403 from another webview.
  At most 8 MiB per response chunk.
- `tauri.conf.json`'s CSP gains, in `media-src` only: `harnessui-media://localhost
  http://harnessui-media.localhost`. Nothing else in the CSP changes.
- The viewer uses the URL instead of `studio_output_bytes` for a video whose `sizeBytes` is over
  `SHOW_CAP` (local or cloud); smaller videos and all pictures keep the bytes path.

**C13.5, MP4 as the default (only if OD-38 = default; not built).** After a local video run
succeeds, the lane makes the MP4 from the WebM (C13.1 and C13.2) and keeps the MP4 as the run's
output (mime `video/mp4`), deleting the WebM; if the MP4 fails, the WebM is kept and the run card
says so. Older WebM results are unchanged. Settings → Studio gets no new switch; the default is
the owner's answer.

### 5.4 Words (block `// 0.5.0 (C13): MP4 videos.`)

```ts
export const STUDIO_MP4 = {
  saveAsMp4: "Save as MP4",
  exportAsMp4: "Export as MP4",
  making: "Making the MP4…",
  makingSeveral: (done: number, total: number) => `Making MP4 ${done + 1} of ${total}…`,
  hint: "MP4 plays on phones and in chat apps.",
  fileType: "MP4 video",
};
```
Rust (`errors.rs`, code `studio_mp4_failed`): "The MP4 couldn't be made on this computer. The WebM
is still in your gallery." Next step: "Save it as WebM instead, or try again." For a file the
reader refuses (`studio_not_studio_video`): "This video wasn't made by Studio on this computer, so
it can't be turned into an MP4." Next step: "Save it as it is."

### 5.5 Screens

- `h4` (`h4-viewer-save-as-mp4`): the viewer of a local video with Save as MP4.
- `g6` (`g6-grid-export-as-mp4`): the Select bar with two local videos ticked.
- C13.4 has no new screen (the preview harness has no custom scheme); its test is the Rust one.
- At 720x480 the viewer's action row already wraps; the new button joins it.

### 5.6 Tests

- `sd::video_read::tests::reads_every_frame_of_a_studio_webm` (fixture: frame count, size, first
  frame not blank).
- `sd::video_read::tests::reads_the_pcm_track` (always `synthetic_pcm_webm`; an LTX fixture, if
  recorded, gets its own test, `reads_a_real_ltx_sound_track`, in the same commit).
- `sd::video_read::tests::an_animated_webp_and_its_wav_read_the_same_way`.
- `sd::video_read::tests::refuses_what_studio_never_writes` (truncated file, oversize element,
  unknown-size cluster, a VP9 track, lacing) with no panic; and a fuzz-style loop over every
  truncation length of the fixture.
- `sd::video_read::tests::resampling_to_48k_keeps_the_length`.
- `osmedia::tests::h264_round_trip_has_every_frame` (macOS; Windows under `cfg(windows)`),
  `osmedia::tests::odd_sizes_are_refused`, `osmedia::tests::sound_only_when_given`.
- `studio::commands` (or `studio::local`) tests: `export_mp4_writes_the_file_and_leaves_no_temp`,
  `export_mp4_failure_leaves_no_temp`, `export_mp4_refuses_a_picture_and_a_cloud_video` (with the
  fake writer).
- `src/components/studio/Viewer.test.tsx`: `it("Save as MP4 is offered for a local video")`;
  `Grid.test.tsx`: `it("Export as MP4 shows when every ticked tile is a local video")`,
  `it("Export as MP4 makes one file per ticked video in the chosen folder")` (one folder picker;
  `studioExportMp4` once per tile, one after another, with `<folder>/<name>.mp4`), `it("one
  failing video does not stop the others")`.
- `src/lib/ipc.test.ts`, block "Studio commands of 0.5.0": `studioExportMp4` (C13.3).
- `studio::media_scheme::tests::range_requests_and_refusals`: 206 with the right bytes, 416, 404
  for an unknown id, 400 for `..` or a path, 403 from another webview; and a test that the CSP
  string holds the scheme only in `media-src`.

### 5.7 Decisions

- OD-38 (MP4 as the default, or an option): safe default, option. WebM stays what Studio makes
  and shows; Save as MP4 and Export as MP4 are offered. C13.5 waits for "default".

### 5.8 What this Mac cannot check, and the owner's steps

- The Windows encoder (C13.2w) runs only in CI's Windows job and on the PC. PC: make a Wan clip;
  Save as MP4; open it in Photos; send it to the phone; play it in WhatsApp. An LTX clip: the MP4
  has its sound.
- Mac: open the MP4 in QuickTime; AirDrop it to the iPhone (owner; a helper can check that
  `AVAsset` reads it back, not that a phone plays it).
- PC: a cloud video over 256 MiB plays and seeks.

### 5.9 Tasks and time

| Id | Tier | What | Depends on | Hours |
|---|---|---|---|---|
| C13.1 | T3 | WebM and WebP reader, fixtures (T4 read) | - | 5 |
| C13.2 | T3 | `osmedia` writer trait, fake, macOS H.264 and AAC | C11.3 | 5 |
| C13.2w | T3 | `osmedia` Windows writer | C13.2 | 5 |
| C13.3 | T2 | `studio_export_mp4`, Save as MP4, Export as MP4 | C13.1, C13.2, C9.5 | 2.5 |
| C13.4 | T4 | Big videos stream from disk (scheme and CSP) | C13.3 | 7 |
| C13.5 | T2 | MP4 as the default (only if OD-38 = default) | C13.3 | 2.5 |

Chain inside the item: C13.2 5 h, C13.3 2.5 h, C13.4 7 h = 14.5 h (C13.4 follows C13.3 because
both edit `Viewer.tsx`; the other branch, C13.2 then C13.2w, is 10 h). Item time 14.5 h x 1.2 =
17.4 h. Not skipped. C11.3 and C9.5 are outside the item and do not count; C13.5 is not built.

## 6. Places the kit is wrong about today's code

1. C7: the hidden-reason constants are short lowercase phrases (`gen_catalog.rs:700-707`); the
   kit's sentence for `NOT_AN_EDIT_MODEL` is rewritten in their style.
2. C7: the catalog's companion table has no LTX-2.3 audio VAE (`byVersion.ltxav`); C7.2 must pin
   it, or clips are silent.
3. C7: the LTX entry's parts carry two licences (LTX-2 Community and the Gemma terms); Gemma's
   `withUseRules` is stricter than LTX's `underRevenue` in the derived order
   (`gen_catalog.rs:233-246`), so a card that shows the strictest line may show Gemma's words, not
   the LTX revenue line the kit's done-when names. C7.1 checks which line the card shows and the
   done-when follows the existing rule.
4. F3: the overview says "Re-sign the catalog yourself; the key is yours" (`00-OVERVIEW.md:250`),
   F-owner.md says the release workflow signs it. This plan touches neither the sequence nor the
   signature; F3.4 raises the sequence once.
5. C8: tests have no canvas (`Viewer.test.tsx:921`), so the mask is rasterised and encoded in
   plain TypeScript, not with `OffscreenCanvas` and `ctx.filter`.
6. C8/C9 line numbers: `InputZone` is at `InputZones.tsx:44`, the viewer's Save as handler at
   `Viewer.tsx:382` (kit: :706), the upscaler refusal words at `words.ts:2661` (kit: :2635), the
   Top pick word at `words.ts:2979` (kit: :2953).
7. C9: an ESRGAN file is not refused as an upscaler today; only PiD is (`matching.rs:353`); ESRGAN
   is never detected (`detect.rs:29`).
8. C9: for video the engine writes previews as AVI (pinned `main.cpp:734-745`), so previews are
   for pictures only.
9. C9: the engine picks its own `proj` support by latent channels and version (pinned
   `diffusion_engine.cpp:2099-2170`), so `PROJ_PREVIEW_RECIPES` becomes `proj_preview_known` by
   version, mirroring that table.
10. C13: the numbered-frames route drops the sound (pinned `main.cpp:522-535`); the engine's WebM
    is intra-only VP8 with PCM sound (pinned `media_io.cpp:384-449, 1226-1281`). The MP4 is made
    from the WebM; no `%d` pattern, no "Also make an MP4" setting, no frames folder.
11. C13: `build_args` checks the joined output path for a pattern (`args.rs:670-675`), not
    `out_dir` first.
12. Every item: Studio's command wrappers live in `src/components/studio/api.ts` and its types in
    `src/components/studio/types.ts`; `src/lib/ipc.test.ts` has no Studio cases yet, so this plan
    opens a "Studio commands of 0.5.0" block there (1.2).
13. C7: "three Top picks" cannot show on one screen: an editing entry is a picture model to Get
    models (`local.rs:2078-2083`, `GetModels.tsx:87-89`), so its pick is the second pill on the
    Pictures tab.
14. C7: the generated webview fixture comes from the real catalog
    (`src-tauri/src/studio/commands.rs:2141`), and `GetModels.test.tsx:357-362`,
    `EmptyStates.test.tsx` and `local_cmd.rs:1758-1785` assert its exact lists; the kit's C7.2
    ("catalog entries, T1") also has to bring those to the new truth.
15. C9: the kit's `ModelKind::Upscaler` does not exist; the file kind is `FileKind`
    (`inspect.rs:44-64`) and the row label `FileLabel` (`sd/mod.rs:144-170`). A searched file is
    planned only when labelled `Works` (`setup_plan.rs:136`) and a finished download always writes
    `gen_models` (`downloads.rs:416`), so "found through search ... installed" needs its own
    download path; the LoRA path (`downloads.rs:94`, `loras.rs:281-690`) is the model for it.
16. C9: in `-M upscale` the engine exits 0 with the original picture when the upscaler fails
    (pinned `main.cpp:1016-1039`); the kit judged the run by its exit code.
17. C9: the engine writes the preview file in place (pinned `media_io.cpp:176-189`), and the lane
    sends progress only on a status change (`lane.rs:1184-1205`); the kit's "read it when it
    changes" needs a whole-file check and its own change mark.
18. C13: the kit's fixture model, Wan 2.1 T2V 1.3B, has no pinned diffusion file in the catalog
    (`catalog/models.json:1161-1195` is the family record); the pinned `wan22-ti2v-5b-fast-q6`
    is used.
19. C13: the Select bar exports through `saveSeveral` (`studioResults.ts:240-254`); the kit gave
    Export as MP4 only a visibility rule.

## 7. Risks and open questions

- **Memory on this Mac (C7.3).** A 20B picture model and LTX-2.3 22B with a 12B text encoder may
  not fit in 16 GB at any useful quantisation. Then the Mac numbers say "does not fit", the entry
  has `runsOnApple: false` (or a Mac tier the PC numbers set), and the PC decides. The run needs the
  machine to itself.
- **Disk (C7.3, C9.0, C13.1).** About 50 GB for C7.3. The lanes eat disk quickly; each download
  task checks first and stops if the margin is not there.
- **`.wav` sidecar as an output.** `outputs()` counts any `<stem>.<ext>` (`run.rs:447-466`), so a
  sound model run with the WebP quirk on a Mac would count `<stem>.wav` as a second output. No
  catalog entry uses the quirk today; C13.1 notes it, and the fix (only the format's extension
  counts) is a one-line follow-up if a WebP-quirk sound model is ever added.
- **The WebM reader parses a file any program could replace.** Hence the caps, the refusals, the
  truncation loop and the T4 read.
- **AAC on Windows** takes 44.1 or 48 kHz only; the reader resamples to 48 kHz first.
- **`osmedia` timing.** C13.2 cannot start before C11.3 (Voice area) creates the crate. The Voice
  plan now defines it with exactly this id (`.cache/added/make-and-voice.json`: built now, no
  dependencies, 3 h), so C13.2 starts about 3 h in. If the fold renames or holds C11.3, C13.2's
  `depends_on` follows it, and C13.2, C13.2w, C13.3, C13.4 and C13.5 wait with it (C13.4 follows
  C13.3); C13.1 does not.
- **C9.4, the widest Studio task.** A new `FileKind` and `FileLabel` variant touches every
  exhaustive match (about ten files, listed in the task). The arms are mechanical, but if the
  builder finds more than the list, the remedy is to split the TypeScript half off, not to widen
  the estimate silently.
- **No way to remove an ESRGAN file set up by hand before 0.5.0 other than deleting the model**:
  it stays an untested picture model (4.4). Rare, and said in the CHANGELOG.
- **The 10% preview cost** is measured on this Mac by C9.0; the PC figure is the owner's. If the
  PC is slower than the rule allows, the default flips to off in a one-line change.
- **OD-19 and the release.** The two catalog entries are on the release branch in one commit,
  C7.2, built late so it is easy to drop. The release job signs `catalog/models.json` as
  committed (README.md:222, ARCHITECTURE.md:1073), and the app compiles the catalog in, so
  tagging the release ships both entries signed by the updater key. F-owner.md's safe default is
  "write the entries on the branch; do not ask to sign them until chosen", so the owner answers
  OD-19 or drops the C7.2 commit before tagging. If he picks other models, C7.2 is redone. The
  sequence stays F3.4's, which is the owner's.

## 8. Owner questions

None new. The decisions touched are OD-18, OD-19, OD-20, OD-21 and OD-38; each runs on its safe
default, and the release PR lists them. OD-19 must be answered (or the C7.2 commit dropped)
before the release is tagged.

## 9. Fold notes for the main session (files other areas edit too)

Studio tasks are chained among themselves (1.2). These files are also edited by tasks of other
area plans that are built now; the main session folds in this order, and each Studio lane
rebases on `claude/0.5.0` just before its review:

- `src-tauri/src/studio/import.rs`, `setup_plan.rs`, `errors.rs`: engine D9.2a first, then C9.4,
  C9.4i (import.rs, setup_plan.rs), C9.1, C9.4b, C13.3 (errors.rs). network-safety E6.2b also
  edits `import.rs`, `downloads.rs`, `local_cmd.rs` and `loras.rs`: fold it before C7.1 and C9.4.
- `src-tauri/src/downloads.rs`: engine D1.4b, backup-undo C2.5d and network-safety E6.2b before
  C9.4 and C9.4s.
- `src-tauri/src/dto.rs`: engine D1.1, D1.4b, D1.4c, D3.2a, D5.2a, D5.3a, projects-prompts B13.3
  and C3.3b, automation C15.2a, C17.1a and C18.3 add fields too. Each Studio task adds only its
  own field (C7.1 `edits` on `LocalEntryDto`, C9.1 `preview_version` on `LocalRunDto`); any order,
  conflicts are neighbouring additions.
- `src-tauri/src/studio/local_cmd.rs`, `GetModels.tsx`, `ModelCard.tsx`: screens B17.1, B17.2 and
  B19.2b before C7.1 (then C9.4, C9.7, C7.2 in Studio's own order).
- `src/components/studio/Viewer.tsx`: screens B20.1 before C9.5.
- `crates/runtime/Cargo.toml` and `Cargo.lock`: engine D7.1 and D7.2 and network-safety E6.1
  before C13.1.
- `crates/store/src/schema.rs` and `lib.rs`: A1.1 first; C9.4a takes the next free step at the
  end of `MIGRATIONS` when it is folded (many areas add steps; never a number in advance).
- `src-tauri/tauri.conf.json`: E1.1 (in `tasks-all.json`) before C13.4, whose CSP change touches
  only `media-src`.
- `crates/osmedia/` (`lib.rs`, `Cargo.toml`): created by Voice C11.3 (built now) and extended by
  Voice C11.3-memos and C11.6 (both wait on the owner) in `macos.rs` and `windows.rs`; C13.2 and
  C13.2w add their own `mp4.rs`, `mac_mp4.rs` and `win_mp4.rs` and only append to `lib.rs` and
  `Cargo.toml`. C11.3 is folded before C13.2; the waiting Voice tasks rebase on Studio's.
- `SECURITY.md` and `e2e/preview/README.md`: many areas append; Studio's own order is in 1.2.
- `e2e/preview/mock/data.ts`: many areas append; C7.1 adds two made-up entries and C7.2 removes
  them.
- Waiting tasks of other areas that will collide when they start: engine D4.3b and D4.4
  (`args.rs`, `local.rs`, `prefs.rs`; D4 keeps Studio's model loaded), D9.4-D9.9 (`inspect.rs`,
  `candidates.rs`, `errors.rs`), connect-later CN3.1, CN3.4, CN3.7, connect-p1 CN1.8b. They
  rebase on whatever Studio tasks have landed.
- `docs/dev/0.5.0/plan.md:21` says "No schema step in 0.5.0"; C9.4a (and other areas' steps)
  make that false. Change the line when the plans are folded.
