# Task V1 report: Voice text and WAV code

**Status:** DONE_WITH_CONCERNS
**Checkout:** `/home/user/hu-r2`, branch `wt/r2`, base `8cd02e7`

## Commits

| SHA | Subject |
| --- | --- |
| `42c80c8` | Add the voice crate with the text splitter, so a clip's text is cut into sentence pieces and "Name:" lines get their voices before anything is spoken |
| `c4186b1` | Add the WAV reader, joiner and writer to the voice crate, so the engine's pieces become one clip file that carries the AI label |

Both were made with explicit paths and end with the two trailer lines. Each builds and passes its tests by itself. Nothing was amended, rebased or pushed. The working tree is clean.

## What I implemented

A new crate `voice` (`crates/voice`), set up like `crates/usage` (workspace version, edition, lints, `[lib]`, a description), with **no dependency**. It is a workspace member and is listed in `[workspace.dependencies]` as `voice = { path = "crates/voice" }`. `Cargo.lock` gained one four-line entry, written by cargo.

The public interface is the brief's, verbatim:

- `voice::text`: `MAX_PIECE_CHARS` (300), `Piece { text, voice, ends_paragraph }`, `Split { pieces, unknown_names }`, `split(text, names)`.
- `voice::wav`: `SOFTWARE`, `AI_COMMENT`, `SENTENCE_GAP` (0.25), `PARAGRAPH_GAP` (0.6), `Pcm { rate, samples }`, `WavError { NotWav, Unsupported(&'static str), Truncated }`, `parse`, `write`, `label`, `silence`, `join`.

Extras that later tasks can rely on: `Piece`, `Split` and `Pcm` derive `Debug, Clone, PartialEq, Eq` (`Split` also `Default`); `WavError` is `Copy` and implements `Display` and `std::error::Error`. Its texts are "the sound is not a WAV file", "the sound cannot be used: {what}" and "the WAV file is cut short".

### `split`, as built

- A sentence ends at `.`, `!`, `?`, `…` followed by whitespace or the end, and at every line break (`\n` and `\r\n`). Short sentences are not merged.
- An empty (or whitespace-only) line sets `ends_paragraph` on the piece before it.
- A sentence over 300 `char`s is cut after its last comma or semicolon that fits, else at its last whitespace that fits, else at the limit. A piece can be exactly 300 characters.
- A line that starts with a voice name and a colon is spoken in that voice without the name, to the end of that line only. The match ignores case (Unicode lowercase, not only ASCII).
- `unknown_names`: the brief's shape, deduplicated without regard to case, in order of first appearance, and empty unless the text has a voice name.
- Whitespace-only text gives `Split::default()`.

### `wav`, as built

- `parse` walks the RIFF chunks, steps over any chunk that is not `fmt ` or `data` (with its padding byte), reads 16-bit PCM in one channel or two (averaged with `i16::midpoint`), and reads a `data` size of `0xFFFFFFFF` to the end of the file. The RIFF size is not relied on. Half a sample (or half a pair) at the end is dropped.
- `write` gives `RIFF/WAVE`, `fmt ` (the same 16 bytes the engine writes), `LIST/INFO` with `ISFT` then `ICMT` (each zero-ended), then `data`. Chunks are padded to an even length.
- `label` reads `(ISFT, ICMT)` from the first `INFO` list, wherever it is in the file.
- `join` puts `SENTENCE_GAP` or `PARAGRAPH_GAP` of zeros between pieces and none after the last one.

## Choices I made (the brief left these open)

1. **`ends_paragraph` is literal.** It is true only when an empty line follows the piece. The last piece of a text is false unless the text ends with an empty line. `join` adds nothing after the last piece, so this does not change any clip.
2. **A piece with no letter and no digit is left out** (`***`, `...`, `—`, an emoji alone). There is nothing to say, and I could find no record of what the engine does with such input. See concern 3.
3. **A comma or semicolon is a place to cut only when whitespace follows it**, so a long sentence is never cut inside `1,000,000`.
4. **Other writing systems.** The Arabic question mark `؟` and the Hindi full stop `।` end a sentence like `.` does. `。`, `！`, `？` end a sentence with no whitespace after them, because Chinese and Japanese write none; a mark or closing quote right after one stays with its sentence. `，`, `、`, `；` and the Arabic comma and semicolon are places to cut. A full-width colon `：` works after a name. Without this, Chinese or Japanese text would be cut every 300 characters in mid-word, and Qwen3-TTS lists both languages.
5. **Whitespace may come before the colon** (`Mira : Bonjour`, as French is written).
6. **An unknown name needs whitespace after its colon** (`Bob: words`), so `https://…`, `C:\…` and `10:30` are not names. A full-width colon needs none. The name must also be in the line's first sentence, so `It is late. Carl: go home.` gives no unknown name.
7. **`WavError` for joining.** Mixed rates are `Unsupported("the pieces have different sample rates")`. No pieces at all is `Unsupported("there are no pieces")`, since there is no rate to give back.
8. **`parse` refuses a sample rate of zero, and a `fmt ` format other than plain PCM** (float, compressed, and `WAVE_FORMAT_EXTENSIBLE`), all as `Unsupported`. Data before `fmt `, or a `fmt ` chunk under 16 bytes, is `NotWav`. A file with no `data` chunk is `Truncated`.
9. **`write` never fails.** Sound too long for 32-bit sizes (4 GB) gets the size `0xFFFFFFFF`, which `parse` reads to the end.
10. **`silence` rounds to the nearest sample** and gives none for a time that is zero, negative or not a number.

## TDD evidence

**Red.** With the types in place and every function a stub (`split` returned `Split::default()`, `parse` returned `Err(NotWav)`, and so on):

```
$ cargo test -p voice
test result: FAILED. 2 passed; 44 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

The two that passed are the ones a stub satisfies by accident: `whitespace_only_text_gives_no_pieces` and `what_is_not_a_wav_file_is_refused`. Four of the failures, for their stated reason:

```
---- text::tests::the_plans_example ----
assertion `left == right` failed
  left: []
 right: [Piece { text: "Hi.", voice: None, ends_paragraph: false }, Piece { text: "Where were you?", voice: Some(0), ends_paragraph: false }, Piece { text: "Bob: Here.", voice: None, ends_paragraph: false }]
---- wav::tests::parse_reads_a_clip_from_the_engine ----
  left: Err(NotWav)
 right: Ok(Pcm { rate: 32000, samples: [31, -17, 31, -17, 32, -17, 31, -17] })
---- wav::tests::a_written_file_carries_the_ai_label ----
  left: None
 right: Some(("harnessUI", "Made with an AI voice"))
---- wav::tests::join_puts_silence_between_pieces ----
called `Result::unwrap()` on an `Err` value: Truncated
```

**Green.** After the code:

```
$ cargo test -p voice
running 46 tests
test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
```

27 tests are in `text`, 19 in `wav`. The output has no warnings.

**Do the tests bite?** I broke the code on purpose in 43 small ways (swapped the comma and space preference, dropped the padding byte, ignored `0xFFFFFFFF`, added silence after the last piece, and so on) and ran the tests each time. Of the first 31, the tests caught 29. For the two they missed I added a case each (a wide comma right past the limit; rounding in `silence`). Those two and 12 more were then all caught, one of them by making the tests hang. The files were restored from a copy each time and compared byte for byte before the commits.

**Real files.** The brief asks for fixtures built in the test, and the committed tests do that: `ENGINE_WAV` is the engine's own 44-byte Soprano header and first eight samples. I also ran `parse` once, with a throwaway test I did not commit, over the 76 real WAV files in the scratchpad's `v3/engine` folder (9 there, 67 in `clone/`). All 72 good ones parsed to exactly the length of their sound, including `clone/A_stream.wav` (a real streamed answer whose RIFF and `data` sizes are both `0xFFFFFFFF`) and two 44.1 kHz stereo files. The four deliberately bad ones gave `NotWav` or `Truncated`. Each good one also round-tripped through `write` with its label.

## Final results of every check

| Check | Result |
| --- | --- |
| `cargo test -p voice` | 46 passed, 0 failed |
| `cargo clippy -p voice --all-targets -- -D warnings` | clean |
| `cargo fmt --all --check` | clean |
| `cargo metadata --locked --format-version 1 > /dev/null` | exit 0 |
| `RUSTDOCFLAGS="-D warnings" cargo doc -p voice --no-deps` (extra) | clean |
| `python3 -I scripts/docs_test.py` (extra; no doc changed) | 84 tests OK |

I did not build or test `app` or the whole workspace.

## Files changed

- `Cargo.toml`: one member line and one workspace dependency line.
- `Cargo.lock`: the `voice` package entry, by cargo.
- `crates/voice/Cargo.toml`, `crates/voice/src/lib.rs`, `crates/voice/src/text.rs`, `crates/voice/src/wav.rs`: new.

## Self-review findings (all fixed before the last commit)

- Clippy flagged one needless `clone` in a test.
- rustdoc could not tell the function `write` from the macro `write!` in two doc links; they are now `` [`write()`] ``.
- Two private helpers in `wav.rs` had names that read badly beside their neighbours (`text`, `size`); they are `info_text` and `size32`.
- The two gaps in the tests named above.

## Concerns

1. **The brief's example contradicts its own rule, and I followed the example.** The rule (and design 6.5) says a *line* that starts with a name is spoken in that voice. The example `split("Hi. Mira: Where were you?\nBob: Here.", &["Mira"])` wants the second piece in Mira's voice, but `Mira:` is not at the start of its line. I made the example pass verbatim: a name is found at the start of a line **or at the start of a later sentence of that line**, and nowhere else (`I told Mira: go home.` stays plain text). If you meant line starts only, it is a three-line change in `speak_line` in `text.rs` (move the `named` call out of the loop), plus the tests `the_plans_example` and `a_name_opens_a_line_or_a_sentence_and_nothing_else`. Please decide.
2. **Abbreviations end a sentence.** Under the stated rule, `Dr. Smith went home at 5 p.m. He left.` becomes `Dr.` / `Smith went home at 5 p.m.` / `He left.`, so there is a 0.25 second gap after "Dr.". I kept to the rule and said so in the module's notes. A short list of titles, or "no sentence end after a single letter", would fix the common cases; that is a call for you.
3. **`split` can give no pieces for text that is not empty** (text with no letter or digit, such as `...`). Task V7's "text not empty" check should treat "no pieces" as nothing to say. If it does not, `join(&[])` returns an error rather than panicking.
4. **Unknown names follow the brief's shape, which has false alarms.** `Chapter 1: The Start`, `Note to self: buy milk` and `Time: 10:30` are each listed as an unknown name, but only in a text that also uses a real voice name. The card would then say "No voice called 'Chapter 1'".
5. **`Mira:` alone on a line does not carry to the next line.** That is the rule as written ("until the end of that line only"), but people who write scripts with the name on its own line will get the selected voice.
6. **Docs.** `README.md`'s table of crates and `ARCHITECTURE.md`'s crate list do not mention `crates/voice`. Both are outside this task's files.
7. **Not handled, on purpose:** a lone `\r` as a line break, a byte-order mark before a name, and a cut inside a combined character when a single word is over 300 characters. `parse` does not cap the sample rate.

---

# Fix round 1

**Status:** DONE_WITH_CONCERNS
**Commit range:** `c4186b1..ab484af` (four commits on `wt/r2`, not pushed, explicit paths, two trailers each)

| SHA | Item | Subject |
| --- | --- | --- |
| `6080c48` | A | Match a voice name only at the start of a line, so a name after a sentence on the same line is spoken as written |
| `25f22fa` | B | Keep abbreviations and initials inside their sentence, so "Dr. Smith" and "J. K. Rowling" are no longer cut after the full stop |
| `ee5d61c` | C | List at most fifty unknown names and remember them in a set, so a text with thousands of "word: words" lines is cut in a moment instead of minutes |
| `ab484af` | D | Cap silence at a minute, check a chunk's padded size for overflow and name the extensible form of WAV, so a broken file cannot ask for a huge block of memory |

Each item was done test first and committed by itself. This section replaces what the first report says about names in the middle of a line (choice and concern 1) and about abbreviations (concern 2). The first report's concerns 3 to 7 still stand.

## A. A name is matched only at the start of a line

- `split` now calls `named` once per line. `speak_line` became `speak(said, voice, pieces)`, which no longer looks for names.
- The module's "Voices" note now says a name anywhere else is only words and is spoken as written.
- Tests: `the_plans_example` and `a_name_opens_a_line_and_nothing_else` (renamed from `a_name_opens_a_line_or_a_sentence_and_nothing_else`).
  - `"Hi. Mira: Where were you?\nBob: Here."` with `["Mira"]` gives `Hi.` / `Mira: Where were you?` / `Bob: Here.`, all `voice: None`, and no unknown name. Bob has no voice in that call, so his line is spoken as written; and since no line starts with a voice name, `unknown_names` is empty.
  - The same text with each speaker on a line of their own gives `Where were you?` in voice 0 and `unknown_names == ["Bob"]`.
  - `"Mira: Hi. Bob: Hello."` with both voices gives `Hi.` and `Bob: Hello.`, both in Mira's voice.
- Red: both tests failed with the old pieces (`"Where were you?", voice: Some(0)` where `"Mira: Where were you?", voice: None` was wanted), `44 passed; 2 failed`. Green: `46 passed`.

## B. Abbreviations and initials do not end a sentence

- One const, `ABBREVIATIONS`: `mr, mrs, ms, dr, prof, sr, jr, st, vs, mt, e.g, i.e`, compared without regard to case.
- `first_sentence` asks `abbreviates(before, after)` at each `.` that whitespace follows. The word is what follows the last whitespace, opening bracket or opening quote.
  - `no` is an abbreviation only when the next word starts with a digit.
  - `etc` is one only when the next word starts with a small letter.
  - An initial is one capital letter. `I` and `A` are initials only beside another initial.
- `line_name` uses `first_sentence`, so it follows the same rule.
- The module's notes describe the rule; the sentence that admitted "Dr. Smith is two pieces" is gone.
- Tests, each with exact outputs:
  - `an_abbreviation_does_not_end_a_sentence`: "Dr. Smith is here. He waits." (2), "Mr. and Mrs. Hale left." (1), "It was Prof. Lee vs. the board." (1), "Use a tool, e.g. a saw, i.e. something sharp." (1), one sentence with `Ms. Sr. Jr. Mt. St.` (1), one in capitals and after `(`, `"` and `'` (1), and "It was the worst. Most agree." (2).
  - `etc_ends_a_sentence_unless_a_small_letter_follows`: "We sold pens, paper, etc. and left." (1), "We sold pens, etc. Then we left." (2).
  - `no_is_an_abbreviation_only_before_a_number`: "See No. 5 for more. No. That is wrong." gives `See No. 5 for more.` / `No.` / `That is wrong.`.
  - `an_initial_does_not_end_a_sentence`: "J. K. Rowling wrote it. I read it." (2), Cyrillic initials (2), "Pick a or b. Then go." (2).
  - `i_and_a_are_initials_only_beside_another_initial`: "So did I. Then we left." (2), "It was plan A. Then we left." (2), "A. A. Milne wrote it. I read it." (2), "Ask I. A. Richards or (J. A. Baker). I did." (2).
  - `an_unknown_name_may_hold_an_abbreviation`: "Dr. Who: Run, you J. Doe!" beside a Mira line gives `unknown_names == ["Dr. Who"]` and one piece.
- Red: the six new tests failed, for example `left: ["Dr.", "Smith is here.", "He waits."]`, `46 passed; 6 failed`. Green: `52 passed`.

## C. Unknown names: a set, a cap of fifty, and none collected without voice names

- `pub const MAX_UNKNOWN_NAMES: usize = 50`, documented (the card shows a handful at most).
- The names seen so far are kept in a `HashSet<String>`, lowercased once each. `same_name` is gone.
- Nothing is collected when `names` is empty, or once fifty are listed.
- Test: `at_most_fifty_unknown_names_are_listed`. 20,000 lines `nameN: hi` with the one voice on the last line give exactly `name0` to `name49` in order and 20,001 pieces. A second text shows that a name written 200 times takes one place.
- Red: the test first failed to build (`cannot find value MAX_UNKNOWN_NAMES`). With `50` typed in its place, the old code did not finish the test in 120 seconds in a debug build, and I stopped it. Green: `53 passed`, the whole suite in 0.04 s.
- I also timed the cutter, with a throwaway test I did not commit, on 17 large texts in a release build with 200 voice names. 200,000 lines with a name each took 0.26 s. The slowest, 100,000 voice lines, took 0.58 s. Nothing grows faster than the text does.

## D. `wav.rs`

- `first_chunk` now uses `checked_add` for the padded size and returns `Truncated` on overflow.
- `silence` is capped: at most 60 seconds, counted at no more than 192,000 samples a second (11,520,000 samples, 23 MB). The doc comment says so.
- `WAVE_FORMAT_EXTENSIBLE` is still refused, now with `Unsupported("extensible WAV is not supported")`.
- Tests:
  - `a_chunk_that_says_it_is_larger_than_the_file_is_truncated`: sizes `0xFFFFFFFF`, `0xFFFFFFFE`, `0x80000001`, `0x7FFFFFFF` on a chunk before `fmt ` give `Truncated`, and `label` gives `None`.
  - `silence_is_never_longer_than_a_minute`: 61 s and 3,600 s give 60 s of samples; `u32::MAX` as the rate gives 48,000 samples for a quarter second; `join` of two pieces at that rate has a 48,000-sample gap.
  - `sound_that_is_not_16_bit_pcm_in_one_or_two_channels_is_unsupported`: one new exact check of the extensible message.
- Red: `silence_is_never_longer_than_a_minute` failed (`left: 1464000, right: 1440000`) and so did the extensible message (`left: Err(Unsupported("it is not PCM sound"))`), `53 passed; 2 failed`. Green: `55 passed`.
- The chunk-size test passed before the change as well. The overflow could not happen: `body.get(..size)` already fails for any size larger than the bytes left, on a 32-bit target too. The `checked_add` is there now all the same, as asked.

## Commands and results

Run in `/home/user/hu-r2` at `ab484af`:

| Command | Result |
| --- | --- |
| `cargo test -p voice` | `running 55 tests` ... `test result: ok. 55 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s` (34 in `text`, 21 in `wav`) |
| `cargo clippy -p voice --all-targets -- -D warnings` | `Finished`, exit 0, no warnings |
| `cargo fmt --check -p voice` | exit 0 |
| `cargo fmt --all --check` (extra) | exit 0 |
| `cargo metadata --locked --format-version 1 > /dev/null` (extra) | exit 0 |
| `RUSTDOCFLAGS="-D warnings" cargo doc -p voice --no-deps` (extra) | clean |

I broke the new code on purpose in 33 small ways (each list word swapped for another, each condition of `no`, `etc` and the initials dropped, the cap, the set, the two silence caps, the extensible message). The tests caught every one. The files were put back and `git diff --quiet` confirmed a clean tree.

## Concerns

1. **One step beyond the ruling for `I` and `A`.** The ruling says they are initials only when the *next* word is a capital letter and a full stop. Under that alone, "A. A. Milne" is cut after the second "A.", because "Milne" follows it. To make the ruling's own example hold, `I` and `A` are also initials when the word *before* is a capital letter and a full stop. "So did I. Then we left." still gives two pieces. Please confirm.
2. **Not in the list, so still cut:** "The U.S. Army" (`The U.S.` / `Army`), "J.K. Rowling" written without spaces, and "at 10 a.m. sharp". Each would be one more entry or one more rule; I added nothing the ruling did not name.
3. **What the ruling accepts, seen in a trial run (no test pins it):** a sentence that ends in a title or a capital letter other than I or A runs on into the next one. "He is no Dr. He is a vet." and "Vitamin C. Then we go." are each one piece.
4. **The silence cap has a second half that the ruling did not ask for.** "60 seconds of samples" alone does not bound memory when the rate itself is absurd (60 seconds at a rate of 4 billion is 500 GB), so the rate is also counted at no more than 192,000. Real rates here are 24,000 to 48,000, so nothing real changes.
5. **`MAX_UNKNOWN_NAMES` is public**, so the doc comment on `Split::unknown_names` can link to it. That is one more name in the crate's interface than the brief lists.

---

# Fix round 1, addendum

**Status:** DONE
**New commit:** `34e1528` Keep words of single letters joined by full stops inside their sentence, so "the U.S. Army" and "10 a.m. sharp" are not cut in the middle of a phrase

It is on `wt/r2` after `ab484af`, not pushed, added by explicit path, with the two trailers. The tree is clean.

## What changed

- `crates/voice/src/text.rs` only.
- A new private function, `dotted_letters(word)`: true when the word before the full stop is single letters joined by full stops (a letter, then one or more of full stop and letter). `abbreviates` asks it beside the list and the initials, so that full stop never ends a sentence, whatever follows.
- "e.g" and "i.e" are covered by the rule, so they left `ABBREVIATIONS`, which now has ten words. Their tests stay.
- The module's notes describe the rule and say why "We met at 10 a.m. Then we left." is one piece on purpose.
- "Letter" means a letter of any alphabet, so the Russian "и т.д." holds too.

## Tests

`single_letters_joined_by_full_stops_do_not_end_a_sentence` (new), with exact outputs:

| Text | Pieces |
| --- | --- |
| "The U.S. Army is big. It grows." | 2: `The U.S. Army is big.` / `It grows.` |
| "J.K. Rowling wrote it." | 1 |
| "Come at 10 a.m. sharp." | 1 |
| "We met at 10 a.m. Then we left." | 1, on purpose; the comment gives your reason |
| "Use a tool, e.g. a saw, i.e. something sharp." | 1 |
| "Use a tool (E.G. a saw) or a knife, I.E. something sharp." | 1 |
| "Книги, газеты и т.д. лежали там." | 1 |
| "She has a Ph.D. Then she left." | 2: "Ph.D" does not match and is as it was |
| "It was version 1.2. Then came 1.3. Wait... Go." | 4: numbers and full stops in a row do not match |

`an_abbreviation_does_not_end_a_sentence` still holds "Use a tool, e.g. a saw, i.e. something sharp." as one piece, now through the rule and not the list.

**Red**, before the code:

```
test text::tests::single_letters_joined_by_full_stops_do_not_end_a_sentence ... FAILED
  left: ["The U.S.", "Army is big.", "It grows."]
 right: ["The U.S. Army is big.", "It grows."]
test result: FAILED. 55 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
```

**Green**, and the checks, run in `/home/user/hu-r2` at `34e1528`:

| Command | Result |
| --- | --- |
| `cargo test -p voice` | `running 56 tests` ... `test result: ok. 56 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s` (35 in `text`, 21 in `wav`) |
| `cargo clippy -p voice --all-targets -- -D warnings` | `Finished`, exit 0, no warnings |
| `cargo fmt --check -p voice` | exit 0 |
| `cargo metadata --locked --format-version 1 > /dev/null` (extra) | exit 0 |
| `RUSTDOCFLAGS="-D warnings" cargo doc -p voice --no-deps` (extra) | clean |

I broke the new function on purpose in five ways (dropped the call, dropped the "has a full stop" check, let digits count as letters, let a part be longer than one letter, asked for any part to match and not all). The tests caught each one, and the file was put back and compared byte for byte.

## Concerns

None new. One thing to know, which follows from the ruling: a sentence that ends in such a word always runs on into the next, so "Made in the U.S. It sold well." is one piece too.
