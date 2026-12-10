# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of bench/seal.py, with a throw-away key pair made in a
temporary GNUPGHOME (never the user's keyring).

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest

BENCH = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(BENCH / "bench"))
import seal  # noqa: E402

MANIFEST = {
    "id": "t1", "vid_pid": "1209:0001", "sealed": True, "emulator": "emulator.py",
    "capture_args": [], "fresh_args": [], "sessions": "sessions.py", "windows_build": "windows/build.sh",
    "scorer": "score.py", "features": 3, "suite": {"reference": "reference/gadget.py"}, "program": "gadget.py",
    "timeline_noise_seed": None,
}


def make_sealed(root: pathlib.Path) -> pathlib.Path:
    src = root / "sealed"
    (src / "windows").mkdir(parents=True)
    (src / "__pycache__").mkdir()
    (src / "emulator.py").write_text("print('device')\n")
    (src / "windows" / "build.sh").write_text("#!/bin/sh\n")
    os.chmod(src / "windows" / "build.sh", 0o750)
    (src / "__pycache__" / "x.cpython-312.pyc").write_bytes(b"junk")
    (src / "FORBIDDEN.txt").write_text("hex:de ad\n")
    return src


class Pack(unittest.TestCase):
    def test_reproducible(self):
        with tempfile.TemporaryDirectory() as t:
            src = make_sealed(pathlib.Path(t))
            first = seal.pack(src)
            os.utime(src / "emulator.py", (1, 1))
            os.chmod(src / "emulator.py", 0o600)
            second = seal.pack(src)
            self.assertEqual(seal.sha256(first), seal.sha256(second))
            import tarfile
            with tarfile.open(fileobj=io.BytesIO(first)) as tar:
                names = tar.getnames()
                self.assertEqual(names, sorted(names))
                self.assertNotIn("__pycache__", " ".join(names))
                self.assertEqual({m.mtime for m in tar.getmembers()}, {seal.MTIME})
                self.assertEqual(tar.getmember("windows/build.sh").mode, 0o755)
                self.assertEqual(tar.getmember("emulator.py").mode, 0o644)
            (src / "emulator.py").write_text("print('changed')\n")
            self.assertNotEqual(seal.sha256(first), seal.sha256(seal.pack(src)))

    def test_symlink_refused(self):
        with tempfile.TemporaryDirectory() as t:
            src = make_sealed(pathlib.Path(t))
            (src / "link").symlink_to("/etc/hostname")
            with self.assertRaises(seal.SealError):
                seal.pack(src)


@unittest.skipUnless(shutil.which("gpg") and shutil.which("gpgconf"), "gpg is not installed")
class RoundTrip(unittest.TestCase):
    """hash, encrypt, decrypt and verify-published with a key made for the test."""

    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="drvsynth-seal-test-"))
        self.home = self.tmp / "gnupg"
        self.home.mkdir(mode=0o700)
        gpg = ["gpg", "--homedir", str(self.home), "--batch", "--quiet", "--pinentry-mode", "loopback",
               "--passphrase", ""]
        subprocess.run(gpg + ["--quick-gen-key", "drvsynth throw-away test key", "default", "default", "never"],
                       check=True, capture_output=True, timeout=120)
        self.bench = self.tmp / "bench"
        (self.bench / "keys").mkdir(parents=True)
        (self.bench / "keys" / "seal.pub.asc").write_bytes(
            subprocess.run(gpg + ["--armor", "--export"], check=True, capture_output=True).stdout)
        self.secret = subprocess.run(gpg + ["--armor", "--export-secret-keys"], check=True,
                                     capture_output=True).stdout.decode()
        self.ddir = self.bench / "devices" / "t1"
        self.ddir.mkdir(parents=True)
        (self.ddir / "device.json").write_text(json.dumps(MANIFEST))
        make_sealed(self.ddir)
        self.runner_temp = self.tmp / "runner-temp"
        self.runner_temp.mkdir()
        self.saved_env = dict(os.environ)
        os.environ["RUNNER_TEMP"] = str(self.runner_temp)

    def tearDown(self):
        os.environ.clear()
        os.environ.update(self.saved_env)
        subprocess.run(["gpgconf", "--homedir", str(self.home), "--kill", "all"], capture_output=True)
        shutil.rmtree(self.tmp, ignore_errors=True)

    def cli(self, *args: str) -> tuple[int, str]:
        out, err = io.StringIO(), io.StringIO()
        argv = sys.argv
        sys.argv = ["seal.py", "--bench", str(self.bench), *args]
        try:
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                code = seal.main()
        finally:
            sys.argv = argv
        return code, out.getvalue() + err.getvalue()

    def test_round_trip(self):
        self.assertEqual(self.cli("hash", "t1")[0], 0)
        code, text = self.cli("encrypt", "t1")
        self.assertEqual(code, 0, text)
        cipher = (self.ddir / "sealed.tar.gpg").read_bytes()
        self.assertNotIn(b"print('device')", cipher)
        # The designer's plain copy is deleted before any solver session.
        plain = self.ddir / "sealed"
        kept = self.tmp / "kept"
        shutil.move(str(plain), str(kept))

        dest = self.tmp / "stage"
        os.environ[seal.SECRET_ENV] = self.secret
        code, text = self.cli("decrypt", "t1", "--dest", str(dest))
        self.assertEqual(code, 0, text)
        self.assertNotIn(seal.SECRET_ENV, os.environ, "the key must leave the environment")
        self.assertNotIn("PRIVATE KEY", text)
        self.assertEqual((dest / "emulator.py").read_text(), "print('device')\n")
        self.assertTrue(os.access(dest / "windows" / "build.sh", os.X_OK))
        self.assertEqual(list(self.runner_temp.iterdir()), [], "the temporary GNUPGHOME must be gone")

        # End of the stage: the plain material is published and checked.
        shutil.move(str(kept), str(plain))
        self.assertEqual(self.cli("verify-published", "t1")[0], 0)
        (plain / "emulator.py").write_text("print('edited after the results')\n")
        self.assertEqual(self.cli("verify-published", "t1")[0], 3)

    def test_mismatch_fails_loudly_and_extracts_nothing(self):
        self.cli("hash", "t1")
        self.cli("encrypt", "t1")
        (self.ddir / "SEALED.sha256").write_text("0" * 64 + "  sealed.tar\n")
        dest = self.tmp / "stage"
        os.environ[seal.SECRET_ENV] = self.secret
        code, text = self.cli("decrypt", "t1", "--dest", str(dest))
        self.assertEqual(code, 3)
        self.assertIn("DOES NOT MATCH", text)
        self.assertFalse(dest.exists())
        self.assertEqual(list(self.runner_temp.iterdir()), [])

    def test_encrypt_refuses_a_changed_directory_and_a_private_key(self):
        self.cli("hash", "t1")
        (self.ddir / "sealed" / "emulator.py").write_text("changed\n")
        self.assertEqual(self.cli("encrypt", "t1")[0], 3)
        self.cli("hash", "t1")
        (self.bench / "keys" / "seal.pub.asc").write_text(self.secret)
        code, text = self.cli("encrypt", "t1")
        self.assertEqual(code, 4)
        self.assertFalse((self.ddir / "sealed.tar.gpg").exists())

    def test_missing_secret(self):
        self.cli("hash", "t1")
        self.cli("encrypt", "t1")
        os.environ.pop(seal.SECRET_ENV, None)
        code, text = self.cli("decrypt", "t1", "--dest", str(self.tmp / "stage"))
        self.assertEqual(code, 2)
        self.assertIn("not in this step's environment", text)

    def test_lock(self):
        ev = self.tmp / "evidence"
        ev.mkdir()
        (ev / "log.txt").write_text("sealed detail\n")
        out = self.tmp / "evidence.tar.gpg"
        code, text = self.cli("lock", "--key", str(self.bench / "keys" / "seal.pub.asc"), "--out", str(out),
                              str(ev), str(self.tmp / "missing"))
        self.assertEqual(code, 0, text)
        self.assertIn("1 of 2 paths", text)
        plain = subprocess.run(["gpg", "--homedir", str(self.home), "--batch", "--quiet", "--decrypt", str(out)],
                               check=True, capture_output=True).stdout
        import tarfile
        with tarfile.open(fileobj=io.BytesIO(plain)) as tar:
            self.assertIn("evidence/log.txt", tar.getnames())


if __name__ == "__main__":
    unittest.main()
