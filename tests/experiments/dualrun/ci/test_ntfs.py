#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of what the first bytes of hiberfil.sys mean (dualrunlib/ntfs.py) and of what the check-list
(dualrunlib/checklist.py) and the harness (Experiment.clean_disk) do with each state.

    python3 -B test_ntfs.py        (no volume, no root; run by ci/lint.sh)

ci/synthetic.py runs the same headers through a real NTFS volume.
"""

from __future__ import annotations

import pathlib
import sys
import types
import unittest

CI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(CI))
sys.path.insert(0, str(CI.parent))
sys.dont_write_bytecode = True

import experiment  # noqa: E402
from dualrunlib import checklist, ntfs  # noqa: E402

# The header of run 48697718409 at three moments (report 5.24), 64 bytes each: after the hibernation, after the
# resume that stalled, and after the next, cold start and its full shutdown. Only the signature differs.
REST = ("090000008f4a0000f0040000e64f1200000000000010000000000000"
        "08a32aba1b89dd01de5e2f9600000000ffbd9bbd7fa4df0601ca00000a000000")
HIBERNATED = b"HIBR" + bytes.fromhex(REST)
TAKEN_UP = b"WAKE" + bytes.fromhex(REST)
DISCARDED = bytes(4) + bytes.fromhex(REST)


def volume(head: bytes) -> dict:
    """What Ntfs.hiberfil() answers for a file that begins with `head`, the volume's own structures stood in for."""
    fs = ntfs.Ntfs.__new__(ntfs.Ntfs)
    name = "hiberfil.sys".encode("utf-16-le")
    file_name = (5).to_bytes(8, "little") + bytes(56) + bytes([len(name) // 2, 0]) + name
    data = types.SimpleNamespace(type=0x80, name="", value=None, non_resident=True, start_vcn=0, real_size=1 << 20)
    fs.root_entries = lambda: {"hiberfil.sys": 40}
    fs.record = lambda number: (1, [types.SimpleNamespace(type=0x30, name="", value=file_name), data])
    fs.read_attribute = lambda attribute, offset, length: (head + bytes(length))[:length]
    return fs.hiberfil()


def refusals(head: bytes, resume_pending: bool | None, **kwargs) -> list[str]:
    hiberfil = volume(head)
    facts = {"disk": {}, "host": {"kvm": True, "memory_available_mb": 16000}, "partitions": [
        {"index": 1, "role": "esp", "content": {"kind": "fat"},
         "esp": {"boot_manager": True, "bcd": {"resume_pending": resume_pending}}},
        {"index": 3, "role": "windows-data", "content": {"kind": "ntfs", "label": "Windows", "ntfs": {
            "has_windows_directory": True, "journal_clean": True, "dirty": False,
            "hibernation": hiberfil["state"], "hiberfil": hiberfil}}}]}
    return [r["code"] for r in checklist.decide(facts, **kwargs)["refusals"]]


class HibernationFile(unittest.TestCase):
    def test_states(self):
        for head, state in ((HIBERNATED, "hibernated"), (b"hibr", "hibernated"), (TAKEN_UP, "used"),
                            (b"wake", "used"), (b"RSTR", "used"), (b"", "empty"), (bytes(4096), "empty"),
                            (DISCARDED, "invalidated"), (bytes(4095) + b"\x01", "invalidated"),
                            (b"\x13\x37\xbe\xef", "unknown"), (b"\0\0\0\x01", "unknown"), (b"\0HIB", "unknown"),
                            (b"\0\x01", "unknown")):
            self.assertEqual(ntfs.hibernation_state(head), state, head[:8])

    def test_the_observed_header_is_read_from_the_file(self):
        got = volume(DISCARDED)
        self.assertEqual((got["state"], got["magic"], got["head_hex"]), ("invalidated", "00000000", DISCARDED.hex()))
        self.assertEqual(got["head_hex"][:32], "00000000090000008f4a0000f0040000")

    def test_zeroed_signature_with_the_resume_element_off_is_accepted(self):
        self.assertEqual(refusals(DISCARDED, False), [])
        self.assertEqual(refusals(DISCARDED, False, mode="protected"), [])
        self.assertEqual(refusals(DISCARDED, False), refusals(TAKEN_UP, False))      # as a used image

    def test_zeroed_signature_with_the_resume_element_on_is_refused(self):
        self.assertEqual(refusals(DISCARDED, True), ["TUR-DUALRUN-011"])
        self.assertEqual(refusals(TAKEN_UP, True), ["TUR-DUALRUN-011"])              # as after the stalled resume

    def test_other_signatures_are_refused_as_before(self):
        self.assertEqual(refusals(b"\x13\x37\xbe\xef" * 16, False), ["TUR-DUALRUN-013"])
        self.assertEqual(refusals(b"\0\0\0\x01" + bytes(60), False), ["TUR-DUALRUN-013"])
        self.assertEqual(refusals(HIBERNATED, True), ["TUR-DUALRUN-010", "TUR-DUALRUN-011"])

    def test_the_harness_accepts_the_same_states(self):
        for head, exit_code, clean in ((DISCARDED, 0, True), (TAKEN_UP, 0, True), (b"", 0, True), (HIBERNATED, 0, False),
                                       (b"\x13\x37\xbe\xef", 0, False), (DISCARDED, 3, False)):
            look = {"check": {"exit": exit_code}, "volume": {"p3 Windows": {"hibernation": volume(head)["state"]}}}
            self.assertIs(experiment.Experiment.clean_disk(look), clean, (head[:4], exit_code))


if __name__ == "__main__":
    unittest.main()
