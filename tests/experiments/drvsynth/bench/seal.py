#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Sealing a device's hidden material for the public repository, with gpg.

A sealed device commits only devices/<id>/SEALED.sha256 (the SHA-256 of a
deterministic tarball of its sealed directory: a commitment that the
material was not changed after the results were known) and
devices/<id>/sealed.tar.gpg (that tarball, encrypted to keys/seal.pub.asc,
whose private half is the Actions secret DRVSYNTH_SEAL_PRIVATE_KEY and the
lead's offline copy).

  seal.py pack DEVICE [--src DIR] --out FILE   the deterministic tarball; prints its SHA-256
  seal.py hash DEVICE [--src DIR]              writes devices/DEVICE/SEALED.sha256
  seal.py encrypt DEVICE [--src DIR]           packs, checks the tarball against
                                               SEALED.sha256, writes
                                               devices/DEVICE/sealed.tar.gpg
  seal.py decrypt DEVICE --dest DIR            CI only: the private key from the
                                               environment, in a temporary GNUPGHOME
                                               that is always removed; verifies the
                                               tarball against SEALED.sha256 before
                                               extracting anything
  seal.py verify-published DEVICE              end of the stage: the plain material
                                               now published in devices/DEVICE/sealed/
                                               matches the commitment
  seal.py lock --key FILE --out FILE PATH...   evidence for the lead: PATHs (missing
                                               ones are skipped) in a tarball,
                                               encrypted to FILE (keys/lead.pub.asc)

--src defaults to devices/DEVICE/sealed/ (the designer's plain working copy,
which git ignores; see ../.gitignore). The tarball: regular files and
directories only, sorted names, mtime 2000-01-01, owner 0:0 with no names,
mode 0755 or 0644, GNU format, no compression; __pycache__ and *.pyc are
left out. Its hash is reproducible with this script on any machine.

Nothing here prints sealed content, gpg's own messages (they name the key's
owner) or the key. Exit status: 0 ok, 2 usage or missing input, 3 the
material does not match its commitment, 4 gpg failed.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile

BENCH = pathlib.Path(__file__).resolve().parent.parent
SECRET_ENV = "DRVSYNTH_SEAL_PRIVATE_KEY"
MTIME = 946684800  # 2000-01-01T00:00:00Z
SKIP_DIRS = {"__pycache__"}
SKIP_SUFFIXES = (".pyc",)


class SealError(Exception):
    def __init__(self, message: str, code: int = 2) -> None:
        super().__init__(message)
        self.code = code


# ---------------------------------------------------------------- tarball

def _entries(src: pathlib.Path) -> list[pathlib.Path]:
    out = []
    for root, dirs, files in os.walk(src, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        r = pathlib.Path(root)
        for name in dirs:
            out.append(r / name)
        for name in sorted(files):
            if not name.endswith(SKIP_SUFFIXES):
                out.append(r / name)
    return sorted(out, key=lambda p: p.relative_to(src).as_posix())


def pack(src: pathlib.Path) -> bytes:
    """The deterministic tarball of a sealed directory."""
    if not src.is_dir():
        raise SealError(f"no sealed directory at {src}")
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.GNU_FORMAT) as tar:
        for path in _entries(src):
            rel = path.relative_to(src).as_posix()
            if path.is_symlink() or not (path.is_dir() or path.is_file()):
                raise SealError(f"{rel}: only regular files and directories can be sealed")
            info = tarfile.TarInfo(rel)
            info.mtime, info.uid, info.gid, info.uname, info.gname = MTIME, 0, 0, "", ""
            if path.is_dir():
                info.type, info.mode = tarfile.DIRTYPE, 0o755
                tar.addfile(info)
                continue
            data = path.read_bytes()
            info.size = len(data)
            info.mode = 0o755 if path.stat().st_mode & 0o111 else 0o644
            tar.addfile(info, io.BytesIO(data))
    return buf.getvalue()


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def device_dir(bench: pathlib.Path, device: str) -> pathlib.Path:
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
    import manifest  # noqa: E402  (validates the id and the manifest)
    try:
        manifest.load(device, bench)
    except (manifest.ManifestError, ValueError) as exc:
        raise SealError(f"manifest: {exc}")
    return bench / "devices" / device


def committed_hash(ddir: pathlib.Path) -> str:
    path = ddir / "SEALED.sha256"
    if not path.is_file():
        raise SealError(f"no {path.name} for this device: run `seal.py hash` first")
    words = path.read_text().split()
    value = words[0].lower() if words else ""
    if len(value) != 64 or any(c not in "0123456789abcdef" for c in value):
        raise SealError(f"{path.name} does not hold a SHA-256")
    return value


# ---------------------------------------------------------------- gpg

def check_public_key(path: pathlib.Path) -> None:
    if not path.is_file():
        raise SealError(f"no public key at {path}: the lead commits it before the first sealed run")
    text = path.read_text(errors="replace")
    if "PRIVATE KEY BLOCK" in text:
        raise SealError(f"{path} holds a PRIVATE key: never commit it", 4)
    if "BEGIN PGP PUBLIC KEY BLOCK" not in text:
        raise SealError(f"{path} is not an armoured OpenPGP public key")


class GnupgHome:
    """A temporary GNUPGHOME, removed (with its agent) however the program ends."""

    def __init__(self) -> None:
        base = os.environ.get("RUNNER_TEMP") or None
        self.path = tempfile.mkdtemp(prefix="drvsynth-gnupg-", dir=base)
        os.chmod(self.path, 0o700)

    def gpg(self, args: list[str], data: bytes | None = None) -> bytes:
        cmd = ["gpg", "--homedir", self.path, "--batch", "--quiet", "--no-tty", "--no-greeting", *args]
        env = {k: v for k, v in os.environ.items() if k != SECRET_ENV}
        try:
            p = subprocess.run(cmd, input=data, capture_output=True, env=env, timeout=120)
        except subprocess.TimeoutExpired:
            raise SealError(f"gpg {args[-1] if args else ''}: timed out", 4)
        if p.returncode != 0:
            # gpg's messages can name the key's owner: only the status is shown.
            raise SealError(f"gpg failed (exit {p.returncode})", 4)
        return p.stdout

    def close(self) -> None:
        subprocess.run(["gpgconf", "--homedir", self.path, "--kill", "all"], capture_output=True, timeout=30)
        shutil.rmtree(self.path, ignore_errors=True)

    def __enter__(self) -> "GnupgHome":
        return self

    def __exit__(self, *_exc) -> None:
        self.close()


def encrypt_to(key: pathlib.Path, data: bytes, out: pathlib.Path) -> None:
    check_public_key(key)
    with GnupgHome() as g:
        cipher = g.gpg(["--trust-model", "always", "--recipient-file", str(key), "--output", "-", "--encrypt"], data)
    out.write_bytes(cipher)


def _terminate(signum, _frame):
    raise SystemExit(128 + signum)


def decrypt(bench: pathlib.Path, device: str, dest: pathlib.Path) -> str:
    ddir = device_dir(bench, device)
    want = committed_hash(ddir)
    cipher = ddir / "sealed.tar.gpg"
    if not cipher.is_file():
        raise SealError(f"no {cipher.name} for this device")
    if dest.exists() and any(dest.iterdir()):
        raise SealError(f"{dest} exists and is not empty")
    key = os.environ.pop(SECRET_ENV, "")
    if not key.strip():
        raise SealError(f"the secret {SECRET_ENV} is not in this step's environment")
    for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(sig, _terminate)
    with GnupgHome() as g:
        g.gpg(["--import"], key.encode())
        del key
        plain = g.gpg(["--output", "-", "--decrypt", str(cipher)])
    got = sha256(plain)
    if got != want:
        raise SealError(f"SEALED MATERIAL DOES NOT MATCH ITS COMMITMENT: {cipher.name} decrypts to {got}, "
                        f"SEALED.sha256 says {want}", 3)
    dest.mkdir(parents=True, exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(plain), mode="r:") as tar:
        tar.extractall(dest, filter="data")
    return got


def lock(key: pathlib.Path, out: pathlib.Path, paths: list[pathlib.Path]) -> list[str]:
    """Evidence for the lead: PATHs in a gzip tarball, encrypted to KEY. Returns what was packed."""
    packed, buf = [], io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for i, p in enumerate(paths, 1):
            if p.exists():
                name = p.name if p.name not in packed else f"{i}-{p.name}"
                tar.add(str(p), arcname=name)
                packed.append(name)
    encrypt_to(key, buf.getvalue(), out)
    return packed


# ---------------------------------------------------------------- command line

def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bench", default=str(BENCH), help=argparse.SUPPRESS)
    sub = ap.add_subparsers(dest="command", required=True)
    for name in ("pack", "hash", "encrypt"):
        p = sub.add_parser(name)
        p.add_argument("device")
        p.add_argument("--src")
        if name == "pack":
            p.add_argument("--out", required=True)
    p = sub.add_parser("decrypt")
    p.add_argument("device")
    p.add_argument("--dest", required=True)
    p = sub.add_parser("verify-published")
    p.add_argument("device")
    p = sub.add_parser("lock")
    p.add_argument("--key", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("paths", nargs="+")
    args = ap.parse_args()
    bench = pathlib.Path(args.bench).resolve()
    try:
        if args.command == "lock":
            packed = lock(pathlib.Path(args.key), pathlib.Path(args.out), [pathlib.Path(p) for p in args.paths])
            print(f"encrypted for the lead: {len(packed)} of {len(args.paths)} paths ({', '.join(packed) or 'none'})")
            return 0
        if args.command == "decrypt":
            got = decrypt(bench, args.device, pathlib.Path(args.dest))
            print(f"sealed material of {args.device}: decrypted, matches its commitment {got}")
            return 0
        ddir = device_dir(bench, args.device)
        if args.command == "verify-published":
            got, want = sha256(pack(ddir / "sealed")), committed_hash(ddir)
            if got != want:
                raise SealError(f"PUBLISHED MATERIAL DOES NOT MATCH ITS COMMITMENT: {got}, SEALED.sha256 says {want}", 3)
            print(f"published sealed material of {args.device} matches its commitment {got}")
            return 0
        src = pathlib.Path(args.src) if args.src else ddir / "sealed"
        data = pack(src)
        digest = sha256(data)
        if args.command == "pack":
            pathlib.Path(args.out).write_bytes(data)
            print(f"{digest}  {args.out}")
        elif args.command == "hash":
            (ddir / "SEALED.sha256").write_text(f"{digest}  sealed.tar\n")
            print(f"{digest}  written to {(ddir / 'SEALED.sha256').relative_to(bench)}")
        else:
            want = committed_hash(ddir)
            if digest != want:
                raise SealError(f"the sealed directory has changed since SEALED.sha256 was written ({digest} vs {want})", 3)
            encrypt_to(bench / "keys" / "seal.pub.asc", data, ddir / "sealed.tar.gpg")
            print(f"{(ddir / 'sealed.tar.gpg').relative_to(bench)}: encrypted ({digest})")
        return 0
    except SealError as exc:
        print(f"seal: {exc}", file=sys.stderr)
        return exc.code


if __name__ == "__main__":
    sys.exit(main())
