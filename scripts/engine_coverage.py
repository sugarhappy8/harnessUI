#!/usr/bin/env python3
"""Compare Hugging Face GGUF chat model architectures against pinned and master llama.cpp (0.6.0, E8.2).

Developer/CI script (never runs inside the app). Standard library only.

Outputs JSON with:
  - `unknown_to_llama_cpp`: repository ids whose `general.architecture` is absent from llama.cpp master
  - `known_to_master_not_pinned`: repository ids known to llama.cpp master but not pinned in
    `catalog/llama-architectures.txt` (an engine upgrade would open these)
  - `unreadable`: repository ids with no `.gguf` file or whose architecture could not be read

With `--compare OLD.json`, exits 3 when either `unknown_to_llama_cpp` or
`known_to_master_not_pinned` grew relative to `OLD.json`, else 0.
"""
from __future__ import annotations

import argparse
import concurrent.futures
import json
import pathlib
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

import gguf_header as gh  # noqa: E402
import update_llama_archs as ula  # noqa: E402

MASTER_ARCH_URL = "https://raw.githubusercontent.com/ggml-org/llama.cpp/master/src/llama-arch.cpp"
HF_MODELS_API = (
    "https://huggingface.co/api/models?"
    "pipeline_tag=text-generation&filter=gguf&sort=downloads&direction=-1"
    "&limit=100&expand[]=gguf&expand[]=siblings"
)
UA = "harnessUI-engine-coverage/1"


def _retry_delay(exc: urllib.error.HTTPError, attempt: int) -> float:
    raw = exc.headers.get("Retry-After") if exc.headers else None
    if raw:
        try:
            return min(max(float(raw.strip()), 0.1), 60.0)
        except ValueError:
            pass
    return min(2.0 ** attempt, 30.0)


def _http_get(url: str, *, timeout: float = 30.0, opener=None, retries: int = 4) -> tuple[bytes, object]:
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    open_fn = opener.open if opener is not None else urllib.request.urlopen
    for attempt in range(retries):
        try:
            with open_fn(req, timeout=timeout) as resp:
                return resp.read(), resp.headers
        except urllib.error.HTTPError as exc:
            if exc.code in (429, 503) and attempt + 1 < retries:
                time.sleep(_retry_delay(exc, attempt))
                continue
            raise
    raise RuntimeError("unreachable")


def _next_link(headers) -> str | None:
    link = headers.get("Link") if headers else None
    if not link:
        return None
    m = re.search(r'<([^>]+)>;\s*rel="next"', link)
    return m.group(1) if m else None


def fetch_master_architectures(url: str = MASTER_ARCH_URL, *, opener=None) -> set[str]:
    body, _ = _http_get(url, timeout=60.0, opener=opener)
    return set(ula.parse_names(body.decode("utf-8", errors="replace")))


def fetch_hf_gguf_repos(limit: int = 2000, *, opener=None) -> list[dict]:
    repos: list[dict] = []
    url: str | None = HF_MODELS_API
    while url and len(repos) < limit:
        body, headers = _http_get(url, timeout=60.0, opener=opener)
        page = json.loads(body.decode("utf-8"))
        if not isinstance(page, list) or not page:
            break
        repos.extend(page)
        url = _next_link(headers)
    return repos[:limit]


def pick_smallest_gguf(siblings: list[dict] | None) -> str | None:
    """Picks the smallest non-mmproj `.gguf` filename in `siblings`, else smallest `.gguf`."""
    if not siblings:
        return None
    ggufs: list[tuple[bool, int, str]] = []
    for s in siblings:
        name = s.get("rfilename") or s.get("path") or ""
        if not isinstance(name, str) or not name.lower().endswith(".gguf"):
            continue
        is_mmproj = "mmproj" in name.lower()
        size = s.get("size")
        if not isinstance(size, int) or size <= 0:
            size = 1 << 60
        ggufs.append((is_mmproj, size, name))
    if not ggufs:
        return None
    ggufs.sort()
    return ggufs[0][2]


def _extract_listing_arch(repo: dict) -> str | None:
    gguf = repo.get("gguf")
    if isinstance(gguf, dict):
        arch = gguf.get("architecture")
        if isinstance(arch, str) and arch.strip():
            return arch.strip()
    return None


def _resolve_repo_architecture(repo: dict, *, read_header=gh.read_remote) -> tuple[str, str | None]:
    repo_id = str(repo.get("id") or repo.get("modelId") or "")
    listed = _extract_listing_arch(repo)
    if listed is not None:
        return repo_id, listed
    filename = pick_smallest_gguf(repo.get("siblings"))
    if not filename or not repo_id:
        return repo_id, None
    encoded = urllib.parse.quote(filename, safe="/")
    url = f"https://huggingface.co/{repo_id}/resolve/main/{encoded}"
    try:
        meta = read_header(url, {"general.architecture"})
        arch = meta.get("general.architecture")
        if isinstance(arch, str) and arch.strip():
            return repo_id, arch.strip()
    except Exception:
        return repo_id, None
    return repo_id, None


def evaluate_coverage(
    repos: list[dict],
    pinned: set[str],
    master: set[str],
    *,
    workers: int = 4,
    read_header=gh.read_remote,
) -> dict[str, object]:
    """Classifies `repos` into `unknown_to_llama_cpp`, `known_to_master_not_pinned`, and `unreadable`."""
    unknown: list[str] = []
    not_pinned: list[str] = []
    unreadable: list[str] = []
    by_arch: dict[str, list[str]] = {}

    def worker(repo: dict) -> tuple[str, str | None]:
        return _resolve_repo_architecture(repo, read_header=read_header)

    if workers <= 1 or len(repos) <= 1:
        resolved = [worker(r) for r in repos]
    else:
        with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
            resolved = list(pool.map(worker, repos))

    for repo_id, arch in resolved:
        if not arch:
            unreadable.append(repo_id)
        elif arch in pinned:
            continue
        elif arch in master:
            not_pinned.append(repo_id)
            by_arch.setdefault(arch, []).append(repo_id)
        else:
            unknown.append(repo_id)
            by_arch.setdefault(arch, []).append(repo_id)

    return {
        "checked": len(repos),
        "pinned_count": len(pinned),
        "master_count": len(master),
        "unknown_to_llama_cpp": unknown,
        "known_to_master_not_pinned": not_pinned,
        "unreadable": unreadable,
        "by_architecture": by_arch,
    }


def _field_count(summary: dict, key: str) -> int:
    val = summary.get(key, 0)
    if isinstance(val, list):
        return len(val)
    return int(val)


def grew_compared_to(current: dict, previous: dict) -> bool:
    """Returns True if either `unknown_to_llama_cpp` or `known_to_master_not_pinned` grew."""
    for key in ("unknown_to_llama_cpp", "known_to_master_not_pinned"):
        if _field_count(current, key) > _field_count(previous, key):
            return True
    return False


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--limit", type=int, default=2000, help="maximum Hugging Face repositories to inspect")
    ap.add_argument("--workers", type=int, default=4, help="concurrent Range-read workers")
    ap.add_argument("--out", type=pathlib.Path, help="write JSON summary to this file instead of stdout")
    ap.add_argument("--compare", type=pathlib.Path, help="previous JSON summary; exit 3 if either count grew")
    ap.add_argument("--master-arch-url", default=MASTER_ARCH_URL, help="override llama.cpp master llama-arch.cpp URL")
    args = ap.parse_args(argv)

    pinned = set(ula.names_in(ula.OUT.read_text(encoding="utf-8")))
    master = fetch_master_architectures(args.master_arch_url)
    repos = fetch_hf_gguf_repos(limit=args.limit)
    summary = evaluate_coverage(repos, pinned, master, workers=args.workers)

    rendered = json.dumps(summary, indent=2) + "\n"
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(rendered, encoding="utf-8")
    else:
        sys.stdout.write(rendered)

    if args.compare is not None and args.compare.is_file():
        previous = json.loads(args.compare.read_text(encoding="utf-8"))
        if grew_compared_to(summary, previous):
            return 3
    return 0


if __name__ == "__main__":
    sys.exit(main())
