#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of ci/heartbeat.py: the line's format, the check run's life, and that it never raises.

    python3 -B test_heartbeat.py     (no network, no KVM; run by ci/lint.sh)

GitHub is a fake opener; /proc is a directory written by the test; dmesg is a fake runner.
"""

from __future__ import annotations

import io
import json
import pathlib
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.error

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

import heartbeat  # noqa: E402

TOKEN = "ghs_FAKEtoken0123456789"
PASSWORD = "Secretpass1234aZ7"
ENV = {"GITHUB_TOKEN": TOKEN, "GITHUB_REPOSITORY": "owner/repo", "GITHUB_SHA": "abc123",
       "GITHUB_API_URL": "https://api.example.test"}


class Response(io.BytesIO):
    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


class FakeGitHub:
    """Records every request; answers POST with an id, PATCH with {}; or raises what it is told to."""

    def __init__(self, fail=None):
        self.requests: list[dict] = []
        self.fail = fail

    def open(self, request, timeout=None):
        assert timeout is not None and timeout <= 10, "every call has a short timeout"
        body = json.loads(request.data.decode())
        self.requests.append({"method": request.get_method(), "url": request.full_url, "body": body,
                              "auth": request.get_header("Authorization")})
        if self.fail is not None:
            raise self.fail
        if request.get_method() == "POST":
            return Response(json.dumps({"id": 4242}).encode())
        return Response(b"{}")


def fake_proc(root: pathlib.Path, pid: int = 777, ticks: int = 1000) -> pathlib.Path:
    (root / str(pid)).mkdir(parents=True, exist_ok=True)
    (root / "meminfo").write_text("MemTotal: 16000000 kB\nMemAvailable: 6291456 kB\n"
                                  "SwapTotal: 4194304 kB\nSwapFree: 3145728 kB\n")
    (root / "loadavg").write_text("3.25 2.00 1.00 4/500 1234\n")
    (root / "stat").write_text("cpu  100 0 100 700 0 0 0 100 0 0\n")
    (root / "pressure").mkdir(exist_ok=True)
    (root / "pressure" / "memory").write_text("some avg10=12.50 avg60=1.00 avg300=0.00 total=1\n"
                                              "full avg10=3.00 avg60=0.00 avg300=0.00 total=1\n")
    stat_fields = ["S"] + ["0"] * 10 + [str(ticks), "0"] + ["0"] * 30
    (root / str(pid) / "stat").write_text(f"{pid} (qemu-system-x86) " + " ".join(stat_fields) + "\n")
    (root / str(pid) / "status").write_text("Name: qemu\nVmRSS: 4194304 kB\n")
    return root


class FakeProcess:
    def __init__(self, pid):
        self.pid = pid

    def poll(self):
        return None


class FakeMachine:
    def __init__(self, pid, started):
        self.process = FakeProcess(pid)
        self.started = started
        self.cfg = {"disk": {"path": "/dev/mapper/tur-dualrun-x", "format": "raw"}}


def no_dmesg(*args, **kwargs):
    raise FileNotFoundError("dmesg")


class Line(unittest.TestCase):
    def test_format_full(self):
        line = heartbeat.format_line({
            "utc": "2026-12-10T12:00:00Z", "phase": "install", "doing": "pc-install: waiting for the agent",
            "vm_s": 1234.4, "image_gib": 12.345, "qemu_cpu_share": 1.874, "qemu_rss_mib": 5821.3,
            "mem_available_gib": 6.1, "swap_used_gib": 0.0, "load1": 3.125, "free_work_gib": 52.1,
            "free_root_gib": 18.0, "screen": "Installing   Windows\n 23% " + "x" * 300})
        self.assertTrue(line.startswith("2026-12-10T12:00:00Z install: pc-install: waiting for the agent | vm 1234 s"))
        for part in ("| image 12.3 GiB", "| qemu 187% cpu, 5821 MiB", "| host avail 6.1 GiB, swap 0.0 GiB, load 3.12",
                     "| free 52.1 GiB work, 18.0 GiB /", "| screen: Installing Windows 23% x"):
            self.assertIn(part, line)
        self.assertEqual(len(line.split("| screen: ", 1)[1]), heartbeat.SCREEN_CHARS)
        self.assertNotIn("\n", line)

    def test_format_missing_values(self):
        line = heartbeat.format_line({"utc": "T", "phase": "native0"})
        self.assertEqual(line, "T native0: - | vm - s | image - GiB | qemu -% cpu, - MiB | host avail - GiB, "
                               "swap - GiB, load - | free - GiB work, - GiB / | screen: ")


class Behaviour(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="hb-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.out = self.tmp / "out"
        self.out.mkdir()
        self.proc = fake_proc(self.tmp / "proc")
        self.image = self.tmp / "windows.img"
        self.image.write_bytes(b"\1" * 8192)
        heartbeat.OPENER = None

    def make(self, env=ENV, machine=None, clock=time.time, run=no_dmesg, **kw):
        return heartbeat.Heartbeat("install", self.out, self.tmp, image=self.image, env=dict(env),
                                   secrets=[PASSWORD], machine=machine, proc=self.proc, clock=clock, run=run,
                                   echo=False, **kw)

    def test_sample_reads_the_host_and_qemu(self):
        now = [1000.0]
        hb = self.make(machine=lambda: FakeMachine(777, 900.0), clock=lambda: now[0])
        first = hb.sample()
        self.assertEqual((first["vm_s"], first["qemu_rss_mib"], first["mem_available_gib"], first["swap_used_gib"],
                          first["load1"], first["memory_some10"], first["memory_full10"]),
                         (100, 4096.0, 6.0, 1.0, 3.25, 12.5, 3.0))
        self.assertIsNotNone(first["image_gib"])
        self.assertNotIn("qemu_cpu_share", first)              # needs two samples
        fake_proc(self.proc, ticks=1000 + 2 * heartbeat._hz() * 30)    # 2 processors' worth for 30 s
        (self.proc / "stat").write_text("cpu  200 0 200 1400 0 0 0 200 0 0\n")
        now[0] += 30
        second = hb.sample()
        self.assertAlmostEqual(second["qemu_cpu_share"], 2.0, places=2)
        self.assertAlmostEqual(second["host_steal_pct"], 100 * 100 / 1000, places=1)

    def test_check_run_created_once_then_updated_in_place(self):
        fake = heartbeat.OPENER = FakeGitHub()
        hb = self.make()
        hb.note(doing=f"typed {PASSWORD} somewhere")
        hb.note(screen=f"password: {PASSWORD}")
        for _ in range(3):
            hb.beat(hb.sample())
        methods = [(r["method"], r["url"]) for r in fake.requests]
        self.assertEqual(methods[0], ("POST", "https://api.example.test/repos/owner/repo/check-runs"))
        self.assertEqual(methods[1:], [("PATCH", "https://api.example.test/repos/owner/repo/check-runs/4242")] * 2)
        created = fake.requests[0]["body"]
        self.assertEqual((created["name"], created["head_sha"], created["status"], created["conclusion"]),
                         ("exp-dualrun heartbeat", "abc123", "completed", "neutral"))
        self.assertEqual(hb.check_run_id, 4242)
        self.assertEqual(fake.requests[0]["auth"], f"Bearer {TOKEN}")
        last = fake.requests[-1]["body"]["output"]
        self.assertEqual(last["title"], hb.history[-1][:200])
        self.assertEqual(last["summary"].count("\n2"), 3)       # three lines so far, each starts with the year
        everything = json.dumps([r["body"] for r in fake.requests]) + "\n".join(hb.history)
        self.assertNotIn(PASSWORD, everything)
        self.assertNotIn(TOKEN, everything)
        self.assertIn("***", everything)

    def test_summary_keeps_the_last_sixty_lines(self):
        fake = heartbeat.OPENER = FakeGitHub()
        hb = self.make(check_run_id=7)
        for number in range(75):
            hb.note(doing=f"step {number}")
            hb.beat(hb.sample())
        summary = fake.requests[-1]["body"]["output"]["summary"]
        self.assertIn("step 74", summary)
        self.assertIn("step 15 |", summary)
        self.assertNotIn("step 14 |", summary)
        self.assertTrue(all(r["method"] == "PATCH" and r["url"].endswith("/check-runs/7") for r in fake.requests))

    def test_trail_carried_from_the_phases_before(self):
        fake = heartbeat.OPENER = FakeGitHub()
        before = [f"2026-12-10T16:{n:02d}:00Z install: step {n}" for n in range(50)] + [f"leaked {PASSWORD} {TOKEN}"]
        hb = self.make(check_run_id=7, history=before)
        self.assertEqual(len(hb.history), heartbeat.CARRY_LINES)          # only the last CARRY_LINES come in
        self.assertNotIn(PASSWORD, "\n".join(hb.history))                  # redacted again on the way in
        hb.note(doing="native0 begins")
        hb.beat(hb.sample())
        summary = fake.requests[-1]["body"]["output"]["summary"]
        self.assertIn("install: step 49", summary)
        self.assertIn("native0 begins", fake.requests[-1]["body"]["output"]["title"])
        self.assertIn("leaked *** ***", summary)
        self.assertNotIn(PASSWORD, json.dumps(fake.requests[-1]["body"]))
        self.assertNotIn(TOKEN, json.dumps(fake.requests[-1]["body"]))
        self.assertEqual(len(hb.carried()), heartbeat.CARRY_LINES)
        self.assertEqual(hb.carried()[-1], hb.history[-1])

    def test_never_raises(self):
        failures = [urllib.error.HTTPError("u", 403, "Forbidden", {}, None), urllib.error.URLError("no route"),
                    socket.timeout("timed out"), TimeoutError(), ValueError("bad json"), OSError("reset"),
                    RuntimeError("anything")]
        for failure in failures:
            heartbeat.OPENER = FakeGitHub(fail=failure)
            hb = self.make()
            hb.beat(hb.sample())
            hb.beat(hb.sample())
            self.assertEqual(hb.errors, 2, failure)
            self.assertIsNone(hb.check_run_id)
            self.assertNotIn(TOKEN, hb.last_api)

        class Garbage:
            def open(self, request, timeout=None):
                return Response(b"not json at all")
        heartbeat.OPENER = Garbage()
        hb = self.make()
        hb.beat(hb.sample())
        self.assertEqual(hb.errors, 1)

        def broken_machine():
            raise RuntimeError("machine gone")
        hb = self.make(machine=broken_machine)
        hb.monitor(hb.sample())                                  # nothing raised
        hb.proc = self.tmp / "no-such-proc"
        hb.out = self.tmp / "no-such-dir"                       # the monitor file cannot be written
        hb.monitor(hb.sample())
        self.assertGreaterEqual(hb.errors, 1)

    def test_print_only_without_token(self):
        fake = heartbeat.OPENER = FakeGitHub()
        for env in ({}, dict(ENV, GITHUB_TOKEN=""), dict(ENV, GITHUB_SHA="")):
            hb = self.make(env=env)
            self.assertFalse(hb.enabled)
            hb.beat(hb.sample())
            self.assertEqual(len(hb.history), 1)
        self.assertEqual(fake.requests, [])

    def test_monitor_lines_and_kernel_messages(self):
        calls = []
        logs = ["[  10.000000] booted", "[  20.000000] kvm [9]: vcpu0 ignored rdmsr: 0x123"]

        def dmesg(argv, **kwargs):
            calls.append(argv)
            if argv == ["dmesg"]:
                return subprocess.CompletedProcess(argv, 1, "", "dmesg: read kernel buffer failed: Operation not permitted")
            return subprocess.CompletedProcess(argv, 0, "\n".join(logs) + "\n", "")
        hb = self.make(run=dmesg)
        hb.monitor(hb.sample())
        logs += ["[  30.000000] kvm [9]: vcpu1 ignored wrmsr: 0x456", "[  31.000000] e1000e: link up",
                 "[  32.500000] Out of memory: Killed process 4321 (qemu-system-x86) total-vm:1kB",
                 "[  33.000000] INFO: task kworker blocked for more than 120 seconds."]
        hb.monitor(hb.sample())
        records = [json.loads(line) for line in (self.out / "host-monitor.jsonl").read_text().splitlines()]
        self.assertEqual(len(records), 2)
        self.assertEqual(records[0]["dmesg_new"], 2)
        second = records[1]
        self.assertEqual((second["dmesg_new"], second["dmesg_msr_new"]), (4, 1))
        self.assertEqual(len(second["dmesg_last"]), 3)
        self.assertNotIn("ignored wrmsr", " ".join(second["dmesg_last"]))
        self.assertEqual(len(second["dmesg_alarm"]), 2)
        self.assertIn("Killed process", second["dmesg_alarm"][0])
        self.assertEqual(calls.count(["dmesg"]), 1)              # refused once, then sudo -n only
        self.assertEqual(calls[-1], ["sudo", "-n", "dmesg"])
        for key in ("utc", "phase", "mem_available_gib", "swap_used_gib", "load1", "free_work_gib", "free_root_gib",
                    "heartbeat_errors", "api"):
            self.assertIn(key, second)

    def test_kernel_alarm_goes_out_with_the_heartbeat_line(self):
        """host-monitor.jsonl dies with a lost runner; the newest alarming kernel line must not."""
        fake = heartbeat.OPENER = FakeGitHub()
        logs = ["[  10.000000] booted", "[  11.000000] BUG: something at boot, before the experiment"]

        def dmesg(argv, **kwargs):
            return subprocess.CompletedProcess(argv, 0, "\n".join(logs) + "\n", "")
        hb = self.make(run=dmesg)
        sample = hb.sample()
        hb.monitor(sample)
        hb.beat(sample)
        self.assertEqual(hb.alarm, "")                           # the boot log's old lines are not news
        self.assertNotIn("kernel:", hb.history[-1])
        logs += [f"[  40.000000] Out of memory: Killed process 4321 (qemu-system-x86) {PASSWORD}"]
        sample = hb.sample()
        hb.monitor(sample)
        hb.beat(sample)
        self.assertIn("| kernel: [  40.000000] Out of memory: Killed process 4321", hb.history[-1])
        output = fake.requests[-1]["body"]["output"]
        self.assertTrue(output["title"].startswith("KERNEL: "))
        self.assertIn("Out of memory", output["summary"])
        self.assertNotIn(PASSWORD, json.dumps(fake.requests[-1]["body"]) + hb.history[-1])
        logs += ["[  50.000000] e1000e: link up"]                # nothing alarming since: the last alarm stays
        sample = hb.sample()
        hb.monitor(sample)
        hb.beat(sample)
        self.assertIn("Out of memory", hb.history[-1])

    def test_thread_beats_and_ends_with_the_final_line(self):
        fake = heartbeat.OPENER = FakeGitHub()
        hb = self.make(beat_seconds=0.05, monitor_seconds=0.02)
        hb.start()
        time.sleep(0.3)
        started = time.time()
        hb.stop(final="phase install: ran")
        self.assertLess(time.time() - started, 5)
        self.assertFalse(hb._thread.is_alive())
        self.assertTrue(hb._thread.daemon)
        self.assertGreaterEqual(len(fake.requests), 2)
        self.assertIn("phase install: ran", hb.history[-1])
        self.assertGreaterEqual(len((self.out / "host-monitor.jsonl").read_text().splitlines()), 3)

    def test_self_test(self):
        heartbeat.OPENER = FakeGitHub()
        record = self.make().self_test()
        self.assertEqual((record["api"], record["check_run_id"], record["enabled"]), ("accepted", 4242, True))
        heartbeat.OPENER = FakeGitHub(fail=urllib.error.HTTPError("u", 403, "Resource not accessible", {}, None))
        record = self.make().self_test()
        self.assertTrue(record["api"].startswith("HTTPError 403"))
        self.assertIsNone(record["check_run_id"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
