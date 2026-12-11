#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Runs the windiff check programs and records what each check observed.

    run.py --bin DIR --root ROOT --out results.json --label NAME
           [--wine WINE [--wineserver WINESERVER]] [--repeat 2] [--timeout 120] [--only prog.group,...]

DIR holds the programs checks/build.sh made (manifest.txt names them). ROOT
is the directory that is drive C: for the programs: `C:\\` on Windows, the
prefix's drive_c under Wine. The programs are copied to ROOT/wdbin and each
group runs in a fresh ROOT/wd/<prog>-<group>, so that every path a check
sees is the same string on every machine.

With --wine the programs are started through that Wine (WINEPREFIX must be
set); without it they are started directly, which is what the Windows job
does. Every group is run --repeat times; a check whose value changes between
runs on one machine is marked unstable and is not compared. A group that hit
the time limit is not run again (one hang costs one --timeout, not two).

Each program is started through wdlaunch.exe, which gives it a console
without a window and a job that is closed when the launcher is killed.

The output is one JSON document:
  {"label", "platform", "groups": {"prog.group": {"status", "rc", "seconds"}},
   "checks": {"prog.group.check": {"v": "...", "unstable": false}}}
status is ok, crash (the program ended without finishing the group; rc is
its exit code; "crash_after" is the last check it reported before an
unhandled exception, from the line wd.h prints then) or timeout. Standard
error of every run, and of each program's --list, is kept under <out>.logs/.

A program's checks are named after what the program passes to wd_main, not
after its file: the console program is wdcon.exe (a file called con.exe is
the CON device under Wine's pre-Windows-11 rule, run 48320467667) and its
checks, groups, logs and scratch directories are still "con".
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import platform
import shutil
import subprocess
import sys
import time

# Program file -> the name its checks carry (see the docstring).
NAMES = {"wdcon.exe": "con"}


def name_of(prog: str) -> str:
    return NAMES.get(prog.lower(), prog[:-4])


def helper(cmd: list[str], timeout: int = 60) -> None:
    """Runs a housekeeping command that must never hang the run.

    Its output goes nowhere: a program it starts in the background (a
    persistent wineserver) would otherwise hold our pipe open for ever.
    """
    try:
        subprocess.run(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                       timeout=timeout)
    except (OSError, subprocess.TimeoutExpired):
        pass


def remove_tree(path: pathlib.Path) -> None:
    if not path.exists():
        return
    target = "\\\\?\\" + str(path) if os.name == "nt" else str(path)

    def on_error(func, name, _exc):
        try:
            os.chmod(name, 0o700)
            func(name)
        except OSError:
            pass

    shutil.rmtree(target, onerror=on_error)
    if path.exists() and os.name == "nt":
        helper(["cmd", "/c", "rd", "/s", "/q", target], 300)
    elif path.exists():
        helper(["chmod", "-R", "u+rwx", str(path)], 300)
        shutil.rmtree(str(path), ignore_errors=True)


class Runner:
    def __init__(self, args):
        self.args = args
        self.root = pathlib.Path(args.root)
        self.bin = self.root / "wdbin"
        self.scratch = self.root / "wd"
        self.logs = pathlib.Path(str(args.out) + ".logs")
        self.logs.mkdir(parents=True, exist_ok=True)
        self.server = args.wineserver or ((args.wine or "") + "server")
        remove_tree(self.bin)
        shutil.copytree(args.bin, self.bin)
        remove_tree(self.scratch)
        self.scratch.mkdir(parents=True)

    def command(self, prog: str, *rest: str) -> list[str]:
        launcher, target = "C:\\wdbin\\wdlaunch.exe", "C:\\wdbin\\" + prog
        if self.args.wine:
            return [self.args.wine, launcher, target, *rest]
        return [launcher, target, *rest]

    def run(self, prog: str, rest: list[str], cwd: pathlib.Path, timeout: int):
        kwargs = {}
        if os.name == "nt":
            kwargs["creationflags"] = 0x00000008  # DETACHED_PROCESS: the launcher makes the console
        started = time.time()
        proc = subprocess.Popen(self.command(prog, *rest), cwd=str(cwd), stdin=subprocess.DEVNULL,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, **kwargs)
        try:
            out, err = proc.communicate(timeout=timeout)
            status = None
        except subprocess.TimeoutExpired:
            proc.kill()
            if self.args.wine:
                helper([self.server, "-k"])
            try:
                out, err = proc.communicate(timeout=30)
            except subprocess.TimeoutExpired:
                out, err = b"", b""
            status = "timeout"
            if self.args.wine:
                helper([self.server, "-p"])
        return status, proc.returncode, out, err, time.time() - started

    def groups(self, prog: str):
        status, rc, out, err, _secs = self.run(prog, ["--list"], self.scratch, 120)
        name = name_of(prog)
        (self.logs / f"{name}.list.stderr.txt").write_bytes(err[-400000:])
        (self.logs / f"{name}.list.stdout.txt").write_bytes(out[-400000:])
        names = [line.strip() for line in out.decode(errors="replace").splitlines() if line.strip()]
        return names, status, rc

    def group(self, prog: str, group: str, rep: int):
        name = name_of(prog)
        cwd = self.scratch / f"{name}-{group}"
        remove_tree(cwd)
        cwd.mkdir(parents=True)
        status, rc, out, err, secs = self.run(prog, ["--run", group], cwd, self.args.timeout)
        (self.logs / f"{name}.{group}.{rep}.stderr.txt").write_bytes(err[-400000:])
        (self.logs / f"{name}.{group}.{rep}.stdout.txt").write_bytes(out[-2000000:])
        checks: dict[str, str] = {}
        done = False
        crash = None
        for line in out.decode("utf-8", errors="replace").splitlines():
            line = line.strip()
            if not line.startswith("{"):
                continue
            try:
                record = json.loads(line)
            except ValueError:
                continue
            if "done" in record:
                done = True
            elif "crash" in record:
                crash = record
            elif "id" in record:
                key, n = record["id"], 2
                while key in checks:
                    key = f"{record['id']}#{n}"
                    n += 1
                checks[key] = record.get("v", "")
        if status is None:
            status = "ok" if done and rc == 0 else "crash"
        remove_tree(cwd)
        info = {"status": status, "rc": rc, "seconds": round(secs, 2)}
        if crash:
            info["exception"] = str(crash.get("crash", ""))
            info["crash_after"] = str(crash.get("after", ""))
        return info, checks


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--root", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--label", required=True)
    ap.add_argument("--wine")
    ap.add_argument("--wineserver")
    ap.add_argument("--repeat", type=int, default=2)
    ap.add_argument("--timeout", type=int, default=120)
    ap.add_argument("--only", default="")
    args = ap.parse_args()

    runner = Runner(args)
    only = {item for item in args.only.split(",") if item}
    programs = [line.strip() for line in (pathlib.Path(args.bin) / "manifest.txt").read_text().splitlines() if line.strip()]
    result = {"label": args.label,
              "platform": {"system": platform.system(), "release": platform.release(), "version": platform.version(),
                           "machine": platform.machine(), "python": platform.python_version(),
                           "wine": args.wine or ""},
              "groups": {}, "checks": {}}
    out = pathlib.Path(args.out)

    def save() -> None:
        # After every group, so that a job stopped by its time limit still
        # leaves what was measured until then.
        # On Windows the virus scanner may hold a new file for a moment, so a
        # rename that fails is tried again and then replaced by a plain write.
        text = json.dumps(result, indent=1, sort_keys=True, ensure_ascii=False)
        partial = out.with_name(out.name + ".part")
        for _attempt in range(5):
            try:
                partial.write_text(text, encoding="utf-8")
                os.replace(partial, out)
                return
            except OSError:
                time.sleep(0.5)
        out.write_text(text, encoding="utf-8")

    for prog in programs:
        name = name_of(prog)
        names, status, rc = runner.groups(prog)
        if not names:
            result["groups"][name + ".(list)"] = {"status": status or "crash", "rc": rc, "seconds": 0}
            print(f"{prog}: could not list its groups (rc={rc}, status={status or 'crash'}; "
                  f"stderr in {name}.list.stderr.txt)", flush=True)
            save()
            continue
        for group in names:
            full = f"{name}.{group}"
            if only and full not in only and name not in only:
                continue
            runs = []
            for rep in range(args.repeat):
                runs.append(runner.group(prog, group, rep))
                if runs[-1][0]["status"] == "timeout":
                    break
            info, checks = runs[0]
            info["statuses"] = [r[0]["status"] for r in runs]
            # the worst status of the repeats is the group's status
            for status in ("timeout", "crash"):
                if status in info["statuses"]:
                    info["status"] = status
            unstable = 0
            for key, value in checks.items():
                differs = any(other[1].get(key) != value for other in runs[1:])
                unstable += differs
                result["checks"][key] = {"v": value, "unstable": differs}
            for other in runs[1:]:
                for key, value in other[1].items():
                    if key not in checks:
                        result["checks"][key] = {"v": value, "unstable": True}
                        unstable += 1
            info["checks"] = len(checks)
            info["unstable"] = unstable
            result["groups"][full] = info
            print(f"{full}: {info['status']} rc={info['rc']} checks={len(checks)} unstable={unstable} "
                  f"{info['seconds']}s", flush=True)
            save()
    save()
    total = len(result["checks"])
    bad = sum(1 for g in result["groups"].values() if g["status"] != "ok")
    print(f"{args.label}: {total} checks in {len(result['groups'])} groups; {bad} groups did not finish")
    return 0


if __name__ == "__main__":
    sys.exit(main())
