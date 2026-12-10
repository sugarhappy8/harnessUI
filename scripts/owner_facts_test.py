#!/usr/bin/env python3
"""Tests for scripts/owner_facts.py, the machine's facts for the owner's try-out notes (F1.2).

They check that the block has every line the notes need, each with its own value; that it never
shows the computer's name, the user's name or a path under the home folder; that a missing tool
shows "unknown" instead of an error; that the Windows branch asks PowerShell only when wmic is
gone, and falls back to Python's processor description when both fail; that a tool gets no
standard input; that the Mac branch reads sysctl and system_profiler; that the app version and the
two builds come from the pinned files; and that wmic's UTF-16 output is read as text.

    python3 -I scripts/owner_facts_test.py

Standard library only.
"""

import json
import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import owner_facts as of  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent

MADE_UP = {
    "os": "Test-OS-1.0",
    "cpu": "Test CPU 1",
    "ram": "16 GB",
    "gpu": "Test GPU 1",
    "app": "harnessUI 9.9.9",
    "llama": "b00000",
    "studio": "master-0000-0000000",
}

SYSTEM_PROFILER_MAC = """Graphics/Displays:

    Apple M5:

      Chipset Model: Apple M5
      Type: GPU
      Bus: Built-In
      Total Number of Cores: 10
"""


class TheBlock(unittest.TestCase):
    def test_format_block_has_every_line(self):
        lines = of.format_block(MADE_UP).splitlines()
        self.assertEqual(lines[0], "```")
        self.assertEqual(lines[-1], "```")
        self.assertEqual(lines[1:-1], [
            "OS: Test-OS-1.0",
            "CPU: Test CPU 1",
            "RAM: 16 GB",
            "GPU: Test GPU 1",
            "App: harnessUI 9.9.9",
            "llama.cpp build: b00000",
            "Studio engine build: master-0000-0000000",
        ])

    def test_no_user_name_or_computer_name(self):
        with mock.patch("platform.node", return_value="SECRET-HOST"), \
                mock.patch("getpass.getuser", return_value="secret-user"), \
                mock.patch("os.path.expanduser", return_value="/home/secret-user"):
            block = of.format_block(of.collect())
        self.assertIn("OS:", block)
        for secret in ("SECRET-HOST", "secret-user", "/home/secret-user"):
            self.assertNotIn(secret, block)

    def test_missing_tool_is_not_an_error(self):
        for system in ("Windows", "Darwin"):
            with self.subTest(system=system):
                with mock.patch("platform.system", return_value=system), \
                        mock.patch("platform.processor", return_value=""), \
                        mock.patch.object(of, "run_command",
                                          side_effect=FileNotFoundError("no such tool")):
                    block = of.format_block(of.collect())
                self.assertIn("GPU: unknown", block)
                self.assertIn("CPU: unknown", block)
                self.assertIn("RAM: unknown", block)


class TheMachineBranches(unittest.TestCase):
    def test_windows_asks_powershell_when_wmic_is_gone(self):
        answers = {
            "Win32_Processor": "AMD Ryzen Test 9000 8-Core Processor\r\n",
            "Win32_ComputerSystem": "34359738368\r\n\r\n",
            "Win32_VideoController": "AMD Radeon Test\r\nIntel Test\r\n",
        }
        calls = []

        def fake_run(args):
            calls.append(args[0])
            if args[0] == "wmic":
                raise FileNotFoundError("wmic is not installed")
            if args[0] == "powershell":
                return answers[next(name for name in answers if name in args[-1])]
            raise FileNotFoundError(args[0])

        with mock.patch("platform.system", return_value="Windows"), \
                mock.patch.object(of, "run_command", side_effect=fake_run):
            facts = of.collect()
        self.assertEqual(facts["cpu"], "AMD Ryzen Test 9000 8-Core Processor")
        self.assertEqual(facts["ram"], "32 GB")
        self.assertEqual(facts["gpu"], "AMD Radeon Test; Intel Test")
        self.assertIn("wmic", calls)
        self.assertIn("powershell", calls)

    def test_windows_reads_wmic_and_never_asks_powershell_when_wmic_answers(self):
        answers = {
            "cpu": "Name  \r\r\nAMD Ryzen Test 9000 8-Core Processor  \r\r\n\r\r\n",
            "computersystem": "TotalPhysicalMemory  \r\r\n34359738368  \r\r\n\r\r\n",
            "path": "Name  \r\r\nAMD Radeon Test  \r\r\nIntel Test  \r\r\n\r\r\n",
        }
        calls = []

        def fake_run(args):
            calls.append(args[0])
            if args[0] == "wmic":
                return answers[args[1]]
            raise AssertionError(f"PowerShell or another tool was asked: {args[0]}")

        with mock.patch("platform.system", return_value="Windows"), \
                mock.patch.object(of, "run_command", side_effect=fake_run):
            facts = of.collect()
        self.assertEqual(facts["cpu"], "AMD Ryzen Test 9000 8-Core Processor")
        self.assertEqual(facts["ram"], "32 GB")
        self.assertEqual(facts["gpu"], "AMD Radeon Test; Intel Test")
        self.assertIn("wmic", calls)

    def test_windows_cpu_falls_back_to_the_processor_family_when_both_tools_fail(self):
        family = "Family 6 Model 1 Stepping 1, TestVendor"
        with mock.patch("platform.system", return_value="Windows"), \
                mock.patch("platform.processor", return_value=family), \
                mock.patch.object(of, "run_command",
                                  side_effect=FileNotFoundError("no such tool")):
            facts = of.collect()
        self.assertEqual(facts["cpu"], family)
        self.assertEqual(facts["gpu"], "unknown")

    def test_the_mac_branch_reads_sysctl_and_system_profiler(self):
        answers = {
            ("sysctl", "-n", "machdep.cpu.brand_string"): "Apple M5\n",
            ("sysctl", "-n", "hw.memsize"): "17179869184\n",
        }

        def fake_run(args):
            if tuple(args) in answers:
                return answers[tuple(args)]
            if args[0] == "system_profiler":
                return SYSTEM_PROFILER_MAC
            raise FileNotFoundError(args[0])

        with mock.patch("platform.system", return_value="Darwin"), \
                mock.patch.object(of, "run_command", side_effect=fake_run):
            facts = of.collect()
        self.assertEqual(facts["cpu"], "Apple M5")
        self.assertEqual(facts["ram"], "16 GB")
        self.assertEqual(facts["gpu"], "Apple M5")


class ThePinnedFacts(unittest.TestCase):
    def test_the_app_version_and_the_two_builds_come_from_the_pinned_files(self):
        tauri = json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))
        llama = json.loads((ROOT / "llama.lock.json").read_text(encoding="utf-8"))
        studio = json.loads((ROOT / "sd.lock.json").read_text(encoding="utf-8"))
        with mock.patch.object(of, "run_command", side_effect=FileNotFoundError("no such tool")):
            facts = of.collect()
        self.assertEqual(facts["app"], f"harnessUI {tauri['version']}")
        self.assertEqual(facts["llama"], llama["llama_cpp"]["tag"])
        self.assertEqual(facts["studio"], studio["sd_cpp"]["tag"])


class TheToolsText(unittest.TestCase):
    def test_wmic_utf16_output_is_read_as_text_without_the_heading_or_a_no_instance_note(self):
        wmic_bytes = "Name\r\r\nAMD Ryzen Test\r\r\n\r\r\n".encode("utf-16")
        self.assertEqual(of.values_of(of.decode(wmic_bytes), heading="Name"), ["AMD Ryzen Test"])
        self.assertEqual(of.values_of("Name\r\n\r\n", heading="Name"), [])
        self.assertEqual(of.values_of("No Instance(s) Available.\r\n", heading="Name"), [])

    def test_a_tool_gets_no_standard_input_so_it_cannot_wait_for_a_key(self):
        done = subprocess.CompletedProcess(args=["tool"], returncode=0, stdout=b"ok\n")
        with mock.patch("subprocess.run", return_value=done) as run:
            self.assertEqual(of.run_command(["tool"]), "ok\n")
        self.assertIs(run.call_args.kwargs["stdin"], subprocess.DEVNULL)


if __name__ == "__main__":
    unittest.main()
