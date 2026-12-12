#!/usr/bin/env python3
"""Tests for scripts/fetch_test_asr.py, which fetches the speech-to-text model that
crates/runtime/tests/llama_dictate.rs listens with. They run without the network.

They check the pins (one revision, a size and a SHA-256 for each of the two files, the same as
the catalog's `dictation` entry), that a file already there with the right bytes is not
fetched again, that a fetched file is checked before it gets its name, and what is printed.
CI fetches it too (ci.yml, since 0.5.1: the Linux contract job and the per-target llama job).

    python3 -I scripts/fetch_test_asr_test.py

Standard library only.
"""

import contextlib
import hashlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fetch_test_asr as fa  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
MODEL = b"the model's bytes " * 1000
AUDIO_PART = b"the audio part's bytes " * 900


def pin(name: str, data: bytes) -> "fa.Pin":
    return fa.Pin(name, len(data), hashlib.sha256(data).hexdigest())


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
            page = self.broken()
        return contextlib.closing(page if isinstance(page, io.IOBase) else io.BytesIO(page))


class Fetching(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name) / "models" / "asr"
        self.model = pin("model.gguf", MODEL)
        self.audio_part = pin("mmproj-model.gguf", AUDIO_PART)
        self.web = Web({fa.url(self.model.name): MODEL, fa.url(self.audio_part.name): AUDIO_PART})
        self.waited = []
        for patch in (
            mock.patch.object(fa, "MODEL", self.model),
            mock.patch.object(fa, "AUDIO_PART", self.audio_part),
            mock.patch.object(fa.urllib.request, "urlopen", self.web),
            mock.patch.object(fa.time, "sleep", self.waited.append),
        ):
            patch.start()
            self.addCleanup(patch.stop)

    def run_main(self, *args: str) -> str:
        out = io.StringIO()
        with mock.patch.object(sys, "argv", ["fetch_test_asr.py", *args]), contextlib.redirect_stdout(out):
            fa.main()
        return out.getvalue()

    def files(self) -> list:
        return sorted(p.name for p in self.dir.iterdir())

    def test_both_files_are_fetched_checked_and_named_in_two_lines(self):
        printed = self.run_main(str(self.dir))
        model, audio_part = self.dir / "model.gguf", self.dir / "mmproj-model.gguf"
        self.assertEqual(model.read_bytes(), MODEL)
        self.assertEqual(audio_part.read_bytes(), AUDIO_PART)
        self.assertEqual(self.files(), ["mmproj-model.gguf", "model.gguf"], "no temporary file is left")
        self.assertEqual(
            printed,
            f"TEST_ASR_GGUF={model.resolve()}\nTEST_ASR_MMPROJ={audio_part.resolve()}\n",
        )
        for _, _, headers, timeout in self.web.asked:
            self.assertEqual(headers, {"User-agent": "app-ci/1"}, "no token and nothing about this computer")
            self.assertEqual(timeout, 300)

    def test_a_file_already_there_with_the_right_bytes_is_not_fetched_again(self):
        self.run_main(str(self.dir))
        self.web.asked.clear()
        self.web.pages.clear()
        printed = self.run_main(str(self.dir))
        self.assertEqual(self.web.asked, [])
        self.assertIn("TEST_ASR_GGUF=", printed)

    def test_wrong_bytes_stop_the_run_and_never_get_the_files_name(self):
        self.web.pages[fa.url(self.audio_part.name)] = b"y" * len(AUDIO_PART)
        out = io.StringIO()
        with self.assertRaises(SystemExit) as stop, contextlib.redirect_stdout(out), \
                mock.patch.object(sys, "argv", ["fetch_test_asr.py", str(self.dir)]):
            fa.main()
        self.assertIn("mmproj-model.gguf", str(stop.exception.code))
        self.assertIn("checksum mismatch", str(stop.exception.code))
        self.assertIn("after 3 tries", str(stop.exception.code))
        self.assertEqual(out.getvalue(), "", "nothing is printed, so nothing reaches $GITHUB_ENV")
        self.assertEqual(self.files(), ["model.gguf"], "the wrong file is gone and has no name")
        self.assertEqual(self.waited, list(fa.PAUSES))

    def test_without_a_folder_the_files_go_to_the_cache(self):
        with mock.patch.object(fa, "fetch", side_effect=lambda dest_dir, pin: dest_dir / pin.name) as fetch:
            printed = self.run_main()
        self.assertEqual([call.args[0] for call in fetch.call_args_list], [Path(".cache/models/asr")] * 2)
        self.assertIn("TEST_ASR_MMPROJ=", printed)


class ThePins(unittest.TestCase):
    def test_the_address_is_the_pinned_revision_never_a_branch(self):
        self.assertRegex(fa.REVISION, r"^[0-9a-f]{40}$")
        self.assertEqual(
            fa.url("x.gguf"),
            f"https://huggingface.co/ggml-org/Qwen3-ASR-0.6B-GGUF/resolve/{fa.REVISION}/x.gguf",
        )
        for p in (fa.MODEL, fa.AUDIO_PART):
            self.assertRegex(p.sha256, r"^[0-9a-f]{64}$")
            self.assertGreater(p.size, 100_000_000)

    def test_the_pins_are_the_catalogs_dictation_entry(self):
        catalog = json.loads((ROOT / "catalog/models.json").read_text(encoding="utf-8"))
        entries = list(catalog["dictation"].values())
        self.assertEqual(len(entries), 1)
        entry = entries[0]
        self.assertEqual(entry["repo"], fa.REPO)
        self.assertEqual(entry["revision"], fa.REVISION)
        self.assertEqual(
            (entry["backbone"]["path"], entry["backbone"]["size"], entry["backbone"]["sha256"]), tuple(fa.MODEL)
        )
        self.assertEqual(
            (entry["mmproj"]["path"], entry["mmproj"]["size"], entry["mmproj"]["sha256"]), tuple(fa.AUDIO_PART)
        )

    def test_the_contract_test_reads_the_two_names_this_prints(self):
        test = (ROOT / "crates/runtime/tests/llama_dictate.rs").read_text(encoding="utf-8")
        for name in ("LLAMA_SERVER_BIN", "TEST_ASR_GGUF", "TEST_ASR_MMPROJ"):
            self.assertIn(f'var("{name}")', test)
        self.assertIn("scripts/fetch_test_asr.py", test)


if __name__ == "__main__":
    unittest.main()
