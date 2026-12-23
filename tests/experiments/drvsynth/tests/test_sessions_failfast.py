# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of bench/sessions.py's time limits and fail-fast: a first session
in which every action failed and no USB packet was captured stops the
capture, so do two sessions in a row that ran out of time, the deadline and
SIGTERM; results are written after every session. Fakes stand in for Wine,
usbmon and the device.

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import pathlib
import signal
import sys
import tempfile
import time
import types
import unittest
from unittest import mock

BENCH = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(BENCH / "bench"))
import sessions  # noqa: E402  (loads the windows-drivers harness modules: definitions only)


class FakeScenario:
    def __init__(self) -> None:
        self.checks: list[tuple[str, bool, str]] = []

    def check(self, name, ok, detail=""):
        self.checks.append((name, bool(ok), detail))


def bench_with(outcomes: list[tuple]):
    """A Bench whose sessions return the given (wrong, actions, packets[, hung]) in turn."""
    b = sessions.Bench.__new__(sessions.Bench)
    b.dev = types.SimpleNamespace(SESSIONS=[(f"session {i}", []) for i in range(1, len(outcomes) + 1)])
    b.stopped = ""
    b.deadline = time.monotonic() + 100
    b.ran, b.written = [], []
    b.write_results = lambda: b.written.append(len(b.ran))

    def session(sc, number, title, actions, boot):
        b.ran.append(number)
        return (*outcomes[number - 1], False)[:4]
    b.session = session
    return b


def run(b) -> tuple[FakeScenario, str]:
    sc, out = FakeScenario(), io.StringIO()
    with contextlib.redirect_stdout(out):
        b.run_sessions(sc)
    return sc, out.getvalue()


class FailFast(unittest.TestCase):
    def test_dead_first_session_stops_the_capture(self):
        b = bench_with([(7, 7, 0), (8, 8, 0), (10, 10, 0)])
        sc, out = run(b)
        self.assertEqual(b.ran, [1])
        self.assertIn("STOPPED: session 1: all 7 actions failed and no USB packet was captured", out)
        self.assertIn(("first-session-reached-the-device", False), [(n, ok) for n, ok, _ in sc.checks])
        self.assertEqual(b.stopped, "first-session-dead")
        self.assertEqual(b.written, [1])

    def test_partly_working_or_capturing_sessions_go_on(self):
        for first in [(6, 7, 0), (7, 7, 12), (0, 7, 120)]:
            b = bench_with([first, (8, 8, 0), (0, 10, 140)])
            sc, out = run(b)
            self.assertEqual(b.ran, [1, 2, 3], first)
            self.assertEqual(sc.checks, [])
            self.assertNotIn("STOPPED", out)
            self.assertEqual(b.written, [1, 2, 3])

    def test_only_the_first_session_can_be_dead(self):
        b = bench_with([(0, 7, 120), (8, 8, 0), (0, 10, 140)])
        run(b)
        self.assertEqual(b.ran, [1, 2, 3])

    def test_two_hung_sessions_in_a_row_stop_the_capture(self):
        b = bench_with([(0, 7, 120), (5, 8, 71, True), (8, 8, 0, True), (0, 5, 40)])
        sc, _ = run(b)
        self.assertEqual((b.ran, b.stopped), ([1, 2, 3], "two-sessions-hung"))
        self.assertEqual([n for n, ok, _ in sc.checks if not ok], ["driver-not-blocked"])
        self.assertEqual(b.written, [1, 2, 3])

    def test_one_hung_session_does_not(self):
        b = bench_with([(3, 7, 120, True), (0, 8, 71), (2, 8, 10, True), (0, 5, 40)])
        run(b)
        self.assertEqual((b.ran, b.stopped), ([1, 2, 3, 4], ""))

    def test_deadline_stops_before_the_next_session(self):
        b = bench_with([(0, 7, 120), (0, 8, 71)])
        b.deadline = time.monotonic() - 1
        run(b)
        self.assertEqual((b.ran, b.stopped), ([], "deadline"))


class OneSession(unittest.TestCase):
    """Bench.session itself, with a fake program run and capture."""

    def play(self, codes: list, budget: float = 120):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = pathlib.Path(tmp.name)
        (root / "captures").mkdir()
        b = sessions.Bench.__new__(sessions.Bench)
        b.out, b.device, b.application, b.spdx_md = root, {"bus": 1, "dev": 2}, "usbmon", []
        b.args = types.SimpleNamespace(neutral=True)
        b.world = types.SimpleNamespace(state=lambda: {}, set=lambda **k: None)
        b.counter, b.index, b.timings, b.runs = 0, [], [], []
        b.deadline = b.session_end = time.monotonic() + 100

        class Capture:
            error = None

            def __init__(self, bus, dev, path, application):
                self.path, self.started_at = path, time.time()

            def start(self):
                pathlib.Path(self.path).write_bytes(sessions.usbmon.shb("usbmon") + sessions.usbmon.idb("usbmon1"))
                return self

            def stop(self):
                return 5

        def run_program(sc, name, args, step, timeline, t0):
            b.runs.append(name)
            return codes[len(b.runs) - 1]
        b.run_program, b.output = run_program, lambda sc, name: []
        sc = FakeScenario()
        steps = [sessions.Step(f"action {i}", ["job"], []) for i in range(len(codes))]
        with mock.patch.object(sessions.usbmon, "Capture", Capture), \
                mock.patch.object(sessions, "SESSION_BUDGET", budget), mock.patch.object(time, "sleep", lambda s: None):
            result = b.session(sc, 2, "title", steps, boot=False)
        return b, sc, result

    def test_all_right(self):
        b, _, result = self.play([0, 0, 0])
        self.assertEqual(result, (0, 3, 5, False))
        self.assertEqual(b.timings[0]["hung"], "")

    def test_a_command_out_of_time_ends_the_session(self):
        b, sc, result = self.play([0, "timeout", 0, 0])
        self.assertEqual(len(b.runs), 2)
        self.assertEqual(result, (3, 4, 5, True))
        self.assertEqual([d for n, ok, d in sc.checks if n.endswith("-job:output") and not ok][1:], ["not run"] * 2)
        self.assertIn("session-02:in-time", [n for n, ok, _ in sc.checks if not ok])
        self.assertTrue((b.out / "captures" / "session-02.txt").is_file())
        self.assertTrue((b.out / "captures" / "session-02.timeline.json").is_file())

    def test_a_spent_budget_ends_the_session(self):
        b, _, result = self.play([0, 0], budget=0)
        self.assertEqual((b.runs, result), ([], (2, 2, 5, True)))


class Interrupted(unittest.TestCase):
    """The alarm (deadline) and SIGTERM during a session: cleaned up, results written."""

    def interrupted_by(self, send) -> tuple[dict, list]:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = pathlib.Path(tmp.name)
        (root / "captures").mkdir()
        done = []
        record = {"scenario": "x", "title": "x", "checks": [], "notes": []}
        sc = types.SimpleNamespace(
            check=lambda n, ok, d="": record["checks"].append({"name": n, "result": "PASS" if ok else "FAIL",
                                                               "detail": d}),
            logs=lambda: "", finish=lambda: done.append("finish"), note=lambda t: None)
        b = sessions.Bench.__new__(sessions.Bench)
        nothing = lambda *a, **k: None  # noqa: E731
        b.h = types.SimpleNamespace(scenario=lambda *a, **k: sc, grant=nothing, boot=nothing, results=[record],
                                    kill=lambda sc: done.append("kill"), revoke=nothing, evidence=root)
        b.k = types.SimpleNamespace(install_runtime=nothing, install_package=nothing)
        b.args = types.SimpleNamespace(evidence=str(root))
        b.dev = types.SimpleNamespace(SESSIONS=[("a", []), ("b", [])], DRIVER_INF="x.inf", DRIVER_LOG_STEPS=())
        b.out, b.device, b.index, b.timings, b.spdx_md, b.stopped = root, {"node": "n"}, [], [], [], ""
        b.deadline, b.overlay = time.monotonic() + 100, nothing

        def session(*a, **k):
            send()
            time.sleep(10)
            self.fail("not interrupted")
        b.session = session
        old = {s: signal.signal(s, sessions._on_signal) for s in (signal.SIGALRM, signal.SIGTERM)}
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                b.run()
                b.write_results()
        finally:
            for s, handler in old.items():
                signal.signal(s, handler)
        return json.loads((root / "results.json").read_text()), done

    def test_alarm(self):
        doc, done = self.interrupted_by(lambda: signal.setitimer(signal.ITIMER_REAL, 0.05))
        self.assertEqual((doc["stopped"], doc["sessions_planned"], doc["sessions"]), ("deadline", 2, []))
        self.assertEqual(done, ["kill", "finish"])

    def test_sigterm(self):
        doc, done = self.interrupted_by(lambda: os.kill(os.getpid(), signal.SIGTERM))
        self.assertEqual(doc["stopped"], "terminated")
        self.assertIn("capture-not-interrupted", [c["name"] for c in doc["scenarios"][0]["checks"]])
        self.assertEqual(done, ["kill", "finish"])


class Limits(unittest.TestCase):
    def test_each_limit_is_below_the_next(self):
        s = sessions
        self.assertLess(s.COMMAND_TIMEOUT, s.SESSION_BUDGET)
        self.assertLess(s.BOOT_TIMEOUT + s.SESSION_BUDGET, s.DEADLINE)
        script = (BENCH / "bench" / "ci-capture.sh").read_text().splitlines()
        limits = [(int(w[2]), int(w[3])) for w in (line.split() for line in script)
                  if w[:2] == ["timeout", "-k"]]
        self.assertEqual(len(limits), 4)
        self.assertLess(s.DEADLINE + 15 + s.CLEANUP_BUDGET, limits[-1][1])
        self.assertLess(sum(k + t for k, t in limits), 20 * 60)


if __name__ == "__main__":
    unittest.main()
