#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Capture sessions of the driver-synthesis test bench.

Runs as root inside the throw-away Fedora 45 container of the capture job,
after the emulated device has been plugged in on the runner (its "world"
socket and ready file are mounted at --run-dir). The device's own sessions,
Windows program and driver package are named by its session script
(--device-sessions, kept with the device's sealed material; see
bench/steps.py). It

  1. puts the patched Wine modules over the container's Wine and installs
     the KMDF runtime and the device's Windows driver package into a Wine
     prefix, as the windows-drivers experiment does (kmdf_harness.py);
  2. runs the device's scripted sessions: for each, usbmon records every USB
     transfer of the device (pcapng, plus a readable text form) while the
     device's Windows program is run once per user action, as the
     unprivileged user, and the "world" (room temperature, button presses)
     is changed between and during actions;
  3. writes, beside each capture, the timeline of what the user did and
     what the program showed, in user terms only;
  4. checks every action's output and the device's resulting state, which
     is the proof that the Windows driver works.

Output: --out (the captures and timelines for the hand-off bundle) and
--evidence (logs, results.json, results.md). Exit status non-zero when the
harness failed or any check failed: captures are only handed off when the
Windows side did everything their timelines say.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import pathlib
import shutil
import subprocess
import sys
import time
import traceback

HERE = pathlib.Path(__file__).resolve().parent
TESTS = HERE.parents[2]
sys.path.insert(0, str(HERE))
import usbmon  # noqa: E402
from steps import Step  # noqa: E402
from world import World  # noqa: E402

_spec = importlib.util.spec_from_file_location("kmdf_harness", TESTS / "windows-drivers" / "kmdf" / "kmdf_harness.py")
kh = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(kh)
twd = kh.twd


def load_device(path: str):
    """The device's session script (SESSIONS, PROGRAM, DRIVER_INF, DRIVER_LOG_STEPS)."""
    spec = importlib.util.spec_from_file_location("device_sessions", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module

SPDX_MD = "<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->"
# The capture tool's name in c0's pcapng headers (its committed captures
# have it). A sealed device's bundle (--neutral) names nothing that points
# at this repository: no licence line naming it, a neutral tool name.
LEGACY_APPLICATION = "TUR drvsynth test bench (usbmon)"
# The driver host's log: plug-and-play, loading, the drivers' own prints.
DEBUG_HOST = "+wdfldr,+plugplay,+loaddll,+seh,warn+debugstr,err+all,fixme+all"


# ---------------------------------------------------------------- running

class Bench:
    def __init__(self, args: argparse.Namespace) -> None:
        self.args = args
        self.dev = load_device(args.device_sessions)
        self.spdx_md = [] if args.neutral else [SPDX_MD]
        self.application = usbmon.APPLICATION if args.neutral else LEGACY_APPLICATION
        self.build = pathlib.Path(args.build).resolve()
        self.out = pathlib.Path(args.out)
        (self.out / "captures").mkdir(parents=True, exist_ok=True)
        self.h = twd.Harness(argparse.Namespace(build=args.build, evidence=args.evidence, user=args.user,
                                                hid_log=""))
        self.h.prefixes.mkdir(parents=True, exist_ok=True)
        os.chown(self.h.prefixes, self.h.uid, self.h.gid)
        self.k = kh.Kmdf(self.h, self.build)
        self.world = World(str(pathlib.Path(args.run_dir) / "world.sock"))
        self.device = json.loads((pathlib.Path(args.run_dir) / "ready").read_text())
        self.index: list[dict] = []
        self.counter = 0

    def overlay(self, sc) -> None:
        pe = kh.wine_pe_dir()
        for name, where in (("ntoskrnl.exe", pe), ("wdfldr.sys", pe), ("wineusb.sys", pe),
                            ("wineusb.so", pe.parent / "x86_64-unix")):
            shutil.copy2(self.build / name, where / name)
            sc.check(f"overlay-{name}", kh.sha256(where / name) == kh.sha256(self.build / name), str(where / name))

    def run_program(self, sc, name: str, args: list[str], step: Step, timeline: list, t0: float):
        gadget = str(self.build / self.dev.PROGRAM)
        if not step.events:
            rc = self.h.wine(sc, name, [gadget, *args], twd.DEBUG_QUIET, timeout=90)
            return rc
        proc = self.h.wine(sc, name, [gadget, *args], twd.DEBUG_QUIET, background=True)
        err = sc.dir / f"{name}.err"
        deadline = time.monotonic() + 40
        while time.monotonic() < deadline and "listening for" not in twd.read(err):
            if proc.poll() is not None:
                break
            time.sleep(0.05)
        started = time.time()
        for delay, what, say in step.events:
            time.sleep(max(0.0, started + delay - time.time()))
            at = time.time()
            if "press" in what:
                delivered = self.world.press(*what["press"])
                sc.check(f"{name}:event-delivered", delivered, say)
            else:
                self.world.set(**what)
            timeline.append({"at": round(at - t0, 3), "did": say})
        try:
            return proc.wait(timeout=60)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
            return "timeout"

    def output(self, sc, name: str) -> list[str]:
        lines = twd.read(sc.dir / f"{name}.out").splitlines()
        return [l for l in lines[1:] if not l.startswith("(killed after")]

    def session(self, sc, number: int, title: str, steps: list[Step], boot: bool) -> None:
        stem = f"session-{number:02d}"
        pcap = self.out / "captures" / f"{stem}.pcapng"
        cap = usbmon.Capture(self.device["bus"], self.device["dev"], str(pcap), self.application).start()
        t0 = cap.started_at
        timeline: list[dict] = []
        time.sleep(0.5)
        if boot:
            a = time.time()
            self.h.boot(sc, "boot", DEBUG_HOST)
            time.sleep(5)
            timeline.append({"from": round(a - t0, 3), "to": round(time.time() - t0, 3),
                             "did": "started the computer with the gadget plugged in (Windows loaded its driver)",
                             "shown": []})
        for i, step in enumerate(steps, 1):
            self.counter += 1
            name = f"{stem}-{i:02d}-{step.args[0]}"
            if step.world:
                self.world.set(**step.world)
            args = list(step.args)
            if step.image:
                path = sc.dir / f"{name}.image.txt"
                path.write_text("\n".join(step.image) + "\n")
                os.chmod(path, 0o644)
                args.append(self.h.winpath(path))
            a = time.time()
            entry = {"from": round(a - t0, 3), "did": step.say}
            if step.image:
                entry["picture"] = step.image
            timeline.append(entry)
            rc = self.run_program(sc, name, args, step, timeline, t0)
            entry["to"] = round(time.time() - t0, 3)
            lines = self.output(sc, name)
            entry["shown"] = lines
            state = self.world.state()
            if step.check:
                ok, detail = step.check(lines, state)
            else:
                ok, detail = lines == step.expect, f"{lines!r}" + ("" if lines == step.expect else f" expected {step.expect!r}")
            sc.check(f"{name}:output", ok and rc == step.exit, f"exit {rc}; {detail}")
            if step.state:
                bad = {k: (state.get(k), v) for k, v in step.state.items() if state.get(k) != v}
                sc.check(f"{name}:device-state", not bad, f"device {bad}" if bad else f"device has {step.state}")
            if step.image:
                shown = state.get("picture")
                sc.check(f"{name}:device-picture", shown == self.dev.as_matrix(step.image), f"device shows {shown}")
            time.sleep(0.7)
        packets = cap.stop()
        sc.check(f"{stem}:captured", packets > 0 and not cap.error, f"{packets} packets{' ' + cap.error if cap.error else ''}")
        (self.out / "captures" / f"{stem}.txt").write_text(usbmon.text(str(pcap), t0, f"{stem}.pcapng",
                                                                       spdx=not self.args.neutral))
        self.write_timeline(stem, number, title, timeline, packets)

    def write_timeline(self, stem: str, number: int, title: str, timeline: list, packets: int) -> None:
        doc = {"session": number, "title": title, "capture": f"{stem}.pcapng", "text": f"{stem}.txt",
               "clock": "seconds since the capture started", "entries": timeline}
        (self.out / "captures" / f"{stem}.timeline.json").write_text(json.dumps(doc, indent=2) + "\n")
        md = [*self.spdx_md, f"# Session {number:02d}: {title}", "",
              f"Capture: `{stem}.pcapng` (readable form: `{stem}.txt`), {packets} USB events.",
              "Times are seconds since the capture started, on the same clock as the capture.",
              "Each \"did\" entry is one run of the gadget's Windows program; \"saw\" is what it printed.",
              "Entries with a single time are things that happened while the program was running.", ""]
        for e in timeline:
            if "at" in e:
                md.append(f"- **{e['at']:.3f} s**: {e['did']}")
                continue
            md.append(f"- **{e['from']:.3f} - {e['to']:.3f} s**: did: {e['did']}")
            if e.get("picture"):
                md.append("  - the picture (16 x 8 pixels; `.` is off, `1`-`f` are brightness levels, `f` brightest):")
                md.append("")
                md.append("    ```text")
                md += [f"    {row}" for row in e["picture"]]
                md.append("    ```")
                md.append("")
            if e.get("shown"):
                md.append("  - saw:")
                md.append("")
                md.append("    ```text")
                md += [f"    {line}" for line in e["shown"]]
                md.append("    ```")
                md.append("")
            elif "shown" in e:
                md.append("  - saw: nothing (no output)")
        (self.out / "captures" / f"{stem}.timeline.md").write_text("\n".join(md) + "\n")
        size = (self.out / "captures" / f"{stem}.pcapng").stat().st_size
        self.index.append({"session": number, "title": title, "events": packets, "pcapng_bytes": size,
                           "actions": sum(1 for e in timeline if "from" in e)})

    def run(self) -> None:
        sc = self.h.scenario("drvsynth-capture", "The invented device's Windows driver under Wine; capture sessions",
                             prefix="drvsynth")
        self.overlay(sc)
        self.h.grant(self.device["node"])
        self.h.boot(sc, "boot-init", init=True)
        self.k.install_runtime(sc)
        self.k.install_package(sc, self.dev.DRIVER_INF)
        try:
            for number, (title, actions) in enumerate(self.dev.SESSIONS, 1):
                print(f"===== session {number}: {title}", flush=True)
                self.session(sc, number, title, actions, boot=(number == 1))
        finally:
            logs = sc.logs()
            for step in self.dev.DRIVER_LOG_STEPS:
                sc.check(f"driver-step:{step.split(': ')[-1].split()[0]}", step in logs, step)
            crash = next((l for l in logs.splitlines() if "Unhandled exception" in l or "unimplemented function" in l
                          or "KeBugCheck" in l), "")
            sc.check("no-driver-host-crash", not crash, crash[:300] or "none logged")
            self.h.kill(sc)
            self.h.revoke(self.device["node"])
            sc.finish()
        self.verify_with_tshark(sc)
        lines = [*self.spdx_md, "# Captures", "", "| Session | Title | User actions | USB events | pcapng bytes |", "|---|---|---|---|---|"]
        for s in self.index:
            lines.append(f"| [{s['session']:02d}](session-{s['session']:02d}.timeline.md) | {s['title']} | "
                         f"{s['actions']} | {s['events']} | {s['pcapng_bytes']} |")
        (self.out / "captures" / "index.md").write_text("\n".join(lines) + "\n")
        (pathlib.Path(self.args.evidence) / "captures.json").write_text(json.dumps(self.index, indent=2) + "\n")

    def verify_with_tshark(self, sc) -> None:
        if not shutil.which("tshark"):
            sc.note("tshark not installed; pcapng files not cross-checked")
            return
        for s in self.index:
            path = self.out / "captures" / f"session-{s['session']:02d}.pcapng"
            r = subprocess.run(["tshark", "-r", str(path), "-T", "fields", "-e", "frame.number"],
                               capture_output=True, text=True)
            n = len(r.stdout.split())
            sc.check(f"tshark-reads-session-{s['session']:02d}", r.returncode == 0 and n == s["events"],
                     f"tshark: {n} frames, ours {s['events']}; {r.stderr.strip()[:200]}")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--build", required=True)
    ap.add_argument("--evidence", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--run-dir", required=True, help="the emulator's ready file and world socket")
    ap.add_argument("--device-sessions", required=True, help="the device's session script")
    ap.add_argument("--neutral", action="store_true", help="a sealed device's bundle: no project names in it")
    ap.add_argument("--user", default="tur")
    args = ap.parse_args()
    if os.geteuid() != 0:
        print("run as root", file=sys.stderr)
        return 2
    bench = Bench(args)
    failed = False
    try:
        bench.run()
    except Exception:
        traceback.print_exc()
        failed = True
    h = bench.h
    h.revoke_all()
    twd.write(h.evidence / "results.json", json.dumps({"label": "drvsynth capture", "scenarios": h.results},
                                                     indent=2) + "\n")
    twd.write(h.evidence / "results.md", twd.markdown(h, "drvsynth: the Windows driver of the invented device, captured"))
    print(twd.read(h.evidence / "results.md"))
    # The captures are only worth handing off if the Windows side did
    # everything the timelines say: any failed check fails the job.
    bad = [c["name"] for r in h.results for c in r["checks"] if c["result"] != "PASS"]
    if bad:
        print(f"{len(bad)} checks failed: {', '.join(bad[:20])}", file=sys.stderr)
    return 1 if failed or bad else 0


if __name__ == "__main__":
    sys.exit(main())
