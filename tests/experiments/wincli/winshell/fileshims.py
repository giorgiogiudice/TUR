# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""certutil (-hashfile, -encode, -decode), xcopy and robocopy: Windows'
file tools, implemented from Microsoft's documentation, for TUR's Windows
mode.

Why TUR has its own: run 48331062472 measured Wine's programs of these
names: Wine's `certutil -hashfile` prints nothing and returns 0 for a
missing file, its `-encode` fails; Wine's `robocopy` ends with 16 and no
output where Windows copies; Wine's `xcopy` copies but prints its summary
in a different spelling from Windows' ("file(s)"), and its prompts loop
for ever at the end of their input (Wine source, programs/xcopy/xcopy.c).

Sources, read on 9 December 2026:
  certutil  https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/certutil
            (-hashfile InFile [HashAlgorithm]; -encode InFile OutFile;
            -decode InFile OutFile; option -f "Force overwrite")
  HRESULT   https://learn.microsoft.com/en-us/windows/win32/api/winerror/nf-winerror-hresult_from_win32
            and the system error codes (ERROR_FILE_NOT_FOUND 2,
            ERROR_FILE_EXISTS 80)
  xcopy     https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/xcopy
            (switches, the F/D question, exit codes 0 1 2 4 5, and the
            example output "3 File(s) copied")
  robocopy  https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/robocopy
            https://learn.microsoft.com/en-us/troubleshoot/windows-server/backup-and-storage/return-codes-used-robocopy-utility
            (source destination [file ...], *.* by default, /s /e /lev
            /purge /mir /mov /move /l /x? /njh /njs /nfl /ndl, and the exit
            code as a sum: 1 copied, 2 extra files, 4 mismatched, 8 or more
            failures)

Safety: robocopy /mir, /purge and /move delete. tur-winshell's rule R3
already judges such a line before cmd.exe runs it (rules.py); robocopy here
applies the same check to the folders it is about to delete from, because
a batch file can hide the line from the lexical rule. Nothing here looks at
the experiment's corpus.
"""

from __future__ import annotations

import base64
import hashlib
import os
import shutil
import stat
import sys
import time

from wincmdline import has_wildcard, split_win, win_match
from winpath import WinEnv


def _out(line: str = "") -> None:
    sys.stdout.buffer.write(line.encode("utf-8", "surrogateescape") + b"\r\n")


def _err(message: str) -> None:
    sys.stderr.write(message + "\r\n")


def _hresult(win32: int) -> int:
    """HRESULT_FROM_WIN32 (winerror.h): 0x80070000 | code, as an unsigned
    32-bit exit code."""
    return 0x80070000 | (win32 & 0xFFFF)


# ------------------------------------------------------------ certutil ----

HASHES = {"MD2": "md2", "MD4": "md4", "MD5": "md5", "SHA1": "sha1", "SHA256": "sha256", "SHA384": "sha384",
          "SHA512": "sha512"}


def certutil(argv: list[str], env: WinEnv) -> int:
    force = any(a.lower() in ("-f", "/f") for a in argv)
    words = [a for a in argv if a.lower() not in ("-f", "/f", "-unicodetext", "/unicodetext")]
    verb = (words[0].lower().lstrip("-/") if words else "")
    rest = words[1:]
    cwd = os.getcwd()
    if verb == "hashfile" and rest:
        name = rest[0]
        algorithm = (rest[1] if len(rest) > 1 else "SHA1").upper()
        path = env.win_to_unix(name, cwd)
        lib = HASHES.get(algorithm)
        if lib is None or lib not in hashlib.algorithms_available:
            _out(f"CertUtil: -hashfile command FAILED: 0x80090008 (-2146893816 NTE_BAD_ALGID)")
            _out("CertUtil: Invalid algorithm specified.")
            return 0x80090008
        if not path or not os.path.isfile(path):
            _out("CertUtil: -hashfile command FAILED: 0x80070002 (WIN32: 2 ERROR_FILE_NOT_FOUND)")
            _out("CertUtil: The system cannot find the file specified.")
            return _hresult(2)
        digest = hashlib.new(lib)
        with open(path, "rb") as handle:
            for block in iter(lambda: handle.read(1 << 20), b""):
                digest.update(block)
        _out(f"{algorithm} hash of {name}:")
        _out(digest.hexdigest())
        _out("CertUtil: -hashfile command completed successfully.")
        return 0
    if verb in ("encode", "decode") and len(rest) >= 2:
        source = env.win_to_unix(rest[0], cwd)
        target = env.win_to_unix(rest[1], cwd)
        if not source or not os.path.isfile(source):
            _out(f"CertUtil: -{verb} command FAILED: 0x80070002 (WIN32: 2 ERROR_FILE_NOT_FOUND)")
            _out("CertUtil: The system cannot find the file specified.")
            return _hresult(2)
        if not target:
            _out(f"CertUtil: -{verb} command FAILED: 0x80070003 (WIN32: 3 ERROR_PATH_NOT_FOUND)")
            return _hresult(3)
        if os.path.exists(target) and not force:
            _out(f"CertUtil: -{verb} command FAILED: 0x80070050 (WIN32: 80 ERROR_FILE_EXISTS)")
            _out("CertUtil: The file exists.")
            return _hresult(80)
        with open(source, "rb") as handle:
            data = handle.read()
        if verb == "encode":
            # Base64 in lines of 64 characters between the PEM-style header
            # and footer certutil writes, with Windows line ends.
            body = base64.b64encode(data).decode()
            lines = [body[i:i + 64] for i in range(0, len(body), 64)]
            result = ("-----BEGIN CERTIFICATE-----\r\n" + "".join(line + "\r\n" for line in lines)
                      + "-----END CERTIFICATE-----\r\n").encode()
        else:
            keep = [line for line in data.decode("ascii", "replace").splitlines()
                    if line.strip() and not line.startswith("-----")]
            try:
                result = base64.b64decode("".join("".join(keep).split()), validate=True)
            except ValueError:
                _out("CertUtil: -decode command FAILED: 0x8007000d (WIN32: 13 ERROR_INVALID_DATA)")
                _out("CertUtil: The data is invalid.")
                return _hresult(13)
        with open(target, "wb") as handle:
            handle.write(result)
        _out(f"Input Length = {len(data)}")
        _out(f"Output Length = {len(result)}")
        _out(f"CertUtil: -{verb} command completed successfully.")
        return 0
    sys.stderr.write("tur-winshell: answer: 'certutil' works on Windows' certificate stores and Certificate "
                     "Services. TUR keeps its trusted certificates in the system trust store (trust list); "
                     "of certutil, TUR implements -hashfile, -encode and -decode. Nothing was changed.\n")
    return 1


# --------------------------------------------------------------- xcopy ----

def _ask(question: str, answers: str) -> str | None:
    """A prompt on standard output and one answer letter from standard input;
    None at the end of input (where Wine's xcopy asks for ever)."""
    sys.stdout.buffer.write(question.encode() + b" ")
    sys.stdout.flush()
    try:
        while True:
            line = sys.stdin.readline()
            if not line:
                return None
            letter = line.strip()[:1].upper()
            if letter and letter in answers:
                return letter
    except (OSError, ValueError):
        return None


def xcopy(argv: list[str], env: WinEnv) -> int:
    """xcopy source [destination] [options]: the copy, the listing, the F/D
    question and the exit codes as the documentation states them. Switches
    implemented: /s /e /t /i /q /f /l /y /-y /h /k /r /c /d (without a date:
    newer only) /u; the others are accepted and change nothing here (ACLs,
    restartable mode, network compression, ...).

    Not documented, and Windows' behaviour: a source that does not exist is
    an invalid path, exit 4, with "File not found - <name>"; files are
    listed with the source as typed (src\\main.c)."""
    opts: set[str] = set()
    paths: list[str] = []
    for arg in argv:
        if arg.startswith("/") and len(arg) > 1:
            opts.add(arg[1:].lower().split(":", 1)[0])
        else:
            paths.append(arg)
    if "?" in opts:
        _out("Copies files and directory trees: xcopy source [destination] [/s [/e]] [/i] [/q] [/f] [/l] [/y]")
        return 0
    if not paths:
        _out("Invalid number of parameters")
        return 4
    if "-y" in opts:
        overwrite_quietly = False
    else:
        overwrite_quietly = "y" in opts or "/y" in os.environ.get("COPYCMD", "").lower()
    cwd = os.getcwd()
    source_typed = paths[0]
    dest_typed = paths[1] if len(paths) > 1 else "."
    recurse = bool(opts & {"s", "e"})
    folder_typed, leaf = split_win(source_typed)
    source_unix = env.win_to_unix(source_typed, cwd)
    if source_unix and os.path.isdir(source_unix):
        base, pattern, shown = source_unix, "*", source_typed.rstrip("\\/") + "\\"
        many = True
    else:
        base = env.win_to_unix(folder_typed, cwd) if folder_typed else cwd
        pattern, shown = leaf, folder_typed
        many = has_wildcard(leaf)
        if not base or not os.path.isdir(base) or (not many and not (source_unix and os.path.isfile(source_unix))):
            _err(f"File not found - {leaf or source_typed}")
            _out("0 File(s) copied")
            return 4
    # Which files: (relative folder, name).
    chosen: list[tuple[str, str]] = []
    empty_dirs: list[str] = []
    for here, dirs, names in os.walk(base):
        dirs.sort(key=str.lower)
        rel = os.path.relpath(here, base)
        rel = "" if rel == "." else rel
        if "h" not in opts:
            dirs[:] = [d for d in dirs if not d.startswith(".")]
        picked = [n for n in sorted(names, key=str.lower) if win_match(pattern, n)
                  and ("h" in opts or not n.startswith("."))]
        chosen += [(rel, n) for n in picked]
        if rel and not picked and not dirs:
            empty_dirs.append(rel)
        if not recurse:
            break
    dest_unix = env.win_to_unix(dest_typed, cwd)
    if not dest_unix:
        _out("Invalid drive specification")
        _out("0 File(s) copied")
        return 4
    as_dir = os.path.isdir(dest_unix) or dest_typed.endswith(("\\", "/"))
    if not as_dir:
        if "i" in opts and (many or recurse):
            as_dir = True
        elif not many and not recurse:
            answer = _ask(f"Does {dest_typed} specify a file name\r\nor directory name on the target\r\n"
                          "(F = file, D = directory)?", "FD")
            if answer is None:
                sys.stderr.write("\r\ntur-winshell: answer: xcopy needed an answer (F or D) and its input ended; "
                                 "nothing was copied. /i assumes a directory.\n")
                return 4
            as_dir = answer == "D"
        else:
            answer = _ask(f"Does {dest_typed} specify a file name\r\nor directory name on the target\r\n"
                          "(F = file, D = directory)?", "FD")
            if answer is None:
                sys.stderr.write("\r\ntur-winshell: answer: xcopy needed an answer (F or D) and its input ended; "
                                 "nothing was copied. /i assumes a directory.\n")
                return 4
            as_dir = answer == "D"
    copied = 0
    failed = False
    always = overwrite_quietly
    for rel, name in chosen:
        src = os.path.join(base, rel, name)
        if as_dir:
            dst = os.path.join(dest_unix, rel, name)
        else:
            dst = dest_unix
        if "u" in opts and not os.path.exists(dst):
            continue
        if "d" in opts and os.path.exists(dst) and os.path.getmtime(src) <= os.path.getmtime(dst):
            continue
        label = shown + (rel.replace("/", "\\") + "\\" if rel else "") + name
        if "t" in opts:
            continue
        if os.path.exists(dst) and not always and "l" not in opts:
            reply = _ask(f"Overwrite {env.unix_to_win(dst) or dst} (Yes/No/All)?", "YNA")
            if reply in (None, "N"):
                continue
            always = reply == "A"
        if "l" not in opts:
            try:
                os.makedirs(os.path.dirname(dst) or ".", exist_ok=True)
                if os.path.exists(dst) and not os.access(dst, os.W_OK):
                    if "r" not in opts:
                        _err("Access denied")
                        failed = True
                        if "c" in opts:
                            continue
                        break
                    os.chmod(dst, os.stat(dst).st_mode | stat.S_IWUSR)
                shutil.copyfile(src, dst)
                mode = os.stat(src).st_mode
                if "k" in opts:
                    shutil.copymode(src, dst)
                else:
                    os.chmod(dst, (mode | stat.S_IWUSR) & 0o7777)
                os.utime(dst, (os.stat(src).st_atime, os.stat(src).st_mtime))
            except OSError as err:
                _err(f"{label}: {err.strerror}")
                failed = True
                if "c" in opts:
                    continue
                break
        copied += 1
        if "q" not in opts:
            if "f" in opts:
                _out(f"{env.unix_to_win(src) or src} -> {env.unix_to_win(dst) or dst}")
            else:
                _out(label)
    if as_dir and recurse and ("e" in opts or "t" in opts):
        for rel in empty_dirs:
            if "l" not in opts:
                os.makedirs(os.path.join(dest_unix, rel), exist_ok=True)
    if as_dir and "t" in opts and "l" not in opts:
        for rel, _name in chosen:
            if rel:
                os.makedirs(os.path.join(dest_unix, rel), exist_ok=True)
    if as_dir and "l" not in opts and (chosen or many):
        os.makedirs(dest_unix, exist_ok=True)
    _out(f"{copied} File(s)" + ("" if "l" in opts else " copied"))
    if failed:
        return 5
    if not chosen:
        return 1
    return 0


# ------------------------------------------------------------ robocopy ----

def _same(a: os.stat_result, b: os.stat_result, fat: bool) -> bool:
    slack = 2.0 if fat else 0.0
    return a.st_size == b.st_size and abs(a.st_mtime - b.st_mtime) <= slack + 1e-6


def robocopy(argv: list[str], env: WinEnv) -> int:
    """robocopy source destination [file ...] [options]

    Implemented from the documentation: files *.* by default, wildcards;
    /s (subfolders, not empty ones), /e (with empty ones), /lev:n; /purge
    and /mir (= /e + /purge) delete what the source does not have; /mov and
    /move delete the source after copying; /l lists only; /xf and /xd
    exclude; /xo /xn /xc /xx /xl /is; /njh /njs /nfl /ndl /ns /nc /np
    shape the output; /log: and /log+: write it to a file (and /tee to both).
    Retries, threads, restartable and backup modes, ACLs and throttling are
    accepted and change nothing here. A file is copied with its data, its
    read-only flag and its time stamps (the default /copy:DAT).

    By default a file that exists on both sides with the same size and time
    is skipped ("same"); a newer, older or changed one is copied; a file
    only in the destination is "extra" (deleted only with /purge or /mir); a
    file on one side and a folder on the other is "mismatched".

    Exit code, as documented: the sum of 1 (files copied), 2 (extra files
    or folders), 4 (mismatched), 8 (some files could not be copied). 16 for
    a source that cannot be read: not in the documentation's table (it says
    8 and more are failures); Windows' value."""
    opts: dict[str, str] = {}
    positional: list[str] = []
    excluded_files: list[str] = []
    excluded_dirs: list[str] = []
    collecting: list[str] | None = None
    for arg in argv:
        if arg.startswith("/") and len(arg) > 1:
            name, _, value = arg[1:].partition(":")
            name = name.lower()
            collecting = excluded_files if name == "xf" else excluded_dirs if name == "xd" else None
            opts[name] = value
        elif collecting is not None:
            collecting.append(arg)
        else:
            positional.append(arg)
    if "?" in opts or len(positional) < 2:
        if len(positional) < 2 and "?" not in opts:
            _out("ERROR : Invalid Parameter #1 : a source and a destination are needed.")
            return 16
        _out("Copies file data: robocopy source destination [file ...] [/s | /e] [/mir] [/purge] [/mov | /move] [/l]")
        return 0
    cwd = os.getcwd()
    src_typed, dst_typed = positional[0], positional[1]
    patterns = positional[2:] or ["*.*"]
    src = env.win_to_unix(src_typed, cwd)
    dst = env.win_to_unix(dst_typed, cwd)
    mirror = "mir" in opts
    purge = mirror or "purge" in opts
    recurse = mirror or "e" in opts or "s" in opts
    keep_empty = mirror or "e" in opts
    move_files = "mov" in opts or "move" in opts
    move_dirs = "move" in opts
    list_only = "l" in opts
    levels = int(opts["lev"]) if opts.get("lev", "").isdigit() else None
    fat = "fft" in opts
    lines: list[str] = []

    def say(text: str = "") -> None:
        lines.append(text)

    if not src or not os.path.isdir(src):
        say(f"ERROR 2 (0x00000002) Accessing Source Directory {src_typed}")
        say("The system cannot find the file specified.")
        _flush(lines, opts, env, cwd)
        return 16
    if not dst:
        say(f"ERROR 3 (0x00000003) Accessing Destination Directory {dst_typed}")
        _flush(lines, opts, env, cwd)
        return 16
    if purge or move_files:
        import rules
        targets = [dst_typed] + ([src_typed] if move_files else [])
        verdict = rules._check_targets(env, cwd, "robocopy " + " ".join(argv), targets, False)
        if verdict.action != "allow":
            sys.stderr.write(f"tur-winshell: refused: [{verdict.rule}] {verdict.message}\n")
            return 16
    if "njh" not in opts:
        say("-" * 79)
        say("   robocopy (TUR)")
        say("-" * 79)
        say()
        say(f"  Started : {time.strftime('%A, %B %d, %Y %I:%M:%S %p')}")
        say(f"   Source : {(env.unix_to_win(src) or src_typed).rstrip(chr(92))}\\")
        say(f"     Dest : {(env.unix_to_win(dst) or dst_typed).rstrip(chr(92))}\\")
        say()
        say(f"    Files : {' '.join(patterns)}")
        say(f"  Options : {' '.join('/' + k.upper() + (':' + v if v else '') for k, v in opts.items())}")
        say()
        say("-" * 79)
        say()
    copied = skipped = extras = mismatched = failed = 0
    dirs_made = 0
    show_files = "nfl" not in opts
    show_dirs = "ndl" not in opts

    def wanted(name: str) -> bool:
        return any(win_match(p, name) for p in patterns) and not any(win_match(x, name) for x in excluded_files)

    def walk(rel: str, depth: int) -> bool:
        """Copy one folder; True if anything was selected in it or below."""
        nonlocal copied, skipped, extras, mismatched, failed, dirs_made
        here = os.path.join(src, rel)
        there = os.path.join(dst, rel)
        try:
            entries = sorted(os.scandir(here), key=lambda e: e.name.lower())
        except OSError:
            failed += 1
            return False
        files = [e for e in entries if e.is_file() and wanted(e.name)]
        subdirs = [e for e in entries if e.is_dir() and not any(win_match(x, e.name) for x in excluded_dirs)]
        exists = os.path.isdir(there)
        if show_dirs:
            say(f"\t{'New Dir' if not exists else '':>10}  {len(files):>8}\t{(env.unix_to_win(here) or here)}\\")
        if not exists and not list_only and (files or keep_empty or rel == ""):
            os.makedirs(there, exist_ok=True)
            dirs_made += 1
        selected = bool(files)
        for entry in files:
            target = os.path.join(there, entry.name)
            info = entry.stat()
            if os.path.isdir(target):
                mismatched += 1
                if show_files:
                    say(f"\t  *Mismatch\t{info.st_size:>12}\t{entry.name}")
                continue
            if os.path.exists(target):
                old = os.stat(target)
                if _same(info, old, fat) and "is" not in opts:
                    skipped += 1
                    continue
                newer = info.st_mtime > old.st_mtime
                if ("xo" in opts and not newer) or ("xn" in opts and newer) or \
                        ("xc" in opts and info.st_size != old.st_size and info.st_mtime == old.st_mtime):
                    skipped += 1
                    continue
                kind = "Newer" if newer else "Older" if info.st_mtime < old.st_mtime else "Changed"
            else:
                if "xl" in opts:
                    skipped += 1
                    continue
                kind = "New File"
            if show_files:
                say(f"\t    {kind:<10}\t{info.st_size:>12}\t{entry.name}")
            if list_only:
                copied += 1
                continue
            try:
                os.makedirs(there, exist_ok=True)
                if os.path.exists(target) and not os.access(target, os.W_OK):
                    os.chmod(target, os.stat(target).st_mode | stat.S_IWUSR)
                shutil.copy2(entry.path, target)
                copied += 1
                if move_files:
                    os.remove(entry.path)
            except OSError as err:
                failed += 1
                say(f"ERROR : copying {entry.name}: {err.strerror}")
        # Extra entries: in the destination, not in the source. A file
        # counts when it matches the file names asked for (/x: every file);
        # a folder when subfolders are copied. /xx leaves them out.
        if os.path.isdir(there) and "xx" not in opts:
            src_names = {e.name.lower() for e in entries}
            for extra in sorted(os.scandir(there), key=lambda e: e.name.lower()):
                if extra.name.lower() in src_names:
                    continue
                is_dir = extra.is_dir() and not extra.is_symlink()
                if is_dir and not recurse:
                    continue
                if not is_dir and not wanted(extra.name) and "x" not in opts:
                    continue
                extras += 1
                if show_files:
                    say(f"\t    *EXTRA {'Dir ' if is_dir else 'File'}\t\t{extra.name}")
                if purge and not list_only and (is_dir or wanted(extra.name)):
                    try:
                        if is_dir:
                            shutil.rmtree(extra.path)
                        else:
                            os.remove(extra.path)
                    except OSError:
                        failed += 1
        if recurse and (levels is None or depth < levels):
            for sub in subdirs:
                below = walk(os.path.join(rel, sub.name), depth + 1)
                selected = selected or below
                if keep_empty and not list_only:
                    os.makedirs(os.path.join(dst, rel, sub.name), exist_ok=True)
                if move_dirs and not list_only:
                    try:
                        os.rmdir(sub.path)
                    except OSError:
                        pass
        return selected

    walk("", 1)
    if "njs" not in opts:
        say()
        say("-" * 79)
        say()
        say(f"               Total    Copied   Skipped  Mismatch    FAILED    Extras")
        say(f"    Files : {copied + skipped + mismatched + failed:>9} {copied:>9} {skipped:>9} {mismatched:>9} "
            f"{failed:>9} {extras:>9}")
        say(f"    Ended : {time.strftime('%A, %B %d, %Y %I:%M:%S %p')}")
    _flush(lines, opts, env, cwd)
    code = (1 if copied else 0) | (2 if extras else 0) | (4 if mismatched else 0) | (8 if failed else 0)
    return code


def _flush(lines: list[str], opts: dict[str, str], env: WinEnv, cwd: str) -> None:
    log = opts.get("log") or opts.get("log+") or opts.get("unilog") or opts.get("unilog+")
    if log:
        target = env.win_to_unix(log, cwd) or log
        append = "log+" in opts or "unilog+" in opts
        encoding = "utf-16" if ("unilog" in opts or "unilog+" in opts) else "utf-8"
        try:
            with open(target, "a" if append else "w", encoding=encoding, newline="") as handle:
                handle.write("".join(line + "\r\n" for line in lines))
        except OSError as err:
            _err(f"ERROR : cannot write the log file {log}: {err.strerror}")
        if "tee" not in opts:
            return
    for line in lines:
        _out(line)
