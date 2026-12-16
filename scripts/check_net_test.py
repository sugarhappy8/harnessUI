#!/usr/bin/env python3
"""Tests for scripts/check-net.sh (0.6.0 E6.3)."""

from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "check-net.sh"


def run_check(tree: Path, *extra: str) -> subprocess.CompletedProcess[str]:
    script_copy = tree / "scripts" / "check-net.sh"
    script_copy.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(SCRIPT, script_copy)
    cmd = ["bash", "scripts/check-net.sh", *extra]
    return subprocess.run(
        cmd,
        cwd=tree,
        capture_output=True,
        text=True,
        check=False,
    )


def write(tree: Path, rel: str, text: str) -> None:
    p = tree / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


class CheckNetTest(unittest.TestCase):
    def test_a_builder_below_an_early_cfg_test_helper_is_caught(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            write(
                tree,
                "crates/runtime/src/packs.rs",
                "#[cfg(test)]\n"
                "fn helper() {}\n\n"
                "fn real_client() {\n"
                "    let _ = reqwest::Client::builder().build();\n"
                "}\n\n"
                "#[cfg(test)]\n"
                "mod tests {}\n",
            )
            res = run_check(tree)
            self.assertNotEqual(res.returncode, 0, res.stdout)
            self.assertIn("crates/runtime/src/packs.rs:5", res.stdout)

    def test_an_unmarked_builder_in_a_test_module_is_caught(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            write(
                tree,
                "src-tauri/src/hub.rs",
                "fn ok() {}\n\n"
                "#[cfg(test)]\n"
                "mod tests {\n"
                "    use reqwest::Client;\n"
                "    fn t() {\n"
                "        let _ = Client::new();\n"
                "    }\n"
                "}\n",
            )
            res = run_check(tree)
            self.assertNotEqual(res.returncode, 0, res.stdout)
            self.assertIn("src-tauri/src/hub.rs:7", res.stdout)

    def test_marked_lines_test_files_and_comments_pass(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            write(
                tree,
                "crates/net/src/lib.rs",
                "fn build() { let _ = reqwest::Client::builder(); }\n",
            )
            write(
                tree,
                "crates/mcp-host/src/http.rs",
                "fn wrap(c: &net::NetClient) { let _ = c.library_parts(); }\n",
            )
            write(
                tree,
                "crates/models/src/hf.rs",
                "// Never call reqwest::Client::builder() directly.\n"
                "fn ok() { let _ = reqwest::Client::new(); // net-ok: test exemption\n}\n",
            )
            write(
                tree,
                "crates/runtime/tests/loopback.rs",
                "fn t() { let _ = reqwest::Client::builder(); }\n",
            )
            write(
                tree,
                "src-tauri/src/share/tests.rs",
                "fn t() { let _ = reqwest::Client::builder(); }\n",
            )
            write(
                tree,
                "src-tauri/src/share/foo_tests.rs",
                "fn t() { let _ = reqwest::Client::builder(); }\n",
            )
            res = run_check(tree)
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)

    def test_names_that_end_in_client_are_not_clients(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            write(
                tree,
                "crates/agent/src/client.rs",
                "use reqwest::StatusCode;\n"
                "pub struct OpenAiClient;\n"
                "impl OpenAiClient { pub fn new() -> Self { Self } }\n"
                "fn f() { let _ = OpenAiClient::new(); let _ = StatusCode::OK; }\n",
            )
            res = run_check(tree)
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)

    def test_library_parts_outside_mcp_host_is_caught(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            write(
                tree,
                "crates/search/src/fetch.rs",
                "fn sneak(c: &net::NetClient) { let _ = c.library_parts(); }\n",
            )
            res = run_check(tree)
            self.assertNotEqual(res.returncode, 0, res.stdout)
            self.assertIn("crates/search/src/fetch.rs:1", res.stdout)

    def test_a_root_folder_can_be_given(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            other = base / "other"
            write(
                other,
                "crates/foo/src/lib.rs",
                "fn bad() { let _ = StreamableHttpClientTransport::from_uri(\"x\"); }\n",
            )
            res = subprocess.run(
                ["bash", str(SCRIPT), str(other)],
                cwd=base,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(res.returncode, 0, res.stdout)
            self.assertIn("crates/foo/src/lib.rs:1", res.stdout)

    def test_a_clean_tree_passes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            write(
                tree,
                "crates/runtime/src/lib.rs",
                "pub fn ok() { let _ = net::loopback().build(); }\n",
            )
            res = run_check(tree)
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
            self.assertIn("network check passed", res.stdout)


if __name__ == "__main__":
    unittest.main()
