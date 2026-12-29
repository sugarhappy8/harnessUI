#!/usr/bin/env python3
"""Automated documentation integrity and architectural boundary validator.

Checks (blocking — exit 1 on failure):
  1. Broken relative Markdown links across NAVIGATING_CODE.md, AGENTS.md,
     subsystem AGENTS.md files, and docs/architecture/*.md.
  2. Deleted or moved repository file references inside backticks in those docs.
  3. Invalid feature-map entries in docs/architecture/codebase-index.json.
  4. Stale docs/architecture/codebase-index.json (must match gen_codebase_index.py).
  5. Rust crate dependency graph:
     - Zero circular runtime dependencies.
     - Leaf crates (net, policy, store, usage, voice, connect) have zero internal deps.
     - Layer-1 crates (models, runtime, search) depend only on Layer-0 leaf crates.
     - No crate under crates/ depends on `app` (`src-tauri`).
     - Only `crates/store` depends directly on `rusqlite`.
  6. Frontend architectural boundaries:
     - Zero circular static imports within `src/lib/` and `src/store/`.
     - `src/components/ui/` does not import `src/store/` or `src/lib/ipc`.
     - `src/lib/types/` does not import `src/store/`, `src/components/`, or `src/lib/ipc`.

Advisory (non-blocking — printed as warnings only):
  - Production source files exceeding 1,000 or 2,000 non-test lines.

Usage:
    python3 -I scripts/check_architecture.py
    python3 -I scripts/check_architecture.py --quiet-advisories

Standard library only.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import gen_codebase_index as indexer  # noqa: E402

ARCH_DOCS = [
    "NAVIGATING_CODE.md",
    "AGENTS.md",
    "src-tauri/AGENTS.md",
    "crates/AGENTS.md",
    "src/AGENTS.md",
    "docs/architecture/ARCHITECTURE.md",
    "docs/architecture/FEATURE_MAP.md",
    "docs/architecture/DEPENDENCIES.md",
    "docs/architecture/DATA_FLOW.md",
    "docs/architecture/SECURITY.md",
    "docs/architecture/TESTING.md",
    "docs/architecture/CONVENTIONS.md",
    "docs/architecture/UI_MAP.md",
    "docs/architecture/IPC_MAP.md",
    "docs/architecture/DATABASE_SCHEMA.md",
    "docs/architecture/EXTENSION_GUIDE.md",
]

LEAF_CRATES = {"net", "policy", "store", "usage", "voice", "connect"}
LAYER1_CRATES = {"models", "runtime", "search"}
KNOWN_PREFIXES = ("src/", "src-tauri/", "crates/", "docs/", "scripts/", "e2e/", ".github/")

LINK_RE = re.compile(r"\[[^\]]+\]\(([^)]+)\)")
CODE_SPAN_RE = re.compile(r"`([^`\n]+)`")
TS_IMPORT_RE = re.compile(
    r"""(?m)^\s*(?:import|export)\s+(?:type\s+)?(?:[\s\S]*?\s+from\s+)?["'](\.[^"']+)["']"""
)


def expand_brace_path(raw: str) -> list[str]:
    """Expand simple single-level brace globs like `src/store/{a,b}.ts`."""
    m = re.search(r"\{([^{}]+)\}", raw)
    if not m:
        return [raw]
    prefix = raw[: m.start()]
    suffix = raw[m.end() :]
    out: list[str] = []
    for part in m.group(1).split(","):
        out.extend(expand_brace_path(prefix + part.strip() + suffix))
    return out


def check_markdown_docs(root: Path = ROOT) -> list[str]:
    errors: list[str] = []
    for rel in ARCH_DOCS:
        doc_path = root / rel
        if not doc_path.is_file():
            errors.append(f"Missing required architecture doc: {rel}")
            continue
        text = doc_path.read_text(encoding="utf-8")
        # Strip fenced code blocks so example snippets are not treated as links/paths
        stripped = re.sub(r"```[\s\S]*?```", "", text)

        # 1. Markdown links
        for match in LINK_RE.finditer(stripped):
            target = match.group(1).strip()
            if (
                not target
                or target.startswith(("http://", "https://", "mailto:", "#"))
            ):
                continue
            file_part = target.split("#", 1)[0]
            if not file_part:
                continue
            resolved = (doc_path.parent / file_part).resolve()
            if not resolved.exists():
                errors.append(f"Broken link in {rel}: ({target}) -> {resolved}")

        # 2. Explicit repository file paths inside inline code spans
        for match in CODE_SPAN_RE.finditer(stripped):
            token = match.group(1).strip()
            if any(ch in token for ch in (" ", "*", "<", ">", "(", ")", ":")):
                continue
            if not token.startswith(KNOWN_PREFIXES):
                continue
            if token.endswith("/"):
                if not (root / token).is_dir():
                    errors.append(f"Missing directory referenced in {rel}: `{token}`")
                continue
            for expanded in expand_brace_path(token):
                if not (root / expanded).exists():
                    errors.append(f"Missing file referenced in {rel}: `{expanded}` (from `{token}`)")
    return errors


def check_index_and_features(root: Path = ROOT) -> list[str]:
    errors: list[str] = []
    idx_path = root / "docs" / "architecture" / "codebase-index.json"
    if not idx_path.is_file():
        return [f"Missing generated index: {idx_path.relative_to(root)} (run `python3 -I scripts/gen_codebase_index.py`)"]

    try:
        current = json.loads(idx_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        return [f"Invalid JSON in codebase-index.json: {exc}"]

    if root == ROOT:
        expected = indexer.build_index()
        if current != expected:
            errors.append(
                "docs/architecture/codebase-index.json is stale — regenerate with `python3 -I scripts/gen_codebase_index.py`"
            )

    lib_rs = root / "src-tauri" / "src" / "lib.rs"
    if lib_rs.is_file():
        registered_handlers = indexer.extract_registered_handlers(lib_rs.read_text(encoding="utf-8"))
        registered_names = {entry.split("::")[-1] for entry in registered_handlers}
        indexed_cmds = {c["name"]: c for c in current.get("tauriCommands", [])}
        missing = sorted(registered_names - set(indexed_cmds))
        if missing:
            errors.append(
                f"IPC index is missing {len(missing)} registered Tauri command(s) from src-tauri/src/lib.rs: "
                + ", ".join(missing[:10])
                + ("..." if len(missing) > 10 else "")
            )
        wrongly_unregistered = sorted(
            name for name in registered_names if name in indexed_cmds and not indexed_cmds[name].get("registered")
        )
        if wrongly_unregistered:
            errors.append(
                f"IPC index marks {len(wrongly_unregistered)} registered Tauri command(s) as unregistered: "
                + ", ".join(wrongly_unregistered[:10])
                + ("..." if len(wrongly_unregistered) > 10 else "")
            )

    crate_names = {c["name"] for c in current.get("crates", [])}
    for feat in current.get("features", []):
        fid = feat.get("id", "<unknown>")
        for key in ("frontend", "stores", "tauriModules"):
            for rel in feat.get(key, []):
                if not (root / rel).exists():
                    errors.append(f"Feature `{fid}` references missing {key} path: {rel}")
        sec = feat.get("securityBoundary")
        if sec and not (root / sec).exists():
            errors.append(f"Feature `{fid}` references missing securityBoundary: {sec}")
        for cname in feat.get("crates", []):
            if cname not in crate_names:
                errors.append(f"Feature `{fid}` references unknown crate: {cname}")
    return errors


def find_cycles(graph: dict[str, list[str]]) -> list[list[str]]:
    """For every import that is part of a cycle, the shortest cycle through it (each cycle once,
    starting at its first name). A depth-first search's back edges are not enough: they miss a
    new cycle that runs through an already visited one, such as an allow-listed one."""
    cycles: set[tuple[str, ...]] = set()
    for src in sorted(graph):
        for first in sorted(set(graph[src])):
            if first not in graph:
                continue
            # Breadth-first from the imported module back to the importing one.
            came_from: dict[str, str | None] = {first: None}
            queue = [first]
            for node in queue:
                if node == src:
                    break
                for nxt in sorted(graph[node]):
                    if nxt in graph and nxt not in came_from:
                        came_from[nxt] = node
                        queue.append(nxt)
            if src not in came_from:
                continue
            path: list[str] = []
            step: str | None = src
            while step is not None:
                path.append(step)
                step = came_from[step]
            path.reverse()
            start = path.index(min(path))
            cycles.add(tuple(path[start:] + path[:start]))
    return [[*cyc, cyc[0]] for cyc in sorted(cycles)]


def check_rust_crate_boundaries(root: Path = ROOT) -> list[str]:
    errors: list[str] = []
    root_toml = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    ws_deps = root_toml.get("workspace", {}).get("dependencies", {})
    internal_crates = {k for k, v in ws_deps.items() if isinstance(v, dict) and "path" in v}

    graph: dict[str, list[str]] = {}
    cargo_files = sorted((root / "crates").glob("*/Cargo.toml")) + [root / "src-tauri" / "Cargo.toml"]
    for toml_path in cargo_files:
        if not toml_path.is_file():
            continue
        data = tomllib.loads(toml_path.read_text(encoding="utf-8"))
        name = data["package"]["name"]
        deps = set(data.get("dependencies", {}).keys())
        for target_cfg in data.get("target", {}).values():
            if isinstance(target_cfg, dict):
                deps.update(target_cfg.get("dependencies", {}).keys())

        internal = sorted(d for d in deps if d in internal_crates or d == "app")
        graph[name] = internal

        if name != "app" and "app" in internal:
            errors.append(f"Crate `{name}` must not depend on `app` (`src-tauri`)")
        if name in LEAF_CRATES and internal:
            errors.append(f"Leaf crate `{name}` must have zero internal runtime deps, found: {internal}")
        if name in LAYER1_CRATES:
            bad = [d for d in internal if d not in LEAF_CRATES]
            if bad:
                errors.append(f"Layer-1 crate `{name}` may only depend on leaf crates, found: {bad}")
        if name != "store" and "rusqlite" in deps:
            errors.append(f"Crate `{name}` depends directly on `rusqlite`; SQLite access belongs solely in `crates/store`")

    for cyc in find_cycles(graph):
        errors.append("Circular Rust crate dependency detected: " + " -> ".join(cyc))
    return errors


def resolve_ts_import(src_file: Path, spec: str, root: Path) -> str | None:
    base = (src_file.parent / spec).resolve()
    candidates = [
        base,
        base.with_suffix(".ts"),
        base.with_suffix(".tsx"),
        base / "index.ts",
        base / "index.tsx",
    ]
    for cand in candidates:
        if cand.is_file():
            try:
                return cand.relative_to(root).as_posix()
            except ValueError:
                return None
    return None


TS_RUNTIME_IMPORT_RE = re.compile(
    r"""(?m)^\s*(?:import|export)\s+(?!type\b)(?:[\s\S]*?\s+from\s+)?["'](\.[^"']+)["']"""
)

# Pre-existing Zustand slice co-imports tracked as technical debt; no new cycles are allowed.
ALLOWED_LEGACY_STORE_CYCLES = {
    ("src/store/app.ts", "src/store/modelChange.ts"),
    ("src/store/studio.ts", "src/store/studioResults.ts"),
    ("src/store/studio.ts", "src/store/studioResults.ts", "src/store/studioRun.ts"),
    ("src/store/studio.ts", "src/store/studioRun.ts"),
}


def check_frontend_boundaries(root: Path = ROOT) -> list[str]:
    errors: list[str] = []
    src_root = root / "src"
    if not src_root.is_dir():
        return errors

    # 1. Circular runtime imports in src/lib/ (zero allowed) and src/store/ (zero new allowed)
    graph: dict[str, list[str]] = {}
    for sub in ("lib", "store"):
        sub_dir = src_root / sub
        if not sub_dir.is_dir():
            continue
        for f in sorted(sub_dir.rglob("*.ts*")):
            if f.name.endswith((".test.ts", ".test.tsx")):
                continue
            rel = f.relative_to(root).as_posix()
            text = f.read_text(encoding="utf-8", errors="ignore")
            edges: list[str] = []
            for m in TS_RUNTIME_IMPORT_RE.finditer(text):
                target = resolve_ts_import(f, m.group(1), root)
                if target:
                    edges.append(target)
            graph[rel] = sorted(set(edges))

    for cyc in find_cycles(graph):
        nodes = tuple(sorted(set(cyc[:-1])))
        if nodes in ALLOWED_LEGACY_STORE_CYCLES:
            continue
        errors.append("Circular TypeScript import detected: " + " -> ".join(cyc))

    # 2. src/components/ui/ purity (no store or ipc imports)
    ui_dir = src_root / "components" / "ui"
    if ui_dir.is_dir():
        for f in sorted(ui_dir.rglob("*.ts*")):
            if f.name.endswith((".test.ts", ".test.tsx")):
                continue
            rel = f.relative_to(root).as_posix()
            text = f.read_text(encoding="utf-8", errors="ignore")
            for m in TS_IMPORT_RE.finditer(text):
                target = resolve_ts_import(f, m.group(1), root)
                if target and (target.startswith("src/store/") or target == "src/lib/ipc.ts"):
                    errors.append(f"UI primitive `{rel}` must not import `{target}`")

    # 3. src/lib/types/ purity (no store, ipc, or non-types component imports)
    types_dir = src_root / "lib" / "types"
    if types_dir.is_dir():
        for f in sorted(types_dir.rglob("*.ts")):
            rel = f.relative_to(root).as_posix()
            text = f.read_text(encoding="utf-8", errors="ignore")
            for m in TS_IMPORT_RE.finditer(text):
                target = resolve_ts_import(f, m.group(1), root)
                if target and (
                    target.startswith("src/store/")
                    or target == "src/lib/ipc.ts"
                    or (target.startswith("src/components/") and not target.endswith("/types.ts"))
                ):
                    errors.append(f"Type module `{rel}` must not import `{target}`")

    return errors


def collect_size_advisories(root: Path = ROOT) -> tuple[list[tuple[int, str]], list[tuple[int, str]]]:
    """Return advisory lists of (prod_lines, path) for files >2000 and 1001..2000 lines."""
    over_2000: list[tuple[int, str]] = []
    over_1000: list[tuple[int, str]] = []

    for base in (root / "crates", root / "src-tauri" / "src"):
        if not base.is_dir():
            continue
        for f in sorted(base.rglob("*.rs")):
            prod, _ = indexer.split_rust_lines(f)
            rel = f.relative_to(root).as_posix()
            if prod > 2000:
                over_2000.append((prod, rel))
            elif prod > 1000:
                over_1000.append((prod, rel))

    src_dir = root / "src"
    if src_dir.is_dir():
        for f in sorted(src_dir.rglob("*.ts*")):
            if f.name.endswith((".test.ts", ".test.tsx")):
                continue
            lines = len(f.read_text(encoding="utf-8", errors="ignore").splitlines())
            rel = f.relative_to(root).as_posix()
            if lines > 2000:
                over_2000.append((lines, rel))
            elif lines > 1000:
                over_1000.append((lines, rel))

    over_2000.sort(reverse=True)
    over_1000.sort(reverse=True)
    return over_2000, over_1000


def main() -> int:
    parser = argparse.ArgumentParser(description="Validate HarnessUI docs and architectural boundaries.")
    parser.add_argument("--quiet-advisories", action="store_true", help="Suppress non-blocking file-size advisories.")
    args = parser.parse_args()

    errors: list[str] = []
    errors.extend(check_markdown_docs())
    errors.extend(check_index_and_features())
    errors.extend(check_rust_crate_boundaries())
    errors.extend(check_frontend_boundaries())

    over_2000, over_1000 = collect_size_advisories()
    if not args.quiet_advisories:
        print(f"Advisory file-size summary: {len(over_2000)} files >2000 prod lines, {len(over_1000)} files 1001..2000 prod lines (non-blocking).")
        for ln, rel in over_2000:
            print(f"  [advisory >2000] {ln:5d}  {rel}")

    if errors:
        print(f"\nArchitecture validation FAILED ({len(errors)} issue(s)):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print("Architecture validation OK: docs links, file refs, codebase index, crate DAG, and frontend boundaries verified.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
