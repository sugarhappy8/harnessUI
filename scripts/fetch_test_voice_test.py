#!/usr/bin/env python3
"""Tests for scripts/fetch_test_voice.py, which fetches the small voice model that
crates/runtime/tests/llama_voice.rs speaks with. They run without the network.

They check the pins (one revision, a size and a SHA-256 for each of the two files), that a
file already there with the right bytes is not fetched again, that a fetched file is
checked before it gets its name, what is printed, and that ci.yml fetches, caches and
exports the pair wherever it does so for the chat test model.

    python3 -I scripts/fetch_test_voice_test.py

Standard library only.
"""

import contextlib
import hashlib
import io
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fetch_test_voice as fv  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
BACKBONE = b"the backbone's bytes " * 1000
SPEECH_FILE = b"the speech file's bytes " * 900


def pin(name: str, data: bytes) -> "fv.Pin":
    return fv.Pin(name, len(data), hashlib.sha256(data).hexdigest())


class Web:
    """A stand-in for urllib.request.urlopen: answers each address with its bytes and keeps
    what was asked."""

    def __init__(self, pages: dict):
        self.pages = pages
        self.asked = []

    def __call__(self, req, timeout=None):
        self.asked.append((req.get_method(), req.full_url, dict(req.header_items()), timeout))
        if req.full_url not in self.pages:
            raise OSError(f"nothing at {req.full_url}")
        page = self.pages[req.full_url]
        if page is None:
            # A fresh answer for every try: `broken` gives it, or raises as the server would.
            page = self.broken()
        return contextlib.closing(page if isinstance(page, io.IOBase) else io.BytesIO(page))


class CutOff(io.BytesIO):
    """A download whose connection breaks after the first piece."""

    def read(self, size=-1):
        if self.tell() > 0:
            raise OSError("the connection broke")
        return super().read(1000)


class Fetching(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name) / "models" / "voice"
        self.backbone = pin("backbone.gguf", BACKBONE)
        self.speech_file = pin("mmproj-backbone.gguf", SPEECH_FILE)
        self.web = Web({fv.url(self.backbone.name): BACKBONE, fv.url(self.speech_file.name): SPEECH_FILE})
        self.waited = []
        for patch in (
            mock.patch.object(fv, "BACKBONE", self.backbone),
            mock.patch.object(fv, "SPEECH_FILE", self.speech_file),
            mock.patch.object(fv.urllib.request, "urlopen", self.web),
            # No test waits for real: the pauses between tries are only recorded.
            mock.patch.object(fv.time, "sleep", self.waited.append),
        ):
            patch.start()
            self.addCleanup(patch.stop)

    def run_main(self, *args: str) -> str:
        out = io.StringIO()
        with mock.patch.object(sys, "argv", ["fetch_test_voice.py", *args]), contextlib.redirect_stdout(out):
            fv.main()
        return out.getvalue()

    def files(self) -> list:
        return sorted(p.name for p in self.dir.iterdir())

    def test_both_files_are_fetched_checked_and_named_in_two_lines(self):
        printed = self.run_main(str(self.dir))
        backbone, speech_file = self.dir / "backbone.gguf", self.dir / "mmproj-backbone.gguf"
        self.assertEqual(backbone.read_bytes(), BACKBONE)
        self.assertEqual(speech_file.read_bytes(), SPEECH_FILE)
        self.assertEqual(self.files(), ["backbone.gguf", "mmproj-backbone.gguf"], "no temporary file is left")
        self.assertEqual(
            printed,
            f"TEST_VOICE_GGUF={backbone.resolve()}\nTEST_VOICE_MMPROJ={speech_file.resolve()}\n",
            "two NAME=path lines and nothing else, so CI can append them to $GITHUB_ENV",
        )
        self.assertEqual([(method, url) for method, url, _, _ in self.web.asked],
                         [("GET", fv.url("backbone.gguf")), ("GET", fv.url("mmproj-backbone.gguf"))])
        for _, _, headers, timeout in self.web.asked:
            self.assertEqual(headers, {"User-agent": "app-ci/1"}, "no token and nothing about this computer")
            self.assertEqual(timeout, 300)

    def test_a_file_already_there_with_the_right_bytes_is_not_fetched_again(self):
        self.run_main(str(self.dir))
        self.web.asked.clear()
        self.web.pages.clear()
        printed = self.run_main(str(self.dir))
        self.assertEqual(self.web.asked, [], "nothing is asked for")
        self.assertIn(f"TEST_VOICE_GGUF={(self.dir / 'backbone.gguf').resolve()}\n", printed)
        self.assertIn(f"TEST_VOICE_MMPROJ={(self.dir / 'mmproj-backbone.gguf').resolve()}\n", printed)

    def test_only_the_missing_or_wrong_file_is_fetched(self):
        self.run_main(str(self.dir))
        # The same size with other bytes, and a file that was cut short, are both fetched again.
        for name, data in (("mmproj-backbone.gguf", b"x" * len(SPEECH_FILE)), ("mmproj-backbone.gguf", SPEECH_FILE[:-1])):
            with self.subTest(length=len(data)):
                (self.dir / name).write_bytes(data)
                self.web.asked.clear()
                self.run_main(str(self.dir))
                self.assertEqual([url for _, url, _, _ in self.web.asked], [fv.url(name)])
                self.assertEqual((self.dir / name).read_bytes(), SPEECH_FILE)

    def test_wrong_bytes_stop_the_run_and_never_get_the_files_name(self):
        for what, served in (("other bytes", b"y" * len(SPEECH_FILE)), ("too short", SPEECH_FILE[:100]), ("too long", SPEECH_FILE + b"!")):
            with self.subTest(what):
                self.web.pages[fv.url(self.speech_file.name)] = served
                out = io.StringIO()
                with self.assertRaises(SystemExit) as stop, contextlib.redirect_stdout(out), \
                        mock.patch.object(sys, "argv", ["fetch_test_voice.py", str(self.dir)]):
                    fv.main()
                self.assertIn("mmproj-backbone.gguf", str(stop.exception.code), "it says which file")
                self.assertIn("checksum mismatch", str(stop.exception.code))
                self.assertIn("after 3 tries", str(stop.exception.code))
                self.assertEqual(out.getvalue(), "", "nothing is printed, so nothing reaches $GITHUB_ENV")
                self.assertEqual(self.files(), ["backbone.gguf"], "the wrong file is gone and has no name")

    def test_a_download_that_keeps_breaking_stops_the_run_and_leaves_no_file(self):
        self.web.pages[fv.url(self.backbone.name)] = None
        self.web.broken = lambda: CutOff(BACKBONE)
        out = io.StringIO()
        with self.assertRaises(SystemExit) as stop, contextlib.redirect_stdout(out), \
                mock.patch.object(sys, "argv", ["fetch_test_voice.py", str(self.dir)]):
            fv.main()
        self.assertIn("download failed", str(stop.exception.code))
        self.assertIn("backbone.gguf", str(stop.exception.code))
        self.assertEqual([url for _, url, _, _ in self.web.asked], [fv.url(self.backbone.name)] * 3, "three tries, then it stops")
        self.assertEqual(self.waited, list(fv.PAUSES), "a pause before the second and the third try")
        self.assertEqual(self.files(), [], "neither the file nor a temporary one")
        self.assertEqual(out.getvalue(), "")

    def test_a_download_cut_short_once_is_tried_again_and_then_kept(self):
        # A connection that closes early gives no error, only too few bytes: this is what
        # failed one CI run ("checksum mismatch" on a file that was right an hour before).
        served = [SPEECH_FILE[: len(SPEECH_FILE) // 2], SPEECH_FILE]
        self.web.pages[fv.url(self.speech_file.name)] = None
        self.web.broken = lambda: io.BytesIO(served.pop(0))
        printed = self.run_main(str(self.dir))
        self.assertEqual((self.dir / "mmproj-backbone.gguf").read_bytes(), SPEECH_FILE)
        self.assertEqual(self.waited, [fv.PAUSES[0]], "one pause, before the second try")
        self.assertEqual(self.files(), ["backbone.gguf", "mmproj-backbone.gguf"], "no temporary file is left")
        self.assertIn("TEST_VOICE_MMPROJ=", printed)

    def test_the_message_says_how_many_bytes_came(self):
        self.web.pages[fv.url(self.speech_file.name)] = SPEECH_FILE[:100]
        with self.assertRaises(SystemExit) as stop, contextlib.redirect_stdout(io.StringIO()), \
                mock.patch.object(sys, "argv", ["fetch_test_voice.py", str(self.dir)]):
            fv.main()
        self.assertIn(f"got 100 bytes, expected {len(SPEECH_FILE)}", str(stop.exception.code))

    def test_a_refusal_from_the_server_is_tried_again_and_named_by_its_status(self):
        refusal = fv.urllib.error.HTTPError(fv.url(self.backbone.name), 429, "Too Many Requests", None, None)
        self.web.pages[fv.url(self.backbone.name)] = None
        self.web.broken = mock.Mock(side_effect=refusal)
        with self.assertRaises(SystemExit) as stop, contextlib.redirect_stdout(io.StringIO()), \
                mock.patch.object(sys, "argv", ["fetch_test_voice.py", str(self.dir)]):
            fv.main()
        self.assertIn("download failed (429)", str(stop.exception.code))
        self.assertEqual(self.web.broken.call_count, 3)

    def test_without_a_folder_the_files_go_where_ci_caches_them(self):
        with mock.patch.object(fv, "fetch", side_effect=lambda dest_dir, pin: dest_dir / pin.name) as fetch:
            printed = self.run_main()
        self.assertEqual([call.args[0] for call in fetch.call_args_list], [Path(".cache/models/voice")] * 2)
        self.assertIn("TEST_VOICE_GGUF=", printed)


class ThePins(unittest.TestCase):
    def test_the_address_is_the_pinned_revision_never_a_branch(self):
        self.assertRegex(fv.REVISION, r"^[0-9a-f]{40}$")
        self.assertEqual(fv.REPO, "ggml-org/Soprano-1.1-80M-GGUF")
        self.assertEqual(
            fv.url("Soprano-1.1-80M-Q8_0.gguf"),
            f"https://huggingface.co/ggml-org/Soprano-1.1-80M-GGUF/resolve/{fv.REVISION}/Soprano-1.1-80M-Q8_0.gguf",
        )

    def test_each_file_has_a_size_and_a_sha_256(self):
        self.assertEqual(fv.BACKBONE.name, "Soprano-1.1-80M-Q8_0.gguf")
        self.assertEqual(fv.SPEECH_FILE.name, "mmproj-Soprano-1.1-80M-F16.gguf")
        for pin in (fv.BACKBONE, fv.SPEECH_FILE):
            self.assertRegex(pin.sha256, r"^[0-9a-f]{64}$")
            self.assertGreater(pin.size, 1_000_000)
        self.assertNotEqual(fv.BACKBONE.sha256, fv.SPEECH_FILE.sha256)
        # Small enough for every CI run: about 146 MB together.
        self.assertLess(fv.BACKBONE.size + fv.SPEECH_FILE.size, 200_000_000)

    def test_the_contract_test_reads_the_two_names_this_prints(self):
        test = (ROOT / "crates/runtime/tests/llama_voice.rs").read_text(encoding="utf-8")
        for name in ("LLAMA_SERVER_BIN", "TEST_VOICE_GGUF", "TEST_VOICE_MMPROJ"):
            self.assertIn(f'var("{name}")', test)
        self.assertIn("scripts/fetch_test_voice.py", test)


class TheWorkflow(unittest.TestCase):
    """ci.yml treats the voice pair as it treats the chat test model (TEST_GGUF)."""

    def setUp(self):
        self.ci = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")

    def job(self, name: str) -> str:
        found = re.search(rf"^  {name}:\n(.*?)(?=^  [\w-]+:\n|\Z)", self.ci, re.S | re.M)
        self.assertIsNotNone(found, f"ci.yml has no job {name}")
        return found.group(1)

    def test_ci_runs_this_test(self):
        self.assertTrue("python3 -I scripts/fetch_test_voice_test.py" in self.job("checks"), "the Linux job does not run this test")

    def test_both_jobs_that_export_the_chat_test_model_export_the_voice_pair(self):
        exports_chat = [name for name in ("checks", "ghidra-digest", "build", "intel-mac") if "TEST_GGUF=" in self.job(name)]
        self.assertEqual(exports_chat, ["checks", "build"], "the jobs that run the contract tests")
        for name in exports_chat:
            job = self.job(name)
            # The script prints the two NAME=path lines; a failed fetch fails the step.
            line = re.search(r'\n +python3 scripts/fetch_test_voice\.py \.cache/models/voice >> "\$GITHUB_ENV"\n', job)
            self.assertIsNotNone(line, f"{name}: the voice pair is not fetched into $GITHUB_ENV")
            chat, voice, tests = job.index("TEST_GGUF="), line.start(), job.index("cargo test --workspace")
            self.assertLess(chat, voice, f"{name}: beside the chat test model")
            self.assertLess(voice, tests, f"{name}: before the tests run")

    def test_the_cache_holds_the_files_and_its_key_follows_the_pins(self):
        for name in ("checks", "build"):
            job = self.job(name)
            cache = job[job.index("actions/cache@"):]
            cache = cache[: cache.index("\n      - ")]
            self.assertIsNotNone(re.search(r"\n +\.cache/models\n", cache), f"{name}: .cache/models, which holds .cache/models/voice, is not cached")
            key = re.search(r"\n +key: (.*)\n?", cache).group(1)
            self.assertIn("'scripts/fetch_test_model.py'", key)
            self.assertIn("'scripts/fetch_test_voice.py'", key, f"{name}: new pins must not be met by an old cache")


if __name__ == "__main__":
    unittest.main()
