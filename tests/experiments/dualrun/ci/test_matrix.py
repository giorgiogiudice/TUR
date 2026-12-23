#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of the part records (ci/parts.py) and of the resume matrix's bookkeeping (ci/matrix.py).

    python3 -B test_matrix.py        (run by ci/lint.sh)

Fisher's exact test is compared with values worked out by hand from the binomial coefficients, the classic tea
tasting among them. The phase itself, with stand-ins, is in test_phases.py.
"""

from __future__ import annotations

import pathlib
import sys
import unittest

CI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(CI))
sys.path.insert(0, str(CI.parent))
sys.dont_write_bytecode = True

import matrix  # noqa: E402
from experiment import parse_utc  # noqa: E402
from matrix import FRESH, RESUMED, STALLED, TUR, WINDOWS  # noqa: E402
from parts import DONE, FAILED, NOT_DONE, Parts, missing  # noqa: E402


def rows(tur: str, windows: str) -> list[dict]:
    """R, F, S, x per attempt of each order."""
    name = {"R": RESUMED, "F": FRESH, "S": STALLED, "x": "not done: a reason"}
    return [{"attempt": n, "order": o, "outcome": name[c]} for o, text in ((TUR, tur), (WINDOWS, windows))
            for n, c in enumerate(text, start=1)]


class PartRecords(unittest.TestCase):
    def test_declared_parts_are_not_done_until_they_are(self):
        saves = []
        parts = Parts(["a", "b", "c", "d"], saved=lambda: saves.append(1))
        self.assertEqual(missing(parts.records), ["a", "b", "c", "d"])
        parts.set("a", DONE, seconds=1.26, evidence=["x.json"])
        parts.set("b", FAILED, "Windows\n did not")
        parts.set("c", NOT_DONE, "the agent was silent")
        parts.not_asked("d", "nothing to resume")
        self.assertEqual(parts.records[0], {"name": "a", "asked": True, "result": "done", "seconds": 1.3, "evidence": ["x.json"]})
        self.assertEqual((parts["b"]["result"], parts["b"]["why"]), ("failed", "Windows did not"))
        self.assertEqual(parts["c"]["result"], "not done: the agent was silent")
        self.assertEqual((parts["d"]["asked"], parts.was("d")), (False, NOT_DONE))
        self.assertEqual(missing(parts.records), ["c"])            # failed is a measurement; not asked is not missing
        self.assertGreaterEqual(len(saves), 4)
        with self.assertRaises(ValueError):
            parts.set("a", "ran")


class Fisher(unittest.TestCase):
    def test_known_tables(self):
        tea = matrix.fisher(3, 1, 1, 3)                             # the lady tasting tea: 17/70 and 34/70
        self.assertAlmostEqual(tea["one_sided"], 17 / 70, 12)
        self.assertAlmostEqual(tea["two_sided"], 34 / 70, 12)
        self.assertAlmostEqual(matrix.fisher(4, 0, 0, 4)["one_sided"], 1 / 70, 12)
        table = matrix.fisher(1, 9, 11, 3)                          # Wikipedia's "studying" table
        self.assertAlmostEqual(table["other_side"], 0.001379728, 8)
        self.assertAlmostEqual(table["two_sided"], 0.002759456, 8)

    def test_the_tables_of_report_5_27(self):
        for failed, p in ((3, 0.1), (4, 70 / 1820), (5, 56 / 4368), (8, 1 / 12870)):
            self.assertAlmostEqual(matrix.fisher(failed, 8 - failed, 0, 8)["one_sided"], p, 12, failed)
        self.assertAlmostEqual(matrix.fisher(4, 2, 0, 6)["one_sided"], 15 / 495, 12)
        self.assertAlmostEqual(matrix.fisher(5, 3, 1, 7)["one_sided"], 476 / 8008, 12)
        self.assertAlmostEqual(matrix.fisher(6, 2, 1, 7)["one_sided"], 232 / 11440, 12)

    def test_edges(self):
        self.assertEqual(set(matrix.fisher(0, 8, 0, 8).values()), {1.0})
        self.assertEqual(set(matrix.fisher(0, 0, 0, 0).values()), {1.0})
        with self.assertRaises(ValueError):
            matrix.fisher(-1, 1, 1, 1)
        for a in range(5):                                          # the two one-sided tails overlap in the table itself
            t = matrix.fisher(a, 4 - a, 2, 3)
            self.assertGreater(t["one_sided"] + t["other_side"], 1)
            self.assertLessEqual(max(t.values()), 1)

    def test_no_failure(self):
        self.assertAlmostEqual(matrix.rate_below(16), 0.1707, 4)
        self.assertAlmostEqual(matrix.rate_below(12), 0.2209, 4)
        self.assertIsNone(matrix.rate_below(0))


class Bookkeeping(unittest.TestCase):
    def test_orders_alternate(self):
        self.assertEqual(matrix.orders(4, TUR), [TUR, WINDOWS, TUR, WINDOWS])
        for n in (4, 8, 16):
            for first in (TUR, WINDOWS):
                asked = matrix.orders(n, first)
                self.assertEqual((asked[0], asked.count(TUR), asked.count(WINDOWS)), (first, n // 2, n // 2))

    def test_how_many_are_enough(self):
        self.assertEqual([matrix.needed(n) for n in (16, 8, 4)], [6, 3, 2])
        self.assertTrue(matrix.enough(rows("RRRRRRxx", "RRRRRRRR"), 16))
        self.assertFalse(matrix.enough(rows("RRRRRxxx", "RRRRRRRR"), 16))
        self.assertFalse(matrix.enough([], 4))

    def test_what_failed_at_fast_startup_is_never_counted(self):
        early = [dict(r, outcome=k + ": why") for r, k in zip(rows("RR", ""), matrix.BEFORE)]
        done = matrix.reading(rows("SSSSRR", "RRRRRRRR") + early, 16)
        self.assertEqual((done["counts"][TUR]["measured"], done["counts"][TUR]["not resumed"]), (6, 4))
        self.assertEqual((done["measured"], done["failures"], done["fisher"]["one_sided"]), (14, 4, 0.01499))
        self.assertEqual([done["counts"][TUR][k] for k in matrix.BEFORE], [1, 1])
        self.assertFalse(matrix.enough(rows("RRRRR", "RRRRRRRR") + early, 16))       # five and two are not six
        self.assertIn("2 attempts failed already at Fast Startup", matrix.reading(rows("RRRRR", "R" * 8) + early, 16)["text"])
        self.assertEqual(matrix.compact(early), "1T:d 2T:f")

    def test_steps(self):
        self.assertEqual([s for s in matrix.STEPS[matrix.FAST] if "fast" not in s], matrix.STEPS[matrix.COLD])
        steps = Parts(matrix.STEPS[matrix.FAST])
        steps.set("order", DONE)
        self.assertEqual(matrix.stopped_at({"steps": steps.records}), "start: not done")
        steps.set("start", DONE)
        steps.set("fast-startup-shutdown", FAILED, "hung")
        self.assertEqual(matrix.stopped_at({"steps": steps.records}), "fast-startup-shutdown: failed")
        self.assertIsNone(matrix.stopped_at({}))

    def test_readings(self):
        for tur, windows, verdict in (
                ("SSSSRRRR", "RRRRRRRR", "TUR's order fails more"), ("SFSFSSSS", "RRRRRRRR", "TUR's order fails more"),
                ("SSSRRRRR", "RRRRRRRR", "undetermined"), ("SSSSSRRR", "SRRRRRRR", "undetermined"),
                ("SSSSSSRR", "SRRRRRRR", "TUR's order fails more"), ("RRRRRRRR", "SSSSRRRR", "Windows' order fails more"),
                ("RRRRRRRR", "RRRRRRRR", "no failure"), ("SSSSSSSS", "SSSSSSSS", "undetermined"),
                ("SSSSSxxx", "RRRRRRRR", "not enough"), ("SSSSRRxx", "RRRRRRxx", "TUR's order fails more")):
            self.assertEqual(matrix.reading(rows(tur, windows), 16)["verdict"], verdict, (tur, windows))
        done = matrix.reading(rows("SFRRRRRx", "RRRRRRRR"), 16)
        self.assertEqual(done["counts"][TUR], {RESUMED: 5, FRESH: 1, STALLED: 1, "not done": 1, "measured": 7, "not resumed": 2,
                                                **{k: 0 for k in matrix.BEFORE}})
        self.assertIn("below 17 %".replace(" %", "%"), matrix.reading(rows("R" * 8, "R" * 8), 16)["text"])
        self.assertIn("not needed for a failure", matrix.reading(rows("SSRRRRRR", "SSRRRRRR"), 16)["text"])

    def test_what_an_answer_means(self):
        at = lambda minute, second=0: f"2026-12-23T02:{minute:02d}:{second:02d}.5000000Z"
        before = {"boot": at(10), "now": at(12), "boot_types": [{"t": at(10, 3), "type": "0x0"}]}
        after = lambda boot, *types: {"boot": boot, "now": at(15), "boot_types": [{"t": t, "type": k} for t, k in types]}
        judge = lambda *a: matrix.answered(before, after(*a), parse_utc)[0]
        cold = (at(10, 3), "0x0")
        setup = ("2026-12-23T10:08:57.5000000Z", "0x0")             # Setup's first start, its clock hours ahead
        self.assertEqual(judge(at(10), (at(13), "0x2"), cold, setup), RESUMED)
        self.assertEqual(judge(at(13), (at(13, 3), "0x0"), cold), FRESH)
        self.assertEqual(judge(at(10, 1), cold, setup), RESUMED)    # nothing logged yet: Windows' boot time decides
        self.assertEqual(judge(at(13), cold), FRESH)
        self.assertTrue(judge(at(10), (at(13), "0x1"), cold).startswith("not done"))
        self.assertTrue(judge(None, cold).startswith("not done"))
        self.assertTrue(matrix.answered({}, after(at(13)), parse_utc)[0].startswith("not done"))
        self.assertTrue(matrix.answered(before, {}, parse_utc)[0].startswith("not done"))

    def test_the_files(self):
        record = {"attempts_asked": 16, "rows": []}
        self.assertIn("0 of 16 attempts recorded", matrix.markdown(record))
        record["rows"] = [dict(r, why="a | b", files=["sessions/x/"], image_verified=True) for r in rows("SR", "RF")]
        record["reading"] = matrix.reading(record["rows"], 16)
        text = matrix.markdown(dict(record, stopped="the time budget"))
        self.assertIn("a \\| b", text)
        self.assertIn("| TUR first | 1 | 1 | 0 | 1 | 0 | 0 |", text)
        self.assertIn("| Windows first | 1 | 1 | 1 | 0 | 0 | 0 |", text)
        self.assertIn("Stopped early: the time budget", text)
        self.assertEqual(matrix.compact(record["rows"]), "1T:S 2T:R 1W:R 2W:F")


if __name__ == "__main__":
    unittest.main()
