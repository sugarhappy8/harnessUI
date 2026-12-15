#!/usr/bin/env python3
"""Offline unit tests for scripts/catalog_test.py --shapes-only (0.6.0, E8.1b)."""
from __future__ import annotations

import io
import pathlib
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

import catalog_test as ct  # noqa: E402


class CatalogShapesOnlyTests(unittest.TestCase):
    def test_shapes_only_needs_no_models_dir(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            fake_server = root / "llama-server"
            fake_server.write_text("#!/bin/sh\n", encoding="utf-8")
            fake_gguf = root / "tiny.gguf"
            fake_gguf.write_bytes(b"GGUF")
            cache_dir = root / "templates"
            cache_dir.mkdir()
            entry_id = next(iter(ct.CATALOG["models"].keys()))
            (cache_dir / f"{entry_id}.jinja").write_text("{{ messages }}", encoding="utf-8")
            models_dir = root / "never-created-models-dir"

            checked: list[pathlib.Path] = []

            def fake_checker(server_bin, test_model, tpl_path, *, ctx=4096):
                self.assertEqual(server_bin, str(fake_server))
                self.assertEqual(test_model, str(fake_gguf))
                checked.append(tpl_path)

            out = io.StringIO()
            with mock.patch.object(ct, "check_template_with_server", side_effect=fake_checker):
                with redirect_stdout(out):
                    rc = ct.main(
                        [
                            "--shapes-only",
                            "--entry",
                            entry_id,
                            "--server",
                            str(fake_server),
                            "--test-model",
                            str(fake_gguf),
                            "--cache",
                            str(cache_dir),
                            "--models-dir",
                            str(models_dir),
                        ]
                    )
            self.assertEqual(rc, 0)
            self.assertFalse(models_dir.exists(), "--shapes-only must not create --models-dir")
            self.assertEqual(checked, [cache_dir / f"{entry_id}.jinja"])
            self.assertIn(f"PASS {entry_id}", out.getvalue())

    def test_shapes_only_reads_the_cached_template(self):
        with tempfile.TemporaryDirectory() as td:
            cache_dir = pathlib.Path(td) / "cache"
            cache_dir.mkdir()
            entry_id = next(iter(ct.CATALOG["models"].keys()))
            cached_file = cache_dir / f"{entry_id}.jinja"
            cached_file.write_text("cached-template-body", encoding="utf-8")

            def forbid_network(*_args, **_kwargs):
                raise AssertionError("network must not be called when template is cached")

            seen_text: list[str] = []

            def fake_checker(_srv, _mdl, tpl_path, *, ctx=4096):
                seen_text.append(tpl_path.read_text(encoding="utf-8"))

            out = io.StringIO()
            with redirect_stdout(out):
                rc = ct.run_shapes_only(
                    [entry_id],
                    server_bin="/fake/llama-server",
                    test_model="/fake/tiny.gguf",
                    cache_dir=cache_dir,
                    fetch_remote=forbid_network,
                    checker=fake_checker,
                )
            self.assertEqual(rc, 0)
            self.assertEqual(seen_text, ["cached-template-body"])
            self.assertIn("Summary: 1/1", out.getvalue())


if __name__ == "__main__":
    unittest.main()
