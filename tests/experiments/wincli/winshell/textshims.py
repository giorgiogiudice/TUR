# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""find, findstr and sort: Windows' text filters, implemented from
Microsoft's documentation, for TUR's Windows mode.

Why TUR has its own: Wine's programs of these names differ from the
documented behaviour (run 48331062472: Wine's `find` rejects /c, /n and /v
with "Invalid switch"; Wine's `findstr` ignores /n, /v, /s and /m; Wine's
`sort` puts upper case before lower case where Windows' sort "doesn't
distinguish between uppercase and lowercase letters"). These reach cmd.exe
through the bridge (win32/turshim.c), which hands a filter its standard
input as a file (it spools a pipe or a redirected file first).

Sources, read on 9 December 2026:
  sort     https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/sort
  find     https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/find
  findstr  https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/findstr

Where the documentation is silent on an output format, the format is the
one Windows prints (file headers of find, `n:` line numbers of findstr,
`name:` prefixes); each such place says so. Nothing here looks at the
experiment's corpus.
"""

from __future__ import annotations

import os
import re
import sys

from wincmdline import expand, has_wildcard, lines_of, raw, split_win, text, win_match
from winpath import WinEnv


def _emit(line: str = "") -> None:
    sys.stdout.buffer.write(raw(line) + b"\r\n")


def _err(message: str) -> None:
    sys.stderr.write(message + "\r\n")


def _stdin() -> bytes:
    try:
        return sys.stdin.buffer.read()
    except (OSError, ValueError, AttributeError):
        return b""


# ---------------------------------------------------------------- find ----

def find(argv: list[str], env: WinEnv) -> int:
    """find [/v] [/c] [/n] [/i] [/off[line]] "string" [file ...]

    Documented: options in any order; /v lines that do not contain the
    string; /c the count of such lines (with /n, /n is ignored); /n each line
    preceded by its line number; /i not case-sensitive; without a file name
    find reads standard input; wildcards in file names; for a file, its name
    is printed "preceded by ten dashes"; exit 0 found, 1 not found, 2 file
    not found or invalid switch; carriage returns are not recognised (a
    line ends at a line feed).

    Not in the documentation, and Windows' behaviour: the file header is
    the name in capitals after a blank line (`---------- NOTES.TXT`), with
    /c followed by `: <count>`; a line number is written `[n]`; an empty
    search string is contained in no line, so `find /v ""` selects every
    line and `find /c /v ""` counts lines (a common idiom).
    """
    opts: set[str] = set()
    string: str | None = None
    files: list[str] = []
    for arg in argv:
        if arg.startswith("/") and len(arg) > 1:
            key = arg[1:].lower()
            if key in ("v", "c", "n", "i"):
                opts.add(key)
            elif key in ("off", "offline"):
                pass
            elif key == "?":
                _emit('Searches for a text string in a file or files: find [/v] [/c] [/n] [/i] "string" [file ...]')
                return 0
            else:
                _err(f"FIND: Invalid switch {arg}")
                return 2
        elif string is None:
            string = arg
        else:
            files.append(arg)
    if string is None:
        _err("FIND: Parameter format not correct")
        return 2
    needle = string.lower() if "i" in opts else string

    def selected(line: str) -> bool:
        hay = line.lower() if "i" in opts else line
        contains = bool(needle) and needle in hay
        return contains != ("v" in opts)

    def scan(data: bytes, header: str | None) -> int:
        count = 0
        shown: list[str] = []
        for number, line in enumerate(lines_of(data), 1):
            value = text(line)
            if selected(value):
                count += 1
                if "c" not in opts:
                    shown.append(f"[{number}]{value}" if "n" in opts else value)
        if header is not None:
            _emit()
            _emit(f"---------- {header.upper()}" + (f": {count}" if "c" in opts else ""))
        elif "c" in opts:
            _emit(str(count))
        for value in shown:
            _emit(value)
        return count

    found = 0
    missing = False
    if not files:
        found += scan(_stdin(), None)
    else:
        cwd = os.getcwd()
        for typed in files:
            matches = expand(env, cwd, typed)
            if not matches or not os.path.isfile(matches[0][1]):
                _err(f"File not found - {typed.upper()}")
                missing = True
                continue
            for name, path in matches:
                try:
                    with open(path, "rb") as handle:
                        data = handle.read()
                except OSError:
                    _err(f"File not found - {name.upper()}")
                    missing = True
                    continue
                found += scan(data, name)
    if missing:
        return 2
    return 0 if found else 1


# ------------------------------------------------------------- findstr ----

def findstr_regex(pattern: str) -> str:
    """A findstr regular expression as a Python one. Documented
    meta-characters: . * ^ $ [class] [^class] [x-y] \\x \\<  \\>; every other
    character is literal (so + ? ( ) | { } match themselves). ^ and $ are
    anchors at the start and end of the pattern."""
    out: list[str] = []
    i, n = 0, len(pattern)
    while i < n:
        ch = pattern[i]
        if ch == "\\" and i + 1 < n:
            nxt = pattern[i + 1]
            if nxt == "<":
                out.append(r"\b(?=\w)")
            elif nxt == ">":
                out.append(r"(?<=\w)\b")
            else:
                out.append(re.escape(nxt))
            i += 2
            continue
        if ch == "." :
            out.append(".")
        elif ch == "*":
            # A repeat needs something before it; at the start it is literal.
            out.append("*" if out and out[-1] not in ("^",) else re.escape("*"))
        elif ch == "^" and i == 0:
            out.append("^")
        elif ch == "$" and i == n - 1:
            out.append("$")
        elif ch == "[":
            end = pattern.find("]", i + 2 if pattern[i + 1:i + 2] in ("]", "^") else i + 1)
            if end < 0:
                out.append(re.escape(ch))
            else:
                body = pattern[i + 1:end]
                negate = body.startswith("^")
                if negate:
                    body = body[1:]
                body = body.replace("\\", "\\\\").replace("[", "\\[")
                out.append("[" + ("^" if negate else "") + body + "]")
                i = end + 1
                continue
        else:
            out.append(re.escape(ch))
        i += 1
    return "".join(out)


def findstr(argv: list[str], env: WinEnv) -> int:
    """findstr [/b] [/e] [/l | /r] [/s] [/i] [/x] [/v] [/n] [/m] [/o] [/p]
    [/f:file] [/c:string] [/g:file] [/d:dirlist] [/a:attr] [/off[line]]
    strings [file ...]

    Documented: all options precede the strings and files; /r (regular
    expressions) is the default and /l makes the strings literal; /c: gives
    one literal search string; spaces separate several search strings
    unless /c: is used; /b and /e anchor at the start and end of a line, /x
    is a whole-line match, /i ignores case, /v prints the lines without a
    match, /n the line number of each matching line, /m only the name of a
    file with a match, /o the character offset, /p skips files with
    non-printable characters, /s searches the current folder and all
    below it, /g: and /f: read search strings and file names from files.

    Not in the documentation, and Windows' behaviour: a line number or
    offset is written `n:`; when more than one file can be searched (/s, a
    wildcard, several names) each line is preceded by `name:`; without a
    file findstr reads standard input; exit 0 if a line was printed, 1 if
    none, 2 for a bad command line. /c: is literal unless /r is given
    explicitly (the documented example `findstr /b /n /r /c:"^ *FOR"`).
    """
    flags: set[str] = set()
    literal_strings: list[str] = []
    strings: list[str] = []
    file_list: list[str] = []
    i = 0
    while i < len(argv) and argv[i].startswith("/") and len(argv[i]) > 1:
        arg = argv[i]
        low = arg.lower()
        if low.startswith("/c:"):
            literal_strings.append(arg[3:])
        elif low.startswith("/g:"):
            source = arg[3:]
            data = _stdin() if source == "/" else _read(env, source)
            if data is None:
                _err(f"FINDSTR: Cannot open {source}")
                return 1
            strings += [text(line) for line in lines_of(data) if line]
        elif low.startswith("/f:"):
            source = arg[3:]
            data = _stdin() if source == "/" else _read(env, source)
            if data is None:
                _err(f"FINDSTR: Cannot open {source}")
                return 1
            file_list += [text(line).strip() for line in lines_of(data) if line.strip()]
        elif low.startswith(("/d:", "/a:")):
            if low.startswith("/d:"):
                _err("FINDSTR: /d is not supported by TUR's findstr; the folders were not searched")
        elif low in ("/off", "/offline"):
            pass
        elif low == "/?":
            _emit("Searches for strings in files: findstr [options] strings [file ...]")
            return 0
        elif re.fullmatch(r"/[belrsixvnmop]+", low):
            flags.update(low[1:])
        else:
            _err(f"FINDSTR: {arg} ignored")
        i += 1
    rest = argv[i:]
    if not literal_strings and not strings:
        if not rest:
            _err("FINDSTR: Bad command line")
            return 2
        strings = [s for s in rest[0].split(" ") if s]
        rest = rest[1:]
    files = rest + file_list

    regex_mode = "r" in flags or "l" not in flags
    patterns: list[tuple[bool, str]] = [(regex_mode, s) for s in strings]
    patterns += [("r" in flags, s) for s in literal_strings]
    case = re.I if "i" in flags else 0
    compiled = []
    for is_regex, s in patterns:
        body = findstr_regex(s) if is_regex else re.escape(s)
        if "x" in flags or ("b" in flags and "e" in flags):
            body = "^(?:" + body + ")$"
        elif "b" in flags:
            body = "^(?:" + body + ")"
        elif "e" in flags:
            body = "(?:" + body + ")$"
        try:
            compiled.append(re.compile(body, case))
        except re.error:
            compiled.append(re.compile(re.escape(s), case))

    def matches(line: str) -> bool:
        return any(c.search(line) for c in compiled) != ("v" in flags)

    printed = 0

    def scan(data: bytes, name: str | None) -> None:
        nonlocal printed
        if "p" in flags and re.search(rb"[\x00-\x08\x0e-\x19\x7f]", data):
            return
        starts = [0] + [m.end() for m in re.finditer(rb"\n", data)]
        prefix = f"{name}:" if name is not None else ""
        for number, line in enumerate(lines_of(data), 1):
            value = text(line)
            if matches(value):
                printed += 1
                if "m" in flags:
                    _emit(name if name is not None else "(standard input)")
                    return
                lead = prefix + (f"{number}:" if "n" in flags else "") + \
                    (f"{starts[number - 1]}:" if "o" in flags else "")
                _emit(lead + value)

    cwd = os.getcwd()
    if not files:
        scan(_stdin(), None)
        return 0 if printed else 1
    several = "s" in flags or len(files) > 1 or any(has_wildcard(split_win(f)[1]) for f in files)
    for typed in files:
        targets = _recursive(env, cwd, typed) if "s" in flags else expand(env, cwd, typed)
        if not targets:
            _err(f"FINDSTR: Cannot open {typed}")
            continue
        for name, path in targets:
            data = _read_path(path)
            if data is None:
                _err(f"FINDSTR: Cannot open {name}")
                continue
            scan(data, name if several else None)
    return 0 if printed else 1


def _read(env: WinEnv, typed: str) -> bytes | None:
    path = env.win_to_unix(typed, os.getcwd())
    return _read_path(path) if path else None


def _read_path(path: str) -> bytes | None:
    try:
        with open(path, "rb") as handle:
            return handle.read()
    except OSError:
        return None


def _recursive(env: WinEnv, cwd: str, typed: str) -> list[tuple[str, str]]:
    """/s: the files matching the name's last part, in its folder (the
    current one if none is given) and every folder below, named relative
    to the current folder as Windows shows them (docs\\guide.txt)."""
    folder_typed, leaf = split_win(typed)
    base = env.win_to_unix(folder_typed, cwd) if folder_typed else cwd
    if not base or not os.path.isdir(base):
        return []
    found = []
    for here, dirs, names in os.walk(base):
        dirs.sort(key=str.lower)
        rel = os.path.relpath(here, base)
        lead = folder_typed + ("" if rel == "." else rel.replace("/", "\\") + "\\")
        for name in sorted(names, key=str.lower):
            if win_match(leaf or "*", name):
                found.append((lead + name, os.path.join(here, name)))
    return found


# ---------------------------------------------------------------- sort ----

def sort(argv: list[str], env: WinEnv) -> int:
    """sort [/r] [/+n] [/m kb] [/l locale] [/rec chars] [file] [/t dir]
    [/o file] [/unique]

    Documented: comparisons start at the first character, or at character n
    with /+n, and lines with fewer than n characters collate before the
    others; /r reverses the order; /o writes the result to a file; /unique
    returns only unique results; without a file, standard input is sorted;
    sort "doesn't distinguish between uppercase and lowercase letters";
    /l C sorts by binary encoding (the only alternative to the default
    locale). /m, /rec and /t tune memory and temporary storage and change
    nothing in the result here.

    Approximation, not documented: the default locale's linguistic order is
    taken as case-insensitive code-point order (Python's casefold); for
    letters and digits that is the same order, punctuation may differ.
    Lines that compare equal keep their input order (inference).
    """
    reverse = unique = binary = False
    start = 1
    infile: str | None = None
    outfile: str | None = None
    i = 0
    while i < len(argv):
        arg = argv[i]
        low = arg.lower()
        if low == "/r":
            reverse = True
        elif low == "/unique":
            unique = True
        elif re.fullmatch(r"/\+\d+", low):
            start = max(1, int(low[2:]))
        elif low in ("/m", "/rec", "/t", "/l", "/o"):
            if i + 1 >= len(argv):
                _err("Invalid switch.")
                return 1
            value = argv[i + 1]
            if low == "/l":
                binary = value.upper() == "C"
            elif low == "/o":
                outfile = value
            i += 1
        elif low == "/?":
            _emit("Sorts input: sort [/r] [/+n] [/l locale] [file] [/o file] [/unique]")
            return 0
        elif low.startswith("/"):
            _err("Invalid switch.")
            return 1
        else:
            infile = arg
        i += 1
    cwd = os.getcwd()
    if infile is not None:
        path = env.win_to_unix(infile, cwd)
        data = _read_path(path) if path else None
        if data is None:
            _err("The system cannot find the file specified.")
            return 1
    else:
        data = _stdin()
    lines = [text(line) for line in lines_of(data)]

    def key(line: str):
        part = line[start - 1:] if len(line) >= start else None
        if part is None:
            return (0, "")
        return (1, part if binary else part.casefold())

    ordered = sorted(lines, key=key, reverse=reverse)
    if unique:
        kept, last = [], object()
        for line in ordered:
            k = key(line)
            if k != last:
                kept.append(line)
            last = k
        ordered = kept
    body = b"".join(raw(line) + b"\r\n" for line in ordered)
    if outfile is not None:
        target = env.win_to_unix(outfile, cwd)
        try:
            with open(target or outfile, "wb") as handle:
                handle.write(body)
        except OSError:
            _err("The system cannot find the path specified.")
            return 1
        return 0
    sys.stdout.buffer.write(body)
    return 0
