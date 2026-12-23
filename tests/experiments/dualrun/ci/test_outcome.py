#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of the workflow's last step (ci/outcome.py), run as the workflow runs it: `python3 -I`.

    python3 -B test_outcome.py        (run by ci/lint.sh)
"""

from __future__ import annotations

import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parent / "outcome.py"
SELECTED = "install,native0,native0b,states-a,swap,states-b,locked-guest,final"


class Outcome(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="outcome-test-")
        self.addCleanup(folder.cleanup)
        self.results = pathlib.Path(folder.name) / "results.json"
        self.summary = pathlib.Path(folder.name) / "summary.md"

    def run_it(self, selected: str = SELECTED) -> tuple[int, str]:
        done = subprocess.run([sys.executable, "-I", str(SCRIPT), "--results", str(self.results), "--selected", selected,
                               "--summary", str(self.summary)], capture_output=True, text=True, timeout=30)
        self.assertEqual(done.stderr, "")
        self.assertIn(done.stdout, self.summary.read_text())          # the same lines in the job summary
        return done.returncode, done.stdout

    def write(self, **statuses):
        phases = {name: {"status": "ran"} for name in SELECTED.split(",")}
        for name, record in statuses.items():
            name = name.replace("_", "-")
            if record is None:
                del phases[name]
            else:
                phases[name] = record
        self.results.write_text(json.dumps({"phases": phases}))

    def test_every_phase_ran(self):
        self.write()
        code, said = self.run_it()
        self.assertEqual(code, 0)
        self.assertIn("Every selected phase ran", said)

    def test_run_48697718409_would_have_been_red(self):
        self.write(swap={"status": "refused: Windows is not shut down cleanly, even after a cleaning start"},
                   states_b={"status": "not run", "reason": "not started: the order was not swapped"},
                   locked_guest={"status": "not run: Windows was not left shut down cleanly"})
        code, said = self.run_it()
        self.assertEqual(code, 1)
        self.assertEqual(said.splitlines(), [
            "3 problem(s) with the 8 selected phases:",
            "- swap: refused: Windows is not shut down cleanly, even after a cleaning start",
            "- states-b: not run: not started: the order was not swapped",
            "- locked-guest: not run: Windows was not left shut down cleanly"])

    def test_missing_stopped_and_failed_phases(self):
        self.write(final=None, swap={"limit_minutes": 15}, states_a={"status": "stopped by the time limit"},
                   states_b={"status": "harness error", "harness_error": "OSError:\n no space"})
        code, said = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("- final: missing", said)
        self.assertIn("- swap: no status", said)
        self.assertIn("- states-a: stopped by the time limit", said)
        self.assertIn("- states-b: harness error: OSError: no space", said)       # one line each

    def test_a_part_that_was_not_done_makes_the_run_red(self):
        part = lambda name, result, **more: dict({"name": name, "asked": True, "result": result, "seconds": 1.5}, **more)
        good = [part("prepare", "done"), part("resume", "failed", why="stalled | frozen"),
                part("shutdown", "not done: nobody to ask", asked=False)]
        self.write(states_b={"status": "ran", "parts": good})
        code, said = self.run_it()
        self.assertEqual(code, 0)                       # a failed resume is a measurement; not asked is not missing
        self.assertIn("| states-b | resume | yes | failed: stalled \\| frozen | 1.5 |", said)
        # Run 51222898415: "ran", and half of it never asked for.
        for result in ("not done: agent silent twice", "not done", None, "ran"):
            self.write(states_b={"status": "ran", "parts": [*good, part("hibernate", result)]})
            code, said = self.run_it()
            self.assertEqual(code, 1, result)
            self.assertIn("- states-b, part hibernate: ", said)
        self.write(states_b={"status": "not done: hibernate", "parts": [*good, part("hibernate", "not done: x")]})
        self.assertIn("2 problem(s)", self.run_it()[1])
        self.write(states_b={"status": "ran", "parts": "nonsense"})
        self.assertEqual(self.run_it()[0], 0)

    def test_only_the_selected_phases_count(self):
        self.write(states_b={"status": "not run"})
        self.assertEqual(self.run_it("install,native0,final")[0], 0)

    def test_results_missing_or_unreadable_or_empty(self):
        code, said = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("results.json could not be read (FileNotFoundError", said)
        for content in ("", "{", "[]", "{}", '{"phases": []}'):
            self.results.write_text(content)
            self.assertEqual(self.run_it()[0], 1, content)

    def test_no_selection(self):
        self.write()
        code, said = self.run_it("")
        self.assertEqual(code, 1)
        self.assertIn("selection of phases was not recorded", said)


if __name__ == "__main__":
    unittest.main()
