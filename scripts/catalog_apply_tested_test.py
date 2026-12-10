#!/usr/bin/env python3
"""Tests for scripts/catalog_apply_tested.py, which writes the results of
scripts/catalog_test.py into catalog/models.json as text (0.5.0, F3.1).

Most tests use a small made-up catalog that has the real file's layout (two-space indent,
entries at four spaces, `"tested": null,` at six) and result files in a temporary folder.
The one test that reads the real catalog only runs `--dry-run` on it.

The first seven tests are the ones the plan names. The rest pin what the helper does with
the cases the plan leaves open: files that are not what they say, a mark that is already
there, and a sequence that would go down. In every one of them the helper stops with exit
code 2 and the catalog is left as it was.

    python3 -I scripts/catalog_apply_tested_test.py

Standard library only.
"""

import contextlib
import copy
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SCRIPT = HERE / "catalog_apply_tested.py"

sys.path.insert(0, str(HERE))
import catalog_apply_tested as cat  # noqa: E402

WINDOWS = "Windows AMD64 Vulkan0"
MAC = "Darwin arm64 MTL0"
NULL = '      "tested": null,\n'


def block(build="b12774", date="2026-12-12", hardware=WINDOWS, comma=","):
    """A mark as it must stand in the file: the object at six spaces, the comma kept."""
    return (
        '      "tested": {\n'
        f'        "llamaBuild": "{build}",\n'
        f'        "date": "{date}",\n'
        f'        "hardware": "{hardware}"\n'
        f"      }}{comma}\n"
    )


def entry(entry_id, tested, last=False):
    return (
        '    "' + entry_id + '": {\n'
        '      "name": "' + entry_id.upper() + '",\n'
        '      "quant": "Q4_K_M",\n'
        '      "minLlamaBuild": null,\n'
        + tested
        + '      "memoryAtRecommendedCtx": null\n'
        + ("    }\n" if last else "    },\n")
    )


def generators(last):
    """Studio entries: another section, and one with a chat model's id, whose `tested` is
    the last field (no comma), as in the real file."""
    return (
        '  "generators": {\n'
        '    "alpha-4b.q4": {\n'
        '      "name": "Same id, other section",\n'
        '      "tested": null,\n'
        '      "other": 1\n'
        "    },\n"
        '    "studio-one": {\n'
        '      "name": "Studio One",\n'
        '      "tested": null\n'
        "    }\n" + ("  }\n" if last else "  },\n")
    )


def catalog(alpha=NULL, beta=NULL, gamma=NULL, sequence=5, studio_first=False):
    """A made-up catalog text; each entry's tested lines can be swapped for a mark."""
    return (
        "{\n"
        '  "schemaVersion": 1,\n'
        f'  "sequence": {sequence},\n'
        '  "generated": "2026-11-27",\n'
        '  "note": "A made-up catalog with the real file\'s layout. It holds a curly ’ too.",\n'
        '  "tiers": {\n'
        '    "8": {\n'
        '      "recommendedCtx": 16384,\n'
        '      "models": [\n'
        '        "alpha-4b.q4",\n'
        '        "beta-3b"\n'
        "      ]\n"
        "    }\n"
        "  },\n"
        + (generators(last=False) if studio_first else "")
        + '  "models": {\n'
        + entry("alpha-4b.q4", alpha)
        + entry("beta-3b", beta)
        + entry("gamma-9b", gamma, last=True)
        + ("  }\n" if studio_first else "  },\n")
        + ("" if studio_first else generators(last=True))
        + "}\n"
    )


def passing(entry_id, hardware=WINDOWS, date="2026-12-12", build="b12774"):
    """What scripts/catalog_test.py prints when both checks pass."""
    return {
        "entry": entry_id,
        "templateShapes": True,
        "toolRoundTrip": True,
        "tested": {"llamaBuild": build, "date": date, "hardware": hardware},
    }


def failing(entry_id):
    return {"entry": entry_id, "templateShapes": True, "toolRoundTrip": False}


class Folder(unittest.TestCase):
    """A made-up catalog and a results folder in a temporary folder, and the helper run on them."""

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)
        self.catalog = self.dir / "models.json"
        self.results = self.dir / "results"
        self.results.mkdir()
        self.put_catalog(catalog())

    def put_catalog(self, text):
        self.catalog.write_bytes(text.encode("utf-8"))

    def read_catalog(self):
        return self.catalog.read_bytes().decode("utf-8")

    def put_result(self, name, content):
        """A dict is written as the JSON catalog_test.py prints; text and bytes as they are."""
        if isinstance(content, dict):
            content = json.dumps(content, indent=2) + "\n"
        if isinstance(content, str):
            content = content.encode("utf-8")
        (self.results / name).write_bytes(content)

    def run_helper(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = cat.main(["--catalog", str(self.catalog), "--results", str(self.results), *args])
        return code, out.getvalue(), err.getvalue()

    def assert_refused(self, *args, naming=()):
        """Exit 2, every name in the message, and the catalog as it was (same bytes, same time)."""
        before, stamp = self.catalog.read_bytes(), os.stat(self.catalog).st_mtime_ns
        code, out, err = self.run_helper(*args)
        self.assertEqual(code, 2, err)
        for name in naming:
            self.assertIn(name, err)
        self.assertEqual(out, "", "nothing is printed to stdout when the helper stops")
        self.assertEqual(self.catalog.read_bytes(), before)
        self.assertEqual(os.stat(self.catalog).st_mtime_ns, stamp)
        return err


class ThePlansSevenTests(Folder):
    def test_a_passing_result_fills_only_that_entrys_tested(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        # The whole file is compared with the same made-up catalog written by hand with one
        # mark: the other entry stays null and every other byte, the Studio section's
        # `tested` (the same id) and the curly quote included, is the original's.
        self.assertEqual(self.read_catalog(), catalog(alpha=block()))
        parsed = json.loads(self.read_catalog())
        self.assertEqual(
            parsed["models"]["alpha-4b.q4"]["tested"],
            {"llamaBuild": "b12774", "date": "2026-12-12", "hardware": WINDOWS},
        )
        self.assertIsNone(parsed["models"]["beta-3b"]["tested"])
        self.assertIsNone(parsed["generators"]["alpha-4b.q4"]["tested"])
        self.assertIn("alpha-4b.q4", err)

    def test_a_failing_result_changes_nothing(self):
        self.put_result("alpha-4b.q4.windows.json", failing("alpha-4b.q4"))
        before, stamp = self.catalog.read_bytes(), os.stat(self.catalog).st_mtime_ns
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.catalog.read_bytes(), before)
        self.assertEqual(os.stat(self.catalog).st_mtime_ns, stamp, "the file is not even written")
        self.assertIn("alpha-4b.q4", err, "the owner sees which model stayed null, for the PR's list")
        self.assertIn("toolRoundTrip", err)

    def test_two_computers_are_joined(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4", hardware=WINDOWS, date="2026-12-12"))
        self.put_result("alpha-4b.q4.mac.json", passing("alpha-4b.q4", hardware=MAC, date="2026-12-13"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(
            self.read_catalog(),
            catalog(alpha=block(date="2026-12-13", hardware=f"{WINDOWS}; {MAC}")),
        )

    def test_one_failing_computer_means_no_mark(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.put_result("alpha-4b.q4.mac.json", failing("alpha-4b.q4"))
        before = self.catalog.read_bytes()
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.catalog.read_bytes(), before)
        self.assertIn("mac", err, "the message says which computer failed")

    def test_sequence_is_raised_by_the_given_number(self):
        # `--sequence N` is the catalog's new sequence number, as the plan writes it for F3.4
        # (`--sequence 6` for a catalog at 5, "sequence": 6 when done): the file at 5 given 6
        # holds 6, and given 9 holds 9 (so it is not an increment).
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        for given in (6, 9):
            with self.subTest(given=given):
                self.put_catalog(catalog())
                code, out, err = self.run_helper("--sequence", str(given))
                self.assertEqual(code, 0, err)
                self.assertEqual(self.read_catalog(), catalog(alpha=block(), sequence=given))
                self.assertEqual(json.loads(self.read_catalog())["sequence"], given)

    def test_the_real_catalog_still_parses_after_a_dry_run(self):
        path = ROOT / "catalog" / "models.json"
        before = path.read_bytes()
        old_text = before.decode("utf-8")
        old = json.loads(old_text)
        # An entry that is still null gets a made-up pass. Once the real results are in and no
        # chat model is null any more, the made-up pass repeats the first entry's own mark,
        # which must change nothing.
        name = next((k for k, v in old["models"].items() if v.get("tested") is None), None)
        made_up = {"llamaBuild": "b00000", "date": "2026-12-31", "hardware": "Made-up computer"}
        if name is None:
            name = next(iter(old["models"]))
            made_up = old["models"][name]["tested"]
        sequence = old["sequence"] + 1
        with tempfile.TemporaryDirectory() as tmp:
            result = passing(name)
            result["tested"] = made_up
            (Path(tmp) / f"{name}.windows.json").write_text(json.dumps(result), encoding="utf-8")
            done = subprocess.run(
                [sys.executable, "-I", str(SCRIPT), "--results", tmp, "--sequence", str(sequence), "--dry-run"],
                capture_output=True,
            )
        self.assertEqual(done.returncode, 0, done.stderr.decode("utf-8", "replace"))
        new_text = done.stdout.decode("utf-8")
        new = json.loads(new_text)  # the output is valid JSON
        expected = copy.deepcopy(old)
        expected["models"][name]["tested"] = made_up
        expected["sequence"] = sequence
        self.assertEqual(new, expected)
        # And nothing else in the text changed: put the two edited places back, and it is the
        # real file, byte for byte.
        rebuilt = new_text.replace(f'  "sequence": {sequence},\n', f'  "sequence": {old["sequence"]},\n', 1)
        if old["models"][name].get("tested") is None:
            mark = block(made_up["llamaBuild"], made_up["date"], made_up["hardware"])
            self.assertIn(mark, new_text)
            rebuilt = rebuilt.replace(mark, NULL, 1)
        self.assertEqual(rebuilt, old_text)
        self.assertEqual(path.read_bytes(), before, "a dry run writes nothing")

    def test_unknown_entry_is_an_error(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        for name in ("nope-1b", "studio-one"):  # a typo; a Studio entry, which this does not mark
            with self.subTest(entry=name):
                self.put_result(f"{name}.windows.json", passing(name))
                self.assert_refused(naming=[name])
                (self.results / f"{name}.windows.json").unlink()
        # With the unknown ones gone, the same folder marks alpha: the refusals changed nothing.
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(alpha=block()))


class TheMarks(Folder):
    def test_the_entry_is_what_comes_before_the_last_dot(self):
        # Ids hold dots (alpha-4b.q4); the computer is what follows the last one, and a
        # computer name of any kind will do.
        self.put_result("alpha-4b.q4.my-laptop.json", passing("alpha-4b.q4"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(alpha=block()))

    def test_only_the_models_section_is_edited(self):
        self.put_catalog(catalog(studio_first=True))
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(alpha=block(), studio_first=True))
        parsed = json.loads(self.read_catalog())
        self.assertIsNone(parsed["generators"]["alpha-4b.q4"]["tested"], "same id, other section")
        self.assertIsNone(parsed["generators"]["studio-one"]["tested"])

    def test_every_chat_model_with_a_result_is_marked_and_the_last_one_too(self):
        # The last entry of the section closes the section; its line is edited like the others.
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4", date="2026-12-10"))
        self.put_result("beta-3b.windows.json", passing("beta-3b", date="2026-12-11"))
        self.put_result("gamma-9b.windows.json", passing("gamma-9b", date="2026-12-12", hardware="Windows AMD64 CPU"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(
            self.read_catalog(),
            catalog(
                alpha=block(date="2026-12-10"),
                beta=block(date="2026-12-11"),
                gamma=block(date="2026-12-12", hardware="Windows AMD64 CPU"),
            ),
        )

    def test_a_result_that_is_not_a_pass_leaves_the_others_to_be_marked(self):
        self.put_result("alpha-4b.q4.windows.json", failing("alpha-4b.q4"))
        self.put_result("beta-3b.windows.json", passing("beta-3b"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(beta=block()))

    def test_the_hardware_lists_the_runs_in_the_order_they_were_done(self):
        for windows_date, mac_date, expected in (
            ("2026-12-12", "2026-12-13", f"{WINDOWS}; {MAC}"),
            ("2026-12-14", "2026-12-13", f"{MAC}; {WINDOWS}"),
            ("2026-12-13", "2026-12-13", f"{MAC}; {WINDOWS}"),  # the same day: by the text
        ):
            with self.subTest(windows=windows_date, mac=mac_date):
                self.put_catalog(catalog())
                self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4", WINDOWS, windows_date))
                self.put_result("alpha-4b.q4.mac.json", passing("alpha-4b.q4", MAC, mac_date))
                code, out, err = self.run_helper()
                self.assertEqual(code, 0, err)
                later = max(windows_date, mac_date)
                self.assertEqual(self.read_catalog(), catalog(alpha=block(date=later, hardware=expected)))

    def test_two_runs_on_the_same_hardware_are_listed_once(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4", WINDOWS, "2026-12-12"))
        self.put_result("alpha-4b.q4.windows-2.json", passing("alpha-4b.q4", WINDOWS, "2026-12-13"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(alpha=block(date="2026-12-13")))

    def test_the_files_own_line_endings_are_kept(self):
        crlf = lambda text: text.replace("\n", "\r\n")  # noqa: E731
        self.put_catalog(crlf(catalog()))
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        code, out, err = self.run_helper("--sequence", "6")
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), crlf(catalog(alpha=block(), sequence=6)))

    def test_a_dry_run_prints_the_new_text_and_writes_nothing(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        before, stamp = self.catalog.read_bytes(), os.stat(self.catalog).st_mtime_ns
        code, out, err = self.run_helper("--sequence", "6", "--dry-run")
        self.assertEqual(code, 0, err)
        self.assertEqual(out, catalog(alpha=block(), sequence=6))
        self.assertEqual(self.catalog.read_bytes(), before)
        self.assertEqual(os.stat(self.catalog).st_mtime_ns, stamp)
        self.assertIn("alpha-4b.q4", err, "what it would do is on stderr, so stdout stays the JSON")

    def test_an_entry_with_no_result_is_listed_as_not_run(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertIn("beta-3b", err)
        self.assertIn("gamma-9b", err)

    def test_a_mark_already_there_is_left_as_it_is(self):
        self.put_catalog(catalog(alpha=block()))
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.put_result("beta-3b.windows.json", passing("beta-3b"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        # Running the same results twice is harmless: alpha's mark is not touched or moved onto
        # a neighbour, and beta gets its own.
        self.assertEqual(self.read_catalog(), catalog(alpha=block(), beta=block()))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(alpha=block(), beta=block()))

    def test_a_failing_run_does_not_take_a_mark_away(self):
        self.put_catalog(catalog(alpha=block()))
        self.put_result("alpha-4b.q4.mac.json", failing("alpha-4b.q4"))
        before = self.catalog.read_bytes()
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.catalog.read_bytes(), before)
        self.assertIn("alpha-4b.q4", err)


class TheFilesAreReadCarefully(Folder):
    def test_an_empty_or_unparsable_result_file_is_a_fail(self):
        # catalog_test.py prints nothing when a check fails, so a failed run's file is empty.
        self.put_result("alpha-4b.q4.windows.json", b"")
        self.put_result("beta-3b.windows.json", "this is not { json")
        self.put_result("gamma-9b.windows.json", "[]")
        before = self.catalog.read_bytes()
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.catalog.read_bytes(), before)
        for name in ("alpha-4b.q4", "beta-3b", "gamma-9b"):
            self.assertIn(name, err)

    def test_an_empty_file_beside_a_pass_means_no_mark(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.put_result("alpha-4b.q4.mac.json", b"")
        before = self.catalog.read_bytes()
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.catalog.read_bytes(), before)

    def test_only_a_plain_true_in_both_checks_with_a_usable_tested_is_a_pass(self):
        full = passing("alpha-4b.q4")
        cases = {
            "the template check false": {**full, "templateShapes": False},
            "both checks false": {**full, "templateShapes": False, "toolRoundTrip": False},
            "a check missing": {k: v for k, v in full.items() if k != "toolRoundTrip"},
            "a check that is text": {**full, "toolRoundTrip": "true"},
            "a check that is a number": {**full, "toolRoundTrip": 1},
            "no tested object": {k: v for k, v in full.items() if k != "tested"},
            "tested that is null": {**full, "tested": None},
            "no hardware": {**full, "tested": {"llamaBuild": "b1", "date": "2026-12-12"}},
            "an empty hardware": {**full, "tested": {**full["tested"], "hardware": ""}},
            "no build": {**full, "tested": {"date": "2026-12-12", "hardware": WINDOWS}},
            "a date that is not one": {**full, "tested": {**full["tested"], "date": "yesterday"}},
            "a date with the wrong day": {**full, "tested": {**full["tested"], "date": "2026-02-30"}},
            "a date in another form": {**full, "tested": {**full["tested"], "date": "20261212"}},
            "a hardware that is a number": {**full, "tested": {**full["tested"], "hardware": 7}},
        }
        before = self.catalog.read_bytes()
        for label, content in cases.items():
            with self.subTest(label):
                self.put_result("alpha-4b.q4.windows.json", content)
                code, out, err = self.run_helper()
                self.assertEqual(code, 0, err)
                self.assertEqual(self.catalog.read_bytes(), before)

    def test_a_file_made_by_powershell_is_read(self):
        # Windows PowerShell 5.1's `>` writes UTF-16 with a byte order mark; other tools add a
        # UTF-8 one. A passing run must not be taken for a failing one because of that.
        text = json.dumps(passing("alpha-4b.q4"), indent=2)
        for label, raw in (
            ("utf-16", text.encode("utf-16")),
            ("utf-8 with a mark", text.encode("utf-8-sig")),
            ("utf-8", text.encode("utf-8")),
        ):
            with self.subTest(label):
                self.put_catalog(catalog())
                self.put_result("alpha-4b.q4.windows.json", raw)
                code, out, err = self.run_helper()
                self.assertEqual(code, 0, err)
                self.assertEqual(self.read_catalog(), catalog(alpha=block()))

    def test_a_file_for_another_entry_than_its_name_says_is_refused(self):
        self.put_result("alpha-4b.q4.windows.json", passing("beta-3b"))
        self.put_result("beta-3b.windows.json", passing("beta-3b"))
        self.assert_refused(naming=["alpha-4b.q4", "beta-3b"])

    def test_a_file_that_is_not_named_entry_dot_computer_is_refused(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.put_result("summary.json", {"nothing": "to see"})
        self.assert_refused(naming=["summary.json"])

    def test_other_files_in_the_folder_are_not_results(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.put_result("notes.txt", "run on the 12th")
        self.put_result(".DS_Store", b"\x00\x01")
        # What macOS leaves beside a file when it is copied to a USB stick.
        self.put_result("._alpha-4b.q4.windows.json", b"\x00\x05\x16\x07")
        (self.results / "old.json").mkdir()
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(alpha=block()))

    def test_a_missing_or_empty_folder_is_refused(self):
        self.assert_refused(naming=["results"])  # nothing in it
        shutil.rmtree(self.results)
        self.assert_refused(naming=["results"])

    def test_computers_that_ran_different_llama_builds_are_refused(self):
        # tested.llamaBuild says which build the model passed under; one value cannot say two.
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4", build="b12774"))
        self.put_result("alpha-4b.q4.mac.json", passing("alpha-4b.q4", MAC, build="b12800"))
        self.put_result("beta-3b.windows.json", passing("beta-3b"))
        self.assert_refused(naming=["alpha-4b.q4", "b12774", "b12800"])

    def test_a_different_mark_already_there_is_refused_not_overwritten(self):
        self.put_catalog(catalog(alpha=block(date="2026-11-01")))
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.put_result("beta-3b.windows.json", passing("beta-3b"))
        self.assert_refused(naming=["alpha-4b.q4"])

    def test_a_catalog_that_is_not_laid_out_as_expected_is_refused_not_guessed(self):
        compact = json.dumps(json.loads(catalog()))  # one line: nothing to find by line
        self.put_catalog(compact)
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.assert_refused(naming=["models"])
        self.put_catalog("not json at all\n")
        self.assert_refused()


class TheTextEditIsChecked(Folder):
    def test_an_entry_without_a_tested_line_never_takes_its_neighbours(self):
        # alpha has no "tested" at all; the next null in the file is beta's, and must stay beta's.
        self.put_catalog(catalog(alpha=""))
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.assert_refused(naming=["alpha-4b.q4"])

    def test_an_edit_that_gives_invalid_json_is_not_written(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        with mock.patch.object(cat, "mark_lines", return_value=['      "tested": {,']):
            self.assert_refused(naming=["not valid JSON"])

    def test_an_edit_that_is_not_the_intended_catalog_is_not_written(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        wrong = block(build="b99999").rstrip("\n").split("\n")
        with mock.patch.object(cat, "mark_lines", return_value=wrong):
            self.assert_refused(naming=["intended"])


class TheSequence(Folder):
    def test_the_sequence_does_not_depend_on_the_marks(self):
        self.put_result("alpha-4b.q4.windows.json", failing("alpha-4b.q4"))
        code, out, err = self.run_helper("--sequence", "6")
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(sequence=6))

    def test_a_lower_sequence_is_refused_and_nothing_is_written(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        err = self.assert_refused("--sequence", "4", naming=["sequence", "4", "5"])
        self.assertIn("not an increment", err, "the message says what to give instead")

    def test_the_same_sequence_changes_nothing_about_it(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        code, out, err = self.run_helper("--sequence", "5")
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read_catalog(), catalog(alpha=block(), sequence=5))

    def test_a_catalog_without_a_sequence_line_refuses_a_sequence(self):
        self.put_catalog(catalog().replace('  "sequence": 5,\n', ""))
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.assert_refused("--sequence", "6", naming=["sequence"])

    def test_the_sequence_is_left_alone_unless_asked(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        code, out, err = self.run_helper()
        self.assertEqual(code, 0, err)
        self.assertEqual(json.loads(self.read_catalog())["sequence"], 5)


class TheCommandLine(Folder):
    def run_script(self, *args):
        return subprocess.run(
            [sys.executable, "-I", str(SCRIPT), "--catalog", str(self.catalog), "--results", str(self.results), *args],
            capture_output=True,
        )

    def test_it_marks_and_exits_zero(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        done = self.run_script("--sequence", "6")
        self.assertEqual(done.returncode, 0, done.stderr.decode("utf-8", "replace"))
        self.assertEqual(done.stdout, b"", "stdout is for --dry-run's file only")
        self.assertEqual(self.read_catalog(), catalog(alpha=block(), sequence=6))

    def test_an_unknown_entry_exits_two_and_names_it(self):
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        self.put_result("nope-1b.windows.json", passing("nope-1b"))
        before = self.catalog.read_bytes()
        done = self.run_script()
        self.assertEqual(done.returncode, 2)
        self.assertIn("nope-1b", done.stderr.decode("utf-8"))
        self.assertEqual(self.catalog.read_bytes(), before)

    def test_a_dry_run_writes_the_file_bytes_to_stdout_as_they_are(self):
        # No line-ending change on the way out (Windows turns \n into \r\n in text mode).
        self.put_result("alpha-4b.q4.windows.json", passing("alpha-4b.q4"))
        done = self.run_script("--dry-run")
        self.assertEqual(done.returncode, 0, done.stderr.decode("utf-8", "replace"))
        self.assertEqual(done.stdout, catalog(alpha=block()).encode("utf-8"))

    def test_the_results_folder_is_required(self):
        done = subprocess.run([sys.executable, "-I", str(SCRIPT), "--catalog", str(self.catalog)], capture_output=True)
        self.assertEqual(done.returncode, 2)


if __name__ == "__main__":
    unittest.main()
