#!/usr/bin/env python3
"""Unit tests for scripts/check_architecture.py and scripts/gen_codebase_index.py."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

import check_architecture as arch  # noqa: E402
import gen_codebase_index as indexer  # noqa: E402


class ArchitectureChecksTest(unittest.TestCase):
    def test_expand_brace_path(self) -> None:
        self.assertEqual(
            arch.expand_brace_path("src/lib/types/{chat,runtime}.ts"),
            ["src/lib/types/chat.ts", "src/lib/types/runtime.ts"],
        )
        self.assertEqual(arch.expand_brace_path("src/lib/ipc.ts"), ["src/lib/ipc.ts"])

    def test_find_cycles_detects_loop_and_accepts_dag(self) -> None:
        dag = {"a": ["b", "c"], "b": ["c"], "c": []}
        self.assertEqual(arch.find_cycles(dag), [])

        cyclic = {"a": ["b"], "b": ["c"], "c": ["a"]}
        cycles = arch.find_cycles(cyclic)
        self.assertTrue(cycles)
        self.assertEqual(cycles[0][0], cycles[0][-1])

    def test_frontend_boundary_detects_ui_store_import_and_cycle(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "src/components/ui").mkdir(parents=True)
            (root / "src/store").mkdir(parents=True)
            (root / "src/lib/types").mkdir(parents=True)

            (root / "src/store/a.ts").write_text('import { b } from "./b";\nexport const a = b;\n', encoding="utf-8")
            (root / "src/store/b.ts").write_text('import { a } from "./a";\nexport const b = a;\n', encoding="utf-8")
            (root / "src/components/ui/Bad.tsx").write_text('import { a } from "../../store/a";\nexport const x = a;\n', encoding="utf-8")
            (root / "src/lib/types/bad.ts").write_text('import { a } from "../../store/a";\nexport type T = typeof a;\n', encoding="utf-8")

            errs = arch.check_frontend_boundaries(root)
            joined = "\n".join(errs)
            self.assertIn("Circular TypeScript import", joined)
            self.assertIn("UI primitive `src/components/ui/Bad.tsx`", joined)
            self.assertIn("Type module `src/lib/types/bad.ts`", joined)

    def test_live_repository_passes_all_checks(self) -> None:
        self.assertEqual(arch.check_markdown_docs(ROOT), [])
        self.assertEqual(arch.check_index_and_features(ROOT), [])
        self.assertEqual(arch.check_rust_crate_boundaries(ROOT), [])
        self.assertEqual(arch.check_frontend_boundaries(ROOT), [])

    def test_codebase_index_is_deterministic(self) -> None:
        first = indexer.build_index()
        second = indexer.build_index()
        self.assertEqual(first, second)
        self.assertGreaterEqual(len(first["crates"]), 16)
        self.assertGreaterEqual(len(first["tauriCommands"]), 300)


if __name__ == "__main__":
    unittest.main()
