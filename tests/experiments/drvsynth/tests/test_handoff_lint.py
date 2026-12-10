# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of bench/handoff_lint.py and of usbmon.py's neutral tool name.

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import contextlib
import io
import pathlib
import sys
import tempfile
import unittest

BENCH = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(BENCH / "bench"))
import handoff_lint  # noqa: E402
import usbmon  # noqa: E402

SECRET_WORD = "Zorblatt"  # stands for a source project's name


def run(bundle: pathlib.Path, *extra: str) -> tuple[int, str]:
    out = io.StringIO()
    argv = sys.argv
    sys.argv = ["handoff_lint.py", str(bundle), *extra]
    try:
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            code = handoff_lint.main()
    finally:
        sys.argv = argv
    return code, out.getvalue()


class Lint(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        self.bundle = self.root / "handoff"
        (self.bundle / "captures").mkdir(parents=True)
        self.rules = self.root / "FORBIDDEN.txt"
        self.rules.write_text(f"# the source project\n{SECRET_WORD}\n\nhex: c0 ff ee\n")

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, name: str, data: bytes | str) -> None:
        path = self.bundle / name
        path.write_bytes(data.encode() if isinstance(data, str) else data)

    def test_clean_bundle(self):
        self.write("README.md", "# A desk gadget\nThe capture shows a picture; return to the start.\n")
        self.write("captures/session-01.timeline.json", '{"did": "turned it on", "nature": "turtle"}')
        self.write("captures/session-01.pcapng", usbmon.shb(usbmon.APPLICATION) + bytes(range(256)))
        code, out = run(self.bundle, "--forbidden", str(self.rules))
        self.assertEqual(code, 0, out)
        self.assertIn("0 hits", out)
        self.assertIn("2 the device's", out)

    def test_hits_name_file_and_rule_only(self):
        self.write("a.txt", "# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0\n")
        self.write("b.json", '{"note": "\\u0064rvsynth bench"}')
        self.write("c.pcapng", b"\x00" * 8 + "Tur".encode("utf-16-le") + b"\x00\x00")
        self.write("d.pcapng", b"\x01\x02\xc0\xff\xee\x03")
        self.write("e.md", f"made from {SECRET_WORD.upper()} firmware\n")
        self.write(f"{SECRET_WORD.lower()}-notes.txt", "nothing\n")
        code, out = run(self.bundle, "--forbidden", str(self.rules))
        self.assertEqual(code, 1)
        n = len(handoff_lint.BUILTIN)
        self.assertIn("HIT: a.txt, rule 1", out)
        self.assertIn("HIT: b.json, rule 2", out)
        self.assertIn("HIT: c.pcapng, rule 1", out)
        self.assertIn(f"HIT: d.pcapng, rule {n + 2}", out)
        self.assertIn(f"HIT: e.md, rule {n + 1}", out)
        self.assertIn(f"(its name), rule {n + 1}", out)
        for secret in (SECRET_WORD.lower(), "drvsynth", "c0ffee", "c0 ff ee", "TUR-"):
            self.assertNotIn(secret, out.lower())

    def test_report_only_and_bad_rules(self):
        self.write("a.txt", "TUR\n")
        self.assertEqual(run(self.bundle, "--report-only")[0], 0)
        self.rules.write_text("hex:zz\n")
        code, out = run(self.bundle, "--forbidden", str(self.rules))
        self.assertEqual(code, 2)
        self.assertIn("line 1", out)
        self.rules.write_text("ab\n")
        self.assertEqual(run(self.bundle, "--forbidden", str(self.rules))[0], 2)

    def test_neutral_capture_tool_name(self):
        self.assertEqual(usbmon.APPLICATION, "usbmon")
        self.write("x.pcapng", usbmon.shb(usbmon.APPLICATION))
        self.assertEqual(run(self.bundle)[0], 0)
        self.write("y.pcapng", usbmon.shb("TUR drvsynth test bench (usbmon)"))
        self.assertEqual(run(self.bundle)[0], 1)


class SolverFacingText(unittest.TestCase):
    """What a solver or a probe reads, once its licence line is gone, names nothing of the project."""

    def test_clean(self):
        rules, _ = handoff_lint.load_rules(None)
        solver = BENCH / "solver"
        texts = {name: (solver / name).read_text().split("\n", 1)[1]
                 for name in ("INSTRUCTIONS.md", "NOTES.template.md")}
        texts["PROMPT.md"] = (solver / "recognition_probe.md").read_text().split("everything below this line ----")[1]
        for name, text in texts.items():
            self.assertNotIn("SPDX", text, name)
            self.assertEqual([r.number for r in rules if r.hit(text.encode())], [], name)


if __name__ == "__main__":
    unittest.main()
