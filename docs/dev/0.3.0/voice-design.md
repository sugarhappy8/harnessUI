<!-- Owner decisions recorded 2026-11-26; build go-ahead 2026-11-30 -->
> **The owner's words, verbatim.**
>
> - "Actually also once your done with this update then start planning for a voice model similar to image and video. Weights for the voices itself should be capable to train on the app or bring your own. I want it similar to how elevenlabs trains voice from users mp3 or wav"
> - Asked "what will you mainly use the voices for?", the owner answered: "All of the above". That covers narration, character voices, and reading chats aloud.
> - Offered three ways to build it, the owner answered "A". A means voice cloning from the person's own MP3 or WAV now, through the engine the app already ships, with in-app training in a later update.
> - 2026-11-30: "Implement the voice and fix any bugs."

# harnessUI 0.3.0 Voice: local voice models, cloning from your own audio, and reading aloud

This is the spec for Voice. It ships in 0.3.0. Its plan is Part 2 of `docs/dev/0.3.0/plan.md`.

It was first written on 2026-11-26 for llama.cpp `b12110`. On 2026-11-30 every engine fact in it was checked again on the engine the app now ships, **llama.cpp v1.1.0 (build b12774)**, by reading that source and by running the real Linux `llama-server`. Section 5 says what was run and what was only read.

## 1. Why

The owner wants voices to work like Studio's pictures and videos:
- local models from Hugging Face or the person's own disk, that just work;
- an ElevenLabs-style way to make a voice from their own MP3 or WAV files.

They want to use the voices three ways: narration, character voices, and having chats read aloud.

The engine the app already ships can do this. The pinned `llama-server` has a `POST /tts` endpoint. It speaks text with a voice model, and with a cloning model it copies the voice of a reference clip sent with the request. So Voice needs no new engine program, no Python, and nothing in the cloud.

Training a voice's weights inside the app is not possible without Python today. So it stays for a later update (section 4). Cloning from a short clip, which is what ElevenLabs' instant cloning is, comes now.

## 2. Goals

1. **A Voice section** beside Chat and Studio that looks and works like Studio: a text box, a model chip, a voice picker, a Create button, and the clips made, each with a player.
2. **Get a voice model in one click.** Four suggested models with one Download each (section 6.3). Search Hugging Face for others, with a verdict on each before download. Add model files already on the disk.
3. **Make a voice from your own audio**, like ElevenLabs' instant cloning: add MP3, WAV, FLAC or OGG files; the app finds the clearest speech and shows it on a waveform you can adjust; name it, confirm you have the right to clone it, hear a sample, use it with any model that clones.
4. **Built-in voices.** Models that come with voices (Kokoro has 54) show them in the picker.
5. **Read aloud in chat.** Every finished reply gets a speaker button. A setting reads each new reply as it arrives.
6. **Narration and characters.** Long text is spoken sentence by sentence and joined into one file, with progress and Cancel. A line that starts with a saved voice's name and a colon ("Mira: Where were you?") is spoken in that voice.
7. **Everything stays on the computer.** The audio a person adds, the voices made from it, and every clip stay in the app's folders. Nothing is uploaded.

## 3. Non-goals and anti-goals

**Not in 0.3.0:**
- **Training or fine-tuning in the app** (section 4).
- **Recording from the microphone.** Files only, as the owner described.
- **Cloud voice services.**
- **Speech-to-text, live voice chat, and song models.** The engine has them (`/v1/audio/transcriptions`, the realtime endpoint, YuE2 and MiniMax Music), but they are not Voice. A song model or a live-only model (Hibiki) says "Can't run in Voice" with that reason.
- **MP3 export.** WAV only.
- **Saving a read-aloud as a clip, and playing a clip's first sentence before the rest is ready.** Both can come later; paste the text into Voice to keep it.
- **An end-to-end test script with a fake speech server.** The real engine is tested with a real small model instead (6.10).

**Anti-goals.** Any of these makes Voice a failure even if it works:
- **A clone without the person confirming they have the right to make it.**
- **A voice, clip or added audio file leaving the computer,** or appearing in a log with its path, name or words.
- **A dead end.** A Voice section with nothing to do, a button that silently does nothing, a model that says it works and then cannot speak. Every empty state says what to do and offers it. Every verdict is true of the click that follows.
- **Making the chat model slower or unloading it without saying so.** Reading a reply aloud must never take away the model the person is chatting with.
- **Weakening Studio's or the chat's protections** (the spawn helper, SHA-256 checks, the loopback key, only the main window may call commands).

## 4. Approaches (the owner picked A)

| | What | Trade-off |
|---|---|---|
| **A (picked)** | Cloning now, through the `llama-server` the app already ships (`POST /tts` with a reference clip). In-app training in a later update. | No new runtime. A clone from a short clip is close to, but not as close as, a voice trained on 30 minutes of audio. |
| B | Training now, through a downloadable training pack (a pinned Python and PyTorch environment). | The closest result, but GBs to download, a GPU in practice, a large new attack surface, and a long delay. |
| C | Training on a cloud GPU. | Needs an account, payment and upload of the person's voice, against goal 7. |

A leaves room for training: a saved voice records its kind (`reference` now, `weights` later).

## 5. What the pinned engine provides (b12774)

*(run)* means the real `llama-server` b12774 did it on Linux, on the processor. *(read)* means it comes from the engine's source and docs at that commit and was not run.

**The endpoint.** `POST /tts` *(run)*. Fields: `input`, `lang`, `voice` (one of the model's built-in voices), `speaker_ref` (a WAV sent as a multipart file) or `speaker_ref_b64`, `speaker_ref_text` (what the reference clip says; some models use it), `seed`, `n_predict` (audio frames; the default is the model's own limit), `response_format` (`wav`, `pcm`, `pcm16`), `stream`, and tuning fields (`temperature`, `top_k`, `top_p`, `repeat_penalty`, `speed`, `loudness`). `voice` and a reference clip cannot be combined (400). A field a model does not support, such as `speed`, is a 400 for that model.

- `wav` is 16-bit PCM mono at the model's own rate: 24 kHz for Kokoro, Tiny Voca, Qwen3-TTS and Chatterbox, 32 kHz for Soprano, 44.1 kHz for ZONOS3 *(Soprano, Kokoro, Tiny Voca run; the rest read)*.
- An empty `input` is 400. A wrong key is 401. A server whose model has no speech part answers 501.
- Errors are JSON: `{"error":{"code":N,"message":"…","type":"…"}}`.

**Whether a loaded model can speak** is `GET /v1/models` → `data[0].architecture.output_modalities` containing `"audio"` *(run)*. `GET /props` → `modalities.audio` is about audio **input** and is false for speech-only models, so it must not be used. Without its second file (the mmproj) a voice model loads as a text model, `/health` is 200, and `/tts` is 501.

**Built-in voices** are `GET /props` → `voices`, a list that exists only when the model has voices *(run: Kokoro 54, Tiny Voca `M2` and `F2`, Soprano none)*. They are not in the files' metadata, so they are known only after the first load. A model with voices and no `voice` given speaks with its first voice.

**Launch.** Speech needs `-m <backbone> --mmproj <mmproj>` and no other flag. The app's whole chat argument set was accepted unchanged by Soprano and Kokoro *(run)*. A context larger than the model was trained with is capped with a warning.

**Families.**

| Family | mmproj projector type | Clones | Built-in voices | Languages | Ready files | Status |
|---|---|---|---|---|---|---|
| Kokoro 82M | `kokoro` | no | 54 | English text (other voices exist but need phonemes) | `ggml-org/Kokoro-82M-GGUF`, Apache-2.0, 270 MB | run |
| Soprano 1.1 80M | `soprano` | no | one fixed voice | English | `ggml-org/Soprano-1.1-80M-GGUF`, Apache-2.0, 146 MB | run |
| Tiny Voca | `tiny_voca` | no | `M2`, `F2` | English | `ggml-org/tiny-voca-GGUF`, Apache-2.0, 26 MB | run |
| Qwen3-TTS 12 Hz 1.7B Base | `qwen3tts_gen` + `qwen3tts_spkenc` | yes | none | zh en de it pt es ja ko fr ru | `ggml-org/Qwen3-TTS-12Hz-1.7B-Base-GGUF`, Apache-2.0, 1.5 GB | see 5.1 |
| Chatterbox Turbo | `chatterbox` + `chatterbox_spkenc` | yes | `default` | English | `ggml-org/chatterbox-turbo-GGUF`, MIT, 1.0 GB | see 5.1 |
| Chatterbox Multilingual | same, backbone has `llama.classifier_free_guidance` | yes | `default` | 23 | `ggml-org/chatterbox-GGUF`, MIT, 1.2 GB | see 5.1 |
| ZONOS3 Mini | `zonos3_gen` + `zonos3_spkenc` | yes | a set | 43 listed | `ggml-org/ZONOS3-Mini-GGUF`, Apache-2.0, 2.0 GB | read |
| LFM3-Audio, Fish Audio S2 Pro, VoxCPM2, Drama 3, Pocket TTS | `lfm3a_gen`, `fish_s2_gen`, `voxcpm2_gen`, `drama3_gen`, `pockettts_gen` | varies | varies | varies | varies | read |
| YuE2, MiniMax Music 3 | `yue2_gen`, `minimax_music3_gen` | songs, not speech | | | | not Voice |
| Hibiki | `moshi_gen` | live conversation only | | | | not Voice |

**How a voice model is recognised** *(checked on six real mmproj files)*:
- A voice model is two files: a backbone GGUF and an mmproj GGUF. No family is one file.
- The mmproj has `general.type = mmproj` and `clip.has_gen_audio_encoder = true` (a GGUF bool), and `clip.gen.audio.projector_type` names the family.
- It **clones** when `clip.has_audio_encoder = true` **and** `clip.audio.projector_type` ends in `_spkenc`. `clip.has_audio_encoder` alone is not enough: Hibiki and audio-input models set it too.
- A missing key means false.
- The backbone's architecture does not identify a voice model: Soprano's is `qwen3` and Chatterbox Turbo's is `gpt2`, which are ordinary chat architectures.
- An mmproj's metadata ends within 2 KB. A backbone's can be 38 MB (Kokoro's pronunciation dictionary), so only `general.architecture`, its first key, is read from a backbone's first bytes.

**Speed** on 4 processor cores *(rough: the machine was shared)*: Soprano about 13 times faster than real time; Kokoro at least 1.6 times; the cloning models were slower than real time on the old engine (0.45× to 0.7×) and are measured again in 5.1. With a graphics card they should be much faster; that is not measured.

**Streaming.** `stream: true` answers chunked, but for Soprano and Kokoro the whole clip arrives at once *(run)*. Voice does not rely on streaming: it asks for one sentence at a time.

### 5.1 The cloning check

Before the clips were built, Chatterbox Turbo, Qwen3-TTS and Chatterbox Multilingual were loaded in the real b12774 server with the app's own launch flags and one or two threads, and asked to speak with and without a reference clip *(run)*. The 4-core machine was shared with builds, so every time here is rough.

- **They load and clone.** All three load with the app's flags. Chatterbox Multilingual needs `-np 1`, which the app passes; the engine's docs, which say the server cannot run it, are out of date. With a woman's and a man's 10-second reference, the pitch of the speech followed the reference each time. The same reference and seed give the same bytes. So Chatterbox and Qwen3-TTS count as tried.
- **Their own voices.** Both Chatterbox models list one voice, `default`, and speak in it without a reference. Qwen3-TTS lists none: without a reference it picks a voice at random from the seed. So a model with no voices of its own speaks only in a voice made from the person's audio, and *the model's voice* is refused with "This model has no voices of its own. Pick a voice made from your audio."
- **The sound** is 24 kHz mono 16-bit for all three.
- **The reference.** A multipart `speaker_ref` file and `speaker_ref_b64` give the same bytes; Voice sends the file. Every length from 1 to 40 seconds was accepted, and so was 44.1 kHz stereo. With a reference under about 5 seconds Chatterbox Turbo did not stop until its frame limit; from 5 seconds on it ended where the text did. The reference is encoded before any sound is made, at about half a second per second of reference. So a reference is 5 to 15 seconds (6.4). A file that is not a WAV is a 400.
- **`speaker_ref_text` does nothing** with the catalog's Qwen3-TTS files. Their mmproj has no reference encoder, so the voice is copied from the speaker embedding alone: the right words, wrong words and none gave the same bytes. Voice never sends it.
- **`lang`.** Chatterbox Turbo ignores it. Qwen3-TTS takes only `zh en de it pt es ja ko fr ru` (and their English names); anything else, even `EN` or `en-US`, is a 500, and none means English. Chatterbox Multilingual speaks differently for each code. So Voice sends `lang` only when the model's own list of languages holds the voice's language.
- **One request stops at 512 frames** unless `n_predict` says otherwise, silently and mid-word: 20.48 seconds for Chatterbox, which makes 25 frames a second, and 40.96 seconds for Qwen3-TTS, which makes 12.5. A 300-character piece can take longer than that. So each piece for these two families gets `n_predict`: its characters divided by 12 is the seconds it should take, 2.5 times that plus 5 seconds is the most it may take, at the family's frame rate, and never more than 1500 frames (both took 1500 without an error). A family whose frame rate is not known keeps its own limit. When a piece's sound ends within 0.2 seconds of its limit, the clip notes "A part may have been cut short."
- **Speed** on the busy processor: Chatterbox Turbo made speech at 0.2 to 0.3 times real time with two threads, Qwen3-TTS about the same, and Chatterbox Multilingual at 0.02 to 0.05 with one thread. So a clip shows each piece as it is made, and a request is given ten minutes plus a minute for each second its text may last before it is given up.
- **Cancel** is closing the connection. The server frees the request within about a second, or once the reference is encoded (up to about 10 seconds).
- **Two requests** to one server wait in its queue, and each gives the same sound as alone.

## 6. The design

### 6.1 Where Voice lives

Voice is a third top-level section, beside Chat and Studio, with its own sidebar button and shortcut (Ctrl+J). It reuses Studio's look and parts.

**Layout.** It mirrors Studio:
- **Top:** the title, the voice picker and the model chip, and *Get models*.
- **Middle:** the clips, newest first. Each card shows the text's first line, the voice, the length, and a player (play and pause, a seek bar, a speed control from 0.75× to 1.5×), with *Save as…*, *Copy text*, *Make again* and *Delete*.
- **Bottom:** the text box with a character count, the Create button, and a hint about "Name:" lines once the person has two or more voices of their own.
- **No model yet:** "Get a voice model", with the four suggested models, their sizes and what each is for, and one Download on each.
- **A cloning model but no voice of your own:** *Make a voice from your audio*, beside the model's built-in voices if it has any.

### 6.2 The voice engine

**The process.** Voice runs its own `llama-server`, a second managed child, separate from the chat model's. It is started through `runtime::llama::server::start`, so the spawn helper, the loopback port, the per-launch key, the health wait, the process group or Job Object and the stderr tail all apply unchanged. It is not part of the chat's single model slot, and it has its own slot in the crash registry (`children.json`). After the start, the app checks `/v1/models` for audio output; a model that cannot speak is a load failure with its own words.

**Lifetime.**
- It starts on first use: Create, a read-aloud press, a sample, or choosing a model whose voices are not known yet.
- It stays loaded while used and stops after 5 minutes idle. The time is a setting; 0 means "keep loaded".
- It stops at quit and before an update is installed.
- Switching the voice model stops it and starts the other.
- If it crashes it is restarted once. A second failure shows the engine's own last lines, as the chat model's failures do.

**Memory: Voice never takes memory from the chat or from Studio.**
- **Placement.** Before it starts, Voice asks how much graphics memory is free with the chat model counted. It goes on the graphics card when three times the two files' size, plus 512 MiB, fits (measured on the processor after a few requests, Qwen3-TTS with 1.48 GB of files used 4.3 to 4.8 GB, and Chatterbox Turbo with 1.04 GB of files used 2.3 GB). Otherwise it runs on the processor.
- **The note.** When it runs on the processor although a graphics card exists, the Voice section and the read-aloud control show one line that says why: "Voice runs on the processor because the chat model fills the graphics memory, so it is slower." or "Voice runs on the processor while Studio is working." or "Voice could not start on the graphics card, so it runs on the processor."
- **A failed start on the card** is tried once more on the processor.
- **Chat loads and Studio jobs come first.** When a chat model starts loading, or a Studio job on this computer starts, a voice engine that is on the graphics card is stopped before they measure the free memory. It starts again on next use, placed afresh. While Studio is working, Voice runs on the processor. Nothing waits.
- **A known limit: the plan's memory reading.** The memory a chat load's plan is made from (how much of the model goes on the card, under Automatic) is the backends' probe, which the app keeps from the last time it probed and reads before the load reaches the give-way above (`load_settings` makes the plan, then `RuntimeManager::load` stops the voice engine, in `wait_for_studio`). When that probe was taken while a voice engine was on the card (it is taken again when a backend pack is installed or removed, and for the diagnostics report), it counts the voice engine's memory as used, so the plan puts less of the chat model on the card than would fit, until the next probe. The error is on the safe side: never more of the model than fits. Making this load's plan from a fresh reading would mean stopping the voice engine before the plan is made, ahead of Studio's gate, where the engine could start again before the load reads the card, or planning the load again inside it; neither is simple, so 0.3.0 keeps the limit (Task FW1). The probe a Studio job's end asks for is already taken after the give-way.
- *Run voice on* in Settings can force the processor.

### 6.3 Models: getting them, bringing them, and the verdict

**Suggested models.** These are a new `voices` section of the signed catalog (`catalog/models.json`). Older builds ignore the key. An entry that does not validate is hidden with a reason, and never breaks the rest. The catalog's `sequence` stays at 5: 0.3.0 reads the section from its own bundled catalog, and no older build may be pushed a catalog it cannot read.

| Model | Files | For |
|---|---|---|
| Kokoro 82M | F32 backbone, F16 mmproj, 270 MB | Reading aloud: 54 voices, fast on any computer |
| Soprano 1.1 80M | Q8_0, F16, 146 MB | The smallest and fastest, one voice |
| Qwen3-TTS 1.7B Base | Q4_K_M, Q8_0, 1.5 GB | Cloning your own voices, 10 languages |
| Chatterbox Turbo | Q8_0, F16, 1.0 GB | Cloning in English, lighter than Qwen3-TTS |

Each entry pins the repository, the 40-hex revision, the file names, sizes and SHA-256, and the licence, exactly as Studio's entries do. The pins are in `recon-engine.md` section 5.

**The verdict** is read from the two files' headers, never from a name:
- **"Works in Voice"**, with what it does: "Clones voices", "Built-in voices", or "One voice". Families the app's tests have run say just that.
- **"Should work in Voice · not tried yet"** for a family the engine lists but this app has not run (ZONOS3, LFM3-Audio and the others marked *read*). It can be downloaded and used; if it fails, the engine's own words are shown.
- **"Can't run in Voice"**, with the reason: no speech part in any mmproj; made for a newer version (a projector type the pinned engine does not have); makes songs, not speech; works only in live conversation; no model file to go with the speech part; could not be read (gated, or the network failed), with *Try again*.

**Search and detail.** *Get models* searches Hugging Face for GGUF repositories tagged text-to-speech and reads each repository's mmproj headers with ranged reads (`HfClient::fetch_head` and `gguf::read_prefix`, which keeps booleans), with Studio's caps and parallelism. It pairs one backbone with one mmproj per repository, choosing the smallest backbone the computer runs comfortably; the detail panel can change it. A full repository id can be pasted.

**Bring your own.** *Add a model file* takes a backbone and an mmproj from disk, picked together or found beside each other, with the same verdict. Files outside the models folder are copied into `@imported/<sha16>/` or used where they are, as in Studio. A voice model fine-tuned elsewhere and converted to GGUF is just another model here.

**Downloads.** A download is one `DownloadManager` group holding the backbone and the mmproj. Each file is checked against its size and SHA-256. Pause, Cancel and *Use it* work as in Studio. The licence is shown before download. The free-space check of Task F5 applies.

**Registration.** A downloaded or added voice model is checked before it joins the installed list: both headers are read from disk and the verdict must not be "Can't run". It is stored in its own table and never in the chat's or Studio's. Its files count as "in use" for every delete in the models folder, and deleting a voice model never removes a file another model uses or a file the person brought.

**The chat's Models screens** no longer say "nothing in this app uses it" of a speech model Voice can run. They say "This is a voice model. Get it in Voice." with a button that opens Voice.

### 6.4 Making a voice from your own audio

*Make a voice* opens from the voice picker or the empty state. It is a dialog with three steps.

**1. Add audio.**
- Pick or drop one or more MP3, WAV, FLAC or OGG Vorbis files.
- Limits: at least 5 seconds of speech in total (a reference needs that much), at most 30 minutes, at most 524 MB a file (500 MiB). The dialog recommends 1 to 2 minutes of clear speech by one person, with no music. With less than 10 seconds of speech it only hints that more would make a better voice.
- Files are decoded in the app with Symphonia and resampled to 24 kHz mono with rubato.
- A file that cannot be decoded, or holds less than one second of sound, is named with the reason. It does not stop the others.

**2. Choose the clip.**
- The app finds the clearest speech. It scores short windows by speech energy, silence and clipping, and builds a reference of 5 to 15 seconds from the best stretches, joined with 0.2-second gaps.
- It shows one waveform per file with the chosen parts highlighted. The person can drag a highlight's ends, add one, or remove one. *Play the reference* plays exactly what the engine will hear.
- The reference is peak-normalised and trimmed of leading and trailing silence.

**3. Name and confirm.**
- **The name** is used in "Name:" lines, so it is unique among the person's voices (case-insensitive), 1 to 40 characters, and has no colon.
- **A language**, for models that take one.
- **What the clip says** (optional). Some models copy a voice better when they know the reference's words; the suggested ones do not use them yet (5.1), so they are kept for later.
- **A required tick:** "This is my voice, or I have the speaker's permission to clone it. I won't use it to pretend to be someone or to deceive people." The dialog also says plainly that cloning a public figure, or anyone without their consent, is not allowed.
- **Save** is off until the tick.
- **On Save** the app writes the reference WAV and a record, then speaks a fixed sample sentence with the chosen cloning model. If no cloning model is installed it offers the two suggested ones.

**What is stored** for each voice: its id, name and language; its kind (`reference`); the reference WAV's path and SHA-256 and length; the optional words; the source files' SHA-256 and lengths, never their paths or names; the consent statement's version, its text and the time it was given; the created time. The files go under `<Voice folder>/voices/<id>/`. Deleting a voice deletes that folder and its row. Clips made with it stay, labelled "voice deleted".

**Built-in voices** appear in the picker under the model's name and need no consent. With a cloning model the person's voices come first, then the built-in ones. With a model that does not clone, the person's voices are listed greyed with "This model can't use your voices. Pick a model that clones."

### 6.5 Making clips: narration and characters

**Splitting.** Text is split at sentence ends (`. ! ? …` and line breaks) into pieces of at most 300 characters. A longer sentence is split at a comma, then at a space. Each piece is one `/tts` request with `response_format: wav`.

**Requests.** `seed` is fixed per clip. `n_predict` is sized from each piece's length for the families the cloning check found cutting a request short, and left to the model for the others (5.1). The pieces are joined with 0.25 seconds of silence after a sentence and 0.6 seconds after a paragraph.

**Progress.** The card shows "Speaking 3 of 12…" with Cancel. Cancel keeps the pieces already made as a shorter clip, labelled "stopped". A failure keeps them too and shows the error on the card.

**Character lines.** A line matching `^<voice name>:` (case-insensitive, after trimming) is spoken in that voice, without the name. A name that matches no voice is spoken in the selected voice as written, name included, and the card notes "No voice called 'Bob'". Character lines need a cloning model; with another model they are read as plain text and the hint says why.

**The output.** One WAV per clip, 16-bit PCM mono at the model's rate. A `LIST/INFO` chunk carries `ISFT` = "harnessUI" and `ICMT` = "Made with an AI voice": the honest label on every file, kept by *Save as…*. Clips are stored under `<Voice folder>/clips/YYYY-MM/`, with a row holding the text, the voice, the model, the seed, the length and the state. The webview plays them from blob URLs fetched by clip id, as Studio's results are. It never sends a path to play.

### 6.6 Read aloud in chat

**The button.** A speaker button sits after Copy on every finished reply. It reads the reply with the default model and voice from Settings → Voice. Pressing it again, or another reply's button, stops the first. One reply reads at a time.

**What is read.** A plain-text form of the reply's markdown: code blocks become "Code block.", tables become "Table.", links are read by their text, markdown marks are dropped. Reasoning and tool output are not read.

**Read replies aloud.** With this setting on, a streaming reply is read sentence by sentence as whole sentences arrive. Sending a new message, pressing Stop, or switching chats stops the reading.

**States.** Starting the engine shows a spinner on the button. With no voice model, the button opens Voice with one line saying why. A failure shows the error under the reply. It never fails silently. Read-aloud audio is played and not kept.

### 6.7 Settings → Voice

A new Settings page after Studio: the default voice model; the default voice; *Read replies aloud* (off); the read-aloud speed (0.75× to 1.5×, playback only); *Keep the voice engine loaded* (0 to 60 minutes, default 5, 0 means until quit); *Run voice on* (Automatic or Processor only); the folder Voice keeps clips and voices in (default `<home>/harnessUI/voice`). Voice prefs are one JSON setting with a version, like Studio's.

### 6.8 Storage

One new migration, `V5`, appended: `voice_models` (the two files with their SHA-256, the family, whether it clones, its built-in voices once read, the licence, the source, and `local` paths for files used where they are), `voices` (6.4), `voice_clips` (6.5). A 0.2.x database upgrades by that one step; an older one takes V4 first. Everything else is files under the Voice folder: `voices/`, `clips/`, and `.partial/` for clips being made. The app deletes only what it made.

### 6.9 Safety and privacy

- **Consent** (6.4) is required for every voice made from audio, and its text and time are kept. There is no identity check; like ElevenLabs' instant cloning it is an attestation.
- **Every saved WAV carries the AI label** (6.5).
- **Nothing leaves the computer.** The voice engine listens on loopback only, with its own key. Only Rust talks to it, never the webview. Logs name voices and clips by id and never record a path, a file name or text.
- **Studio's picture prompt check is not applied to Voice text.** It judges picture prompts, and speaking text the person typed or a chat reply is not the harm it guards against.
- **Licences.** A model's licence is shown before download. Symphonia (MPL-2.0) and rubato (MIT) join `THIRD-PARTY-NOTICES.md`.

### 6.10 Docs and tests

**Docs.** `ARCHITECTURE.md` gets a Voice section (the engine, memory, storage, verdicts, read aloud) and the new contract test in its pin-bump list. `SECURITY.md` gets consent, the label, what stays local, and the loopback key. `README.md` gets a Voice paragraph. `scripts/docs_test.py` pins the consent statement, "nothing leaves the computer" and the AI label against the code's own strings.

**Tests.**
- **A contract test** against the real pinned `llama-server` with the 146 MB Soprano files: the server starts through the app's own start code, `/v1/models` reports audio output, `/tts` returns a WAV of plausible length, and a model without its mmproj is refused. It runs in CI where the chat's contract tests run, and skips with a note when the files are not there.
- **Cloning** is checked by hand with the 1 GB models (5.1), not on every push.
- **Unit tests:** the header verdicts (each family, an unknown projector, songs, live-only, a missing pair, a missing key); text splitting and "Name:" lines; markdown to speech text; the reference picker on made-up audio; the WAV joiner and its `LIST/INFO` chunk; the migration from a version 4 and a version 3 database; the catalog's `voices` section, valid and broken.
- **The webview** is tested with vitest over a mocked IPC layer, and drawn in the preview harness.

## 7. Calls I made (for the owner to check)

1. Voice is its own section beside Chat and Studio, with Ctrl+J.
2. Files only, no microphone recording.
3. The reference is 5 to 15 seconds, picked automatically and adjustable.
4. The four suggested models are Kokoro (the default for reading aloud), Soprano, Qwen3-TTS and Chatterbox Turbo.
5. Voice never unloads the chat model and never waits: it runs on the processor when the graphics memory is taken, and says so.
6. *Read replies aloud* is off by default.
7. A family the app has not run is offered as "not tried yet", not refused.
8. WAV only, with an "AI voice" label inside every file.
9. Voice text is not put through Studio's picture prompt check.
