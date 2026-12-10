#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The phased run end to end, without QEMU, Windows, root or GitHub.

    python3 -B test_phases.py        (run by ci/lint.sh; a few seconds)

Every phase is a separate process (`test_phases.py --drive CASE.json PHASE`), as in the
workflow, so the state file's round trip between invocations is real. In that process
ci/experiment.py runs unchanged except for stand-ins put in its place:

  Machine       a fake virtual machine whose agent says hello (or not) and answers facts
  sh, tool      fake commands and a fake launcher (attach, detach, vars, esp-backup, ...)
  cleanup       the real ci/cleanup.py over fake `losetup`/`dmsetup` output and a fake /proc
  heartbeat     the real ci/heartbeat.py against a fake GitHub that records every request
  time.sleep    returns at once

Also checked: the workflow agrees with experiment.py (phase order, step limits, the
budget tables, an upload after every phase behind the guard, the token only where it is
needed), and ci/preflight.py's QEMU starts and heartbeat check with stand-ins.
"""

from __future__ import annotations

import io
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

CI = pathlib.Path(__file__).resolve().parent
ROOT = CI.parents[3]
WORKFLOW = ROOT / ".github" / "workflows" / "exp-dualrun.yml"
sys.path.insert(0, str(CI))
sys.path.insert(0, str(CI.parent))
sys.dont_write_bytecode = True

TOKEN = "ghs_FAKEtoken0123456789"
FACTS_DRIVERS = ["stornvme", "storahci", "volmgr", "disk", "ntfs"]


# ---------------------------------------------------------------------------------------------
# The driver: one phase in this process, with stand-ins. Called as a subprocess by the tests.
# ---------------------------------------------------------------------------------------------

def drive(case_path: str, phase: str) -> int:
    case = json.loads(pathlib.Path(case_path).read_text())
    tmp = pathlib.Path(case["tmp"])
    work, out, fakeproc = tmp / "work", tmp / "work" / "out", tmp / "proc"
    knobs = case.get("knobs", {})
    os.environ.update({"GITHUB_TOKEN": TOKEN, "GITHUB_REPOSITORY": "owner/repo", "GITHUB_SHA": "abc123",
                       "GITHUB_API_URL": "https://api.example.test", "GITHUB_OUTPUT": str(tmp / f"output-{phase}"),
                       "GITHUB_RUN_ID": "1", "DISPATCHED_BY": "tester"})

    import cleanup as cleanup_mod
    import experiment
    import guestscripts as gs
    import heartbeat

    def record(name: str, value) -> None:
        with open(tmp / f"{name}.jsonl", "a") as handle:
            handle.write(json.dumps(value, default=str) + "\n")

    # -- GitHub ------------------------------------------------------------------------------
    class Response(io.BytesIO):
        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

    class FakeGitHub:
        def open(self, request, timeout=None):
            record("api", {"method": request.get_method(), "url": request.full_url,
                           "body": json.loads(request.data.decode()), "auth": request.get_header("Authorization")})
            return Response(json.dumps({"id": 4242}).encode() if request.get_method() == "POST" else b"{}")

    heartbeat.OPENER = FakeGitHub()
    heartbeat.RUN = lambda argv, **kw: subprocess.CompletedProcess(argv, 0, "[  1.000000] booted\n", "")

    # -- commands ----------------------------------------------------------------------------
    def fake_sh(*argv, check=True, timeout=None, env=None, stdin=None):
        argv = list(argv)
        record("sh", argv)
        stdout = ""
        if argv[0] == "truncate":
            with open(argv[-1], "wb") as handle:
                handle.truncate(64 * 1024 * 1024)
        elif argv[0] == "xorriso":
            pathlib.Path(argv[argv.index("-o") + 1]).write_bytes(b"answer medium stand-in\n")
        elif argv[0] == "sgdisk" and "-n" in argv:
            (tmp / "partitioned").write_text("yes")
        elif argv[0] == "sgdisk":
            stdout = "Number  Start (sector)    End (sector)  Size       Code  Name\n" \
                     "   1            2048          206847   100.0 MiB   EF00  EFI system partition\n"
            if (tmp / "partitioned").exists():
                stdout += "   5          206848          239615   16.0 MiB    8304  TUR\n"
        elif argv[:3] == ["sudo", "losetup", "--find"]:
            stdout = "/dev/loop3\n"
        elif argv[:2] == ["qemu-system-x86_64", "--version"]:
            stdout = "QEMU emulator version 8.2.2 (stand-in)\n"
        elif argv[:2] == ["qemu-system-x86_64", "-device"]:
            stdout = 'name "nvme", bus PCI\nname "hv-balloon", bus vmbus\nname "vmbus-bridge"\nname "tpm-crb"\n'
        elif argv[:3] == ["sudo", "dmsetup", "targets"]:
            stdout = "linear v1\nzero v1\n"
        return subprocess.CompletedProcess(argv, 0, stdout, "")

    view = "tur-dualrun-0123456789ab"

    def fake_tool(*argv, root=True, env_extra=None):
        argv = list(argv)
        record("tool", argv)
        verb = argv[0]
        if verb == "attach":
            mode = argv[argv.index("--mode") + 1]
            if mode == "direct" and knobs.get("refuse_direct"):
                return 3, {"refusals": [{"code": "TUR-DUALRUN-011"}], "error": "refused"}, ""
            state = work / "store" / view
            state.mkdir(parents=True, exist_ok=True)
            return 0, {"device": f"/dev/mapper/{view}", "node": "/dev/dm-0", "state": str(state), "mode": mode,
                       "give": [3], "hide": [5], "hidden_as": "zero", "notes": []}, ""
        if verb == "detach":
            return 0, {"after": {"partitions": [{"index": 3, "role": "windows-data", "content": {
                "kind": "ntfs", "label": "Windows", "ntfs": {"dirty": False, "journal_clean": True}}}]},
                       "partition_table": {"guest_changed_its_copy": False}}, ""
        if verb == "inspect":
            return 0, {"partitions": []}, ""
        if verb == "check":
            return 0, {"decision": {"refusals": [], "notes": ["clean"]}}, ""
        if verb == "vars":
            pathlib.Path(argv[argv.index("--out") + 1]).write_bytes(b"\0" * 4096)
            return 0, {"entry": "Boot0001 TUR"}, ""
        if verb == "esp-backup":
            dest = pathlib.Path(argv[argv.index("--dest") + 1])
            dest.mkdir(parents=True, exist_ok=True)
            files = {"EFI/Microsoft/Boot/bootmgfw.efi": {"sha256": "aa", "bytes": 1},
                     "EFI/Microsoft/Boot/BCD": {"sha256": "bb", "bytes": 1}}
            if knobs.get("esp_changes") and "after" in dest.name:
                files["EFI/Microsoft/Boot/BCD"] = {"sha256": "cc", "bytes": 1}
            (dest / "manifest.json").write_text(json.dumps({"files": files}))
            return 0, {}, ""
        if verb in ("discard", "commit"):
            return 0, {"committed": verb == "commit", "after": {}}, ""
        return 0, {}, ""

    # -- the virtual machine -----------------------------------------------------------------
    class FakeProcess:
        def __init__(self, machine):
            self.machine, self.pid = machine, 3999999

        def poll(self):
            return None if self.machine.alive_ else 0

    class FakeQmp:
        def command(self, name, **arguments):
            return {"status": "running"}

        def close(self):
            pass

    class FakeAgent:
        def __init__(self, machine):
            self.machine = machine
            self.log = open(machine.out / "serial.log", "ab")

        def wait_hello(self, timeout, alive=lambda: True):
            if self.machine.name in knobs.get("never_ready", []):
                self.machine.alive_ = False         # QEMU ends: the wait ends at once
                return None
            return {"ev": "hello"}

        def ps(self, script, timeout=180):
            return "ok\n"

        def json(self, script, timeout=180):
            if script == gs.FACTS:
                drivers = list(FACTS_DRIVERS)
                if knobs.get("driver_added") and self.machine.name == "pc-native-final":
                    drivers.append("viostor")
                return {"caption": "Windows 11 Enterprise Evaluation", "version": "10.0.26300",
                        "boot_drivers": drivers, "licence": {"status": "evaluation"}, "system_events": [],
                        "power": {"sleep_states": "S0"}, "partitions": [], "volumes": [], "disks": []}
            if script == gs.DISK_CHECK:
                return {"dirty": False, "scan": "no errors"}
            if script == gs.DOC_HASHES:
                return {"count": 3}
            return {"ok": True}

        def close(self):
            pass

    class FakeMachine:
        def __init__(self, name, cfg, out_dir, run_dir, tpm_dir=None):
            out_dir.mkdir(parents=True, exist_ok=True)
            run_dir.mkdir(parents=True, exist_ok=True)
            self.name, self.cfg, self.out, self.run, self.tpm_dir = name, dict(cfg), out_dir, run_dir, tpm_dir
            self.cfg["name"] = name
            self.alive_ = False
            self.process = None
            self.qmp = None
            self.agent = FakeAgent(self)
            self.started = 0.0
            self.hyperv_used = None
            self.oom = None

        def start(self):
            if self.name in knobs.get("crash_on_start", []):
                raise ZeroDivisionError("a harness bug, on purpose")
            if self.name in knobs.get("refuse_start", []):
                raise RuntimeError("QEMU did not start: hv-tlbflush: not supported (stand-in)")
            flags = experiment.qemu.HYPERV_SETS[0] if self.cfg.get("hyperv_auto") else self.cfg.get("hyperv", [])
            self.hyperv_used = flags
            if not flags:
                self.cfg["balloon"] = False
            self.alive_, self.started, self.qmp = True, time.time(), FakeQmp()
            self.process = FakeProcess(self)
            self.oom = {"asked": 500, "read_back": 500, "ok": True, "nice": 10}
            experiment.winvm.LIVE.append(self)
            record("machines", {"phase": phase, "name": self.name, "cpus": self.cfg.get("cpus"),
                                "memory_mb": self.cfg.get("memory_mb"), "hyperv": flags,
                                "hyperv_auto": bool(self.cfg.get("hyperv_auto")), "balloon": bool(self.cfg.get("balloon")),
                                "disk": self.cfg["disk"]})

        def alive(self):
            return self.alive_

        def wait_exit(self, timeout):
            self.alive_ = False
            self._after_exit()
            return True

        def kill(self):
            self.alive_ = False
            self._after_exit()

        def _after_exit(self):
            if self in experiment.winvm.LIVE:
                experiment.winvm.LIVE.remove(self)
            self.qmp = None

        def screenshot(self, tag, keep=True):
            return None, "stand-in screen text"

        def key(self, name):
            pass

        def seconds(self):
            return round(time.time() - self.started, 1)

        def rss_mb(self):
            return 100.0

        def cpu_seconds(self):
            return 1.0

    # -- cleanup over fake listings and a fake /proc ------------------------------------------
    def cleanup_run(argv, **kwargs):
        record("cleanup", list(argv))
        tail = argv[argv.index("sudo") + 2:] if "sudo" in argv else list(argv)
        if tail[:2] == ["dmsetup", "ls"]:
            return subprocess.CompletedProcess(argv, 0, f"{view}\t(253:2)\nubuntu--vg-root\t(253:0)\n", "")
        if tail[:2] == ["losetup", "--list"]:
            return subprocess.CompletedProcess(argv, 0, f"/dev/loop0 /var/lib/snapd/snaps/core.snap\n"
                                                         f"/dev/loop3 {work}/vm/windows.img\n", "")
        return subprocess.CompletedProcess(argv, 0, "", "")

    real_clean = cleanup_mod.clean
    cleanup_mod.RUN = cleanup_run
    cleanup_mod.clean = lambda w, **kw: real_clean(w, proc=fakeproc, **dict({"wait_s": 0.5}, **kw))

    def fake_kill(pid, sig):
        record("killed", pid)
        shutil.rmtree(fakeproc / str(pid), ignore_errors=True)

    cleanup_mod.os.kill = fake_kill
    cleanup_mod.os.killpg = fake_kill
    cleanup_mod.os.getpgid = lambda pid: pid if pid else 1

    # -- the rest ----------------------------------------------------------------------------
    blank = tmp / "firmware-vars.fd"
    enrolled = tmp / "firmware-vars-ms.fd"
    for path in (blank, enrolled):
        if not path.exists():
            path.write_bytes(b"\0" * 4096)
    experiment.qemu.firmware = lambda: {"code": str(tmp / "code.fd"), "vars_blank": str(blank),
                                        "vars_enrolled": str(enrolled) if knobs.get("enrolled", True) else None}
    experiment.sh = fake_sh
    experiment.tool = fake_tool
    experiment.Machine = FakeMachine
    time.sleep = lambda seconds: None
    # It presses a key for 60 s of wall-clock time; with no sleep between presses that is a busy minute.
    experiment.Experiment.press_boot_key = lambda self, machine, seconds=60: record("keys", machine.name)

    args = ["--phase", phase, "--work", str(work), "--iso", str(work / "media" / "windows.iso"), "--out", str(out),
            "--budget-minutes", str(case.get("budget", 300)), "--install-minutes", "75"]
    if case.get("job_started"):
        args += ["--job-started", str(case["job_started"]), "--job-minutes", str(case["job_minutes"])]
    return experiment.main(args)


# ---------------------------------------------------------------------------------------------
# The tests
# ---------------------------------------------------------------------------------------------

class Run:
    """One job's worth of phases in a temporary directory."""

    def __init__(self, knobs: dict | None = None, **case):
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="phases-test-"))
        (self.tmp / "proc").mkdir()
        (self.tmp / "proc" / "mounts").write_text("/dev/sda1 / ext4 rw 0 0\n")
        self.work, self.out = self.tmp / "work", self.tmp / "work" / "out"
        self.case = dict(case, tmp=str(self.tmp), knobs=knobs or {})
        self.write_case()
        self.stdout = ""

    def write_case(self):
        (self.tmp / "case.json").write_text(json.dumps(self.case))

    def phase(self, name: str) -> int:
        done = subprocess.run([sys.executable, "-B", __file__, "--drive", str(self.tmp / "case.json"), name],
                              capture_output=True, text=True, timeout=120, cwd=self.tmp)
        self.stdout += done.stdout + done.stderr
        if done.returncode not in (0, 1) or "Traceback" in done.stderr and done.returncode == 0:
            raise AssertionError(f"phase {name}: exit {done.returncode}\n{done.stdout[-3000:]}\n{done.stderr[-3000:]}")
        return done.returncode

    def results(self) -> dict:
        return json.loads((self.out / "results.json").read_text())

    def state(self) -> dict:
        return json.loads((self.work / "vm" / "state.json").read_text())

    def lines(self, name: str) -> list:
        path = self.tmp / f"{name}.jsonl"
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def outputs(self, phase: str) -> dict:
        path = self.tmp / f"output-{phase}"
        return dict(line.split("=", 1) for line in path.read_text().split()) if path.exists() else {}

    def remove(self):
        shutil.rmtree(self.tmp, ignore_errors=True)


class Phased(unittest.TestCase):
    def make(self, knobs=None, **case) -> Run:
        run = Run(knobs, **case)
        self.addCleanup(run.remove)
        return run

    def test_all_phases_in_order(self):
        import experiment
        run = self.make()
        codes = {name: run.phase(name) for name in experiment.PHASES}
        self.assertEqual(set(codes.values()), {0}, run.stdout[-3000:])
        results, state = run.results(), run.state()
        self.assertEqual(list(results["phases"]), experiment.PHASES)
        self.assertEqual({p["status"] for p in results["phases"].values()}, {"ran"}, results["phases"])
        # Cumulative: every phase's sessions are there, from separate processes.
        tags = [s["tag"] for s in results["sessions"]]
        for tag in ("install", "native-0", "guest-plain", "native-1", "native-final", "guest-hv-basic",
                    "guest-hv-full", "on-ahci", "secure-boot-enforced"):
            self.assertIn(tag, tags)
        self.assertEqual(results["meta"]["run"], "1")
        # The state file carried what the later phases need.
        self.assertTrue(state["installed"])
        self.assertEqual(state["baseline_boot_drivers"], FACTS_DRIVERS)
        self.assertIn("EFI/Microsoft/Boot/BCD", state["esp_before"])
        self.assertEqual(state["tur_partition"]["bytes"], 16 * 1024 * 1024)
        self.assertEqual(state["hyperv_works"], {"basic": True, "full": True})
        self.assertEqual(state["check_run_id"], 4242)
        self.assertEqual(oct((run.work / "vm" / "state.json").stat().st_mode & 0o777), "0o600")
        final = results["scenarios"]["final"]
        self.assertTrue(final["boot_drivers_same_as_before_any_guest_session"])
        self.assertEqual(final["boot_partition_files"]["changed"], [])
        self.assertIs(final["boot_partition_files"]["compared"], True)
        self.assertTrue(final["tur_partition_unchanged"])
        self.assertEqual(results["scenarios"]["guest-plain"]["guest"]["tur_partition_unchanged"], True)
        self.assertEqual(results["scenarios"]["controller"]["hyperv_chosen"], "full")
        # The machines: sizes, and exactly the enlightenment set each phase asks for.
        machines = {m["name"]: m for m in run.lines("machines")}
        for name, m in machines.items():
            if name.startswith("pc-"):
                self.assertEqual((m["cpus"], m["memory_mb"], m["hyperv"]),
                                 (experiment.PC_CPUS, experiment.PC_MEMORY_MB, []), name)
            else:
                self.assertEqual((m["cpus"], m["memory_mb"], m["hyperv_auto"]),
                                 (experiment.GUEST_CPUS, experiment.GUEST_MEMORY_MB, False), name)
        sets = experiment.qemu.HYPERV_SETS
        self.assertEqual((machines["guest-guest-plain"]["hyperv"], machines["guest-guest-plain"]["balloon"]), ([], False))
        self.assertEqual(machines["guest-guest-plain"]["disk"]["format"], "raw")       # direct
        self.assertEqual((machines["guest-guest-hv-basic"]["hyperv"], machines["guest-guest-hv-basic"]["balloon"]),
                         (sets[1], False))
        self.assertEqual(machines["guest-guest-hv-basic"]["disk"]["format"], "qcow2")  # protected
        self.assertEqual((machines["guest-guest-hv-full"]["hyperv"], machines["guest-guest-hv-full"]["balloon"]),
                         (sets[0], True))
        self.assertEqual(machines["guest-on-ahci"]["hyperv"], sets[0])
        self.assertEqual(machines["guest-on-ahci"]["disk"]["controller"], "ahci")
        hv = {s["tag"]: s for s in results["sessions"]}
        self.assertEqual(hv["guest-hv-full"]["hyperv"], sets[0])              # the set that actually ran
        self.assertEqual(hv["guest-plain"]["hyperv_asked"], "none")
        # The heartbeat: one check run, created once, then updated in place by every phase.
        api = run.lines("api")
        self.assertEqual([r["method"] for r in api].count("POST"), 1)
        self.assertEqual(api[0]["method"], "POST")
        self.assertTrue(all(r["url"].endswith("/check-runs/4242") for r in api[1:]))
        self.assertGreaterEqual(len(api), 2 * len(experiment.PHASES))
        self.assertEqual(api[0]["body"]["conclusion"], "neutral")
        monitor = (run.out / "host-monitor.jsonl").read_text().splitlines()
        self.assertEqual({json.loads(line)["phase"] for line in monitor}, set(experiment.PHASES))
        # Nothing secret anywhere it could leave the runner.
        password = state["password"]
        self.assertGreaterEqual(len(password), 14)
        leaks = [str(p) for p in run.out.rglob("*") if p.is_file() and password in p.read_text(errors="replace")]
        self.assertEqual(leaks, [])
        self.assertNotIn(password, run.stdout)
        self.assertNotIn(TOKEN, run.stdout)
        self.assertNotIn(password, json.dumps(api))
        self.assertNotIn(TOKEN, json.dumps([r["body"] for r in api]))
        # The cleanup touched only what is ours.
        calls = [" ".join(c) for c in run.lines("cleanup")]
        self.assertTrue(any("losetup -d /dev/loop3" in c for c in calls))
        self.assertFalse(any("loop0" in c for c in calls if "losetup -d" in c))
        self.assertFalse(any("ubuntu--vg-root" in c for c in calls))
        self.assertTrue(any("dmsetup remove --force tur-dualrun-0123456789ab" in c for c in calls))
        for forbidden in ("remove_all", "losetup -D", "pkill"):
            self.assertFalse(any(forbidden in c for c in calls + [" ".join(c) for c in run.lines("sh")]))
        # Step outputs for the workflow; the summary has the phases.
        self.assertEqual(run.outputs("install"), {"installed": "yes", "windows_ok": "yes", "harness_failed": "no"})
        self.assertIn("## Phases (one workflow step each)", (run.out / "results.md").read_text())
        self.assertIn("## The host while the phases ran", (run.out / "results.md").read_text())

    def test_installation_that_does_not_finish(self):
        run = self.make({"never_ready": ["pc-install"]})
        self.assertEqual(run.phase("install"), 0)                 # a finding, not a harness failure
        self.assertEqual(run.outputs("install")["installed"], "no")
        self.assertEqual(run.phase("native0"), 0)
        results = run.results()
        self.assertEqual(results["scenarios"]["install"]["stopped_by"], "QEMU exited")
        self.assertEqual(results["scenarios"]["native0"],
                         {"not_run": "the installation did not finish (or did not run in this job)"})
        self.assertEqual(results["phases"]["native0"]["status"], "not run")
        self.assertFalse(run.state()["installed"])
        self.assertIn("password", run.state())        # kept before Setup started

    def test_windows_that_no_longer_starts(self):
        run = self.make({"never_ready": ["pc-native-0"]})
        for name in ("install", "native0", "guest-plain", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        self.assertFalse(run.state()["windows_ok"])
        self.assertEqual(results["scenarios"]["guest-plain"], {"not_run": "Windows no longer starts; see the earlier phases"})
        self.assertEqual(results["phases"]["final"]["status"], "ran")          # final runs anyway
        # No baseline was taken (native0 never reached the agent): no comparison is claimed.
        self.assertNotIn("boot_drivers_same_as_before_any_guest_session", results["scenarios"]["final"])
        self.assertEqual(results["phases"]["native0"]["windows_ok_after"], False)

    def test_harness_error_and_refused_set(self):
        run = self.make({"crash_on_start": ["guest-guest-plain"], "refuse_start": ["guest-guest-hv-full"]})
        codes = {name: run.phase(name) for name in ("install", "native0", "guest-plain", "native1",
                                                    "guest-hv-basic", "guest-hv-full", "controller")}
        self.assertEqual(codes["guest-plain"], 1)                  # a harness error fails its step...
        self.assertEqual(run.outputs("guest-plain")["harness_failed"], "yes")
        self.assertEqual(codes["native1"], 0)                      # ...and the next phase still runs
        results = run.results()
        self.assertEqual(results["phases"]["guest-plain"]["status"], "harness error")
        self.assertIn("ZeroDivisionError", results["scenarios"]["guest-plain"]["harness_error"])
        self.assertEqual(results["phases"]["native1"]["status"], "ran")
        full = results["scenarios"]["guest-hv-full"]
        self.assertIn("QEMU did not start", full["start_error"])   # no fallback to another set
        self.assertEqual(codes["guest-hv-full"], 0)
        self.assertEqual(run.state()["hyperv_works"], {"basic": True, "full": False})
        self.assertEqual(results["scenarios"]["controller"]["hyperv_chosen"], "basic")

    def test_findings_are_recorded(self):
        run = self.make({"esp_changes": True, "driver_added": True})
        for name in ("install", "native0", "final"):
            self.assertEqual(run.phase(name), 0)
        final = run.results()["scenarios"]["final"]
        self.assertEqual(final["boot_partition_files"]["changed"], ["EFI/Microsoft/Boot/BCD"])
        self.assertEqual(final["boot_drivers_added"], ["viostor"])
        self.assertFalse(final["boot_drivers_same_as_before_any_guest_session"])

    def test_refused_direct_start_goes_through_a_committed_layer(self):
        run = self.make({"refuse_direct": True})
        for name in ("install", "native0", "guest-plain"):
            self.assertEqual(run.phase(name), 0)
        plain = run.results()["scenarios"]["guest-plain"]
        self.assertTrue(plain["via_layer"])
        self.assertEqual(plain["direct_start_refused"]["refusals"], ["TUR-DUALRUN-011"])
        self.assertEqual(plain["committed_layer"]["committed"], True)
        self.assertTrue(any(c[0] == "commit" for c in run.lines("tool")))

    def test_budget_is_kept_across_invocations(self):
        run = self.make(budget=31)
        self.assertEqual(run.phase("install"), 0)
        deadline = run.state()["budget_deadline"]
        run.case["budget"] = 300                     # a later invocation asking for more does not get it
        run.write_case()
        for name in ("native0", "final", "guest-hv-basic"):
            self.assertEqual(run.phase(name), 0)
        self.assertEqual(run.state()["budget_deadline"], deadline)
        results = run.results()
        self.assertEqual(results["phases"]["native0"]["status"], "ran")
        self.assertTrue(results["scenarios"]["final"]["not_run"].startswith("time budget:"))
        self.assertEqual(results["phases"]["guest-hv-basic"]["status"], "ran")
        self.assertLessEqual(results["phases"]["native0"]["budget_minutes_left"], 31)

    def test_job_limit_cuts_the_budget(self):
        # The job started an hour ago with a 100-minute limit: 25 minutes are kept for cleanup and
        # upload, so 15 are left, fewer than the installation needs.
        run = self.make(budget=300, job_started=time.time() - 3600, job_minutes=100)
        self.assertEqual(run.phase("install"), 0)
        self.assertTrue(run.results()["scenarios"]["install"]["not_run"].startswith("time budget:"))
        self.assertAlmostEqual(run.state()["budget_deadline"], time.time() + 15 * 60, delta=60)

    def test_a_leftover_qemu_is_removed_and_recorded(self):
        run = self.make()
        self.assertEqual(run.phase("install"), 0)
        # A step stopped by its limit left its QEMU (own session) and its PID file behind.
        pid = 3999998
        (run.tmp / "proc" / str(pid)).mkdir()
        (run.tmp / "proc" / str(pid) / "cmdline").write_bytes(
            b"\0".join([b"qemu-system-x86_64", b"-qmp", f"unix:{run.work}/vm/run/native-0/qmp.sock".encode()]))
        (run.work / "vm" / "run" / "native-0").mkdir(parents=True, exist_ok=True)
        (run.work / "vm" / "run" / "native-0" / "qemu.pid").write_text(f"{pid}\n")
        self.assertEqual(run.phase("native0"), 0)
        left = run.results()["phases"]["native0"]["left_by_an_earlier_step"]
        self.assertEqual([(p["pid"], p["what"], p["found_by"]) for p in left["processes"]], [(pid, "qemu", "pid file")])
        self.assertEqual(run.lines("killed"), [pid])

    def test_remoteapp_is_never_run(self):
        run = self.make()
        self.assertEqual(run.phase("install"), 0)
        self.assertEqual(run.phase("remoteapp"), 0)
        self.assertTrue(run.results()["scenarios"]["remoteapp"]["not_run"].startswith("excluded"))
        self.assertFalse(any(m["name"].endswith("remoteapp") for m in run.lines("machines")))


class Preflight(unittest.TestCase):
    """ci/preflight.py with stand-ins: the QEMU starts use experiment.py's sizes and exactly one set each."""

    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="preflight-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def test_qemu_starts_and_heartbeat(self):
        import experiment
        import heartbeat
        import preflight
        blank = self.tmp / "blank.fd"
        blank.write_bytes(b"\0" * 4096)
        started = []

        class FakeMachine:
            def __init__(self, name, cfg, out, run, tpm):
                out.mkdir(parents=True, exist_ok=True)
                run.mkdir(parents=True, exist_ok=True)
                self.name, self.cfg, self.out, self.oom = name, dict(cfg), out, {"ok": True}
                self.agent = type("A", (), {"log": open(out / "serial.log", "ab")})()
                self.qmp = type("Q", (), {"command": lambda self, name, **a: {"status": "running"}})()
                self.hyperv_used = None
                # The real builder must accept every configuration.
                preflight.qemu.build(dict(self.cfg, qmp="q", serial="s", tpm_socket="t", name=name))

            def start(self):
                assert not self.cfg.get("hyperv_auto"), "the phases ask for one set, never the fallback"
                self.hyperv_used = self.cfg.get("hyperv", [])
                started.append(self)

            def screenshot(self, tag, keep=True):
                return self.out / "x.png", "BdsDxe: No bootable option or device was found"

            def key(self, name):
                pass

            def cpu_seconds(self):
                return 1.0

            def alive(self):
                return True

            def kill(self):
                pass

        def fake_run(argv, **kwargs):
            pathlib.Path(argv[-1]).write_bytes(b"QFI\xfb")
            return subprocess.CompletedProcess(argv, 0, "", "")

        work, out = self.tmp / "work", self.tmp / "out"
        work.mkdir()
        out.mkdir()
        with mock.patch.object(preflight.qemu, "firmware",
                               lambda: {"code": "/x/code.fd", "vars_blank": str(blank), "vars_enrolled": None}), \
             mock.patch.object(preflight, "Machine", FakeMachine), \
             mock.patch.object(preflight, "run_text", lambda *a: 'name "hv-balloon"\n'), \
             mock.patch.object(preflight.subprocess, "run", fake_run), \
             mock.patch.object(preflight.time, "sleep", lambda s: None):
            record = preflight.check_qemu(work, out)
        self.assertTrue(record["ok"], record)
        by = {m.name.replace("preflight-qemu-", ""): m.cfg for m in started}
        self.assertEqual((by["install"]["cpus"], by["install"]["memory_mb"]), (experiment.PC_CPUS, experiment.PC_MEMORY_MB))
        for name in ("guest-plain", "guest-hv-full-layer", "guest-ahci-layer"):
            self.assertEqual((by[name]["cpus"], by[name]["memory_mb"]),
                             (experiment.GUEST_CPUS, experiment.GUEST_MEMORY_MB))
        self.assertEqual((by["guest-plain"]["hyperv"], by["guest-plain"]["balloon"]), ([], False))
        self.assertEqual((by["guest-hv-full-layer"]["hyperv"], by["guest-hv-full-layer"]["balloon"]),
                         (experiment.qemu.HYPERV_SETS[0], True))
        self.assertEqual(by["guest-ahci-layer"]["disk"]["controller"], "ahci")
        memory = preflight.check_memory()
        self.assertEqual(memory["needed_gib"], round((experiment.PC_MEMORY_MB + experiment.HOST_RESERVE_MB) / 1024, 1))

        class Created:
            def open(self, request, timeout=None):
                class R(io.BytesIO):
                    def __enter__(s):
                        return s

                    def __exit__(s, *e):
                        return False
                return R(json.dumps({"id": 99}).encode())

        env = {"GITHUB_TOKEN": TOKEN, "GITHUB_REPOSITORY": "o/r", "GITHUB_SHA": "abc"}
        with mock.patch.object(heartbeat, "OPENER", Created()), \
             mock.patch.object(heartbeat, "RUN", lambda argv, **kw: subprocess.CompletedProcess(argv, 1, "", "")):
            beat = preflight.check_heartbeat(work, out, env)
        self.assertEqual((beat["ok"], beat["api"], beat["check_run_id"], beat["monitor_file"]), (True, "accepted", 99, True))
        self.assertEqual(experiment.load_state(work / "vm")["check_run_id"], 99)
        with mock.patch.object(heartbeat, "RUN", lambda argv, **kw: subprocess.CompletedProcess(argv, 1, "", "")):
            beat = preflight.check_heartbeat(self.tmp / "work2", out, {})     # no token: reported, never a failure
        self.assertTrue(beat["ok"])
        self.assertIn("print only", beat["api"])


class Workflow(unittest.TestCase):
    """The workflow agrees with experiment.py, and its uploads are behind the guard."""

    @classmethod
    def setUpClass(cls):
        text = WORKFLOW.read_text()
        cls.text = text
        job = text[text.index("\n  experiment:\n"):]
        cls.job = job
        cls.steps = re.split(r"\n      - ", job)[1:]

    def step_with(self, needle: str) -> str:
        found = [s for s in self.steps if needle in s]
        self.assertEqual(len(found), 1, needle)
        return found[0]

    def test_phase_order_and_limits(self):
        import experiment
        order = re.findall(r"experiment\.py\" --phase ([a-z0-9-]+)", self.job)
        self.assertEqual(order, experiment.PHASES)
        for name in experiment.PHASES[1:]:
            step = self.step_with(f"--phase {name} ")
            limit = int(re.search(r"timeout-minutes: (\d+)", step).group(1))
            self.assertEqual(limit, experiment.PHASE_MINUTES[name], name)
        install = self.step_with("--phase install ")
        table = json.loads(re.search(r"fromJSON\('(\{[^']*\})'\)\[inputs\.install_minutes\]", install).group(1))
        options = re.search(r"install_minutes:.*?options: \[([^\]]*)\]", self.text, re.S).group(1)
        self.assertEqual(sorted(table), sorted(o.strip().strip('"') for o in options.split(",")))
        for minutes, limit in table.items():
            self.assertEqual(limit, int(minutes) + experiment.INSTALL_EXTRA_MINUTES)

    def test_job_limit_tables(self):
        import experiment
        tables = re.findall(r"fromJSON\('(\{[^']*\})'\)\[inputs\.budget_minutes\]", self.job)
        self.assertEqual(len(tables), 2)                           # the job's limit and JOB_MINUTES
        self.assertEqual(tables[0], tables[1])
        options = re.search(r"budget_minutes:.*?options: \[([^\]]*)\]", self.text, re.S).group(1)
        budgets = [o.strip().strip('"') for o in options.split(",")]
        for budget, limit in json.loads(tables[0]).items():
            self.assertIn(budget, budgets)
            self.assertEqual(limit, int(budget) + 30)
            self.assertGreater(limit - int(budget), experiment.JOB_RESERVE_MINUTES)

    def test_every_upload_is_behind_the_guard(self):
        uploads = [i for i, s in enumerate(self.steps) if "upload-artifact@" in s]
        names = [re.search(r"name: (\S+)", self.steps[i].split("with:", 1)[1]).group(1) for i in uploads]
        self.assertEqual(len(names), len(set(names)))
        self.assertEqual(names[0], "exp-dualrun-0-checks")
        self.assertEqual(names[-1], "exp-dualrun-experiment")
        import experiment
        for number, name in enumerate(experiment.PHASES, start=1):
            self.assertIn(f"exp-dualrun-{number}-{name}", names)
        for i in uploads:
            upload, guard = self.steps[i], self.steps[i - 1]
            self.assertRegex(upload, r"if: \$\{\{ always\(\)")
            self.assertIn("artifact-guard.py", guard)
            guard_id = re.search(r"id: (\S+)", guard).group(1)
            self.assertIn(f"steps.{guard_id}.outcome == 'success'", upload)
            self.assertNotIn("artifact-guard.py\" \"$WORK/out\" || true", guard)    # a failed guard stops the upload
            self.assertIn("path: ${{ env.WORK }}/out/", upload)
        self.assertNotIn("download-artifact", self.text)

    def test_phase_conditions(self):
        import experiment
        for name in experiment.PHASES:
            step = self.step_with(f"--phase {name} ")
            condition = re.search(r"if: \$\{\{ (.*) \}\}", step).group(1)
            self.assertTrue(condition.startswith("!cancelled() && steps.medium.outcome == 'success'"), name)
            self.assertIn(f"steps.inputs.outputs.{name.replace('-', '_')} == 'yes'", condition)
            if name != "install":
                self.assertIn("steps.install.outputs.installed == 'yes'", condition)
        for step in self.steps:
            if "Remove the medium and the disks" in step or step.startswith("name: Results"):
                self.assertIn("if: always()", step)

    def test_token_only_where_needed(self):
        holders = [s for s in self.steps if "github.token" in s]
        self.assertEqual(len(holders), 1 + 8)
        self.assertTrue(all("--phase " in s or "preflight.py" in s for s in holders))
        self.assertIn("checks: write", self.job.split("steps:", 1)[0])
        self.assertNotIn("GITHUB_TOKEN", self.text.split("\n  experiment:\n")[0].split("\njobs:\n", 1)[1])

    def test_inputs_step_matches_phases(self):
        import experiment
        step = self.step_with("id: inputs")
        listed = re.search(r'all="([^"]+)"', step).group(1).split()
        self.assertEqual(listed, experiment.PHASES)


if __name__ == "__main__":
    if len(sys.argv) >= 4 and sys.argv[1] == "--drive":
        sys.exit(drive(sys.argv[2], sys.argv[3]))
    unittest.main(verbosity=2)
