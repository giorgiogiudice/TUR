#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The per-device manifest of the driver-synthesis bench:
devices/<id>/device.json. It names what the bench needs from a device;
nothing in it is sealed (it is public even for a sealed device).

  id                   the directory name under devices/
  vid_pid              the device's USB ID, "vvvv:pppp" (lower-case hex)
  sealed               false: the sealed material is in plain text in
                       devices/<id>/sealed/ (only c0, already public);
                       true: only devices/<id>/sealed.tar.gpg and
                       SEALED.sha256 are committed (bench/seal.py)
  emulator             the emulated device, relative to the sealed directory:
                       `emulator run --log-dir DIR --control SOCKET ARGS...`
                       writes DIR/ready (JSON with "node") once enumerated
                       and serves until SIGTERM
  capture_args         ARGS for the capture job's device
  fresh_args           ARGS for each scoring's fresh device; placeholders
                       {fw} (a firmware version A.B.C, A 4-9), {hex:N} (N
                       random bytes, upper-case hex), {int:LO:HI}
  extra_unit_args      optional: ARGS (with the same placeholders) of one more
                       fresh device per scoring, on which the scorer's
                       `unit` runs before `run` (a unit whose properties
                       fresh_args draws only sometimes)
  sessions             the session script (bench/sessions.py, bench/steps.py)
  windows_build        `windows_build OUTPUT_DIR RUNTIME_DIR` builds the
                       Windows driver package and program into OUTPUT_DIR
  scorer               `scorer run --program P --name N --run-dir DIR
                       --handoff DIR --out DIR --user U` writes
                       OUT/score-N.json ("passed", "total", "features");
                       with extra_unit_args, `scorer unit` takes the same
                       options and leaves in OUT what `run` adds;
                       `scorer validate --out DIR` exits 0 when the suite
                       tells the reference and wrong drivers apart
  features             the number of scored features
  suite                driver name -> program, relative to the sealed
                       directory and inside a subdirectory of it: the
                       reference and the wrong drivers, under the names the
                       scorer's `validate` expects
  program              a candidate's program inside candidates/<id>/<run>/
  timeline_noise_seed  null, or the seed of bench/timeline_noise.py

At run time the bench puts the device's sealed directory at
tests/experiments/drvsynth/sealed/ (copied, or decrypted there), so the
sealed files' own relative paths (to bench/ and tests/windows-drivers/)
work for every device.

  manifest.py env DEVICE            KEY=VALUE lines for $GITHUB_ENV
  manifest.py capture-args DEVICE   the capture device's arguments, one per line
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import secrets
import sys

BENCH = pathlib.Path(__file__).resolve().parent.parent
ID = re.compile(r"^[a-z0-9][a-z0-9-]{0,31}$")
VID_PID = re.compile(r"^[0-9a-f]{4}:[0-9a-f]{4}$")
PLACEHOLDER = re.compile(r"\{(fw|hex:\d{1,2}|int:\d{1,9}:\d{1,9})\}")
PATHS = ("emulator", "sessions", "windows_build", "scorer", "program")


class ManifestError(ValueError):
    pass


def _relative(value: object, what: str) -> str:
    if not isinstance(value, str) or not value or value.startswith("/") or ".." in value.split("/") \
            or "\n" in value:
        raise ManifestError(f"{what}: must be a relative path inside the device's directory")
    return value


def _args(value: object, what: str) -> list[str]:
    if not isinstance(value, list) or not all(isinstance(a, str) and "\n" not in a for a in value):
        raise ManifestError(f"{what}: must be a list of one-line strings")
    return value


def load(device: str, bench: pathlib.Path = BENCH) -> dict:
    if not ID.match(device or ""):
        raise ManifestError(f"device id {device!r}: lower-case letters, digits and '-' only")
    path = bench / "devices" / device / "device.json"
    if not path.is_file():
        raise ManifestError(f"no manifest: {path.relative_to(bench)}")
    m = json.loads(path.read_text())
    if m.get("id") != device:
        raise ManifestError(f"{path.name}: id {m.get('id')!r} is not the directory name {device!r}")
    if not VID_PID.match(str(m.get("vid_pid", ""))):
        raise ManifestError("vid_pid: must be vvvv:pppp in lower-case hex")
    if not isinstance(m.get("sealed"), bool):
        raise ManifestError("sealed: must be true or false")
    for key in PATHS:
        _relative(m.get(key), key)
    _args(m.get("capture_args"), "capture_args")
    _args(m.get("fresh_args"), "fresh_args")
    if "extra_unit_args" in m and not _args(m["extra_unit_args"], "extra_unit_args"):
        raise ManifestError("extra_unit_args: leave it out rather than empty")
    if not isinstance(m.get("features"), int) or m["features"] < 1:
        raise ManifestError("features: must be a positive number")
    suite = m.get("suite")
    if not isinstance(suite, dict) or "reference" not in suite:
        raise ManifestError("suite: must name at least the reference driver")
    for name, program in suite.items():
        if not ID.match(name):
            raise ManifestError(f"suite: driver name {name!r}")
        if "/" not in _relative(program, f"suite.{name}"):
            raise ManifestError(f"suite.{name}: a suite driver lives in a directory of its own")
    seed = m.get("timeline_noise_seed")
    if seed is not None and not isinstance(seed, int):
        raise ManifestError("timeline_noise_seed: null or a whole number")
    return m


def expand(args: list[str], rng=secrets.SystemRandom()) -> list[str]:
    """fresh_args with every placeholder replaced by a new random value."""
    def one(match: re.Match) -> str:
        kind = match.group(1)
        if kind == "fw":
            return f"{rng.randint(4, 9)}.{rng.randint(0, 9)}.{rng.randint(0, 29)}"
        if kind.startswith("hex:"):
            return "".join(f"{rng.randrange(256):02X}" for _ in range(int(kind[4:])))
        lo, hi = (int(x) for x in kind[4:].split(":"))
        return str(rng.randint(lo, hi))
    return [PLACEHOLDER.sub(one, a) for a in args]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("command", choices=("env", "capture-args"))
    ap.add_argument("device")
    args = ap.parse_args()
    try:
        m = load(args.device)
    except (ManifestError, json.JSONDecodeError) as exc:
        print(f"manifest: {exc}", file=sys.stderr)
        return 2
    if args.command == "capture-args":
        print("\n".join(m["capture_args"]))
        return 0
    print(f"DEVICE={m['id']}")
    print(f"SEALED={'true' if m['sealed'] else 'false'}")
    print(f"VIDPID={m['vid_pid']}")
    print(f"EMULATOR={m['emulator']}")
    print(f"SESSIONS_SCRIPT={m['sessions']}")
    print(f"WINDOWS_BUILD={m['windows_build']}")
    print(f"NOISE_SEED={'' if m.get('timeline_noise_seed') is None else m['timeline_noise_seed']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
