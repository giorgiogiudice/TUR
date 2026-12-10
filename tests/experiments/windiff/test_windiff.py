#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Small tests of the windiff Python helpers (pure Python, nothing run).

    python3 -I tests/experiments/windiff/test_windiff.py
"""

from __future__ import annotations

import importlib.util
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.dont_write_bytecode = True  # no __pycache__ in the checkout


def load(name: str):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


diff = load("diff")
harvest = load("harvest")
winetest_report = load("winetest_report")


def results(checks: dict[str, str], groups=None):
    return {"groups": groups or {}, "checks": {k: {"v": v, "unstable": False} for k, v in checks.items()}}


class SequenceOrder(unittest.TestCase):
    def test_first_divergent_chunk_not_the_final_listing(self):
        ref = results({"fuzz.seq-1.steps-000": "a", "fuzz.seq-1.steps-020": "b", "fuzz.seq-1.steps-040": "c",
                       "fuzz.seq-1.listing-at-end": "x", "fsbasic.io.z": "1"})
        target = results({"fuzz.seq-1.steps-000": "a", "fuzz.seq-1.steps-020": "B", "fuzz.seq-1.steps-040": "C",
                          "fuzz.seq-1.listing-at-end": "y", "fsbasic.io.z": "1"})
        classes = diff.classify(ref, target)
        self.assertEqual(classes["fuzz.seq-1.steps-000"], "same")
        self.assertEqual(classes["fuzz.seq-1.steps-020"], "different")
        self.assertEqual(classes["fuzz.seq-1.steps-040"], "after-divergence")
        self.assertEqual(classes["fuzz.seq-1.listing-at-end"], "after-divergence")
        self.assertEqual(classes["fsbasic.io.z"], "same")

    def test_listing_counts_when_every_chunk_matches(self):
        ref = results({"fuzz.seq-2.steps-000": "a", "fuzz.seq-2.listing-at-end": "x"})
        target = results({"fuzz.seq-2.steps-000": "a", "fuzz.seq-2.listing-at-end": "y"})
        self.assertEqual(diff.classify(ref, target)["fuzz.seq-2.listing-at-end"], "different")


class Predictions(unittest.TestCase):
    RULES = [
        {"pattern": "a.x.fixed", "patch": "0004", "expect": "same", "note": ""},
        {"pattern": "a.x.stays", "patch": "0004", "expect": "different", "note": ""},
        {"pattern": "a.x.missed", "patch": "0005", "expect": "same", "note": ""},
        {"pattern": "a.x.gone", "patch": "0006", "expect": "same", "note": ""},
    ]
    REF = ["a.x.fixed", "a.x.stays", "a.x.missed", "a.x.surprise", "a.x.same"]
    BEFORE = {"a.x.fixed": "different", "a.x.stays": "different", "a.x.missed": "different",
              "a.x.surprise": "different", "a.x.same": "same"}
    AFTER = {"a.x.fixed": "same", "a.x.stays": "different", "a.x.missed": "different",
             "a.x.surprise": "same", "a.x.same": "same"}

    def test_verdicts_and_unpredicted(self):
        rows, unpredicted = diff.judge_predictions(self.RULES, self.REF, self.BEFORE, self.AFTER,
                                                   ["a.x.fixed", "a.x.surprise"])
        verdicts = {r["check"]: r["verdict"] for r in rows}
        self.assertEqual(verdicts, {"a.x.fixed": "as predicted", "a.x.stays": "as predicted",
                                    "a.x.missed": "NOT as predicted", "a.x.gone": "not judged"})
        self.assertEqual(unpredicted, ["a.x.surprise"])

    def test_patch_left_out_is_not_judged(self):
        rows, _ = diff.judge_predictions(self.RULES, self.REF, self.BEFORE, self.AFTER, [], kept={"0004", "0006"})
        self.assertEqual({r["check"]: r["verdict"] for r in rows}["a.x.missed"], "patch left out")


class ObjdumpImports(unittest.TestCase):
    # The line formats of binutils' pe_print_idata (bfd/peXXigen.c): the
    # current one, with an ordinal column and a hexadecimal hint, and the
    # older one the first parser expected.
    TEXT = (
        "The Import Tables (interpreted .idata section contents)\n"
        " vma:            Hint    Time      Forward  DLL       First\n"
        " 0003c000\t0003c0a0 00000000 00000000 0003c5a2 0003c1e8\n"
        "\n"
        "\tDLL Name: KERNEL32.dll\n"
        "\tvma:     Ordinal  Hint  Member-Name  Bound-To\n"
        "\t0003c1e8  <none>  011b  CloseHandle\n"
        "\t0003c1f0     17  <none> <none>\n"
        "\t0003c1f8  <none>  02a0  ??0Thing@@QEAA@XZ\t00000000\n"
        "\n"
        "\tDLL Name: msvcrt.dll\n"
        "\tvma:  Hint/Ord Member-Name Bound-To\n"
        "\t3c8c0\t  272  malloc\n"
        "\n"
        "The Export Tables (interpreted .edata section contents)\n"
        "\t[   0] +base[   1] 0000 Exported\n"
    )

    def test_both_formats(self):
        self.assertEqual(harvest.parse_imports(self.TEXT),
                         [("kernel32.dll", "CloseHandle"), ("kernel32.dll", "??0Thing@@QEAA@XZ"),
                          ("msvcrt.dll", "malloc")])


class WinetestSummary(unittest.TestCase):
    def test_summary_with_flaky_count(self):
        line = "0124:file: 3712 tests executed (12 marked as todo, 0 as flaky, 2 failures), 5 skipped."
        self.assertEqual(winetest_report.SUMMARY.findall(line),
                         ["3712 tests executed (12 marked as todo, 0 as flaky, 2 failures), 5 skipped."])

    def test_summary_without_flaky_count(self):
        line = "file: 10 tests executed (0 marked as todo, 1 failure), 0 skipped."
        self.assertEqual(len(winetest_report.SUMMARY.findall(line)), 1)


if __name__ == "__main__":
    sys.exit(0 if unittest.main(exit=False).result.wasSuccessful() else 1)
