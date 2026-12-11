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

    def test_todo_success_outside_the_added_lines_is_reported(self):
        # Run 48452232023: patch 0005 made two todo_wine checks of
        # kernel32/tests/file.c pass, outside its added lines; Wine's summary
        # counted them as failures, the table did not show them.
        import contextlib
        import io
        import json
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            folder = pathlib.Path(tmp)
            (folder / "added.diff").write_text("+++ b/dlls/kernel32/tests/file.c\n@@ -1247,0 +1248,3 @@ x\n")
            (folder / "tests.txt").write_text("kernel32_test.exe file dlls/kernel32/tests/file.c\n")
            (folder / "kernel32_test.exe.file.wine.txt").write_text(
                "file.c:1249: Test failed: copy has attributes 0x21\n"
                "file.c:5851: Test succeeded inside todo block: Expected length 48, got 52\n"
                "file.c:5833: Test marked todo: Expected L\"a\", got L\"b\"\n"
                "0010:file: 9 tests executed (2 marked as todo, 0 as flaky, 2 failures), 0 skipped.\n")
            argv = sys.argv
            sys.argv = ["winetest_report.py", str(folder), "wine"]
            try:
                with contextlib.redirect_stdout(io.StringIO()) as out:
                    winetest_report.main()
            finally:
                sys.argv = argv
            report = json.loads((folder / "report-wine.json").read_text())[0]
            self.assertEqual(len(report["failures_in_added_lines"]), 1)
            self.assertEqual(report["todo_successes_in_added_lines"], [])
            self.assertEqual(len(report["todo_successes_outside_added_lines"]), 1)
            self.assertIn("| 1 | 1 | 0 | 1 |", out.getvalue())
            self.assertIn("outside the added lines: `file.c:5851", out.getvalue())


if __name__ == "__main__":
    sys.exit(0 if unittest.main(exit=False).result.wasSuccessful() else 1)
