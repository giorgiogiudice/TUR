#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of ci/cleanup.py: only what the experiment made under its work directory is touched.

    python3 -B test_cleanup.py     (no root, nothing is killed, detached or removed; run by ci/lint.sh)

`losetup`, `dmsetup` and `umount` are a fake runner that records what would have been run;
/proc is a directory written by the test; os.kill, os.killpg and os.getpgid are replaced.
"""

from __future__ import annotations

import pathlib
import shutil
import signal
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

import cleanup  # noqa: E402

LOSETUP = """/dev/loop0 /var/lib/snapd/snaps/core22_1380.snap
/dev/loop3 WORK/vm/windows.img
/dev/loop4 WORK/store/tur-dualrun-0123456789ab/shadow.img (deleted)
/dev/loop5 /mnt/dualrun2/vm/windows.img
/dev/loop6 /mnt/other/WORK-not/x.img
/dev/loop7 WORK
"""
DMSETUP = """tur-dualrun-0123456789ab-void\t(253:1)
docker-8:1-123-pool\t(253:0)
tur-dualrun-0123456789ab\t(253:2)
ubuntu--vg-root\t(253:3)
"""


class FakeRun:
    def __init__(self, work: str):
        self.work = work
        self.calls: list[list[str]] = []

    def __call__(self, argv, **kwargs):
        self.calls.append(list(argv))
        tail = argv[argv.index("sudo") + 2:] if "sudo" in argv else list(argv)
        if tail[:2] == ["dmsetup", "ls"]:
            return subprocess.CompletedProcess(argv, 0, DMSETUP, "")
        if tail[:2] == ["losetup", "--list"]:
            return subprocess.CompletedProcess(argv, 0, LOSETUP.replace("WORK", self.work), "")
        return subprocess.CompletedProcess(argv, 0, "", "")


class Cleanup(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="cleanup-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.work = self.tmp / "dualrun"
        (self.work / "vm" / "run" / "native-0").mkdir(parents=True)
        self.proc = self.tmp / "proc"
        self.proc.mkdir()
        w = str(self.work)
        self.commands = {
            # ours
            4100001: ["qemu-system-x86_64", "-name", "pc-native-0", "-drive", f"if=pflash,file={w}/vm/vars-pc.fd",
                      "-qmp", f"unix:{w}/vm/run/native-0/qmp.sock,server=on,wait=off"],
            4100002: ["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={w}/vm/tpm-pc"],
            4100003: ["/usr/bin/python3", f"/x/tests/experiments/dualrun/tur-dualrun", "run", "--config",
                      f"{w}/vm/run/launcher-killed/config.json"],
            4100009: ["/usr/bin/qemu-system-x86_64", "-name", "other", "-drive", f"file={w}/vm/windows.img"],
            # not ours
            4100004: ["qemu-system-x86_64", "-name", "someone-else", "-drive", "file=/var/lib/libvirt/a.qcow2"],
            4100005: ["qemu-system-x86_64", "-drive", f"file={w}2/vm/windows.img"],      # /…/dualrun2, not /…/dualrun
            4100006: ["python3", "-u", "experiment.py", "--phase", "install", "--work", w],  # the harness itself
            4100007: ["swtpm", "socket", "--tpmstate", "dir=/var/lib/swtpm"],
            4100008: ["/home/runner/runners/Runner.Worker", "spawnclient", "107", "110"],
        }
        for pid, argv in self.commands.items():
            (self.proc / str(pid)).mkdir()
            (self.proc / str(pid) / "cmdline").write_bytes(b"\0".join(a.encode() for a in argv) + b"\0")
        (self.work / "vm" / "run" / "native-0" / "qemu.pid").write_text("4100001\n")
        (self.work / "vm" / "run" / "native-0" / "swtpm.pid").write_text("4100002\n")
        (self.work / "vm" / "run" / "native-0" / "stale.pid").write_text("4100008\n")    # reused PID: not ours
        (self.proc / "mounts").write_text(
            f"/dev/sda1 / ext4 rw 0 0\n/dev/loop3p3 {w}/vm/mnt ntfs3 rw 0 0\n/dev/sdb1 /mnt ext4 rw 0 0\n"
            f"/dev/loop9 {w}2/vm/mnt ext4 rw 0 0\n")

    def test_losetup(self):
        w = str(self.work)
        self.assertEqual(cleanup.parse_losetup(LOSETUP.replace("WORK", w), self.work),
                         ["/dev/loop3", "/dev/loop4", "/dev/loop7"])
        self.assertEqual(cleanup.parse_losetup("", self.work), [])
        self.assertEqual(cleanup.parse_losetup("losetup: cannot list\n", self.work), [])
        spaced = f"/dev/loop8 {w}/vm/a\\x20b.img\n"
        self.assertEqual(cleanup.parse_losetup(spaced, self.work), ["/dev/loop8"])

    def test_dmsetup(self):
        self.assertEqual(cleanup.parse_dmsetup_ls(DMSETUP),
                         ["tur-dualrun-0123456789ab", "tur-dualrun-0123456789ab-void"])
        self.assertEqual(cleanup.parse_dmsetup_ls("No devices found\n"), [])

    def test_mounts(self):
        self.assertEqual(cleanup.mounts_under(self.work, (self.proc / "mounts").read_text()),
                         [f"{self.work}/vm/mnt"])

    def test_processes(self):
        found = cleanup.our_processes(self.work, self.proc, me=4100006)
        self.assertEqual(sorted(p["pid"] for p in found), [4100001, 4100002, 4100003, 4100009])
        by_pid = {p["pid"]: p for p in found}
        self.assertEqual(by_pid[4100001]["found_by"], "pid file")
        self.assertEqual(by_pid[4100009]["found_by"], "command line names the work directory")
        self.assertEqual([p["what"] for p in found][:1], ["launcher"])     # the launcher first, then QEMU
        # Even when it is not this process, the harness's own command line is not a match.
        self.assertNotIn(4100006, [p["pid"] for p in cleanup.our_processes(self.work, self.proc, me=1)])

    def test_clean_touches_only_ours(self):
        fake = FakeRun(str(self.work))
        killed = []

        def kill(pid, sig):
            killed.append((pid, sig, "kill"))
            shutil.rmtree(self.proc / str(pid), ignore_errors=True)

        def killpg(pid, sig):
            killed.append((pid, sig, "killpg"))
            shutil.rmtree(self.proc / str(pid), ignore_errors=True)

        with mock.patch.object(cleanup, "RUN", fake), \
             mock.patch.object(cleanup.os, "kill", kill), mock.patch.object(cleanup.os, "killpg", killpg), \
             mock.patch.object(cleanup.os, "getpgid", lambda pid: pid if pid != 0 else 1):
            report = cleanup.clean(self.work, proc=self.proc, wait_s=1)
        self.assertEqual(sorted(k[0] for k in killed), [4100001, 4100002, 4100003, 4100009])
        self.assertTrue(all(sig == signal.SIGKILL for _, sig, _ in killed))
        self.assertIn((4100001, signal.SIGKILL, "killpg"), killed)      # QEMU: its whole process group
        self.assertIn((4100002, signal.SIGKILL, "kill"), killed)        # swtpm: the process only
        flat = [" ".join(c) for c in fake.calls]
        self.assertIn(f"sudo -n umount {self.work}/vm/mnt", flat)
        removes = [c for c in flat if " dmsetup remove" in c]
        self.assertEqual(removes, ["sudo -n dmsetup remove --force tur-dualrun-0123456789ab",
                                   "sudo -n dmsetup remove --force tur-dualrun-0123456789ab-void"])
        detaches = [c for c in flat if "losetup -d" in c]
        self.assertEqual(detaches, ["sudo -n losetup -d /dev/loop3", "sudo -n losetup -d /dev/loop4",
                                    "sudo -n losetup -d /dev/loop7"])
        for forbidden in ("remove_all", "losetup -D", "pkill", "killall"):
            self.assertFalse(any(forbidden in c for c in flat), forbidden)
        self.assertEqual(report["still_running"], [])
        self.assertEqual(report["views_removed"], ["tur-dualrun-0123456789ab", "tur-dualrun-0123456789ab-void"])

    def test_as_root_without_sudo_and_without_killing(self):
        fake = FakeRun(str(self.work))
        with mock.patch.object(cleanup, "RUN", fake), mock.patch.object(cleanup.os, "kill") as kill:
            report = cleanup.clean(self.work, sudo=(), proc=self.proc, kill=False)
        kill.assert_not_called()
        self.assertTrue(all(c[0] != "sudo" for c in fake.calls))
        self.assertEqual(len(report["processes"]), 4)
        self.assertTrue(all(p["result"] == "listed" for p in report["processes"]))

    def test_never_raises(self):
        def broken(argv, **kwargs):
            raise OSError("no such program")
        with mock.patch.object(cleanup, "RUN", broken):
            report = cleanup.clean(self.tmp / "missing", proc=self.tmp / "no-proc", kill=True, wait_s=0)
        self.assertEqual(report["views_removed"], [])


class Workflow(unittest.TestCase):
    """The workflow and the synthetic tests no longer hold a blanket cleanup."""

    def test_no_blanket_cleanup_left(self):
        root = pathlib.Path(__file__).resolve().parents[4]
        texts = {"workflow": (root / ".github" / "workflows" / "exp-dualrun.yml").read_text()}
        for name in ("experiment.py", "synthetic.py", "preflight.py", "winvm.py"):
            texts[name] = (pathlib.Path(__file__).resolve().parent / name).read_text()
        for name, text in texts.items():
            for forbidden in ("remove_all", "losetup -D", '"-D"', "pkill", "killall"):
                self.assertNotIn(forbidden, text, f"{forbidden} in {name}")


if __name__ == "__main__":
    unittest.main(verbosity=2)
