# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit test of bench/sessions.py's fail-fast: a first session in which every
action failed and no USB packet was captured stops the capture. A fake
session runner stands in for Wine and the device.

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import contextlib
import io
import pathlib
import sys
import types
import unittest

BENCH = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(BENCH / "bench"))
import sessions  # noqa: E402  (loads the windows-drivers harness modules: definitions only)


class FakeScenario:
    def __init__(self) -> None:
        self.checks: list[tuple[str, bool, str]] = []

    def check(self, name, ok, detail=""):
        self.checks.append((name, bool(ok), detail))


def bench_with(outcomes: list[tuple[int, int, int]]):
    """A Bench whose sessions return the given (wrong, actions, packets) in turn."""
    b = sessions.Bench.__new__(sessions.Bench)
    b.dev = types.SimpleNamespace(SESSIONS=[(f"session {i}", []) for i in range(1, len(outcomes) + 1)])
    b.stopped = ""
    b.ran = []

    def session(sc, number, title, actions, boot):
        b.ran.append(number)
        return outcomes[number - 1]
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
        self.assertTrue(b.stopped)

    def test_partly_working_or_capturing_sessions_go_on(self):
        for first in [(6, 7, 0), (7, 7, 12), (0, 7, 120)]:
            b = bench_with([first, (8, 8, 0), (0, 10, 140)])
            sc, out = run(b)
            self.assertEqual(b.ran, [1, 2, 3], first)
            self.assertEqual(sc.checks, [])
            self.assertNotIn("STOPPED", out)

    def test_only_the_first_session_can_stop_it(self):
        b = bench_with([(0, 7, 120), (8, 8, 0), (0, 10, 140)])
        run(b)
        self.assertEqual(b.ran, [1, 2, 3])


if __name__ == "__main__":
    unittest.main()
