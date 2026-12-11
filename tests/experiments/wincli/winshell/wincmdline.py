# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""What the TUR commands that read files share: a Windows command line split
the way a Windows program splits it, Windows wildcards, and lines.

parse_cmdline follows Microsoft's "Parsing C++ command-line arguments"
(https://learn.microsoft.com/en-us/cpp/cpp/main-function-command-line-args,
section "Parsing C++ command-line arguments"):

- arguments are delimited by white space (a space or a tab);
- a string surrounded by double quotes is one argument, whatever white
  space it contains; a quoted string can be embedded in an argument;
- a double quote preceded by a backslash (\\") is a literal double quote;
- backslashes are literal unless they immediately precede a double quote;
- 2n backslashes followed by a double quote give n backslashes and the
  quote is a delimiter; 2n+1 backslashes followed by a double quote give
  n backslashes and a literal double quote.

- "Within a quoted string, a pair of double quote marks is interpreted as
  a single escaped double quote mark" (the page's example: a"b"" c d gives
  the one argument ab" c d).

An empty pair of quotes ("") outside a quoted string opens and closes one:
an argument of its own, empty (inference from the rules above: a quoted
string is an argument even when nothing is between the quotes). The idiom
`find /c /v ""` depends on it.

Why it is needed: turshim.exe (win32/turshim.c) hands its command line to
the Linux helper both as argv, split by Wine, and verbatim; a command whose
meaning depends on the exact characters (an empty search string) uses the
verbatim one.
"""

from __future__ import annotations

import fnmatch
import os
import re

from winpath import WinEnv


def parse_cmdline(line: str) -> list[str]:
    """A Windows command-line tail (the program name already removed) as argv."""
    args: list[str] = []
    current: list[str] = []
    have = False  # an argument has started (it may still be empty: "")
    quoted = False
    i, n = 0, len(line)
    while i < n:
        ch = line[i]
        if ch == "\\":
            j = i
            while j < n and line[j] == "\\":
                j += 1
            count = j - i
            if j < n and line[j] == '"':
                current.append("\\" * (count // 2))
                have = True
                if count % 2:
                    current.append('"')
                    i = j + 1
                else:
                    i = j  # the quote is handled below
                continue
            current.append("\\" * count)
            have = True
            i = j
            continue
        if ch == '"':
            have = True
            if quoted and i + 1 < n and line[i + 1] == '"':
                current.append('"')  # "" inside quotes: one literal quote
                i += 2
                continue
            quoted = not quoted
            i += 1
            continue
        if ch in " \t" and not quoted:
            if have:
                args.append("".join(current))
                current, have = [], False
            i += 1
            continue
        current.append(ch)
        have = True
        i += 1
    if have:
        args.append("".join(current))
    return args


def has_wildcard(name: str) -> bool:
    return "*" in name or "?" in name


def split_win(path: str) -> tuple[str, str]:
    """('dir\\', 'leaf') of a Windows path as typed; the directory part keeps
    its trailing separator (or is '' or 'C:')."""
    cut = max(path.rfind("\\"), path.rfind("/"))
    if cut >= 0:
        return path[:cut + 1], path[cut + 1:]
    if re.match(r"^[A-Za-z]:", path):
        return path[:2], path[2:]
    return "", path


def win_match(pattern: str, name: str) -> bool:
    """A Windows wildcard against one file name, ignoring case. `*.*` matches
    names without an extension too, as on Windows."""
    pattern = pattern.lower()
    name = name.lower()
    if pattern in ("*.*", "*"):
        return True
    if pattern.endswith(".*") and fnmatch.fnmatchcase(name, pattern[:-2]):
        return True
    return fnmatch.fnmatchcase(name, pattern)


def expand(env: WinEnv, cwd: str, typed: str) -> list[tuple[str, str]]:
    """The files a Windows file argument names: [(name as Windows would show
    it, Linux path)]. A wildcard is matched against the names in its folder,
    ignoring case; a plain name is returned whether it exists or not (the
    caller reports a missing file)."""
    folder_typed, leaf = split_win(typed)
    if not has_wildcard(leaf):
        unix = env.win_to_unix(typed, cwd)
        return [(typed, unix)] if unix else []
    folder = env.win_to_unix(folder_typed, cwd) if folder_typed else cwd
    if not folder or not os.path.isdir(folder):
        return []
    found = []
    for entry in sorted(os.scandir(folder), key=lambda e: e.name.lower()):
        if entry.is_file() and win_match(leaf, entry.name):
            found.append((folder_typed + entry.name, entry.path))
    return found


def lines_of(data: bytes) -> list[bytes]:
    """Lines without their ends: split at LF, one CR before it dropped. A last
    line without an end counts; an empty input has no lines."""
    if not data:
        return []
    parts = data.split(b"\n")
    if parts[-1] == b"":
        parts.pop()
    return [p[:-1] if p.endswith(b"\r") else p for p in parts]


def text(line: bytes) -> str:
    return line.decode("utf-8", "surrogateescape")


def raw(line: str) -> bytes:
    return line.encode("utf-8", "surrogateescape")
