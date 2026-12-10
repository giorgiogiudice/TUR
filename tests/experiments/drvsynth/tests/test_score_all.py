# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of the parts of bench/score_all.py that run without a device:
the public summary and the copying of a candidate.

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import argparse
import getpass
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


if __name__ == "__main__":
    unittest.main()
