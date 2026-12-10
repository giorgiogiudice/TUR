# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of tests/windows-drivers/kmdf/wine_guard.py and of the Wine
lock file's agreement with build-wine.sh.

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import pathlib
import re
import sys
import unittest

KMDF = pathlib.Path(__file__).resolve().parents[3] / "windows-drivers" / "kmdf"
sys.path.insert(0, str(KMDF))
import wine_guard  # noqa: E402


class Guard(unittest.TestCase):
    def test_matching_version(self):
        ok, line = wine_guard.check("wine-11.20 (Staging)\n", "11.20", "wine-11.20")
        self.assertTrue(ok, line)
        self.assertTrue(wine_guard.check("wine-11.20", "11.20", "wine-11.20")[0])

    def test_other_version_fails_naming_both(self):
        ok, line = wine_guard.check("wine-11.23 (Staging)", "11.23", "wine-11.20")
        self.assertFalse(ok)
        self.assertIn("11.23", line)
        self.assertIn("wine-11.20", line)
        self.assertEqual(len(line.splitlines()), 1)
        self.assertFalse(wine_guard.check("wine-11.20 (Staging)", "11.23", "wine-11.20")[0])
        self.assertFalse(wine_guard.check("wine-11.2 (Staging)", "11.2", "wine-11.20")[0])

    def test_garbled_fails_closed(self):
        for wine, package, tag in [("", "11.20", "wine-11.20"),
                                   ("wine: command not found", "11.20", "wine-11.20"),
                                   ("wine-11.20 (Staging) extra", "11.20", "wine-11.20"),
                                   ("wine-11.20 (Staging)", "package wine-core is not installed", "wine-11.20"),
                                   ("wine-11.20 (Staging)", "11.20", ""),
                                   ("wine-11.20 (Staging)", "11.20", "11.20")]:
            self.assertFalse(wine_guard.check(wine, package, tag)[0], (wine, package, tag))


class Lock(unittest.TestCase):
    def test_lock_pins_the_overlay_version(self):
        tag = wine_guard.tag_of(KMDF / "build-wine.sh")
        lock = (KMDF / "wine-rpms.tsv").read_text()
        version = re.search(r"^version (\S+)$", lock, re.M).group(1)
        self.assertEqual(f"wine-{version.split('-')[0]}", tag)
        rpms = re.findall(r"^rpm (\S+) (\S+)$", lock, re.M)
        self.assertEqual(len(rpms), 26)
        for digest, path in rpms:
            self.assertRegex(digest, r"^(-|[0-9a-f]{64})$")
            self.assertRegex(path, rf"^(x86_64|noarch)/wine[\w+.-]*-{re.escape(version)}\.(x86_64|noarch)\.rpm$")


if __name__ == "__main__":
    unittest.main()
