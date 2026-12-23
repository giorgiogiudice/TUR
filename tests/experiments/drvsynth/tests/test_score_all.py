# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of the parts of bench/score_all.py that run without a device:
the public summary and the copying of a candidate.

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import argparse
import contextlib
import getpass
import io
import json
import pathlib
import sys
import tempfile
import unittest

BENCH = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(BENCH / "bench"))
import score_all  # noqa: E402


class Summary(unittest.TestCase):
    def test_quiet_summary_has_counts_only(self):
        with tempfile.TemporaryDirectory() as t:
            out = pathlib.Path(t)
            (out / "detail").mkdir()
            (out / "detail" / "score-candidate-r1.md").write_text("| handshake | FAIL | nonce 0x1234 |\n")
            (out / "summary.json").write_text(json.dumps({
                "device": "d2", "features": 20, "suite_valid": True, "suite": {},
                "candidates": {
                    "candidate-r1": {"status": "scored", "passed": 17, "total": 20},
                    "candidate-r2": {"status": "timeout", "passed": None, "total": None}}}))
            quiet = score_all.summary(out, quiet=True)
            self.assertIn("Suite valid: **yes**", quiet)
            self.assertIn("Candidates scored: **1** of 2", quiet)
            self.assertIn("| candidate-r1 | 17 of 20 |", quiet)
            self.assertIn("| candidate-r2 | timeout |", quiet)
            self.assertNotIn("handshake", quiet)
            self.assertIn("handshake", score_all.summary(out, quiet=False))

    def test_missing_results(self):
        with tempfile.TemporaryDirectory() as t:
            self.assertIn("No scoring results", score_all.summary(pathlib.Path(t), quiet=True))


class Install(unittest.TestCase):
    def test_links_are_not_followed(self):
        with tempfile.TemporaryDirectory() as t:
            root = pathlib.Path(t)
            cand = root / "cand"
            (cand / "lib").mkdir(parents=True)
            (cand / "gadget.py").write_text("print('hi')\n")
            (cand / "lib" / "util.py").write_text("x = 1\n")
            (root / "secret.txt").write_text("sealed\n")
            (cand / "steal.txt").symlink_to(root / "secret.txt")
            (cand / "dir-link").symlink_to(root)
            old = score_all.DRIVERS
            score_all.DRIVERS = root / "drivers"
            try:
                batch = score_all.Batch.__new__(score_all.Batch)
                batch.args = argparse.Namespace(quiet=True)
                dest = batch.install(cand, "candidate-r1", getpass.getuser())
            finally:
                score_all.DRIVERS = old
            self.assertEqual(sorted(p.relative_to(dest).as_posix() for p in dest.rglob("*")),
                             ["gadget.py", "lib", "lib/util.py"])
            self.assertEqual(dest.stat().st_mode & 0o777, 0o700)


class ExtraUnit(unittest.TestCase):
    """The order of devices and scorer calls, with the device and the scorer replaced."""

    def batch(self, extra, fail=()):
        calls = []

        class Fake(score_all.Batch):
            def plug(self, unit, users, device_args=None):
                calls.append(("plug", unit, tuple(device_args or ())))
                return "/run/" + unit

            def unplug(self, unit, users):
                calls.append(("unplug", unit))

            def install(self, src, name, user):
                calls.append(("install", name))
                return score_all.DRIVERS / name

            def cmd(self, argv, timeout, show=False, log=None):
                command = argv[3]
                if command == "validate":
                    return 0
                name = argv[argv.index("--name") + 1]
                calls.append((command, name, argv[argv.index("--run-dir") + 1]))
                if (command, name) in fail:
                    return 1
                if command == "run":
                    (self.out / "detail" / f"score-{name}.json").write_text('{"passed": 1, "total": 1}')
                return 0

        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        b = Fake.__new__(Fake)
        b.args = argparse.Namespace(quiet=True, user="u", suite_user="s", command_timeout=9, budget=9, deadline=900)
        b.out, b.started, b.emulator = pathlib.Path(t.name), score_all.time.monotonic(), None
        for sub in ("runs", "detail", "logs"):
            (b.out / sub).mkdir()
        b.m = {"id": "d2", "scorer": "score.py", "program": "p.py", "suite": {"reference": "reference/p.py",
               "wrong-a": "wrong/a/p.py", "wrong-b": "wrong/b/p.py"}, "fresh_args": ["x"]}
        if extra:
            b.m["extra_unit_args"] = ["--big"]
        b.summary = {"suite": {}, "candidates": {}, "suite_valid": None}
        old = score_all.BENCH
        score_all.BENCH = b.out
        self.addCleanup(setattr, score_all, "BENCH", old)
        run = b.out / "candidates" / "d2" / "r1"
        run.mkdir(parents=True)
        (run / "p.py").write_text("")
        with contextlib.redirect_stdout(io.StringIO()):
            b.suite()
            b.candidates()
        return calls, b.summary

    def test_without_one_nothing_changes(self):
        calls, summary = self.batch(False)
        self.assertEqual([c[1] for c in calls if c[0] == "plug"], ["suite", "candidate-r1"])
        self.assertFalse([c for c in calls if c[0] == "unit"])
        self.assertEqual(summary["candidates"]["candidate-r1"]["passed"], 1)

    def test_unit_runs_first_on_a_device_of_its_own(self):
        calls, summary = self.batch(True)
        self.assertEqual([c[1:] for c in calls if c[0] == "plug"], [
            ("suite-extra-unit", ("--big",)), ("suite", ()),
            ("candidate-r1-extra-unit", ("--big",)), ("candidate-r1", ())])
        self.assertEqual([c for c in calls if c[1:2] == ("candidate-r1",) and c[0] in ("unit", "run")], [
            ("unit", "candidate-r1", "/run/candidate-r1-extra-unit"), ("run", "candidate-r1", "/run/candidate-r1")])
        self.assertEqual([c[1] for c in calls if c[0] == "unit"], ["reference", "wrong-a", "wrong-b", "candidate-r1"])
        self.assertLess(calls.index(("unplug", "suite-extra-unit")), calls.index(("plug", "suite", ())))
        self.assertEqual(summary["suite"]["reference"]["status"], "scored")

    def test_a_unit_that_does_not_finish_is_not_a_score(self):
        _calls, summary = self.batch(True, fail={("unit", "candidate-r1"), ("unit", "wrong-a")})
        self.assertEqual(summary["candidates"]["candidate-r1"]["status"], "error on the extra unit")
        self.assertIsNone(summary["candidates"]["candidate-r1"]["passed"])
        self.assertIsNone(summary["suite"]["wrong-a"]["passed"])
        self.assertEqual(summary["suite"]["wrong-b"]["passed"], 1)


class Manifest(unittest.TestCase):
    def test_d2_always_has_the_largest_unit(self):
        m = score_all.manifest.load("d2")
        args = score_all.manifest.expand(m["extra_unit_args"])
        self.assertEqual(args[args.index("--storage-mib") + 1], "16")
        self.assertNotIn("extra_unit_args", score_all.manifest.load("c0"))


if __name__ == "__main__":
    unittest.main()
