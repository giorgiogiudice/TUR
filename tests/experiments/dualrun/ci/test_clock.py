#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of the clock run's conditions, order, counts and rules (ci/clock.py, report 5.32).

    python3 -B test_clock.py        (run by ci/lint.sh)

The run itself, with stand-ins, is in test_phases.py.
"""

from __future__ import annotations

import pathlib
import sys
import unittest
from collections import Counter

CI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(CI))
sys.path.insert(0, str(CI.parent))
sys.dont_write_bytecode = True

import clock  # noqa: E402
from dualrunlib import qemu  # noqa: E402

FOUR = ["today", "hyperv-one-port", "today-one-port", "hyperv"]
NAME = {"R": "resumed", "F": "fresh start", "S": "stalled: x", "d": "Fast Startup shutdown failed: x", "x": "not done: x"}


def rows(line: dict | None = None, **outcomes) -> list[dict]:
    """today="RRS", hyperv_one_port="RRR": one letter an attempt; `line`: the clock line's rate per clock."""
    line = line or {"today": 1050.0, "hyperv": 0.0}
    found = [{"condition": k.replace("_", "-"), "outcome": NAME[c]} for k, text in outcomes.items() for c in text]
    return [dict(r, attempt=n, clock_line_cold_per_s=line.get(clock.split(r["condition"])[0])) for n, r in enumerate(found, start=1)]


class Conditions(unittest.TestCase):
    def test_parse(self):
        self.assertEqual(clock.parse(""), [])
        self.assertEqual(clock.parse(" today, hyperv-one-port "), ["today", "hyperv-one-port"])
        for wrong, why in (("today,hpet", "unknown"), ("today,today", "twice"), ("hyperv,invtsc", "compares with"), ("today", "at least one other")):
            with self.assertRaisesRegex(ValueError, why):
                clock.parse(wrong)

    def test_the_machines_differ_from_todays_in_the_named_thing_only(self):
        base = {"code": "c", "vars": "v", "disk": {"path": "d"}, "qmp": "q", "serial": "s", "hyperv": []}

        def built(name: str) -> list[str]:
            change = clock.machine(name)
            ports = {"serial2": "s2"} if change.pop("second_channel") else {}
            return qemu.build(dict(base, **ports, **change))
        today = built("today")
        self.assertEqual(today, qemu.build(dict(base, serial2="s2")))           # today's is exactly the machine as it was
        self.assertEqual(today[today.index("-cpu") + 1], "host")
        for name, cpu in (("hyperv", "host,hv-vpindex,hv-synic,hv-time,hv-stimer"), ("invtsc", "host,migratable=no,invtsc=on")):
            one, two = built(name + "-one-port"), built(name)
            self.assertEqual([(a, b) for a, b in zip(today, two) if a != b], [("host", cpu)])
            self.assertEqual((one.count("-serial"), two.count("-serial")), (1, 2))
            self.assertEqual([a for a in two if a not in one], ["socket,id=agent2,path=s2,server=on,wait=off", "chardev:agent2"])

    def test_the_order_is_balanced(self):
        planned = clock.plan(FOUR, 16)
        self.assertEqual(Counter(planned), {c: 4 for c in FOUR})
        for block in range(4):
            self.assertEqual(sorted(planned[block * 4:block * 4 + 4]), sorted(FOUR))
        for place in range(4):
            self.assertEqual(len({planned[block * 4 + place] for block in range(4)}), 4)
        inside = Counter((planned[n], planned[n + 1]) for n in range(15) if n % 4 != 3)
        self.assertEqual(set(inside.values()), {1})                             # every condition after every other, once
        self.assertEqual(len(clock.plan(FOUR, 12)), 12)
        self.assertEqual((len(clock.plan(FOUR[:3], 16)), clock.plan(FOUR, 3)), (15, []))
        self.assertEqual([clock.needed(b) for b in (1, 2, 3, 4)], [1, 2, 3, 3])


class Reading(unittest.TestCase):
    def read(self, blocks=3, line=None, **outcomes):
        found = clock.reading(rows(line, **outcomes), FOUR, blocks)
        return found, {f["name"]: f for f in found["factors"]}

    def test_each_change_is_compared_over_the_other(self):
        found, by = self.read(today="RSS", hyperv="RRR", today_one_port="RRS", hyperv_one_port="RRR")
        self.assertEqual([(by[n]["stalled"], by[n]["measured"], by[n]["stalled_as_today"], by[n]["measured_as_today"])
                          for n in ("clock hyperv", "no second port")], [(0, 6, 3, 6), (1, 6, 2, 6)])
        self.assertEqual((by["clock hyperv"]["p_one_sided"], by["clock hyperv"]["verdict"]), (0.09091, "not refuted"))
        self.assertEqual(by["no second port"]["verdict"], "does not avoid it")
        self.assertIn("worth doing: no stall with it", found["long_run"])

    def test_four_of_six_is_the_least_that_counts(self):
        _, by = self.read(today="SSS", hyperv="RRR", today_one_port="RRS", hyperv_one_port="RRR")
        self.assertEqual((by["clock hyperv"]["p_one_sided"], by["clock hyperv"]["verdict"]), (0.0303, "avoids it here"))

    def test_one_stall_with_the_change_is_enough_against_it(self):
        found, by = self.read(today="SRR", hyperv="S", today_one_port="R", hyperv_one_port="R")
        self.assertEqual(by["clock hyperv"]["verdict"], "does not avoid it")
        self.assertIn("not worth doing: a stall happened", found["long_run"])

    def test_no_stall_anywhere_and_too_few(self):
        found, by = self.read(today="RRR", hyperv="RRR", today_one_port="RRR", hyperv_one_port="RRF")
        self.assertEqual({f["verdict"] for f in by.values()}, {"no stall anywhere"})
        self.assertIn("undecided", found["long_run"])
        _, by = self.read(today="SRR", hyperv="Rdx", today_one_port="RRR", hyperv_one_port="RRR")
        self.assertEqual(by["clock hyperv"]["verdict"], "not enough")

    def test_a_line_that_still_fires(self):
        found, by = self.read(line={"today": 1050.0, "hyperv": 64.0}, today="RSS", hyperv="RRR", today_one_port="RRR", hyperv_one_port="RRR")
        self.assertFalse(by["clock hyperv"]["line_quiet"])
        self.assertIn("still fires", found["long_run"])
        self.assertIn("without that port", found["long_run"])

    def test_the_probe_is_read_and_is_no_attempt(self):
        found = clock.reading(rows(today="R", hyperv="R"), ["today", "hyperv"], 1, {"clock": "invtsc", "clock_line_per_s": 1024.0})
        self.assertEqual(found["clock_line"]["invtsc"], {"readings": 1, "least": 1024.0, "most": 1024.0, "quiet": False})
        self.assertEqual([f["name"] for f in found["factors"]], ["clock hyperv"])

    def test_rate(self):
        at = lambda t, n: {"at_s": t, "lines": {"0": n, "4": 1}}
        self.assertEqual(clock.rate(at(10, 100), at(15, 5350)), 1050.0)
        self.assertEqual(clock.rate({"at_s": 1, "lines": {"4": 1}}, {"at_s": 6, "lines": {"4": 1}}), 0.0)      # never fired
        for a, b in ((at(1, 1), at(1, 1)), ({"at_s": 1, "lines": {}}, at(2, 1)), (None, None), ({"at_s": None, "lines": {}}, at(1, 1))):
            self.assertIsNone(clock.rate(a, b))

    def test_the_file(self):
        found = rows(today="RS", hyperv="RR")
        found[1]["processors"] = {"0": "halted", "1": "running in a short loop"}
        text = clock.markdown({"rows": found, "attempts_planned": 4, "reading": clock.reading(found, ["today", "hyperv"], 2),
                               "probe": {"clock": "invtsc", "clock_line_per_s": 0.0}, "dropped": {"hyperv": "a reason"}})
        self.assertIn("1:today=R 2:today=S 3:hyperv=R 4:hyperv=R", text)
        self.assertIn("0: halted, 1: running in a short loop", text)
        self.assertIn("| today | 1 | 1 | 0 | 0 | 0 |", text)
        self.assertIn("Condition hyperv was given up: a reason", text)
        self.assertIn("none yet", clock.markdown({"rows": []}))


if __name__ == "__main__":
    unittest.main()
