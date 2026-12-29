#!/usr/bin/env python3
"""Unit tests for e2e/smoke_windows.py and e2e/webdriver.py Windows helpers (0.6.0, E7.2)."""
from __future__ import annotations

import io
import pathlib
import struct
import sys
import tempfile
import unittest
import zlib
from contextlib import redirect_stderr

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "e2e"))

import smoke_windows as sw  # noqa: E402
import webdriver as wd  # noqa: E402


def _chunk(ctype: bytes, payload: bytes) -> bytes:
    crc = zlib.crc32(ctype + payload) & 0xFFFFFFFF
    return struct.pack(">I", len(payload)) + ctype + payload + struct.pack(">I", crc)


def _encode_png(rows: list[list[tuple[int, int, int, int]]], filter_type: int = 0) -> bytes:
    height = len(rows)
    width = len(rows[0]) if height else 0
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    bpp = 4
    stride = width * bpp
    prev = bytearray(stride)
    scanlines = bytearray()
    for r in rows:
        cur = bytearray()
        for rgba in r:
            cur.extend(rgba)
        scanlines.append(filter_type)
        if filter_type == 0:
            scanlines.extend(cur)
        elif filter_type == 1:
            for i in range(stride):
                left = cur[i - bpp] if i >= bpp else 0
                scanlines.append((cur[i] - left) & 0xFF)
        elif filter_type == 2:
            for i in range(stride):
                scanlines.append((cur[i] - prev[i]) & 0xFF)
        elif filter_type == 3:
            for i in range(stride):
                left = cur[i - bpp] if i >= bpp else 0
                scanlines.append((cur[i] - ((left + prev[i]) >> 1)) & 0xFF)
        elif filter_type == 4:
            for i in range(stride):
                left = cur[i - bpp] if i >= bpp else 0
                up = prev[i]
                up_left = prev[i - bpp] if i >= bpp else 0
                scanlines.append((cur[i] - sw._paeth(left, up, up_left)) & 0xFF)
        else:
            raise ValueError(filter_type)
        prev = cur
    return (
        sw.PNG_SIG
        + _chunk(b"IHDR", ihdr)
        + _chunk(b"IDAT", zlib.compress(bytes(scanlines)))
        + _chunk(b"IEND", b"")
    )


class SmokeWindowsTests(unittest.TestCase):
    def test_one_colour_png_is_blank(self):
        flat = [[(24, 24, 27, 255) for _ in range(8)] for _ in range(6)]
        for flt in range(5):
            with self.subTest(filter_type=flt):
                self.assertTrue(sw.is_blank_png(_encode_png(flat, filter_type=flt)))

    def test_two_colour_png_is_not_blank(self):
        rows = [[(255, 255, 255, 255) for _ in range(8)] for _ in range(6)]
        rows[4][5] = (15, 23, 42, 255)
        for flt in range(5):
            with self.subTest(filter_type=flt):
                self.assertFalse(sw.is_blank_png(_encode_png(rows, filter_type=flt)))

    def test_capabilities_name_the_app(self):
        caps_win = wd.tauri_capabilities(env={}, root=pathlib.Path("/repo"), platform="win32")
        self.assertEqual(
            caps_win,
            {"tauri:options": {"application": str(pathlib.Path("/repo/target/debug/app.exe"))}},
        )
        caps_custom = wd.tauri_capabilities(env={"APP_BIN": "C:\\app\\harnessUI.exe"}, platform="win32")
        self.assertEqual(caps_custom, {"tauri:options": {"application": "C:\\app\\harnessUI.exe"}})
        self.assertEqual(
            wd.native_driver(env={"EDGEWEBDRIVER": "C:\\EdgeDriver"}, platform="win32", which=lambda _: None),
            str(pathlib.Path("C:\\EdgeDriver") / "msedgedriver.exe"),
        )
        self.assertEqual(
            wd.edge_attach_capabilities("127.0.0.1:9222"),
            {
                "browserName": "webview2",
                "ms:edgeChromium": True,
                "ms:edgeOptions": {"debuggerAddress": "127.0.0.1:9222"},
            },
        )
        self.assertEqual(
            sw.with_remote_debugging_port(None, 9222),
            "--remote-debugging-port=9222",
        )
        self.assertEqual(
            sw.with_remote_debugging_port("--disable-gpu --remote-debugging-port=1111", 9222),
            "--disable-gpu --remote-debugging-port=9222",
        )

    def test_a_reply_with_an_emoji_prints_on_a_windows_console(self):
        console = io.TextIOWrapper(io.BytesIO(), encoding="cp1252")
        print(sw.reply_line("Hi there! How can I help you? \U0001f60a"), file=console, flush=True)
        self.assertIn(rb"How can I help you? \U0001f60a", console.buffer.getvalue())

    def test_refuses_existing_data_without_the_flag(self):
        with tempfile.TemporaryDirectory() as td:
            data = pathlib.Path(td) / sw.APP_DATA_FOLDER_NAME
            data.mkdir()
            env = {"LOCALAPPDATA": td}
            msg = sw.check_existing_data_guard(env=env, allow_existing=False)
            self.assertIsNotNone(msg)
            self.assertIn("--i-have-a-backup", msg)
            self.assertIsNone(sw.check_existing_data_guard(env=env, allow_existing=True))

            # Full CLI check returns exit code 2 when LOCALAPPDATA has the folder.
            old_env = dict(sw.os.environ)
            try:
                sw.os.environ["LOCALAPPDATA"] = td
                err = io.StringIO()
                with redirect_stderr(err):
                    rc = sw.main([])
                self.assertEqual(rc, 2)
                self.assertIn("--i-have-a-backup", err.getvalue())
            finally:
                sw.os.environ.clear()
                sw.os.environ.update(old_env)


if __name__ == "__main__":
    unittest.main()
