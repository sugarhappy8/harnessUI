#!/usr/bin/env python3
"""Tests for scripts/owner_pass.py, which writes docs/dev/0.5.0/owner-pass.md.

They check that every numbered item and checkbox of the owner checklists gets one row with a
unique id, that the id names the checklist and the section, that a table with an answer in it
is never overwritten (exit 2, file unchanged), that the three real checklists parse, and that
the written file starts with its "How to answer" block and the order of the pass (F2.2).

    python3 -I scripts/owner_pass_test.py

Standard library only.
"""

import contextlib
import io
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import owner_pass as op  # noqa: E402

FIXTURE = """# 0.9.9: a made-up checklist

Intro text that is not an item.

## Windows PC (Radeon RX 9070 XT)

1. *Use the graphics card*: try *All of it*, each with *Apply and restart* → it loads.
2. **Bold start.** Then the rest of the line.
3. A third item.
4. A fourth item.
5. A fifth item.

## Mac (16 GB, Apple silicon)

1. The Mac's first item.

## Either computer

1. A shared item.
"""


# The first words under the title of the written file. Typed out here, not read from the script,
# so that rewording it by accident fails a test.
HOW_TO_ANSWER = "How to answer: write PASS, FAIL, or SKIP:<reason> in the Windows and Mac columns."


def quiet(call):
    """Run a call with its printed messages hidden; return what it returned."""
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        return call()


def real_rows():
    """The rows of the three real checklists, in table order."""
    rows = []
    for version, path in op.CHECKLISTS:
        rows += op.checklist_rows(version, path.read_text(encoding="utf-8"))
    return rows


class TheRows(unittest.TestCase):
    def test_every_numbered_item_gets_one_row(self):
        rows = op.checklist_rows("0.9.9", FIXTURE)
        self.assertEqual(len(rows), 7)
        self.assertEqual(sum(1 for row in rows if row.kind == "number"), 7)
        self.assertEqual(sum(1 for row in rows if "-windows-" in row.id), 5)
        self.assertEqual(len({row.id for row in rows}), len(rows), "ids are unique")

    def test_sections_are_named_in_the_id(self):
        ids = [row.id for row in op.checklist_rows("0.9.9", FIXTURE)]
        self.assertTrue(all(e.startswith("099-") for e in ids), ids)
        self.assertTrue(all("win" in i for i in ids[:5]), ids)
        self.assertIn("mac", ids[5])
        self.assertIn("either", ids[6])

    def test_checkbox_bullets_are_rows_too(self):
        text = (
            "## Before you tag v0.1.0\n\n"
            "- [ ] **The benchmark is applied.** The **Results** table.\n"
            "- A plain bullet, not an owner item.\n"
            "- [x] A ticked box still counts.\n"
            "- [ ] The third box\n"
        )
        rows = op.checklist_rows("0.1.0", text)
        self.assertEqual([row.id for row in rows], ["010-before-1", "010-before-2", "010-before-3"])
        self.assertEqual({row.kind for row in rows}, {"box"})
        self.assertEqual(rows[0].text, "The benchmark is applied. The Results table.")

    def test_two_sections_with_the_same_first_word_get_different_ids(self):
        text = "## Local benchmark (do this first)\n\n1. One.\n\n## Local real runs\n\n1. Two.\n"
        rows = op.checklist_rows("0.1.0", text)
        self.assertEqual([row.id for row in rows], ["010-local-1", "010-local-real-1"])

    def test_the_same_heading_twice_still_gives_unique_ids(self):
        text = "## Mac\n\n1. a\n2. b\n\n## Mac\n\n1. c\n"
        rows = op.checklist_rows("0.9.9", text)
        self.assertEqual([row.id for row in rows], ["099-mac-1", "099-mac-2", "099-mac-2-1"])

    def test_the_text_loses_its_bold_and_is_cut_at_90_characters(self):
        plain = ("Bold " + "word " * 40).strip()
        rows = op.checklist_rows("0.9.9", "## Mac\n\n1. **Bold** " + "word " * 40 + "\n")
        self.assertEqual(rows[0].text, plain[:90].rstrip() + "...")
        self.assertNotIn("**", rows[0].text)
        short = op.checklist_rows("0.9.9", "## Mac\n\n1. **Short** one.\n")
        self.assertEqual(short[0].text, "Short one.")

    def test_the_text_loses_its_italic_marks_too(self):
        text = "## Mac\n\n1. *Use the graphics card*: try *All of it*, each with\n   *Apply and restart* → it loads.\n"
        rows = op.checklist_rows("0.9.9", text)
        self.assertEqual(rows[0].text, "Use the graphics card: try All of it, each with")

    def test_an_italic_span_cut_by_the_limit_leaves_no_star(self):
        rows = op.checklist_rows("0.9.9", "## Mac\n\n1. " + "word " * 17 + "*an italic span that runs past the cut*\n")
        self.assertTrue(rows[0].text.endswith("..."), rows[0].text)
        self.assertNotIn("*", rows[0].text)

    def test_a_pipe_in_an_item_does_not_break_the_table(self):
        rows = op.checklist_rows("0.9.9", "## Mac\n\n1. Run `a|b` now\n")
        line = op.render(rows).splitlines()[-1]
        self.assertIn("`a\\|b`", line)
        self.assertEqual(len(op.cells(line)), 6)


class TheTableRows(unittest.TestCase):
    def test_the_outer_bars_are_optional(self):
        self.assertEqual(op.cells("| a | b |"), ["a", "b"])
        self.assertEqual(op.cells("| a | b"), ["a", "b"])
        self.assertEqual(op.cells("a | b |"), ["a", "b"])
        self.assertEqual(op.cells("| a | b \\| c |"), ["a", "b \\| c"])


class TheHeader(unittest.TestCase):
    """The words above the table: how to answer, then the order of the pass (F2.2)."""

    def written(self):
        """The lines of the file the script writes from the three real checklists."""
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "owner-pass.md"
            self.assertEqual(quiet(lambda: op.run(out)), 0)
            return out.read_text(encoding="utf-8").splitlines()

    def above_the_table(self):
        """The written lines before the table's column names."""
        lines = self.written()
        return lines[: next(i for i, line in enumerate(lines) if line.startswith("| Id |"))]

    def groups(self):
        """The text of each `- Group N` note above the table, by N: its line and its indented lines."""
        found, current = {}, None
        for line in self.above_the_table():
            match = re.match(r"- Group (\d)\b", line)
            if match:
                current = match.group(1)
                found[current] = [line]
            elif current and line.startswith(" "):
                found[current].append(line)
            else:
                current = None
        return {number: "\n".join(text) for number, text in found.items()}

    def test_the_how_to_answer_block_is_at_the_top_of_the_written_file(self):
        lines = self.written()
        self.assertTrue(lines[0].startswith("# "), "the title is the first line")
        self.assertEqual(lines[1], "")
        self.assertEqual(lines[2], HOW_TO_ANSWER, "the block is the first thing under the title")

    def test_the_how_to_answer_block_does_not_depend_on_the_rows(self):
        for rows in (op.checklist_rows("0.9.9", FIXTURE), []):
            self.assertEqual(op.render(rows).splitlines()[2], HOW_TO_ANSWER)

    def test_the_three_groups_follow_the_block_in_order_before_the_table(self):
        above = self.above_the_table()
        self.assertIn(HOW_TO_ANSWER, above)
        numbers = [m.group(1) for m in (re.match(r"- Group (\d)\b", line) for line in above) if m]
        self.assertEqual(numbers, ["1", "2", "3"])
        first_group = next(i for i, line in enumerate(above) if line.startswith("- Group 1"))
        self.assertGreater(first_group, above.index(HOW_TO_ANSWER))

    def test_group_one_names_its_first_week_items(self):
        one = self.groups().get("1", "")
        for words in (
            "Voice", "0.4.0 to 0.4.1", "Refresh catalog", "Applications folder", "Studio", "RX 9070 XT",
            "Computer use", "CUDA", "ROCm", "picture", "SKIP", "`007-computer-`", "`010-local-real-`",
        ):
            self.assertIn(words, one)

    def test_groups_two_and_three_name_their_rows_and_never_ask_for_a_key(self):
        groups = self.groups()
        for words in ("`006-windows-`", "`006-mac-`", "`006-either-`"):
            self.assertIn(words, groups.get("2", ""))
        three = groups.get("3", "")
        for words in ("`007-`", "`010-`", "SKIP", "Never paste a key"):
            self.assertIn(words, three)

    def test_the_notes_name_only_real_rows_and_leave_no_row_out(self):
        notes = "\n".join(self.above_the_table())
        named = re.findall(r"`(0\d\d-[a-z0-9-]*)`", notes)
        ids = [row.id for row in real_rows()]
        self.assertTrue(named, "the notes name the rows of each group by their ids")
        for prefix in named:
            self.assertTrue(any(i.startswith(prefix) for i in ids), f"no row id begins {prefix}")
        for row_id in ids:
            self.assertTrue(any(row_id.startswith(prefix) for prefix in named), f"{row_id} is in no group")

    def test_every_file_the_notes_name_exists_and_every_item_without_a_row_has_an_id(self):
        notes = "\n".join(self.above_the_table())
        for path in re.findall(r"`([\w./-]+\.md)`", notes):
            self.assertTrue((op.ROOT / path).is_file(), f"the notes name {path}, which is not there")
        one = self.groups().get("1", "")
        for row_id in ("g1-voice", "g1-update", "g1-cuda", "g1-rocm", "g1-drop"):
            self.assertIn(f"`{row_id}`", one)

    def test_the_words_of_the_header_are_not_an_answer(self):
        # The header says PASS, FAIL and SKIP in plain lines. None of them may protect the file.
        self.assertFalse(op.has_answer(op.render(real_rows())))
        self.assertFalse(op.has_answer(op.render(op.checklist_rows("0.9.9", FIXTURE))))
        self.assertFalse(any(line.lstrip().startswith("|") for line in self.above_the_table()))

    def test_a_written_file_with_an_answer_is_still_never_overwritten(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "owner-pass.md"
            self.assertEqual(quiet(lambda: op.run(out)), 0)
            lines = out.read_text(encoding="utf-8").splitlines()
            first = next(i for i, line in enumerate(lines) if line.startswith("| 006-windows-1 |"))
            lines[first] = lines[first].replace("| | | | |", "| PASS | | | |", 1)
            out.write_text("\n".join(lines) + "\n", encoding="utf-8")
            before = out.read_bytes()
            self.assertEqual(quiet(lambda: op.run(out)), 2)
            self.assertEqual(out.read_bytes(), before)


class TheFile(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        checklist = self.dir / "owner-checklist.md"
        checklist.write_text(FIXTURE, encoding="utf-8")
        self.checklists = [("0.9.9", checklist)]
        self.out = self.dir / "owner-pass.md"

    def tearDown(self):
        self.tmp.cleanup()

    def table(self):
        """The table the script writes for FIXTURE, with every answer cell empty."""
        return op.render(op.checklist_rows("0.9.9", FIXTURE))

    def first_row(self):
        """The first data row of that table: Windows item 1."""
        return next(line for line in self.table().splitlines() if line.startswith("| 099-windows-1 |"))

    def answered(self, row_id, column, text):
        """That table with `text` typed into one cell of one row: 2 is Windows, 3 Mac, 4 Date, 5 Note."""
        lines = []
        for line in self.table().splitlines():
            if line.startswith(f"| {row_id} |"):
                parts = line[1:-1].split("|")  # the six cells, between the outer bars
                parts[column] = f" {text} "
                line = "|" + "|".join(parts) + "|"
            lines.append(line)
        return "\n".join(lines) + "\n"

    def assert_refused(self, text):
        """With `text` in the file, a run exits 2 and leaves every byte as it was."""
        self.out.write_bytes(text.encode("utf-8"))
        before = self.out.read_bytes()
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 2)
        self.assertEqual(self.out.read_bytes(), before)

    def test_an_answered_file_is_never_overwritten(self):
        self.out.write_text(self.table().replace("| | | | |", "| PASS | | | |", 1), encoding="utf-8")
        before = self.out.read_bytes()
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 2)
        self.assertEqual(self.out.read_bytes(), before)

    def test_a_skip_or_a_note_is_an_answer_too(self):
        self.out.write_text(self.table().replace("| | | | |", "| | | | SKIP:no card |", 1), encoding="utf-8")
        before = self.out.read_bytes()
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 2)
        self.assertEqual(self.out.read_bytes(), before)

    def test_an_answer_in_any_answer_cell_protects_the_file(self):
        for column, name in ((2, "Windows"), (3, "Mac"), (4, "Date"), (5, "Note")):
            with self.subTest(cell=name):
                self.assert_refused(self.answered("099-either-1", column, "PASS"))

    def test_an_answer_typed_after_the_last_bar_protects_the_file(self):
        first = self.first_row()
        self.assert_refused(self.table().replace(first, first + " looked fine", 1))

    def test_an_answer_in_a_row_with_no_closing_bar_protects_the_file(self):
        first = self.first_row()
        self.assert_refused(self.table().replace(first, first[:-1] + "looked fine", 1))
        self.assert_refused(self.table() + "| 006-windows-1 | text | PASS")

    def test_a_row_the_owner_added_protects_the_file(self):
        for added in ("| w1 | text | PASS | | | |", "| extra-1 | x | | | Done | |"):
            with self.subTest(row=added):
                self.assert_refused(self.table() + added + "\n")

    def test_the_header_and_its_own_table_do_not_count_as_answers(self):
        header = (
            "| Word | Meaning | Example |\n"
            "|---|---|---|\n"
            "| PASS | it worked | PASS |\n"
            "| FAIL | it did not | FAIL |\n"
            "\n"
        )
        self.out.write_text(header + self.table(), encoding="utf-8")
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 0)
        self.assertEqual(self.out.read_text(encoding="utf-8"), self.table())

    def test_a_table_whose_column_names_are_gone_still_protects_its_answers(self):
        kept = [
            line for line in self.answered("099-mac-1", 3, "PASS").splitlines()
            if not line.startswith(("| Id |", "|---"))
        ]
        self.assert_refused("\n".join(kept) + "\n")

    def test_a_table_without_its_column_names_and_no_answers_is_regenerated(self):
        kept = [line for line in self.table().splitlines() if not line.startswith(("| Id |", "|---"))]
        self.out.write_text("\n".join(kept) + "\n", encoding="utf-8")
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 0)
        self.assertEqual(self.out.read_text(encoding="utf-8"), self.table())

    def test_crlf_line_endings_and_a_byte_order_mark_do_not_hide_an_answer(self):
        answered = self.answered("099-mac-1", 3, "PASS")
        self.assert_refused(answered.replace("\n", "\r\n"))
        self.assert_refused("﻿" + answered)

    def test_a_second_run_after_an_answer_changes_nothing(self):
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 0)
        self.assert_refused(self.answered("099-windows-1", 2, "PASS"))

    def test_an_unanswered_file_is_regenerated(self):
        self.out.write_text(self.table(), encoding="utf-8")
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 0)
        self.assertEqual(self.out.read_text(encoding="utf-8"), self.table())

    def test_an_empty_file_is_regenerated(self):
        self.out.write_text("", encoding="utf-8")
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 0)
        self.assertEqual(self.out.read_text(encoding="utf-8"), self.table())

    def test_a_file_that_is_not_plain_text_is_not_overwritten(self):
        self.out.write_bytes(b"\xff\xfe\x00not utf-8")
        before = self.out.read_bytes()
        self.assertEqual(quiet(lambda: op.run(self.out, self.checklists)), 2)
        self.assertEqual(self.out.read_bytes(), before)


class TheRealChecklists(unittest.TestCase):
    def test_the_real_checklists_parse(self):
        # 0.0.6: 100 numbered items; 0.0.7: 56; 0.1.0: 22 numbered and 6 checkboxes.
        expected = (("0.0.6", 100, 0), ("0.0.7", 56, 0), ("0.1.0", 22, 6))
        rows = []
        for version, numbered, boxes in expected:
            path = dict(op.CHECKLISTS)[version]
            found = op.checklist_rows(version, path.read_text(encoding="utf-8"))
            self.assertGreaterEqual(sum(1 for row in found if row.kind == "number"), numbered, version)
            self.assertGreaterEqual(sum(1 for row in found if row.kind == "box"), boxes, version)
            rows += found
        ids = {row.id for row in rows}
        self.assertEqual(len(ids), len(rows), "ids are unique across the three")
        table_rows = [line for line in op.render(rows).splitlines() if line.startswith("| 0")]
        self.assertEqual(len(table_rows), len(rows), "one table row per item")
        for known in ("006-windows-1", "006-mac-12", "007-computer-14", "010-local-8", "010-local-real-1", "010-before-6"):
            self.assertIn(known, ids)
        # The `###` headings are not sections: the 0.1.0 ids come from its `##` headings only.
        sections_010 = {re.sub(r"-\d+$", "", i) for i in ids if i.startswith("010-")}
        self.assertEqual(sections_010, {"010-before", "010-local", "010-local-real", "010-cloud"})
        self.assertFalse(any("*" in row.text for row in rows), "no italic marks are left in an item")

    def test_the_written_file_has_no_carriage_returns(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "owner-pass.md"
            self.assertEqual(quiet(lambda: op.run(out)), 0)
            data = out.read_bytes()
        self.assertNotIn(b"\r", data, "the owner runs this on Windows, where text mode adds carriage returns")
        self.assertTrue(data.endswith(b"\n"))


if __name__ == "__main__":
    unittest.main()
