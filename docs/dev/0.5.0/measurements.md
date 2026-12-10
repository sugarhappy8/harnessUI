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

For the three runs keep the computer, model, setting, prompt and file the same, and start a new chat for each run. A changed setting is a new row.

**Where to read the speed (M-A and M-C).** Under each finished reply is a small gauge. Move the mouse over it, or Tab to it from the keyboard, and wait for its tooltip. The tooltip reads, for example, "Speed: about 30 words a second (40.6 tokens/s)". Write the tokens per second, the number in brackets, to one decimal place. The words figure is rounded from that number, so it is not recorded. The gauge shows only once the reply has finished. The app's own check after each load (a reply to "Say hello.", capped at 24 tokens) is a different number: do not record it.

**The machine block.** For each computer that a table has rows for, paste the output of `owner_facts.py`: on the PC, `python -I scripts\owner_facts.py`; on the MacBook, `python3 -I scripts/owner_facts.py`. It prints seven lines in a code block: OS, CPU, RAM, GPU, App, llama.cpp build and Studio engine build. It never prints your name, a path under your home folder or a serial number.

**The columns.** Every table has the same ones: Computer (PC or MacBook), Date, App version (the App line of the block), Model (its name and quantization, as the Models screen shows them), Engine (Vulkan, ROCm, Metal or Processor only), Setting, Run 1, Run 2, Run 3, Median, Lowest and Highest. Write numbers, names and dates only, never your texts, pictures or recordings.

## M-A Chat speed

Unit: tokens per second, from the gauge's tooltip (see above).

Machine block: paste the block that `owner_facts.py` prints, for each computer in the table.

Set up, the same for every run:
- Model: the one you test. Under *How much it can remember*, choose 8,192 tokens, not Automatic. If the list has no 8,192 option, use the nearest fixed size and write it in the Setting column.
- Thinking: off, with the Thinking switch in the chat header.
- Prompt, typed in a new chat: Write a 300-word story about a lighthouse keeper.
- Setting: speculative decoding off; n-gram or MTP once D1 adds them. The llama.cpp build is in the machine block: b12774 now, and the new build after D2.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC | | | | Vulkan | speculative off | | | | | | |
| MacBook | | | | Metal | speculative off | | | | | | |

## M-B Reading a long prompt

Unit: seconds from pressing Send to the first word of the reply (stopwatch).

Machine block: paste the block that `owner_facts.py` prints, for each computer in the table.

Set up:
- Paste a text of about 6,000 words into the message box, the same text every run, then add the question: Summarise in two sentences
- Start the stopwatch when you press Send (the Send button). Stop it when the first word of the reply appears.
- Engine: Vulkan, then ROCm, on the PC. D5 compares the two.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC | | | | Vulkan | | | | | | | |
| PC | | | | ROCm | | | | | | | |

## M-C Rewriting a file

Unit: tokens per second, from the gauge's tooltip, as in M-A.

Machine block: paste the block that `owner_facts.py` prints, for each computer in the table.

Set up:
- Attach a text file of 400 lines, the same file every run.
- Ask for the same file back with one change, the same change every run, for example: "Give me the whole file back with the word cat changed to dog on line 12."
- The same model, thinking and setting as M-A. D1 expects n-gram speculation to help this row most.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC | | | | Vulkan | speculative off | | | | | | |
| MacBook | | | | Metal | speculative off | | | | | | |

## M-D Studio picture

Unit: seconds, as the run card shows them once the run has finished ("took 42 s", for example).

Machine block: paste the block that `owner_facts.py` prints, for the MacBook.

Set up:
- The smallest picture model in Studio's list, the same in every run.
- One prompt and one seed, the same in every run. Set the seed and lock it, so that the next run keeps it.
- Measure on the MacBook (M5), once before and once after D2. The Studio engine build is in the machine block.
- Write the prompt and the seed under the table.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| MacBook | | | | Metal | before D2 | | | | | | |
| MacBook | | | | Metal | after D2 | | | | | | |

Prompt used:

Seed used:

## M-E Voice

Unit: seconds from pressing Create until the clip is saved and listed (stopwatch).

Machine block: paste the block that `owner_facts.py` prints, for each computer in the table.

Set up:
- Each of the four suggested voice models in Voice → Get models (Kokoro 82M, Soprano 1.1 80M, Qwen3-TTS 1.7B Base, Chatterbox Turbo). Download each one first.
- The same sentence every time, about 3 seconds to read aloud: The lighthouse keeper lit the lamp at dusk.
- Each model twice: once on the graphics card (the default when the model fits beside the chat model), and once on the processor (in Settings → Voice, keep Voice on the processor). Each of those is one row, with three runs.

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

Machine block: paste the block that `owner_facts.py` prints, for each computer in the table.

Set up:
- Talk needs the speech model, a voice model and a chat model. The Talk panel lists what is missing, with a button for each. Set it up before you measure.
- Say "What is the capital of France?" to Talk: the same sentence in every run, three runs. Start the stopwatch when you stop speaking, and stop it when the first spoken word starts.
- In Settings → Voice, keep Voice on the processor. Until D8 adds a thread setting, the voice engine uses at most 4 processor threads (half the cores, and at least 1). Write "processor, up to 4 threads" in the Setting column; once D8 adds the setting, write the limit you set.
- Each computer, with speakers and then with headphones.

| Computer | Date | App version | Model | Engine | Setting | Run 1 | Run 2 | Run 3 | Median | Lowest | Highest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| PC | | | | Processor only | processor, up to 4 threads, speakers | | | | | | |
| PC | | | | Processor only | processor, up to 4 threads, headphones | | | | | | |
| MacBook | | | | Processor only | processor, up to 4 threads, speakers | | | | | | |
| MacBook | | | | Processor only | processor, up to 4 threads, headphones | | | | | | |

## Notes

- Compare only rows with the same computer, engine, model, setting and app version. A new app version or a new llama.cpp build is a new row.
- A run you stopped by mistake, or that the computer interrupted (it slept, or the model crashed), is not a run: take it again and write only the three good ones.
- Numbers change with what else the computer is doing. That is why the first step is to close other apps, and why three runs are taken.
