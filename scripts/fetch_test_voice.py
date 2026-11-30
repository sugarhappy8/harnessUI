#!/usr/bin/env python3
"""Download the small voice model the voice contract test speaks with (Soprano 1.1 80M:
its backbone, Q8_0, and its speech file, F16; about 146 MB together), pinned by revision,
size and SHA-256. Prints the two paths as `TEST_VOICE_GGUF=...` and `TEST_VOICE_MMPROJ=...`
lines, the names crates/runtime/tests/llama_voice.rs reads. A file already there with the
right bytes is not fetched again. Standard library only.

  python3 scripts/fetch_test_voice.py [dest_dir]
"""
import hashlib
import shutil
import sys
import urllib.request
from pathlib import Path
from typing import NamedTuple

REPO = "ggml-org/Soprano-1.1-80M-GGUF"
REVISION = "29f9f7b1871033ff9f35aa08cc6c44d2f324809a"


class Pin(NamedTuple):
    name: str
    size: int
    sha256: str


BACKBONE = Pin(
    "Soprano-1.1-80M-Q8_0.gguf",
    84921216,
    "749b45e4cfecdde096d15def0ad9311453dcaff2ad44685278281e1d0d48bb2a",
)
SPEECH_FILE = Pin(
    "mmproj-Soprano-1.1-80M-F16.gguf",
    60821216,
    "6ffe378cf5a89512bcd78d87f1b0bbcc95f76afdddaab44896bc11f144c08286",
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


def fetch(dest_dir: Path, pin: Pin) -> Path:
    """The file `pin` names in `dest_dir`, downloaded unless it is already there and right.
    It gets its name only after its size and SHA-256 were checked."""
    dest = dest_dir / pin.name
    if is_right(dest, pin):
        return dest
    tmp = dest.with_name(pin.name + ".part")
    try:
        req = urllib.request.Request(url(pin.name), headers={"User-Agent": "app-ci/1"})
        with urllib.request.urlopen(req, timeout=300) as resp, tmp.open("wb") as out:
            shutil.copyfileobj(resp, out, length=1 << 20)
        if not is_right(tmp, pin):
            raise SystemExit(f"test voice model checksum mismatch: {pin.name}")
        tmp.replace(dest)
    finally:
        tmp.unlink(missing_ok=True)
    return dest


def main() -> None:
    dest_dir = Path(sys.argv[1] if len(sys.argv) > 1 else ".cache/models/voice")
    dest_dir.mkdir(parents=True, exist_ok=True)
    # Both first, then the lines: a run that stops half-way prints nothing.
    backbone = fetch(dest_dir, BACKBONE)
    speech_file = fetch(dest_dir, SPEECH_FILE)
    print(f"TEST_VOICE_GGUF={backbone.resolve()}")
    print(f"TEST_VOICE_MMPROJ={speech_file.resolve()}")


if __name__ == "__main__":
    main()
