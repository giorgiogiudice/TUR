#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Batch scoring of one device: the suite drivers once, then every candidate,
each candidate against its own freshly started emulated device.

  score_all.py run --device ID --out DIR [--user drvsynth] [--suite-user drvsynth-ref]
                   [--command-timeout S] [--budget S] [--deadline S] [--quiet]
  score_all.py summary --out DIR [--quiet]      the public Markdown summary

Runs as root after the workflow has put the device's sealed directory at
tests/experiments/drvsynth/sealed/ (root's, mode 0700). It holds no
protocol knowledge: the device's manifest names the emulator, its fresh
arguments, the scorer and the suite drivers (bench/manifest.py).

  1. Suite: one fresh device; the suite drivers' directories (manifest
     "suite", paths in the sealed directory) are copied to /opt/drvsynth/drivers/
     with their layout and each driver is scored as --suite-user; then
     `scorer validate` (the suite must tell them apart). The copies are
     deleted before any candidate runs.
  2. Every candidates/ID/RUN/ holding the manifest's "program", in sorted
     order: a new fresh device, the candidate's regular files (no links)
     copied to /opt/drvsynth/drivers/candidate-RUN/ (0700, --user's), scored
     as --user under the name candidate-RUN.

If the manifest has "extra_unit_args", every driver first runs the
scorer's `unit` on one more fresh device with those arguments (one for the
suite's drivers together, one for each candidate), under the same rules; a
driver whose `unit` did not finish is recorded with that error and is not
scored.

After every unit the device is unplugged, the unit's users' processes are
killed and their files in /tmp, /var/tmp, /dev/shm and their home removed,
so no candidate sees the suite's drivers or another candidate's leftovers.

Limits: --command-timeout for any single command (a scorer run, the
device's start-up, validate); --budget for one driver's scoring; --deadline
for the whole batch (units that would start after it are recorded as not
scored). A driver that crashes, hangs or times out is recorded and the
batch goes on.

Output, written as soon as each run is scored (so a timeout keeps what was
done): DIR/runs/NAME.json (status, features passed, total, seconds),
DIR/summary.json; the scorer's own reports in DIR/detail/ and every log in
DIR/logs/ (sealed: they name features and values). --quiet prints only
counts: for a sealed device, standard output is the public log.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import pwd
import re
import shutil
import signal
import stat
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
BENCH = HERE.parent
SEALED = BENCH / "sealed"
DRIVERS = pathlib.Path("/opt/drvsynth/drivers")
RUN_NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$")
sys.path.insert(0, str(HERE))
import manifest  # noqa: E402


def _terminate(signum, _frame):
    raise SystemExit(128 + signum)


class Batch:
    def __init__(self, args: argparse.Namespace) -> None:
        self.args = args
        self.m = manifest.load(args.device)
        self.out = pathlib.Path(args.out)
        for sub in ("runs", "detail", "logs"):
            (self.out / sub).mkdir(parents=True, exist_ok=True)
        os.chmod(self.out, 0o700)
        self.started = time.monotonic()
        self.summary = {"device": self.m["id"], "features": self.m["features"], "suite_valid": None,
                        "suite": {}, "candidates": {}}
        self.emulator: subprocess.Popen | None = None

    # ------------------------------------------------------------ output
    def say(self, line: str, public: bool = True) -> None:
        if public or not self.args.quiet:
            print(line, flush=True)

    def save(self) -> None:
        (self.out / "summary.json").write_text(json.dumps(self.summary, indent=2) + "\n")

    def record(self, name: str, kind: str, status: str, seconds: float, exit_code=None) -> dict:
        passed = total = None
        report = self.out / "detail" / f"score-{name}.json"
        if status == "scored" and report.is_file():
            r = json.loads(report.read_text())
            passed, total = r.get("passed"), r.get("total")
        elif status == "scored":
            status = "error: no report"
        run = {"name": name, "kind": kind, "status": status, "passed": passed, "total": total,
               "seconds": round(seconds, 1), "exit": exit_code}
        (self.out / "runs" / f"{name}.json").write_text(json.dumps(run, indent=2) + "\n")
        self.summary["suite" if kind == "suite" else "candidates"][name] = run
        self.save()
        return run

    def left(self) -> float:
        return self.args.deadline - (time.monotonic() - self.started)

    # ------------------------------------------------------------ the device
    def plug(self, unit: str, users: list[str], device_args: list[str] | None = None) -> str | None:
        run_dir = self.out / f"run-{unit}"
        run_dir.mkdir(mode=0o700)
        args = manifest.expand(device_args or self.m["fresh_args"])
        (self.out / "logs" / f"{unit}.device-args").write_text(" ".join(args) + "\n")
        self.say(f"fresh device for {unit}: {' '.join(args)}", public=False)
        log = open(self.out / "logs" / f"{unit}.emulator.out", "wb")
        self.emulator = subprocess.Popen(
            [sys.executable, "-I", str(SEALED / self.m["emulator"]), "run", "--log-dir", str(run_dir),
             "--control", str(run_dir / "world.sock"), *args],
            stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        log.close()
        deadline = time.monotonic() + min(90, self.args.command_timeout)
        while time.monotonic() < deadline and not (run_dir / "ready").exists():
            if self.emulator.poll() is not None:
                break
            time.sleep(0.5)
        time.sleep(0.2)
        try:
            node = json.loads((run_dir / "ready").read_text())["node"]
        except (OSError, ValueError, KeyError):
            return None
        for user in users:
            self.cmd(["setfacl", "-m", f"u:{user}:rw", node], 30)
        if not self.args.quiet:
            self.cmd(["lsusb", "-d", self.m["vid_pid"]], 30, show=True)
        return str(run_dir)

    def unplug(self, unit: str, users: list[str]) -> None:
        if self.emulator and self.emulator.poll() is None:
            try:
                os.killpg(self.emulator.pid, signal.SIGTERM)
                self.emulator.wait(timeout=15)
            except (ProcessLookupError, subprocess.TimeoutExpired):
                try:
                    os.killpg(self.emulator.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                self.emulator.wait(timeout=10)
        self.emulator = None
        (self.out / f"run-{unit}" / "world.sock").unlink(missing_ok=True)
        for user in users:
            self.clean_user(user)
        for path in list(DRIVERS.glob("*")) + list(pathlib.Path("/tmp").glob("drvsynth-score-*")):
            shutil.rmtree(path, ignore_errors=True)

    def clean_user(self, user: str) -> None:
        self.cmd(["pkill", "-KILL", "-u", user], 30)
        for _ in range(20):
            if subprocess.run(["pgrep", "-u", user], capture_output=True).returncode != 0:
                break
            time.sleep(0.25)
        home = pwd.getpwnam(user).pw_dir
        for where in ("/tmp", "/var/tmp", "/dev/shm"):
            self.cmd(["find", where, "-xdev", "-mindepth", "1", "-user", user, "-delete"], 60)
        self.cmd(["find", home, "-mindepth", "1", "-delete"], 60)

    # ------------------------------------------------------------ running
    def cmd(self, argv: list[str], timeout: float, show: bool = False, log: pathlib.Path | None = None):
        try:
            if log is not None:
                with open(log, "ab") as f:
                    p = subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=f, stderr=subprocess.STDOUT,
                                       timeout=timeout, start_new_session=True)
            else:
                p = subprocess.run(argv, stdin=subprocess.DEVNULL, capture_output=not show, timeout=timeout)
            return p.returncode
        except subprocess.TimeoutExpired:
            return "timeout"

    def install(self, src_dir: pathlib.Path, name: str, user: str) -> pathlib.Path:
        """Regular files and directories only (a committed symlink is never followed)."""
        dest = DRIVERS / name
        DRIVERS.mkdir(parents=True, exist_ok=True)
        os.chmod(DRIVERS, 0o755)
        entry = pwd.getpwnam(user)
        for root, dirs, files in os.walk(src_dir, followlinks=False):
            rel = pathlib.Path(root).relative_to(src_dir)
            (dest / rel).mkdir(parents=True, exist_ok=True)
            for f in files:
                s = pathlib.Path(root) / f
                st = os.lstat(s)
                if stat.S_ISREG(st.st_mode):
                    shutil.copyfile(s, dest / rel / f)
        for root, dirs, files in os.walk(dest):
            for p in [root, *(os.path.join(root, f) for f in files)]:
                os.chown(p, entry.pw_uid, entry.pw_gid)
        os.chmod(dest, 0o700)
        return dest

    def scorer(self, command: str, name: str, program: pathlib.Path, user: str, run_dir: str, log: pathlib.Path):
        timeout = max(1.0, min(self.args.command_timeout, self.args.budget, self.left()))
        return self.cmd([sys.executable, "-I", str(SEALED / self.m["scorer"]), command, "--name", name,
                         "--program", str(program), "--run-dir", run_dir,
                         "--handoff", str(BENCH / "devices" / self.m["id"] / "handoff"),
                         "--out", str(self.out / "detail"), "--user", user], timeout, log=log)

    def extra_unit(self, unit: str, user: str, drivers: list[tuple]) -> dict[str, str]:
        """The scorer's `unit` for each (name, its source directory, where that is installed under DRIVERS,
        its program there), on one more fresh device; returns {name: error} of those that did not finish."""
        if not self.m.get("extra_unit_args"):
            return {}
        errors, users = {}, [user]
        run_dir = self.plug(unit, users, self.m["extra_unit_args"])
        try:
            for src, dest in sorted({(d[1], d[2]) for d in drivers}):
                self.install(src, dest, user)
            for name, _src, _dest, program in drivers:
                if run_dir is None:
                    errors[name] = "error: the extra unit did not start"
                    continue
                rc = self.scorer("unit", name, DRIVERS / program, user, run_dir,
                                 self.out / "logs" / f"{name}.unit.log")
                if rc != 0:
                    errors[name] = "timeout on the extra unit" if rc == "timeout" else "error on the extra unit"
        finally:
            self.unplug(unit, users)
        return errors

    def score(self, name: str, kind: str, program: pathlib.Path, user: str, run_dir: str) -> dict:
        log = self.out / "logs" / f"{name}.score.log"
        t = time.monotonic()
        rc = self.scorer("run", name, program, user, run_dir, log)
        status = "scored" if rc == 0 else ("timeout" if rc == "timeout" else "error")
        run = self.record(name, kind, status, time.monotonic() - t, rc)
        if not self.args.quiet:
            print(log.read_text(errors="replace"), flush=True)
        return run

    def suite(self) -> None:
        users = [self.args.suite_user]
        failed = self.extra_unit("suite-extra-unit", self.args.suite_user, [
            (name, SEALED / rel.split("/")[0], rel.split("/")[0], rel) for name, rel in self.m["suite"].items()])
        run_dir = self.plug("suite", users)
        try:
            # The suite's directories keep their layout under DRIVERS (c0's
            # wrong drivers load ../../reference/gadget.py).
            for top in sorted({rel.split("/")[0] for rel in self.m["suite"].values()}):
                self.install(SEALED / top, top, self.args.suite_user)
            for name, rel in self.m["suite"].items():
                if run_dir is None:
                    self.record(name, "suite", "error: the device did not start", 0)
                    continue
                if name in failed:
                    self.record(name, "suite", failed[name], 0)
                    continue
                self.score(name, "suite", DRIVERS / rel, self.args.suite_user, run_dir)
        finally:
            self.unplug("suite", users)
        rc = self.cmd([sys.executable, "-I", str(SEALED / self.m["scorer"]), "validate",
                       "--out", str(self.out / "detail")], min(120, self.args.command_timeout),
                      log=self.out / "logs" / "validate.log")
        self.summary["suite_valid"] = rc == 0
        self.save()
        self.say(f"suite drivers scored: {len(self.m['suite'])}; suite valid: {'yes' if rc == 0 else 'no'}")

    def candidates(self) -> None:
        root = BENCH / "candidates" / self.m["id"]
        runs = sorted(p for p in root.iterdir() if p.is_dir()) if root.is_dir() else []
        self.say(f"candidates: {len(runs)}")
        for i, run in enumerate(runs, 1):
            name = f"candidate-{run.name}"
            if not RUN_NAME.match(run.name):
                self.record(f"candidate-{i:03d}", "candidate", "error: unusable directory name", 0)
                continue
            program = run / self.m["program"]
            if not program.is_file() or program.is_symlink():
                self.record(name, "candidate", f"error: no {self.m['program']}", 0)
                continue
            if self.left() < 60:
                self.record(name, "candidate", "not scored: out of time", 0)
                continue
            users = [self.args.user]
            failed = self.extra_unit(f"{name}-extra-unit", self.args.user,
                                     [(name, run, name, f"{name}/{self.m['program']}")])
            run_dir = self.plug(name, users) if not failed else None
            try:
                if failed:
                    r = self.record(name, "candidate", failed[name], 0)
                elif run_dir is None:
                    r = self.record(name, "candidate", "error: the device did not start", 0)
                else:
                    dest = self.install(run, name, self.args.user)
                    r = self.score(name, "candidate", dest / self.m["program"], self.args.user, run_dir)
            finally:
                self.unplug(name, users)
            self.say(f"[{i}/{len(runs)}] {name}: {r['status']}"
                     + (f", {r['passed']} of {r['total']} features" if r["passed"] is not None else ""))


def summary(out: pathlib.Path, quiet: bool) -> str:
    path = out / "summary.json"
    if not path.is_file():
        return "### Scoring\n\nNo scoring results were written.\n"
    s = json.loads(path.read_text())
    valid = {True: "yes", False: "no", None: "not decided (the suite did not finish)"}[s["suite_valid"]]
    cands = s["candidates"]
    scored = [r for r in cands.values() if r["passed"] is not None]
    lines = [f"### Scoring of device {s['device']}", "", f"- Suite valid: **{valid}**",
             f"- Candidates scored: **{len(scored)}** of {len(cands)}", ""]
    if cands:
        lines += ["| Candidate | Features passed |", "|---|---|"]
        for name, r in sorted(cands.items()):
            got = f"{r['passed']} of {r['total']}" if r["passed"] is not None else r["status"]
            lines.append(f"| {name} | {got} |")
        lines.append("")
    if not quiet:
        for f in sorted((out / "detail").glob("score-*.md")):
            lines += [f.read_text(), ""]
        v = out / "detail" / "validation.md"
        if v.is_file():
            lines.append(v.read_text())
    return "\n".join(lines) + "\n"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)
    r = sub.add_parser("run")
    r.add_argument("--device", required=True)
    r.add_argument("--out", required=True)
    r.add_argument("--user", default="drvsynth")
    r.add_argument("--suite-user", default="drvsynth-ref")
    r.add_argument("--command-timeout", type=float, default=600)
    r.add_argument("--budget", type=float, default=420)
    r.add_argument("--deadline", type=float, default=2400)
    r.add_argument("--quiet", action="store_true")
    s = sub.add_parser("summary")
    s.add_argument("--out", required=True)
    s.add_argument("--quiet", action="store_true")
    args = ap.parse_args()
    if args.command == "summary":
        sys.stdout.write(summary(pathlib.Path(args.out), args.quiet))
        return 0
    if os.geteuid() != 0:
        print("run as root", file=sys.stderr)
        return 2
    for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(sig, _terminate)
    batch = Batch(args)
    batch.suite()
    batch.candidates()
    return 0 if batch.summary["suite_valid"] else 1


if __name__ == "__main__":
    sys.exit(main())
