# harnessUI 1.1.0 - plan

Baseline: `v1.0.0` (`fee224e`). Theme: find it, file it away, and see how it went.

1.1.0 finishes the roadmap that was left open while 1.0.0 was made. Every item was checked against
the code of `v1.0.0` first; section 3 lists what turned out to be there already.

No schema step, no new dependency, no new network contact, no change to what agents may do.

## 1. Tasks

Two lanes. A works on Rust and the chat list; B works on screens only. Tasks of one lane go in order.

| Id | Lane | What | Tier | Waits on |
|---|---|---|---|---|
| V1 | A | Store and commands: archive a chat, search by several words, usage totals | T3 | |
| V2 | A | Archive in the chat list and the chat's More menu | T2 | V1 |
| V3 | A | Usage and speed card in Settings, Diagnostics | T2 | V1 |
| V4 | A | Command palette: search every chat, act on the open chat, start a persona | T2 | V2, V6 |
| V5 | B | Model picker: Enter picks, Unload in the row | T2 | |
| V6 | B | Saved prompts: ask before deleting; personas load their model and are in the "+" menu | T2 | |
| V7 | B | Compare shows the reasoning; Esc closes the panel, not the reply | T1 | |
| V8 | B | Remix: rename, roles, clear, unsaved visual bible; cancel an engine download | T2 | |
| V9 | A | Version, CHANGELOG, docs, code index | T1/T2 | all |

## 2. Design

### V1. Store and commands
- **Several words.** A search is split on white space. A chat is found when its title holds every
  word, or when one of its messages does; upper and lower case are the same. Words of 3 or more
  characters use the FTS5 trigram index, each quoted as a phrase and joined with `AND`; shorter
  ones are checked with `contains_ci` on the messages the index found, or by a scan when every
  word is short. What is typed is never read as FTS syntax: the test with `dough" OR "x` stays
  as it is. The snippet is around the whole text searched for when the message has it, else
  around the first of the words that is in it.
- **Archive.** `ListChats` gets `only_archived: bool` (default false), which wins over
  `include_archived`. The column `chats.archived` is there since the first schema.
  - `set_chat_archived(chat_id, archived)`, main window only. It does not change `updated_at`, the
    pin or the project.
  - `list_chats` gets `archived: Option<bool>`: `true` lists archived chats only, with and
    without a search, inside a project too. Left out, all is as before.
  - `count_chats` gets the same option. `ChatSummaryDto` and `ChatDto` get `archived`.
- **Usage.** `chat_usage_stats(since_days: Option<u32>)`, main window only, reads the columns
  `messages` already has. It answers totals (replies, prompt tokens, completion tokens, thinking
  time) and one row per `model_ref`: the same, the time it was last used, and its speed. The speed
  is weighted: the tokens of the replies that have a speed, over the time those tokens took
  (`sum(tokens) / sum(tokens / speed)`), so one short reply does not outweigh a long one. Rows with
  nothing recorded count as replies and add nothing else. Archived chats count.
- Nothing here writes a new column or table.

### V2. Archive in the chat list
- A chat row's actions and the chat's More menu get **Archive** (or **Unarchive**). No question is
  asked: it is undone the same way.
- An **Archived** switch by the search box shows archived chats only, as one flat list, and
  search looks there. It is off at each start, and is offered only while there are archived chats
  or it is on.
- Archiving the chat that is open leaves it open. The focus goes to the next row, never to the page.
- A chat that is answering can be archived; the reply goes on.

### V3. Usage and speed
- A card in Settings, Diagnostics: 7 days, 30 days, All time; the totals; a table by model with
  replies, tokens and tokens per second. It says that the numbers are counted on this computer and
  stay there. With nothing recorded it says so. The table scrolls inside the card at 720x480.

### V4. Command palette
- With 2 or more characters typed, the palette asks `list_chats` for up to 20 chats, 200 ms after
  the last key. A late answer to an older search is dropped. Results replace the recent chats and
  show their snippet. A failed search leaves the title matches and says so in one line.
- While a chat is shown: Export, Repeat on a schedule, Branch to a new chat (from the last finished
  reply), Archive or Unarchive.
- Personas are a group of their own and start a new chat the way the "/" list does.

### V5. Model picker
- Enter in the filter picks the first model shown that can be opened. With no match it opens Browse
  with the text typed. An Enter that ends an input method's word does nothing.
- The loaded local model's row has **Unload**, which goes through `unloadModel` in
  `src/store/modelChange.ts`, so it asks first when the model is in use. It is reached by keyboard.

### V6. Saved prompts and personas
- Delete asks first with the app's `ConfirmDialog`, names the prompt, and gives the focus back.
- Starting a persona moves to one function outside `Composer.tsx`, which V4 uses too. When the
  persona names a local model that is not loaded, the model is loaded through `pickModel`, which
  asks before it takes a model that is in use.
- The "+" menu lists personas.

### V7. Compare and the panel
- A column of Compare answers shows the model's reasoning, folded, with the part the chat uses.
  While the names are hidden nothing in it says which model it is.
- Esc with the focus in the panel closes the panel and does not stop the reply. An Esc that a menu
  or a field in the panel already used does neither.

### V8. Remix and the Studio engine
- The Ingredients Bin renames an ingredient in place and changes its role; Clear takes every
  ingredient out of the next shot. `@Name` in a prompt follows what the store does today.
- The project is renamed in place.
- A visual bible with changes that are not saved is not lost without a word: another project, a new
  one, or closing the panel asks to save, discard or stay.
- `EngineLine` shows Cancel while the engine downloads, not while it unpacks. A cancelled download
  is not shown as an error.

## 3. On the roadmap, and already in 1.0.0

Search inside a project; personas with tools only or with no tools; the fit cache cleared by Model
settings; the hover that took the focus in the model picker; two rename boxes for a pinned chat and
the focus in projects; the "/" and "@" lists' scrolling; a send that stayed queued after an idle
unload; the Models dialog's search seed; Compare's models that cannot open, hidden order and Stop;
Export's double press; the panel's arrow keys; Connect's one node start, one dial per computer, free
port and saved-before-changed permissions.

## 4. Limits known before the start
- A branched chat copies its messages with their numbers, so Usage counts those replies twice.
- Built and tested on Apple silicon macOS. Windows relies on CI and the owner's checks.
