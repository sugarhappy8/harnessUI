#!/usr/bin/env python3
"""Unit tests for scripts/gguf_header.py (0.6.0, E8.1a)."""
from __future__ import annotations

import pathlib
import struct
import sys
import threading
import unittest
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

import gguf_header as gh  # noqa: E402


def _pack_string(s: str) -> bytes:
    raw = s.encode("utf-8")
    return struct.pack("<Q", len(raw)) + raw


def build_gguf(kvs: list[tuple[str, int, object]], *, version: int = 3) -> bytes:
    out = bytearray()
    out.extend(b"GGUF")
    out.extend(struct.pack("<IQQ", version, 0, len(kvs)))
    for key, vtype, val in kvs:
        out.extend(_pack_string(key))
        out.extend(struct.pack("<I", vtype))
        if vtype == 4:  # UINT32
            out.extend(struct.pack("<I", int(val)))
        elif vtype == 6:  # FLOAT32
            out.extend(struct.pack("<f", float(val)))
        elif vtype == 7:  # BOOL
            out.extend(struct.pack("<?", bool(val)))
        elif vtype == 8:  # STRING
            out.extend(_pack_string(str(val)))
        elif vtype == 9:  # ARRAY: val is (elem_type, items)
            elem_type, items = val
            out.extend(struct.pack("<IQ", elem_type, len(items)))
            for item in items:
                if elem_type == 8:
                    out.extend(_pack_string(str(item)))
                elif elem_type == 6:
                    out.extend(struct.pack("<f", float(item)))
                elif elem_type == 4:
                    out.extend(struct.pack("<I", int(item)))
                else:
                    raise ValueError(elem_type)
        else:
            raise ValueError(vtype)
    return bytes(out)


class GgufHeaderTests(unittest.TestCase):
    def test_reads_the_chat_template_and_architecture(self):
        template = "{% for m in messages %}{{ m.role }}: {{ m.content }}{% endfor %}"
        tokens = [f"tok_{i:04d}" for i in range(500)]
        scores = [float(i) * 0.1 for i in range(500)]
        for version in (2, 3):
            with self.subTest(version=version):
                blob = build_gguf(
                    [
                        ("general.architecture", 8, "qwen3"),
                        ("qwen3.context_length", 4, 32768),
                        ("tokenizer.ggml.add_bos_token", 7, False),
                        ("tokenizer.ggml.tokens", 9, (8, tokens)),
                        ("tokenizer.ggml.scores", 9, (6, scores)),
                        ("tokenizer.chat_template", 8, template),
                    ],
                    version=version,
                )
                got = gh.parse_header(blob, {"general.architecture", "tokenizer.chat_template"})
                self.assertEqual(got["general.architecture"], "qwen3")
                self.assertEqual(got["tokenizer.chat_template"], template)
                self.assertEqual(set(got.keys()), {"general.architecture", "tokenizer.chat_template"})

    def test_refuses_a_file_that_is_not_gguf(self):
        with self.assertRaises(gh.NotGguf):
            gh.parse_header(b"NOT_GGUF_DATA" * 4, {"general.architecture"})
        bad_ver = b"GGUF" + struct.pack("<IQQ", 1, 0, 0)
        with self.assertRaises(gh.NotGguf):
            gh.parse_header(bad_ver, {"general.architecture"})
        bad_ver_hi = b"GGUF" + struct.pack("<IQQ", 99, 0, 0)
        with self.assertRaises(gh.NotGguf):
            gh.parse_header(bad_ver_hi, {"general.architecture"})

    def test_asks_for_more_bytes_when_the_header_is_longer(self):
        big_tokens = ["x" * 200 for _ in range(80)]
        template = "{{ messages[-1].content }}"
        blob = build_gguf(
            [
                ("general.architecture", 8, "llama"),
                ("tokenizer.ggml.tokens", 9, (8, big_tokens)),
                ("tokenizer.chat_template", 8, template),
            ]
        )
        # Cut well before tokenizer.chat_template.
        cut = 4096
        self.assertGreater(len(blob), cut)
        with self.assertRaises(gh.NeedMore) as ctx:
            gh.parse_header(blob[:cut], {"general.architecture", "tokenizer.chat_template"})
        self.assertGreater(ctx.exception.needed, cut)

        # Also verify read_remote grows via Range requests against a local server.
        ranges_seen: list[str] = []

        class RangeHandler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                rng = self.headers.get("Range", "")
                ranges_seen.append(rng)
                assert rng.startswith("bytes=")
                lo_s, hi_s = rng[len("bytes="):].split("-", 1)
                lo = int(lo_s)
                hi = min(int(hi_s), len(blob) - 1)
                part = blob[lo : hi + 1]
                self.send_response(206)
                self.send_header("Content-Range", f"bytes {lo}-{hi}/{len(blob)}")
                self.send_header("Content-Length", str(len(part)))
                self.end_headers()
                self.wfile.write(part)

        srv = ThreadingHTTPServer(("127.0.0.1", 0), RangeHandler)
        port = srv.server_address[1]
        t = threading.Thread(target=srv.serve_forever, daemon=True)
        t.start()
        try:
            opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
            got = gh.read_remote(
                f"http://127.0.0.1:{port}/model.gguf",
                {"general.architecture", "tokenizer.chat_template"},
                initial_bytes=4096,
                max_bytes=1024 * 1024,
                opener=opener,
            )
            self.assertEqual(got["general.architecture"], "llama")
            self.assertEqual(got["tokenizer.chat_template"], template)
            self.assertGreaterEqual(len(ranges_seen), 2)
        finally:
            srv.shutdown()
            srv.server_close()


if __name__ == "__main__":
    unittest.main()
