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


def saved(order: str, fast: str, hibernation: str, **more) -> list[dict]:
    """Attempts with their two power-ons: one letter each; '-' for a power-on that did not take place."""
    name = {"R": RESUMED, "F": FRESH, "S": STALLED, "x": "not done: a reason", "r": RESUMED + ": the agent silent"}
    return [dict({"attempt": n, "order": order, "outcome": name.get(h, "Fast Startup resume failed: x"), "agent": "silent" if h == "r" else "answered",
                  "power_ons": [{"from": k, "outcome": name[c], "agent": "silent" if c == "r" else "answered"}
                                for k, c in ((matrix.FROM_FAST, f), (matrix.FROM_HIBERNATION, h)) if c != "-"]}, **more)
            for n, (f, h) in enumerate(zip(fast, hibernation), start=1)]


class Report530(unittest.TestCase):
    AT = staticmethod(lambda h, m, s=0: f"2026-12-23T{h:02d}:{m:02d}:{s:02d}.5000000Z")

    def test_every_power_on_is_counted_once(self):
        # Run 51242775389 by these rules: 15 of TUR's counted with two failures, 16 of Windows' with none.
        done = matrix.pooled(saved(TUR, "RRRRRRRS", "RRRRSrR-") + saved(WINDOWS, "R" * 8, "RRRrRRRR"), 16, matrix.FAST)
        self.assertEqual([(done["counts"][o]["measured"], done["counts"][o]["not resumed"]) for o in (TUR, WINDOWS)], [(15, 2), (16, 0)])
        self.assertEqual((done["verdict"], done["fisher"]["one_sided"], done["needed_per_order"]), ("undetermined", 0.22581, 12))
        self.assertEqual(done["agent_silent"], {TUR: 1, WINDOWS: 1})
        self.assertEqual(done["by_kind"][matrix.FROM_FAST][TUR][STALLED], 1)
        self.assertEqual(matrix.pooled(saved(TUR, "-" * 8, "R" * 8), 16, matrix.COLD)["needed_per_order"], 6)
        self.assertEqual(matrix.pooled(saved(TUR, "RRRRRRxx", "RRRRRxxx") + saved(WINDOWS, "R" * 8, "R" * 8), 16, matrix.FAST)["verdict"],
                         "not enough")

    def test_the_thresholds_of_the_report(self):
        least = lambda n, other: next(a for a in range(n + 1) if matrix.fisher(a, n - a, other, n - other)["one_sided"] <= matrix.ALPHA)
        self.assertEqual([least(16, w) for w in range(5)], [5, 6, 8, 9, 10])
        self.assertEqual([least(8, w) for w in range(3)], [4, 6, 7])
        self.assertAlmostEqual(matrix.fisher(4, 12, 0, 16)["one_sided"], 0.0506, 4)
        self.assertAlmostEqual(matrix.rate_below(32), 0.0894, 4)

    def test_the_question_of_the_stop_errors(self):
        crash = [{"after": matrix.FROM_HIBERNATION}]
        def table(tur, windows, silent=0):
            rows_ = [dict(r, stop_errors=crash if n < k else None) for o, k, m in ((TUR, *tur), (WINDOWS, *windows))
                     for n, r in enumerate(saved(o, "R" * m, "R" * m))]
            return matrix.stop_error_reading(rows_ + saved(WINDOWS, "R" * silent, "r" * silent, stop_errors=crash), 16)
        self.assertEqual(table((1, 5), (5, 7))["verdict"], "not enough")
        self.assertEqual(table((1, 8), (6, 8))["verdict"], "more with Windows' entry first")
        self.assertEqual(table((1, 8), (5, 8))["verdict"], "undetermined")
        self.assertEqual(table((6, 8), (1, 8))["verdict"], "more with TUR's entry first")
        self.assertEqual(table((0, 8), (0, 8))["verdict"], "none")
        self.assertEqual(table((0, 8), (0, 6), silent=2)["table"][WINDOWS], {"stop error": 0, "resumed and answered": 6})
        elsewhere = saved(TUR, "R" * 8, "R" * 8, stop_errors=[{"after": matrix.FROM_FAST}]) + saved(WINDOWS, "R" * 8, "R" * 8)
        self.assertEqual((matrix.stop_error_reading(elsewhere, 16)["verdict"],
                          matrix.stop_error_reading(elsewhere, 16)["not_after_a_resume_from_hibernation"]), ("none", 8))

    def test_stop_errors_as_windows_logs_them(self):
        code = "0x0000003b (0x00000000c0000096, 0xfffff806820c7f61, 0xfffff80614551900, 0x0000000000000000)"
        seen: set = set()
        # Attempts 6 and 7 of run 51242775389: 297 s apart, two crashes, each with its Kernel-Power 41.
        first = {"bugchecks": {"t": self.AT(4, 52, 12), "bugcheck": code, "report": "a"},
                 "power": [{"t": self.AT(4, 51, 50), "code": "59", "parameters": ["3221225622"]}, {"t": self.AT(4, 40), "code": "0"}]}
        new = matrix.new_stop_errors(first, seen, parse_utc)
        self.assertEqual([(c["code"], len(c["parameters"]), c["module"], c["module_from"]) for c in new],
                         [("0x0000003b", 4, None, "Windows logged no module")])
        second = {"bugchecks": [first["bugchecks"], {"t": self.AT(4, 57, 9), "bugcheck": code, "report": "b"}],
                  "reports": [{"t": self.AT(4, 58), "bucket": "0x3B_c0000096_storport!Some::Thing+0x1f", "signature": ["3b"]}]}
        new = matrix.new_stop_errors(second, seen, parse_utc)
        self.assertEqual([(c["report"], c["module"], c["offset"]) for c in new], [("b", "storport", "0x1f")])
        self.assertEqual(matrix.new_stop_errors(second, seen, parse_utc), [])
        # The dump failed: only a 41 with a code; its BugCheck record coming later is the same crash.
        late = {"power": {"t": self.AT(5, 0), "code": "59", "parameters": ["3221225622", "1", "2", "3"]}}
        self.assertEqual(matrix.new_stop_errors(late, seen, parse_utc)[0]["parameters"][0], "0x00000000c0000096")
        self.assertEqual(matrix.new_stop_errors({"bugchecks": [{"t": self.AT(5, 0, 25), "bugcheck": code}]}, seen, parse_utc), [])
        self.assertEqual(matrix.new_stop_errors({}, seen, parse_utc), [])
        self.assertIn("module: not logged", matrix.said_of([dict(code="0x1", parameters=[], after="hibernation", module=None)]))

    def test_a_silent_power_on_by_windows_own_log(self):
        boot = lambda t, kind: {"t": t, "p": "Kernel-Boot", "id": 27, "m": f"The boot type was {kind}."}
        start = lambda t: {"t": t, "p": "Kernel-General", "id": 12, "m": "The operating system started"}
        mark, now = parse_utc(self.AT(4, 59, 35)), parse_utc(self.AT(5, 6))
        judge = lambda *e, kind="0x2": matrix.by_windows_log(list(e), mark, now, parse_utc, kind)[0]
        old, own = boot(self.AT(4, 59, 14), "0x1"), [start(self.AT(5, 5, 31)), boot(self.AT(5, 5, 34), "0x0")]
        self.assertEqual(judge(old, boot(self.AT(5, 0, 22), "0x2"), *own), RESUMED)            # attempt 8
        self.assertIsNone(judge(old, *own))                                                    # attempt 9: its own only
        self.assertEqual(judge(old, start(self.AT(5, 0, 20)), boot(self.AT(5, 0, 22), "0x0"), *own), FRESH)
        self.assertIsNone(judge(old, start(self.AT(5, 0, 1)), boot(self.AT(5, 0, 22), "0x2"), *own))
        self.assertIsNone(judge(old, boot(self.AT(5, 0, 22), "0x1"), *own))                    # not the type asked for
        self.assertEqual(judge(boot(self.AT(5, 0, 22), "0x1"), *own, kind="0x1"), RESUMED)
        self.assertEqual(judge(boot(self.AT(5, 0, 22), "0x2"), boot(self.AT(5, 2), "0x0"), *own), RESUMED)   # crashed since
        self.assertIsNone(matrix.by_windows_log([], None, now, parse_utc, "0x2")[0])

    def test_a_windows_that_restarted_itself_after_a_resume_had_resumed(self):
        before = {"boot": self.AT(4, 0), "now": self.AT(5, 0)}
        after = {"boot": self.AT(5, 3), "now": self.AT(5, 5), "boot_types": [{"t": self.AT(5, 3), "type": "0x0"}, {"t": self.AT(5, 1), "type": "0x2"}]}
        self.assertEqual(matrix.answered(before, after, parse_utc)[0], RESUMED)

    def test_the_file(self):
        rows_ = saved(TUR, "RRRRRRRS", "RRRRSrR-") + saved(WINDOWS, "R" * 8, "R" * 8)
        rows_[8]["stop_errors"] = [dict(code="0x0000003b", parameters=["0x1", "0x2"], after="hibernation", module=None, restarted_by_itself=True)]
        record = {"attempts_asked": 16, "rows": rows_, "history": "fast-startup", "reading": matrix.reading(rows_, 16),
                  "pooled": matrix.pooled(rows_, 16, matrix.FAST), "stop_error_reading": matrix.stop_error_reading(rows_, 16)}
        text = matrix.markdown(record)
        self.assertIn("| TUR first | 13 | 1 | 2 | 2 | 7, 1 | 6, 1 | 0 |", text)
        self.assertIn("counted in question 1's table", text)
        self.assertNotIn("failed (not counted)", text)
        self.assertIn("| Windows first | 8 | 1 |", text)
        self.assertIn("0x0000003b (0x1, 0x2), after hibernation, module: not logged, restarted by itself: yes", text)
        self.assertIn("6T:R~", text)
        self.assertIn("1W:R!", text)


class Report532(unittest.TestCase):
    """What the file of run 51268409935 called by the wrong name. Its counts must not move: only names and columns."""

    @staticmethod
    def run_51268409935() -> list[dict]:
        out = []
        for n, code in enumerate("f S R R f f R R R f R S R f S R".split(), start=1):
            stalled = {"outcome": "stalled", "agent": "silent"}
            starts = [dict(stalled, **{"from": matrix.FROM_FAST})] if code == "f" else [
                {"from": matrix.FROM_FAST, "outcome": "resumed", "agent": "answered"},
                dict(stalled if code == "S" else {"outcome": "resumed", "agent": "answered"}, **{"from": matrix.FROM_HIBERNATION})]
            row = {"attempt": n, "order": TUR if n % 2 == 0 else WINDOWS, "power_ons": starts,
                   "outcome": {"f": f"{matrix.FAST_RESUME}: x", "S": STALLED, "R": RESUMED}[code]}
            if code != "f":                             # as that run's code wrote it
                row["agent"] = starts[-1]["agent"]
            out.append(row)
        return out

    def test_its_counts_stay(self):
        rows_ = self.run_51268409935()
        done = matrix.pooled(rows_, 16, matrix.FAST)
        self.assertEqual([(done["counts"][o][RESUMED], done["counts"][o]["not resumed"]) for o in (TUR, WINDOWS)], [(8, 5), (11, 3)])
        self.assertEqual((done["fisher"]["one_sided"], done["agent_silent"]), (0.29275, {TUR: 5, WINDOWS: 3}))
        alone = matrix.reading(rows_, 16)
        self.assertEqual(alone["fisher"]["one_sided"], 0.42424)
        text = matrix.markdown({"attempts_asked": 16, "rows": rows_, "history": "fast-startup", "pooled": done, "reading": alone})
        self.assertIn("| TUR first | 8 | 0 | 5 | 5 | 5, 3 | 3, 2 | 0 |", text)          # stalls, none a silent agent
        self.assertIn("| Windows first | 11 | 0 | 3 | 3 | 6, 2 | 5, 1 | 0 |", text)

    def test_a_stall_at_fast_startup_is_marked_like_one_at_the_hibernation(self):
        self.assertEqual(matrix.compact(self.run_51268409935()[:3]), "1W:f~ 2T:S~ 3W:R")

    def test_the_shutdowns_columns(self):
        row = saved(TUR, "R", "R", fast_startup_shutdown_seconds=11.3, last_shutdown_seconds=237.4,
                    last_shutdown_button={"pressed_after_s": 200.9, "obeyed": True})[0]
        text = matrix.markdown({"attempts_asked": 1, "rows": [row], "first_asked_after_s": 20})
        self.assertIn("| 11.3 |", text)
        self.assertIn("| 237.4 | after 200.9 s, obeyed |", text)
        self.assertIn("first 20 s after the power-on", text)
        self.assertEqual([matrix.button_said(r) for r in ({}, {"last_shutdown_button": None})], [None, "not needed"])
        self.assertIn("first 40 s after the power-on", matrix.markdown({"rows": []}))      # the runs before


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
