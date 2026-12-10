# 0.5.0 F8: the measurements sheet

Written for the owner. This is where the numbers go that settle four defaults: speculative decoding with and without (D1), the engine update (D2), Vulkan against ROCm on the PC (D5), and the voice and Talk timings (D8). Nothing here changes the app. You measure with a stopwatch and with the speed gauge under a reply, and write each result in the table for its measurement.

The first rows are the baseline: the app as released before D1 and D2 (0.4.1). Take the same rows again after each change, on the same prompts and files, so that before and after can be compared. When a table is full, F8.2 reads it and sets the defaults that depend on it; each default links the row it used.

## How to measure

Do this the same way for every row, on each computer:

1. Close other apps: browsers, games, video calls, sync tools, and anything else that uses the processor or the graphics card.
2. Plug the laptop in: test the MacBook plugged in, never on battery.
3. Wait for the model to load fully before the first run. The chat must show the model as ready, not loading.
4. Do one warm-up run that you do not record, so that the first run's start-up is not counted.
5. Then do three runs and write each one in the table. Median, Lowest and Highest come from those three runs: the median is the middle one.

For the three runs keep the computer, model, setting, prompt and file the same, and start a new chat for each run. The one exception is M-B, whose first line changes from run to run, as its set-up says. A changed setting is a new row.

**Where to read the speed (M-A and M-C).** Under a finished reply, a small gauge shows the speed when the app knows it. Move the mouse over the gauge and wait a second for its tooltip. The tooltip reads, for example, "Speed: about 30 words a second (40.6 tokens/s)". Write the tokens per second, the number in brackets, to one decimal place. The words figure is rounded from that number, so it is not recorded. The app's own check after each load (a reply to "Say hello.", capped at 24 tokens) is a different number: do not record it.

**The machine block.** For each computer that a table has rows for, run `owner_facts.py`: on the PC, `python -I scripts\owner_facts.py`; on the MacBook, `python3 -I scripts/owner_facts.py`. It prints seven lines in a code block: OS, CPU, RAM, GPU, App, llama.cpp build and Studio engine build. Paste the block as it is printed, its code-block lines included, where its section asks for it. It never prints your name, a path under your home folder or a serial number.

**The columns.** Every table has the same ones: Computer (PC or MacBook), Date, App version, Model (its name and quantization, as the Models screen shows them), Engine (Vulkan, ROCm or Metal for a graphics card; Processor only for the processor), Setting, Run 1, Run 2, Run 3, Median, Lowest and Highest. In Setting, write *memory* and the size chosen under *How much it can remember* (for example, memory 8,192), *thinking off* in every row that uses a chat (M-A, M-B, M-C and M-F), and any other setting the row changes. Write numbers, names and dates only, never your own texts, pictures or recordings, except the test prompt and seed that M-D asks you to write down.

**App version** is the version the app itself shows. The App line of the machine block reads the version in the source folder's `src-tauri/tauri.conf.json`, so when the two differ, write the version the app shows.

## M-A Chat speed

Unit: tokens per second, from the gauge's tooltip (see above).

**Machine block:** paste here the block `owner_facts.py` prints, as printed, one for each computer in the table:

Set up, the same for every run:
- Model: the one you test. In Model settings, under *How much it can remember*, choose 8,192 tokens, not Automatic. If the list has no 8,192 option, use the nearest fixed size and write its size in the Setting column.
- Thinking: off, with the Thinking switch in the chat header.
- Prompt, typed in a new chat: Write a 300-word story about a lighthouse keeper.
- Setting: speculative decoding off; n-gram or MTP once D1 adds them. The llama.cpp build is in the machine block: b12774 now, and the new build after D2.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC | | | | Vulkan | speculative off, memory 8,192, thinking off | | | | | | |
| PC | | | | ROCm | speculative off, memory 8,192, thinking off | | | | | | |
| MacBook | | | | Metal | speculative off, memory 8,192, thinking off | | | | | | |

## M-B Reading a long prompt

Unit: seconds from pressing Send to the first word of the reply (stopwatch).

**Machine block:** paste here the block `owner_facts.py` prints, as printed, for the PC:

Set up, the same for every run except its first line:
- Model: the one you test, with Thinking off, as in M-A.
- In Model settings, under *How much it can remember*, choose 16,384 tokens. If the app then says the chat is too long for the model to remember, choose 32,768 instead, for both rows of this table. Write the size in the Setting column.
- Paste a text of about 6,000 words into the message box, then add the question: Summarise in two sentences. Put a different first line at the very top of the pasted text for every run, the warm-up too: Warm-up, then Run 1, Run 2 and Run 3. The 6,000 words after it are the same every run. The model server keeps the text it read before (its prompt cache), so an identical text is mostly read from that cache, and its first word comes sooner. A new first line makes each run read the whole text.
- Start the stopwatch when you press Send (the Send button). Stop it when the first word of the reply appears.
- Engine: Vulkan, then ROCm, on the PC. D5 compares the two.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC | | | | Vulkan | memory 16,384, thinking off | | | | | | |
| PC | | | | ROCm | memory 16,384, thinking off | | | | | | |

## M-C Rewriting a file

Unit: tokens per second, from the gauge's tooltip, as in M-A.

**Machine block:** paste here the block `owner_facts.py` prints, as printed, one for each computer in the table:

Set up:
- Attach a text file of 400 lines, each about 40 characters, the same file every run.
- Ask for the same file back with one change, the same change every run, for example: "Give me the whole file back with the word cat changed to dog on line 12."
- The same model, with Thinking off, and the same setting as M-A, except *How much it can remember*: choose 32,768 tokens for both computers and write 32,768 in the Setting column. The app gives an attached file a fifth of that memory, about 19,000 characters at this size, which holds the whole file. If the app says "Only the first part of <file> was sent", use 65,536 for both rows instead and write that in the Setting column.
- D1 expects n-gram speculation to help this row most.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC | | | | Vulkan | speculative off, memory 32,768, thinking off | | | | | | |
| MacBook | | | | Metal | speculative off, memory 32,768, thinking off | | | | | | |

## M-D Studio picture

Unit: seconds, as the run card shows them once the run has finished ("took 42 s", for example).

**Machine block:** paste here the block `owner_facts.py` prints, as printed, for the MacBook:

Set up:
- The smallest picture model in Studio's list, the same in every run.
- One prompt and one seed, the same in every run. Set the seed and lock it, so that the next run keeps it.
- Leave the picture's size and its Steps (in the Advanced drawer) at the model's defaults, the same in every run.
- Measure on the MacBook (M5), once before and once after D2. The Studio engine build is in the machine block.
- Write the prompt, the seed, the size and the Steps under the table.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| MacBook | | | | Metal | before D2 | | | | | | |
| MacBook | | | | Metal | after D2 | | | | | | |

Prompt used:

Seed used:

Size and Steps used:

## M-E Voice

Unit: seconds from pressing Create until the clip is saved and listed (stopwatch).

**Machine block:** paste here the block `owner_facts.py` prints, as printed, one for each computer in the table:

Set up:
- Each of the four suggested voice models in Voice → Get models (Kokoro 82M, Soprano 1.1 80M, Qwen3-TTS 1.7B Base, Chatterbox Turbo). Download each one first.
- The same sentence every time, about 3 seconds to read aloud: The lighthouse keeper lit the lamp at dusk.
- Each model twice, in Settings → Voice. Once with *Run voice on* set to Automatic (on the graphics card when it fits beside the chat model): write *graphics card* in the Setting column. Once with it set to Processor only: write *processor*. Each of those is one row, with three runs.
- A graphics card row counts only if the voice ran on the card. If the line that says Voice runs on the processor shows under Voice's top bar while the clip is made, unload the chat model (or wait until Studio has finished), and take the row again. If the line still shows, write *could not use the card* in the Setting column.
- Write PC or MacBook in the Computer column, and the engine in the Engine column (Vulkan, ROCm or Metal for the card, Processor only for the processor). Repeat the eight rows for each computer you measure.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| | | | Kokoro 82M | | graphics card | | | | | | |
| | | | Kokoro 82M | | processor | | | | | | |
| | | | Soprano 1.1 80M | | graphics card | | | | | | |
| | | | Soprano 1.1 80M | | processor | | | | | | |
| | | | Qwen3-TTS 1.7B Base | | graphics card | | | | | | |
| | | | Qwen3-TTS 1.7B Base | | processor | | | | | | |
| | | | Chatterbox Turbo | | graphics card | | | | | | |
| | | | Chatterbox Turbo | | processor | | | | | | |

## M-F Talk wait

Unit: seconds from the end of your sentence to the first spoken word (stopwatch).

**Machine block:** paste here the block `owner_facts.py` prints, as printed, one for each computer in the table:

Set up:
- Talk needs the speech model, a voice model and a chat model. The Talk panel lists what is missing, with a button for each. Set it up before you measure.
- Thinking: off, with the Thinking switch in the chat header, as in M-A. Talk sends your words through the open chat, so the switch must be off in that chat.
- Say "What is the capital of France?" to Talk: the same sentence in every run, three runs. Start the stopwatch when you stop speaking, and stop it when the first spoken word starts.
- In Settings → Voice, set *Run voice on* to Processor only. Until D8 adds a thread setting, the voice engine uses at most 4 processor threads (half the cores, and at least 1). Write "processor, up to 4 threads" in the Setting column; once D8 adds the setting, write the limit you set.
- In the Model column, write the three models Talk uses: the chat model, the voice model and the speech model, separated by slashes. In the Engine column, write the engine the chat model runs on: Vulkan or ROCm on the PC, Metal on the MacBook.
- Each computer, with speakers and then with headphones.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC | | | | Vulkan | processor, up to 4 threads, thinking off, speakers | | | | | | |
| PC | | | | Vulkan | processor, up to 4 threads, thinking off, headphones | | | | | | |
| MacBook | | | | Metal | processor, up to 4 threads, thinking off, speakers | | | | | | |
| MacBook | | | | Metal | processor, up to 4 threads, thinking off, headphones | | | | | | |

## Notes

- The three runs of one row share the computer, the app version, the model, the engine, the setting, the prompt or text, and the file. The one part that changes from run to run is M-B's first line, as its set-up says.
- Two rows are compared only when they differ in the one thing under test (a setting, an engine, or the app version or llama.cpp build), with the computer, model, prompt and file the same. A new app version or a new llama.cpp build is a new row.
- How much it can remember is saved for each model. M-B and M-C set their own sizes, so choose 8,192 again before the next M-A run.
- A run you stopped by mistake, or that the computer interrupted (it slept, or the model crashed), is not a run: take it again and write only the three good ones. In M-B, a retaken run needs a first line it has not had before, for example Run 2 again, or the model server serves its text from its prompt cache.
- Numbers change with what else the computer is doing. That is why the first step is to close other apps, and why three runs are taken.
