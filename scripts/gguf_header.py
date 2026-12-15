#!/usr/bin/env python3
"""Minimal GGUF v2/v3 metadata header reader using only the Python standard library (0.6.0, E8.1a).

Parses little-endian GGUF key-value entries from bytes and raises `NeedMore(n)` when the buffer
ends before all requested keys are read. `read_remote(url, keys)` reads the start of a remote
file via HTTP Range requests, starting at 8 MiB and growing up to 64 MiB as needed.
"""
from __future__ import annotations

import re
import struct
import time
import urllib.error
import urllib.request
from typing import Iterable

GGUF_MAGIC = b"GGUF"
INITIAL_BYTES = 8 * 1024 * 1024
MAX_BYTES = 64 * 1024 * 1024
DEFAULT_UA = "harnessUI-gguf-header/1"

# GGUF metadata value types (https://github.com/ggml-org/ggml/blob/master/docs/gguf.md)
_SCALAR_FORMATS: dict[int, tuple[str, int]] = {
    0: ("<B", 1),   # UINT8
    1: ("<b", 1),   # INT8
    2: ("<H", 2),   # UINT16
    3: ("<h", 2),   # INT16
    4: ("<I", 4),   # UINT32
    5: ("<i", 4),   # INT32
    6: ("<f", 4),   # FLOAT32
    7: ("<?", 1),   # BOOL
    10: ("<Q", 8),  # UINT64
    11: ("<q", 8),  # INT64
    12: ("<d", 8),  # FLOAT64
}
_TYPE_STRING = 8
_TYPE_ARRAY = 9


class NotGguf(ValueError):
    """Raised when the bytes are not a supported GGUF v2/v3 file."""


class NeedMore(Exception):
    """Raised when the GGUF header extends past the bytes supplied so far."""

    def __init__(self, needed: int):
        super().__init__(f"need at least {needed} bytes to finish reading the GGUF header")
        self.needed = needed


def _require(data: bytes, pos: int, size: int) -> None:
    if size < 0 or pos + size > len(data):
        needed = max(pos + max(size, 1), max(len(data) * 2, 1))
        raise NeedMore(needed)


def _read_u32(data: bytes, pos: int) -> tuple[int, int]:
    _require(data, pos, 4)
    return struct.unpack_from("<I", data, pos)[0], pos + 4


def _read_u64(data: bytes, pos: int) -> tuple[int, int]:
    _require(data, pos, 8)
    return struct.unpack_from("<Q", data, pos)[0], pos + 8


def _read_string(data: bytes, pos: int, *, decode: bool = True) -> tuple[str | None, int]:
    length, pos = _read_u64(data, pos)
    if length > 256 * 1024 * 1024:
        raise NotGguf(f"unreasonable GGUF string length: {length}")
    _require(data, pos, length)
    if not decode:
        return None, pos + length
    raw = data[pos : pos + length]
    return raw.decode("utf-8", errors="replace"), pos + length


def _read_value(data: bytes, pos: int, vtype: int, *, keep: bool) -> tuple[object, int]:
    scalar = _SCALAR_FORMATS.get(vtype)
    if scalar is not None:
        fmt, size = scalar
        _require(data, pos, size)
        val = struct.unpack_from(fmt, data, pos)[0] if keep else None
        return val, pos + size
    if vtype == _TYPE_STRING:
        return _read_string(data, pos, decode=keep)
    if vtype == _TYPE_ARRAY:
        elem_type, pos = _read_u32(data, pos)
        count, pos = _read_u64(data, pos)
        if count > 64 * 1024 * 1024:
            raise NotGguf(f"unreasonable GGUF array length: {count}")
        elem_scalar = _SCALAR_FORMATS.get(elem_type)
        if elem_scalar is not None:
            fmt, size = elem_scalar
            total = size * count
            _require(data, pos, total)
            if not keep:
                return None, pos + total
            items = [struct.unpack_from(fmt, data, pos + i * size)[0] for i in range(count)]
            return items, pos + total
        if elem_type == _TYPE_STRING:
            items = [] if keep else None
            for _ in range(count):
                s, pos = _read_string(data, pos, decode=keep)
                if keep:
                    items.append(s)
            return items, pos
        if elem_type == _TYPE_ARRAY:
            items = [] if keep else None
            for _ in range(count):
                sub, pos = _read_value(data, pos, _TYPE_ARRAY, keep=keep)
                if keep:
                    items.append(sub)
            return items, pos
        raise NotGguf(f"unknown GGUF array element type: {elem_type}")
    raise NotGguf(f"unknown GGUF value type: {vtype}")


def parse_header(data: bytes, keys: Iterable[str] | None = None) -> dict[str, object]:
    """Parses GGUF v2/v3 metadata key-value pairs from `data`.

    If `keys` is given, only those keys are kept and parsing stops early as soon as every
    requested key has been found. Raises `NotGguf` for invalid magic/version and `NeedMore(n)`
    when `data` ends before the header finishes.
    """
    if len(data) < 4:
        raise NeedMore(24)
    if data[:4] != GGUF_MAGIC:
        raise NotGguf(f"not a GGUF file (magic {data[:4]!r})")
    _require(data, 0, 24)
    version, _tensor_count, kv_count = struct.unpack_from("<IQQ", data, 4)
    if version not in (2, 3):
        raise NotGguf(f"unsupported GGUF version {version} (expected 2 or 3)")

    wanted = set(keys) if keys is not None else None
    found: dict[str, object] = {}
    pos = 24
    for _ in range(kv_count):
        key, pos = _read_string(data, pos, decode=True)
        assert key is not None
        vtype, pos = _read_u32(data, pos)
        keep = wanted is None or key in wanted
        val, pos = _read_value(data, pos, vtype, keep=keep)
        if keep:
            found[key] = val
            if wanted is not None and len(found) == len(wanted):
                return found
    return found


def _parse_total_size(content_range: str | None) -> int | None:
    if not content_range:
        return None
    m = re.search(r"/(\d+)$", content_range.strip())
    return int(m.group(1)) if m else None


def _retry_delay(exc: urllib.error.HTTPError, attempt: int) -> float:
    raw = exc.headers.get("Retry-After") if exc.headers else None
    if raw:
        try:
            return min(max(float(raw.strip()), 0.1), 60.0)
        except ValueError:
            pass
    return min(2.0 ** attempt, 30.0)


def _fetch_range(
    url: str,
    start: int,
    end_inclusive: int,
    *,
    timeout: float,
    user_agent: str,
    opener=None,
    retries: int = 4,
) -> tuple[bytes, int, int | None]:
    """Fetches `[start, end_inclusive]` via Range, returning `(chunk, status, total_size)`."""
    req = urllib.request.Request(
        url,
        headers={
            "User-Agent": user_agent,
            "Range": f"bytes={start}-{end_inclusive}",
        },
    )
    open_fn = opener.open if opener is not None else urllib.request.urlopen
    for attempt in range(retries):
        try:
            with open_fn(req, timeout=timeout) as resp:
                status = getattr(resp, "status", 200)
                total = _parse_total_size(resp.headers.get("Content-Range") if resp.headers else None)
                need = end_inclusive - start + 1
                data = resp.read(need if status == 200 else need + 1)
                return data, status, total
        except urllib.error.HTTPError as exc:
            if exc.code in (429, 503) and attempt + 1 < retries:
                time.sleep(_retry_delay(exc, attempt))
                continue
            raise
    raise RuntimeError("unreachable")


def read_remote(
    url: str,
    keys: Iterable[str],
    *,
    initial_bytes: int = INITIAL_BYTES,
    max_bytes: int = MAX_BYTES,
    timeout: float = 30.0,
    user_agent: str = DEFAULT_UA,
    opener=None,
) -> dict[str, object]:
    """Reads `keys` from a remote GGUF header via HTTP Range requests (8 MiB up to 64 MiB)."""
    wanted = set(keys)
    target = min(max(initial_bytes, 4096), max_bytes)
    buf = bytearray()
    total_size: int | None = None

    while True:
        start = len(buf)
        if total_size is not None:
            target = min(target, total_size)
        if target <= start:
            # No more bytes available in the remote file.
            return parse_header(bytes(buf), wanted)

        chunk, status, seen_total = _fetch_range(
            url,
            start,
            target - 1,
            timeout=timeout,
            user_agent=user_agent,
            opener=opener,
        )
        if seen_total is not None:
            total_size = seen_total
        if status == 200:
            # Server ignored Range and returned from offset 0.
            buf = bytearray(chunk)
        else:
            buf.extend(chunk)

        try:
            return parse_header(bytes(buf), wanted)
        except NeedMore as need:
            if status == 200:
                raise
            if total_size is not None and len(buf) >= total_size:
                raise
            if len(buf) >= max_bytes or not chunk:
                raise
            target = min(max(need.needed, len(buf) * 2), max_bytes)
