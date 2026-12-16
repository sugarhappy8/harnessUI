#!/usr/bin/env python3
"""Run a named set of end-to-end scenarios against the real app (0.6.0, E7.1a).

Starts the Vite dev server (`npm run dev`), waits for http://127.0.0.1:1420/,
runs each scenario in the set under the current display with APP_BIN, TEST_GGUF,
APP_DEV_LLAMA_DIR and per-scenario E2E_OUT passed through, stops the dev server,
prints one line per scenario, and exits non-zero if any scenario failed.

Usage (from repo root):
    xvfb-run -a python3 -I e2e/run_set.py pr
"""
from __future__ import annotations

import argparse
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT_E2E_DIR = ROOT / "e2e"
DEV_URL = "http://localhost:1420/"
DEV_URLS = ("http://localhost:1420/", "http://127.0.0.1:1420/")

SETS: dict[str, tuple[str, ...]] = {
    "pr": (
        "scripted_agent.py",
        "m1_chat.py",
        "m8_offline.py",
    ),
}

PASSTHROUGH_VARS = ("APP_BIN", "TEST_GGUF", "APP_DEV_LLAMA_DIR")


def wait_for_url(url: str | tuple[str, ...], timeout: float = 60.0) -> bool:
    """Polls `url` (or candidate URLs) bypassing any proxy until one answers HTTP < 500."""
    urls = (url,) if isinstance(url, str) else tuple(url)
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        for candidate in urls:
            try:
                with opener.open(candidate, timeout=2.0) as resp:
                    if resp.status < 500:
                        return True
            except urllib.error.HTTPError as exc:
                if exc.code < 500:
                    return True
            except Exception:
                pass
        time.sleep(0.5)
    return False


def start_dev_server(root: pathlib.Path, log_path: pathlib.Path) -> tuple[subprocess.Popen, object]:
    """Starts `npm run dev` with stdout/stderr redirected to `log_path`."""
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log_fh = log_path.open("w", encoding="utf-8")
    npm_cmd = "npm.cmd" if sys.platform.startswith("win") else "npm"
    proc = subprocess.Popen(
        [npm_cmd, "run", "dev"],
        cwd=str(root),
        stdout=log_fh,
        stderr=subprocess.STDOUT,
    )
    return proc, log_fh


def stop_process(proc: subprocess.Popen | None) -> None:
    if proc is None:
        return
    try:
        proc.terminate()
        proc.wait(timeout=10)
    except Exception:
        try:
            proc.kill()
            proc.wait(timeout=5)
        except Exception:
            pass


def run_set(
    set_name: str,
    *,
    e2e_dir: pathlib.Path = DEFAULT_E2E_DIR,
    root: pathlib.Path = ROOT,
    out_dir: pathlib.Path | None = None,
    env: dict[str, str] | None = None,
    start_dev: bool = True,
    dev_timeout: float = 60.0,
) -> tuple[int, list[tuple[str, int, float]]]:
    """Runs every scenario in `set_name`, returning `(exit_code, [(script, rc, seconds), ...])`."""
    if set_name not in SETS:
        known = ", ".join(sorted(SETS))
        print(f"Unknown scenario set {set_name!r}. Known sets: {known}", file=sys.stderr)
        return 2, []

    base_env = dict(os.environ if env is None else env)
    if out_dir is None:
        raw_out = base_env.get("E2E_OUT", "").strip()
        out_dir = pathlib.Path(raw_out) if raw_out else pathlib.Path(tempfile.mkdtemp(prefix="e2e-set-"))
    out_dir.mkdir(parents=True, exist_ok=True)

    dev_proc = None
    dev_log = None
    results: list[tuple[str, int, float]] = []
    try:
        if start_dev:
            log_path = out_dir / "vite.log"
            dev_proc, dev_log = start_dev_server(root, log_path)
            if not wait_for_url(DEV_URLS, timeout=dev_timeout):
                print(f"Dev server did not answer on {DEV_URL}; see {log_path}", file=sys.stderr)
                return 1, []

        for script in SETS[set_name]:
            script_path = e2e_dir / script
            scenario_out = out_dir / pathlib.Path(script).stem
            scenario_out.mkdir(parents=True, exist_ok=True)
            child_env = dict(base_env)
            for key in PASSTHROUGH_VARS:
                if key in base_env:
                    child_env[key] = base_env[key]
            child_env["E2E_OUT"] = str(scenario_out)
            t0 = time.monotonic()
            proc = subprocess.run(
                [sys.executable, "-I", str(script_path)],
                cwd=str(root),
                env=child_env,
                check=False,
            )
            elapsed = time.monotonic() - t0
            results.append((script, proc.returncode, elapsed))
    finally:
        stop_process(dev_proc)
        if dev_log is not None:
            dev_log.close()

    failed = 0
    for script, rc, elapsed in results:
        status = "PASS" if rc == 0 else f"FAIL (exit {rc})"
        print(f"{status:16} {script} ({elapsed:.1f}s)", flush=True)
        if rc != 0:
            failed += 1
    return (0 if failed == 0 else 1), results


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("set_name", help=f"named set to run ({', '.join(sorted(SETS))})")
    ap.add_argument(
        "--no-dev",
        action="store_true",
        help="assume the Vite dev server is already running on port 1420",
    )
    args = ap.parse_args(argv)
    code, _ = run_set(args.set_name, start_dev=not args.no_dev)
    return code


if __name__ == "__main__":
    sys.exit(main())
