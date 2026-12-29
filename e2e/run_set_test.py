#!/usr/bin/env python3
"""Unit tests for e2e/run_set.py (0.6.0, E7.1a). No browser or dev server needed."""
from __future__ import annotations

import io
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
from contextlib import redirect_stderr, redirect_stdout

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "e2e"))

import run_set as rs  # noqa: E402
import webdriver  # noqa: E402


class RunSetTests(unittest.TestCase):
    def test_pr_set_names_three_scenarios(self):
        self.assertEqual(
            rs.SETS["pr"],
            ("scripted_agent.py", "m1_chat.py", "m8_offline.py"),
        )
        for script in rs.SETS["pr"]:
            self.assertTrue(
                (ROOT / "e2e" / script).is_file(),
                f"e2e/{script} must exist",
            )
        self.assertIn("http://localhost:1420/", rs.DEV_URLS)
        self.assertIn("http://127.0.0.1:1420/", rs.DEV_URLS)

    def test_unknown_set_is_refused(self):
        err = io.StringIO()
        with redirect_stderr(err):
            code, results = rs.run_set("not-a-real-set", start_dev=False)
        self.assertNotEqual(code, 0)
        self.assertEqual(results, [])
        self.assertIn("not-a-real-set", err.getvalue())

    def test_a_failed_scenario_fails_the_set(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            e2e_dir = root / "e2e"
            out_dir = root / "out"
            e2e_dir.mkdir()
            (e2e_dir / "scripted_agent.py").write_text(
                "import os, pathlib, sys\n"
                "pathlib.Path(os.environ['E2E_OUT'], 'seen.txt').write_text(os.environ.get('APP_BIN', ''))\n"
                "sys.exit(0)\n",
                encoding="utf-8",
            )
            (e2e_dir / "m1_chat.py").write_text("import sys; sys.exit(1)\n", encoding="utf-8")
            (e2e_dir / "m8_offline.py").write_text(
                "import os, pathlib, sys\n"
                "pathlib.Path(os.environ['E2E_OUT'], 'ran.txt').write_text(os.environ.get('TEST_GGUF', ''))\n"
                "sys.exit(0)\n",
                encoding="utf-8",
            )
            buf = io.StringIO()
            env = {
                "PATH": "",
                "APP_BIN": "/fake/app",
                "TEST_GGUF": "/fake/model.gguf",
                "APP_DEV_LLAMA_DIR": "/fake/llama",
            }
            with redirect_stdout(buf):
                code, results = rs.run_set(
                    "pr",
                    e2e_dir=e2e_dir,
                    root=root,
                    out_dir=out_dir,
                    env=env,
                    start_dev=False,
                )
            self.assertEqual(code, 1)
            self.assertEqual([(name, rc) for name, rc, _ in results], [
                ("scripted_agent.py", 0),
                ("m1_chat.py", 1),
                ("m8_offline.py", 0),
            ])
            self.assertEqual((out_dir / "scripted_agent" / "seen.txt").read_text(encoding="utf-8"), "/fake/app")
            self.assertEqual((out_dir / "m8_offline" / "ran.txt").read_text(encoding="utf-8"), "/fake/model.gguf")
            out = buf.getvalue()
            self.assertIn("PASS", out)
            self.assertIn("FAIL", out)
            self.assertIn("m1_chat.py", out)

    @unittest.skipUnless(sys.platform == "linux", "copies are looked for on Linux only")
    def test_a_session_waits_for_the_copy_that_is_still_closing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            app = os.path.join(tmp, "app")
            shutil.copy(shutil.which("sleep") or "/bin/sleep", app)
            self.assertEqual(webdriver.running_copies(app), [])
            closing = subprocess.Popen([app, "0.6"])
            try:
                self.assertEqual(webdriver.running_copies(app), [closing.pid])
                with self.assertRaisesRegex(webdriver.WebDriverError, "still running"):
                    webdriver.wait_until_gone(app, timeout=0.1)
                webdriver.wait_until_gone(app, timeout=20)
                self.assertEqual(webdriver.running_copies(app), [])
            finally:
                closing.kill()
                closing.wait()

    @unittest.skipUnless(sys.platform == "linux", "copies are looked for on Linux only")
    def test_a_copy_the_driver_left_open_is_ended_with_its_session(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            app = os.path.join(tmp, "app")
            shutil.copy(shutil.which("sleep") or "/bin/sleep", app)
            left = subprocess.Popen([app, "60"])
            # Ended by the test's own parent, a child stays until it is waited for.
            waiter = threading.Thread(target=left.wait, daemon=True)
            waiter.start()
            webdriver.end_copies(app, timeout=0.1)
            waiter.join(10)
            self.assertEqual(left.returncode, -9)
            self.assertEqual(webdriver.running_copies(app), [])


if __name__ == "__main__":
    unittest.main()
