#!/usr/bin/env python3
"""Windows smoke test (0.6.0, E7.2): drives the real app window via tauri-driver + msedgedriver.

Checks:
1. Refuses to start (exit 2) when `%LOCALAPPDATA%\\io.github.sugarhappy8.harnessui`
   already exists unless `--i-have-a-backup` is passed (Windows ignores HOME/XDG).
2. Starts tauri-driver with the Edge driver and opens the app.
3. Takes a screenshot and verifies the window is not blank (all pixels one colour or
   `#root` has no children) — aimed at WebView2 blank-window regressions.
4. Skips first run, loads TEST_GGUF on the processor, starts a new chat, sends "Say hi",
   and waits for a non-empty reply.
5. Opens Settings and closes it.

Standard library only. See e2e/README.md ("Windows smoke test").
"""
from __future__ import annotations

import argparse
import os
import pathlib
import socket
import struct
import sys
import tempfile
import time
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "e2e"))

from webdriver import (  # noqa: E402
    Session,
    app_path,
    close_settings,
    settings_tab,
    start_driver,
    tauri_capabilities,
)

APP_DATA_FOLDER_NAME = "io.github.sugarhappy8.harnessui"
PNG_SIG = b"\x89PNG\r\n\x1a\n"


def installed_data_dir(env: dict[str, str] | None = None) -> pathlib.Path | None:
    """Returns `%LOCALAPPDATA%\\io.github.sugarhappy8.harnessui` when LOCALAPPDATA is set."""
    source = os.environ if env is None else env
    base = source.get("LOCALAPPDATA", "").strip()
    if not base:
        return None
    return pathlib.Path(base) / APP_DATA_FOLDER_NAME


def check_existing_data_guard(
    env: dict[str, str] | None = None,
    *,
    allow_existing: bool = False,
) -> str | None:
    """Returns a refusal message when the installed app's data folder exists without backup flag."""
    if allow_existing:
        return None
    folder = installed_data_dir(env)
    if folder is not None and folder.exists():
        return (
            f"Refusing to start: {folder} already exists (Windows ignores HOME/XDG, so a smoke run "
            f"would use your installed app's data). Back it up first and pass --i-have-a-backup."
        )
    return None


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa = abs(p - a)
    pb = abs(p - b)
    pc = abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def is_blank_png(data: bytes) -> bool:
    """Returns True when a PNG is empty or every decoded pixel has the exact same colour.

    Handles standard non-interlaced PNGs (colour types 0, 2, 3, 4, 6; bit depth 8 or 16)
    and all five PNG scanline filters (0 None, 1 Sub, 2 Up, 3 Average, 4 Paeth).
    """
    if len(data) < 8 or data[:8] != PNG_SIG:
        raise ValueError("not a PNG file")

    pos = 8
    width = height = bit_depth = color_type = interlace = 0
    idat = bytearray()
    saw_ihdr = False

    while pos + 8 <= len(data):
        length, ctype = struct.unpack(">I4s", data[pos : pos + 8])
        pos += 8
        chunk = data[pos : pos + length]
        pos += length + 4  # skip CRC
        if ctype == b"IHDR":
            if len(chunk) != 13:
                raise ValueError("malformed IHDR chunk")
            width, height, bit_depth, color_type, comp, filt, interlace = struct.unpack(">IIBBBBB", chunk)
            if comp != 0 or filt != 0:
                raise ValueError("unsupported PNG compression/filter method")
            saw_ihdr = True
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break

    if not saw_ihdr:
        raise ValueError("PNG missing IHDR chunk")
    if width == 0 or height == 0:
        return True
    if interlace != 0:
        raise ValueError("interlaced PNG not supported")
    if bit_depth not in (8, 16):
        raise ValueError(f"unsupported PNG bit depth {bit_depth}")

    channels_map = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
    if color_type not in channels_map:
        raise ValueError(f"unsupported PNG colour type {color_type}")
    bpp = channels_map[color_type] * (bit_depth // 8)
    stride = width * bpp

    raw = zlib.decompress(bytes(idat))
    if len(raw) < height * (1 + stride):
        raise ValueError("truncated PNG image data")

    prev = bytearray(stride)
    first_pixel: bytes | None = None
    offset = 0
    for _ in range(height):
        flt = raw[offset]
        offset += 1
        row = bytearray(raw[offset : offset + stride])
        offset += stride

        if flt == 0:
            pass
        elif flt == 1:
            for i in range(bpp, stride):
                row[i] = (row[i] + row[i - bpp]) & 0xFF
        elif flt == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 0xFF
        elif flt == 3:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif flt == 4:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                up = prev[i]
                up_left = prev[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + _paeth(left, up, up_left)) & 0xFF
        else:
            raise ValueError(f"unknown PNG filter type {flt}")

        if first_pixel is None:
            first_pixel = bytes(row[:bpp])
        for px in range(0, stride, bpp):
            if bytes(row[px : px + bpp]) != first_pixel:
                return False
        prev = row

    return True


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def step(name: str) -> None:
    print(f"--- {name}", flush=True)


def run_smoke(allow_existing: bool = False) -> int:
    refusal = check_existing_data_guard(allow_existing=allow_existing)
    if refusal is not None:
        print(refusal, file=sys.stderr)
        return 2

    model = os.environ.get("TEST_GGUF", "").strip()
    if not model or not pathlib.Path(model).is_file():
        print(f"TEST_GGUF must point at a local test model file (got {model!r})", file=sys.stderr)
        return 1

    out = pathlib.Path(os.environ.get("E2E_OUT", tempfile.mkdtemp(prefix="e2e-win-")))
    out.mkdir(parents=True, exist_ok=True)
    default_llama = (
        ROOT / "src-tauri" / "resources" / "llama" / "main"
        if sys.platform.startswith("win")
        else ROOT / ".cache" / "llama-linux"
    )
    env = dict(os.environ)
    env.setdefault("APP_DEV_LLAMA_DIR", str(default_llama))
    env.setdefault("RUST_LOG", "info")

    driver_port = free_port()
    log_path = out / "tauri-driver.log"
    driver_log = log_path.open("w", encoding="utf-8")
    driver = start_driver(driver_port, env, driver_log)
    session: Session | None = None
    try:
        time.sleep(2.0)
        caps = tauri_capabilities(app_path(env=env), env=env)
        session = Session(f"http://127.0.0.1:{driver_port}", caps)

        step("wait for window content and verify not blank")
        has_root = session.wait_for(
            lambda: session.execute(
                "const r = document.querySelector('#root'); return !!(r && r.childElementCount > 0);"
            ),
            timeout=60,
            what="#root children",
        )
        if not has_root:
            raise AssertionError("blank window: #root has no children")
        shot = out / "start.png"
        session.screenshot(str(shot))
        if is_blank_png(shot.read_bytes()):
            raise AssertionError(f"blank window: every pixel in {shot} has one colour")

        step("skip first run if shown")
        text = session.page_text()
        if "Welcome to" in text and "Skip for now" in text:
            session.click_button("Skip for now")
        session.wait_text("New chat", 30)

        step("load test model on processor")
        settings = {"ctx": 4096, "backend": "cpu", "device": None}
        session.invoke("set_local_model_settings", {"settings": settings})
        session.invoke("load_local_model", {"path": model, "settings": settings})
        status = session.invoke("runtime_status")
        if status.get("state") != "ready":
            raise AssertionError(f"model not ready: {status}")

        step("new chat, send Say hi, wait for reply")
        session.click_button("New chat")
        box = session.wait_for(
            lambda: session.find("textarea"),
            timeout=20,
            what="message composer",
        )
        session.type(box, "Say hi")
        session.click_button("Send")
        session.wait_for(
            lambda: session.execute(
                """
                const replies = [...document.querySelectorAll('[data-role="assistant"], article')];
                return replies.some(el => (el.innerText || '').trim().length > 0);
                """
            ),
            timeout=120,
            what="non-empty model reply",
        )
        session.screenshot(str(out / "chat.png"))

        step("open and close Settings")
        session.click_button("Settings")
        settings_tab(session, "General")
        session.screenshot(str(out / "settings.png"))
        close_settings(session)
        print("PASS smoke_windows", flush=True)
        return 0
    finally:
        if session is not None:
            session.quit()
        try:
            driver.terminate()
            driver.wait(timeout=10)
        except Exception:
            try:
                driver.kill()
            except Exception:
                pass
        driver_log.close()


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--i-have-a-backup",
        action="store_true",
        help="allow running even when the installed app's data folder exists in LOCALAPPDATA",
    )
    args = ap.parse_args(argv)
    return run_smoke(allow_existing=args.i_have_a_backup)


if __name__ == "__main__":
    sys.exit(main())
