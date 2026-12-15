import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import tseslint from "typescript-eslint";

// Model and tool output is rendered as text and React elements, never as an HTML string
// (ARCHITECTURE.md 13.5). These ban the HTML-string sinks.
const htmlSinks = [
  { property: "innerHTML", message: "Never assign HTML strings; render React elements." },
  { property: "outerHTML", message: "Never assign HTML strings; render React elements." },
  { property: "insertAdjacentHTML", message: "Never insert HTML strings." },
  { property: "srcdoc", message: "Never assign HTML strings; render React elements." },
];

// In the app tauri-plugin-dialog replaces window.confirm with an async function and
// window.alert with one that does not block: `if (window.confirm(...))` is always true there.
const useConfirmBox = "Use confirmBox from src/lib/confirm.ts: in the app window.confirm does not wait.";
const noWindowConfirm = { object: "window", property: "confirm", message: useConfirmBox };
const noWindowAlert = { object: "window", property: "alert", message: useConfirmBox };

export default tseslint.config(
  {
    // docs/dev/0.2.0/before-harness is the 0.1.2 preview harness, kept as it was: it runs
    // against a 0.1.2 checkout, not this tree.
    ignores: ["dist", "src-tauri", "crates", "target", "node_modules", ".cache", ".superpowers", "docs/dev/0.2.0/before-harness"],
  },
  {
    // The preview harness's scripts run in Node (e2e/preview/README.md).
    files: ["e2e/preview/**/*.mjs"],
    languageOptions: { globals: globals.node },
  },
  {
    extends: [js.configs.recommended, ...tseslint.configs.recommended],
    files: ["**/*.{ts,tsx}"],
    languageOptions: { ecmaVersion: 2022, globals: globals.browser },
    plugins: { "react-hooks": reactHooks },
    rules: {
      ...reactHooks.configs.recommended.rules,
      "no-restricted-properties": ["error", ...htmlSinks, noWindowConfirm, noWindowAlert],
      "no-restricted-globals": [
        "error",
        { name: "confirm", message: useConfirmBox },
        { name: "alert", message: useConfirmBox },
      ],
      "no-restricted-syntax": [
        "error",
        {
          selector: "JSXAttribute[name.name='dangerouslySetInnerHTML']",
          message: "dangerouslySetInnerHTML is banned: model output must never become HTML.",
        },
      ],
      "no-eval": "error",
      "no-implied-eval": "error",
      "no-new-func": "error",
    },
  },
  {
    // The one file that may call window.confirm: confirmBox waits for the answer.
    files: ["src/lib/confirm.ts"],
    rules: { "no-restricted-properties": ["error", ...htmlSinks, noWindowAlert] },
  },
);
