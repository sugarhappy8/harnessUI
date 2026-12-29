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
        self.assertEqual(arch.find_cycles({"a": ["a"]}), [["a", "a"]])

    def test_find_cycles_reports_a_cycle_that_runs_through_another_one(self) -> None:
        graph = {"app": ["model", "new"], "model": ["app"], "new": ["model"]}
        self.assertEqual(arch.find_cycles(graph), [["app", "model", "app"], ["app", "new", "model", "app"]])

    def test_a_new_store_cycle_through_an_allowed_one_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            store = Path(tmp) / "src/store"
            store.mkdir(parents=True)
            (store / "app.ts").write_text('import { m } from "./modelChange";\n', encoding="utf-8")
            (store / "modelChange.ts").write_text('import { a } from "./app";\n', encoding="utf-8")
            self.assertEqual(arch.check_frontend_boundaries(Path(tmp)), [])

            (store / "app.ts").write_text(
                'import { m } from "./modelChange";\nimport { n } from "./newSlice";\n', encoding="utf-8"
            )
            (store / "newSlice.ts").write_text('import { m } from "./modelChange";\n', encoding="utf-8")
            errs = arch.check_frontend_boundaries(Path(tmp))
            self.assertEqual(len(errs), 1, errs)
            self.assertIn("src/store/newSlice.ts", errs[0])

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

    def test_extract_registered_handlers_ignores_comment_brackets_and_cfg_attrs(self) -> None:
        lib_src = """
        #[cfg(test)]
        fn fake_test_setup() {
            let _ = tauri::generate_handler![should_not::appear];
        }

        pub fn run() {
            tauri::Builder::default()
                .invoke_handler(tauri::generate_handler![
                    chat::first_cmd,
                    // [0.0.7 P2] A comment with closing brackets ] and [extra]
                    /* nested /* ] */ block comment [still comment] */
                    hub::second_cmd,
                    #[cfg(target_os = "macos")]
                    platform::third_cmd,
                    // Final entry without a trailing comma
                    last::fourth_cmd
                ]);
        }
        """
        self.assertEqual(
            indexer.extract_registered_handlers(lib_src),
            [
                "chat::first_cmd",
                "hub::second_cmd",
                "platform::third_cmd",
                "last::fourth_cmd",
            ],
        )

    def test_collect_tauri_commands_survives_mid_file_cfg_test_and_strings(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "src-tauri" / "src"
            src.mkdir(parents=True)
            (src / "lib.rs").write_text(
                """
                pub fn run() {
                    let _ = tauri::generate_handler![
                        sample::top_cmd,
                        // [0.6.7] bracket in comment must not stop handler scan
                        sample::after_mod_decl,
                        sample::after_inline_tests,
                    ];
                }
                """,
                encoding="utf-8",
            )
            (src / "sample.rs").write_text(
                """
#[tauri::command]
pub fn top_cmd() {}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) fn test_only_helper() {
    let fake = "#[tauri::command]\\npub fn not_a_command() {}";
    let _ = fake;
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn after_mod_decl() {}

#[cfg(test)]
mod inline_tests {
    #[tauri::command]
    pub fn test_only_cmd() {}

    #[test]
    fn checks_command_string() {
        let s = r#"#[tauri::command]\npub fn inside_raw_string() {}"#;
        assert!(!s.is_empty());
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn after_inline_tests() {}

#[tauri::command]
pub fn unregistered_cmd() {}
                """.lstrip(),
                encoding="utf-8",
            )

            cmds = indexer.collect_tauri_commands(root)
            by_name = {c["name"]: c for c in cmds}
            self.assertEqual(
                set(by_name),
                {"top_cmd", "after_mod_decl", "after_inline_tests", "unregistered_cmd"},
            )
            self.assertTrue(by_name["top_cmd"]["registered"])
            self.assertTrue(by_name["after_mod_decl"]["registered"])
            self.assertTrue(by_name["after_inline_tests"]["registered"])
            self.assertFalse(by_name["unregistered_cmd"]["registered"])

            prod, test = indexer.split_rust_lines(src / "sample.rs")
            self.assertGreater(prod, 10)
            self.assertGreater(test, 10)
            self.assertEqual(prod + test, len((src / "sample.rs").read_text(encoding="utf-8").splitlines()))

    def test_check_index_detects_missing_or_unregistered_ipc_commands(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "src-tauri" / "src").mkdir(parents=True)
            (root / "docs" / "architecture").mkdir(parents=True)
            (root / "src-tauri" / "src" / "lib.rs").write_text(
                "pub fn run() { tauri::generate_handler![a::one, a::two,]; }\n",
                encoding="utf-8",
            )
            (root / "docs" / "architecture" / "codebase-index.json").write_text(
                '{"crates": [], "features": [], "tauriCommands": [{"name": "one", "registered": false}]}\n',
                encoding="utf-8",
            )
            errs = arch.check_index_and_features(root)
            joined = "\n".join(errs)
            self.assertIn("missing 1 registered Tauri command(s)", joined)
            self.assertIn("two", joined)
            self.assertIn("marks 1 registered Tauri command(s) as unregistered", joined)
            self.assertIn("one", joined)

    def test_live_repository_passes_all_checks(self) -> None:
        self.assertEqual(arch.check_markdown_docs(ROOT), [])
        self.assertEqual(arch.check_index_and_features(ROOT), [])
        self.assertEqual(arch.check_rust_crate_boundaries(ROOT), [])
        self.assertEqual(arch.check_frontend_boundaries(ROOT), [])

    def test_codebase_index_is_deterministic_and_complete(self) -> None:
        first = indexer.build_index()
        second = indexer.build_index()
        self.assertEqual(first, second)
        self.assertGreaterEqual(len(first["crates"]), 16)
        registered = indexer.extract_registered_handlers(
            (ROOT / "src-tauri" / "src" / "lib.rs").read_text(encoding="utf-8")
        )
        self.assertGreaterEqual(len(registered), 368)
        self.assertEqual(first["summary"]["registeredTauriCommandCount"], len(registered))
        self.assertEqual(first["summary"]["tauriCommandCount"], len(registered))


if __name__ == "__main__":
    unittest.main()
