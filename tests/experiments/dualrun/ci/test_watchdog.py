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


class EarlyScreens(unittest.TestCase):
    """The early screen samples: what counts as a repair or recovery screen, and what is kept."""

    def test_repair_screens(self):
        cases = {
            "Preparing Automatic Repair": "recovery",
            "Automatic Repair Your PC did not start correctly Advanced options": "recovery",
            "Recovery Your PC/Device needs to be repaired Error code: 0xc000000f": "recovery",
            "Windows Boot Manager Windows failed to start. A recent hardware or software change": "recovery",
            "Choose an option Continue Troubleshoot Turn off your PC": "recovery",
            "Your PC ran into a problem and needs to restart. Stop code: INACCESSIBLE BOOT DEVICE": "stop-error",
            "Windows Resume Loader Continue with system restart Delete restoration data": "resume-failed",
            "Scanning and repairing drive (C:): 34% complete": "disk-repair",
            "Undoing changes made to your computer": "undoing-changes",
        }
        for text, name in cases.items():
            self.assertEqual(watchdog.repair_match(text), name, text)
        for text in ("", None, "Recycle Bin", "Welcome", "Getting devices ready", "Shutting down", "UEFI QEMU NVMe",
                     "Hi tester 7:42 Monday, December 10"):
            self.assertIsNone(watchdog.repair_match(text), text)
        self.assertEqual(watchdog.KILL_SCREENS, {"recovery", "stop-error", "resume-failed"})

    def test_samples_keep_no_picture(self):
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp)

            class Machine:
                started, clock, shots = 0.0, 0.0, 0
                last_shot = {"grab_s": 0.05, "ocr_s": 0.8}

                def __init__(self):
                    self.out = out

                def seconds(self):
                    return self.clock

                def screenshot(self, tag, keep=True):
                    self.shots += 1
                    path = out / f"screen-{self.shots:03d}-{tag}.png"
                    path.write_bytes(b"picture %d" % (self.shots % 2))
                    return path, "Preparing Automatic Repair" if self.shots == 3 else "Windows logo"

            m = Machine()
            early = watchdog.EarlyScreens(m)
            taken = 0
            for second in range(0, 120, 5):
                m.clock = float(second)
                early.next_at = 0.0                    # due by the clock of this test
                if early.due():
                    early.sample()
                    taken += 1
            self.assertEqual(taken, 18)                # 0 to 85 s, every 5 s; none at 90 s or after
            self.assertEqual(list(out.glob("*.png")), [])
            summary = early.summary()
            self.assertEqual((summary["samples"], summary["from_s"], summary["to_s"], summary["distinct_screens"]),
                             (18, 0.0, 85.0, 2))
            self.assertEqual(summary["repair_screens"], [{"t": 10.0, "name": "recovery", "text": "Preparing Automatic Repair"}])
            self.assertEqual((summary["ocr_s_max"], summary["ocr_s_mean"], summary["grab_s_max"]), (0.8, 0.8, 0.05))
            self.assertEqual(len((out / "early-screens.jsonl").read_text().splitlines()), 18)
            self.assertEqual(early.seconds_to_next(15), 15)          # the window is over: back to the usual wait


class FirmwareLine(unittest.TestCase):
    """watchdog.firmware_loaded: which boot entry a start went through, read from the firmware's own line, against
    real OCR text of run 48649937193 (ci/fixtures/run-48649937193-firmware-lines.json)."""

    @classmethod
    def setUpClass(cls):
        import json
        path = pathlib.Path(__file__).resolve().parent / "fixtures" / "run-48649937193-firmware-lines.json"
        cls.samples = json.loads(path.read_text())["samples"]

    def test_real_ocr_lines(self):
        for sample in self.samples:
            found = watchdog.firmware_loaded([{"t": 3.0, "text": sample["text"]}])
            expect = sample["expect"]
            if expect.get("not_read"):
                self.assertIn("not_read", found, sample["from"])
                self.assertNotIn("number", found, sample["from"])
            else:
                self.assertEqual((found.get("number"), found.get("description")),
                                 (expect["number"], expect["description"]), sample["from"])
            if "tried" in expect:
                self.assertEqual(found["tried"], expect["tried"], sample["from"])

    def test_the_first_sample_that_names_one(self):
        texts = [s["text"] for s in self.samples]
        blank = [{"t": 3.0, "text": ""}, {"t": 8.3, "text": "~"}]
        found = watchdog.firmware_loaded(blank + [{"t": 13.5, "text": texts[1]}, {"t": 18.6, "text": texts[0]}])
        self.assertEqual((found["number"], found["at_s"]), ("0002", 13.5))
        self.assertTrue(watchdog.firmware_loaded([])["not_read"].startswith("no early screen sample"))

    def test_never_a_guess(self):
        # A number that is not four hexadecimal digits once the usual misreadings are undone: not read.
        found = watchdog.firmware_loaded([{"t": 3.0, "text": 'BdsDxe: loading BootX7#3 "Windows Boot Manager"'}])
        self.assertNotIn("number", found)
        self.assertIn("not_read", found)
        self.assertEqual(watchdog.firmware_lines("BdsDxe: loading Boot 00l3 x")[0]["number"], "0013")
        self.assertEqual(watchdog.firmware_lines("BdsDxe: starting Boot0003")[0]["verb"], "starting")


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


class Silence(unittest.TestCase):
    """No agent is not a stall (report 5.26, gap 4): positive evidence, or "running, agent silent"."""

    SAME = {"0": [{"pc": "fffff80000001000", "hlt": 1}] * 2,
            "1": [{"pc": "fffff80000002000", "hlt": 0}, {"pc": "fffff80000002010", "hlt": 0}]}

    @staticmethod
    def looks(*screens, text="", every=30):
        return [{"t": n * every, "screen": s, "text": text} for n, s in enumerate(screens)]

    def state(self, *args, **kwargs):
        return watchdog.judge_silence(*args, **kwargs)["state"]

    def test_run_51222898415(self):
        # state-after-fast-b: the hashes, times and register positions of its evidence.
        looks = [{"t": t, "screen": s, "text": "ae ies"} for t, s in (
            (86.1, "ca77e194"), (109.8, "ca77e194"), (142.5, "4f608ad8"), (178.0, "942e0b66"), (210.8, "942e0b66"),
            (246.2, "c16a5927"), (248.9, "c16a5927"))]
        cpus = {"0": [{"pc": "fffff80788168cae", "hlt": 0}, {"pc": "fffff807884a950f", "hlt": 1}],
                "1": [{"pc": "fffff807884a950f", "hlt": 1}] * 2}
        said = watchdog.judge_silence(looks, cpus)
        self.assertEqual(said["state"], watchdog.SILENT)
        self.assertEqual((said["evidence"]["screen_unchanged"], said["evidence"]["processors_moved"]), (False, True))
        self.assertEqual(self.state(looks, self.SAME), watchdog.SILENT)          # the clock went on: no stall

    def test_the_evidence_says_what_each_processor_did(self):
        frozen = self.looks(*["a"] * 7)
        cpus = dict(self.SAME, **{"2": [{"pc": "1000", "hlt": 1}, {"pc": "1000", "hlt": 0}], "3": [{"pc": "1", "hlt": 0}]})
        self.assertEqual(watchdog.judge_silence(frozen, cpus)["evidence"]["processors"], {
            "0": "halted", "1": "running in a short loop", "2": "halted, then running", "3": "read once"})
        said = watchdog.judge_silence(frozen, self.SAME)        # the judgement is as before: a busy loop is no movement
        self.assertEqual((said["state"], said["evidence"]["processors_moved"]), (watchdog.STALLED, False))
        self.assertEqual(watchdog.processors_said({"0": [{"pc": "1000", "hlt": 0}, {"pc": "9000", "hlt": 0}]}), {"0": "running, moved"})
        self.assertEqual(watchdog.processors_said(None), {})

    def test_a_stall_needs_the_screen_and_one_thing_more(self):
        frozen = self.looks(*["a"] * 7)
        self.assertEqual(self.state(frozen, self.SAME), watchdog.STALLED)
        self.assertEqual(self.state(frozen), watchdog.SILENT)                    # no processor was read
        self.assertEqual(self.state(frozen, {"0": [{"pc": "10", "hlt": 0}]}), watchdog.SILENT)
        self.assertEqual(self.state(frozen, {"0": [{"pc": "1000", "hlt": 0}, {"pc": "9000", "hlt": 0}]}), watchdog.SILENT)
        for text in ('BdsDxe: starting Boot00D0 "Fedora" from HD(1,GPT', "Windows Resume Loader"):
            self.assertEqual(self.state(self.looks(*["a"] * 7, text=text)), watchdog.STALLED, text)
        self.assertEqual(self.state(self.looks("b", *["a"] * 3), self.SAME), watchdog.SILENT)     # 60 s are too few
        self.assertEqual(self.state(self.looks(*["a"] * 6, None), self.SAME), watchdog.SILENT)    # a look that failed
        self.assertEqual(self.state([], self.SAME), watchdog.SILENT)
        self.assertEqual(self.state(frozen, self.SAME, alive=False), watchdog.ENDED)

    def test_the_firmwares_line_must_be_on_the_screen_that_stayed(self):
        looks = self.looks("fw", *["desk"] * 6)
        looks[0]["text"] = 'BdsDxe: loading Boot0003 "Windows Boot Manager"'
        self.assertIsNone(watchdog.judge_silence(looks)["evidence"]["boot_screen"])
        self.assertEqual(watchdog.judge_silence([dict(looks[1], text="9:41 PM"), *looks[2:-1], dict(looks[-1], text="9:44")])
                         ["evidence"]["clock_read"], ["9:41", "9:44"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
