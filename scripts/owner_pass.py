#!/usr/bin/env python3
"""Writes the owner pass table: one row for every item of the owner checklists.

    python3 -I scripts/owner_pass.py --out docs/dev/0.5.0/owner-pass.md

It reads the owner checklists of 0.0.6, 0.0.7 and 0.1.0 and writes a Markdown table with one
row for every numbered item (`1. ...`) and every checkbox (`- [ ] ...`), in file order. The
columns are Id, Item, Windows, Mac, Date and Note; the last four are left empty for the owner
to fill in by hand.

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
TITLE = (
    "# Owner pass for 0.5.0\n\n"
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

    Only the rows after the column names count, so the words above the table (a header with its
    own small table, say PASS and FAIL) are never taken for an answer. A file without the column
    names has no table this script wrote, so there only the rows with a generated id count."""
    rows = [cells(line) for line in table.splitlines() if line.lstrip().startswith("|")]
    rows = [row for row in rows if not is_separator(row)]
    names = [index for index, row in enumerate(rows) if row[:2] == ["Id", "Item"]]
    if not names:
        return any(ROW_ID.match(row[0]) and any(row[2:]) for row in rows)
    return any(any(row[2:]) for row in rows[names[0] + 1:])


def render(rows: list[Row]) -> str:
    """The whole file: the title, then the table with its four answer cells empty."""
    lines = [TITLE, "", "| " + " | ".join(COLUMNS) + " |", "|" + "---|" * len(COLUMNS)]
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
