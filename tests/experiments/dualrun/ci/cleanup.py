#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Remove what the experiment made under its work directory, and nothing else.

    cleanup.py --work DIR        (prints what it did as JSON; always exits 0)

Replaces the blanket cleanup of run 48440550631 (`dmsetup remove_all --force`,
`losetup -D`, `pkill -9 -f qemu-system-x86_64`, `pkill -9 swtpm`), which could reach
things of the runner's. In this order:

  processes   QEMU and swtpm started by ci/winvm.py, found by the PID files it writes
              (WORK/vm/run/<tag>/qemu.pid, swtpm.pid) and, as the fallback, by a scan
              of /proc restricted to processes whose program is qemu-system-x86_64 or
              swtpm (or the launcher's `tur-dualrun run`) AND whose command line names
              the work directory. QEMU runs in its own session: its process group is
              killed. Never this process or its parent.
  mounts      file systems mounted under the work directory.
  views       device-mapper devices named as tur-dualrun names them
              (dualrunlib.session.view_name: "tur-dualrun-<12 hex digits of the disk
              GUID>", and "<that>-void"); the views before their -void helpers.
  loops       loop devices whose backing file is under the work directory (the disk
              image, the launcher's shadow files), from `losetup --list`.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import signal
import subprocess
import sys
import time

VIEW_PREFIX = "tur-dualrun-"
PROGRAMS = {"qemu-system-x86_64", "swtpm"}

# Patched by the tests: how commands are run.
RUN = subprocess.run


def _inside(path: str, roots: list[str]) -> bool:
    return any(path == root or path.startswith(root.rstrip("/") + "/") for root in roots)


def roots_of(work) -> list[str]:
    """The work directory as given and as resolved (a symbolic link must not hide it)."""
    given = os.path.abspath(str(work))
    return sorted({given, os.path.realpath(given)})


def cmdline(proc: pathlib.Path, pid: int) -> list[str]:
    try:
        raw = (proc / str(pid) / "cmdline").read_bytes()
    except OSError:
        return []
    return [part.decode("utf-8", "replace") for part in raw.split(b"\0") if part]


def is_ours(argv: list[str], roots: list[str]) -> str | None:
    """'qemu', 'swtpm' or 'launcher' when this command line is one the experiment started under the work directory."""
    def names_work(arg: str) -> bool:
        # "file=/mnt/dualrun/vm/vars.fd", "unix:/mnt/dualrun/vm/run/x/qmp.sock,server=on", "dir=/mnt/dualrun/vm/tpm-pc";
        # "/mnt/dualrun2/…" is not "/mnt/dualrun".
        return any(root.rstrip("/") + "/" in arg or arg == root or arg.endswith(("=" + root, ":" + root))
                   for root in roots)

    if not argv or not any(names_work(a) for a in argv[1:]):
        return None
    program = os.path.basename(argv[0])
    if program == "qemu-system-x86_64":
        return "qemu"
    if program == "swtpm":
        return "swtpm"
    # python3 /…/tur-dualrun run --config WORK/vm/run/<tag>/config.json  (scenario faults)
    for index, part in enumerate(argv[:3]):
        if os.path.basename(part) == "tur-dualrun" and index + 1 < len(argv) and argv[index + 1] == "run":
            return "launcher"
    return None


def our_processes(work, proc="/proc", me: int | None = None) -> list[dict]:
    proc = pathlib.Path(proc)
    roots = roots_of(work)
    spare = {me if me is not None else os.getpid(), os.getppid()}
    found: dict[int, dict] = {}
    for root in roots:
        for pidfile in pathlib.Path(root, "vm", "run").glob("**/*.pid"):
            try:
                pid = int(pidfile.read_text().split()[0])
            except (OSError, ValueError, IndexError):
                continue
            what = is_ours(cmdline(proc, pid), roots)
            if what and pid not in spare:
                found[pid] = {"pid": pid, "what": what, "found_by": "pid file"}
    try:
        entries = [entry.name for entry in proc.iterdir() if entry.name.isdigit()]
    except OSError:
        entries = []
    for name in entries:
        pid = int(name)
        if pid in found or pid in spare:
            continue
        what = is_ours(cmdline(proc, pid), roots)
        if what:
            found[pid] = {"pid": pid, "what": what, "found_by": "command line names the work directory"}
    return sorted(found.values(), key=lambda p: (p["what"] != "launcher", p["what"] != "qemu", p["pid"]))


def parse_losetup(text: str, work) -> list[str]:
    """Loop devices backed by a file under the work directory, from `losetup --list --noheadings --raw -O NAME,BACK-FILE`."""
    roots = roots_of(work)
    devices = []
    for line in text.splitlines():
        parts = line.strip().split(None, 1)
        if len(parts) != 2 or not parts[0].startswith("/dev/loop"):
            continue
        back = parts[1].replace("\\x20", " ").strip()
        if back.endswith(" (deleted)"):
            back = back[: -len(" (deleted)")]
        if _inside(back, roots):
            devices.append(parts[0])
    return devices


def parse_dmsetup_ls(text: str) -> list[str]:
    """Device-mapper names tur-dualrun made, from `dmsetup ls`: views first, their -void helpers last."""
    names = [line.split()[0] for line in text.splitlines()
             if line.split() and line.split()[0].startswith(VIEW_PREFIX)]
    return sorted(set(names), key=lambda name: (name.endswith("-void"), name))


def mounts_under(work, mounts_text: str) -> list[str]:
    roots = roots_of(work)
    points = []
    for line in mounts_text.splitlines():
        parts = line.split()
        if len(parts) >= 2:
            point = parts[1].replace("\\040", " ")
            if _inside(point, roots):
                points.append(point)
    return sorted(set(points), key=len, reverse=True)


def _run(argv: list[str], timeout: float = 30) -> subprocess.CompletedProcess | None:
    try:
        return RUN(argv, capture_output=True, text=True, timeout=timeout, check=False)
    except (OSError, subprocess.TimeoutExpired):
        return None


def _kill(entry: dict, sudo: list[str]) -> str:
    pid = entry["pid"]
    try:
        if entry["what"] == "qemu" and os.getpgid(pid) == pid and pid != os.getpgid(0):
            os.killpg(pid, signal.SIGKILL)          # QEMU leads its own session (winvm: start_new_session)
            return "process group killed"
        os.kill(pid, signal.SIGKILL)
        return "killed"
    except ProcessLookupError:
        return "already gone"
    except PermissionError:
        done = _run([*sudo, "kill", "-9", str(pid)])
        return "killed with sudo" if done is not None and done.returncode == 0 else "could not be killed"


def clean(work, *, sudo=("sudo", "-n"), proc="/proc", wait_s: float = 5, kill=True) -> dict:
    """Do it. Returns what was found and done; never raises."""
    sudo = list(sudo)
    report: dict = {"work": str(work), "processes": [], "unmounted": [], "views_removed": [], "loops_detached": [],
                    "errors": []}
    try:
        processes = our_processes(work, proc)
        for entry in processes:
            entry["result"] = _kill(entry, sudo) if kill else "listed"
        report["processes"] = processes
        deadline = time.time() + wait_s
        while kill and time.time() < deadline and any(pathlib.Path(proc, str(p["pid"])).exists() for p in processes):
            time.sleep(0.2)
        if kill:
            report["still_running"] = [p["pid"] for p in processes if pathlib.Path(proc, str(p["pid"])).exists()]
    except Exception as error:  # noqa: BLE001
        report["errors"].append(f"processes: {error}")
    try:
        mounts = (pathlib.Path(proc) / "mounts").read_text()
    except OSError:
        mounts = ""
    for point in mounts_under(work, mounts):
        done = _run([*sudo, "umount", point])
        (report["unmounted"] if done is not None and done.returncode == 0 else report["errors"]).append(point)
    listed = _run([*sudo, "dmsetup", "ls"])
    for name in parse_dmsetup_ls(listed.stdout if listed is not None and listed.returncode == 0 else ""):
        done = _run([*sudo, "dmsetup", "remove", "--force", name])
        if done is None or done.returncode != 0:
            _run([*sudo, "udevadm", "settle"])
            done = _run([*sudo, "dmsetup", "remove", "--force", name])
        if done is not None and done.returncode == 0:
            report["views_removed"].append(name)
        else:
            report["errors"].append(f"dmsetup remove {name}: {(done.stderr if done else 'no answer').strip()[-200:]}")
    listed = _run([*sudo, "losetup", "--list", "--noheadings", "--raw", "--output", "NAME,BACK-FILE"])
    for device in parse_losetup(listed.stdout if listed is not None and listed.returncode == 0 else "", work):
        done = _run([*sudo, "losetup", "-d", device])
        if done is not None and done.returncode == 0:
            report["loops_detached"].append(device)
        else:
            report["errors"].append(f"losetup -d {device}: {(done.stderr if done else 'no answer').strip()[-200:]}")
    if report["views_removed"] or report["loops_detached"]:
        _run([*sudo, "udevadm", "settle"])
    return report


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    try:
        report = clean(pathlib.Path(args.work))
    except Exception as error:  # noqa: BLE001
        report = {"error": str(error)}
    print(json.dumps(report, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
