# Real backend answers

What the app's backend really returned for a few public Hugging Face repositories, captured
for the blank-window bug of 0.2.0 (Get models: opening a model with more than one model type
left the whole window blank). Each folder is one repository, named `owner__name`:

- `repo.json`: the answer to `studio_local_repo` (files, verdicts, plans, licences).
- `plan.json`: `{ file, plan }`, the answer to `studio_setup_plan` for the first file choice.
- `card.json`: the repository's search hit, where it is not in `search.json`.

`search.json` is the answer to `studio_local_search` for "qwen image uncensored".

0.3.0 changed what the backend answers for a repository, and these captures were brought up to
it by hand, by its rules (`src-tauri/src/studio/apart.rs`, `card.rs`), not captured again: each
file choice has its `name`, each choice and listed file what tells it from another of its name
(`apart`), and each `summary` is the card's first paragraph in plain words. The summary of
`chatrlabs__Qwen-Image-2.1-Uncensored-Omni-Quantized` is `null`: the capture held only the
card's first lines, a row of badges, which the backend now passes over.

They hold public repository data only: no account, token, path or computer of anyone's. The
tests (`GetModelsBlank.test.tsx`) and the preview harness's `?real=1` flag
(`e2e/preview/README.md`) read them. Keep each file small (under 200 KB).
