# D6: Long chats — timing notes

Measurements for long-chat loading, incremental step updates (D6.2), and whether a virtual list (D6.3) is needed.

## Store timing (`crates/store` — `chats::tests::long_chat_timing`)

Command:

```bash
cargo test -p store -- chats::tests::long_chat_timing --ignored --nocapture
```

Dataset: 1,000 messages on the active path with tool calls/results and 20 side branches.

| Machine / notes | `N+1` siblings (`get_chat` before D6.2) | Bulk `siblings_on_path` (`get_chat` after D6.2) | Incremental `messages_after_on_path` |
| --- | --- | --- | --- |
| Linux CI VM (dev build, unoptimised) | 138.22 ms | 26.92 ms | 17.82 ms |
| Owner PC (Windows, RX 9070 XT) | _pending owner run_ | _pending owner run_ | _pending owner run_ |
| Owner Mac (M5) | _pending owner run_ | _pending owner run_ | _pending owner run_ |

## Preview streaming & scroll timing (`e2e/preview/longchat.mjs`)

Command:

```bash
npm run preview:serve
node e2e/preview/longchat.mjs
```

Dataset: `/?longchat=1000` (1,000 seeded messages + 300 saved tool steps streamed in one reply).

| Machine / notes | Initial load | 300-step turn | `get_chat` during turn | `get_messages_after` during turn | Long tasks (> 50 ms) | Max scroll frame |
| --- | --- | --- | --- | --- | --- | --- |
| Owner PC (Windows) | _pending owner run_ | _pending owner run_ | _expected: 2 (start + end)_ | _expected: ~300_ | _pending owner run_ | _pending owner run_ |
| Owner Mac (M5) | _pending owner run_ | _pending owner run_ | _expected: 2 (start + end)_ | _expected: ~300_ | _pending owner run_ | _pending owner run_ |

## D6.3 virtual list decision

**Not needed.**

1. `ChatView` already caps the initial rendered DOM to the most recent `RECENT_MESSAGES = 80` messages (`src/components/ChatView.tsx`), loading earlier messages only on explicit request, so a 1,000-message chat renders ~80 rows rather than 1,000.
2. With D6.2 in place:
   - `get_chat` loads all siblings in one query (`siblings_on_path`, 5.1× faster in `long_chat_timing`).
   - `messageSaved` calls `get_messages_after` instead of reloading the whole chat, keeping per-step work proportional to the 1–2 newly saved messages rather than total chat length.
   - Streamed `content` and `reasoning` deltas are coalesced per chat and applied once per animation frame (`requestAnimationFrame`).
3. Revisit D6.3 only if owner runs of `node e2e/preview/longchat.mjs` show dropped scroll frames after expanding earlier messages.
