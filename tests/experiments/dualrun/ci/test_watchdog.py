#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of the watchdog's decision (ci/watchdog.py) and of the medium comparison (ci/medium.py).

    python3 test_watchdog.py        (no KVM, no Microsoft software; run by ci/lint.sh)

The timelines are synthetic: one sample a minute, as the harness takes them.
"""

from __future__ import annotations

import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

import medium  # noqa: E402
import watchdog  # noqa: E402

MIB = watchdog.MIB
GIB = watchdog.GIB


def timeline(phases: list[dict]) -> list[dict]:
    """Samples a minute apart. Each phase: minutes, disk MiB/min, CPU share, screen ('same' or 'moving'), text."""
    samples, disk, cpu, t, frame = [], 0.0, 0.0, 0.0, 0
    for phase in phases:
        for _ in range(phase["minutes"]):
            t += 60
            disk += phase.get("disk", 0) * MIB
            cpu += phase.get("cpu", 0) * 60
            if phase.get("screen", "moving") == "moving":
                frame += 1
            samples.append({"t": t, "disk_bytes": int(disk), "cpu_s": cpu,
                            "screen": phase.get("hash") or f"frame-{frame}",
                            "text": phase.get("text", ""), "free_bytes": phase.get("free", 50 * GIB)})
    return samples


def first_verdict(samples: list[dict]) -> tuple[float | None, dict | None]:
    """Run decide() as the harness does, after every sample; the first verdict and its minute."""
    for count in range(1, len(samples) + 1):
        verdict = watchdog.decide(samples[:count])
        if verdict:
            return samples[count - 1]["t"] / 60, verdict
    return None, None


class Decide(unittest.TestCase):
    def test_slow_but_alive(self):
        # 75 minutes of a slow Setup: image applied slowly, devices, quiet-ish stretches of 8 minutes, OOBE.
        samples = timeline([
            {"minutes": 3, "disk": 0, "cpu": 0.6, "text": "Windows Setup"},                 # WinPE loading
            {"minutes": 20, "disk": 300, "cpu": 1.5, "text": "Installing Windows 23%"},     # image applied
            {"minutes": 8, "disk": 2, "cpu": 0.3, "text": "Installing Windows 97%"},        # finishing, little new
            {"minutes": 2, "disk": 0, "cpu": 0.4, "screen": "same", "hash": "reboot"},      # reboot
            {"minutes": 15, "disk": 30, "cpu": 2.0, "text": "Getting devices ready 40%"},
            {"minutes": 9, "disk": 1, "cpu": 0.2, "text": "Just a moment"},                 # OOBE, spinner
            {"minutes": 18, "disk": 50, "cpu": 1.2, "text": "Hi This might take several minutes"},
        ])
        self.assertEqual(first_verdict(samples), (None, None))

    def test_dead_from_the_start(self):
        # A missed "press any key": the firmware idles at a screen the OCR cannot read; nothing changes.
        samples = timeline([{"minutes": 30, "disk": 0, "cpu": 0.03, "screen": "same", "hash": "black"}])
        minute, verdict = first_verdict(samples)
        self.assertEqual(verdict["kind"], "idle")
        self.assertEqual(minute, 13)        # the first sample is at minute 1; 12 minutes after it
        self.assertIsNone(watchdog.decide(samples[:12]))

    def test_dead_from_the_start_firmware_text(self):
        samples = timeline([{"minutes": 30, "disk": 0, "cpu": 0.9, "screen": "same", "hash": "bds",
                             "text": "BdsDxe: No bootable option or device was found. "
                                     "BdsDxe: Press any key to enter the Boot Manager Menu."}])
        minute, verdict = first_verdict(samples)
        self.assertEqual((minute, verdict["kind"], verdict["pattern"]), (2, "dead-end-screen", "firmware-no-boot"))

    def test_alive_then_dead_setup_error(self):
        samples = timeline([
            {"minutes": 25, "disk": 400, "cpu": 1.8, "text": "Installing Windows"},
            {"minutes": 30, "disk": 0, "cpu": 0.08, "screen": "same", "hash": "dialog",
             "text": "Windows Setup Windows could not apply the unattend answer file's "
                     "<DiskConfiguration> setting. OK"},
        ])
        minute, verdict = first_verdict(samples)
        self.assertEqual((minute, verdict["pattern"]), (27, "setup-error"))

    def test_alive_then_dead_unreadable_screen(self):
        # The same dead end with text the OCR cannot read: the idle rule, 12 minutes later.
        samples = timeline([
            {"minutes": 25, "disk": 400, "cpu": 1.8, "text": "Installing Windows"},
            {"minutes": 30, "disk": 0, "cpu": 0.08, "screen": "same", "hash": "dialog"},
        ])
        minute, verdict = first_verdict(samples)
        self.assertEqual((minute, verdict["kind"]), (37, "idle"))

    def test_quiet_phase_shorter_than_n(self):
        samples = timeline([
            {"minutes": 20, "disk": 300, "cpu": 1.5},
            {"minutes": 11, "disk": 0, "cpu": 0.05, "screen": "same", "hash": "quiet"},
            {"minutes": 20, "disk": 100, "cpu": 1.5},
            {"minutes": 11, "disk": 1, "cpu": 0.1, "screen": "same", "hash": "quiet2"},
            {"minutes": 5, "disk": 100, "cpu": 1.5},
        ])
        self.assertEqual(first_verdict(samples), (None, None))

    def test_frozen_screen_busy_processor(self):
        # Firmware that polls the keyboard: a processor busy, the screen frozen, nothing written.
        samples = timeline([{"minutes": 20, "disk": 0, "cpu": 1.0, "screen": "same", "hash": "menu"}])
        minute, verdict = first_verdict(samples)
        self.assertEqual((minute, verdict["kind"]), (13, "frozen-screen"))

    def test_frozen_screen_but_disk_growing_is_alive(self):
        samples = timeline([{"minutes": 30, "disk": 200, "cpu": 0.1, "screen": "same", "hash": "progress"}])
        self.assertEqual(first_verdict(samples), (None, None))

    def test_busy_processor_moving_screen_flat_disk_is_alive(self):
        # Rewriting blocks already allocated (allocation flat) with a busy processor: alive.
        samples = timeline([{"minutes": 40, "disk": 0, "cpu": 1.2}])
        self.assertEqual(first_verdict(samples), (None, None))

    def test_one_stop_error_screen_is_not_enough(self):
        samples = timeline([
            {"minutes": 10, "disk": 100, "cpu": 1.5},
            {"minutes": 1, "disk": 0, "cpu": 1.0, "text": "Your device ran into a problem and needs to restart. 20% complete"},
            {"minutes": 10, "disk": 100, "cpu": 1.5},
        ])
        self.assertEqual(first_verdict(samples), (None, None))

    def test_desktop_without_agent(self):
        samples = timeline([
            {"minutes": 40, "disk": 200, "cpu": 1.5},
            {"minutes": 12, "disk": 5, "cpu": 0.4, "text": "Recycle Bin Windows 11 Enterprise Evaluation"},
        ])
        minute, verdict = first_verdict(samples)
        self.assertEqual((minute, verdict["pattern"]), (48, "desktop-no-agent"))

    def test_resume_loader_menu(self):
        # A Fast Startup volume started on other hardware (phase states, on a layer): the resume loader's menu.
        samples = timeline([
            {"minutes": 1, "disk": 50, "cpu": 1.0},
            {"minutes": 3, "disk": 0, "cpu": 0.1, "text": "Windows Resume Loader The last attempt to resume the system "
                                                          "from its previous location failed. Attempt to resume again? "
                                                          "Continue with system restart Delete restoration data"},
        ])
        minute, verdict = first_verdict(samples)
        self.assertEqual((minute, verdict["pattern"]), (3, "resume-failed"))

    def test_disk_full(self):
        samples = timeline([{"minutes": 5, "disk": 500, "cpu": 2, "free": int(0.5 * GIB)}])
        minute, verdict = first_verdict(samples)
        self.assertEqual((minute, verdict["kind"]), (1, "disk-full"))

    def test_missing_measurements_never_decide_idle(self):
        samples = timeline([{"minutes": 30, "disk": 0, "cpu": 0.0}])
        for sample in samples:
            sample["cpu_s"] = None
            sample["screen"] = None
        self.assertEqual(first_verdict(samples), (None, None))

    def test_ordinary_screens_are_not_dead_ends(self):
        for text in ("Windows Setup Installing Windows 34% Copying Windows files", "Getting ready",
                     "Getting devices ready 76%", "Hi", "This might take several minutes", "Just a moment...",
                     "Press any key to boot from CD or DVD....", "Windows 11 Enterprise Evaluation "
                     "Windows License valid for 90 days Build 26300", "Restarting", "Updates are underway"):
            self.assertIsNone(watchdog.classify(text), text)


class Medium(unittest.TestCase):
    FULL = "6b5d4b32" + "0" * 48 + "ede21c8e"

    def test_full(self):
        self.assertEqual(medium.same(self.FULL, self.FULL.upper()), (True, "full"))
        self.assertEqual(medium.same("1" * 64, self.FULL)[0], False)

    def test_abbreviated(self):
        self.assertTrue(medium.same(self.FULL, "6b5d4b32…ede21c8e")[0])
        self.assertTrue(medium.same(self.FULL, "6b5d4b32...ede21c8e")[0])
        self.assertFalse(medium.same("6b5d4b32" + "0" * 48 + "ede21c8f", "6b5d4b32…ede21c8e")[0])
        self.assertTrue(medium.same("bc3f2408" + "a" * 50 + "c10e38", "bc3f2408…c10e38")[0])
        self.assertFalse(medium.same("not a hash", "6b5d4b32…ede21c8e")[0])

    def test_unusable(self):
        self.assertEqual(medium.same(self.FULL, "fill me in"), (None, "unusable"))
        self.assertEqual(medium.same(self.FULL, None), (None, "unusable"))

    def test_tracked_file_is_usable(self):
        import json
        accepted = json.loads((pathlib.Path(__file__).resolve().parent / "accepted-medium.json").read_text())
        self.assertIsNotNone(medium.same(self.FULL, accepted["licence_sha256"])[0])
        self.assertIsNotNone(medium.same(self.FULL, accepted["iso_sha256"])[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
