#!/usr/bin/env python3
"""Write the results of scripts/catalog_test.py into catalog/models.json (0.5.0, F3.1).

scripts/catalog_test.py tests one chat model on one computer. When both checks pass it
prints a JSON result; when one fails it prints nothing (the failure goes to the error
stream), so a failed run's redirected file is empty:

    {"entry": "qwen3.5-4b-q4km", "templateShapes": true, "toolRoundTrip": true,
     "tested": {"llamaBuild": "b12774", "date": "2026-12-12", "hardware": "Windows AMD64 Vulkan0"}}

Keep the output of every run in one folder, a file per entry and computer, named
<entry>.<computer>.json. The computer is what follows the last dot: entry ids such as
qwen3.5-4b-q4km hold dots themselves.

    python3 scripts/catalog_test.py --entry qwen3.5-4b-q4km ... > results/qwen3.5-4b-q4km.mac.json

Then, from the repository root:

    python3 scripts/catalog_apply_tested.py --results results --dry-run > new-models.json
    python3 scripts/catalog_apply_tested.py --results results --sequence 6

It edits catalog/models.json as text, so no other byte of the file changes:

- An entry is marked when every result file for it passed. A file passes when
  templateShapes and toolRoundTrip are both true and `tested` holds a llamaBuild, a date
  (YYYY-MM-DD) and a hardware text. An empty file, a file that is not JSON, and a file that
  fails a check all count as a failed run, and one failed computer means no mark: the entry
  stays null. Result files may be UTF-8 or UTF-16 (Windows PowerShell's `>` can write UTF-16).
- The mark is the `tested` object at six spaces, written over the entry's own
  `"tested": null` line in the "models" section. The hardware texts of the computers are
  joined with "; " in the order the runs were done (the same day: by the text), and the
  date is the latest one. Computers that ran different llama.cpp builds are refused, not
  mixed. An entry that holds this very mark already is left alone; one that holds another
  mark is refused.
- `--sequence N` writes N as the catalog's "sequence". N is the new number (6 for a catalog
  at 5), not an increment, and it may not be lower than the file's. It does not depend on the
  marks: the release decides whether the catalog changed (OD-20).
- `--dry-run` writes nothing: the new file goes to stdout, and what was decided to stderr.
- Studio, voice and dictation entries are not marked here. A result file named after one is
  an unknown entry.

On any error it prints which entry (or file or option) and exits with code 2, having written
nothing. The new text is read back as JSON and compared with the intended catalog before it
is written, so a file that is not laid out as expected is refused, not guessed at.

Standard library only.
"""

from __future__ import annotations

import argparse
import copy
import datetime
import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "catalog" / "models.json"

CHECKS = ("templateShapes", "toolRoundTrip")
MARK_KEYS = ("llamaBuild", "date", "hardware")  # the fields of Tested, crates/models/src/catalog.rs
DATE = re.compile(r"\d{4}-\d{2}-\d{2}")
# The lines the edit looks for. The file is pretty-printed with two spaces: the "models"
# section's own line is at two, an entry's at four, its fields at six.
MODELS_OPEN = '  "models": {'
SECTION_END = ("  }", "  },")
ENTRY_END = ("    }", "    },")
TESTED_NULL = re.compile(r'      "tested": null(,?)')
SEQUENCE = re.compile(r'  "sequence": (\d+)(,?)')


class ApplyError(Exception):
    """A reason to stop. It names what to look at first: an entry, a file or an option."""

    def __init__(self, subject: str, why: str):
        super().__init__(f"{subject}: {why}")


@dataclass
class Result:
    entry: str
    computer: str
    problem: str | None  # None when the run passed
    mark: dict | None  # the three fields of `tested`, when it passed


# --- Reading the result files ---------------------------------------------------------------


def split_name(name: str) -> tuple[str, str]:
    """`qwen3.5-4b-q4km.windows.json` is ("qwen3.5-4b-q4km", "windows")."""
    entry, dot, computer = name[: -len(".json")].rpartition(".")
    if not (entry and dot and computer):
        raise ApplyError(name, "is not named <entry>.<computer>.json, for example qwen3.5-4b-q4km.windows.json")
    return entry, computer


def usable_mark(value: object) -> dict | None:
    """The `tested` object of a result, or None if it cannot be written to the catalog."""
    if not isinstance(value, dict):
        return None
    mark = {}
    for key in MARK_KEYS:
        text = value.get(key)
        if not isinstance(text, str) or not text.strip():
            return None
        mark[key] = text
    try:
        if not DATE.fullmatch(mark["date"]):
            return None
        datetime.date.fromisoformat(mark["date"])
    except ValueError:
        return None
    return mark


def read_result(path: Path, entry: str, computer: str) -> Result:
    def failed(why: str) -> Result:
        return Result(entry, computer, why, None)

    raw = path.read_bytes()
    if not raw.strip():
        return failed("the file is empty (catalog_test.py prints nothing when a check fails)")
    try:
        data = json.loads(raw)  # bytes: UTF-8, UTF-8 with a byte order mark, or UTF-16/32
    except ValueError:
        return failed("the file is not JSON")
    if not isinstance(data, dict):
        return failed("the file is not a JSON object")
    if "entry" in data and data["entry"] != entry:
        raise ApplyError(entry, f"{path.name} says it is the result for {data['entry']!r}")
    not_true = [key for key in CHECKS if data.get(key) is not True]
    if not_true:
        return failed(f"{' and '.join(not_true)} {'is' if len(not_true) == 1 else 'are'} not true")
    mark = usable_mark(data.get("tested"))
    if mark is None:
        return failed("both checks passed, but there is no usable tested object (llamaBuild, date as YYYY-MM-DD, hardware)")
    return Result(entry, computer, None, mark)


def read_results(folder: Path) -> list[Result]:
    if not folder.is_dir():
        raise ApplyError(str(folder), "is not a folder (give --results the folder of <entry>.<computer>.json files)")
    # A result is a visible file that ends in .json. A note, .DS_Store, and the hidden ._name.json
    # copies that macOS leaves beside files on a USB stick are not results.
    files = sorted(p for p in folder.iterdir() if p.name.endswith(".json") and not p.name.startswith(".") and p.is_file())
    if not files:
        raise ApplyError(str(folder), "holds no <entry>.<computer>.json files")
    results = []
    for path in files:
        entry, computer = split_name(path.name)
        results.append(read_result(path, entry, computer))
    return results


# --- Deciding what to write -----------------------------------------------------------------


def decide(models: dict, results: list[Result]) -> tuple[dict, list[str]]:
    """The marks to write (entry id to mark) and the lines that say what became of each entry,
    in the catalog's own order."""
    by_entry: dict[str, list[Result]] = {}
    for result in results:
        by_entry.setdefault(result.entry, []).append(result)
    marks: dict[str, dict] = {}
    notes: list[str] = []
    for entry, found in models.items():
        runs = by_entry.get(entry)
        if not runs:
            continue
        existing = found.get("tested")
        problems = [f"{run.computer}: {run.problem}" for run in runs if run.problem]
        if problems:
            stays = "stays null" if existing is None else "keeps the mark it has"
            notes.append(f"{entry}: not marked, {stays}. {'; '.join(problems)}")
            continue
        builds = sorted({run.mark["llamaBuild"] for run in runs})
        if len(builds) > 1:
            raise ApplyError(
                entry,
                f"the computers ran different llama.cpp builds ({' and '.join(builds)}); "
                "run the test again on the older one with the pinned build",
            )
        done = sorted(runs, key=lambda run: (run.mark["date"], run.mark["hardware"]))
        mark = {
            "llamaBuild": builds[0],
            "date": done[-1].mark["date"],
            # Two runs on the same hardware text are one entry in the list.
            "hardware": "; ".join(dict.fromkeys(run.mark["hardware"] for run in done)),
        }
        if existing is None:
            marks[entry] = mark
            notes.append(f'{entry}: marked tested on "{mark["hardware"]}", {mark["date"]}, llama.cpp {mark["llamaBuild"]}')
        elif existing == mark:
            notes.append(f"{entry}: already marked the same way, left as it is")
        else:
            raise ApplyError(entry, 'already has another "tested" mark; edit it by hand if a new run should replace it')
    not_run = [entry for entry, found in models.items() if entry not in by_entry and found.get("tested") is None]
    if not_run:
        notes.append(f"no result for: {', '.join(not_run)} (they stay null)")
    return marks, notes


# --- Editing the text -----------------------------------------------------------------------


def body(line: str) -> str:
    """A line without its carriage return: the file may use CRLF."""
    return line[:-1] if line.endswith("\r") else line


def line_end(line: str) -> str:
    return "\r" if line.endswith("\r") else ""


def models_section(lines: list[str]) -> tuple[int, int]:
    start = next((i for i, line in enumerate(lines) if body(line) == MODELS_OPEN), None)
    if start is None:
        raise ApplyError("models", f"the catalog has no line {MODELS_OPEN!r}: the file is edited as text and keeps its layout")
    end = next((i for i in range(start + 1, len(lines)) if body(lines[i]) in SECTION_END), None)
    if end is None:
        raise ApplyError("models", "the catalog's models section does not end with a line of two spaces and a brace")
    return start, end


def tested_line(lines: list[str], start: int, end: int, entry: str) -> tuple[int, str]:
    """The index of the entry's `"tested": null` line, and the comma it ends with ("" or ",").
    It is searched between the entry's own first and last line, so an entry that is marked
    already can never lend its neighbour's null."""
    head = f"    {json.dumps(entry, ensure_ascii=False)}: {{"
    first = next((i for i in range(start + 1, end) if body(lines[i]) == head), None)
    if first is None:
        raise ApplyError(entry, f"has no line {head!r} in the catalog's models section")
    last = next((i for i in range(first + 1, end) if body(lines[i]) in ENTRY_END), None)
    if last is None:
        raise ApplyError(entry, "is not closed by a line of four spaces and a brace")
    for i in range(first + 1, last):
        found = TESTED_NULL.fullmatch(body(lines[i]))
        if found:
            return i, found.group(1)
    raise ApplyError(entry, 'has no \'      "tested": null\' line of its own')


def mark_lines(mark: dict, comma: str, eol: str) -> list[str]:
    """`"tested": {...}` at six spaces, as json.dumps writes it with two-space steps."""
    dumped = json.dumps(mark, indent=2, ensure_ascii=False).split("\n")
    lines = ['      "tested": ' + dumped[0]] + ["      " + line for line in dumped[1:]]
    lines[-1] += comma
    return [line + eol for line in lines]


def sequence_line(lines: list[str], current: int) -> tuple[int, str]:
    for i, line in enumerate(lines):
        found = SEQUENCE.fullmatch(body(line))
        if found and int(found.group(1)) == current:
            return i, found.group(2)
    raise ApplyError("sequence", f'the catalog has no line \'  "sequence": {current}\'')


def edit(text: str, marks: dict, sequence: int | None, current: int | None) -> str:
    lines = text.split("\n")  # a CRLF file keeps its "\r" on each line
    replace: dict[int, list[str]] = {}
    if marks:
        start, end = models_section(lines)
        for entry, mark in marks.items():
            i, comma = tested_line(lines, start, end, entry)
            replace[i] = mark_lines(mark, comma, line_end(lines[i]))
    if sequence is not None and sequence != current:
        i, comma = sequence_line(lines, current)
        replace[i] = [f'  "sequence": {sequence}{comma}{line_end(lines[i])}']
    out: list[str] = []
    for i, line in enumerate(lines):
        out.extend(replace.get(i, [line]))
    return "\n".join(out)


def check_edit(old: dict, text: str, marks: dict, sequence: int | None) -> None:
    """The new text must parse and hold the old catalog with exactly the intended changes."""
    expected = copy.deepcopy(old)
    for entry, mark in marks.items():
        expected["models"][entry]["tested"] = mark
    if sequence is not None:
        expected["sequence"] = sequence
    try:
        new = json.loads(text)
    except ValueError as e:
        raise ApplyError("the catalog", f"the edited text is not valid JSON ({e}); nothing was written")
    if new != expected:
        raise ApplyError("the catalog", "the edited text is not the old catalog plus the intended changes; nothing was written")


def apply(text: str, results: list[Result], sequence: int | None) -> tuple[str, list[str]]:
    """The catalog text with the marks and the sequence written in, and the lines that report
    what was done. Raises ApplyError before anything is changed."""
    try:
        doc = json.loads(text)
    except ValueError as e:
        raise ApplyError("the catalog", f"is not valid JSON ({e})")
    models = doc.get("models") if isinstance(doc, dict) else None
    if not isinstance(models, dict):
        raise ApplyError("models", "the catalog has no models section")
    unknown = sorted({result.entry for result in results if result.entry not in models})
    if unknown:
        raise ApplyError(
            ", ".join(unknown),
            "is not an entry of the catalog's models section (only chat models are marked here, "
            "not Studio, voice or dictation entries)",
        )
    marks, notes = decide(models, results)
    current = doc.get("sequence")
    if sequence is not None:
        if not isinstance(current, int) or isinstance(current, bool):
            raise ApplyError("sequence", 'the catalog has no whole number under "sequence" to raise')
        if sequence < current:
            raise ApplyError(
                "sequence",
                f"{sequence} is lower than the catalog's {current}: the sequence only goes up. "
                f"Give the new number (for example {current + 1}), not an increment",
            )
        notes.append(f"sequence: {current} -> {sequence}" if sequence != current else f"sequence: stays {current}")
    new_text = edit(text, marks, sequence, current)
    check_edit(doc, new_text, marks, sequence)
    return new_text, notes


# --- Command line ---------------------------------------------------------------------------


def write_stdout(text: str) -> None:
    """The file's own bytes: no line-ending change on the way out (a Windows console turns
    \\n into \\r\\n in text mode), and no console encoding to trip over."""
    out = sys.stdout
    if hasattr(out, "buffer"):
        out.flush()
        out.buffer.write(text.encode("utf-8"))
        out.buffer.flush()
    else:
        out.write(text)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Write the results of scripts/catalog_test.py into catalog/models.json as text.",
        epilog="Exit code 2 on any error, naming the entry; then nothing is written.",
    )
    parser.add_argument(
        "--results", required=True, metavar="FOLDER", help="the folder of <entry>.<computer>.json files catalog_test.py printed"
    )
    parser.add_argument(
        "--sequence", type=int, metavar="N", help="write N as the catalog's new sequence (not an increment; not lower than now)"
    )
    parser.add_argument(
        "--dry-run", action="store_true", help="write nothing: print the new file to stdout and the report to stderr"
    )
    parser.add_argument(
        "--catalog", default=str(CATALOG), metavar="FILE", help="the catalog to edit (default: catalog/models.json of this repository)"
    )
    args = parser.parse_args(argv)
    catalog = Path(args.catalog)
    try:
        try:
            text = catalog.read_bytes().decode("utf-8")
        except (OSError, UnicodeDecodeError) as e:
            raise ApplyError(str(catalog), f"cannot be read as UTF-8 text ({e})")
        results = read_results(Path(args.results))
        new_text, notes = apply(text, results, args.sequence)
        if args.dry_run:
            write_stdout(new_text)
            done = "dry run: nothing was written"
        elif new_text == text:
            done = f"{catalog}: no change"
        else:
            catalog.write_bytes(new_text.encode("utf-8"))
            done = f"wrote {catalog}"
        for line in [*notes, done]:
            print(line, file=sys.stderr)
    except (ApplyError, OSError) as e:
        print(f"catalog_apply_tested: error: {e}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
