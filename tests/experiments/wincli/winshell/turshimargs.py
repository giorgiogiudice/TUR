# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""What win32/turshim.c tells its Linux helper on the command line.

Wine starts a Linux program with Wine's own Unix environment (not the
Windows process's environment block) and maps only the standard input and
output handles to Unix descriptors; the standard error handle is ignored
(dlls/ntdll/unix/process.c, fork_and_exec; report exp-wincli-1, section 5).
So everything turshim.exe has to tell the helper comes as leading arguments,
in any order, before the command's name:

    --turshim-trailer          write the start marker, hold the lock, end
                               with the exit-code trailer
    --turshim-cmdline=<hex>    turshim's own command line after its name,
                               verbatim, as UTF-16 code units in hexadecimal
    --turshim-stderr=<hex>     the Windows path of a temporary file turshim
                               created for our standard error, same encoding;
                               we open it and make it descriptor 2, and
                               turshim copies it to its own standard error
                               handle (NUL, a file, the console, or its
                               standard output for 2>&1) when we have ended

Pure functions plus one that touches descriptor 2; no imports beyond the
standard library and winpath (only on the fallback), so that tur-winshim can
use it before anything else runs.
"""

from __future__ import annotations

import ntpath
import os
import re

TRAILER = "--turshim-trailer"
CMDLINE = "--turshim-cmdline="
STDERR = "--turshim-stderr="
# turshim.c create_temp: GetTempPathW + turshim-<pid>-<tick>-<n><ext>, each
# number as eight lower-case hexadecimal digits.
TEMP_NAME = re.compile(r"(?i)^turshim-[0-9a-f]{8}-[0-9a-f]{8}-[0-9a-f]{8}\.(out|err|in)$")


def decode_utf16_hex(text: str) -> str | None:
    """UTF-16 code units, four hexadecimal digits each (big-endian order of
    the digits), as turshim.c writes them; None if malformed."""
    if len(text) % 4:
        return None
    try:
        return bytes.fromhex(text).decode("utf-16-be", "surrogatepass")
    except ValueError:
        return None


def encode_utf16_hex(text: str) -> str:
    """The inverse, for tests and for the model of turshim.c."""
    return text.encode("utf-16-be", "surrogatepass").hex()


def parse(argv: list[str]) -> tuple[dict, list[str]]:
    """Split the leading turshim arguments off `argv` (which starts after the
    helper's own name). Returns ({"trailer": bool, "cmdline": str|None,
    "stderr": str|None}, the rest: NAME ARGS). Only the known flags are
    taken, each at most once, and only before the first other argument, so
    that a command's own argument that happens to look like one is left
    alone. A flag whose value does not decode is consumed and ignored."""
    opts: dict = {"trailer": False, "cmdline": None, "stderr": None}
    seen: set[str] = set()
    i = 0
    while i < len(argv):
        arg = argv[i]
        if arg == TRAILER and "trailer" not in seen:
            opts["trailer"] = True
            seen.add("trailer")
        elif arg.startswith(CMDLINE) and "cmdline" not in seen:
            opts["cmdline"] = decode_utf16_hex(arg[len(CMDLINE):])
            seen.add("cmdline")
        elif arg.startswith(STDERR) and "stderr" not in seen:
            value = decode_utf16_hex(arg[len(STDERR):])
            opts["stderr"] = value if value else None
            seen.add("stderr")
        else:
            break
        i += 1
    return opts, argv[i:]


def stderr_unix_path(win_path: str, out_link: str | None, prefix: str | None = None) -> str | None:
    """The Linux path of turshim's standard-error file, as this helper sees it.

    First choice: the folder of our standard output. turshim.c creates both
    temporary files in the same folder (GetTempPathW) with names of one
    pattern, and our descriptor 1 *is* the .out file, so its folder is that
    folder as Wine mapped it, with no knowledge of drive letters needed.
    Only the file name is taken from the Windows path, and only when it has
    turshim's pattern. Fallback (descriptor 1 is not turshim's file): the
    Windows path through the Windows environment's drive letters
    (winpath.WinEnv, from TUR_WINPREFIX or WINEPREFIX, which reach us in
    Wine's Unix environment)."""
    name = ntpath.basename(win_path)
    if not TEMP_NAME.match(name) or not name.lower().endswith(".err"):
        return None
    if out_link and TEMP_NAME.match(os.path.basename(out_link)) and out_link.lower().endswith(".out"):
        return os.path.join(os.path.dirname(out_link), name)
    try:
        from winpath import WinEnv
        return WinEnv(prefix).win_to_unix(win_path)
    except Exception:  # noqa: BLE001 - no path: standard error stays where Wine left it
        return None


def redirect_stderr(win_path: str | None, prefix: str | None = None) -> str:
    """Make descriptor 2 the file turshim made for it. Opens an existing file
    only (no O_CREAT: a wrong path must not create files), for appending, so
    that our own writes and those of programs we start do not overwrite each
    other. Returns what happened, for the diagnostic line; on any failure
    descriptor 2 is left as it was (the harness's pipe: the old behaviour)."""
    if not win_path:
        return "not asked"
    try:
        out_link = os.readlink("/proc/self/fd/1")
    except OSError:
        out_link = None
    target = stderr_unix_path(win_path, out_link, prefix)
    if not target:
        return "no path"
    try:
        fd = os.open(target, os.O_WRONLY | os.O_APPEND | os.O_NOCTTY | getattr(os, "O_CLOEXEC", 0))
    except OSError as err:
        return f"open failed: {err.errno}"
    try:
        os.dup2(fd, 2)  # dup2 clears close-on-exec on the new descriptor 2
    except OSError as err:
        return f"dup2 failed: {err.errno}"
    finally:
        os.close(fd)
    return "file"
