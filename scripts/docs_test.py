#!/usr/bin/env python3
"""ARCHITECTURE.md against the files it describes (0.0.6).

The sentences about rea's tests and CI (9.3, 13.6, 16 and 17) are checked against
`.github/workflows/reverse.yml` and `ci.yml`, `e2e/scripted_agent.py` and the files they
name, and no `TODO(lead)` marker may be left in ARCHITECTURE.md. SECURITY.md, CHANGELOG.md
and docs/dev/0.0.6/item5-spec.md may claim no more of those checks than ARCHITECTURE.md
does. ARCHITECTURE.md and docs/dev/0.0.6/item6-spec.md state the `llama-fit-params` time
limit the code sets. What the docs say about Studio (0.1.0: hosts, money rules, audit row,
CSP, the engine pin, the local rules and the scope note) is checked against the code that
keeps it, and CHANGELOG.md's 0.1.0 entry must say what Studio adds, local first. What
README.md, SECURITY.md and ARCHITECTURE.md say about Voice (0.3.0: the consent statement, the
AI label, the loopback rule, what never leaves the computer, the files of its section) and the
preview harness's Voice flags are checked against the code, and so is what they say about Talk
(0.4.1: what it keeps, its limits, the files of its section, no new backend command). The text
written for the website in 0.5.0 (docs/dev/0.5.0/a9-website-wording.md: the microphone, Talk,
the speech model, undo) may say only what SECURITY.md's sections on speaking instead of typing
and on Talk say. A failure names the sentence to correct. The owner's try-out notes
(docs/dev/0.4.1/owner-tryout.md, 0.5.0 F1.1) keep every section, check id, grid cell and
words-and-sounds row that the triage reads; only that structure is checked, never the answers.
What ARCHITECTURE.md 11 says about a catalog's `minAppVersion` and tested voice and speech entries
names the catalog's own sections and what the code has, and the 0.5.0 CHANGELOG entry says as a
Known limit that versions before 0.5.0 ignore the key (0.5.0 F3.3).
README.md's Signing table names every Apple secret that `.github/workflows/release.yml` reads
(0.5.0 F4.2). README.md's macOS line says that Intel Macs are not tested on real hardware, and the
0.5.0 CHANGELOG entry carries that as a Known limit (0.5.0 F7.3). docs/dev/0.5.0/measurements.md
(0.5.0 F8.1) has the How to measure steps and a table per measurement, M-A to M-F, with the same
run columns, and says where M-A's speed is read: the gauge's tooltip under a reply. The Mac build's
entitlements (0.5.0 A11: the microphone and nothing else), the hardened runtime they are needed for
and the Info.plist's microphone sentence are checked against the configs, and so is what
ARCHITECTURE.md and README.md say about them. SECURITY.md, ARCHITECTURE.md, README.md and the 0.5.0
CHANGELOG entry say what Allow all asks after outside content and that it does not see what a
script or a build does once it runs (0.5.0 A2.1). The first paragraph of ARCHITECTURE.md 13.6
claims one network module, or a lint against other clients, only when the tree has them
(0.5.0 E6.6). docs/mcp-guide.md's "Servers that need you to
sign in" section (0.5.0 C19.1) says that its sign-in folder is not in the keychain and how a Mac
person finds it, its Troubleshooting table has the row for the 60-second start limit that
crates/mcp-host sets, its state words are the ones Settings shows, and its links to its own
headings resolve.

    python3 -I scripts/docs_test.py

Standard library only.
"""

import json
import plistlib
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github" / "workflows"
FILE_SUFFIXES = (".rs", ".py", ".yml", ".json", ".ts", ".tsx", ".sh", ".md")


def read(rel: str) -> str:
    path = ROOT / rel
    text = path.read_text(encoding="utf-8")
    if path.suffix in (".rs", ".ts", ".tsx"):
        sub_dir = path.with_suffix("")
        if sub_dir.is_dir():
            exts = (".rs",) if path.suffix == ".rs" else (".ts", ".tsx")
            parts = [text]
            for child in sorted(sub_dir.rglob("*")):
                name = child.name
                if (
                    child.is_file()
                    and child.suffix in exts
                    and name != "tests.rs"
                    and not name.endswith(("_test.rs", ".test.ts", ".test.tsx"))
                ):
                    parts.append(child.read_text(encoding="utf-8"))
            return "\n".join(parts)
    return text


def architecture() -> list[str]:
    return read("ARCHITECTURE.md").splitlines()


def section(heading: str) -> list[str]:
    """The lines under `heading` (a whole heading line) up to the next heading of any level."""
    lines = architecture()
    start = lines.index(heading) + 1
    end = next((i for i in range(start, len(lines)) if lines[i].startswith("#")), len(lines))
    return lines[start:end]


def paragraph(lines: list[str], start: str) -> str:
    """The one line (each paragraph and bullet is one line) that starts with `start`."""
    found = [line for line in lines if line.startswith(start)]
    if len(found) != 1:
        raise AssertionError(f"expected one line starting with {start!r}, found {len(found)}")
    return found[0]


def backticked(text: str) -> list[str]:
    return re.findall(r"`([^`]+)`", text)


def reverse_sentences() -> dict[str, str]:
    """The sentences this test keeps in step with the code, by where they are."""
    return {
        "9.3 e2e and contract tests": paragraph(section("### 9.3 Built-in servers"), "The e2e scenario `reverse-engineering`"),
        "13.6 stays offline": paragraph(section("### 13.6 Network use"), "- **What 0.0.6 adds that stays offline.**"),
        "13.6 test": paragraph(section("### 13.6 Network use"), "- **Test:**"),
        "16 reverse CI": paragraph(section("## 16. Packaging, CI and release"), "- **Reverse engineering in CI (0.0.6).**"),
        "17 added in 0.0.6": paragraph(section("## 17. Testing"), "**Added in 0.0.6.**"),
    }


def doc_paragraph(rel: str, needle: str) -> str:
    """The one paragraph of a hard-wrapped document (the lines between blank lines, joined
    with single spaces) that holds `needle`."""
    paragraphs = [" ".join(p.split()) for p in re.split(r"\n\s*\n", read(rel))]
    found = [p for p in paragraphs if needle in p]
    if len(found) != 1:
        raise AssertionError(f"{rel}: expected one paragraph holding {needle!r}, found {len(found)}")
    return found[0]


def doc_line(rel: str, needle: str) -> str:
    """The one line of a document that holds `needle`."""
    found = [line for line in read(rel).splitlines() if needle in line]
    if len(found) != 1:
        raise AssertionError(f"{rel}: expected one line holding {needle!r}, found {len(found)}")
    return found[0]


def spec_bullet(rel: str, start: str) -> str:
    """A bullet that starts with `start`, with its indented continuation lines, joined."""
    lines = read(rel).splitlines()
    first = [i for i, line in enumerate(lines) if line.startswith(start)]
    if len(first) != 1:
        raise AssertionError(f"{rel}: expected one bullet starting with {start!r}, found {len(first)}")
    out = [lines[first[0]]]
    for line in lines[first[0] + 1 :]:
        if not line.startswith("  ") or not line.strip():
            break
        out.append(line)
    return " ".join(" ".join(out).split())


def windows_blocked_programs(workflow: str) -> list[str]:
    """The programs reverse.yml gives outbound block rules on Windows."""
    block = workflow.split("$programs = @(", 1)[1].split(")", 1)[0]
    return re.findall(r"\\([\w.-]+\.exe)'", block)


def macos_blocked_protocols(workflow: str) -> list[str]:
    """The protocols reverse.yml's pf rule blocks for the test user ([] for all)."""
    rule = re.search(r"block drop out log quick on ! lo0 (.*) user reatest", workflow)
    if rule is None:
        raise AssertionError("reverse.yml has no pf rule for the test user")
    protocols = re.search(r"proto \{ ([^}]+) \}", rule.group(1))
    return [p.strip() for p in protocols.group(1).split(",")] if protocols else []


def probes() -> set[str]:
    return set(re.findall(r'^@probe\("([a-z0-9-]+)"\)', read("e2e/scripted_agent.py"), re.MULTILINE))


def jobs(workflow: str) -> set[str]:
    """The job ids of a workflow: the keys one level under `jobs:`."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8").split("\njobs:\n", 1)[1]
    return set(re.findall(r"^  ([a-z0-9-]+):\s*$", text, re.MULTILINE))


def job_blocks(workflow: str) -> dict[str, str]:
    """The text of each job of a workflow, by job id: from its id line to the next job's id line."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8").split("\njobs:\n", 1)[1]
    parts = re.split(r"^  ([a-z0-9-]+):\s*$", text, flags=re.MULTILINE)
    return {parts[i]: parts[i + 1] for i in range(1, len(parts), 2)}


class NoMarkersLeft(unittest.TestCase):
    def test_architecture_holds_no_lead_markers(self):
        left = [f"line {n}: {line[:120]}" for n, line in enumerate(architecture(), 1) if "TODO(lead)" in line]
        self.assertEqual(left, [], "confirm each sentence against the code, then drop its marker")

    def test_no_release_document_waits_for_wp9e(self):
        for doc in ("SECURITY.md", "README.md", "CHANGELOG.md"):
            left = [n for n, line in enumerate(read(doc).splitlines(), 1) if "confirm after WP9e" in line]
            self.assertEqual(left, [], f"{doc}: lines still waiting for WP9e")


class NamedFilesExist(unittest.TestCase):
    def test_every_file_and_workflow_named_exists(self):
        for where, text in reverse_sentences().items():
            for token in backticked(text):
                if re.fullmatch(r"[\w-]+\.yml", token):
                    self.assertTrue((WORKFLOWS / token).is_file(), f"{where}: no workflow {token}")
                elif re.fullmatch(r"[\w.-]+(/[\w.-]+)+/?", token) and (token.endswith("/") or token.endswith(FILE_SUFFIXES)):
                    self.assertTrue((ROOT / token).exists(), f"{where}: {token} does not exist")

    def test_the_e2e_scenarios_named_exist_and_every_reverse_scenario_is_named(self):
        text = reverse_sentences()["17 added in 0.0.6"]
        listed = text.split("e2e scenarios (`e2e/scripted_agent.py`):", 1)[1].split(";", 1)[0]
        named = set(backticked(listed))
        self.assertEqual(named - probes(), set(), "17 names scenarios scripted_agent.py does not have")
        reverse = {p for p in probes() if p.startswith("reverse-")}
        self.assertEqual(reverse - named, set(), "17 leaves out reverse-engineering scenarios")


class ReverseCiAsTheWorkflowsRunIt(unittest.TestCase):
    def setUp(self):
        self.reverse = (WORKFLOWS / "reverse.yml").read_text(encoding="utf-8")
        self.ci = (WORKFLOWS / "ci.yml").read_text(encoding="utf-8")
        self.sentences = reverse_sentences()
        self.bullet = self.sentences["16 reverse CI"]

    def test_the_programs_blocked_on_windows_are_named(self):
        programs = windows_blocked_programs(self.reverse)
        self.assertTrue(programs, "reverse.yml lists no programs to block")
        for program in programs:
            self.assertIn(f"`{program}`", self.bullet)

    def test_each_job_names_the_decompilers_it_must_test(self):
        self.assertEqual(jobs("reverse.yml"), {"linux", "windows", "macos"})
        self.assertEqual(re.findall(r"^\s+REAL_REA_REQUIRE:\s*(\S+)", self.reverse, re.MULTILINE), ["kuna,ghidra", "ghidra", "kuna"])
        self.assertIn("`REAL_REA_REQUIRE`", self.bullet)

    def test_each_recorder_is_shown_a_control_first(self):
        self.assertGreaterEqual(self.reverse.count("192.0.2.1"), 3)
        self.assertIn("control", self.bullet)

    def test_the_linux_checker_fails_on_name_lookups(self):
        self.assertIn("htons(53)", read("scripts/check_strace.py"))
        self.assertIn("scripts/check_strace.py", self.reverse)
        self.assertIn("name lookup", self.bullet)
        self.assertIn("UDP socket to port 0", self.bullet)
        # A send on such a socket is checked by its peer (final review, area 4, I1).
        self.assertIn("checked by its peer", self.bullet)
        # Each message on its own, its address never read from a payload (security residuals).
        self.assertIn("each message of a send is judged on its own", self.bullet)
        self.assertIn("never from a payload", self.bullet)
        self.assertIn("a send on a UDP socket connected to port 0", self.bullet)
        self.assertIn("udp-port-0-send", self.reverse)
        self.assertIn("name lookup", self.sentences["13.6 stays offline"])

    def test_the_server_call_path_runs_with_the_real_rea(self):
        self.assertIn("--test fake_rea", self.reverse)
        self.assertIn("`crates/reverse/tests/fake_rea.rs`", self.bullet)

    def test_the_ghidra_digest_is_its_own_ci_job(self):
        self.assertIn("ghidra-digest", jobs("ci.yml"))
        self.assertIn("`ghidra-digest`", self.bullet)

    def test_the_offline_test_names_what_exists(self):
        test = self.sentences["13.6 test"]
        self.assertIn("`e2e/m8_offline.py`", test)
        self.assertIn('"Reverse engineering"', read("e2e/m8_offline.py"))
        if "m8_offline" not in self.ci:
            self.assertIn("not in CI", test)
        self.assertIn("owner", test)


# What each recorder of reverse.yml sees, in the words SECURITY.md uses for its programs.
PLAIN_NAMES = {"node.exe": "Node.js", "java.exe": "Java", "javaw.exe": "Java", "decompile.exe": "decompiler"}


class NoClaimBeyondWhatEachJobChecks(unittest.TestCase):
    """On Windows only the programs with a block rule are blocked and logged, and on macOS pf
    blocks only the protocols its rule names: no document may say more."""

    def setUp(self):
        self.reverse = (WORKFLOWS / "reverse.yml").read_text(encoding="utf-8")
        sentences = reverse_sentences()
        self.offline = sentences["13.6 stays offline"]
        self.bullet = sentences["16 reverse CI"]
        self.security = doc_paragraph("SECURITY.md", "the real decompilers")

    def test_13_6_names_the_programs_blocked_on_windows(self):
        for program in windows_blocked_programs(self.reverse):
            self.assertIn(f"`{program}`", self.offline, "13.6 must name what Windows blocks, as 16 does")
        self.assertNotIn("any attempt to reach another computer", self.offline)

    def test_security_names_the_programs_blocked_on_windows(self):
        for program in windows_blocked_programs(self.reverse):
            self.assertIn(program, PLAIN_NAMES, f"say in SECURITY.md that Windows blocks {program}, then add it here")
            self.assertIn(PLAIN_NAMES[program], self.security)
        self.assertNotIn("any of their processes", self.security)

    def test_the_protocols_pf_blocks_on_macos_are_named(self):
        protocols = macos_blocked_protocols(self.reverse)
        if protocols:
            words = " and ".join(p.upper() for p in protocols)
            for where, text in (("13.6", self.offline), ("16", self.bullet), ("SECURITY.md", self.security)):
                self.assertIn(words, text, f"{where}: pf blocks only {words} on macOS")
            self.assertNotIn("any packet", self.offline)


class ReleaseDocsSayWhetherTheWorkflowRan(unittest.TestCase):
    """While ARCHITECTURE.md 16 says reverse.yml has not run on GitHub, SECURITY.md and
    CHANGELOG.md say so too; once 16 says it has run, neither may still say it has not."""

    def test_security_and_changelog_agree_with_16(self):
        pending = "has not run on GitHub yet" in reverse_sentences()["16 reverse CI"]
        docs = {
            "SECURITY.md": doc_paragraph("SECURITY.md", "the real decompilers"),
            "CHANGELOG.md": doc_line("CHANGELOG.md", "the real rea and its decompilers"),
        }
        for where, text in docs.items():
            self.assertEqual("has not run" in text, pending, f"{where}: say whether reverse.yml has run, as 16 does")

    def test_the_nightly_run_is_said_where_it_runs(self):
        # Final review, area 4, I2: the workflow runs every night, and passed on all three.
        self.assertIn("schedule:", (WORKFLOWS / "reverse.yml").read_text(encoding="utf-8"))
        self.assertIn("runs every night on the default branch", reverse_sentences()["16 reverse CI"])
        self.assertIn("It runs every night on GitHub, on Linux, Windows and macOS.", doc_paragraph("SECURITY.md", "the real decompilers"))
        self.assertNotIn("unverified", reverse_sentences()["13.6 stays offline"])


class OfflineCoverAsItIs(unittest.TestCase):
    """The 13.6 Test bullet says what the offline test sees; the testing table and
    item5-spec's N6 may not lean on a release-gate test that records name lookups."""

    def setUp(self):
        self.test = reverse_sentences()["13.6 test"]
        self.ci = (WORKFLOWS / "ci.yml").read_text(encoding="utf-8")
        e2e = WORKFLOWS / "e2e.yml"
        if e2e.is_file():
            self.ci += "\n" + e2e.read_text(encoding="utf-8")

    def test_n6_names_the_cover_that_exists(self):
        n6 = spec_bullet("docs/dev/0.0.6/item5-spec.md", "- **N6.")
        if "not direct connections or name lookups" in self.test:
            self.assertNotIn("release-gate test", n6, "13.6 says no test records name lookups")
            self.assertIn("section 9", n6, "name the owner checklist that records them")

    def test_the_offline_row_says_what_runs_today(self):
        row = paragraph(section("## 17. Testing"), "| Offline |")
        notes = row.split("|")[3]
        self.assertIn("`e2e/m8_offline.py`", notes)
        self.assertIn("13.6", notes)
        if "m8_offline" not in self.ci:
            self.assertIn("by hand", notes)
            self.assertIn("planned", notes)


def fit_params_timeout_secs() -> int:
    """The limit `crates/runtime/src/llama/fit_params.rs` sets for one measurement, in seconds."""
    found = re.findall(
        r"pub const FIT_PARAMS_TIMEOUT: Duration = Duration::from_secs\((\d+)\);",
        read("crates/runtime/src/llama/fit_params.rs"),
    )
    if len(found) != 1:
        raise AssertionError(f"fit_params.rs: expected one FIT_PARAMS_TIMEOUT, found {len(found)}")
    return int(found[0])


class FitParamsLimitAsTheCodeSetsIt(unittest.TestCase):
    """Every place ARCHITECTURE.md and item6-spec.md state `FIT_PARAMS_TIMEOUT` gives the
    number of seconds the code sets."""

    def setUp(self):
        self.secs = fit_params_timeout_secs()

    def test_item6_spec_states_the_limit_the_code_sets(self):
        spec = "docs/dev/0.0.6/item6-spec.md"
        sketch = re.findall(r"FIT_PARAMS_TIMEOUT: Duration = Duration::from_secs\((\d+)\)", read(spec))
        self.assertEqual(sketch, [str(self.secs)], f"{spec}: the fit_params.rs interface sketch")
        self.assertIn(f"(`FIT_PARAMS_TIMEOUT`, {self.secs} s", spec_bullet(spec, "- **I6-14 "), f"{spec}: I6-14")

    def test_architecture_states_the_limit_the_code_sets(self):
        rows = [r for r in architecture() if r.startswith("| `llama-fit-params` (0.0.6) |")]
        self.assertEqual(len(rows), 2, "the process table row (4) and the threat table row (13)")
        process_row, threat_row = rows
        self.assertIn(f"or {self.secs} s (`FIT_PARAMS_TIMEOUT`)", process_row, "4: the process table row")
        self.assertIn(f"scrubbed environment, {self.secs} s,", threat_row, "13: the threat table row")
        measurement = paragraph(architecture(), "2. *The measurement,*")
        self.assertIn(f"killed after {self.secs} s", measurement, "7.7: the measurement")


class LlamaPinDocs(unittest.TestCase):
    """What ARCHITECTURE.md says about the llama.cpp pin is the lock's, and its how-to-bump list
    names only files, flags and tests that exist."""

    HOWTO = "#### How to bump the llama.cpp pin"

    def lock(self) -> dict:
        return json.loads(read("llama.lock.json"))

    def cuda(self) -> dict:
        return next(pack for pack in self.lock()["packs"] if pack["id"] == "cuda")

    def test_the_pin_the_docs_name_is_the_locks(self):
        pin = self.lock()["llama_cpp"]
        design = paragraph(section("## 2. What the research changed"), "- **llama.cpp** now has stable version tags.")
        self.assertIn(f"pins **v{pin['version']}** (build `{pin['tag']}`)", design)
        layout = "\n".join(section("### 7.1 Pinning and layout"))
        self.assertIn(f"pins llama.cpp **v{pin['version']} (`{pin['tag']}`)**", layout)

    def test_the_file_names_in_the_7_1_table_are_the_locks(self):
        layout = "\n".join(section("### 7.1 Pinning and layout"))
        for entry in self.lock()["installer"]["windows-x86_64"]["files"] + self.cuda()["files"]:
            self.assertIn(f"`{entry['name']}`", layout, "7.1's table names the archives the lock pins")
        self.assertIn(f"`<local data>/backends/{self.cuda()['dir']}/`", layout)

    def test_the_cuda_version_and_size_are_the_locks(self):
        cuda = self.cuda()
        version = re.search(r"cuda-(\d+\.\d+)-x64", cuda["files"][0]["name"]).group(1)
        row = paragraph(section("### 1.1 Installer and GPU backends"), "| D4 |")
        self.assertIn(f"pinned llama.cpp ({version})", row)
        download = sum(f["size"] for f in cuda["files"]) / 1e9
        numbers = paragraph(section("### 1.1 Installer and GPU backends"), "| CUDA 13 |")
        self.assertIn(f"| {download:.2f} GB |", numbers, "Backends in numbers: the CUDA download is the lock's sizes added")

    def rocm(self) -> dict:
        return next(pack for pack in self.lock()["packs"] if pack["id"] == "rocm")

    def test_the_rocm_download_the_docs_name_is_the_locks(self):
        rocm = self.rocm()
        layout = "\n".join(section("### 7.1 Pinning and layout"))
        for entry in rocm["files"]:
            self.assertIn(f"`{entry['name']}`", layout, "7.1's table names the ROCm archive the lock pins")
        self.assertIn(f"`<local data>/backends/{rocm['dir']}/`", layout)
        download = sum(f["size"] for f in rocm["files"]) / 1e9
        numbers = paragraph(section("### 1.1 Installer and GPU backends"), "| ROCm |")
        self.assertIn(f"| {download:.2f} GB |", numbers, "Backends in numbers: the ROCm download is the lock's size")
        bullet = paragraph(section("### 7.1 Pinning and layout"), "- **One build per directory.**")
        commit = rocm["upstream_llama_cpp_commit"]
        self.assertRegex(commit, r"^[0-9a-f]{40}$", "the lock writes the commit of the ROCm build in full")
        self.assertIn(f"`{commit[:9]}`", bullet, "7.1 names the llama.cpp commit the ROCm build comes from")

    def test_the_rocm_list_is_said_to_be_checked_by_tests_that_exist(self):
        bullet = paragraph(section("### 7.1 Pinning and layout"), "- **The architecture list.**")
        arch = read("crates/models/src/arch.rs")
        for words in ("`catalog/llama-architectures-rocm.txt`", "`--pack rocm`", "a second llama.cpp", "no step down to Vulkan"):
            self.assertIn(words, bullet)
        for test in ("the_rocm_download_knows_every_architecture_the_list_claims", "the_rocm_list_was_made_from_the_commit_of_the_download"):
            self.assertIn(f"fn {test}", arch)
            self.assertIn(f"`{test}`", bullet)
        self.assertNotIn("knows fewer names than the list; the list does not know that", bullet)
        step = paragraph(section(self.HOWTO), "8. **The ROCm download")
        for words in ("`qualification-data`", "`upstream_sha`", "`--pack rocm`", "`ROCM_MAX_DIR_CHARS`", "checksums.txt"):
            self.assertIn(words, step)
        self.assertIn("pub const ROCM_MAX_DIR_CHARS", read("crates/runtime/src/packs.rs"))

    def test_the_bump_list_names_files_that_exist(self):
        text = "\n".join(section(self.HOWTO))
        self.assertGreater(len(text), 1000, "the how-to-bump list is missing")
        paths = set(re.findall(r"(?<![\w./-])((?:scripts|crates|catalog|third_party)/[\w./-]+[\w/])", text))
        self.assertIn("scripts/update_llama_archs.py", paths)
        for rel in sorted(paths):
            self.assertTrue((ROOT / rel).exists(), f"the how-to-bump list names {rel}, which does not exist")

    def test_the_bump_list_names_flags_and_tests_that_exist(self):
        text = "\n".join(section(self.HOWTO))
        script = read("scripts/update_llama_archs.py")
        for flag in ("--source", "--check", "--pack"):
            self.assertIn(flag, text)
            self.assertIn(f'"{flag}"', script, f"update_llama_archs.py has no {flag}")
        crates = {"runtime": "crates/runtime", "agent": "crates/agent", "mcp-host": "crates/mcp-host"}
        seen = 0
        for crate, tests in re.findall(r"cargo test -p (\S+)((?: --test \w+)+)", text):
            for name in re.findall(r"--test (\w+)", tests):
                seen += 1
                self.assertTrue((ROOT / crates[crate] / "tests" / f"{name}.rs").is_file(), f"{crate}: no test file {name}.rs")
        self.assertGreaterEqual(seen, 6)
        for name in ("mentions", "load_settings"):
            self.assertIn("LLAMA_SERVER_BIN", read(f"src-tauri/src/{name}.rs"), f"{name}.rs does not read LLAMA_SERVER_BIN")
        ci = read(".github/workflows/ci.yml")
        for test in ("fetch_llama_test.py", "update_llama_archs_test.py", "docs_test.py"):
            self.assertIn(test, text)
            self.assertIn(f"scripts/{test}", ci, f"CI does not run {test}")

    def test_the_bump_list_runs_the_voice_contract_test_with_its_own_model(self):
        # Voice reads `/v1/models`, `/props` and `/tts` of the same pinned server (0.3.0): its
        # contract test is in the contract run, with the model its own script fetches.
        step = paragraph(section(self.HOWTO), "10. **The contract run")
        self.assertRegex(step, r"`cargo test -p runtime(?: --test \w+)* --test llama_voice(?: --test \w+)*`")
        test = read("crates/runtime/tests/llama_voice.rs")
        script = read("scripts/fetch_test_voice.py")
        self.assertIn("`export $(python3 scripts/fetch_test_voice.py .cache/models/voice)`", step)
        self.assertIn('".cache/models/voice"', script, "the folder the step names is the script's own")
        for name in ("TEST_VOICE_GGUF", "TEST_VOICE_MMPROJ"):
            self.assertIn(f"`{name}`", step)
            self.assertIn(f'print(f"{name}=', script, f"fetch_test_voice.py does not print {name}")
            self.assertIn(f'var("{name}")', test, f"llama_voice.rs does not read {name}")
        note = re.search(r'"(skipping \{test\}: set [^"]+)"', test)
        self.assertIsNotNone(note, "llama_voice.rs has no skip note")
        said = note.group(1).replace("{test}", "...").removesuffix(" to run it")
        self.assertIn(f'"{said}"', step, "the skip note the step quotes is the test's")
        ci = read(".github/workflows/ci.yml")
        self.assertEqual(ci.count("python3 scripts/fetch_test_voice.py .cache/models/voice"), ci.count("TEST_GGUF="),
                         "CI fetches the voice model wherever it sets TEST_GGUF")

    def test_what_the_server_does_with_foreign_headers_is_said_as_checked(self):
        # b12774 answers 403 to a foreign Origin, Sec-Fetch-Site or Host, and in the managed mode to
        # every browser header at all; b12110 served those requests. Checked on the real servers.
        exposure = paragraph(section("### 7.3 Launch"), "- **Exposure.**")
        for words in ("v1.1.0 (b12774)", "gets 403", "Browser requests must go through the router", "managed mode (7.4"):
            self.assertIn(words, exposure)
        launch = read("crates/runtime/src/llama/launch.rs")
        self.assertIn("Browser requests must go through the router", launch)
        self.assertIn("request_origin_is_allowed", launch)

    def test_the_fixture_recording_the_docs_name_exists(self):
        howto = "\n".join(section(self.HOWTO))
        self.assertIn("`crates/runtime/tests/llama_capture.rs`", howto)
        capture = read("crates/runtime/tests/llama_capture.rs")
        self.assertIn("LLAMA_CAPTURE_DIR", capture)
        self.assertIn("LLAMA_CAPTURE_DIR", howto)
        fixtures = ROOT / "crates/runtime/tests/fixtures"
        for name in ("stderr_image_file_broken.txt", "stderr_image_file_broken_b12110.txt", "stderr_image_file_garbage_b12110.txt"):
            self.assertTrue((fixtures / name).is_file(), f"{name}")
            self.assertIn(name, read("crates/runtime/src/llama/failure.rs"), f"failure.rs reads {name}")

    def test_the_looped_model_slots_the_docs_name_exist(self):
        placement = paragraph(section("## 11. Model manager and first run"), "Since 0.0.6, for a local file, the marks")
        self.assertIn("`LayerKv::extra_slots`", placement)
        kv = read("crates/models/src/kv.rs")
        self.assertIn("pub extra_slots: u64", kv)
        self.assertIn("fn loop_extra_slots", kv)

    def test_the_list_is_said_to_be_checked_by_a_test_that_exists(self):
        bullet = paragraph(section("### 7.1 Pinning and layout"), "- **The architecture list.**")
        self.assertIn("`catalog/llama-architectures.txt`", bullet)
        self.assertIn("the_list_was_made_from_the_pinned_commit", read("crates/models/src/arch.rs"))
        self.assertIn("first line", bullet)


class StudioDocs(unittest.TestCase):
    """What the docs say about Studio matches the code: hosts, money rules, audit row, CSP, scope note,
    and the 0.1.0 changelog entry."""

    def test_13_6_has_a_studio_row_with_its_hosts(self):
        row = paragraph(section("### 13.6 Network use"), "| Studio |")
        for words in ("`openrouter.ai`", "`api.openai.com`", "guarded fetcher", "without the key"):
            self.assertIn(words, row)

    def test_pickle_files_and_the_formats_studio_reads_are_said_exactly(self):
        # Final review, area 4, I3 with area 1, M-3 and area 2, M4, by controller ruling (design
        # section 3): pickle files are never read, parsed or run and are only a plain download;
        # Studio reads .safetensors, .sft and .gguf, plus a tokenizer's .json.
        index = read("crates/models/src/sd/index.rs")
        self.assertIn('PICKLE_EXTENSIONS: [&str; 4] = [".ckpt", ".pt", ".pth", ".bin"]', index)
        self.assertIn('READ_EXTENSIONS: [&str; 3] = [".safetensors", ".sft", ".gguf"]', index)
        self.assertIn('TOKENIZER_EXTENSION: &str = ".json"', read("crates/models/src/gen_catalog.rs"))
        security = doc_paragraph("SECURITY.md", "Studio reads `.safetensors`, `.sft` and `.gguf` model files")
        files = paragraph(section("### 7.9 Studio on this computer (0.1.0)"), "- **Model files.**")
        for where, text in (("SECURITY.md", security), ("ARCHITECTURE.md 7.9", files)):
            for words in (
                "`.safetensors`, `.sft` and `.gguf`",
                "tokenizer's `.json`",
                "(`.ckpt`, `.pt`, `.pth`, `.bin`)",
                "never reads, parses or runs",
                "plain file download for another app",
                "*Download file anyway*",
            ):
                self.assertIn(words, text, where)
            for stale in ("refused everywhere", "must be `.gguf` or `.safetensors`", "`.gguf` and `.safetensors` only"):
                self.assertNotIn(stale, text, where)

    def test_the_input_delay_names_no_removed_confirmation(self):
        # Final review, area 4, M4: G4 removed the Allow all and Full access confirmations.
        aside = paragraph(architecture(), "- *Stepping aside (0.0.7):*")
        self.assertNotIn("Allow all / Full access confirmation", aside)
        self.assertIn("every approval card and the buttons that set the agent going again", aside)

    def test_the_out_of_memory_retry_flags_are_the_codes(self):
        run = read("crates/runtime/src/sd/run.rs")
        self.assertIn("Err(SdFailure::OutOfMemory) if !job.offload_to_cpu => {}", run)
        self.assertIn("offload_to_cpu: true,\n            vae_tiling: job.tiling_allowed,", run)
        process = paragraph(section("### 7.9 Studio on this computer (0.1.0)"), "- **One process per job.**")
        self.assertIn(
            "a run that ran out of memory without `--offload-to-cpu` is tried once more with memory saving: "
            "`--offload-to-cpu`, and `--vae-tiling` unless the recipe disables tiling",
            process,
        )
        self.assertNotIn("(`--vae-tiling --offload-to-cpu`)", process)

    def test_the_money_rules_are_the_codes(self):
        spend = read("src-tauri/src/studio/spend.rs")
        for name, value in (("CONFIRM_AT_USD", "1.0"), ("DEFAULT_DAILY_LIMIT_USD", "10.0"), ("UNKNOWN_PRICE_RESERVE_USD", "5.0")):
            self.assertRegex(spend, rf"pub const {name}: f64 = {re.escape(value)};")
        for doc in ("SECURITY.md", "README.md"):
            self.assertIn("Spending guards are off by default", read(doc), doc)
            self.assertIn("$10", read(doc), doc)

    def test_the_audit_row_keeps_the_prompt_length_only(self):
        bullet = paragraph(section("### 13.7 Audit log"), "- *Studio* (0.1.0)")
        self.assertIn("length", bullet)
        self.assertIn("not the prompt", bullet)

    def test_the_spec_says_the_scope_changed(self):
        self.assertIn("*(Changed in 0.1.0 at the owner's request: image and video generation on this computer, with cloud models "
                      "as the backup; a picture or video model can run beside the chat model when both fit; "
                      "see [docs/dev/0.1.0/README.md](dev/0.1.0/README.md).)*", read("docs/SPEC.md"))

    def test_the_csp_the_docs_describe_is_the_apps(self):
        csp = json.loads(read("src-tauri/tauri.conf.json"))["app"]["security"]["csp"]
        self.assertIn("media-src blob:", csp)
        self.assertIn(f"**CSP:** `{csp}`", paragraph(section("### 13.2 Webview lockdown"), "- **CSP:**"))
        self.assertIn("media-src blob:", read("SECURITY.md"))

    def test_the_offline_test_visits_studio(self):
        self.assertIn('"Studio"', read("e2e/m8_offline.py"))

    def test_13_6_has_a_row_for_studio_on_this_computer(self):
        row = paragraph(section("### 13.6 Network use"), "| Studio on this computer |")
        for words in ("`huggingface.co`", "GitHub", "on a click", "nothing while it runs"):
            self.assertIn(words, row)

    def test_the_engine_pin_the_docs_name_is_the_locks(self):
        tag = json.loads(read("sd.lock.json"))["sd_cpp"]["tag"]
        pin = "\n".join(section("### 7.1 Pinning and layout"))
        self.assertIn(f"`{tag}`", pin)
        self.assertIn("`sd.lock.json`", pin)
        self.assertIn("re-recorded", pin)
        self.assertEqual(read("crates/runtime/tests/fixtures/sd_fixtures_build.txt").strip(), tag)

    def test_7_9_states_the_local_rules_the_code_keeps(self):
        local = "\n".join(section("### 7.9 Studio on this computer (0.1.0)"))
        for words in ("one `sd-cli` process per job", "no `sd-server`", "`--prompt-file`", "1 MiB", "16,384 characters",
                      "262,144 characters", "`.ckpt`",
                      "`--disable-image-metadata`", "never `resources/llama/main`", "Unload the chat model",
                      "installing an update stops it"):
            self.assertIn(words, local)
        self.assertNotIn("4,000 characters", local)
        args = read("crates/runtime/src/sd/args.rs")
        self.assertRegex(args, r"pub const PROMPT_MAX_BYTES: usize = 1_048_576;")
        self.assertRegex(args, r"pub const LOCAL_PROMPT_MAX_CHARS: usize = 16_384;")
        self.assertRegex(args, r"pub const NEGATIVE_MAX_CHARS: usize = PROMPT_MAX_BYTES / 4;")

    def test_security_says_a_local_run_sends_nothing(self):
        self.assertIn("A local Studio run sends nothing", read("SECURITY.md"))

    def test_security_states_the_prompt_bounds_the_code_keeps(self):
        engine = doc_paragraph("SECURITY.md", "The prompt is never on its command line")
        for words in ("at most 16,384 characters, so the child-safety check reads all of it",
                      "at most 262,144 characters", "longer than 1 MiB"):
            self.assertIn(words, engine)
        self.assertNotIn("4,000 characters", engine)

    def test_the_readme_leads_studio_with_this_computer(self):
        studio = doc_paragraph("README.md", "Studio makes pictures and short videos")
        self.assertLess(studio.index("on this computer"), studio.index("OpenRouter"))

    def test_the_notices_name_the_studio_engine(self):
        notices = read("THIRD-PARTY-NOTICES.md")
        self.assertIn("stable-diffusion.cpp", notices)
        self.assertIn("The Studio engine is not part of the Windows installer.", notices)

    def test_no_document_promises_a_local_time_before_the_benchmark(self):
        if any(e.get("speed") for e in json.loads(read("catalog/models.json")).get("generators", {}).values()):
            self.skipTest("the catalog has measured speed points: time figures may be written")
        for doc in ("README.md", "CHANGELOG.md"):
            self.assertNotRegex(read(doc), r"\b(s|seconds?|min|minutes?) (a|per|for a) (picture|clip)", doc)

    def test_the_changelog_tells_users_what_0_1_0_does(self):
        entries = read("CHANGELOG.md").split("\n## ")[1:]
        entry = next((item for item in entries if item.startswith("0.1.0 (")), "")
        self.assertTrue(entry, "missing 0.1.0 changelog entry")
        for words in ("Studio", "On this computer", "stable-diffusion.cpp", "Hugging Face", "$10", "$1 or more", "### Added", "### Known limits"):
            self.assertIn(words, entry)
        added = entry.split("### Added", 1)[1].split("\n### ", 1)[0]
        self.assertLess(added.index("On this computer"), added.index("OpenRouter"))

    def test_the_changelog_tells_users_what_0_2_0_does(self):
        entries = read("CHANGELOG.md").split("\n## ")[1:]
        entry = next((item for item in entries if item.startswith("0.2.0 (")), "")
        self.assertTrue(entry, "missing 0.2.0 changelog entry")
        for words in ("Hugging Face", "LoRA", "Works in Studio", "off by default", "### Added", "### Changed", "### Known limits"):
            self.assertIn(words, entry)
        for words in ("Task ", ".rs", "CI"):
            self.assertNotIn(words, entry)

    def test_the_0_2_0_entry_says_where_settings_are_and_what_an_update_turns_off(self):
        # Final review: area 3, I6 and area 4, I4 (the model sheet only picks a model) and
        # area 4, I5 (an update from 0.1.x turns the old default spending prefs off once).
        entries = read("CHANGELOG.md").split("\n## ")[1:]
        entry = next((item for item in entries if item.startswith("0.2.0 (")), "")
        sheet = next(line for line in entry.splitlines() if line.startswith("- **The model sheet.**"))
        self.assertNotIn("its settings and your saved setups sit in one sheet", sheet)
        for words in ("for picking a model", "*Settings* side panel", "*My setups*"):
            self.assertIn(words, sheet)
        spending = next(line for line in entry.splitlines() if line.startswith("- **The spending limits are off by default.**"))
        for words in ("update from 0.1.x", "$10", "every video", "$1 or more", "turned off once", "you changed yourself is kept"):
            self.assertIn(words, spending)
        prefs = read("src-tauri/src/studio/prefs.rs")
        for code in ("DEFAULT_DAILY_LIMIT_USD", "CONFIRM_AT_USD", "prefs.confirm_every_video = false"):
            self.assertIn(code, prefs)


class StaleFrom0_1_xDocs(unittest.TestCase):
    """The 0.1.0 review's follow-ups (docs/dev/0.1.0/follow-ups.md, items 1 to 8): the process and
    trust tables, the sidecar, the signing claims, README's first sentence, the VC++ DLLs and
    7.9's removed 0.1.x gates."""

    def test_section_4_lists_sd_cli(self):
        row = paragraph(section("## 4. Process model"), "| `sd-cli`")
        for words in ("one process per local Studio job", "spawn helper"):
            self.assertIn(words, row)

    def test_13_1_has_a_studio_engine_row(self):
        lines = section("### 13.1 Trust boundaries")
        row = paragraph(lines, "| `sd-cli`")
        for words in ("Pinned build only", "the prompt by file", "`.ckpt`", "the checksum proves origin, not safety"):
            self.assertIn(words, row)
        self.assertIn("`sd-cli`", paragraph(lines, "| Model files"))

    def test_13_6_names_what_runs_at_launch_and_what_the_engine_is_given(self):
        row = paragraph(section("### 13.6 Network use"), "| Studio |")
        for words in ("`resume_interrupted`", "still waiting or downloading", "the endpoint's key"):
            self.assertIn(words, row)
        bullet = paragraph(section("### 13.6 Network use"), "- **Studio (0.1.0).**")
        for words in ("the pictures added to the run", "`--lora-model-dir`", "`--tokenizer`", "its prompt file"):
            self.assertIn(words, bullet)
        args = read("crates/runtime/src/sd/args.rs")
        for flag in ("--lora-model-dir", "--tokenizer", "--prompt-file", "--negative-prompt-file", "--end-img", "--control-image"):
            self.assertIn(f'"{flag}"', args)

    def test_the_sidecar_is_said_to_hold_the_prompt(self):
        security = doc_paragraph("SECURITY.md", "Results are kept in the gallery folder")
        sentence = security.split("Results are kept in the gallery folder", 1)[1].split("Studio has no tool", 1)[0]
        self.assertIn("record of its settings and its prompt beside it that never holds a key", sentence)
        self.assertIn("The prompt is never written into a local result's file", sentence)
        for doc in ("README.md", "CHANGELOG.md"):
            self.assertIn("a small record of each run's settings and its prompt", doc_line(doc, "a small record of each run"), doc)

    def test_the_signed_claims_wait_for_the_developer_id(self):
        self.assertIn("once the Apple Developer ID exists", paragraph(section("### 7.1 Pinning and layout"), "- **The Studio engine (0.1.0)"))
        self.assertIn("once the Apple Developer ID exists", doc_paragraph("SECURITY.md", "Studio's local pictures and videos are made by one more program"))

    def test_the_readme_first_sentence_names_studio(self):
        text = read("README.md")
        first = text.split("\n\n", 2)[1]
        self.assertIn("chat, tools, skills and MCP", first)
        self.assertIn("Studio", first)
        self.assertNotIn("early test builds", text)

    def test_the_changelog_keeps_no_build_machine_sentence(self):
        self.assertNotIn("The build machine has no graphics card", read("CHANGELOG.md"))

    def test_the_vc_bullet_says_who_needs_which_dll(self):
        bullet = paragraph(section("### 7.1 Pinning and layout"), "- **VC++ runtime.**")
        self.assertIn("llama.cpp needs the first three; the Studio engine also needs `msvcp140_codecvt_ids.dll` and `vcomp140.dll`", bullet)
        self.assertNotIn("Every llama.cpp binary needs them", bullet)

    def test_7_9_has_no_0_1_0_licence_gate(self):
        local = "\n".join(section("### 7.9 Studio on this computer (0.1.0)"))
        self.assertNotIn("Not supported yet", local)
        self.assertNotIn("after its licence is shown", local)
        self.assertNotIn("once its licence is accepted", "\n".join(section("### 7.1 Pinning and layout")))

    def test_the_dll_names_are_the_locks(self):
        lock = read("llama.lock.json")
        for dll in ("msvcp140_codecvt_ids.dll", "vcomp140.dll"):
            self.assertIn(dll, lock)

    def test_17_credits_each_local_and_cloud_e2e_to_its_script(self):
        text = "\n".join(section("## 17. Testing"))
        self.assertIn("cloud in `e2e/m12_studio.py`", text)
        self.assertIn("`e2e/m8_offline.py`", text)
        self.assertIn("`jiff`", "\n".join(section("## 18. Dependencies")))


class Studio0_2_0Docs(unittest.TestCase):
    """0.2.0: any model the engine can run (7.10), what is read before a download, and the
    fewer blocks, checked against the code and the lock they describe."""

    def test_7_10_names_the_caps_the_code_keeps(self):
        index = read("crates/models/src/sd/index.rs")
        self.assertRegex(index, r"pub const SAFETENSORS_HEADER_CAP: u64 = 100 \* 1024 \* 1024;")
        self.assertRegex(index, r"pub const GGUF_HEADER_CAP: u64 = 64 \* 1024 \* 1024;")
        self.assertRegex(read("crates/models/src/sd/remote.rs"), r"pub const MAX_FILES_PER_REPO: usize = 24;")
        self.assertRegex(read("src-tauri/src/studio/detect.rs"), r"pub const CACHE_ENTRIES: usize = 512;")
        # Security residuals, item 1: a safetensors header's metadata and shapes are bounded.
        self.assertRegex(index, r"const MAX_KEPT_METADATA: u64 = 16 \* 1024 \* 1024;")
        self.assertRegex(index, r"const MAX_METADATA_ENTRIES: usize = 65_536;")
        self.assertRegex(index, r"const MAX_SHAPE_DIMS: usize = 8;")
        text = "\n".join(section("### 7.10 Any model the engine can run (0.2.0)"))
        for words in ("100 MiB", "64 MiB", "24 files", "512 entries", "Range",
                      "more than 8 dimensions", "65,536 entries and 16 MiB of keys and values"):
            self.assertIn(words, text)

    def test_7_10_names_the_recipes_and_their_commit(self):
        lock = json.loads(read("sd.lock.json"))["sd_cpp"]
        text = "\n".join(section("### 7.10 Any model the engine can run (0.2.0)"))
        self.assertIn("`catalog/sd-recipes.json`", text)
        self.assertIn("`scripts/vendor_sd_recipes.py`", text)
        self.assertIn(f"`{lock['tag'].rsplit('-', 1)[1]}`", text)
        vendored = json.loads(read("catalog/sd-recipes.json"))
        self.assertEqual(vendored["sdCommit"], lock["commit"])
        # 97 run in Studio and 11 do not: the engine's 108.
        self.assertEqual(len(vendored["recipes"]), 108)
        for words in ("97 of the engine's 108 recipes", "the other 11"):
            self.assertIn(words, text)

    def test_7_10_reads_one_header_per_group_of_quantisations(self):
        text = "\n".join(section("### 7.10 Any model the engine can run (0.2.0)"))
        self.assertIn("one header read for each group of quantisations", text)
        self.assertIn("smallest file", text)
        self.assertIn("labels every quantisation", text)
        self.assertNotIn("one per quantisation", text)
        cand = read("crates/models/src/sd/candidates.rs")
        self.assertIn("/// The smallest member; for a split file, its first shard.", cand)

    def test_7_10_says_what_the_code_does_with_a_file(self):
        text = "\n".join(section("### 7.10 Any model the engine can run (0.2.0)"))
        for words in ("`--lora-model-dir`", "`<models>/@loras`", "`<lora:NAME:W>`", "`--prompt-file`", "`--vae-tiling`",
                      "`--offload-to-cpu`", "`@imported`", "Set it up yourself", "untested set-up",
                      "Lumina 2", "LTX-Video 0.9", "HunyuanVideo", "never parsed"):
            self.assertIn(words, text)
        lora = read("crates/runtime/src/sd/lora_tags.rs")
        self.assertRegex(lora, r"pub const MAX_LORAS: usize = 8;")
        self.assertRegex(lora, r"LORA_WEIGHT_RANGE: RangeInclusive<f32> = -1\.0\.\.=2\.0;")

    def test_7_10_says_every_recipe_has_its_files_or_a_reason_and_what_guards_it(self):
        text = "\n".join(section("### 7.10 Any model the engine can run (0.2.0)"))
        companions = paragraph(section("### 7.10 Any model the engine can run (0.2.0)"), "- **The companion table.**")
        for words in ("`every_recipe_studio_runs_is_covered_or_says_why`", "`companions.notCovered`",
                      "every recipe Studio runs", "packed for another program", "Needs files"):
            self.assertIn(words, text)
        # The tokenizer rows are a `.json` file only under the tokenizer slot, and the doc warns
        # that older builds refuse them: a refresh that carries them must not reach those builds.
        for words in ("`.json`", "0.2.0 and 0.2.1", "tokenizer"):
            self.assertIn(words, companions)
        # What it names exists: the guard test, its allowlist (each entry with a reason) and the
        # catalog key it reads.
        code = read("crates/models/src/sd/companions.rs")
        self.assertIn("fn every_recipe_studio_runs_is_covered_or_says_why()", code)
        self.assertIn("fn the_allowlist_holds_only_real_gaps_with_reasons()", code)
        catalog = json.loads(read("catalog/models.json"))["companions"]
        self.assertTrue(catalog["notCovered"])
        for entry in catalog["notCovered"]:
            self.assertTrue(entry["reason"].endswith("."), entry)
            self.assertIn(entry["slot"], {"clip_l", "uncond_diffusion_model"}, entry)

    def test_7_10_says_a_file_packed_for_another_program_cannot_run(self):
        text = "\n".join(section("### 7.10 Any model the engine can run (0.2.0)"))
        for words in ("bitsandbytes", "torchao", "NVFP4", "`.quant_state.bitsandbytes__`", "`.SCB`",
                      "`._weight_qdata`", "`.comfy_quant`", "Can't run in Studio", "a group of its own"):
            self.assertIn(words, text)
        inspect = read("crates/models/src/sd/inspect.rs")
        for names in ("fn packed_format(", ".quant_state.bitsandbytes__", '".SCB"', "._weight_qdata", ".comfy_quant"):
            self.assertIn(names, inspect)
        self.assertIn("static PACKED_WORD", read("crates/models/src/sd/candidates.rs"))

    def test_7_9_says_a_fit_only_warns(self):
        local = "\n".join(section("### 7.9 Studio on this computer (0.1.0)"))
        self.assertIn("May not fit", local)
        self.assertNotIn("is refused unless it is a picture", local)
        self.assertNotIn("Not for this computer", local)
        self.assertNotIn("family_from_tensors", local)

    def test_13_6_says_when_studio_reads_file_headers(self):
        row = paragraph(section("### 13.6 Network use"), "| Studio on this computer |")
        for words in ("Range", "when a result opens", "each time Get models opens", "Popular"):
            self.assertIn(words, row)

    def test_13_6_qualifies_what_is_sent_with_nothing_clicked(self):
        lines = section("### 13.6 Network use")
        quiet = paragraph(lines, "- **No telemetry, no crash upload, no account.**")
        for words in ("resume_interrupted", "cloud video"):
            self.assertIn(words, quiet)
        studio = paragraph(lines, "- **Studio (0.1.0).**")
        self.assertIn("`resume_interrupted`", studio)
        self.assertIn("Get models", studio)
        self.assertNotIn("Opening Studio, Get local models or Settings", studio)

    def test_13_6_names_every_settings_page_the_offline_test_visits(self):
        self.assertIn('"Search"', read("e2e/m8_offline.py"))

    def test_13_1_says_headers_are_untrusted_and_pickles_never_parsed(self):
        lines = section("### 13.1 Trust boundaries")
        row = paragraph(lines, "| Model file headers (0.2.0)")
        for words in ("Untrusted input", "never executed", "100 MiB", "never parsed"):
            self.assertIn(words, row)

    def test_16_and_17_name_the_detection_fixtures_and_the_capture_script(self):
        for heading in ("## 16. Packaging, CI and release", "## 17. Testing"):
            text = "\n".join(section(heading))
            self.assertIn("`scripts/capture_sd_fixtures.py`", text, heading)
            self.assertIn("not run in CI", text, heading)
        self.assertIn("`scripts/vendor_sd_recipes_test.py`", "\n".join(section("## 16. Packaging, CI and release")))
        self.assertIn("scripts/vendor_sd_recipes_test.py", read(".github/workflows/ci.yml"))

    def test_the_llama_server_signing_claim_waits_for_the_developer_id(self):
        bullet = paragraph(section("### 7.1 Pinning and layout"), "- **macOS.**")
        self.assertIn("once the Apple Developer ID exists", bullet)

    def test_security_names_the_header_caps_and_the_prompt_bound(self):
        text = read("SECURITY.md")
        for words in ("100 MiB", "64 MiB", "24 files", "1 MiB", "16,384"):
            self.assertIn(words, text)
        self.assertNotIn("after its licence is shown", text)
        folder = doc_paragraph("SECURITY.md", "Studio's LoRAs are kept")
        for words in ("@loras", "never run"):
            self.assertIn(words, folder)

    def test_security_says_a_click_is_ignored_again_when_the_window_returns(self):
        cards = doc_paragraph("SECURITY.md", "Cards are built to be read safely")
        self.assertIn("window", cards)

    def test_the_readme_says_any_model_the_engine_runs(self):
        studio = doc_paragraph("README.md", "Studio makes pictures and short videos")
        for words in ("LoRA", "Hugging Face", "Add a model file"):
            self.assertIn(words, studio)
        self.assertLess(studio.index("on this computer"), studio.index("OpenRouter"))
        self.assertNotIn("Not for this computer", read("README.md"))


class ModelsCantOpenDocs(unittest.TestCase):
    """What ARCHITECTURE.md says about a model this version cannot open yet is what the code
    and its words do, and names only what exists."""

    def paragraph(self) -> str:
        return doc_paragraph("ARCHITECTURE.md", "**A model this version can't open yet.**")

    def test_the_search_paragraph_no_longer_promises_a_check_per_backend(self):
        search = doc_paragraph("ARCHITECTURE.md", "**Search.** `GET https://huggingface.co/api/models")
        self.assertNotIn("the selected backend's llama.cpp build doesn't know", search)
        self.assertIn("A model this version can't open yet", search)

    def test_it_says_what_every_screen_says_and_what_none_shows(self):
        text = self.paragraph()
        for words in (
            "`CANT_OPEN`",
            "`src/lib/words.ts`",
            "Check for updates",
            "installs nothing",
            "download is switched off until then",
            "memory verdict",
            "image-file offer",
            "*Can't open yet*",
            "Add it in Studio",
        ):
            self.assertIn(words, text)

    def test_it_names_the_cost_of_the_card_hint_and_why_it_is_only_a_hint(self):
        text = self.paragraph()
        for words in ("`gguf` block", "0.8 MB", "25 KB", "a hint, never a verdict"):
            self.assertIn(words, text)

    def test_it_names_the_evidence_rule_and_the_two_things_not_done(self):
        text = self.paragraph()
        for words in ("`models::arch::page_architecture`", "claim nothing", "`engineKnows`", "model picker", "`UnknownArchitecture`"):
            self.assertIn(words, text)

    def test_it_names_the_file_checks_and_they_exist(self):
        text = self.paragraph()
        for words in (
            "`hub::download_refusal`",
            "`models_cmd::unknown_kind_refusal`",
            "`ModelSummary.older_layout`",
            "`models::summary::early_layout`",
            "`LoadFailure::UnknownArchitecture`",
            "`ModelFileInvalid`",
            "`Why`",
            "`cantOpenWhy`",
            "cannot say whether one particular file loads",
        ):
            self.assertIn(words, text)
        self.assertIn("pub(crate) fn download_refusal", read("src-tauri/src/hub.rs"))
        self.assertIn("fn unknown_kind_refusal", read("src-tauri/src/models_cmd.rs"))
        self.assertIn("pub fn early_layout", read("crates/models/src/summary.rs"))
        self.assertIn("pub older_layout", read("crates/models/src/summary.rs"))
        self.assertIn("UnknownArchitecture,", read("crates/runtime/src/llama/failure.rs"))
        self.assertIn("pub enum Why", read("crates/models/src/arch.rs"))
        for fixture in ("stderr_tensor_not_found.txt", "stderr_unknown_architecture.txt"):
            self.assertTrue((ROOT / "crates/runtime/tests/fixtures" / fixture).exists(), fixture)

    def test_what_it_names_exists(self):
        text = self.paragraph()
        self.assertIn("pub fn page_architecture", read("crates/models/src/arch.rs"))
        self.assertIn("export const CANT_OPEN", read("src/lib/words.ts"))
        self.assertTrue((ROOT / "src/components/models/CantOpen.tsx").exists())
        self.assertIn("engineKnows", read("src/lib/types.ts"))
        self.assertIn("unknownArchitecture", read("src/lib/types.ts"))
        self.assertIn("pub engine_knows", read("src-tauri/src/dto.rs"))
        self.assertIn("pub unknown_architecture", read("crates/models/src/hf.rs"))
        self.assertIn("cantopen", read("e2e/preview/mock/ipc.ts"))
        self.assertIn("?cantopen=1", text)
        # Only the chat search asks for the listing's gguf block.
        hf = read("crates/models/src/hf.rs")
        self.assertIn("fn chat_search_url", hf)



def flat(text: str) -> str:
    """`text` with every run of whitespace made one space, so a hard-wrapped quote reads whole."""
    return " ".join(text.split())


def rust_str(rel: str, name: str) -> str:
    """The value of `pub const <name>: &str = "...";` in a Rust file, written on one or two lines."""
    found = re.search(rf'pub const {name}: &str =\s*"((?:[^"\\]|\\.)*)";', read(rel))
    if found is None:
        raise AssertionError(f"{rel}: no `pub const {name}: &str`")
    return found.group(1).replace('\\"', '"')


def doc_section(rel: str, heading: str) -> str:
    """The text under `heading` (a whole heading line) up to the next heading of the same or a
    higher level, made flat."""
    lines = read(rel).splitlines()
    if lines.count(heading) != 1:
        raise AssertionError(f"{rel}: expected one heading {heading!r}, found {lines.count(heading)}")
    start = lines.index(heading) + 1
    level = len(heading) - len(heading.lstrip("#"))
    end = next(
        (i for i in range(start, len(lines)) if re.match(rf"#{{1,{level}}} ", lines[i])),
        len(lines),
    )
    return flat("\n".join(lines[start:end]))


def named_paths(text: str) -> list[str]:
    """The backticked repository paths in `text`: a folder ending in `/`, or a file with one of
    `FILE_SUFFIXES`; a path with a placeholder (`<id>`) or a leading `/` (a URL path) is none."""
    return [
        token
        for token in backticked(text)
        if re.fullmatch(r"[\w.-]+(/[\w.-]+)+/?", token) and (token.endswith("/") or token.endswith(FILE_SUFFIXES))
    ]


def quoted_blocks(rel: str) -> dict[str, list[str]]:
    """The block quotes of a Markdown file, by the heading each sits under (the heading's words,
    without its `#`s). Lines that start with `>` and follow one another are one block, made flat.
    A file of wording meant for another place keeps the text to paste in block quotes and its
    instructions outside them."""
    found: dict[str, list[str]] = {}
    heading = ""
    block: list[str] = []

    def close() -> None:
        if block:
            found.setdefault(heading, []).append(flat(" ".join(block)))
            block.clear()

    for line in read(rel).splitlines():
        if line.startswith(">"):
            block.append(line[1:])
            continue
        close()
        title = re.match(r"#{1,6} +(.+)", line)
        if title:
            heading = title.group(1).strip()
    close()
    return found


class VoiceDocs(unittest.TestCase):
    """What the docs say about Voice (0.3.0) is what its code does and names only what exists:
    the consent statement, the AI label and the loopback rule are read from the code; each of
    README.md, SECURITY.md and ARCHITECTURE.md says what never leaves this computer; the
    Voice section of ARCHITECTURE.md names the files there are; the preview harness's README
    names every Voice flag of its mock."""

    PARTS = {
        "README.md": "## Voice: speech made on this computer",
        "SECURITY.md": "## Voice (0.3.0)",
        "ARCHITECTURE.md": "### 7.11 Voice (0.3.0)",
    }
    ARCH = "### 7.11 Voice (0.3.0)"

    def part(self, rel: str) -> str:
        return doc_section(rel, self.PARTS[rel])

    def arch_bullet(self, start: str) -> str:
        return paragraph(section(self.ARCH), start)

    # The consent statement, the label and the loopback rule, from the code.

    def test_every_doc_quotes_the_consent_statement_as_the_code_has_it(self):
        consent = rust_str("crates/voice/src/reference.rs", "CONSENT_TEXT")
        warning = rust_str("crates/voice/src/reference.rs", "CONSENT_WARNING")
        for rel in self.PARTS:
            self.assertIn(f'"{consent}"', self.part(rel), f"{rel}: quote CONSENT_TEXT whole")
        for rel in ("SECURITY.md", "ARCHITECTURE.md"):
            self.assertIn(f'"{warning}"', self.part(rel), f"{rel}: quote CONSENT_WARNING whole")
        for rel in self.PARTS:
            text = flat(read(rel))
            for start in [m.start() for m in re.finditer("This is my voice", text)]:
                self.assertTrue(text.startswith(consent, start), f"{rel}: a quote of the consent statement differs from CONSENT_TEXT")
            for start in [m.start() for m in re.finditer("Cloning a public figure", text)]:
                self.assertTrue(text.startswith(warning, start), f"{rel}: a quote of the warning differs from CONSENT_WARNING")
        self.assertIn("pub const CONSENT_VERSION: u32 = 1;", read("crates/voice/src/reference.rs"))
        self.assertIn("`CONSENT_VERSION`", self.part("ARCHITECTURE.md"))

    def test_every_doc_quotes_the_ai_label_as_the_code_writes_it(self):
        wav = read("crates/voice/src/wav.rs")
        label = rust_str("crates/voice/src/wav.rs", "AI_COMMENT")
        software = rust_str("crates/voice/src/wav.rs", "SOFTWARE")
        self.assertIn('put(&mut info, b"ICMT", &zero_ended(AI_COMMENT));', wav)
        self.assertIn('put(&mut info, b"ISFT", &zero_ended(SOFTWARE));', wav)
        for rel in self.PARTS:
            self.assertIn(f'"{label}"', self.part(rel), f"{rel}: quote AI_COMMENT whole")
        for rel in ("SECURITY.md", "ARCHITECTURE.md"):
            for words in ("`LIST`", "`INFO`", "`ICMT`", "`ISFT`", f'"{software}"'):
                self.assertIn(words, self.part(rel), rel)
        for rel in self.PARTS:
            for quote in re.findall(r'"Made with an AI[^"]*"', flat(read(rel))):
                self.assertEqual(quote, f'"{label}"', f"{rel}: a quote of the label differs from AI_COMMENT")

    def test_the_website_wording_matches_the_app(self):
        """0.4.0 A1: the paste-ready website text quotes the consent statement, its warning and
        the AI label as the code has them."""
        wording = flat(read("docs/dev/0.4.0/a1-website-wording.md"))
        for const, rel in (("CONSENT_TEXT", "reference.rs"), ("CONSENT_WARNING", "reference.rs"), ("AI_COMMENT", "wav.rs"), ("SOFTWARE", "wav.rs")):
            self.assertIn(rust_str(f"crates/voice/src/{rel}", const), wording, f"website wording: quote {const} whole")
        # The reference length and the default folder, as the code has them.
        source = read("crates/voice/src/reference.rs")
        low = re.search(r"pub const MIN_REFERENCE_SECONDS: f64 = (\d+)\.0;", source)
        high = re.search(r"pub const MAX_REFERENCE_SECONDS: f64 = (\d+)\.0;", source)
        self.assertTrue(low and high, "reference.rs: MIN/MAX_REFERENCE_SECONDS")
        self.assertIn(f"a short reference of {low.group(1)} to {high.group(1)} seconds", wording)
        self.assertIn("(`<home>/harnessUI/voice`)", read("src-tauri/src/voice/clips.rs"))
        self.assertIn("`harnessUI/voice` in your home folder by default", wording)
        self.assertNotIn("0.3.x", wording)

    def test_security_and_the_readme_agree_that_nothing_read_aloud_is_kept(self):
        sentences = re.split(r"(?<=[.!?])\s+", flat(self.part("SECURITY.md")))
        aloud = [s for s in sentences if "every sound read aloud" in s]
        self.assertEqual(len(aloud), 1, "SECURITY.md: one sentence names every sound read aloud")
        self.assertEqual("So is every sound read aloud, though that sound is not saved.", aloud[0],
                         "SECURITY.md: the label's sentence says the sound read aloud is not saved")
        # [WW2] The aside is the read-aloud sound's alone: the sentence about clips, which are
        # saved, says nothing of not being saved.
        clips = [s for s in sentences if "Every clip" in s]
        self.assertEqual(len(clips), 1, "SECURITY.md: one sentence names every clip")
        self.assertTrue(clips[0].endswith("Every clip is a WAV file that says in itself that it was made by AI."), clips[0])
        self.assertIn("Nothing read aloud is kept.", self.part("README.md"))

    def test_no_doc_says_the_token_goes_to_a_mirror(self):
        # [WW2, R1-5] The client keeps the stored token only for the official endpoint
        # (crates/models/src/hf.rs), so a mirror never gets it, gated repository or not.
        hf = read("crates/models/src/hf.rs")
        self.assertIn("The token is never sent to a mirror.", hf)
        self.assertRegex(hf, r"token: if official \{\s*config\.token")
        rows = [line for line in read("ARCHITECTURE.md").splitlines() if "the stored token, for gated" in line]
        self.assertEqual(len(rows), 2, "ARCHITECTURE.md: the Studio and Voice rows name the stored token")
        for row in rows:
            self.assertIn("the stored token, for gated repositories, only to huggingface.co, never to a mirror or the CDN", row)
        for rel in ("ARCHITECTURE.md", "SECURITY.md", "README.md"):
            self.assertNotIn("or the mirror itself", flat(read(rel)), rel)

    def test_the_voice_engine_listens_where_the_launch_code_says(self):
        launch = read("crates/runtime/src/llama/launch.rs")
        found = re.search(r'pub fn build_args\(.*?"--host",\s*"([^"]+)"', launch, re.S)
        self.assertIsNotNone(found, "launch.rs: build_args no longer passes --host")
        host = found.group(1)
        key_env = rust_str("crates/runtime/src/llama/launch.rs", "API_KEY_ENV")
        engine = read("src-tauri/src/voice/engine.rs")
        for call in ("runtime::free_loopback_port()", "runtime::random_api_key()", "runtime::start(spec"):
            self.assertIn(call, engine, "the voice engine no longer starts through the chat's start code")
        for rel in ("SECURITY.md", "ARCHITECTURE.md"):
            text = self.part(rel)
            for words in (host, "random port", "key", "only the app's rust code"):
                self.assertIn(words, text.lower(), rel)
            others = set(re.findall(r"\b\d{1,3}(?:\.\d{1,3}){3}\b", text)) - {host}
            self.assertEqual(others, set(), f"{rel}: the voice engine listens on {host} only")
            self.assertNotIn("localhost", text, rel)
        self.assertIn(f"`{key_env}`", self.part("ARCHITECTURE.md"))

    # What leaves the computer.

    def test_every_doc_says_what_never_leaves_this_computer(self):
        for rel in self.PARTS:
            text = self.part(rel)
            stays = [s for s in re.split(r"(?<=[.!?])\s+", text) if "never leave this computer" in s]
            self.assertEqual(len(stays), 1, f"{rel}: one sentence says what never leaves this computer")
            for words in ("text", "recordings", "voices", "clips"):
                self.assertIn(words, stays[0], rel)
            self.assertIn("Hugging Face only to search for and download voice models", text, rel)

    def test_13_6_says_when_voice_reaches_hugging_face(self):
        lines = section("### 13.6 Network use")
        row = paragraph(lines, "| Voice (0.3.0) |")
        for words in ("`huggingface.co`", "Range", "64 KiB", "4 at a time", "Search", "Download", "rate limit",
                      "on a click", "nothing while it runs", "loopback only"):
            self.assertIn(words, row)
        self.assertIn("pub(crate) const FIRST_BYTES: u64 = 64 * 1024;", read("src-tauri/src/hub/file_check.rs"))
        self.assertIn("pub const READS_AT_ONCE: usize = 4;", read("src-tauri/src/voice/search.rs"))
        bullet = paragraph(lines, "- **Voice (0.3.0).**")
        for words in ("sends nothing", "Read aloud", "Get models", "the voice engine"):
            self.assertIn(words, bullet)
        test = paragraph(lines, "- **Test:**")
        self.assertIn("Voice", test)
        self.assertIn('"Voice"', read("e2e/m8_offline.py"))

    # The files ARCHITECTURE.md names.

    def test_the_voice_section_names_only_files_that_exist(self):
        text = "\n".join(section(self.ARCH))
        named = named_paths(text)
        for token in named:
            self.assertTrue((ROOT / token.rstrip("/")).exists(), f"7.11 names {token}, which does not exist")
        self.assertGreater(len(named), 10)
        for path in (
            "crates/voice/",
            "crates/models/src/voice.rs",
            "crates/runtime/src/llama/tts.rs",
            "crates/store/src/voice.rs",
            "src-tauri/src/voice/",
            "src/components/voice/",
            "src/store/voice.ts",
            "src/store/readAloud.ts",
            "src/lib/speech.ts",
            "src/components/ReadAloudButton.tsx",
            "src/components/settings/VoiceSettings.tsx",
            "catalog/models.json",
        ):
            self.assertIn(f"`{path}`", text)

    def test_the_voice_section_names_every_module_of_the_voice_crate_and_of_the_app(self):
        for folder, start in (("crates/voice/src", "- **The `voice` crate"), ("src-tauri/src/voice", "- **In the app**")):
            bullet = self.arch_bullet(start)
            files = {p.name for p in (ROOT / folder).glob("*.rs") if p.stem not in ("lib", "mod") and not p.stem.endswith("_tests")}
            named = {t for t in backticked(bullet) if re.fullmatch(r"[a-z_]+\.rs", t)}
            self.assertEqual(named, files, f"7.11 {start}: name each module of {folder}, and only those")

    def test_the_voice_section_names_the_webview_files_that_exist(self):
        bullet = self.arch_bullet("- **In the webview.**")
        bare = [t for t in backticked(bullet) if re.fullmatch(r"[\w.]+\.(tsx?|json)", t)]
        self.assertGreater(len(bare), 5)
        for name in bare:
            self.assertTrue((ROOT / "src/components/voice" / name).exists(), f"7.11 names {name}, not in src/components/voice/")

    def test_the_voice_section_names_the_stores_tables(self):
        bullet = self.arch_bullet("- **In the other crates.**")
        schema = read("crates/store/src/schema.rs")
        for table in ("voice_models", "voices", "voice_clips"):
            self.assertIn(f"`{table}`", bullet)
            self.assertIn(f"CREATE TABLE {table} (", schema)

    def test_the_voice_crate_row_says_what_it_depends_on(self):
        row = paragraph(architecture(), "| `voice` (0.3.0) |")
        for words in ("none of the others", "Symphonia", "rubato", "unicode-normalization"):
            self.assertIn(words, row)
        deps = read("crates/voice/Cargo.toml").split("[dependencies]", 1)[1].split("\n[", 1)[0]
        self.assertEqual(
            sorted(re.findall(r"^([\w-]+)\s*=", deps, re.M)), ["rubato", "symphonia", "unicode-normalization"]
        )
        self.assertIn("| `llama-server` for Voice (0.3.0) |", read("ARCHITECTURE.md"))

    def test_the_voice_section_writes_down_the_known_limit_of_finding_a_speech_part(self):
        bullet = self.arch_bullet("- **Known limit: a speech part is found by its name")
        for words in ('"mmproj"', "VoxCPM2-Acoustic", "*Add a model file*", "headers"):
            self.assertIn(words, bullet)
        self.assertIn('.contains("mmproj")', read("crates/models/src/hf.rs"))
        self.assertIn('.contains("mmproj")', read("crates/models/src/files.rs"))

    def test_the_docs_say_the_voice_folder_belongs_to_one_install(self):
        for rel in self.PARTS:
            self.assertIn("one install", self.part(rel), rel)
        for rel in ("SECURITY.md", "ARCHITECTURE.md"):
            self.assertIn("10 minutes", self.part(rel), rel)
        voices = read("src-tauri/src/voice/voices.rs")
        self.assertIn("pub(crate) async fn sweep_orphans", voices)
        self.assertIn("voice::voices::sweep_orphans", read("src-tauri/src/lib.rs"))
        # The docs' 10 minutes are the sweep's grace for a file written lately.
        self.assertIn("const ORPHAN_QUIET: Duration = Duration::from_secs(10 * 60);", voices)
        self.assertIn("age < ORPHAN_QUIET", voices)
        # And the clip files' grace at start-up (Task RW1).
        self.assertIn("age >= super::voices::ORPHAN_QUIET", read("src-tauri/src/voice/clips.rs"))

    def test_14_and_17_name_voices_screens_and_tests(self):
        screens = paragraph(section("## 14. Frontend"), "- **Voice (0.3.0).**")
        for words in ("`src/components/voice/`", "`src/store/voice.ts`", "`src/store/readAloud.ts`", "`src/lib/speech.ts`",
                      "`src/components/ReadAloudButton.tsx`", "`src/components/settings/VoiceSettings.tsx`", "Ctrl/⌘ J", "`app:open-voice`"):
            self.assertIn(words, screens)
        app = read("src/App.tsx")
        self.assertIn('event.key.toLowerCase() === "j"', app)
        self.assertIn('"app:open-voice"', app)
        tests = paragraph(section("## 17. Testing"), "**Added in 0.3.0 (Voice).**")
        for path in named_paths(tests):
            self.assertTrue((ROOT / path.rstrip("/")).exists(), f"17 names {path}, which does not exist")
        for words in ("`crates/runtime/tests/llama_voice.rs`", "`src-tauri/src/voice/contract_tests.rs`",
                      "`src/components/voice/contract.json`", "`src/components/voice/api.wire.test.ts`",
                      "`src-tauri/src/voice/join_tests.rs`", "`TEST_VOICE_GGUF`", "`TEST_VOICE_MMPROJ`"):
            self.assertIn(words, tests)
        self.assertIn("TEST_VOICE_GGUF", read("src-tauri/src/voice/join_tests.rs"))

    # SECURITY.md's recordings.

    def test_security_names_the_limits_on_a_persons_recordings(self):
        text = self.part("SECURITY.md")
        for words in ("MP3, WAV, FLAC or Ogg Vorbis", "M4A", "524 MB", "30 minutes", "picture prompt check", "a voice's name"):
            self.assertIn(words, text)
        decode = read("crates/voice/src/decode.rs")
        self.assertIn("pub const MAX_FILE_BYTES: u64 = 500 * 1024 * 1024;", decode)
        self.assertIn("pub const MAX_SECONDS: f64 = 30.0 * 60.0;", decode)
        row = paragraph(section("### 13.1 Trust boundaries"), "| Recordings a person adds (0.3.0)")
        for words in ("Untrusted input", "Symphonia", "524 MB", "30 minutes"):
            self.assertIn(words, row)

    def test_one_size_figure_for_a_recording_everywhere(self):
        # Task WW4 (P-2): the check is 500 MiB, which is 524 MB as the app says sizes (decimal
        # MB): Add audio's line, the backend's refusal and the docs say that one figure.
        self.assertEqual(500 * 1024 * 1024 // 1_000_000, 524)
        self.assertIn("up to 524 MB a file", read("src/lib/words.ts"))
        self.assertIn('"This file is larger than 524 MB. Use a smaller one."', read("src-tauri/src/voice/errors.rs"))
        self.assertIn("each at most 524 MB", self.arch_bullet("- **Making a voice**"))
        for rel in ("SECURITY.md", "ARCHITECTURE.md"):
            self.assertNotIn("500 MB", read(rel), f"{rel}: a recording's limit is 524 MB")

    # README.md.

    def test_the_readme_has_a_voice_section_beside_studios(self):
        lines = read("README.md").splitlines()
        studio = lines.index("## Studio: pictures and short videos")
        voice = lines.index(self.PARTS["README.md"])
        self.assertLess(studio, voice)
        self.assertLess(voice, lines.index("## Download"))
        text = self.part("README.md")
        voices_map = json.loads(read("catalog/models.json"))["voices"]
        names = [entry["name"] for entry in voices_map.values()]
        self.assertEqual(len(names), 4)
        self.assertLessEqual(sum(1 for entry in voices_map.values() if entry.get("talk") is True), 1)
        for name in names:
            self.assertIn(name, text)
        for words in ("*Make a voice*", "*Read aloud*", "*Read replies aloud*", "Settings → Voice", "Ctrl+J", "*Get models*", "*Add a model file*"):
            self.assertIn(words, text)
        self.assertIn("Voice", lines[2])

    def test_the_readme_gives_the_suggested_models_and_search_a_bullet_each(self):
        lines = read("README.md").splitlines()
        part = lines[lines.index(self.PARTS["README.md"]):lines.index("## Download")]
        models = paragraph(part, "- **Models.**")
        for name in [entry["name"] for entry in json.loads(read("catalog/models.json"))["voices"].values()]:
            self.assertIn(name, models)
        self.assertNotIn("Search Hugging Face", models, "README.md: search has a bullet of its own")
        nxt = part[part.index(models) + 1]
        self.assertTrue(nxt.startswith("- **Search and files you have.**"), "README.md: search follows the suggested models")
        for words in ("Search Hugging Face", "*Add a model file*", "Known limit", '"mmproj"'):
            self.assertIn(words, nxt)

    def test_the_readme_has_no_stale_0_0_8_lines_and_names_the_voice_crate(self):
        text = read("README.md")
        for stale in ("until 0.0.8 is published", "the first release needs the owner's updater key", "Download 0.0.8 as above"):
            self.assertFalse(stale in text, f"README.md still says {stale!r}")
        self.assertIn("| `crates/voice` |", text)
        self.assertIn("TEST_VOICE_GGUF", text)
        self.assertTrue(json.loads(read("src-tauri/tauri.updater.conf.json"))["plugins"]["updater"]["pubkey"])

    # The preview harness.

    def test_the_preview_readme_names_every_voice_flag_and_helper(self):
        mock = read("e2e/preview/mock/ipc.ts")
        readme = read("e2e/preview/README.md")
        flags = set(re.findall(r'voiceQuery\.get\("([a-z0-9]+)"\)', mock))
        self.assertGreater(len(flags), 10)
        for flag in sorted(flags):
            self.assertTrue(re.search(rf"`[?&]{flag}=", readme), f"e2e/preview/README.md: name the Voice flag {flag}")
        for value in ("?voice=none", "?voice=model", "?voice=clones"):
            self.assertIn(f"`{value}`", readme)
        helpers = re.search(r"__preview = \{(.*?)\n  \};", mock, re.S)
        self.assertIsNotNone(helpers)
        names = set(re.findall(r"^    (\w+)[,:]", helpers.group(1), re.M))
        voice = {n for n in names if "Voice" in n or n in ("voice", "dropFiles")}
        self.assertGreater(len(voice), 8)
        for name in sorted(voice):
            self.assertTrue(f"`__preview.{name}" in readme, f"e2e/preview/README.md: name __preview.{name}")


class Notifications0_4_0Docs(unittest.TestCase):
    """What the docs say about system notices and the remembered window (0.4.0) is what the
    code does: every notice the docs quote is a constant in attention.rs, 13.6 says they send
    nothing, both plugins are named in section 18 and in Cargo.toml, and the setting's key and
    name are the code's."""

    BULLET = "- **Notifications and window state (0.4.0).**"

    def notices(self) -> dict[str, str]:
        found = dict(re.findall(r'pub const (NOTICE_\w+): &str = "([^"]+)";', read("src-tauri/src/attention.rs")))
        self.assertEqual(len(found), 8, found)
        return found

    def test_every_notice_the_docs_quote_is_the_codes(self):
        bullet = paragraph(section("### 13.6 Network use"), self.BULLET)
        readme = " ".join(read("README.md").split())
        for name, text in self.notices().items():
            self.assertIn(f'"{text}"', bullet, f"ARCHITECTURE.md 13.6 quotes {name}")
            self.assertIn(f'"{text}"', readme, f"README.md quotes {name}")

    def test_13_6_says_notifications_and_window_state_send_nothing(self):
        bullet = paragraph(section("### 13.6 Network use"), self.BULLET)
        self.assertIn("send nothing", bullet)
        self.assertIn("never shows", bullet)

    def test_18_lists_both_plugins_and_cargo_has_them(self):
        table = "\n".join(section("## 18. Dependencies"))
        cargo = read("src-tauri/Cargo.toml")
        for name in ("tauri-plugin-notification", "tauri-plugin-window-state"):
            self.assertIn(f"`{name}`", table)
            self.assertIn(name, cargo)

    def test_the_setting_key_is_the_codes(self):
        self.assertIn('pub const NOTIFICATIONS: &str = "notifications";', read("src-tauri/src/settings.rs"))
        self.assertIn("settings::NOTIFICATIONS,", read("src-tauri/src/models_cmd.rs"))
        allow = paragraph(section("## 12. Storage"), "**0.0.6 changes no schema**")
        self.assertIn("`notifications`", allow)

    def test_security_and_readme_name_the_setting(self):
        for rel in ("SECURITY.md", "README.md"):
            self.assertIn("Tell me when something finishes", " ".join(read(rel).split()), rel)
        self.assertIn("Tell me when something finishes", read("src/lib/words.ts"))


class UndoDocs(unittest.TestCase):
    """What the docs say about undoing a reply's file changes and about the Trash (0.4.0 B1) is
    what the code does: the limits are read from checkpoint.rs, the files named exist, and no doc
    still says deleted files skip the trash."""

    CHECKPOINT = "crates/tools/src/checkpoint.rs"

    def rust_number(self, name: str) -> str:
        found = re.search(rf"pub const {name}: \w+ =\s*([^;]+);", read(self.CHECKPOINT))
        if found is None:
            raise AssertionError(f"{self.CHECKPOINT}: no `pub const {name}`")
        return found.group(1).strip()

    def test_the_limits_the_docs_state_are_the_code_s(self):
        self.assertEqual(self.rust_number("MAX_FILE_BYTES"), "100 * 1024 * 1024")
        self.assertEqual(self.rust_number("KEEP_MS"), "30 * 24 * 60 * 60 * 1000")
        self.assertEqual(self.rust_number("MAX_TOTAL_BYTES"), "2 * 1024 * 1024 * 1024")
        bullet = paragraph(section("### 9.3 Built-in servers"), "- *Deletes go to the Trash")
        for stated in ("100 MiB", "30 days", "2 GiB"):
            self.assertIn(stated, bullet)

    def test_the_architecture_names_files_that_exist(self):
        bullet = paragraph(section("### 9.3 Built-in servers"), "- *Deletes go to the Trash")
        for path in backticked(bullet):
            if path.startswith("crates/"):
                self.assertTrue((ROOT / path).is_file(), path)
        self.assertIn(self.CHECKPOINT, bullet)
        self.assertIn("crates/tools/src/files.rs", bullet)

    def test_no_doc_says_deleted_files_skip_the_trash(self):
        for rel in ("ARCHITECTURE.md", "SECURITY.md", "README.md", "crates/agent/src/prompt.rs"):
            self.assertNotIn("do not go to the trash", flat(read(rel)), rel)

    def test_the_replacing_text_does_not_promise_an_app_note(self):
        text = flat(read("ARCHITECTURE.md"))
        self.assertNotIn("the new turn starts with an app note listing them", text)
        self.assertIn("the app lists them and asks before running again", text)

    def test_security_says_the_copies_stay_here_and_go_with_the_chat(self):
        text = flat(read("SECURITY.md"))
        self.assertIn("the app keeps a copy of each file the model changes or deletes", text)

    def test_the_trash_crate_is_in_the_dependency_table(self):
        self.assertRegex(read("ARCHITECTURE.md"), r"\| `trash` \| 5\.4 \|")


class DictationDocs(unittest.TestCase):
    """What the docs say about speaking instead of typing (0.4.0, roadmap B2) is what its code
    does: the limits are read from the code, the engine listens where the launch code says, no
    recording reaches a file, ARCHITECTURE.md 7.12 names only files that exist and every module
    of `src-tauri/src/dictate/`, and the preview harness's README names the mock's flags."""

    PARTS = {
        "README.md": "## Speaking instead of typing",
        "SECURITY.md": "## Speaking instead of typing (0.4.0)",
        "ARCHITECTURE.md": "### 7.12 Speaking instead of typing (0.4.0)",
    }
    TRANSCRIBE = "src-tauri/src/dictate/transcribe.rs"

    def part(self, rel: str) -> str:
        return doc_section(rel, self.PARTS[rel])

    def rust_u64(self, name: str) -> str:
        found = re.search(rf"pub const {name}: u64 = ([^;]+);", read(self.TRANSCRIBE))
        self.assertIsNotNone(found, f"{self.TRANSCRIBE}: no `pub const {name}: u64`")
        return found.group(1).strip()

    def test_every_doc_says_recordings_are_not_kept(self):
        for rel in self.PARTS:
            self.assertIn("Recordings are not kept", self.part(rel), rel)

    def test_the_limits_the_docs_give_are_the_codes(self):
        self.assertEqual(self.rust_u64("MAX_RECORD_SECONDS"), "300")
        self.assertEqual(self.rust_u64("MAX_AUDIO_SECONDS"), "600")
        self.assertEqual(self.rust_u64("MAX_FILE_BYTES"), "32 * 1024 * 1024")
        self.assertIn("export const MAX_RECORD_SECONDS = 300;", read("src/lib/dictate/recorder.ts"))
        self.assertIn("export const MAX_AUDIO_BYTES = 32 * 1024 * 1024;", read("src/components/AudioChip.tsx"))
        for rel in self.PARTS:
            self.assertIn("32 MB", self.part(rel), rel)
        for rel in ("SECURITY.md", "ARCHITECTURE.md"):
            self.assertIn("5 minutes", self.part(rel), rel)
            self.assertIn("10 minutes", self.part(rel), rel)
        for words in ("`MAX_RECORD_SECONDS`", "`MAX_AUDIO_SECONDS`", "`MAX_FILE_BYTES`", "`KEEP_LOADED`"):
            self.assertIn(words, self.part("ARCHITECTURE.md"))
        self.assertIn("pub const KEEP_LOADED: Duration = Duration::from_secs(5 * 60);", read("src-tauri/src/dictate/engine.rs"))

    def test_the_dictation_engine_listens_where_the_launch_code_says(self):
        launch = read("crates/runtime/src/llama/launch.rs")
        found = re.search(r'pub fn build_args\(.*?"--host",\s*"([^"]+)"', launch, re.S)
        self.assertIsNotNone(found, "launch.rs: build_args no longer passes --host")
        host = found.group(1)
        engine = read("src-tauri/src/dictate/engine.rs")
        for call in ("runtime::free_loopback_port()", "runtime::random_api_key()", "runtime::start(spec"):
            self.assertIn(call, engine, "the dictation engine no longer starts through the chat's start code")
        for rel in ("SECURITY.md", "ARCHITECTURE.md"):
            text = self.part(rel)
            for words in (host, "random port", "key", "only the app's rust code"):
                self.assertIn(words, text.lower(), rel)
            others = set(re.findall(r"\b\d{1,3}(?:\.\d{1,3}){3}\b", text)) - {host}
            self.assertEqual(others, set(), f"{rel}: the dictation engine listens on {host} only")
            self.assertNotIn("localhost", text, rel)

    def test_no_recording_reaches_a_file(self):
        folder = ROOT / "src-tauri" / "src" / "dictate"
        product = [f for f in sorted(folder.glob("*.rs")) if not f.name.endswith("_tests.rs")]
        self.assertGreater(len(product), 5)
        for f in product:
            code = f.read_text(encoding="utf-8")
            code = code.split("\n#[cfg(test)]\n", 1)[0]
            for banned in ("std::fs::write", "tokio::fs::write", "fs::write(", "File::create", "OpenOptions", "tempfile"):
                self.assertNotIn(banned, code, f"{f.name} must not write {banned}")

    def test_7_12_names_only_files_that_exist_and_every_dictate_module(self):
        text = self.part("ARCHITECTURE.md")
        named = named_paths(text)
        self.assertGreater(len(named), 10)
        for token in named:
            self.assertTrue((ROOT / token.rstrip("/")).exists(), f"7.12 names {token}, which does not exist")
        folder = ROOT / "src-tauri" / "src" / "dictate"
        for f in sorted(folder.glob("*.rs")):
            if f.name.endswith("_tests.rs"):
                continue
            self.assertIn(f"`src-tauri/src/dictate/{f.name}`", text, f"7.12: name src-tauri/src/dictate/{f.name}")

    def test_the_five_commands_are_listed_and_granted_to_the_main_window(self):
        listed = [line.strip() for line in read("src-tauri/commands.list").splitlines() if line.strip().startswith("dictate_")]
        self.assertEqual(
            listed,
            [
                "dictate_status",
                "dictate_download",
                "dictate_remove",
                "dictate_transcribe",
                "dictate_cancel",
                "dictate_live_start",
                "dictate_live_append",
                "dictate_live_commit",
                "dictate_live_cancel",
                "dictate_transcribe_file",
                "dictate_save_transcript",
                "dictate_hold_quit",
                "dictate_quit_now",
            ],
        )
        main = read("src-tauri/capabilities/main.json")
        text = self.part("ARCHITECTURE.md")
        for command in listed:
            self.assertIn(f'"allow-{command.replace("_", "-")}"', main)
            self.assertIn(f"`{command}`", text)

    def test_13_6_says_when_dictation_reaches_hugging_face(self):
        lines = section("### 13.6 Network use")
        row = paragraph(lines, "| Speaking instead of typing (0.4.0) |")
        for words in ("Download", "`huggingface.co`", "SHA-256", "on a click", "loopback only"):
            self.assertIn(words, row)
        bullet = paragraph(lines, "- **Speaking instead of typing (0.4.0).**")
        self.assertIn("send nothing", bullet)

    def test_the_catalog_entry_the_docs_name_is_the_catalogs(self):
        entries = json.loads(read("catalog/models.json"))["dictation"]
        self.assertEqual(len(entries), 1)
        entry = next(iter(entries.values()))
        for rel in self.PARTS:
            self.assertIn(entry["name"], self.part(rel), rel)
        self.assertIn(f"`{entry['repo']}`", self.part("ARCHITECTURE.md"))
        self.assertIn(f"`{entry['family']}`", self.part("ARCHITECTURE.md"))

    def test_the_preview_readme_names_every_dictation_flag(self):
        mock = read("e2e/preview/mock/ipc.ts")
        readme = read("e2e/preview/README.md")
        self.assertIn('dictateQuery.get("dictate")', mock)
        values = set(re.findall(r'dictateFlag (?:===|!==) "([a-z]+)"', mock))
        self.assertGreaterEqual(len(values), 3)
        for value in sorted(values):
            self.assertIn(f"`?dictate={value}`", readme, f"e2e/preview/README.md: name ?dictate={value}")
        self.assertIn("`__preview.finishDictateDownload()`", readme)


class TalkDocs(unittest.TestCase):
    """What the docs say about Talk (0.4.1) is what its code does: each of README.md, SECURITY.md
    and ARCHITECTURE.md says Talk keeps no audio and no transcript and never answers an approval;
    the limits and names they give are read from src/store/talk.ts and src/lib/words.ts; 7.13
    names only files that exist and every file of Talk's own folders; Talk adds no backend command
    and keeps nothing in the browser's storage; 13.6 says it sends nothing; the changelog has an
    entry for the app's version and says Talk was not tried with a real microphone."""

    PARTS = {
        "README.md": "## Talk: a spoken conversation",
        "SECURITY.md": "## Talk (0.4.1)",
        "ARCHITECTURE.md": "### 7.13 Talk (0.4.1)",
    }
    STORE = "src/store/talk.ts"
    FOLDERS = ("src/lib/talk", "src/components/talk")

    def part(self, rel: str) -> str:
        return doc_section(rel, self.PARTS[rel])

    def ts_number(self, name: str) -> str:
        found = re.search(rf"export const {name} = ([^;]+);", read(self.STORE))
        self.assertIsNotNone(found, f"{self.STORE}: no `export const {name}`")
        return found.group(1).strip()

    def product_files(self) -> list[Path]:
        files = [ROOT / self.STORE]
        for folder in self.FOLDERS:
            files += [f for f in sorted((ROOT / folder).glob("*.ts*")) if ".test." not in f.name]
        return files

    def test_every_doc_says_talk_keeps_no_audio_or_transcript_and_answers_no_approval(self):
        for rel in self.PARTS:
            text = self.part(rel)
            self.assertIn("keeps no audio and no transcript", text, rel)
            self.assertIn("Approvals are never answered by voice", text, rel)

    def test_the_limits_the_docs_give_are_the_codes(self):
        self.assertEqual(self.ts_number("IDLE_MS"), "60_000")
        self.assertEqual(self.ts_number("TURNING_TIMEOUT_MS"), "60_000")
        self.assertEqual(self.ts_number("STRICT_TAIL_MS"), "300")
        self.assertEqual(self.ts_number("SHORT_BARGE_IN_MS"), "800")
        for rel in self.PARTS:
            self.assertIn("60 seconds", self.part(rel), rel)
        for rel in ("SECURITY.md", "ARCHITECTURE.md"):
            self.assertIn("300 ms", self.part(rel), rel)
        arch = self.part("ARCHITECTURE.md")
        for name in ("`IDLE_MS`", "`TURNING_TIMEOUT_MS`", "`STRICT_TAIL_MS`", "`SHORT_BARGE_IN_MS`", "`HALLUCINATIONS`"):
            self.assertIn(name, arch)

    def test_the_readme_names_the_button_and_end_as_the_app_does(self):
        words = read("src/lib/words.ts")
        self.assertIn('button: "Talk with the model",', words)
        self.assertIn('end: "End",', words)
        readme = self.part("README.md")
        self.assertIn("*Talk with the model*", readme)
        self.assertIn("*End*", readme)
        self.assertIn("Esc", readme)

    def test_7_13_names_only_files_that_exist_and_every_talk_file(self):
        text = self.part("ARCHITECTURE.md")
        named = named_paths(text)
        self.assertGreater(len(named), 8)
        for token in named:
            self.assertTrue((ROOT / token.rstrip("/")).exists(), f"7.13 names {token}, which does not exist")
        for f in self.product_files():
            rel = f.relative_to(ROOT).as_posix()
            self.assertIn(f"`{rel}`", text, f"7.13: name {rel}")

    def test_talk_adds_no_backend_command_and_7_13_names_the_ones_it_uses(self):
        for f in self.product_files():
            code = f.read_text(encoding="utf-8")
            for banned in ("invoke(", "@tauri-apps/api"):
                self.assertNotIn(banned, code, f"{f.name}: Talk calls the backend only through the existing stores")
        listed = read("src-tauri/commands.list")
        text = self.part("ARCHITECTURE.md")
        for command in ("dictate_status", "dictate_download", "dictate_transcribe", "dictate_cancel"):
            self.assertIn(command, listed)
            self.assertIn(f"`{command}`", text)
        self.assertNotIn("talk_", listed)

    def test_talk_keeps_nothing_in_the_browser_and_logs_no_words(self):
        for f in self.product_files():
            code = f.read_text(encoding="utf-8")
            for banned in ("localStorage", "sessionStorage", "indexedDB", "console.log", "console.info", "console.debug"):
                self.assertNotIn(banned, code, f"{f.name} must not use {banned}")

    def test_13_6_says_talk_sends_nothing(self):
        bullet = paragraph(section("### 13.6 Network use"), "- **Talk (0.4.1).**")
        self.assertIn("send nothing", bullet)
        self.assertIn("127.0.0.1", bullet)

    def test_14_and_17_name_talk(self):
        screens = paragraph(section("## 14. Frontend"), "- **Talk (0.4.1).**")
        self.assertIn("`src/components/talk/`", screens)
        tests = paragraph(section("## 17. Testing"), "**Added in 0.4.1 (Talk).**")
        for path in named_paths(tests):
            self.assertTrue((ROOT / path).exists(), f"17 names {path}, which does not exist")
        self.assertIn("`src/store/talk.integration.test.ts`", tests)

    def test_the_changelog_has_an_entry_for_the_apps_version(self):
        version = json.loads(read("src-tauri/tauri.conf.json"))["version"]
        self.assertIn(f'"version": "{version}"', read("package.json"))
        heading = [line for line in read("CHANGELOG.md").splitlines() if line.startswith(f"## {version} (")]
        self.assertEqual(len(heading), 1, f"CHANGELOG.md: one entry for {version}")

    def test_the_changelog_says_talk_was_not_tried_with_a_real_microphone(self):
        heading = next(line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.4.1 ("))
        entry = doc_section("CHANGELOG.md", heading)
        self.assertIn("### Known limits", entry)
        self.assertIn("not been tried with a real microphone", entry)
        self.assertIn("Headphones", entry)


class WebsiteWording0_5_0Docs(unittest.TestCase):
    """0.5.0 A9: the text for the website's privacy policy, terms and home page about the
    microphone, Talk, the speech model and undo (docs/dev/0.5.0/a9-website-wording.md) says only
    what the app does. Each claim is pinned to the words of SECURITY.md that back it, in its
    sections on speaking instead of typing and on Talk, found by heading and sentence and not by
    line number, so other edits to SECURITY.md do not move the pin; the names the text uses are
    the app's own. Only the file's block quotes are text for the website; the rest is
    instructions, and is not checked."""

    WORDING = "docs/dev/0.5.0/a9-website-wording.md"
    SPEAKING = "SECURITY.md, " + DictationDocs.PARTS["SECURITY.md"].lstrip("# ")
    TALK = "SECURITY.md, " + TalkDocs.PARTS["SECURITY.md"].lstrip("# ")

    def says(self, where: str, text: str, *phrases: str) -> None:
        """`text` holds each of `phrases`; a failure names the one it lacks, not the whole text."""
        for phrase in phrases:
            if phrase not in text:
                self.fail(f"{where} should say {phrase!r}")

    def says_not(self, where: str, text: str, *phrases: str) -> None:
        for phrase in phrases:
            if phrase in text:
                self.fail(f"{where} must not say {phrase!r}")

    def paste(self, heading: str) -> str:
        """The text to paste under the one heading of the wording file that starts with `heading`."""
        self.assertTrue((ROOT / self.WORDING).is_file(), f"{self.WORDING} does not exist")
        blocks = quoted_blocks(self.WORDING)
        titles = [title for title in blocks if title.startswith(heading)]
        self.assertEqual(
            len(titles), 1, f"{self.WORDING}: expected one heading starting {heading!r} with a block quote, found {len(titles)}"
        )
        return " ".join(blocks[titles[0]])

    def security(self, heading: str) -> str:
        """A section of SECURITY.md, flat, without its bold marks."""
        return doc_section("SECURITY.md", heading).replace("**", "")

    def test_the_0_5_website_wording_matches_the_app(self):
        speaking = self.security(DictationDocs.PARTS["SECURITY.md"])
        talk = self.security(TalkDocs.PARTS["SECURITY.md"])
        privacy = self.paste("The microphone and Talk")
        model = self.paste("The speech model")
        terms = self.paste("Talk sends what it heard")

        with self.subTest("the microphone is open only while recording, or in Talk"):
            self.says(
                self.SPEAKING,
                speaking,
                "asked for only when you press the button or hold the keys, and let go as soon as the recording ends",
            )
            self.says(
                self.TALK,
                talk,
                "open only while Talk is on and not paused (or while the mic button records; the two never use it at once)",
            )
            self.says(self.WORDING, privacy, "open only while you are recording", "microphone button or its keyboard shortcut", "while Talk is on")
            # The button starts on one click and stops on the next; only the keys are held.
            self.says("src/lib/words.ts", read("src/lib/words.ts"), 'listeningHint: "Click again, or let go of the keys, to finish.')
            self.says_not(self.WORDING, privacy, "hold the microphone button")

        with self.subTest("sound is kept in memory only: thrown away, never saved or sent"):
            self.says(
                self.SPEAKING,
                speaking,
                "Recordings are not kept.",
                "Nothing is written to disk.",
                "The sound is held in memory from the press until the words come back, then dropped.",
                "No transcript is kept.",
            )
            self.says(
                self.TALK,
                talk,
                "keeps no audio and no transcript",
                "The sound is never written to disk or sent anywhere.",
                "Each stretch of speech is held in memory until its words come back from the speech engine on 127.0.0.1, then dropped.",
            )
            self.says(self.WORDING, privacy, "turned into text on your computer", "the sound is thrown away", "never saved or sent anywhere")

        with self.subTest("only the message is kept, and a cloud model gets it like typing"):
            self.says(
                self.TALK,
                talk,
                "The words are sent as a chat message and kept like anything you type; no transcript is kept anywhere else.",
                "which is a cloud company if the chat uses one",
            )
            self.says(self.WORDING, privacy, "Only the message that results is kept", "like a message you typed", "cloud model", "as typing would")

        with self.subTest("the speech model comes from Hugging Face, once, and then works offline"):
            entry = next(iter(json.loads(read("catalog/models.json"))["dictation"].values()))
            self.says(
                self.SPEAKING,
                speaking,
                f"{entry['name']} is a one-time download in Voice → Get models",
                "Recording and turning speech into text send nothing.",
            )
            # SECURITY.md points at ARCHITECTURE.md 13.6 for where the download goes.
            row = paragraph(section("### 13.6 Network use"), "| Speaking instead of typing (0.4.0) |")
            self.says("ARCHITECTURE.md 13.6, the speech model's row", row, "`huggingface.co`", "on a click", "loopback only")
            self.assertEqual(rust_str("crates/models/src/hf.rs", "OFFICIAL_ENDPOINT"), "https://huggingface.co")
            self.assertRegex(entry["repo"], r"^[\w.-]+/[\w.-]+$", "the speech model's catalog entry names a Hugging Face repository")
            self.says(self.WORDING, model, "downloaded once from Hugging Face", "microphone or Talk", "then used offline")

        with self.subTest("Talk sends what it heard without a check, and an approval takes a click"):
            self.says(
                self.TALK,
                talk,
                "sends what you said as a message when you stop talking",
                "Words are sent without a check.",
                "Unlike the mic button, which puts the words in the box for you to check, Talk sends what it heard.",
                "Anything said near the computer while Talk listens can reach the chat's model",
                "Approvals are never answered by voice.",
                "Nothing Talk hears can answer a card",
            )
            self.says(self.SPEAKING, speaking, "The words go into the box for you to check; nothing is sent by itself.")
            self.says(self.WORDING, terms, "Talk sends what it heard", "without showing it to you first", "Check what was sent", "only a click answers it")
            # The two modes it names are the app's own labels.
            for mode in ("Allow all", "Full access"):
                self.says("src/components/AllowAllButton.tsx", read("src/components/AllowAllButton.tsx"), f'label: "{mode}"')
                self.says(self.WORDING, terms, mode)

    def test_the_0_5_website_wording_uses_the_apps_names_and_says_nothing_of_signing(self):
        words = read("src/lib/words.ts")
        home = self.paste("Undo, the microphone and Talk")
        for line, app in (
            ("Undo a reply's file changes.", 'button: "Undo file changes",'),
            ("Speak instead of typing.", 'speak: "Speak instead of typing",'),
            ("Talk back and forth with the model.", 'button: "Talk with the model",'),
        ):
            with self.subTest(line):
                self.says(self.WORDING, home, line)
                self.says(f"src/lib/words.ts (the home-page line {line!r} names the feature as the app does)", words, app)
        # The three lines that called the app a 0.0.x test build say it is an early release, and
        # say nothing of code signing: the website's own line about that is the owner's to change
        # once it stops being true.
        for heading in ("FAQ: early releases", "Download dialog: early releases", "Versions before 1.0"):
            with self.subTest(heading):
                line = self.paste(heading)
                self.assertIn("early release", line.lower(), heading)
                self.assertNotRegex(line, r"(?i)signed|notari[sz]|0\.0\.x|test build", heading)


class OwnerTryout(unittest.TestCase):
    """0.5.0 F1.1: the owner's try of the microphone and Talk (docs/dev/0.4.1/owner-tryout.md)
    has the sections, check ids, grid cells and words-and-sounds rows that the triage reads.
    Structure only: the answers the owner writes are never read, so the test stays green while
    the cells are empty and after the owner fills them in."""

    PATH = "docs/dev/0.4.1/owner-tryout.md"
    WORDS_ONLY = "Words only: do not paste or attach any recording."
    MACHINE_ROWS = ("Date", "App version", "Microphone used", "Speakers or headphones used")
    CELLS = ("Windows + speakers", "Windows + headphones", "Mac + speakers", "Mac + headphones")
    WORDS_AND_SOUNDS = (
        "One-word answer: Okay",
        "One-word answer: Thanks",
        "One-word answer: Yes",
        "Cough",
        "Keyboard typing nearby",
        "TV on in the room",
        "Fan or air conditioner switches on mid-sentence",
        "A sentence of about 20 seconds",
        "Silence for 60 seconds",
        "Speak over the reply to interrupt it",
        "Tap the circle to interrupt the reply",
        "An approval card appears mid-reply",
    )

    @staticmethod
    def sections(text: str) -> dict[str, list[str]]:
        """Each `## ` heading with the lines under it, up to the next `## ` heading; `###` and
        deeper headings stay inside their section."""
        found: dict[str, list[str]] = {}
        heading = None
        for line in text.splitlines():
            if line.startswith("## "):
                heading = line
                found[heading] = []
            elif heading is not None:
                found[heading].append(line)
        return found

    @staticmethod
    def first_cells(lines: list[str]) -> list[str]:
        """The first cell of each table row among `lines`, with its spaces removed."""
        return [line.strip().strip("|").split("|")[0].strip() for line in lines if line.startswith("|")]

    @staticmethod
    def row(lines: list[str], first: str) -> str:
        """The table row among `lines` whose first cell is `first`, or an empty string."""
        for line in lines:
            if line.startswith("|") and line.strip().strip("|").split("|")[0].strip() == first:
                return line
        return ""

    def test_the_notes_file_has_every_section_and_check(self):
        self.assertTrue((ROOT / self.PATH).is_file(), f"{self.PATH} is missing")
        text = read(self.PATH)
        sections = self.sections(text)
        with self.subTest("the words-only sentence"):
            self.assertIn(self.WORDS_ONLY, text)
        for heading in ("## Machines", "## Microphone checks", "## Talk", "## Verdict"):
            with self.subTest(heading):
                self.assertIn(heading, sections, f"{self.PATH} needs the heading {heading!r}")
        machines = self.first_cells(sections.get("## Machines", []))
        for row in self.MACHINE_ROWS:
            with self.subTest(row):
                self.assertIn(row, machines, "## Machines needs a table row with this item")
        checks = self.first_cells(sections.get("## Microphone checks", []))
        for n in range(1, 11):
            with self.subTest(f"M{n}"):
                self.assertIn(f"M{n}", checks, "## Microphone checks needs a table row with this id")
        talk = sections.get("## Talk", [])
        rows = self.first_cells(talk)
        for cell in self.CELLS:
            with self.subTest(cell):
                self.assertIn(cell, rows, "## Talk needs a grid row for this computer and output")
        for sound in self.WORDS_AND_SOUNDS:
            with self.subTest(sound):
                self.assertIn(sound, rows, "## Talk needs a words-and-sounds row for this")
        with self.subTest("the short words list"):
            self.assertIn("### Short words Talk dropped", talk)

    @staticmethod
    def bundle_id() -> str:
        """The app's bundle id, as src-tauri/tauri.conf.json gives it."""
        return json.loads(read("src-tauri/tauri.conf.json"))["identifier"]

    def test_the_mac_update_check_starts_from_the_previous_release(self):
        """M10 asks whether an update brings the microphone prompt back, so it needs an Allow that
        the previous release (0.4.0) gave: the row clears the answer first, then installs 0.4.0.
        The test reads the instructions only, never the owner's answers."""
        m10 = self.row(self.sections(read(self.PATH)).get("## Microphone checks", []), "M10")
        with self.subTest("the row exists"):
            self.assertTrue(m10, "## Microphone checks needs an M10 row")
        with self.subTest("the answer is cleared, then 0.4.0 is installed"):
            cleared = m10.find(f"tccutil reset Microphone {self.bundle_id()}")
            previous = m10.find("0.4.0")
            self.assertTrue(0 <= cleared < previous, "M10 must clear the microphone answer, then install 0.4.0")
        with self.subTest("the signing check stays named"):
            self.assertIn("(F4)", m10)

    def test_the_tccutil_commands_name_the_app_bundle_id(self):
        """M5 and M10 both run tccutil on the app's bundle id. A different id clears nothing for the
        installed app, so both rows must name the id that src-tauri/tauri.conf.json gives."""
        command = f"tccutil reset Microphone {self.bundle_id()}"
        checks = self.sections(read(self.PATH)).get("## Microphone checks", [])
        for check in ("M5", "M10"):
            with self.subTest(check):
                self.assertIn(command, self.row(checks, check), f"{check} must run: {command}")


class CatalogGuardDocs(unittest.TestCase):
    """0.5.0 F3.3: what ARCHITECTURE.md 11 says about a catalog's `minAppVersion` and about tested
    voice and speech entries is what the catalog and the code have. The line a person follows to
    add a `tested` mark names catalog/models.json's own sections: the app ignores a key it does not
    read, so a mark put under a wrong one would be dropped without a word. The functions and the
    error code the `minAppVersion` line names are in the code, and the sentence it quotes is the one
    the refusal shows. The 0.5.0 CHANGELOG entry says, under its Known limits, that versions before
    0.5.0 take a catalog whatever it names, for the owner choosing the first one (OD-20)."""

    SECTION = "## 11. Model manager and first run"
    CODE = ("crates/models/src/catalog.rs", "src-tauri/src/hub.rs")

    def bullet(self, start: str) -> str:
        return paragraph(section(self.SECTION), start)

    def test_the_tested_mark_line_names_the_catalogs_own_sections(self):
        line = self.bullet("- *Tested voice and speech models (0.5.0).*")
        named = re.search(r"A `([^`]+)` or `([^`]+)` entry", line)
        self.assertIsNotNone(named, "ARCHITECTURE.md 11: the line names the two sections, as A `...` or `...` entry")
        sections = list(json.loads(read("catalog/models.json")))
        for key in named.groups():
            with self.subTest(key):
                self.assertIn(key, sections, f"ARCHITECTURE.md 11 names `{key}`, which is not a section of catalog/models.json")
        self.assertEqual(sorted(named.groups()), ["dictation", "voices"], "ARCHITECTURE.md 11: the voice and the speech sections")
        for rel in ("crates/models/src/voice.rs", "crates/models/src/dictate.rs"):
            with self.subTest(rel):
                self.assertIn("pub tested: Option<Tested>,", read(rel), f"{rel}: its entries carry the mark the line describes")

    def test_the_min_app_version_line_names_what_the_code_has(self):
        line = self.bullet("- *The oldest app a catalog is for (0.5.0).*")
        code = "\n".join(read(rel) for rel in self.CODE)
        names = [name for name in backticked(line) if re.fullmatch(r"[a-z]+(?:_[a-z]+)+", name)]
        self.assertTrue(names, "ARCHITECTURE.md 11 names no function or code here, so this check would prove nothing")
        for name in names:
            with self.subTest(name):
                self.assertRegex(
                    code,
                    rf'fn {re.escape(name)}\(|"{re.escape(name)}"',
                    f"ARCHITECTURE.md 11 names `{name}`, which {' and '.join(self.CODE)} do not have",
                )
        quotes = re.findall(r'"([^"]+)"', line)
        self.assertTrue(quotes, "ARCHITECTURE.md 11 quotes the sentence the refusal shows")
        for quote in quotes:
            with self.subTest(quote):
                self.assertIn(f'"{quote}"', read("src-tauri/src/hub.rs"), f"ARCHITECTURE.md 11 quotes {quote!r}, which hub.rs does not say")
        # The key as a catalog writes it: the signed catalog the Rust tests refuse names it so.
        self.assertIn("`minAppVersion`", line)
        self.assertIn('"minAppVersion"', read("crates/models/tests/fixtures/catalog/needs-newer-app.json"))

    def test_the_0_5_0_changelog_says_versions_before_it_ignore_the_key(self):
        heading = [line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.5.0 (")]
        self.assertEqual(len(heading), 1, "CHANGELOG.md: one entry for 0.5.0")
        entry = doc_section("CHANGELOG.md", heading[0])
        self.assertIn("### Known limits", entry)
        known = entry.split("### Known limits", 1)[1]
        self.assertIn("**Versions before 0.5.0 don't check which harnessUI a catalog is for.**", known)
        self.assertIn("harnessUI 0.4.1 and earlier still take a downloaded catalog that names a newer harnessUI", known)


class SigningDocs(unittest.TestCase):
    """0.5.0 F4.2: README.md's Signing table, where the owner reads which secrets to add, names
    every Apple secret that the release workflow reads (it exports them when they are set). A
    secret added to the workflow without a row, or a name dropped or renamed in the table,
    fails here, and the failure names the secret."""

    WORKFLOW = ".github/workflows/release.yml"
    APPLE_SECRET = r"APPLE_[A-Z_]+"

    @staticmethod
    def signing_table() -> str:
        """The rows of the table in README.md's `## Signing` section: its lines that start with `|`."""
        lines = read("README.md").splitlines()
        if lines.count("## Signing") != 1:
            raise AssertionError(f"README.md: expected one heading '## Signing', found {lines.count('## Signing')}")
        start = lines.index("## Signing") + 1
        end = next((i for i in range(start, len(lines)) if lines[i].startswith("## ")), len(lines))
        return "\n".join(line for line in lines[start:end] if line.startswith("|"))

    def test_readme_names_every_apple_secret_the_workflow_reads(self):
        read_by_workflow = set(re.findall(self.APPLE_SECRET, read(self.WORKFLOW)))
        # A workflow that no longer names a secret this way would pass for nothing.
        self.assertTrue(read_by_workflow, f"{self.WORKFLOW} names no APPLE_* secret, so this check would prove nothing")
        table = self.signing_table()
        self.assertTrue(table, "README.md's Signing section needs the table of secrets")
        # Whole names: APPLE_CERTIFICATE is not named by a row that has only APPLE_CERTIFICATE_PASSWORD.
        named = set(re.findall(self.APPLE_SECRET, table))
        for name in sorted(read_by_workflow):
            with self.subTest(name):
                self.assertIn(name, named, f"README.md's Signing table must name {name}, which {self.WORKFLOW} reads")


class MacEntitlements(unittest.TestCase):
    """0.5.0 A11 (F4.1, moved forward as a Talk fix): the Mac app runs with the hardened runtime
    even while it is ad-hoc signed (Tauri's default), and under it macOS refuses the microphone,
    without asking, to a program whose signature lacks the audio-input entitlement. So the Mac
    build signs with src-tauri/entitlements.plist, which asks for the microphone and nothing
    else; the Info.plist keeps the sentence macOS asks with; no config turns the hardened runtime
    off; and ARCHITECTURE.md and README.md say so. ARCHITECTURE.md names the check of the built
    bundle (scripts/fetch_llama.py), and SECURITY.md and the 0.5.0 CHANGELOG say that the engines
    beside the app carry the entitlement too. Any other entitlement (a camera, say) is added on
    purpose, with these tests."""

    ENTITLEMENTS = "src-tauri/entitlements.plist"
    MAC_CONFIG = "src-tauri/tauri.macos.conf.json"
    MICROPHONE = "com.apple.security.device.audio-input"
    CAMERA = "com.apple.security.device.camera"
    SIDECARS = ("binaries/llama-server", "binaries/llama-fit-params", "binaries/sd-cli")

    @staticmethod
    def plist(rel: str) -> dict:
        with (ROOT / rel).open("rb") as f:
            return plistlib.load(f)

    def test_the_entitlements_file_asks_for_the_microphone_and_camera_only(self):
        self.assertTrue((ROOT / self.ENTITLEMENTS).is_file(), f"{self.ENTITLEMENTS} is missing")
        self.assertEqual(self.plist(self.ENTITLEMENTS), {self.MICROPHONE: True, self.CAMERA: True})

    def test_the_mac_config_points_at_it(self):
        bundle = json.loads(read(self.MAC_CONFIG)).get("bundle", {})
        entitlements = bundle.get("macOS", {}).get("entitlements")
        self.assertEqual(entitlements, "entitlements.plist", f"{self.MAC_CONFIG}: bundle.macOS.entitlements")
        # Tauri runs the bundler in src-tauri, so the path is read from there.
        self.assertTrue((ROOT / "src-tauri" / entitlements).is_file())
        for sidecar in self.SIDECARS:
            with self.subTest(sidecar):
                self.assertIn(sidecar, bundle.get("externalBin", []), f"{self.MAC_CONFIG}: bundle.externalBin")

    def test_no_config_turns_the_hardened_runtime_off(self):
        configs = sorted((ROOT / "src-tauri").glob("tauri*.conf.json"))
        self.assertIn(ROOT / self.MAC_CONFIG, configs)
        for config in configs:
            with self.subTest(config.name):
                mac = json.loads(config.read_text(encoding="utf-8")).get("bundle", {}).get("macOS", {})
                self.assertIs(mac.get("hardenedRuntime", True), True, f"{config.name}: bundle.macOS.hardenedRuntime")

    def test_the_info_plist_keeps_the_sentence_macos_asks_with(self):
        sentence = self.plist("src-tauri/Info.plist").get("NSMicrophoneUsageDescription", "")
        self.assertTrue(sentence.strip(), "src-tauri/Info.plist: NSMicrophoneUsageDescription; without it macOS never asks")

    def test_7_12_says_the_mac_build_needs_the_entitlement_today(self):
        bullet = paragraph(section("### 7.12 Speaking instead of typing (0.4.0)"), "- **The microphone's permission**")
        for words in (f"`{self.MICROPHONE}`", f"`{self.ENTITLEMENTS}`", "hardened runtime", "ad-hoc"):
            with self.subTest(words):
                self.assertIn(words, bullet)
        self.assertNotIn("A later Developer ID build", bullet, "the ad-hoc build already needs the entitlement")

    def test_the_readme_says_where_to_turn_the_microphone_on_on_a_mac(self):
        identifier = json.loads(read("src-tauri/tauri.conf.json"))["identifier"]
        text = doc_section("README.md", "## Speaking instead of typing")
        for words in ("System Settings → Privacy & Security → Microphone", f"`tccutil reset Microphone {identifier}`"):
            with self.subTest(words):
                self.assertIn(words, text)

    def engines(self) -> list[str]:
        """The programs Tauri signs beside the app, by name: the Mac config's externalBin."""
        return [Path(sidecar).name for sidecar in json.loads(read(self.MAC_CONFIG))["bundle"]["externalBin"]]

    def test_7_12_names_the_check_of_the_built_bundle(self):
        # The built app is checked, not only the config: a Tauri change that stopped signing an
        # ad-hoc build with the entitlements would otherwise go unseen, as 0.4.1's lack did.
        bullet = paragraph(section("### 7.12 Speaking instead of typing (0.4.0)"), "- **The microphone's permission**")
        self.assertIn("`scripts/fetch_llama.py check-macos-app`", bullet)
        check = read("scripts/fetch_llama.py").split("def check_macos_app(", 1)[1].split("\ndef ", 1)[0]
        self.assertIn("check_macos_entitlements(app)", check, "check_macos_app no longer checks the entitlements")

    def test_security_says_the_engines_beside_the_mac_app_carry_it_too(self):
        text = doc_section("SECURITY.md", DictationDocs.PARTS["SECURITY.md"])
        for words in (f"`{self.MICROPHONE}`", "hardened runtime", "without macOS asking", *self.engines()):
            with self.subTest(words):
                self.assertIn(words, text)

    def test_the_0_5_0_changelog_says_the_engines_carry_it_too(self):
        heading = [line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.5.0 (")]
        self.assertEqual(len(heading), 1, "CHANGELOG.md: one entry for 0.5.0")
        known = doc_section("CHANGELOG.md", heading[0]).split("### Known limits", 1)[-1]
        limit = [line for line in known.split("- **") if line.startswith("The engines beside the Mac app")]
        self.assertEqual(len(limit), 1, "CHANGELOG.md 0.5.0: one Known limit about the engines beside the Mac app")
        for engine in ("llama-server", "llama-fit-params", "sd-cli"):
            with self.subTest(("0.5.0", engine)):
                self.assertIn(f"`{engine}`", limit[0])
        heading_07 = [line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.7.0 (")]
        self.assertEqual(len(heading_07), 1, "CHANGELOG.md: one entry for 0.7.0")
        known_07 = doc_section("CHANGELOG.md", heading_07[0]).split("### Known limits", 1)[-1]
        limit_07 = [line for line in known_07.split("- **") if line.startswith("The engines beside the Mac app")]
        self.assertEqual(len(limit_07), 1, "CHANGELOG.md 0.7.0: one Known limit about the engines beside the Mac app")
        for engine in self.engines():
            with self.subTest(("0.7.0", engine)):
                self.assertIn(f"`{engine}`", limit_07[0])


class IntelKnownLimit(unittest.TestCase):
    """0.6.0 F7.1b (OD-34 = drop): README.md's macOS line says Apple silicon only and that Intel
    Macs were dropped in 0.6.0 (last version 0.5.2), while the historical 0.5.0 CHANGELOG entry
    still carries its Known limit."""

    def test_the_readme_says_intel_was_dropped(self):
        line = paragraph(read("README.md").splitlines(), "- **macOS:** macOS 13.3")
        self.assertIn("Apple silicon", line)
        self.assertIn("Intel Macs were dropped in 0.6.0", line)
        self.assertIn("0.5.2", line)

    def test_the_0_5_0_changelog_carries_the_intel_known_limit(self):
        heading = [line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.5.0 (")]
        self.assertEqual(len(heading), 1, "CHANGELOG.md: one entry for 0.5.0")
        entry = doc_section("CHANGELOG.md", heading[0])
        self.assertIn("### Known limits", entry)
        known = entry.split("### Known limits", 1)[1]
        self.assertIn("**Intel Macs are not tested on real hardware.**", known)
        self.assertIn("an Intel Mac without AVX2 cannot run the bundled engine.", known)


class AllowAllStatesItsLimits(unittest.TestCase):
    """0.5.0 A2.1: after outside content in the turn, Allow all asks only for a command line
    that shows the network (rule 8 in crates/policy/src/allow_all.rs); a script the model
    wrote, a package install or a build runs without a card
    (`rule8_plain_local_commands_are_allowed_also_after_untrusted_content`). SECURITY.md,
    ARCHITECTURE.md and README.md say so instead of promising that sending data out asks."""

    KEY = "It does not see what a script or a build does once it runs"
    GAP = "a script the model wrote, `npm install`, `make` or `cargo test` can still send data out without a card"
    STILL_ASKS = "a command that names a network program, a web address or a share"
    OVERPROMISE = "and so does sending data out"

    def test_allow_all_states_its_limits(self):
        bullet = spec_bullet("SECURITY.md", "- **Allow all** (0.0.4)")
        self.assertIn(self.KEY, bullet)
        self.assertIn(self.GAP, bullet)
        self.assertIn(flat(self.ADDRESS_USER), flat(bullet))
        self.assertIn("not a sandbox", bullet)
        # The summary no longer says, without limits, that sending data out asks.
        self.assertNotIn("sending data out", bullet)
        self.assertNotIn(self.OVERPROMISE, flat(read("SECURITY.md")))

    def test_architecture_limits_say_the_same(self):
        limits = paragraph(architecture(), "Limits to state plainly (1.4):")
        self.assertIn(self.KEY, limits)
        self.assertIn(self.GAP, limits)
        self.assertIn(self.STILL_ASKS, limits)
        # The rule 8 row is `cargo test --workspace`; the list of what asks is not the whole list.
        self.assertIn("`cargo test --workspace`", limits)
        self.assertIn("the terminal commands that also ask include", limits)
        # The three outcomes of Allow all: the second one is about the `network` fact, not
        # about every action that can send data out (a script run can, and gets no card).
        self.assertNotIn("an action that can send data out", flat(read("ARCHITECTURE.md")))
        outcomes = paragraph(architecture(), "- an action its describer marks as able to reach the network")
        self.assertIn("(D9)", outcomes)

    def test_security_d9_paragraph_is_about_ask_first(self):
        text = flat(read("SECURITY.md"))
        start = text.index("**It can use permissions you already granted.**")
        d9 = text[start : text.index("## Approvals", start)]
        self.assertIn("In Ask first, once a turn has read untrusted content, every outbound action asks again", d9)
        self.assertIn("What Allow all asks is in", d9)

    def test_security_says_when_a_turn_ends(self):
        bullet = spec_bullet("SECURITY.md", "- **Allow all** (0.0.4)")
        self.assertIn("a turn lasts until you send your next message", bullet)

    def test_readme_does_not_promise_more(self):
        line = paragraph(read("README.md").splitlines(), "- **Allow all (0.0.4).**")
        self.assertNotIn(self.OVERPROMISE, line)
        self.assertIn(self.GAP, line)

    # What counts as a web address: a word of its own that holds `://`. A word that starts
    # with `-` is read as an option (`flag_name` in allow_all.rs) before the address test, so
    # `--url=https://example.com` gets no card; the docs must not promise one.
    ADDRESS_USER = (
        "a network program, a share, or a web address written with `://` as a word of its own "
        "(an address inside an option such as `--url=https://...` is not seen)"
    )
    ADDRESS_ARCH = "a web address is a word that holds `://` and does not start with `-`"
    OPTION_ARCH = "`--url=https://example.com` is read as an option and does not ask"
    OLD_ADDRESS = "an address written with `://`, such as `https://`"

    def test_the_address_note_names_the_option_case(self):
        security = flat(spec_bullet("SECURITY.md", "- **Allow all** (0.0.4)"))
        readme = paragraph(read("README.md").splitlines(), "- **Allow all (0.0.4).**")
        for name, text in (("SECURITY.md", security), ("README.md", readme)):
            with self.subTest(doc=name):
                self.assertIn(self.ADDRESS_USER, text)
                # The note sits next to "web address", not after "a share".
                self.assertNotIn(self.OLD_ADDRESS, text)
        limits = paragraph(architecture(), "Limits to state plainly (1.4):")
        self.assertIn(self.ADDRESS_ARCH, limits)
        self.assertIn(self.OPTION_ARCH, limits)
        self.assertNotIn("a web address is a word that holds `://` (", limits)
        known = flat(read("CHANGELOG.md"))
        self.assertIn("or a web address written as a word of its own", known)

    def test_the_names_the_limits_cite_are_in_the_code(self):
        limits = paragraph(architecture(), "Limits to state plainly (1.4):")
        code = read("crates/policy/src/allow_all.rs")
        for name in ("NETWORK_PROGRAMS", "GIT_NETWORK"):
            with self.subTest(name=name):
                self.assertIn(f"`{name}`", limits)
                self.assertRegex(code, rf"(?m)^const {name}: &\[&str\] =")
        # The option test comes before the address test: a word starting with `-` is a flag.
        self.assertIn("if let Some(rest) = arg.strip_prefix('-')", code)
        test = "rule8_plain_local_commands_are_allowed_also_after_untrusted_content"
        self.assertIn(f"`{test}`", limits)
        tests = read("crates/policy/src/allow_all/tests.rs")
        found = re.search(rf"fn {test}\(\) \{{(.*?)\n\}}\n", tests, re.S)
        self.assertIsNotNone(found, f"allow_all/tests.rs: no fn {test}")
        body = found.group(1)
        # Every command the paragraph says that test holds is one of its rows.
        for row in ("python script.py", "./run.sh", "npm install", "pip install requests",
                    "npx vitest run", "make", "cargo test --workspace"):
            with self.subTest(row=row):
                self.assertIn(f"`{row}`", limits)
                self.assertIn(f'"{row}"', body)
        self.assertIn("(`./tool`)", limits)
        security = flat(spec_bullet("SECURITY.md", "- **Allow all** (0.0.4)"))
        self.assertIn("using tools from added servers", security)

    def test_architecture_13_5_d9_is_about_ask_first(self):
        text = paragraph(architecture(), "**It can use permissions already granted.**")
        self.assertIn("In Ask first, D9 closes the common routes: after untrusted content enters a turn, outbound actions ask.", text)
        self.assertIn("Allow all asks only what its describers mark as `network` (13.3 above).", text)
        self.assertNotIn(". D9 closes the common routes", text)

    def test_the_0_5_0_changelog_states_the_gap(self):
        heading = [line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.5.0 (")]
        self.assertEqual(len(heading), 1, "CHANGELOG.md: one entry for 0.5.0")
        entry = doc_section("CHANGELOG.md", heading[0])
        self.assertIn("### Known limits", entry)
        known = entry.split("### Known limits", 1)[1]
        self.assertIn("**Allow all does not see what a script or a build does once it runs.**", known)
        self.assertIn(self.GAP, known)
        # Neither old sentence said "always"; the entry says how the limit is known.
        self.assertNotIn("always asks", known)
        self.assertIn("nobody has run it in the app yet", known)


class MeasurementsSheet(unittest.TestCase):
    """0.5.0 F8.1: the measurements sheet (docs/dev/0.5.0/measurements.md) has the How to measure
    steps and one table per measurement, M-A to M-F. Each table has the run columns (Run 1, Run 2,
    Run 3, Median), the lowest and highest, the app version, the model and the setting, and each
    section names the machine block that scripts/owner_facts.py prints. M-A reads the speed from
    the gauge's tooltip under a reply. Structure only: the numbers the owner writes are never
    read."""

    PATH = "docs/dev/0.5.0/measurements.md"
    MEASUREMENTS = ("M-A", "M-B", "M-C", "M-D", "M-E", "M-F")
    RUNS = ("Run 1", "Run 2", "Run 3", "Median")
    COLUMNS = ("App version", "Model", "Setting", "Lowest", "Highest")
    STEPS = ("close other apps", "plug the laptop in", "load fully", "warm-up run", "three runs")

    @staticmethod
    def sections(text: str) -> dict[str, list[str]]:
        """Each `## ` heading with the lines under it, up to the next `## ` heading."""
        found: dict[str, list[str]] = {}
        heading = None
        for line in text.splitlines():
            if line.startswith("## "):
                heading = line
                found[heading] = []
            elif heading is not None:
                found[heading].append(line)
        return found

    def test_the_sheet_has_every_measurement(self):
        self.assertTrue((ROOT / self.PATH).is_file(), f"{self.PATH} is missing")
        sections = self.sections(read(self.PATH))
        with self.subTest("How to measure"):
            heading = [h for h in sections if h == "## How to measure"]
            self.assertEqual(len(heading), 1, f"{self.PATH}: one heading '## How to measure'")
            steps = flat("\n".join(sections[heading[0]])).lower()
            for step in self.STEPS:
                self.assertIn(step, steps, f"How to measure must say to: {step}")
        texts: dict[str, str] = {}
        for measurement in self.MEASUREMENTS:
            with self.subTest(measurement):
                heading = [h for h in sections if h.startswith(f"## {measurement} ")]
                self.assertEqual(len(heading), 1, f"{self.PATH}: one heading '## {measurement} ...'")
                lines = sections[heading[0]]
                texts[measurement] = flat("\n".join(lines))
                header = next((line for line in lines if line.startswith("|") and self.RUNS[0] in line), "")
                cells = [cell.strip() for cell in header.strip().strip("|").split("|")]
                start = cells.index(self.RUNS[0]) if self.RUNS[0] in cells else -1
                found = cells[start : start + len(self.RUNS)] if start >= 0 else []
                self.assertEqual(found, list(self.RUNS), f"{measurement}: the table's columns must be {self.RUNS}")
                for column in self.COLUMNS:
                    self.assertIn(column, cells, f"{measurement}: the table needs a {column} column")
                self.assertIn("owner_facts.py", texts[measurement], f"{measurement}: name the machine block")
        with self.subTest("M-A reads the speed from the gauge's tooltip"):
            for word in ("gauge", "tooltip"):
                self.assertIn(word, texts.get("M-A", ""), f"M-A must say where the speed is read: {word}")

    CHAT_ROWS = ("M-A", "M-B", "M-C", "M-F")

    def test_every_chat_row_says_thinking_is_off(self):
        """A chat whose model can think has Thinking on, and Talk speaks through the open chat. So
        each chat row (M-A, M-B, M-C, M-F) says in its set-up to turn Thinking off, and writes
        thinking off in the Setting cell of every row. Otherwise a thinking model's hidden reasoning
        is timed as speed (M-A, M-C) or as the wait for the first spoken word (M-F)."""
        sections = self.sections(read(self.PATH))
        for measurement in self.CHAT_ROWS:
            with self.subTest(measurement):
                heading = [h for h in sections if h.startswith(f"## {measurement} ")]
                self.assertEqual(len(heading), 1, f"{self.PATH}: one heading '## {measurement} ...'")
                lines = sections[heading[0]]
                set_up = flat("\n".join(line for line in lines if not line.startswith("|")))
                self.assertRegex(set_up.lower(), r"thinking:? off", f"{measurement}: the set-up must turn Thinking off")
                header = next((line for line in lines if line.startswith("|") and self.RUNS[0] in line), "")
                cells = [cell.strip() for cell in header.strip().strip("|").split("|")]
                setting = cells.index("Setting")
                rows = [line for line in lines if line.startswith("|") and "---" not in line and self.RUNS[0] not in line]
                self.assertTrue(rows, f"{measurement}: the table has rows")
                for row in rows:
                    cell = [part.strip() for part in row.strip().strip("|").split("|")][setting]
                    self.assertIn("thinking off", cell.lower(), f"{measurement}: a row's Setting must say thinking off: {row}")

    def test_the_sheet_has_the_after_tables(self):
        """0.6.0 F8.4: the measurements sheet has the three after-blocks (D1 step 2, D2, D8)
        below the baseline tables, with the same run columns and owner commands."""
        sections = self.sections(read(self.PATH))
        required_blocks = (
            ("After D1 step 2", ("spec_speed", "SPEC_MODE=mtp", "M-A", "M-C")),
            ("After D2", ("D2.5", "old build", "M-A", "M-D")),
            ("After D8", ("voice_speed", "M-E", "M-F", "Diagnostics")),
        )
        for prefix, tokens in required_blocks:
            with self.subTest(prefix):
                matches = [h for h in sections if h.startswith(f"## {prefix}")]
                self.assertEqual(len(matches), 1, f"{self.PATH}: expected one heading starting '## {prefix}'")
                lines = sections[matches[0]]
                body = flat("\n".join(lines))
                for tok in tokens:
                    self.assertIn(tok, body, f"{prefix}: must mention {tok}")
                headers = [line for line in lines if line.startswith("|") and self.RUNS[0] in line]
                self.assertTrue(headers, f"{prefix}: needs at least one measurement table with {self.RUNS}")
                for header in headers:
                    cells = [cell.strip() for cell in header.strip().strip("|").split("|")]
                    start = cells.index(self.RUNS[0])
                    self.assertEqual(cells[start : start + len(self.RUNS)], list(self.RUNS))
                    for column in self.COLUMNS:
                        self.assertIn(column, cells, f"{prefix}: table missing {column}")


COMMENT_OR_LITERAL = re.compile(r"//|/\*|[\"']")
BLOCK_COMMENT_MARK = re.compile(r"/\*|\*/")
RAW_STRING_HEAD = re.compile(r"(?:^|\W)[bc]?r(#*)\Z")


def literal_end(text: str, start: int) -> int | None:
    """Where the comment, string or char literal that opens at `start` ends, or None when the quote
    there is a lifetime or a label, which is code."""
    if text.startswith("//", start):
        end = text.find("\n", start)
        return len(text) if end < 0 else end
    if text.startswith("/*", start):
        depth = 0
        for mark in BLOCK_COMMENT_MARK.finditer(text, start):
            depth += 1 if mark.group() == "/*" else -1
            if depth == 0:
                return mark.end()
        return len(text)
    if text[start] == '"':
        raw = RAW_STRING_HEAD.search(text[max(0, start - 12):start])
        if raw:
            closer = '"' + raw.group(1)
            found = text.find(closer, start + 1)
            return len(text) if found < 0 else found + len(closer)
        pos = start + 1
        while pos < len(text):
            if text[pos] == "\\":
                pos += 2
            elif text[pos] == '"':
                return pos + 1
            else:
                pos += 1
        return len(text)
    if text[start + 1:start + 2] == "\\":
        close = text.find("'", start + 3, start + 14)
        return None if close < 0 else close + 1
    if text[start + 2:start + 3] == "'":
        return start + 3
    return None


def code_lines(text: str) -> list[str]:
    """The lines of one Rust file with the inside of every comment, string and char literal blanked
    to spaces, so that a brace or a call written in one is not read as code. Line numbers stay."""
    out: list[str] = []
    pos = 0
    while True:
        found = COMMENT_OR_LITERAL.search(text, pos)
        if found is None:
            out.append(text[pos:])
            return "".join(out).split("\n")
        start = found.start()
        out.append(text[pos:start])
        end = literal_end(text, start)
        if end is None:
            out.append(text[start])
            pos = start + 1
        else:
            out.append(re.sub(r"[^\n]", " ", text[start:end]))
            pos = end


def cfg_test_lines(lines: list[str]) -> set[int]:
    """The 1-based numbers of the lines inside each `#[cfg(test)] mod name { ... }` block, found by
    counting the braces in the code (code_lines: a brace in a comment or a literal does not count).
    A `#[cfg(test)]` on one function or one other item does not count."""
    code = code_lines("\n".join(lines))
    inside: set[int] = set()
    for start, line in enumerate(code):
        if start > 0 and code[start - 1].strip() == "#[cfg(test)]" and re.match(r"mod \w+ \{", line.strip()):
            depth = 0
            for end in range(start, len(code)):
                depth += code[end].count("{") - code[end].count("}")
                inside.add(end + 1)
                if depth <= 0:
                    break
    return inside


BUILDER_CALL = re.compile(r"reqwest::(?:blocking::)?(?:Client::(?:builder|new|default)|ClientBuilder::(?:new|default)|get)\(")
IMPORTED_BUILDER_CALL = re.compile(r"(?<![\w:])(?:Client::(?:builder|new|default)|ClientBuilder::(?:new|default))\(")


def builder_lines(text: str) -> list[int]:
    """The 1-based numbers of the lines of one Rust file that build a reqwest client, read from the
    code (code_lines) and outside its `#[cfg(test)] mod` blocks. A call written as `Client::builder(`
    counts when the file imports `reqwest::Client`; `reqwest::Client::builder(` always counts."""
    code = code_lines(text)
    in_tests = cfg_test_lines(code)
    pattern = BUILDER_CALL
    if re.search(r"use reqwest::[^;]*\b(?:Client|ClientBuilder)\b", "\n".join(code)):
        pattern = re.compile(BUILDER_CALL.pattern + "|" + IMPORTED_BUILDER_CALL.pattern)
    return [number for number, line in enumerate(code, 1) if number not in in_tests and pattern.search(line)]


def client_builders_outside_net() -> list[str]:
    """`path:line` of each call that builds a reqwest client in the app's own code outside
    crates/net. Files under tests/ or named tests.rs, and `#[cfg(test)] mod` blocks, do not count:
    they make no request the app sends. A helper that only tests use, such as `HfClient::for_test`
    (`#[cfg(any(test, feature = "test-support"))]` in the app's own source), does count: it is code
    in the source, and the feature is switched on only for tests."""
    found: list[str] = []
    paths = sorted((ROOT / "crates").rglob("*.rs")) + sorted((ROOT / "src-tauri" / "src").rglob("*.rs"))
    for path in paths:
        rel = path.relative_to(ROOT).as_posix()
        if rel.startswith("crates/net/") or "/tests/" in f"/{rel}" or rel.endswith("/tests.rs"):
            continue
        found.extend(f"{rel}:{number}" for number in builder_lines(read(rel)))
    return found


DENIAL_OR_PLAN = re.compile(r"\b(?:not|no|nor|never|yet|plan|plans|planned|will)\b|n't\b", re.IGNORECASE)


def claims_in(paragraph: str, pattern: re.Pattern[str]) -> list[str]:
    """The sentences of `paragraph` that match `pattern` and are not a denial or a plan. A sentence
    that also says not, no, nor, never, yet, will or plan is read as one of those, so a claim that
    must be caught does not use such a word in the same sentence."""
    return [
        sentence
        for sentence in re.split(r"(?<=[.!?])\s+", paragraph)
        if pattern.search(sentence) and not DENIAL_OR_PLAN.search(sentence)
    ]


class NetworkSectionClaims(unittest.TestCase):
    """0.5.0 E6.6: the first paragraph of ARCHITECTURE.md 13.6 says that the app's requests go
    through one network module, or that a lint forbids other clients, only when the tree has them.
    The module is crates/net, and no client builder may be left outside it; the lint is
    scripts/check-net.sh. A plan is written as a plan, so the paragraph says what is true today."""

    MODULE_CLAIM = re.compile(
        r"\b(?:through|via|by) (?:one|a single|the one|the) module\b|\b(?:through|via) `?crates/net\b|\bone door\b",
        re.IGNORECASE,
    )
    LINT_CLAIM = re.compile(
        r"\ba (?:lint|check) (?:forbids|blocks|stops|bans|rejects|fails|refuses|catches)\b", re.IGNORECASE
    )

    def test_network_section_claims_only_what_exists(self):
        first = next(line for line in section("### 13.6 Network use") if line.strip())
        with self.subTest("one module"):
            if claims_in(first, self.MODULE_CLAIM):
                self.assertTrue((ROOT / "crates" / "net").is_dir(), "13.6 claims one network module, but crates/net does not exist")
                outside = client_builders_outside_net()
                self.assertEqual(outside, [], "13.6 claims one network module, but these build a client outside crates/net: " + ", ".join(outside))
        with self.subTest("a lint"):
            if claims_in(first, self.LINT_CLAIM):
                self.assertTrue((ROOT / "scripts" / "check-net.sh").is_file(), "13.6 claims a lint against other clients, but scripts/check-net.sh does not exist")

    def test_a_denial_or_a_plan_is_not_a_claim(self):
        for sentence in [
            "Today each crate that sends requests builds its own HTTP clients, and so does the app crate (`src-tauri`): 9 builders in 9 files outside `crates/net`, not counting tests, and one more in a helper that only tests use (`HfClient::for_test`).",
            "Not every outbound call goes through one module yet: each crate builds its own HTTP client, and no lint forbids another.",
            "`crates/net` exists, but no client has moved into it yet, and no check stops another client from being made.",
            "The plan in `docs/dev/0.5.0/added/network-safety.md` is for every client to go into one module, with a reason on every request and a check against other clients.",
            "The plan is one module, and a check stops other clients once it is built.",
        ]:
            with self.subTest(sentence[:48]):
                self.assertEqual(claims_in(sentence, self.MODULE_CLAIM), [])
                self.assertEqual(claims_in(sentence, self.LINT_CLAIM), [])

    def test_the_wordings_of_a_false_claim_are_caught(self):
        for sentence, pattern in [
            ("All outbound HTTP goes through `crates/net`.", self.MODULE_CLAIM),
            ("Every request is made by one module.", self.MODULE_CLAIM),
            ("One door sends every request.", self.MODULE_CLAIM),
            ("A check fails on any other client.", self.LINT_CLAIM),
            ("A check refuses any client made outside crates/net.", self.LINT_CLAIM),
        ]:
            with self.subTest(sentence):
                self.assertEqual(len(claims_in(sentence, pattern)), 1)

    def test_the_wording_that_was_wrong_is_still_caught(self):
        old = (
            "All outbound HTTP from the app goes through one module, and each request carries a reason "
            "from this fixed list. A lint forbids creating an HTTP client anywhere else."
        )
        self.assertEqual(len(claims_in(old, self.MODULE_CLAIM)), 1)
        self.assertEqual(len(claims_in(old, self.LINT_CLAIM)), 1)


class ClientBuilderSearch(unittest.TestCase):
    """0.5.0 E6.6: the search for the app's reqwest clients reads code only. A brace, or a call,
    inside a comment or a literal is not code."""

    def test_braces_inside_literals_and_comments_do_not_end_a_test_module(self):
        rust = r'''fn prod() {}
#[cfg(test)]
mod tests {
    fn a() { let s = "}"; let c = '{'; } // }
    fn b() { let x = r#"}"#; let y = "\n}\n"; }
    fn c<'a>(x: &'a str) -> char { if x.is_empty() { '}' } else { '{' } }
}
fn after() {}'''
        self.assertEqual(cfg_test_lines(rust.splitlines()), {3, 4, 5, 6, 7})

    def test_builder_calls_in_comments_and_strings_do_not_count(self):
        rust = "\n".join([
            "// let c = reqwest::Client::builder();",
            'let note = "reqwest::Client::builder()";',
            "/* reqwest::Client::builder(); */",
            "let c = reqwest::Client::builder().build();",
            'let d = reqwest::get("https://example.invalid");',
            "let e = reqwest::Client::default();",
            "#[cfg(test)]",
            "mod tests {",
            "    fn t() { let f = reqwest::Client::new(); }",
            "}",
        ])
        self.assertEqual(builder_lines(rust), [4, 5, 6])

    def test_an_imported_client_is_found_by_its_short_name(self):
        rust = "use reqwest::Client;\nlet c = Client::builder().build();\n// Client::new()\n"
        self.assertEqual(builder_lines(rust), [2])


class McpSignInGuideDocs(unittest.TestCase):
    """0.5.0 C19.1: docs/mcp-guide.md's "Servers that need you to sign in" section says that
    mcp-remote keeps its sign-in in the `.mcp-auth` folder, not in the keychain, and how a Mac person
    finds that hidden folder. The guide's Troubleshooting table has the row for the app's start
    limit, which is the code's DEFAULT_START_TIMEOUT (60 seconds). Its state words are the ones
    McpSettings.tsx shows, and every link to one of its own headings must resolve."""

    GUIDE = "docs/mcp-guide.md"
    SIGN_IN = "## Servers that need you to sign in"
    TROUBLESHOOTING = "## Troubleshooting"

    def test_the_sign_in_section_warns_about_the_folder(self):
        text = doc_section(self.GUIDE, self.SIGN_IN)
        self.assertIn("`.mcp-auth`", text, "the guide names the folder mcp-remote keeps its sign-in in")
        self.assertIn("not in the keychain", text, "the guide says that sign-in is not in the keychain")
        self.assertIn("hidden folder on a Mac", text, "a Mac person can find the folder the guide names")

    def test_the_start_limit_has_a_troubleshooting_row_and_is_the_code_default(self):
        self.assertIn(
            "pub const DEFAULT_START_TIMEOUT: Duration = Duration::from_secs(60);",
            read("crates/mcp-host/src/host.rs"),
            "the 60 seconds the guide names are the code's start limit",
        )
        rows = [
            line
            for line in read(self.GUIDE).splitlines()
            if line.startswith("|") and "did not finish starting within 60 seconds" in line
        ]
        self.assertEqual(len(rows), 1, "the Troubleshooting table has one row for the 60-second start limit")
        self.assertIn("Restart", rows[0], "that row tells the person to press Restart")

    def test_the_state_words_are_the_ones_settings_shows(self):
        self.assertIn("MCP_SIGN_IN.running", read("src/components/McpSettings.tsx"), "Settings shows MCP_SIGN_IN.running")
        self.assertIn('running: "Running"', read("src/lib/words/settings.ts"), "MCP_SIGN_IN.running is Running")
        intro = doc_section(self.GUIDE, self.TROUBLESHOOTING)
        self.assertIn("**Running**", intro, "the guide names the state Settings shows as Running")
        self.assertNotIn("**Ready**", intro, "Settings never shows Ready")

    def test_every_link_to_the_guide_itself_resolves(self):
        text = read(self.GUIDE)
        anchors = {
            re.sub(r"[^\w\- ]", "", line.lstrip("#").strip().lower()).replace(" ", "-")
            for line in text.splitlines()
            if line.startswith("#")
        }
        links = re.findall(r"\]\(#([^)]+)\)", text)
        self.assertTrue(links, "the guide links to its own sections")
        for link in links:
            with self.subTest(link):
                self.assertIn(link, anchors, f"{self.GUIDE} links to #{link}, which is no heading in the guide")


class CiRunsTheSpeechTest(unittest.TestCase):
    """The speech-model contract test runs in CI (0.5.1, F5.1). ci.yml runs its script test in
    the Linux contract job; it fetches and caches the speech model in that job and in the
    per-target llama job, before the workspace tests, with the script named in both cache keys;
    it runs the contract test once more after them with its output shown (cargo hides a passing
    test's output); ARCHITECTURE.md's 0.4.0 entry no longer says CI does not set the two
    variables; and the 0.5.1 CHANGELOG entry says what the test does not check. The steps are
    matched as live lines, so a commented-out line does not count."""

    SCRIPT_TEST = r"\n +- run: python3 -I scripts/fetch_test_asr_test\.py\n"
    FETCH = r'\n +python3 scripts/fetch_test_asr\.py \.cache/models/asr >> "\$GITHUB_ENV"\n'
    SHOWN = r"\n +run: cargo test -p runtime --test llama_dictate[^\n]* -- --nocapture\n"
    WORKSPACE = "cargo test --workspace"

    def setUp(self):
        self.blocks = job_blocks("ci.yml")

    def live(self, job: str, pattern: str, what: str) -> re.Match:
        found = re.search(pattern, self.blocks[job])
        self.assertIsNotNone(found, f"{job}: no live line for {what} (a commented-out line does not count)")
        return found

    def test_ci_runs_the_asr_script_test(self):
        self.live("checks", self.SCRIPT_TEST, "the speech model's script test")

    def test_ci_fetches_the_asr_model_in_both_jobs(self):
        for job in ("checks", "build"):
            fetch = self.live(job, self.FETCH, "the speech model's fetch into $GITHUB_ENV")
            self.assertLess(fetch.start(), self.blocks[job].index(self.WORKSPACE), f"{job}: the fetch comes before the workspace tests")

    def test_both_cache_keys_name_the_asr_script(self):
        text = read(".github/workflows/ci.yml")
        for key in ("contract-linux-", "llama-${{ matrix.target }}-"):
            lines = re.findall(rf"^ +key: {re.escape(key)}.*$", text, re.MULTILINE)
            self.assertEqual(len(lines), 1, key)
            self.assertIn("hashFiles(", lines[0])
            self.assertIn("'scripts/fetch_test_asr.py'", lines[0])

    def test_the_speech_test_runs_again_with_its_output_shown(self):
        for job in ("checks", "build"):
            shown = self.live(job, self.SHOWN, "the speech-model contract test with --nocapture")
            self.assertGreater(shown.start(), self.blocks[job].index(self.WORKSPACE), f"{job}: after the workspace tests")
        self.assertIn("--target ${{ matrix.test-target }}", self.live("build", self.SHOWN, "the per-target run").group(0))

    def test_architecture_no_longer_says_ci_skips_the_speech_test(self):
        text = read("ARCHITECTURE.md")
        self.assertNotIn("CI does not set them yet", text)
        self.assertIn("CI has set both since 0.5.1", text)

    def test_the_changelog_says_the_speech_test_hears_a_tone_not_words(self):
        heading = next(line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.5.1 ("))
        entry = doc_section("CHANGELOG.md", heading)
        old = next(line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.5.0 ("))
        for phrase in ("The speech-to-text contract test now runs in CI", "listens to a tone, not to words"):
            self.assertIn(phrase, entry)
            self.assertNotIn(phrase, doc_section("CHANGELOG.md", old))
        self.assertIn("### Known limits", entry)
        known = entry.split("### Known limits", 1)[1]
        self.assertIn("listens to a tone, not to words", known)
        self.assertIn("clean_transcript", known)


class ConnectDeps(unittest.TestCase):
    """Connect Part 1 (CN1.1): ring-only iroh, no portmapper, no aws-lc-rs, no iroh metrics."""

    def test_workspace_pins_iroh_without_metrics_or_portmapper(self):
        cargo = read("Cargo.toml")
        self.assertIn('"crates/connect"', cargo)
        line = next((l for l in cargo.splitlines() if l.strip().startswith("iroh =")), "")
        self.assertIn("default-features = false", line)
        self.assertIn('"tls-ring"', line)
        self.assertNotIn("portmapper", line)
        self.assertNotIn("metrics", line)
        self.assertNotIn("aws-lc", line)

    def test_lock_has_no_portmapper_or_aws_lc_rs(self):
        lock = read("Cargo.lock")
        self.assertNotIn('name = "portmapper"', lock)
        self.assertNotIn('name = "aws-lc-rs"', lock)
        self.assertNotIn('name = "aws-lc-sys"', lock)
        self.assertNotIn('name = "iroh-mdns-address-lookup"', lock)

    def test_qr_crates_disable_default_features(self):
        cargo = read("Cargo.toml")
        for crate in ("qrcode", "rqrr"):
            line = next((l for l in cargo.splitlines() if l.strip().startswith(f"{crate} =")), "")
            self.assertIn("default-features = false", line, crate)

    def test_src_tauri_wires_connect_client_and_windows_network_list(self):
        cargo = read("src-tauri/Cargo.toml")
        self.assertIn("connect = { workspace = true }", cargo)
        self.assertIn("keepawake = { workspace = true }", cargo)
        self.assertIn("gethostname = { workspace = true }", cargo)
        hyper_line = next((l for l in cargo.splitlines() if l.strip().startswith("hyper =")), "")
        self.assertIn('"client"', hyper_line)
        self.assertIn("Win32_Networking_NetworkListManager", cargo)


class ConnectPlist(unittest.TestCase):
    """Connect Part 1 (CN1.14): macOS Info.plist carries Local Network, Camera, and Bonjour keys."""

    def test_info_plist_has_local_network_camera_and_bonjour_keys(self):
        with (ROOT / "src-tauri" / "Info.plist").open("rb") as f:
            data = plistlib.load(f)
        self.assertTrue(data.get("NSLocalNetworkUsageDescription", "").strip())
        self.assertTrue(data.get("NSCameraUsageDescription", "").strip())
        self.assertIn("_harnessui._udp", data.get("NSBonjourServices", []))


class ConnectReadme(unittest.TestCase):
    """Connect Part 1 (CN1.16a): README describes My computers honestly (same network only, off by default)."""

    def test_readme_describes_my_computers(self):
        text = doc_section("README.md", "## My computers: use a model on another computer")
        for phrase in (
            "Settings → My computers",
            "Off by default",
            "no relay",
            "QUIC",
            "Local Network",
            "Private",
        ):
            with self.subTest(phrase):
                self.assertIn(phrase, text)

    def test_changelog_has_all_eight_connect_known_limit_leads(self):
        heading = next(line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.6.0 ("))
        entry = doc_section("CHANGELOG.md", heading)
        known = entry.split("### Known limits", 1)[1]
        for lead in (
            "**Same network only.**",
            "**One reply at a time on the sharing computer.**",
            "**Thinking follows the sharing computer's setting.**",
            "**macOS may ask again.**",
            "**A Windows network marked Public hides the computer.**",
            "**A sleeping computer can't be woken from the other one.**",
            "**Only chat travels.**",
            "**Not tried on two real computers yet.**",
        ):
            with self.subTest(lead):
                self.assertIn(lead, known)


class ConnectDocs(unittest.TestCase):
    """Connect Part 1 (CN1.16b, CN1.19): ARCHITECTURE, SECURITY, SPEC, and security checklist record match code."""

    def test_architecture_7_14_and_13_6_and_13_7_cover_connect(self):
        sec714 = "\n".join(section("### 7.14 My computers: LAN pairing and encrypted sharing (0.6.0)"))
        for phrase in (
            "`crates/connect/`",
            "`src-tauri/src/connect/`",
            "`src-tauri/src/share/proxy.rs`",
            "`com.apple.security.device.camera`",
            "`_harnessui._udp`",
            "`src/components/connect/contract.json`",
        ):
            with self.subTest(phrase):
                self.assertIn(phrase, sec714)
        sec136 = "\n".join(section("### 13.6 Network use"))
        self.assertIn("| My computers (0.6.0) |", sec136)
        sec137 = "\n".join(section("### 13.7 Audit log"))
        self.assertIn("server `my-computers`", sec137)

    def test_security_md_and_spec_cover_connect(self):
        sec = doc_section("SECURITY.md", "## My computers (0.6.0)")
        for phrase in (
            "tls-ring",
            "SPAKE2",
            "127.0.0.1",
            "ScanGate",
            "Zeroizing",
            "com.apple.security.device.camera",
            "my-computers",
        ):
            with self.subTest(phrase):
                self.assertIn(phrase, sec)
        self.assertIn("Settings → My computers", read("docs/SPEC.md"))

    def test_connect_security_checklist_covers_all_18_items_and_29_threats(self):
        checklist = read("docs/dev/0.5.0/connect-security-checklist.md")
        for i in range(1, 19):
            self.assertIn(f"| {i} |", checklist, f"missing checklist row {i}")
        for i in range(1, 30):
            self.assertIn(f"\n{i}. ", checklist, f"missing threat row {i}")


class E2eReadmeDocs(unittest.TestCase):
    """0.6.0 (E7.1a): every scenario file in e2e/ is named in e2e/README.md."""

    HELPERS = frozenset({"webdriver.py", "fake_rea.py", "dns_recorder.py", "run_set.py"})

    def test_e2e_readme_names_every_scenario(self):
        readme = read("e2e/README.md")
        scenarios = sorted(
            p.name
            for p in (ROOT / "e2e").glob("*.py")
            if p.name not in self.HELPERS and not p.name.endswith("_test.py")
        )
        self.assertTrue(scenarios, "e2e/ should contain scenario scripts")
        for name in scenarios:
            with self.subTest(name):
                self.assertIn(name, readme, f"e2e/{name} is not named in e2e/README.md")


class CiRunsConnectOffline(unittest.TestCase):
    """0.6.0 (CN1.17-ci, E6.7, E7, E8, F7.1c): CI enforces net door, runs connect in a network namespace,
    builds Apple silicon only on macOS, and wires e2e, catalog, and engine-coverage workflows."""

    def test_ci_yml_runs_net_check_connect_namespace_and_apple_silicon(self):
        ci = read(".github/workflows/ci.yml")
        self.assertIn("bash scripts/check-net.sh", ci)
        self.assertIn("python3 -I scripts/check_net_test.py", ci)
        self.assertIn("ip link set lo multicast on", ci)
        self.assertIn("cargo test -p connect -- --include-ignored", ci)
        self.assertNotIn("intel-mac:", ci)
        self.assertNotIn("universal-apple-darwin", ci)

    def test_clippy_runs_on_linux_and_on_macos(self):
        # Two functions with no caller on macOS failed clippy there, unseen while CI ran it on
        # Linux only. Matched as live lines, so a commented-out step does not count.
        blocks = job_blocks("ci.yml")
        self.assertRegex(blocks["checks"], r"\n +- run: cargo clippy --workspace --all-targets -- -D warnings\n")
        self.assertRegex(blocks["build"], r"\n +if: runner\.os == 'macOS'\n +run: cargo clippy --workspace --all-targets "
                                          r"--target \$\{\{ matrix\.test-target \}\} -- -D warnings\n")

    def test_release_yml_uses_aarch64_dmg_while_keeping_stable_mac_name(self):
        rel = read(".github/workflows/release.yml")
        self.assertIn("STABLE_MAC: harnessUI-universal.dmg", rel)
        self.assertIn("aarch64-apple-darwin", rel)
        self.assertIn(r"_${v}_aarch64\.dmg$", rel)
        self.assertNotIn("darwin-x86_64", rel)
        self.assertNotIn("universal-apple-darwin", rel)

    def test_e2e_catalog_and_engine_coverage_workflows_exist_and_pin_actions(self):
        for wf in ("e2e.yml", "catalog.yml", "engine-coverage.yml"):
            text = read(f".github/workflows/{wf}")
            uses = re.findall(r"uses:\s*([^\s#]+)", text)
            self.assertTrue(uses, f"{wf} should use pinned actions")
            for ref in uses:
                self.assertRegex(
                    ref,
                    r"@[0-9a-f]{40}$",
                    f"{wf}: action {ref} must be pinned to a full 40-char commit SHA",
                )
        e2e = read(".github/workflows/e2e.yml")
        self.assertIn("python3 -I e2e/run_set.py pr", e2e)
        self.assertIn("unshare -rnm python3 -I e2e/m8_offline.py --namespace", e2e)
        self.assertIn("python -I e2e/smoke_windows.py", e2e)
        cat = read(".github/workflows/catalog.yml")
        self.assertIn("scripts/catalog_test.py --shapes-only", cat)
        cov = read(".github/workflows/engine-coverage.yml")
        self.assertIn("issues: write", cov)
        self.assertIn("actions: read", cov)
        self.assertIn("scripts/engine_coverage.py", cov)


class Release0_6_5Docs(unittest.TestCase):
    """0.6.5: relay-guide iroh pin matches Cargo.lock, terminal unconfined wording quotes the
    Settings label, SECURITY.md names each OS + Full access honestly and carries all four pinned
    Ask my folder sentences verbatim, and CHANGELOG.md carries the 0.6.5 entry."""

    def test_relay_guide_iroh_version_matches_cargo_lock(self):
        lock = read("Cargo.lock")
        m = re.search(r'\[\[package\]\]\nname = "iroh"\nversion = "([^"]+)"', lock)
        self.assertIsNotNone(m, "Cargo.lock must pin iroh")
        version = m.group(1)
        guide = read("docs/relay-guide.md")
        self.assertIn(f"`iroh` {version}", guide)
        self.assertIn(f"`iroh-relay` {version}", guide)
        self.assertIn(f"--version {version}", guide)

    def test_terminal_words_quote_the_settings_label(self):
        terminal = read("crates/tools/src/terminal.rs")
        m = re.search(r'pub const UNCONFINED_SWITCH_NAME: &str = "([^"]+)";', terminal)
        self.assertIsNotNone(m, "terminal.rs must define UNCONFINED_SWITCH_NAME")
        label = m.group(1)
        words = read("src/lib/words.ts")
        self.assertIn(f'switchLabel: "{label}"', words)
        sec = doc_section("SECURITY.md", "## Terminal confinement (0.6.5)")
        self.assertIn(label, sec)

    def test_security_terminal_section_names_each_system(self):
        sec = doc_section("SECURITY.md", "## Terminal confinement (0.6.5)")
        for required in ("Mac", "Windows", "Linux", "Full access"):
            with self.subTest(required):
                self.assertIn(required, sec)

    def test_security_library_section_pins_four_sentences(self):
        sec = " ".join(doc_section("SECURITY.md", "## Ask my folder / Library (0.6.5)").split())
        sentences = (
            "The library refuses a whole drive, the folder that holds the users' home folders, "
            "the home folder itself, and any folder that holds or sits inside the app's own "
            "folders or a key store.",
            "Word files are read in a separate process that opens at most 64 MB, stops inflating "
            "at 64 MB or 100 times the compressed size, refuses document type declarations, keeps "
            "at most 4 MB of text, uses at most 1 GB of memory and is stopped after 30 seconds.",
            "Passages from your library leave this computer only when the chat that asked uses a "
            "cloud model; the Tools panel and the approval card say so.",
            "Removing a folder, deleting a library or deleting the index removes those passages "
            "from the library's tables, its full-text index and the write-ahead log, with freed "
            "space overwritten; passages a chat already quoted stay in that chat until it is "
            "deleted, and the copy taken before the next schema upgrade keeps what the database "
            "held then.",
        )
        for sentence in sentences:
            with self.subTest(sentence[:48]):
                self.assertIn(sentence, sec)

    def test_changelog_0_6_5_exists_with_known_limits(self):
        heading = next(
            (line for line in read("CHANGELOG.md").splitlines() if line.startswith("## 0.6.5 (")),
            "",
        )
        self.assertTrue(heading, "CHANGELOG.md must carry a ## 0.6.5 (<date>) heading")
        entry = doc_section("CHANGELOG.md", heading)
        for section_name in ("### Added", "### Changed", "### Known limits"):
            self.assertIn(section_name, entry)


if __name__ == "__main__":
    unittest.main()
