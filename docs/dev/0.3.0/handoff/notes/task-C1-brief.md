### Task C1: A startup animation

**Files:**
- Modify: `index.html`. Optionally one line in `src/main.tsx` (its line 1, `import "./lib/freeze";`, must stay line 1). Tests: the Rust test that reads `index.html` (in `src-tauri/src/commands.rs`) allows exactly one `<script`; add a vitest or Rust test that pins what the splash promises.

**Required behaviour:**
1. From the first paint until the app has drawn, the window shows the brand mark (the gradient rounded square with the two overlapping rounded rectangles of `src/components/Brand.tsx`, drawn as static inline SVG in `index.html`), centred, about 56 px, on the page colour. The mark rises in and a soft glow breathes behind it (opacity and transform only, about 1.6 s a cycle). The app's name is not written in the page: it lives in one place (`productName`), which static HTML cannot read.
2. It is a sibling of `#root` (`<div id="splash" aria-hidden="true">`), styled by an inline `<style>` in `<head>` that carries its own colours as fallbacks (`var(--bg, #fbfbfd)`, dark values under `@media (prefers-color-scheme: dark)`), because the stylesheet may not be loaded yet.
3. It goes away without script: `#root:not(:empty) ~ #splash` fades out over 200 ms and takes no clicks (`pointer-events: none`), then is not shown (`visibility: hidden` after the fade).
4. `@media (prefers-reduced-motion: reduce)`: the mark is shown still, and it disappears without a fade.
5. No second `<script>`, no change to the CSP, no remote font or picture, no `innerHTML`.

- [ ] **Step 1: the failing test.** A test reads `index.html` and asserts: one `<script`; a `#splash` element that is a sibling after `#root`; the inline style has the `#root:not(:empty) ~ #splash` rule, a `prefers-reduced-motion` block and a `prefers-color-scheme: dark` block; no `http` address in the file.
- [ ] **Step 2: the code.**
- [ ] **Step 3: see it.** Build the page (`npm run build`), open `dist/index.html` in Chromium with scripts blocked (Playwright `javaScriptEnabled: false`) to shoot the splash in light and dark, and with scripts on to confirm it is gone once the app draws. Look at the pictures.
- [ ] **Step 4: checks and commit.** Webview checks, and `cargo test -p app --lib index_html` only if you are in the main checkout (otherwise say in your report that the Rust test still has to run).

