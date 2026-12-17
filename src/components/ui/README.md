# Shared UI controls (`src/components/ui`)

Every control in the app uses this single set of Radix-based components rather than raw browser
`<select>`, `<input type="checkbox">`, or `<input type="radio">` elements, and every interactive
tooltip uses `<Tip>` so keyboard users see hints on focus too.

## Control rule

- **Switch (`SwitchField`)** — turning one option on or off.
- **Chips (`ChipGroup`)** — 2 to 5 short, mutually exclusive choices (for example Theme, Text size,
  Steps per turn, Show).
- **Drop-down (`SelectField`)** — more than 5 choices, or choices with long names (for example
  servers, languages, context sizes). Supports optional section headings via `groups`.
- **Radios (`RadioField`)** — 2 to 4 mutually exclusive choices only when each choice needs a
  sentence of explanation (for example starting approval mode, where voice runs, Studio graphics
  policy).
- **Checkboxes (`CheckboxField`)** — selecting items inside a list (for example MCP tools, skills,
  tools panel toggles, Studio confirm checkboxes).
- **Menus (`MenuButton`, `MenuItem`, `MenuRadio`, `MenuSub`)** — action or choice menus.
- **Tooltips (`Tip`)** — icon-only buttons carry `<Tip>` with the same words as `aria-label`.
  Controls that already display their words do not carry a `title` attribute. A non-interactive
  cut-off name may keep `title` only with an inline `// title: shows the whole cut-off name`
  comment on the same line.

## Guard test

`src/components/ui/controls.guard.test.ts` scans all non-test `.tsx` files under `src/` and fails
on raw `<select`, `type="checkbox"`, `type="radio"`, or unmarked `title=` attributes.
