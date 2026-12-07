#!/usr/bin/env python3
"""Download the speech-to-text model the dictation contract test listens with (Qwen3-ASR
0.6B: its model file, Q8_0, and its audio part, Q8_0; about 1.02 GB together), pinned by
revision, size and SHA-256. They are the files of the catalog's `dictation` entry. Prints the
two paths as `TEST_ASR_GGUF=...` and `TEST_ASR_MMPROJ=...` lines, the names
crates/runtime/tests/llama_dictate.rs reads. A file already there with the right bytes is not
fetched again. A download that breaks or arrives cut short is tried again (a connection that
closes early gives no error, only too few bytes). Standard library only.

  python3 scripts/fetch_test_asr.py [dest_dir]
"""
import hashlib
import shutil
import sys
import time
import urllib.request
from pathlib import Path
from typing import NamedTuple

REPO = "ggml-org/Qwen3-ASR-0.6B-GGUF"
REVISION = "b98bf4381df3b400b929dcaff0dc83b6dafe221b"
# How long to wait before the second and the third try of one file, in seconds.
PAUSES = (5, 20)


class Pin(NamedTuple):
    name: str
    size: int
    sha256: str


MODEL = Pin(
    "Qwen3-ASR-0.6B-Q8_0.gguf",
    804749536,
    "05c9e10cecb37f6fc0cac0e786195dba82f12c15021f0b8a09473dbf3b6f090d",
)
AUDIO_PART = Pin(
    "mmproj-Qwen3-ASR-0.6B-Q8_0.gguf",
    214392544,
    "3b5e371a03e7d14bc1b5a66f38ff3c5eec3a99b3f96deb72b3814da9adafb16d",
)


def url(name: str) -> str:
    return f"https://huggingface.co/{REPO}/resolve/{REVISION}/{name}"


def sha256_of(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def is_right(path: Path, pin: Pin) -> bool:
    return path.is_file() and path.stat().st_size == pin.size and sha256_of(path) == pin.sha256


def what_is_wrong(path: Path, pin: Pin) -> str:
    """Why the downloaded file is not the pinned one, for the message."""
    size = path.stat().st_size if path.is_file() else 0
    if size != pin.size:
        return f"checksum mismatch (got {size} bytes, expected {pin.size})"
    return "checksum mismatch (the right size, other bytes)"


def fetch(dest_dir: Path, pin: Pin) -> Path:
    """The file `pin` names in `dest_dir`, downloaded unless it is already there and right.
    It gets its name only after its size and SHA-256 were checked. A download that breaks, is
    refused or arrives cut short is tried again after a pause, three times in all."""
    dest = dest_dir / pin.name
    if is_right(dest, pin):
        return dest
    tmp = dest.with_name(pin.name + ".part")
    problem = ""
    for pause in (0, *PAUSES):
        if pause:
            time.sleep(pause)
        try:
            req = urllib.request.Request(url(pin.name), headers={"User-Agent": "app-ci/1"})
            with urllib.request.urlopen(req, timeout=300) as resp, tmp.open("wb") as out:
                shutil.copyfileobj(resp, out, length=1 << 20)
            if is_right(tmp, pin):
                tmp.replace(dest)
                return dest
            problem = what_is_wrong(tmp, pin)
        except OSError as err:
            # The server's status when it answered with one (429, 503), else the kind of error.
            problem = f"download failed ({getattr(err, 'code', None) or type(err).__name__})"
        finally:
            tmp.unlink(missing_ok=True)
    raise SystemExit(f"test speech-to-text model {problem}: {pin.name}, after {len(PAUSES) + 1} tries")


def main() -> None:
    dest_dir = Path(sys.argv[1] if len(sys.argv) > 1 else ".cache/models/asr")
    dest_dir.mkdir(parents=True, exist_ok=True)
    # Both first, then the lines: a run that stops half-way prints nothing.
    model = fetch(dest_dir, MODEL)
    audio_part = fetch(dest_dir, AUDIO_PART)
    print(f"TEST_ASR_GGUF={model.resolve()}")
    print(f"TEST_ASR_MMPROJ={audio_part.resolve()}")


if __name__ == "__main__":
    main()
