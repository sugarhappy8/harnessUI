# C23.1: Choosing a model's chat format under `--jinja`

This note records the compatibility check for `--chat-template <name>` against the pinned `llama.cpp` build (`b12977`, documented in `crates/runtime/tests/fixtures/llama_server_help.txt`).

## Behaviour of `--jinja` + `--chat-template`

`llama-server` always launches with `--jinja` in harnessUI so structured tool calling works (`crates/runtime/src/llama/launch.rs`).

From `llama-server --help`:

```text
--chat-template JINJA_TEMPLATE
    set custom jinja chat template (default: template taken from model's metadata)
    only commonly used templates are accepted (unless --jinja is set before this flag):
    list of built-in templates:
    bailing, bailing-think, bailing2, chatglm3, chatglm4, chatml, ...
```

In `llama.cpp`'s template loader (`common/chat.cpp`, `common_chat_templates_init`), when `--jinja` is active and `--chat-template <name>` is passed:

| Built-in name | Expands as Jinja template under `--jinja`? | Included in `BUILTIN_TEMPLATES`? | Notes |
|---|---|---|---|
| `chatml` | Yes | **Yes** | `chatml` is resolved by `llama.cpp` to its built-in ChatML Jinja template (`CHATML_TEMPLATE`) before fallback literal parsing, producing valid `<\|im_start\|>`/`<\|im_end\|>` turns. |
| `llama3`, `gemma`, `mistral-v3`, `phi3`, `phi4`, `vicuna`, `zephyr`, and other non-Jinja built-ins | No — treated as literal template text or non-Jinja legacy format under `--jinja` | **No** | Passing these names after `--jinja` risks rendering prompts as bare literal words or breaking tool-call formatting. Left out by the safe default in `projects-prompts.md` §6. |

## Final list

```rust
pub const BUILTIN_TEMPLATES: &[&str] = &["chatml"];
```

- `--jinja` stays enabled on every launch.
- `--chat-template-file` is never emitted.
- Unknown stored format names fall back to **Automatic** with a warning log (never naming a model path), and `set_model_load_settings` refuses unknown names.
- `crates/runtime/src/llama/chat_formats.rs::tests::the_list_matches_the_pinned_help` asserts every entry of `BUILTIN_TEMPLATES` remains present in `llama_server_help.txt` across engine bumps.
