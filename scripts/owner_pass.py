#!/usr/bin/env python3
"""Writes the owner pass table: one row for every item of the owner checklists.

    python3 -I scripts/owner_pass.py --out docs/dev/0.5.0/owner-pass.md

It reads the owner checklists of 0.0.6, 0.0.7 and 0.1.0 and writes a Markdown file. The file
starts with its title, then a "How to answer" block (what to write in the Windows and Mac
columns) with a few helper notes, then the order of the pass in three groups, and then a table
with one row for every numbered item (`1. ...`) and every checkbox (`- [ ] ...`), in file order.
The columns are Id, Item, Windows, Mac, Date and Note; the last four are left empty for the
owner to fill in by hand.

- Id: `<checklist>-<section>-<n>`. The checklist is its version without the dots (006, 007,
  010). The section is the first word of the nearest `## ` heading, in lower case. A second
  section of the same checklist with the same first word takes its first two words instead
  (010-local-1 and 010-local-real-1); if that is taken too, a number is added. `n` counts the
  rows of the section from 1.
- Item: the item's first line without its number and without bold or italic marks, cut to 90
  characters with "..." added when it was cut. A `|` in it is written `\\|`.

A table that has anything in the Windows, Mac, Date or Note cell of a row is never overwritten,
whatever the row's id, so a row the owner added counts too. The same goes for a file that is
not plain UTF-8 text. The script says so and exits 2, changing nothing. Other failures exit 1.
Usage errors exit 2, as argparse does.

Standard library only.
"""

from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The owner checklists the pass covers, with the version each one is for, in table order.
CHECKLISTS = (
    ("0.0.6", ROOT / "docs" / "dev" / "0.0.6" / "owner-checklist.md"),
    ("0.0.7", ROOT / "docs" / "dev" / "0.0.7" / "owner-checklist.md"),
    ("0.1.0", ROOT / "docs" / "dev" / "0.1.0" / "owner-checklist.md"),
)

COLUMNS = ("Id", "Item", "Windows", "Mac", "Date", "Note")
TEXT_LIMIT = 90
TITLE = "# Owner pass for 0.5.0"

# The first thing under the title. Nothing else comes between them, and no line of the words
# above the table starts with a bar, so none of them can be taken for a row of the table.
HOW_TO_ANSWER = "How to answer: write PASS, FAIL, or SKIP:<reason> in the Windows and Mac columns."

# What each answer means and where to write it. HOW_TO_ANSWER keeps `<reason>` as plain text, as
# it was asked for; a viewer that renders Markdown drops that as an unknown tag, so the notes
# repeat `SKIP:<reason>` in a code span.
ANSWER_NOTES = (
    "- `PASS`: it did what the row says.",
    "- `FAIL`: it did not, or something else went wrong. Write one sentence in the Note column "
    "about what happened. Do not fix it yourself.",
    "- `SKIP:<reason>`: you did not try it, for example `SKIP:no NVIDIA card`.",
    "- A row that is about one computer only: write `n/a` in the other computer's column.",
    "- Date: the day you tried the row.",
    "- Write every answer inside the table. The script only reads the table, so an answer written "
    "anywhere else is not kept safe if the script is run again. An item that has no row gets a "
    "new row at the end of the table (copy the last row). Use the id given below, or one of your "
    "own.",
    "- Words only. Never put a recording, a key or a password in this file.",
)

# The order of the pass: the groups of F2.3. A row is named by the start of its id (see
# `checklist_rows`), a backticked prefix such as `006-windows-`; the test reads each one and
# checks that a row has it, and that every row is in some group. The first-week items that no
# checklist has (Voice, the update, the graphics card downloads, the picture drop) have no row,
# so each names the id of the row to add.
ORDER_OF_THE_PASS = (
    "The order of the pass. A name such as `006-windows-` stands for every row whose id starts "
    'with it. When a group is finished, tell local Claude Code "triage F2".',
    "",
    "- Group 1, the first week: every item gets an answer.",
    "  - Voice, on both computers (no row: add `g1-voice`). Get a suggested voice model, read a "
    "short text aloud, make a voice from a recording of about 10 seconds (only a model that "
    "clones voices can do this) and save a clip.",
    "  - The update from 0.4.0 to 0.4.1, made inside the app, on both computers (no row: add "
    "`g1-update`). It includes Settings > General > Model catalog > Refresh catalog. On the Mac "
    "the app must be in the Applications folder.",
    "  - Studio on the Windows PC with the RX 9070 XT: make a picture and a 2-second video. Its "
    "rows are the `010-local-real-` rows; answer them in the Windows column.",
    "  - Computer use, the clicks and the typing. Its rows are the `007-computer-` rows. On the "
    "Mac, the same steps with TextEdit go in the Mac column.",
    "  - The NVIDIA graphics card (CUDA) and AMD graphics card (ROCm) downloads (no rows: add "
    "`g1-cuda` and `g1-rocm`). This PC has no NVIDIA card, so write `SKIP:no NVIDIA card` for "
    "CUDA.",
    "  - Dropping a picture into the app on Windows (no row: add `g1-drop`). It is the item "
    '"The Windows picture drop is untried on real machines" under "Before release" in '
    "`docs/dev/0.1.0/follow-ups.md`.",
    "- Group 2, the 0.0.6 checklist: the `006-windows-` rows on the Windows PC, then the "
    "`006-mac-` rows on the Mac. The `006-either-` rows can be tried on either computer, or on "
    "both.",
    "- Group 3, the 0.0.7 checklist, then the 0.1.0 checklist: the `007-` rows, then the `010-` "
    "rows. The cloud rows (`007-cloud-` and `010-cloud-`) need your own API keys. With none, "
    "write `SKIP:no API key`. Never paste a key into this file.",
    "",
    "By the end of the pass no row is empty: a row you did not try says `SKIP:<reason>`.",
)

ABOUT = (
    "One row for every numbered item and checkbox of the owner checklists for 0.0.6, 0.0.7 and "
    "0.1.0. `scripts/owner_pass.py` wrote this table, and it refuses to write over a table that "
    "has an answer in its Windows, Mac, Date or Note cell."
)

HEADING = re.compile(r"^## (.+)$")
ITEM = re.compile(r"^(?:(\d+)\. |- \[[ xX]\] )(.+)$")
ROW_ID = re.compile(r"^\d+-")
UNESCAPED_BAR = re.compile(r"(?<!\\)\|")
SEPARATOR_CELL = re.compile(r":?-+:?")


@dataclass(frozen=True)
class Row:
    id: str
    kind: str  # "number" for `1. ...`, "box" for `- [ ] ...`
    text: str


def section_slug(heading: str, used: set[str]) -> str:
    """A short name for a `## ` heading that no earlier heading of its checklist has."""
    words = re.findall(r"[a-z0-9]+", heading.lower()) or ["section"]
    for candidate in ("-".join(words[:1]), "-".join(words[:2])):
        if candidate not in used:
            used.add(candidate)
            return candidate
    base = "-".join(words[:2])
    number = 2
    while f"{base}-{number}" in used:
        number += 1
    used.add(f"{base}-{number}")
    return f"{base}-{number}"


def item_text(body: str) -> str:
    """The item's first line without bold or italic marks, cut to TEXT_LIMIT characters.

    The checklists use a single `*` only for italics, never in a code span, so every `*` goes."""
    plain = " ".join(body.replace("**", "").replace("*", "").split())
    if len(plain) > TEXT_LIMIT:
        return plain[:TEXT_LIMIT].rstrip() + "..."
    return plain


def checklist_rows(version: str, text: str) -> list[Row]:
    """The rows of one checklist, in file order."""
    key = version.replace(".", "")
    used = {"top"}  # the name for items above the first `## ` heading
    section = "top"
    count = 0
    rows: list[Row] = []
    for line in text.splitlines():
        heading = HEADING.match(line)
        if heading:
            section = section_slug(heading.group(1), used)
            count = 0
            continue
        item = ITEM.match(line)
        if item:
            count += 1
            kind = "number" if item.group(1) else "box"
            rows.append(Row(f"{key}-{section}-{count}", kind, item_text(item.group(2))))
    return rows


def cells(line: str) -> list[str]:
    """The cells of a table row. The outer bars are optional; a `\\|` inside a cell is part of it."""
    body = line.strip()
    if body.startswith("|"):
        body = body[1:]
    if body.endswith("|") and not body.endswith("\\|"):
        body = body[:-1]
    return [part.strip() for part in UNESCAPED_BAR.split(body)]


def is_separator(parts: list[str]) -> bool:
    """True for the `|---|---|` row under the column names."""
    return all(SEPARATOR_CELL.fullmatch(part) for part in parts)


def has_answer(table: str) -> bool:
    """True when a row of the table has anything in a cell from Windows on, whatever its id.

    Only the rows after the column names count, so the words above the table (the How to answer
    block says PASS, FAIL and SKIP; a header may have a small table of its own) are never taken
    for an answer. A file without the column names has no table this script wrote, so there only
    the rows with a generated id count."""
    rows = [cells(line) for line in table.splitlines() if line.lstrip().startswith("|")]
    rows = [row for row in rows if not is_separator(row)]
    names = [index for index, row in enumerate(rows) if row[:2] == ["Id", "Item"]]
    if not names:
        return any(ROW_ID.match(row[0]) and any(row[2:]) for row in rows)
    return any(any(row[2:]) for row in rows[names[0] + 1:])


def render(rows: list[Row]) -> str:
    """The whole file: the title, how to answer, the order of the pass, then the table with its
    four answer cells empty."""
    lines = [TITLE, "", HOW_TO_ANSWER, "", *ANSWER_NOTES, "", *ORDER_OF_THE_PASS, "", ABOUT, ""]
    lines += ["| " + " | ".join(COLUMNS) + " |", "|" + "---|" * len(COLUMNS)]
    for row in rows:
        text = row.text.replace("|", "\\|")
        lines.append(f"| {row.id} | {text} |" + " |" * (len(COLUMNS) - 2))
    return "\n".join(lines) + "\n"


def run(out: Path, checklists=CHECKLISTS) -> int:
    """Write the table to `out`, unless `out` already has an answer in it. Returns the exit code."""
    rows: list[Row] = []
    for version, path in checklists:
        rows += checklist_rows(version, path.read_text(encoding="utf-8"))
    if out.exists():
        try:
            answered = has_answer(out.read_text(encoding="utf-8"))
        except UnicodeDecodeError:
            answered = True
        if answered:
            print(
                f"owner_pass: {out} has answers in it, or is not plain UTF-8 text, so it was not "
                "overwritten. Move it away to make a new table.",
                file=sys.stderr,
            )
            return 2
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(render(rows), encoding="utf-8", newline="\n")
    print(f"owner_pass: wrote {len(rows)} rows to {out}")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Write the owner pass table from the owner checklists.")
    parser.add_argument(
        "--out", required=True, type=Path,
        help="the table to write, for example docs/dev/0.5.0/owner-pass.md",
    )
    args = parser.parse_args(argv)
    try:
        return run(args.out)
    except OSError as error:
        print(f"owner_pass: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
