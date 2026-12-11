#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The kernel's log for the layers experiment, read without clearing it, and
what SELinux wrote into it.

    kmsg.py dump OUT.txt                  the whole log, as dmesg prints it
    kmsg.py probe                         a denial on purpose (JSON on stdout)
    kmsg.py analyse --kmsg KMSG.txt --avc AVC.txt --out SELINUX.json
                    --state TEXT [--start-mode M] [--end-mode M]
                    [--probe FILE ...]

/dev/kmsg is read from its first record. Every reader has its own position,
so nothing here takes a line away from another reader, and `dmesg --clear`
(which only moves the position `dmesg` itself starts from) does not hide
anything from it. A record overwritten before it was read is counted as lost.

There is no auditd in the virtual machine: SELinux's denials reach this log
through the kernel's audit fallback (printk), which is rate-limited unless
kernel.printk_ratelimit is 0 (vm-init.sh sets it). `probe` makes a denial that
the targeted policy refuses to every unconfined process, so that a log with
no other denial can be told from a log that does not work: mprotect() of a
page of the initial heap with PROT_EXEC is checked as `execheap`, which
`selinuxuser_execheap` (off by default) is the only rule to allow.
"""

from __future__ import annotations

import argparse
import ctypes
import errno
import json
import os
import pathlib
import re
import sys
from collections import Counter

AVC = re.compile(r"avc:\s+(denied|granted)\s+\{\s*([^}]*?)\s*\}\s+for\s+(.*)")
FIELD = re.compile(r'(\w+)=("[^"]*"|\S+)')
STATUS = re.compile(r"type=1404 .*?\benforcing=(\d) old_enforcing=(\d)")
LOSSES = ("backlog limit exceeded", "printk limit exceeded", "hold queue overflow", "audit_lost=",
          "rate limit exceeded", "kmsg: records lost")
IN_USE = "is in-use as upperdir/workdir of another mount"
KEY_FIELDS = ("comm", "name", "scontext", "tcontext", "tclass", "permissive")


class KernelLog:
    """A reader of /dev/kmsg that keeps its place: read() returns the
    records that arrived since the previous call, as (seconds, text)."""

    def __init__(self) -> None:
        self.fd: int | None = None
        self.error: str | None = None
        self.lost = 0
        try:
            self.fd = os.open("/dev/kmsg", os.O_RDONLY | os.O_NONBLOCK | os.O_CLOEXEC)
        except OSError as error:
            self.error = f"/dev/kmsg: {error.strerror}"

    def read(self) -> list[tuple[float, str]]:
        if self.fd is None:
            return []
        records: list[tuple[float, str]] = []
        while True:
            try:
                data = os.read(self.fd, 16384)
            except BlockingIOError:
                break
            except BrokenPipeError:
                # Records were overwritten before they were read; the next
                # read goes on from the oldest one left.
                self.lost += 1
                continue
            except OSError as error:
                self.error = f"/dev/kmsg: {error.strerror}"
                break
            if not data:
                break
            header, _, rest = data.decode("utf-8", errors="replace").partition(";")
            fields = header.split(",")
            try:
                seconds = int(fields[2]) / 1e6
            except (IndexError, ValueError):
                seconds = -1.0
            # Continuation lines (" KEY=value") follow the message.
            records.append((seconds, rest.split("\n", 1)[0]))
        return records

    def close(self) -> None:
        if self.fd is not None:
            os.close(self.fd)
            self.fd = None


def dump(out: pathlib.Path) -> int:
    log = KernelLog()
    records = log.read()
    log.close()
    with out.open("w") as handle:
        if log.error:
            handle.write(f"kmsg: {log.error}\n")
        for seconds, text in records:
            handle.write(f"[{seconds:12.6f}] {text}\n")
        if log.lost:
            handle.write(f"kmsg: records lost: {log.lost} times the reader fell behind the kernel\n")
    print(f"kernel log: {len(records)} records written to {out}"
          + (f", {log.lost} losses" if log.lost else "") + (f", {log.error}" if log.error else ""))
    return 0


# ------------------------------------------------------------------ probe


def probe() -> int:
    """mprotect(PROT_EXEC) on a page of the initial heap: refused under
    SELinux's targeted policy, with an `execheap` denial in the log."""
    result: dict = {"pid": os.getpid()}
    try:
        result["context"] = pathlib.Path("/proc/self/attr/current").read_text().strip("\0\n")
    except OSError as error:
        result["context"] = f"not readable: {error.strerror}"
    libc = ctypes.CDLL(None, use_errno=True)
    libc.malloc.restype = ctypes.c_void_p
    libc.malloc.argtypes = [ctypes.c_size_t]
    libc.mprotect.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int]
    pointer = libc.malloc(256)
    page = os.sysconf("SC_PAGE_SIZE")
    start = (pointer // page) * page
    heap = None
    with open("/proc/self/maps") as handle:
        for line in handle:
            low, high = (int(part, 16) for part in line.split()[0].split("-"))
            if low <= start < high:
                heap = line.strip()
                break
    result["mapping"] = heap
    result["on_initial_heap"] = bool(heap and heap.endswith("[heap]"))
    done = libc.mprotect(ctypes.c_void_p(start), page, 7)       # read, write, execute
    if done == 0:
        result["mprotect"] = "allowed"
        libc.mprotect(ctypes.c_void_p(start), page, 3)          # back to read and write
    else:
        code = ctypes.get_errno()
        result["mprotect"] = f"refused ({errno.errorcode.get(code, code)})"
    print(json.dumps(result))
    return 0


# ---------------------------------------------------------------- analyse


def parse(path: pathlib.Path) -> list[tuple[float, str]]:
    records = []
    for line in path.read_text(errors="replace").splitlines():
        match = re.match(r"\[\s*(-?[0-9.]+)\]\s?(.*)", line)
        if match:
            records.append((float(match.group(1)), match.group(2)))
        else:
            records.append((-1.0, line))
    return records


def analyse(options: argparse.Namespace) -> int:
    records = parse(options.kmsg) if options.kmsg.is_file() else []
    # Where enforcing began and ended, by the audit records setenforce writes.
    window = "before enforcing"
    changes = []
    counted: Counter = Counter()
    first_seen: dict = {}
    losses, in_use = [], []
    for seconds, text in records:
        status = STATUS.search(text)
        if status:
            changes.append({"seconds": seconds, "enforcing": int(status.group(1)), "old": int(status.group(2))})
            window = "while enforcing" if status.group(1) == "1" else "after enforcing"
            continue
        if any(marker in text for marker in LOSSES):
            losses.append(f"[{seconds:.6f}] {text}"[:300])
        if IN_USE in text:
            in_use.append({"seconds": seconds, "text": text[:160]})
        match = AVC.search(text)
        if not match:
            continue
        fields = dict(FIELD.findall(match.group(3)))
        key = (window, match.group(1), " ".join(sorted(match.group(2).split())),
               *(fields.get(name, "").strip('"') for name in KEY_FIELDS))
        counted[key] += 1
        first_seen.setdefault(key, seconds)
    rows = []
    for key, count in sorted(counted.items(), key=lambda item: (item[0][0] != "while enforcing", -item[1])):
        window_name, verdict, perms, comm, name, scontext, tcontext, tclass, permissive = key
        rows.append({"window": window_name, "verdict": verdict, "permissions": perms, "comm": comm, "name": name,
                     "scontext": scontext, "tcontext": tcontext, "tclass": tclass, "permissive": permissive,
                     "count": count, "first_seconds": first_seen[key]})
    probes = []
    for path in options.probe or []:
        try:
            probes.append({"file": pathlib.Path(path).name, **json.loads(pathlib.Path(path).read_text())})
        except (OSError, json.JSONDecodeError) as error:
            probes.append({"file": pathlib.Path(path).name, "error": str(error)})

    def is_probe(row: dict) -> bool:
        return row["permissions"] == "execheap" and row["tclass"] == "process" and row["verdict"] == "denied"

    enforcing_rows = [row for row in rows if row["window"] == "while enforcing" and row["verdict"] == "denied"]
    probe_rows = [row for row in enforcing_rows if is_probe(row)]
    other_rows = [row for row in enforcing_rows if not is_probe(row)]
    probes_refused = [item for item in probes if str(item.get("mprotect", "")).startswith("refused")]
    probes_caught = sum(row["count"] for row in probe_rows if row["permissive"] == "0")
    dropped_to_permissive = [change for change in changes if change["enforcing"] == 0 and change["old"] == 1]
    state = options.state
    if state == "enforcing":
        verified = (options.start_mode == "Enforcing" and options.end_mode == "Enforcing" and len(changes) >= 1
                    and not dropped_to_permissive and probes and len(probes_refused) == len(probes)
                    and probes_caught >= len(probes))
        if verified:
            line = "SELinux: enforcing (verified)"
        else:
            why = []
            if options.end_mode != "Enforcing":
                why.append(f"getenforce said {options.end_mode!r} at the end")
            if dropped_to_permissive:
                why.append("enforcing was switched off during the measurement")
            if not changes:
                why.append("no audit record of the switch to enforcing was found in the log")
            if len(probes_refused) != len(probes) or not probes:
                why.append("the execheap probe was not refused every time")
            if probes_caught < len(probes):
                why.append(f"the log holds {probes_caught} of the probe's {len(probes)} denials, "
                           "so the absence of other denials is not proven")
            line = "SELinux: enforcing, NOT verified: " + "; ".join(why)
    else:
        line = f"SELinux: {state}"
    summary = {
        "line": line, "state": state, "start_mode": options.start_mode, "end_mode": options.end_mode,
        "enforcing_changes": changes, "kmsg_records": len(records),
        "denials_while_enforcing": sum(row["count"] for row in other_rows),
        "distinct_denials_while_enforcing": len(other_rows),
        "denials_before_enforcing": sum(row["count"] for row in rows
                                        if row["window"] == "before enforcing" and row["verdict"] == "denied"),
        "probes": probes, "probe_denials_logged": probes_caught, "logging_losses": losses,
        "overlay_in_use_warnings": in_use, "avc": rows[:400],
    }
    options.out.write_text(json.dumps(summary, indent=1))
    with options.avc.open("w") as handle:
        handle.write(f"{line}\n")
        handle.write(f"denials while enforcing, apart from the probe: {summary['denials_while_enforcing']} "
                     f"({summary['distinct_denials_while_enforcing']} distinct)\n")
        handle.write(f"probe denials found in the log: {probes_caught} of {len(probes)} probes\n")
        handle.write(f"logging losses: {len(losses)}\n\n")
        for row in rows:
            handle.write(f"{row['count']:6d}x [{row['window']}] {row['verdict']} {{ {row['permissions']} }} "
                         f"comm={row['comm']} name={row['name']} scontext={row['scontext']} "
                         f"tcontext={row['tcontext']} tclass={row['tclass']} permissive={row['permissive']} "
                         f"(first at {row['first_seconds']:.3f} s)\n")
        for text in losses:
            handle.write(f"LOSS {text}\n")
    print(line)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("dump").add_argument("out", type=pathlib.Path)
    commands.add_parser("probe")
    analysis = commands.add_parser("analyse")
    analysis.add_argument("--kmsg", required=True, type=pathlib.Path)
    analysis.add_argument("--avc", required=True, type=pathlib.Path)
    analysis.add_argument("--out", required=True, type=pathlib.Path)
    analysis.add_argument("--state", required=True)
    analysis.add_argument("--start-mode", default="")
    analysis.add_argument("--end-mode", default="")
    analysis.add_argument("--probe", action="append")
    options = parser.parse_args()
    if options.command == "dump":
        return dump(options.out)
    if options.command == "probe":
        return probe()
    return analyse(options)


if __name__ == "__main__":
    sys.exit(main())
