# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of bench/timeline_noise.py and bench/timeline.py, on c0's
committed captures (copied to a temporary directory; never changed).

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import json
import pathlib
import random
import shutil
import subprocess
import sys
import tempfile
import unittest

BENCH = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(BENCH / "bench"))
import timeline  # noqa: E402
import timeline_noise  # noqa: E402
import usbmon  # noqa: E402

C0 = BENCH / "devices" / "c0" / "handoff" / "captures"
SPDX_MD = "<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->"


def noise(captures: pathlib.Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, "-I", str(BENCH / "bench" / "timeline_noise.py"), str(captures), *args],
                          capture_output=True, text=True, timeout=60)


class Renderer(unittest.TestCase):
    def test_reproduces_the_committed_c0_timelines(self):
        for path in sorted(C0.glob("session-*.timeline.json")):
            doc = json.loads(path.read_text())
            packets = sum(1 for _ in usbmon.read_pcapng(str(C0 / doc["capture"])))
            self.assertEqual(timeline.markdown(doc, packets, [SPDX_MD]), path.with_suffix(".md").read_text(),
                             path.name)


class Noise(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        self.a, self.b = self.root / "a", self.root / "b"
        for d in (self.a, self.b):
            shutil.copytree(C0, d)

    def tearDown(self):
        self.tmp.cleanup()

    def test_deterministic_and_bounded(self):
        r = noise(self.a, "--seed", "7", "--exact-out", str(self.root / "exact"))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(noise(self.b, "--seed", "7").returncode, 0)
        for path in sorted(self.a.glob("session-*.timeline.*")):
            self.assertEqual(path.read_bytes(), (self.b / path.name).read_bytes(), path.name)
        exact = self.root / "exact"
        self.assertEqual((exact / "session-07.timeline.json").read_bytes(),
                         (C0 / "session-07.timeline.json").read_bytes())
        for path in sorted(C0.glob("session-*.timeline.json")):
            old = json.loads(path.read_text())
            new = json.loads((self.a / path.name).read_text())
            self.assertTrue(new["approximate"])
            old_actions = [e for e in old["entries"] if "from" in e]
            new_actions = [e for e in new["entries"] if "from" in e]
            self.assertEqual(len(old_actions), len(new_actions))
            for o, n in zip(old_actions, new_actions):
                self.assertIsInstance(n["from"], int)
                self.assertLessEqual(n["from"], o["from"])
                self.assertGreaterEqual(n["to"], o["to"])
                self.assertEqual(n["shown"], o["shown"])
                self.assertEqual(n.get("picture"), o.get("picture"))
            md = (self.a / path.name).with_suffix(".md").read_text()
            self.assertIn("Times are approximate", md)
            self.assertNotIn("SPDX", md)

    def test_other_seed_differs_and_events_are_dropped(self):
        noise(self.a, "--seed", "1")
        noise(self.b, "--seed", "2")
        differs = any((self.a / p.name).read_bytes() != (self.b / p.name).read_bytes()
                      for p in self.a.glob("session-*.timeline.json"))
        self.assertTrue(differs)
        doc = json.loads((C0 / "session-07.timeline.json").read_text())
        kept = [len([e for e in timeline_noise.blur(doc, random.Random(s), 0.5, 1.0)["entries"] if "at" in e])
                for s in range(20)]
        events = len([e for e in doc["entries"] if "at" in e])
        self.assertLess(min(kept), events)
        self.assertEqual(timeline_noise.blur(doc, random.Random(0), 0.0, 1.0)["entries"].__len__(),
                         len(doc["entries"]))


if __name__ == "__main__":
    unittest.main()
