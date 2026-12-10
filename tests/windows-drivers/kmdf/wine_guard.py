#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Guard: the installed Wine is the version the KMDF overlay is built from.

  wine_guard.py      in the Fedora container, after install-wine.sh

Compares `wine --version` (for example "wine-11.20 (Staging)") and the
installed wine-core package's version with build-wine.sh's WINE_TAG. Prints
one line; exit status 0 when both match, 1 otherwise, including when any of
the three cannot be read (it fails closed). An overlay built from one Wine
does not run in another: run 48669737812's driver host crashed in every
start ("failed to create the device manager") with 11.20 modules in 11.23.
"""

from __future__ import annotations

import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
VERSION = r"\d+\.\d+(?:\.\d+)?"


def tag_of(build_wine: pathlib.Path) -> str:
    m = re.search(r"^WINE_TAG=(\S+)$", build_wine.read_text(), re.M)
    return m.group(1) if m else ""


def check(wine_version: str, package_version: str, tag: str) -> tuple[bool, str]:
    want = re.fullmatch(rf"wine-({VERSION})", tag.strip())
    if not want:
        return False, f"Wine guard: cannot read the overlay's version from WINE_TAG {tag!r}"
    have = re.fullmatch(rf"wine-({VERSION})(?: \([A-Za-z ]+\))?", wine_version.strip())
    package = package_version.strip()
    if not have or not re.fullmatch(VERSION, package):
        return False, (f"Wine guard: installed Wine unreadable (wine --version {wine_version.strip()!r}, "
                       f"wine-core {package!r}); the overlay is built from {tag}")
    if have.group(1) != want.group(1) or package != want.group(1):
        return False, (f"Wine guard: installed Wine {have.group(1)} (package wine-core {package}) is not "
                       f"the overlay's {tag}; stopping before any driver runs")
    return True, f"Wine guard: installed Wine {package} matches the overlay ({tag})"


def run(argv: list[str]) -> str:
    try:
        return subprocess.run(argv, capture_output=True, text=True, timeout=60).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def main() -> int:
    ok, line = check(run(["wine", "--version"]), run(["rpm", "-q", "--qf", "%{VERSION}", "wine-core"]),
                     tag_of(HERE / "build-wine.sh"))
    print(line, flush=True)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
