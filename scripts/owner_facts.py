#!/usr/bin/env python3
"""The machine's facts for the owner's try-out notes, as one Markdown code block.

    python3 -I scripts/owner_facts.py

It prints seven lines: the operating system, the processor, the memory, the graphics card, the
app's version (src-tauri/tauri.conf.json), the llama.cpp build (llama.lock.json) and the Studio
engine build (sd.lock.json). The owner pastes the block into docs/dev/0.4.1/owner-tryout.md
(F1.3); F8.1 uses it too.

It never prints the computer's name, the user's name, a serial number or a path under the home
folder: the hardware lines are the model names the system reports, and the rest comes from the
repository's pinned files. A tool that is missing, fails or takes over a minute shows "unknown";
that is not an error. On Windows it asks wmic and, when wmic is gone (newer Windows 11), the
PowerShell Get-CimInstance command; when both fail, the CPU line shows the processor family that
Python reports, which has no name. On the Mac it asks sysctl and system_profiler.

Standard library only.
"""

import json
import platform
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP_CONFIG = ROOT / "src-tauri" / "tauri.conf.json"
LLAMA_LOCK = ROOT / "llama.lock.json"
SD_LOCK = ROOT / "sd.lock.json"
UNKNOWN = "unknown"
# The block's lines in order: (key in the facts dict, the label printed before the value).
LINES = (
    ("os", "OS"),
    ("cpu", "CPU"),
    ("ram", "RAM"),
    ("gpu", "GPU"),
    ("app", "App"),
    ("llama", "llama.cpp build"),
    ("studio", "Studio engine build"),
)


def decode(data: bytes) -> str:
    """A tool's output as text. wmic writes UTF-16 when its output is not a console; the other
    tools write UTF-8 or the console's code page. A bad byte is replaced, not an error."""
    if data.startswith((b"\xff\xfe", b"\xfe\xff")) or b"\x00" in data:
        return data.decode("utf-16", errors="replace")
    return data.decode("utf-8", errors="replace")


def run_command(args: list[str]) -> str:
    """One tool's standard output. Raises OSError when the tool is not installed, and
    subprocess.SubprocessError when it fails or takes over a minute. Its error text is never
    shown: it can name a path. The tool gets no standard input, so one that waits for a key
    cannot hang the script."""
    done = subprocess.run(args, capture_output=True, stdin=subprocess.DEVNULL, timeout=60,
                          check=True)
    return decode(done.stdout)


def command_text(args: list[str]) -> str:
    """The stripped output of a tool, or "" when the tool cannot be run."""
    try:
        return run_command(args).strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def values_of(text: str, heading: str = "") -> list[str]:
    """The non-empty lines of a tool's output, without its column heading (wmic prints one) and
    without its "No Instance(s) Available." note."""
    lines = (line.strip() for line in text.splitlines())
    return [v for v in lines if v and v.lower() != heading.lower() and "No Instance" not in v]


def windows_values(wmic: list[str], cim_class: str, prop: str) -> list[str]:
    """The values of one Windows property: wmic first, then PowerShell's Get-CimInstance when
    wmic is missing (newer Windows 11 has none) or prints nothing. [] when neither answers."""
    try:
        found = values_of(run_command(["wmic", *wmic]), heading=prop)
        if found:
            return found
    except (OSError, subprocess.SubprocessError):
        pass
    script = f"Get-CimInstance {cim_class} | Select-Object -ExpandProperty {prop}"
    try:
        return values_of(run_command(["powershell", "-NoProfile", "-NonInteractive", "-Command", script]))
    except (OSError, subprocess.SubprocessError):
        return []


def first(values: list[str]) -> str:
    return next((v for v in values if v), UNKNOWN)


def cpu_name(system: str) -> str:
    if system == "Windows":
        # When wmic and PowerShell both fail, Python's description of the processor family is
        # used: it has no name, but it beats unknown. (On the Mac it only says "arm", so there
        # sysctl is the one source.)
        names = windows_values(["cpu", "get", "name"], "Win32_Processor", "Name")
        return first([*names, platform.processor()])
    if system == "Darwin":
        return first([command_text(["sysctl", "-n", "machdep.cpu.brand_string"])])
    return UNKNOWN


def ram_size(system: str) -> str:
    if system == "Windows":
        raw = first(windows_values(["computersystem", "get", "TotalPhysicalMemory"],
                                   "Win32_ComputerSystem", "TotalPhysicalMemory"))
    elif system == "Darwin":
        raw = command_text(["sysctl", "-n", "hw.memsize"])
    else:
        return UNKNOWN
    try:
        return f"{round(int(raw) / 2**30)} GB"
    except ValueError:
        return UNKNOWN


def gpu_names(system: str) -> str:
    if system == "Windows":
        names = windows_values(["path", "win32_VideoController", "get", "name"],
                               "Win32_VideoController", "Name")
    elif system == "Darwin":
        report = command_text(["system_profiler", "SPDisplaysDataType"])
        names = re.findall(r"^\s*Chipset Model:\s*(\S.*?)\s*$", report, flags=re.MULTILINE)
    else:
        names = []
    unique = list(dict.fromkeys(names))
    return "; ".join(unique) if unique else UNKNOWN


def pinned_value(path: Path, keys: tuple[str, ...]) -> str:
    """A value from a JSON file of the repository, or UNKNOWN when the file or the key is missing."""
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
        for key in keys:
            value = value[key]
        return str(value).strip() or UNKNOWN
    except (OSError, ValueError, KeyError, TypeError):
        return UNKNOWN


def collect() -> dict[str, str]:
    """The facts, one value per key of LINES. It does not raise: a value that cannot be read is
    UNKNOWN."""
    system = platform.system()
    version = pinned_value(APP_CONFIG, ("version",))
    return {
        "os": platform.platform() or UNKNOWN,
        "cpu": cpu_name(system),
        "ram": ram_size(system),
        "gpu": gpu_names(system),
        "app": f"harnessUI {version}" if version != UNKNOWN else UNKNOWN,
        "llama": pinned_value(LLAMA_LOCK, ("llama_cpp", "tag")),
        "studio": pinned_value(SD_LOCK, ("sd_cpp", "tag")),
    }


def format_block(facts: dict[str, str]) -> str:
    """The facts as a Markdown code block: one 'Label: value' line each, in LINES' order."""
    body = [f"{label}: {facts.get(key, UNKNOWN)}" for key, label in LINES]
    return "\n".join(["```", *body, "```"])


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="replace")  # a console's code page may not show every letter
    print(format_block(collect()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
