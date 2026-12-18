#!/usr/bin/env python3
"""Generate and verify the machine-readable HarnessUI codebase index.

Scans the actual Rust workspace (`crates/`, `src-tauri/src/`), React/TypeScript
frontend (`src/`), and test suites (`e2e/`, `scripts/`) to produce:

    docs/architecture/codebase-index.json

Usage:
    python3 -I scripts/gen_codebase_index.py          # regenerate index
    python3 -I scripts/gen_codebase_index.py --check  # exit 1 if stale

Standard library only. Output is fully deterministic (sorted keys, POSIX paths).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INDEX_PATH = ROOT / "docs" / "architecture" / "codebase-index.json"

INTERNAL_CRATES = [
    "policy",
    "store",
    "runtime",
    "models",
    "mcp-host",
    "tools",
    "agent",
    "computer",
    "browser",
    "search",
    "reverse",
    "usage",
    "voice",
    "net",
    "connect",
]

CRATE_PURPOSE: dict[str, str] = {
    "policy": "Permission evaluation, path sandbox, command rules, Allow-all/Full-access policy, and coding-app rules.",
    "store": "SQLite persistence actor (WAL mode), schema migrations, backup snapshots, FTS chat search, and OS keychain secrets.",
    "runtime": "Local inference process supervision (llama-server, sd-cli), GPU/hardware probing, macOS Seatbelt spawn confinement, and audio/ASR runtime.",
    "models": "GGUF header parsing, hardware fit estimation, Hugging Face Hub client, model catalog, and Studio local model recipes.",
    "mcp-host": "External MCP server process lifecycle, stdio/HTTP transport, schema validation, prompts, and resources.",
    "tools": "Built-in agent tool servers: files, terminal, git, skills, artifacts, and library passage search.",
    "agent": "Turn loop runner, streaming OpenAI/Anthropic/Ollama/llama.cpp HTTP clients, tool-call parsing, prompt assembly, and media providers.",
    "computer": "Opt-in screen capture, coordinate grid mapping (Retina fractional points), and mouse/keyboard input automation.",
    "browser": "Opt-in CDP/Chromium browser session automation, page extraction, and profile management.",
    "search": "Built-in web search and webpage fetching/cleaning through crates/net.",
    "reverse": "Opt-in reverse-engineering toolchain integration (rea, kuna, Ghidra) for read-only binary inspection.",
    "usage": "Live GPU, VRAM, CPU, and system memory telemetry readers per OS.",
    "voice": "Audio decoding, resampling, waveform utilities, and voice-model normalization helpers.",
    "net": "Single outbound HTTP client boundary and in-memory network contact ledger (enforced by scripts/check-net.sh).",
    "connect": "My computers: SPAKE2 pairing, encrypted QUIC/TLS 1.3 tunnels (iroh), blinded mDNS, and opt-in relay transport.",
    "app": "Tauri desktop host (`src-tauri`): AppState, IPC commands, turn orchestration, downloads, Studio, Voice, Library, Projects, Backup, and window lifecycle.",
}

SUBSYSTEM_FEATURES: list[dict[str, object]] = [
    {
        "id": "chat-and-turns",
        "name": "Chat, Streaming Turns & Branching",
        "frontend": ["src/components/ChatView.tsx", "src/components/chat/ChatParts.tsx", "src/components/Composer.tsx", "src/components/composer/attachments.ts", "src/components/MessageItem.tsx", "src/components/Sidebar.tsx", "src/components/Welcome.tsx"],
        "stores": ["src/store/app.ts", "src/store/drafts.ts", "src/store/header.ts", "src/store/modelChange.ts"],
        "tauriModules": ["src-tauri/src/chat.rs", "src-tauri/src/turns.rs", "src-tauri/src/attachments.rs", "src-tauri/src/carry_over.rs", "src-tauri/src/chat_export.rs", "src-tauri/src/checkpoints.rs", "src-tauri/src/pinned.rs", "src-tauri/src/saved_prompts.rs"],
        "crates": ["agent", "store", "policy", "tools"],
        "securityBoundary": "src-tauri/src/approvals.rs",
    },
    {
        "id": "local-runtime-and-models",
        "name": "Local Models, Hugging Face Search & Inference Runtime",
        "frontend": ["src/components/ModelPicker.tsx", "src/components/ModelsDialog.tsx", "src/components/models/Browse.tsx", "src/components/models/Installed.tsx", "src/components/models/Compare.tsx", "src/components/models/Downloads.tsx", "src/components/models/RepoDetail.tsx", "src/components/ModelSettings.tsx", "src/components/RuntimeIndicator.tsx"],
        "stores": ["src/store/app.ts", "src/store/compare.ts", "src/store/downloads.ts", "src/store/modelChange.ts"],
        "tauriModules": ["src-tauri/src/models_cmd.rs", "src-tauri/src/hub.rs", "src-tauri/src/downloads.rs", "src-tauri/src/runtime_manager.rs", "src-tauri/src/load_settings.rs", "src-tauri/src/model_options.rs", "src-tauri/src/model_speed.rs", "src-tauri/src/engine_speed.rs", "src-tauri/src/offload.rs"],
        "crates": ["models", "runtime", "usage", "net", "store"],
        "securityBoundary": "crates/models/src/arch.rs",
    },
    {
        "id": "tools-approvals-and-mcp",
        "name": "Agent Tools, Approvals, Sandbox, MCP & Skills",
        "frontend": ["src/components/ToolsPanel.tsx", "src/components/ApprovalCard.tsx", "src/components/AllowAllButton.tsx", "src/components/ToolCallCard.tsx", "src/components/ToolGroup.tsx", "src/components/PermissionsSettings.tsx", "src/components/McpSettings.tsx", "src/components/SkillsSettings.tsx"],
        "stores": ["src/store/app.ts", "src/store/terminalConfinement.ts"],
        "tauriModules": ["src-tauri/src/approvals.rs", "src-tauri/src/permissions.rs", "src-tauri/src/tool_catalog.rs", "src-tauri/src/tool_select.rs", "src-tauri/src/toolset.rs", "src-tauri/src/mcp_cmd.rs", "src-tauri/src/mcp_prompts.rs", "src-tauri/src/skills_cmd.rs", "src-tauri/src/git_cmd.rs", "src-tauri/src/browser_cmd.rs", "src-tauri/src/computer_cmd.rs", "src-tauri/src/search_cmd.rs", "src-tauri/src/reverse_cmd.rs"],
        "crates": ["policy", "tools", "mcp-host", "browser", "computer", "search", "reverse", "runtime"],
        "securityBoundary": "crates/policy/src/lib.rs",
    },
    {
        "id": "workbench-and-artifacts",
        "name": "Workbench Panel, Sealed Artifacts, Tasks & Sources",
        "frontend": ["src/components/Workbench.tsx", "src/components/workbench/ArtifactsTab.tsx", "src/components/workbench/TaskTab.tsx", "src/components/workbench/SourcesTab.tsx", "src/components/workbench/ContextTab.tsx", "src/components/artifacts/ArtifactFrame.tsx"],
        "stores": ["src/store/app.ts"],
        "tauriModules": ["src-tauri/src/artifacts.rs", "src-tauri/src/task.rs", "src-tauri/src/context_cmd.rs", "src-tauri/src/webview_net.rs"],
        "crates": ["store", "tools"],
        "securityBoundary": "src-tauri/src/webview_net.rs",
    },
    {
        "id": "studio",
        "name": "Studio (Image & Video Generation)",
        "frontend": ["src/components/studio/StudioView.tsx", "src/components/studio/ModelSheet.tsx", "src/components/studio/ModelSearch.tsx", "src/components/studio/GetModels.tsx", "src/components/studio/Composer.tsx", "src/components/studio/Viewer.tsx"],
        "stores": ["src/store/studio.ts", "src/store/studioLocal.ts", "src/store/studioResults.ts", "src/store/studioRun.ts", "src/store/downloads.ts"],
        "tauriModules": ["src-tauri/src/studio/commands.rs", "src-tauri/src/studio/manager.rs", "src-tauri/src/studio/local.rs", "src-tauri/src/studio/local_cmd.rs", "src-tauri/src/studio/local_models.rs", "src-tauri/src/studio/loras.rs"],
        "crates": ["models", "runtime", "agent", "store", "net"],
        "securityBoundary": "src-tauri/src/studio/spend.rs",
    },
    {
        "id": "voice-dictate-talk",
        "name": "Voice, Dictation & Talk Mode",
        "frontend": ["src/components/voice/VoiceView.tsx", "src/components/voice/VoicePicker.tsx", "src/components/voice/GetModels.tsx", "src/components/MicButton.tsx", "src/components/ReadAloudButton.tsx", "src/components/talk/TalkPanel.tsx"],
        "stores": ["src/store/voice.ts", "src/store/dictate.ts", "src/store/readAloud.ts", "src/store/talk.ts"],
        "tauriModules": ["src-tauri/src/voice/commands.rs", "src-tauri/src/voice/engine.rs", "src-tauri/src/voice/models.rs", "src-tauri/src/voice/voices.rs", "src-tauri/src/dictate/commands.rs", "src-tauri/src/mic_permission.rs"],
        "crates": ["voice", "runtime", "models", "store"],
        "securityBoundary": "src-tauri/src/mic_permission.rs",
    },
    {
        "id": "connect",
        "name": "My Computers (LAN & Relay Encrypted Sharing)",
        "frontend": ["src/components/settings/MyComputers.tsx", "src/components/connect/PairDialog.tsx", "src/components/connect/ComputerChip.tsx", "src/components/connect/UsingBar.tsx"],
        "stores": ["src/store/connect.ts"],
        "tauriModules": ["src-tauri/src/connect/mod.rs", "src-tauri/src/connect/commands.rs"],
        "crates": ["connect", "store", "net"],
        "securityBoundary": "crates/connect/src/lib.rs",
    },
    {
        "id": "projects-and-library",
        "name": "Projects & Ask My Folder (Library)",
        "frontend": ["src/components/ProjectList.tsx", "src/components/ProjectDialog.tsx", "src/components/settings/LibrarySettings.tsx"],
        "stores": ["src/store/projects.ts"],
        "tauriModules": ["src-tauri/src/projects.rs", "src-tauri/src/library/commands.rs", "src-tauri/src/library/folders.rs", "src-tauri/src/library/libraries.rs", "src-tauri/src/library/open.rs"],
        "crates": ["store", "tools"],
        "securityBoundary": "crates/policy/src/lib.rs",
    },
    {
        "id": "settings-backup-and-network",
        "name": "Settings, Backup/Restore, Network Log & Updates",
        "frontend": ["src/components/SettingsDialog.tsx", "src/components/BackupRestore.tsx", "src/components/NetworkContacts.tsx", "src/components/UpdateBox.tsx", "src/components/settings/Endpoints.tsx"],
        "stores": ["src/store/app.ts"],
        "tauriModules": ["src-tauri/src/settings.rs", "src-tauri/src/providers.rs", "src-tauri/src/backup/write.rs", "src-tauri/src/backup/restore.rs", "src-tauri/src/daily_copy.rs", "src-tauri/src/updates.rs", "src-tauri/src/diagnostics.rs", "src-tauri/src/commands.rs"],
        "crates": ["store", "net"],
        "securityBoundary": "crates/net/src/lib.rs",
    },
]


def rel_posix(path: Path, root: Path = ROOT) -> str:
    return path.relative_to(root).as_posix()


def is_rust_test_file(path: Path) -> bool:
    return (
        "tests" in path.parts
        or path.name == "tests.rs"
        or path.name.endswith("_tests.rs")
        or path.name.endswith("_test.rs")
    )


_RUST_TOKEN_RE = re.compile(
    r"//[^\n]*"
    r"|/\*"
    r'|(?<![A-Za-z0-9_])[bc]?r(#*)"'
    r"|(?<![A-Za-z0-9_])b?'(?:\\[^'\n]+|[^'\\\n])'"
    r'|(?<![A-Za-z0-9_])[bc]?"(?:[^"\\]|\\[\s\S])*"'
)
_NON_NEWLINE_RE = re.compile(r"[^\n]")


def _blank_preserving_newlines(segment: str) -> str:
    return _NON_NEWLINE_RE.sub(" ", segment)


def mask_rust_non_code(src: str) -> str:
    """Replace Rust comments and string/char literal interiors with spaces, preserving newlines."""
    parts: list[str] = []
    pos = 0
    n = len(src)
    while pos < n:
        m = _RUST_TOKEN_RE.search(src, pos)
        if not m:
            parts.append(src[pos:])
            break
        start, end = m.span()
        if start > pos:
            parts.append(src[pos:start])
        tok = m.group(0)
        if tok == "/*":
            depth = 1
            j = end
            while j < n and depth > 0:
                if src[j] == "/" and j + 1 < n and src[j + 1] == "*":
                    depth += 1
                    j += 2
                elif src[j] == "*" and j + 1 < n and src[j + 1] == "/":
                    depth -= 1
                    j += 2
                else:
                    j += 1
            parts.append(_blank_preserving_newlines(src[start:j]))
            pos = j
        elif m.group(1) is not None:
            close = '"' + m.group(1)
            end_idx = src.find(close, end)
            j = n if end_idx == -1 else end_idx + len(close)
            parts.append(_blank_preserving_newlines(src[start:j]))
            pos = j
        else:
            parts.append(_blank_preserving_newlines(tok))
            pos = end
    return "".join(parts)


CFG_TEST_ATTR_RE = re.compile(
    r"#\[\s*cfg\s*\(\s*(?:test|all\s*\([^)]*\btest\b[^)]*\))\s*\)\s*\]"
)


_BALANCED_RE: dict[tuple[str, str], re.Pattern[str]] = {
    ("{", "}"): re.compile(r"[{}]"),
    ("[", "]"): re.compile(r"[\[\]]"),
}


def _skip_balanced(src: str, start: int, open_ch: str, close_ch: str) -> int:
    """Given src[start] == open_ch, return index right after the matching close_ch."""
    pat = _BALANCED_RE.get((open_ch, close_ch)) or re.compile(f"[{re.escape(open_ch)}{re.escape(close_ch)}]")
    depth = 0
    for m in pat.finditer(src, start):
        if m.group(0) == open_ch:
            depth += 1
        else:
            depth -= 1
            if depth == 0:
                return m.end()
    return len(src)


def cfg_test_spans(masked: str) -> list[tuple[int, int]]:
    """Return (start, end) char spans of every #[cfg(test)] / #[cfg(all(test, ...))] item."""
    spans: list[tuple[int, int]] = []
    n = len(masked)
    cursor = 0
    while cursor < n:
        m = CFG_TEST_ATTR_RE.search(masked, cursor)
        if not m:
            break
        item_start = m.start()
        i = m.end()

        # Skip any stacked attributes attached to the same test-only item.
        while i < n:
            while i < n and masked[i].isspace():
                i += 1
            if i + 1 < n and masked[i] == "#" and masked[i + 1] == "[":
                i = _skip_balanced(masked, i + 1, "[", "]")
                continue
            break

        # Walk to the end of the single annotated item (statement, decl, block, field, or variant).
        paren_depth = 0
        bracket_depth = 0
        saw_eq = False
        while i < n:
            ch = masked[i]
            if ch == "(":
                paren_depth += 1
            elif ch == ")":
                paren_depth = max(0, paren_depth - 1)
            elif ch == "[":
                bracket_depth += 1
            elif ch == "]":
                bracket_depth = max(0, bracket_depth - 1)
            elif paren_depth == 0 and bracket_depth == 0:
                if ch == ";":
                    i += 1
                    break
                if ch == ",":
                    i += 1
                    break
                if ch == "}":
                    # Reached end of enclosing struct/enum/block without trailing comma.
                    break
                if ch == "=":
                    saw_eq = True
                elif ch == "{":
                    i = _skip_balanced(masked, i, "{", "}")
                    if not saw_eq:
                        break
                    continue
            i += 1

        spans.append((item_start, i))
        cursor = i
    return spans


def strip_cfg_test_items(src: str) -> str:
    """Mask Rust comments, strings, and #[cfg(test)] items while preserving line numbers."""
    masked = mask_rust_non_code(src)
    spans = cfg_test_spans(masked)
    if not spans:
        return masked
    parts: list[str] = []
    prev = 0
    for start, end in spans:
        if start > prev:
            parts.append(masked[prev:start])
        parts.append(_blank_preserving_newlines(masked[start:end]))
        prev = end
    if prev < len(masked):
        parts.append(masked[prev:])
    return "".join(parts)


def extract_registered_handlers(lib_text: str) -> list[str]:
    """Extract every handler path inside tauri::generate_handler![...] in lib.rs."""
    clean = strip_cfg_test_items(lib_text)
    entries: list[str] = []
    for m in re.finditer(r"tauri::generate_handler!\s*\[", clean):
        open_idx = m.end() - 1
        close_end = _skip_balanced(clean, open_idx, "[", "]")
        body = clean[open_idx + 1 : close_end - 1]
        # Strip any #[...] attributes (e.g. #[cfg(...)]) attached to individual entries.
        out: list[str] = []
        i = 0
        nb = len(body)
        while i < nb:
            if body[i] == "#" and i + 1 < nb and body[i + 1] == "[":
                i = _skip_balanced(body, i + 1, "[", "]")
                continue
            out.append(body[i])
            i += 1
        for part in "".join(out).split(","):
            token = re.sub(r"\s+", "", part)
            if token:
                entries.append(token)
    return entries


def split_rust_lines(path: Path) -> tuple[int, int]:
    """Return (production_lines, test_lines) for a Rust source file."""
    text = path.read_text(encoding="utf-8", errors="ignore")
    total = len(text.splitlines())
    if is_rust_test_file(path):
        return (0, total)
    if "cfg(" not in text:
        return (total, 0)
    masked = mask_rust_non_code(text)
    spans = cfg_test_spans(masked)
    if not spans:
        return (total, 0)
    test_line_indices: set[int] = set()
    line_at_prev = 0
    prev_pos = 0
    for start, end in spans:
        line_start = line_at_prev + masked.count("\n", prev_pos, start)
        line_end = line_start + masked.count("\n", start, end)
        test_line_indices.update(range(line_start, line_end + 1))
        line_at_prev = line_end
        prev_pos = end
    test_lines = min(len(test_line_indices), total)
    return (total - test_lines, test_lines)


def parse_crate_deps(cargo_toml: Path) -> list[str]:
    text = cargo_toml.read_text(encoding="utf-8")
    # Only scan [dependencies] and target.*.dependencies (stop before [dev-dependencies] / [build-dependencies])
    deps: set[str] = set()
    in_deps = False
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("["):
            in_deps = line == "[dependencies]" or (
                line.startswith("[target.") and line.endswith(".dependencies]")
            )
            continue
        if not in_deps or not line or line.startswith("#"):
            continue
        m = re.match(r"^([a-zA-Z0-9_-]+)\s*=", line)
        if m and m.group(1) in INTERNAL_CRATES:
            deps.add(m.group(1))
    return sorted(deps)


def collect_crates() -> list[dict[str, object]]:
    out = []
    crate_dirs = sorted((ROOT / "crates").iterdir()) + [ROOT / "src-tauri"]
    for cdir in crate_dirs:
        toml = cdir / "Cargo.toml"
        if not toml.is_file():
            continue
        name = "app" if cdir.name == "src-tauri" else cdir.name
        src_dir = cdir / "src"
        rs_files = sorted(src_dir.rglob("*.rs")) if src_dir.is_dir() else []
        prod_total = 0
        test_total = 0
        modules: list[dict[str, object]] = []
        for f in rs_files:
            p, t = split_rust_lines(f)
            prod_total += p
            test_total += t
            if f.parent == src_dir and f.name != "main.rs":
                modules.append({"path": rel_posix(f), "prodLines": p, "testLines": t})
        int_tests = sorted(rel_posix(f) for f in (cdir / "tests").rglob("*.rs")) if (cdir / "tests").is_dir() else []
        out.append(
            {
                "name": name,
                "path": rel_posix(cdir),
                "purpose": CRATE_PURPOSE.get(name, ""),
                "internalDeps": parse_crate_deps(toml),
                "fileCount": len(rs_files),
                "prodLines": prod_total,
                "testLines": test_total,
                "topModules": modules,
                "integrationTests": int_tests,
            }
        )
    return out


def collect_tauri_commands(root: Path = ROOT) -> list[dict[str, object]]:
    lib_path = root / "src-tauri" / "src" / "lib.rs"
    registered_paths = extract_registered_handlers(lib_path.read_text(encoding="utf-8")) if lib_path.is_file() else []
    registered = {entry.split("::")[-1] for entry in registered_paths}

    commands: list[dict[str, object]] = []
    cmd_re = re.compile(r"#\[\s*tauri::command(?:\s*\([^)]*\))?\s*\]")
    fn_re = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([a-zA-Z0-9_]+)\s*[(<]")
    src_root = root / "src-tauri" / "src"
    for rs in sorted(src_root.rglob("*.rs")):
        if is_rust_test_file(rs):
            continue
        rel = rel_posix(rs, root)
        clean = strip_cfg_test_items(rs.read_text(encoding="utf-8", errors="ignore"))
        lines = clean.splitlines()
        for i, line in enumerate(lines):
            if cmd_re.search(line):
                for j in range(i, min(i + 16, len(lines))):
                    m = fn_re.match(lines[j])
                    if m:
                        name = m.group(1)
                        subsystem = rel.removeprefix("src-tauri/src/").split("/")[0].removesuffix(".rs")
                        commands.append(
                            {
                                "name": name,
                                "file": rel,
                                "line": j + 1,
                                "subsystem": subsystem,
                                "registered": name in registered,
                            }
                        )
                        break
    commands.sort(key=lambda c: (str(c["subsystem"]), str(c["name"]), str(c["file"])))
    return commands


def collect_frontend() -> dict[str, object]:
    src = ROOT / "src"
    stores: list[dict[str, object]] = []
    for f in sorted((src / "store").glob("*.ts")):
        if f.name.endswith(".test.ts"):
            continue
        text = f.read_text(encoding="utf-8", errors="ignore")
        exports = sorted(set(re.findall(r"^export\s+(?:const|function)\s+([a-zA-Z0-9_]+)", text, re.MULTILINE)))
        stores.append({"path": rel_posix(f), "lines": len(text.splitlines()), "exports": exports})

    ipc_bindings: list[dict[str, object]] = []
    invoke_re = re.compile(r"""invoke(?:<[^>]*>)?\(\s*["']([a-zA-Z0-9_]+)["']""")
    for f in sorted(src.rglob("*.ts*")):
        if ".test." in f.name or "testing" in f.parts:
            continue
        text = f.read_text(encoding="utf-8", errors="ignore")
        cmds = sorted(set(invoke_re.findall(text)))
        if cmds:
            ipc_bindings.append({"file": rel_posix(f), "commands": cmds})

    components: list[dict[str, object]] = []
    comp_re = re.compile(r"^export\s+(?:default\s+)?(?:function|const)\s+([A-Z][a-zA-Z0-9_]*)", re.MULTILINE)
    for f in sorted(src.rglob("*.tsx")):
        if ".test." in f.name or "testing" in f.parts:
            continue
        text = f.read_text(encoding="utf-8", errors="ignore")
        names = sorted(set(comp_re.findall(text)))
        rel = rel_posix(f)
        parts = rel.removeprefix("src/").split("/")
        domain = parts[1] if len(parts) >= 3 and parts[0] == "components" else parts[0]
        components.append({"path": rel, "domain": domain, "lines": len(text.splitlines()), "components": names})

    lib_modules: list[dict[str, object]] = []
    for f in sorted((src / "lib").rglob("*.ts")):
        if ".test." in f.name or "testing" in f.parts:
            continue
        lines = len(f.read_text(encoding="utf-8", errors="ignore").splitlines())
        lib_modules.append({"path": rel_posix(f), "lines": lines})

    return {
        "stores": stores,
        "ipcBindings": ipc_bindings,
        "components": components,
        "libModules": lib_modules,
    }


def collect_tests() -> dict[str, object]:
    return {
        "frontendUnitCount": len(list((ROOT / "src").rglob("*.test.ts*"))),
        "rustIntegrationTests": sorted(
            rel_posix(f)
            for base in (ROOT / "crates", ROOT / "src-tauri")
            for f in base.rglob("tests/*.rs")
        ),
        "e2eSuites": sorted(rel_posix(f) for f in (ROOT / "e2e").glob("*.py") if not f.name.endswith("_test.py")),
        "scriptUnitTests": sorted(rel_posix(f) for f in (ROOT / "scripts").glob("*_test.py")),
    }


def collect_oversized_advisory() -> list[dict[str, object]]:
    advisories: list[dict[str, object]] = []
    for base in (ROOT / "crates", ROOT / "src-tauri" / "src"):
        for f in sorted(base.rglob("*.rs")):
            prod, test = split_rust_lines(f)
            if prod > 1000:
                advisories.append(
                    {
                        "path": rel_posix(f),
                        "language": "rust",
                        "prodLines": prod,
                        "testLines": test,
                        "tier": "over_2000" if prod > 2000 else "over_1000",
                    }
                )
    for f in sorted((ROOT / "src").rglob("*.ts*")):
        if ".test." in f.name or "fixtures" in f.parts or "testing" in f.parts:
            continue
        lines = len(f.read_text(encoding="utf-8", errors="ignore").splitlines())
        if lines > 1000:
            advisories.append(
                {
                    "path": rel_posix(f),
                    "language": "typescript",
                    "prodLines": lines,
                    "testLines": 0,
                    "tier": "over_2000" if lines > 2000 else "over_1000",
                }
            )
    advisories.sort(key=lambda x: (-int(x["prodLines"]), str(x["path"])))
    return advisories


def build_index() -> dict[str, object]:
    pkg = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))
    crates = collect_crates()
    commands = collect_tauri_commands()
    frontend = collect_frontend()
    tests = collect_tests()
    advisory = collect_oversized_advisory()
    return {
        "schemaVersion": 1,
        "appVersion": pkg["version"],
        "generatedBy": "python3 -I scripts/gen_codebase_index.py",
        "summary": {
            "crateCount": len(crates),
            "tauriCommandCount": len(commands),
            "registeredTauriCommandCount": sum(1 for c in commands if c["registered"]),
            "storeCount": len(frontend["stores"]),
            "componentFileCount": len(frontend["components"]),
            "frontendTestFiles": tests["frontendUnitCount"],
            "oversizedOver1000": len(advisory),
            "oversizedOver2000": sum(1 for a in advisory if a["tier"] == "over_2000"),
        },
        "crates": crates,
        "features": SUBSYSTEM_FEATURES,
        "tauriCommands": commands,
        "frontend": frontend,
        "tests": tests,
        "oversizedAdvisory": advisory,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Exit non-zero if codebase-index.json is stale.")
    args = parser.parse_args(argv)

    rendered = json.dumps(build_index(), indent=2, ensure_ascii=False) + "\n"
    if args.check:
        if not INDEX_PATH.is_file():
            print(f"Missing {rel_posix(INDEX_PATH)}. Run: python3 -I scripts/gen_codebase_index.py", file=sys.stderr)
            return 1
        current = INDEX_PATH.read_text(encoding="utf-8")
        if current != rendered:
            print(
                f"Stale {rel_posix(INDEX_PATH)}. Regenerate with: python3 -I scripts/gen_codebase_index.py",
                file=sys.stderr,
            )
            return 1
        print(f"OK: {rel_posix(INDEX_PATH)} is up to date.")
        return 0

    INDEX_PATH.parent.mkdir(parents=True, exist_ok=True)
    INDEX_PATH.write_text(rendered, encoding="utf-8")
    print(f"Wrote {rel_posix(INDEX_PATH)} ({len(rendered):,} bytes).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
