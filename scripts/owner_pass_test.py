#!/usr/bin/env python3
"""Tests for scripts/owner_pass.py, which writes docs/dev/0.5.0/owner-pass.md.

They check that every numbered item and checkbox of the owner checklists gets one row with a
unique id, that the id names the checklist and the section, that a table with an answer in it
is never overwritten (exit 2, file unchanged), and that the three real checklists parse.

    python3 -I scripts/owner_pass_test.py

Standard library only.
"""

import contextlib
import io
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


def quiet(call):
    """Run a call with its printed messages hidden; return what it returned."""
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        return call()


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

    def test_a_pipe_in_an_item_does_not_break_the_table(self):
        rows = op.checklist_rows("0.9.9", "## Mac\n\n1. Run `a|b` now\n")
        line = op.render(rows).splitlines()[-1]
        self.assertIn("`a\\|b`", line)
        self.assertEqual(len(op.cells(line)), 6)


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
        return op.render(op.checklist_rows("0.9.9", FIXTURE))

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

    def test_an_unanswered_file_is_regenerated(self):
        self.out.write_text("# an old, empty table\n", encoding="utf-8")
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
        self.assertEqual(len({row.id for row in rows}), len(rows), "ids are unique across the three")
        table_rows = [line for line in op.render(rows).splitlines() if line.startswith("| 0")]
        self.assertEqual(len(table_rows), len(rows), "one table row per item")


if __name__ == "__main__":
    unittest.main()
