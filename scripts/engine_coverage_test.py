#!/usr/bin/env python3
"""Offline unit tests for scripts/engine_coverage.py (0.6.0, E8.2)."""
from __future__ import annotations

import json
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

import engine_coverage as ec  # noqa: E402


class EngineCoverageTests(unittest.TestCase):
    def test_counts_unknown_and_not_pinned_kinds(self):
        pinned = {"llama", "qwen3"}
        master = {"llama", "qwen3", "newarch_in_master"}
        repos = [
            {"id": "org/pinned-model", "gguf": {"architecture": "qwen3"}},
            {"id": "org/master-only-model", "gguf": {"architecture": "newarch_in_master"}},
            {"id": "org/brand-new-model", "gguf": {"architecture": "future_arch_v9"}},
            {
                "id": "org/header-fallback-model",
                "siblings": [
                    {"rfilename": "mmproj-f16.gguf", "size": 100},
                    {"rfilename": "model-Q4_K_M.gguf", "size": 5000},
                    {"rfilename": "model-Q8_0.gguf", "size": 9000},
                ],
            },
        ]

        seen_urls: list[str] = []

        def fake_read_header(url, keys):
            seen_urls.append(url)
            self.assertIn("general.architecture", keys)
            return {"general.architecture": "newarch_in_master"}

        summary = ec.evaluate_coverage(repos, pinned, master, workers=2, read_header=fake_read_header)
        self.assertEqual(summary["unknown_to_llama_cpp"], ["org/brand-new-model"])
        self.assertEqual(
            summary["known_to_master_not_pinned"],
            ["org/master-only-model", "org/header-fallback-model"],
        )
        self.assertEqual(summary["unreadable"], [])
        self.assertEqual(
            seen_urls,
            ["https://huggingface.co/org/header-fallback-model/resolve/main/model-Q4_K_M.gguf"],
        )

    def test_a_repository_with_no_readable_file_is_counted_apart(self):
        pinned = {"llama"}
        master = {"llama"}
        repos = [
            {"id": "org/no-gguf-files", "siblings": [{"rfilename": "README.md"}]},
            {"id": "org/corrupt-gguf", "siblings": [{"rfilename": "broken.gguf", "size": 1024}]},
        ]

        def fail_read(_url, _keys):
            raise ValueError("truncated header")

        summary = ec.evaluate_coverage(repos, pinned, master, workers=1, read_header=fail_read)
        self.assertEqual(summary["unknown_to_llama_cpp"], [])
        self.assertEqual(summary["known_to_master_not_pinned"], [])
        self.assertEqual(summary["unreadable"], ["org/no-gguf-files", "org/corrupt-gguf"])

    def test_compare_exits_3_when_a_number_grows(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            old_path = root / "old.json"
            out_path = root / "now.json"
            old_path.write_text(
                json.dumps(
                    {
                        "unknown_to_llama_cpp": ["org/u1"],
                        "known_to_master_not_pinned": ["org/m1"],
                        "unreadable": [],
                    }
                ),
                encoding="utf-8",
            )

            # Same counts -> exit 0.
            same_repos = [
                {"id": "org/u1", "gguf": {"architecture": "alien"}},
                {"id": "org/m1", "gguf": {"architecture": "master_only"}},
                {"id": "org/bad", "siblings": []},  # unreadable grew, does not trigger exit 3
            ]
            with (
                mock.patch.object(ec, "fetch_master_architectures", return_value={"llama", "master_only"}),
                mock.patch.object(ec, "fetch_hf_gguf_repos", return_value=same_repos),
            ):
                rc_same = ec.main(["--out", str(out_path), "--compare", str(old_path)])
            self.assertEqual(rc_same, 0)

            # Master-not-pinned grows -> exit 3, output file still written.
            grew_repos = same_repos + [{"id": "org/m2", "gguf": {"architecture": "master_only"}}]
            with (
                mock.patch.object(ec, "fetch_master_architectures", return_value={"llama", "master_only"}),
                mock.patch.object(ec, "fetch_hf_gguf_repos", return_value=grew_repos),
            ):
                rc_grew = ec.main(["--out", str(out_path), "--compare", str(old_path)])
            self.assertEqual(rc_grew, 3)
            written = json.loads(out_path.read_text(encoding="utf-8"))
            self.assertEqual(written["known_to_master_not_pinned"], ["org/m1", "org/m2"])


if __name__ == "__main__":
    unittest.main()
