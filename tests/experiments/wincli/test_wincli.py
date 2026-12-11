#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of the wincli experiment's pure-Python parts, written from
Microsoft's documentation (each test says which statement it checks), not
from the corpus. No Wine, no PowerShell, no network: run with

    python3 -m unittest tests/experiments/wincli/test_wincli.py

The TUR commands are run as the bridge runs them, through the Linux helper
(winshell/tur-winshim) with the start marker and trailer, in a throwaway
Windows-environment layout (a folder with drive_c).
"""

from __future__ import annotations

import base64
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE / "winshell")]

import corpus  # noqa: E402
import shims  # noqa: E402
import wincmdline  # noqa: E402
from textshims import findstr_regex  # noqa: E402

HELPER = str(HERE / "winshell" / "tur-winshim")


class Env:
    """A throwaway Windows environment layout with a current folder."""

    def __init__(self):
        self.root = pathlib.Path(tempfile.mkdtemp(prefix="wincli-test-"))
        self.cwd = self.root / "drive_c" / "work"
        self.cwd.mkdir(parents=True)

    def write(self, name: str, data: bytes) -> pathlib.Path:
        path = self.cwd / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def run(self, line: str, stdin: bytes = b"", raw: bool = True) -> tuple[int, bytes, bytes]:
        """`line` typed at cmd.exe, as turshim.exe hands it to the helper."""
        name, _, tail = line.partition(" ")
        argv = [sys.executable, "-I", HELPER, "--turshim-trailer"]
        if raw:
            argv.append("--turshim-cmdline=" + tail.encode("utf-16-be").hex())
        argv += [name] + wincmdline.parse_cmdline(tail)
        env = {**os.environ, "TUR_WINPREFIX": str(self.root), "WINEPREFIX": str(self.root)}
        env.pop("TURSHIM_DIAG", None)
        done = subprocess.run(argv, input=stdin, capture_output=True, cwd=self.cwd, env=env, timeout=60)
        out = done.stdout
        assert out.startswith(b"\x1eTURSHIM-UP\x1e"), out[:60]
        cut = out.rindex(b"\x1eTURSHIM-RC=")
        return int(out[cut + 12:-1]), out[12:cut], done.stderr

    def close(self):
        shutil.rmtree(self.root, ignore_errors=True)


def lines(data: bytes) -> list[str]:
    return [line for line in data.decode().split("\r\n")]


class Base(unittest.TestCase):
    def setUp(self):
        self.env = Env()

    def tearDown(self):
        self.env.close()


# ------------------------------------------------------- command lines ----

class CommandLine(unittest.TestCase):
    """learn.microsoft.com/cpp/cpp/main-function-command-line-args,
    "Parsing C++ command-line arguments", the table of results."""

    def test_documented_examples(self):
        self.assertEqual(wincmdline.parse_cmdline('"abc" d e'), ["abc", "d", "e"])
        self.assertEqual(wincmdline.parse_cmdline(r'a\\b d"e f"g h'), [r"a\\b", "de fg", "h"])
        self.assertEqual(wincmdline.parse_cmdline(r'a\\\"b c d'), [r'a\"b', "c", "d"])
        self.assertEqual(wincmdline.parse_cmdline(r'a\\\\"b c" d e'), [r"a\\b c", "d", "e"])
        self.assertEqual(wincmdline.parse_cmdline('a"b"" c d'), ['ab" c d'])

    def test_empty_quoted_argument(self):
        # "A string surrounded by double quote marks is interpreted as a
        # single argument": also when nothing is between them.
        self.assertEqual(wincmdline.parse_cmdline('/c /v ""'), ["/c", "/v", ""])

    def test_unclosed_quote(self):
        # "If the command line ends before a closing double quote mark is
        # found, then all the characters read so far are output as the last
        # argument."
        self.assertEqual(wincmdline.parse_cmdline('a "b c'), ["a", "b c"])


# ---------------------------------------------------------------- find ----

class Find(Base):
    """learn.microsoft.com/windows-server/administration/windows-commands/find"""

    TEXT = b"Pencil one\r\npencil sharpener\r\nink\r\n"

    def test_case_sensitive_by_default_and_i(self):
        self.env.write("p.txt", self.TEXT)
        code, out, _ = self.env.run('find "pencil" p.txt')
        self.assertEqual(code, 0)
        self.assertIn("pencil sharpener", lines(out))
        self.assertNotIn("Pencil one", lines(out))
        code, out, _ = self.env.run('find /i "pencil" p.txt')
        self.assertIn("Pencil one", lines(out))

    def test_file_name_preceded_by_ten_dashes(self):
        self.env.write("p.txt", self.TEXT)
        _, out, _ = self.env.run('find "ink" p.txt')
        self.assertTrue(any(line.startswith("---------- ") and line.lower().endswith("p.txt") for line in lines(out)))

    def test_v_c_n(self):
        self.env.write("p.txt", self.TEXT)
        _, out, _ = self.env.run('find /v "pencil" p.txt')
        self.assertEqual([l for l in lines(out) if l and not l.startswith("-")], ["Pencil one", "ink"])
        _, out, _ = self.env.run('find /c "pencil" p.txt')
        self.assertTrue(lines(out)[1].endswith(": 1"))
        _, out, _ = self.env.run('find /n "ink" p.txt')
        self.assertIn("[3]ink", lines(out))
        # "If you specify /c and /n in the same command line, find ignores /n."
        _, out, _ = self.env.run('find /c /n "pencil" p.txt')
        self.assertTrue(lines(out)[1].endswith(": 1"))

    def test_filter_on_standard_input(self):
        # "If you omit a file name, this command acts as a filter."
        code, out, _ = self.env.run('find "ink"', stdin=self.TEXT)
        self.assertEqual((code, lines(out)[0]), (0, "ink"))
        code, out, _ = self.env.run('find /c "ink"', stdin=self.TEXT)
        self.assertEqual(lines(out)[0], "1")

    def test_count_every_line(self):
        # The line-counting idiom: an empty string is in no line.
        code, out, _ = self.env.run('find /c /v ""', stdin=self.TEXT)
        self.assertEqual((code, lines(out)[0]), (0, "3"))

    def test_exit_codes(self):
        self.env.write("p.txt", self.TEXT)
        self.assertEqual(self.env.run('find "zzz" p.txt')[0], 1)
        self.assertEqual(self.env.run('find "ink" nosuch.txt')[0], 2)
        self.assertEqual(self.env.run('find /q "ink" p.txt')[0], 2)

    def test_wildcards_in_file_names(self):
        self.env.write("a.bat", b"PROMPT x\r\n")
        self.env.write("b.bat", b"nothing\r\n")
        _, out, _ = self.env.run('find /i "prompt" *.bat')
        headers = [l for l in lines(out) if l.startswith("----------")]
        self.assertEqual(len(headers), 2)

    def test_options_in_any_order(self):
        self.env.write("p.txt", self.TEXT)
        self.assertEqual(self.env.run('find "pencil" /i p.txt')[1], self.env.run('find /i "pencil" p.txt')[1])


# ------------------------------------------------------------- findstr ----

class Findstr(Base):
    """learn.microsoft.com/windows-server/administration/windows-commands/findstr"""

    def test_spaces_separate_strings_unless_c(self):
        # "Use spaces to separate multiple search strings unless the argument
        # is prefixed with /c." The page's example writes it unquoted
        # (findstr hello there x.y); by the syntax line, <strings> is one
        # argument and the rest are file names, so the strings are quoted
        # here (the example as typed searches "hello" in the files "there"
        # and "x.y").
        self.env.write("x.y", b"hello\r\nthere\r\nhello there\r\nnone\r\n")
        _, out, _ = self.env.run('findstr "hello there" x.y')
        self.assertEqual([l for l in lines(out) if l], ["hello", "there", "hello there"])
        _, out, _ = self.env.run('findstr /c:"hello there" x.y')
        self.assertEqual([l for l in lines(out) if l], ["hello there"])

    def test_regular_expressions_are_default_and_l_is_literal(self):
        self.env.write("x.y", b"b.*ing\r\nbring\r\n")
        _, out, _ = self.env.run('findstr "b.*ing" x.y')
        self.assertEqual([l for l in lines(out) if l], ["b.*ing", "bring"])
        _, out, _ = self.env.run('findstr /l "b.*ing" x.y')
        self.assertEqual([l for l in lines(out) if l], ["b.*ing"])

    def test_metacharacters(self):
        self.assertRegex("bring", findstr_regex("b.*ing"))
        self.assertNotRegex("abc", findstr_regex("^b"))
        self.assertRegex("x7", findstr_regex("x[0-9]"))
        self.assertNotRegex("x7", findstr_regex("x[^0-9]"))
        self.assertRegex("a.b", findstr_regex(r"a\.b"))
        self.assertNotRegex("axb", findstr_regex(r"a\.b"))
        self.assertRegex("my computer", findstr_regex(r"\<computer\>"))
        self.assertNotRegex("supercomputers", findstr_regex(r"\<computer\>"))
        self.assertRegex("a+b", findstr_regex("a+b"))  # + is not a meta-character

    def test_b_e_x_i_v_n(self):
        self.env.write("x.y", b"FOR i\r\n  for j\r\nend for\r\n")
        _, out, _ = self.env.run("findstr /b /i for x.y")
        self.assertEqual([l for l in lines(out) if l], ["FOR i"])
        _, out, _ = self.env.run("findstr /e for x.y")
        self.assertEqual([l for l in lines(out) if l], ["end for"])
        _, out, _ = self.env.run('findstr /x /c:"end for" x.y')
        self.assertEqual([l for l in lines(out) if l], ["end for"])
        _, out, _ = self.env.run("findstr /v /i for x.y")
        self.assertEqual([l for l in lines(out) if l], [])
        _, out, _ = self.env.run("findstr /n end x.y")
        self.assertEqual([l for l in lines(out) if l], ["3:end for"])

    def test_documented_example_b_n_r_c(self):
        # findstr /b /n /r /c:"^ *FOR" *.bas
        self.env.write("p.bas", b"  FOR x\r\nNEXT\r\nFOR y\r\n")
        _, out, _ = self.env.run('findstr /b /n /r /c:"^ *FOR" *.bas')
        self.assertEqual([l for l in lines(out) if l], ["p.bas:1:  FOR x", "p.bas:3:FOR y"])

    def test_s_and_m(self):
        self.env.write("a.txt", b"Windows\r\n")
        self.env.write("sub/b.txt", b"windows\r\n")
        self.env.write("sub/c.txt", b"linux\r\n")
        _, out, _ = self.env.run("findstr /s /i /m windows *.*")
        self.assertEqual(sorted(l for l in lines(out) if l), ["a.txt", "sub\\b.txt"])

    def test_standard_input_and_exit_codes(self):
        code, out, _ = self.env.run("findstr /i alpha", stdin=b"Alpha\nbeta\n")
        self.assertEqual((code, [l for l in lines(out) if l]), (0, ["Alpha"]))
        self.assertEqual(self.env.run("findstr zzz", stdin=b"Alpha\n")[0], 1)

    def test_g_strings_from_file(self):
        self.env.write("strings.txt", b"one\r\nthree\r\n")
        self.env.write("x.y", b"one\r\ntwo\r\nthree\r\n")
        _, out, _ = self.env.run("findstr /g:strings.txt x.y")
        self.assertEqual([l for l in lines(out) if l], ["one", "three"])


# ---------------------------------------------------------------- sort ----

class Sort(Base):
    """learn.microsoft.com/windows-server/administration/windows-commands/sort"""

    def test_case_insensitive(self):
        # "The sort command doesn't distinguish between uppercase and lowercase letters."
        _, out, _ = self.env.run("sort", stdin=b"banana\r\nApple\r\ncherry\r\napple pie\r\n")
        self.assertEqual([l for l in lines(out) if l], ["Apple", "apple pie", "banana", "cherry"])

    def test_reverse(self):
        _, out, _ = self.env.run("sort /r", stdin=b"b\r\nA\r\nc\r\n")
        self.assertEqual([l for l in lines(out) if l], ["c", "b", "A"])

    def test_plus_n_and_short_lines(self):
        # "/+3 indicates that each comparison should begin at the third
        # character ... Lines with fewer than N characters collate before
        # other lines."
        _, out, _ = self.env.run("sort /+3", stdin=b"zzb\r\naac\r\nx\r\nyya\r\n")
        self.assertEqual([l for l in lines(out) if l], ["x", "yya", "zzb", "aac"])

    def test_output_file_and_input_file(self):
        self.env.write("in.txt", b"b\r\na\r\n")
        code, out, _ = self.env.run("sort in.txt /o out.txt")
        self.assertEqual((code, out), (0, b""))
        self.assertEqual((self.env.cwd / "out.txt").read_bytes(), b"a\r\nb\r\n")

    def test_unique(self):
        _, out, _ = self.env.run("sort /unique", stdin=b"b\r\na\r\nb\r\n")
        self.assertEqual([l for l in lines(out) if l], ["a", "b"])

    def test_c_locale_is_binary(self):
        # "the only alternative to the default locale is the C locale ...
        # it sorts characters according to their binary encodings"
        _, out, _ = self.env.run("sort /l C", stdin=b"b\r\nB\r\na\r\n")
        self.assertEqual([l for l in lines(out) if l], ["B", "a", "b"])


# ------------------------------------------------------------ certutil ----

class Certutil(Base):
    """learn.microsoft.com/windows-server/administration/windows-commands/certutil
    (-hashfile InFile [HashAlgorithm], -encode, -decode, -f) and
    HRESULT_FROM_WIN32."""

    def test_hashfile(self):
        data = b"some data\r\n"
        self.env.write("f.bin", data)
        for algorithm, lib in (("MD5", "md5"), ("SHA256", "sha256"), ("SHA512", "sha512")):
            code, out, _ = self.env.run(f"certutil -hashfile f.bin {algorithm}")
            self.assertEqual(code, 0)
            self.assertIn(hashlib.new(lib, data).hexdigest(), lines(out))
        code, out, _ = self.env.run("certutil -hashfile f.bin")
        self.assertIn(hashlib.sha1(data).hexdigest(), lines(out))

    def test_missing_file_is_an_hresult(self):
        code, _, _ = self.env.run("certutil -hashfile nosuch.bin SHA256")
        self.assertEqual(code, 0x80070000 | 2)

    def test_encode_decode_and_force(self):
        data = bytes(range(256)) * 3
        self.env.write("in.bin", data)
        self.assertEqual(self.env.run("certutil -encode in.bin out.b64")[0], 0)
        text = (self.env.cwd / "out.b64").read_bytes().decode()
        body = [l for l in text.split("\r\n") if l and not l.startswith("-----")]
        self.assertTrue(all(len(l) <= 64 for l in body))
        self.assertEqual(base64.b64decode("".join(body)), data)
        self.assertEqual(self.env.run("certutil -decode out.b64 back.bin")[0], 0)
        self.assertEqual((self.env.cwd / "back.bin").read_bytes(), data)
        # Existing output without -f: ERROR_FILE_EXISTS (80); with -f it is overwritten.
        self.assertEqual(self.env.run("certutil -decode out.b64 back.bin")[0], 0x80070000 | 80)
        self.assertEqual(self.env.run("certutil -f -decode out.b64 back.bin")[0], 0)


# --------------------------------------------------------------- xcopy ----

class Xcopy(Base):
    """learn.microsoft.com/windows-server/administration/windows-commands/xcopy"""

    def tree(self):
        self.env.write("src/a.txt", b"a\r\n")
        self.env.write("src/deep/b.txt", b"b\r\n")
        (self.env.cwd / "src" / "empty").mkdir()

    def test_s_e_i_and_summary(self):
        self.tree()
        code, out, _ = self.env.run("xcopy src dst /s /i")
        self.assertEqual(code, 0)
        # The documented example output: "3 File(s) copied".
        self.assertEqual(lines(out)[-2], "2 File(s) copied")
        self.assertTrue((self.env.cwd / "dst" / "deep" / "b.txt").is_file())
        # /s: "Copies directories and subdirectories, unless they're empty."
        self.assertFalse((self.env.cwd / "dst" / "empty").exists())
        code, out, _ = self.env.run("xcopy src dst2 /s /e /i /q")
        self.assertTrue((self.env.cwd / "dst2" / "empty").is_dir())
        # /q: no file names, the summary stays.
        self.assertEqual([l for l in lines(out) if l], ["2 File(s) copied"])

    def test_exit_codes(self):
        self.tree()
        self.assertEqual(self.env.run("xcopy src\\*.zzz dst\\")[0], 1)  # no files found
        self.assertEqual(self.env.run("xcopy nosuch dst /i")[0], 4)     # invalid path

    def test_question_at_end_of_input_does_not_loop(self):
        self.env.write("one.txt", b"x\r\n")
        code, _, err = self.env.run("xcopy one.txt target", stdin=b"")
        self.assertEqual(code, 4)
        self.assertIn(b"tur-winshell: answer:", err)
        code, _, _ = self.env.run("xcopy one.txt target", stdin=b"D\r\n")
        self.assertEqual(code, 0)
        self.assertTrue((self.env.cwd / "target" / "one.txt").is_file())

    def test_read_only_removed_unless_k(self):
        path = self.env.write("ro/r.txt", b"r\r\n")
        path.chmod(0o444)
        self.env.run("xcopy ro out /i")
        self.assertTrue(os.stat(self.env.cwd / "out" / "r.txt").st_mode & 0o200)
        self.env.run("xcopy ro out2 /i /k")
        self.assertFalse(os.stat(self.env.cwd / "out2" / "r.txt").st_mode & 0o200)


# ------------------------------------------------------------ robocopy ----

class Robocopy(Base):
    """learn.microsoft.com/windows-server/administration/windows-commands/robocopy
    and "Return codes used by the Robocopy utility"."""

    def tree(self):
        self.env.write("src/a.txt", b"a\r\n")
        self.env.write("src/b.c", b"b\r\n")
        self.env.write("src/deep/c.txt", b"c\r\n")
        (self.env.cwd / "src" / "empty").mkdir()

    def test_copied_then_nothing_to_do(self):
        self.tree()
        self.assertEqual(self.env.run("robocopy src dst /e")[0], 1)   # all files copied
        self.assertEqual(self.env.run("robocopy src dst /e")[0], 0)   # files already there
        self.assertTrue((self.env.cwd / "dst" / "empty").is_dir())   # /e keeps empty folders

    def test_s_and_level_one(self):
        self.tree()
        self.env.run("robocopy src only1")
        self.assertFalse((self.env.cwd / "only1" / "deep").exists())  # no /s: one folder
        self.env.run("robocopy src s /s")
        self.assertTrue((self.env.cwd / "s" / "deep" / "c.txt").is_file())
        self.assertFalse((self.env.cwd / "s" / "empty").exists())    # /s excludes empty folders

    def test_file_filter_and_extras(self):
        self.tree()
        self.assertEqual(self.env.run("robocopy src dst *.c")[0], 1)
        self.assertEqual(sorted(os.listdir(self.env.cwd / "dst")), ["b.c"])
        self.env.write("dst/extra.c", b"x\r\n")
        # 2: extra files in the destination, nothing copied.
        self.assertEqual(self.env.run("robocopy src dst *.c")[0], 2)
        self.assertTrue((self.env.cwd / "dst" / "extra.c").exists())
        # /mir deletes them; the extra bit is still reported.
        self.assertEqual(self.env.run("robocopy src dst /mir")[0] & 3, 3)
        self.assertFalse((self.env.cwd / "dst" / "extra.c").exists())

    def test_mismatch_and_fatal(self):
        self.tree()
        (self.env.cwd / "dst" / "a.txt").mkdir(parents=True)
        self.assertEqual(self.env.run("robocopy src dst")[0] & 4, 4)
        self.assertGreaterEqual(self.env.run("robocopy nosuch dst")[0], 8)

    def test_l_lists_only(self):
        self.tree()
        self.env.run("robocopy src listed /l")
        self.assertFalse((self.env.cwd / "listed" / "a.txt").exists())


# ------------------------------------------ the bridge's standard error ----

import turshimargs  # noqa: E402


class TurshimArgs(unittest.TestCase):
    """winshell/turshimargs.py: the leading arguments turshim.c passes, and
    the path of its standard-error file as the helper sees it (report
    exp-wincli-1, section 5: Wine maps only standard input and output for a
    Linux program, so the path travels on the command line)."""

    ERR = r"C:\users\me\AppData\Local\Temp\turshim-0000002a-0001e240-00000001.err"

    def test_flags_in_any_order_and_the_rest_untouched(self):
        hexed = turshimargs.encode_utf16_hex(self.ERR)
        raw = turshimargs.encode_utf16_hex('/c /v ""')
        for argv in (["--turshim-trailer", "--turshim-stderr=" + hexed, "--turshim-cmdline=" + raw, "find", "/c"],
                     ["--turshim-cmdline=" + raw, "--turshim-trailer", "--turshim-stderr=" + hexed, "find", "/c"]):
            opts, rest = turshimargs.parse(argv)
            self.assertEqual(opts, {"trailer": True, "cmdline": '/c /v ""', "stderr": self.ERR})
            self.assertEqual(rest, ["find", "/c"])

    def test_only_leading_known_flags_each_once(self):
        # A command's own argument that looks like a flag stays the command's.
        opts, rest = turshimargs.parse(["--turshim-trailer", "echo", "--turshim-trailer"])
        self.assertEqual((opts["trailer"], rest), (True, ["echo", "--turshim-trailer"]))
        opts, rest = turshimargs.parse(["--turshim-trailer", "--turshim-trailer", "x"])
        self.assertEqual(rest, ["--turshim-trailer", "x"])
        opts, rest = turshimargs.parse(["--turshim-other=1", "x"])
        self.assertEqual((opts, rest), ({"trailer": False, "cmdline": None, "stderr": None},
                                        ["--turshim-other=1", "x"]))

    def test_malformed_values_are_consumed_and_ignored(self):
        opts, rest = turshimargs.parse(["--turshim-stderr=abc", "--turshim-cmdline=zz00", "getmac"])
        self.assertEqual((opts["stderr"], opts["cmdline"], rest), (None, None, ["getmac"]))
        opts, rest = turshimargs.parse(["--turshim-stderr=", "getmac"])
        self.assertEqual((opts["stderr"], rest), (None, ["getmac"]))

    def test_utf16_hex_round_trip(self):
        # turshim.c writes each UTF-16 code unit as four hexadecimal digits;
        # a profile folder may have spaces and letters outside ASCII, and a
        # character outside the BMP is two code units.
        for text in (self.ERR, r"C:\users\Zoë Ånström\AppData\Local\Temp\x.err", "a\U0001F600b", ""):
            self.assertEqual(turshimargs.decode_utf16_hex(turshimargs.encode_utf16_hex(text)), text)
        self.assertEqual(turshimargs.encode_utf16_hex("C:"), "0043003a")

    def test_path_from_the_folder_of_standard_output(self):
        out = "/opt/p/drive_c/users/me/AppData/Local/Temp/turshim-0000002a-0001e240-00000000.out"
        self.assertEqual(turshimargs.stderr_unix_path(self.ERR, out),
                         "/opt/p/drive_c/users/me/AppData/Local/Temp/turshim-0000002a-0001e240-00000001.err")

    def test_path_through_the_drive_letters_when_stdout_is_not_turshims(self):
        root = pathlib.Path(tempfile.mkdtemp(prefix="wincli-args-"))
        try:
            temp = root / "drive_c" / "users" / "me" / "AppData" / "Local" / "Temp"
            temp.mkdir(parents=True)
            # Windows ignores case: C:\Users finds drive_c/users.
            win = r"C:\Users\me\AppData\Local\Temp\turshim-0000002a-0001e240-00000001.err"
            self.assertEqual(turshimargs.stderr_unix_path(win, "/dev/pts/0", str(root)),
                             str(temp / "turshim-0000002a-0001e240-00000001.err"))
        finally:
            shutil.rmtree(root, ignore_errors=True)

    def test_only_turshims_own_err_file_is_accepted(self):
        out = "/t/turshim-0000002a-0001e240-00000000.out"
        for bad in (r"C:\windows\system32\config\SAM", r"C:\x\turshim-1-2-3.err",
                    r"C:\x\turshim-0000002a-0001e240-00000001.out", r"C:\x\..\turshim-0000002a-0001e240-0000000g.err"):
            self.assertIsNone(turshimargs.stderr_unix_path(bad, out), bad)

    def test_c_and_python_agree_on_flags_and_names(self):
        source = (HERE / "win32" / "turshim.c").read_text()
        for flag in (turshimargs.TRAILER + " ", turshimargs.STDERR, turshimargs.CMDLINE):
            self.assertIn(f'L"{flag}"', source)
        self.assertIn('lstrcpyW(end, L"turshim-")', source)
        self.assertIn('create_temp(err_path, L".err")', source)
        self.assertIn('create_temp(out_path, L".out")', source)
        # Eight hexadecimal digits per number (append_hex shifts 28..0).
        self.assertIn("for (shift = 28; shift >= 0; shift -= 4)", source)
        # The GetFileType branch for standard error is gone: always the file.
        self.assertNotIn("type = GetFileType(err)", source)


class BridgeStderr(unittest.TestCase):
    """The helper started the way Wine starts it (fork_and_exec): descriptor
    1 is turshim's .out file, descriptor 2 is NOT the .err file but whatever
    the Wine process had (here a pipe of the test, standing for the
    harness's), and the .err file's Windows path is on the command line.
    What reaches the test's pipe is what `2>nul` failed to stop in run
    48379107269; it must now be nothing."""

    def setUp(self):
        self.root = pathlib.Path(tempfile.mkdtemp(prefix="wincli-bridge-"))
        self.temp = self.root / "drive_c" / "users" / "me" / "Temp"
        self.temp.mkdir(parents=True)
        self.cwd = self.root / "drive_c" / "work"
        self.cwd.mkdir(parents=True)

    def tearDown(self):
        shutil.rmtree(self.root, ignore_errors=True)

    def start(self, args: list[str], ask: bool = True, out_name: str = "turshim-0000002a-0001e240-00000000.out"):
        out = self.temp / out_name
        err = self.temp / "turshim-0000002a-0001e240-00000001.err"
        out.write_bytes(b"")
        err.write_bytes(b"")  # turshim.c creates it (CREATE_NEW) before starting the helper
        win_err = r"C:\users\me\Temp" + "\\" + err.name
        argv = [sys.executable, "-I", HELPER, "--turshim-trailer"]
        if ask:
            argv.append("--turshim-stderr=" + turshimargs.encode_utf16_hex(win_err))
        argv += args
        env = {**os.environ, "TUR_WINPREFIX": str(self.root), "WINEPREFIX": str(self.root)}
        env.pop("TURSHIM_DIAG", None)
        with open(out, "r+b") as fd1:
            done = subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=fd1, stderr=subprocess.PIPE,
                                  cwd=self.cwd, env=env, timeout=60)
        data = out.read_bytes()
        self.assertTrue(data.startswith(b"\x1eTURSHIM-UP\x1e"), data[:40])
        cut = data.rindex(b"\x1eTURSHIM-RC=")
        return int(data[cut + 12:-1]), data[12:cut], err.read_bytes(), done.stderr

    def test_error_goes_to_the_file_not_to_the_inherited_descriptor(self):
        code, out, err_file, leaked = self.start(["taskkill", "/f", "/im", "nosuchproc_tur.exe"])
        self.assertEqual(code, 128)
        self.assertIn(b"nosuchproc_tur.exe", err_file)
        self.assertEqual(leaked, b"")

    def test_explanation_of_an_unknown_command_too(self):
        code, out, err_file, leaked = self.start(["gpupdate"])
        self.assertEqual((code, out, leaked), (9009, b"", b""))
        self.assertIn(b"tur-winshell: explain:", err_file)

    def test_output_stays_in_standard_output(self):
        code, out, err_file, leaked = self.start(["getmac"])
        self.assertEqual((code, err_file, leaked), (0, b"", b""))
        self.assertIn(b"Physical Address", out)

    def test_without_the_flag_nothing_changes(self):
        # An old turshim.exe, or no temporary file: standard error stays
        # where Wine left it (the behaviour of run 48379107269).
        code, out, err_file, leaked = self.start(["taskkill", "/f", "/im", "nosuchproc_tur.exe"], ask=False)
        self.assertEqual((code, err_file), (128, b""))
        self.assertIn(b"nosuchproc_tur.exe", leaked)

    def test_fallback_through_the_drive_letter(self):
        # Standard output that is not turshim's file: the Windows path is
        # translated through the Windows environment (drive_c).
        code, out, err_file, leaked = self.start(["taskkill", "/f", "/im", "nosuchproc_tur.exe"],
                                                 out_name="capture.txt")
        self.assertEqual((code, leaked), (128, b""))
        self.assertIn(b"nosuchproc_tur.exe", err_file)


# --------------------------------------------- the PowerShell module ----

class ModuleSource(unittest.TestCase):
    """compat/TurWinCompat, checked as text: PowerShell cannot run here (the
    CI job runs it, integration.py group `module`)."""

    DIR = HERE / "compat" / "TurWinCompat"

    def functions(self) -> dict[str, list[tuple[str, str]]]:
        """name -> [(file, body)], bodies up to the next top-level function."""
        found: dict[str, list[tuple[str, str]]] = {}
        for path in (self.DIR / "TurWinCompat.psm1", self.DIR / "TurWinView.ps1"):
            text = path.read_text()
            heads = list(re.finditer(r"^function ([A-Za-z]+-[A-Za-z]+)\b[^\n]*\n", text, re.M))
            for n, head in enumerate(heads):
                end = heads[n + 1].start() if n + 1 < len(heads) else len(text)
                found.setdefault(head.group(1), []).append((path.name, text[head.end():end]))
        return found

    def test_every_wrapper_forwards_help_and_is_in_the_table(self):
        view = (self.DIR / "TurWinView.ps1").read_text()
        table = dict(re.findall(r"'([A-Za-z]+-[A-Za-z]+)' = '(Microsoft\.PowerShell\.\w+)'",
                                view[view.index("$script:TurWraps = @{"):view.index("function Test-TurOnlyWrapped")]))
        wrappers: dict[str, str] = {}
        for name, defs in self.functions().items():
            for file, body in defs:
                match = re.search(r"(Microsoft\.PowerShell\.\w+)\\" + re.escape(name) + r"\b", body)
                if not match:
                    continue
                wrappers[name] = match.group(1)
                # about_Comment_Based_Help: the block at the start of the body.
                self.assertTrue(body.lstrip().startswith(
                    f"<#\n    .ForwardHelpTargetName {match.group(1)}\\{name}\n    .ForwardHelpCategory Cmdlet\n"),
                    f"{file}: {name}")
        self.assertEqual(wrappers, table)

    def test_windows_only_cmdlets_the_router_knows_are_answered_in_powershell(self):
        # A PowerShell line goes to PowerShell with the module, never to the
        # router's explanation table (turwinshell.KNOWN), so every cmdlet in
        # that table must be implemented or explained by the module itself:
        # run 48379107269 left Get-Volume and Get-WinEvent at a bare "not
        # recognized".
        import turwinshell
        psm1 = (self.DIR / "TurWinCompat.psm1").read_text()
        explained = set(re.findall(r"^\s+'([A-Za-z]+-[A-Za-z]+)'\s+= '", psm1, re.M))
        implemented = {name.lower() for name in self.functions()}
        for name in (k for k in turwinshell.KNOWN if re.fullmatch(r"[a-z]+-[a-z]+", k)):
            self.assertTrue(name in implemented or name in {e.lower() for e in explained}, name)
        for text in re.findall(r"^\s+'[A-Za-z]+-[A-Za-z]+'\s+= '([^\n]*)'$", psm1, re.M):
            self.assertNotIn("'", text)  # embedded in a single-quoted string (New-TurExplanation)

    def test_batch_hook_has_no_nested_closure_and_names_the_router(self):
        view = (self.DIR / "TurWinView.ps1").read_text()
        hook = view[view.index("$hook = @\""):view.index("PreCommandLookupAction = [scriptblock]::Create($hook)")]
        self.assertNotIn("GetNewClosure", hook)
        # The router's path is written into the command at build time ($quoted),
        # the file's at lookup time (`$file), both single-quoted.
        self.assertIn("& 'python3' '$quoted' --run-file '`$file' @args", hook)
        self.assertIn("$quoted = $winshell.Replace(\"'\", \"''\")", view)


# --------------------------------------------------- consistency checks ----

class Consistency(unittest.TestCase):
    def test_turshim_reads_input_matches_shims(self):
        source = (HERE / "win32" / "turshim.c").read_text()
        match = re.search(r"reads_input\[\]\s*=\s*\{([^}]*)\}", source)
        names = set(re.findall(r'L"(\w+)"', match.group(1)))
        self.assertEqual(names, set(shims.READS_STDIN))

    def test_fedora_run_installs_every_shim(self):
        source = (HERE / "fedora-run.sh").read_text()
        listed = set(re.search(r'^shim_names="([^"]*)"', source, re.M).group(1).split())
        self.assertEqual(listed, set(shims.SHIMS))

    def test_raw_and_stdin_names_are_shims(self):
        self.assertLessEqual(set(shims.READS_STDIN), set(shims.SHIMS))
        self.assertLessEqual(set(shims.RAW_ARGS), set(shims.SHIMS))

    def test_errorlevel_check_reads_it_on_a_later_line(self):
        # cmd.exe expands %...% when it reads a line (`set /?`): the old
        # one-line form tested cmd's parsing, not the bridge.
        source = (HERE / "integration.py").read_text()
        self.assertNotIn("call echo rc=%errorlevel%", source)
        self.assertIn("!errorlevel!", source)


# --------------------------------------------------------------- score ----

class Score(unittest.TestCase):
    """score.py reports the main corpus, held-out set 1, the main corpus and
    set 1 together, and held-out set 2, per group, with the registered
    criteria applied to each; the two held-out sets are never merged."""

    @staticmethod
    def textual(entries):
        return [e for e in entries if e["truth"] and all(c["k"] == "text" for c in e["cmp"])]

    def score(self, picked):
        """Truth and router shapes for `picked`: the router passes every
        other one. Returns the summary."""
        import shape
        root = pathlib.Path(tempfile.mkdtemp(prefix="wincli-score-"))
        self.addCleanup(shutil.rmtree, root, True)
        truth, router = {}, {}
        for n, entry in enumerate(picked):
            good = shape.compute(entry, {"exit": 0, "stdout": "same\n", "files": {}})
            truth[entry["id"]] = good
            router[entry["id"]] = good if n % 2 == 0 else shape.compute(
                entry, {"exit": 0, "stdout": "different\n", "files": {}})
        for path, data in ((root / "t" / "truth" / "shapes.json", truth),
                           (root / "c" / "router" / "shapes.json", router)):
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(data))
        subprocess.run([sys.executable, "-I", str(HERE / "score.py"), "--truth", str(root / "t"),
                        "--candidates", str(root / "c"), "--out", str(root / "o")],
                       check=True, capture_output=True)
        return (root / "o" / "summary.md").read_text()

    @staticmethod
    def router_all(summary, heading):
        """The router's "all it ran" row (PASS, scored) under a heading."""
        part = summary.split(heading + "\n", 1)[1].split("\n### ", 1)[0]
        row = re.search(r"^\| \(d\) tur-winshell \| \*\*all it ran\*\* \| (\d+) \|.* \| (\d+) \| [\d.]+ % \|$",
                        part, re.M)
        return (int(row.group(1)), int(row.group(2))) if row else None

    def test_three_sets_tables_and_verdicts(self):
        main = self.textual(e for e in corpus.CORPUS if not e["fresh"])[:6]
        set1 = self.textual(e for e in corpus.CORPUS if e["fresh"] is True)[:3]
        set2 = self.textual(e for e in corpus.CORPUS if e["fresh"] == 2)[:5]
        summary = self.score(main + set1 + set2)
        for heading in ("### Main corpus", "### Held-out set 1 (14 November; seen since)",
                        "### Main corpus and held-out set 1 together", "### Held-out set 2 (10 December; unseen)"):
            self.assertIn(heading + "\n", summary)
        # Each set counted on its own; set 2 is in no other table.
        self.assertEqual(self.router_all(summary, "### Main corpus"), (3, 6))
        self.assertEqual(self.router_all(summary, "### Held-out set 1 (14 November; seen since)"), (2, 3))
        self.assertEqual(self.router_all(summary, "### Main corpus and held-out set 1 together"), (5, 9))
        self.assertEqual(self.router_all(summary, "### Held-out set 2 (10 December; unseen)"), (2, 5))
        self.assertNotIn("### Held-out set\n", summary)
        verdicts = re.findall(r"^\| (main corpus|held-out set 1 \(14 November; seen since\)|"
                              r"main corpus and held-out set 1 together|held-out set 2 \(10 December; unseen\)) "
                              r"\| \*\*([A-Z ]+)\*\*", summary, re.M)
        self.assertEqual([v[0] for v in verdicts], ["main corpus", "held-out set 1 (14 November; seen since)",
                                                    "main corpus and held-out set 1 together",
                                                    "held-out set 2 (10 December; unseen)"])
        self.assertNotIn("NOT RUN", [v[1] for v in verdicts])
        # The verdict sentence under the table is the main corpus' alone.
        self.assertRegex(summary, r"Main corpus: tur-winshell passes 50\.0 % of what it ran")

    def test_older_artifacts_without_set_2(self):
        # A run from before 10 December: main corpus and set 1, nothing of set 2.
        main = self.textual(e for e in corpus.CORPUS if not e["fresh"])[:6]
        set1 = self.textual(e for e in corpus.CORPUS if e["fresh"] is True)[:3]
        summary = self.score(main + set1)
        self.assertEqual(self.router_all(summary, "### Main corpus and held-out set 1 together"), (5, 9))
        self.assertIn("Held-out set 2 (10 December; unseen): 60 commands (18 cmd, 16 tools, 26 PowerShell); "
                      "not run in this run", summary)
        part = summary.split("### Held-out set 2 (10 December; unseen)\n", 1)[1].split("\n### ", 1)[0]
        self.assertIn("Not run in this run", part)
        self.assertIsNone(self.router_all(summary, "### Held-out set 2 (10 December; unseen)"))
        self.assertRegex(summary, r"(?m)^\| held-out set 2 \(10 December; unseen\) \| \*\*NOT RUN\*\* \|")

    def test_main_corpus_only(self):
        # Without WINCLI_FRESH=1: both held-out sets are reported as not run.
        summary = self.score(self.textual(e for e in corpus.CORPUS if not e["fresh"])[:4])
        self.assertNotIn("### Main corpus and held-out set 1 together", summary)
        for label in ("held-out set 1 (14 November; seen since)", "held-out set 2 (10 December; unseen)"):
            self.assertRegex(summary, rf"(?m)^\| {re.escape(label)} \| \*\*NOT RUN\*\* \|")


class HeldOutSets(unittest.TestCase):
    """corpus.py: the main corpus, held-out set 1 (`fresh` True) and held-out
    set 2 (`fresh` 2, appended on 10 December 2026)."""

    def test_sizes_groups_and_ids(self):
        main = [e for e in corpus.CORPUS if not e["fresh"]]
        set1 = [e for e in corpus.CORPUS if e["fresh"] is True]
        set2 = [e for e in corpus.CORPUS if e["fresh"] == 2 and e["fresh"] is not True]
        self.assertEqual((len(main), len(set1), len(set2)), (416, 54, 60))
        self.assertEqual(len(main) + len(set1) + len(set2), len(corpus.CORPUS))
        groups = {g: sum(1 for e in set2 if e["group"] == g) for g in ("cmd", "tools", "ps")}
        self.assertEqual(groups, {"cmd": 18, "tools": 16, "ps": 26})
        ids = [e["id"] for e in corpus.CORPUS]
        self.assertEqual(len(ids), len(set(ids)))
        for e in set2:
            self.assertTrue(e["id"].startswith(e["group"] + ".g-"), e["id"])
            self.assertEqual(e["shell"], "ps" if e["group"] == "ps" else "cmd", e["id"])
        self.assertTrue(all(e["id"].split(".", 1)[1].startswith("f-") for e in set1))

    def test_appended_after_set_1(self):
        # Order in the file is the order of writing: main, set 1, set 2.
        kinds = [0 if not e["fresh"] else 1 if e["fresh"] is True else 2 for e in corpus.CORPUS]
        self.assertEqual(kinds, sorted(kinds))

    def test_run_py_includes_both_sets_only_with_wincli_fresh(self):
        # run.py drops entries whose `fresh` is true unless WINCLI_FRESH=1;
        # set 2's value 2 is true, so a fresh run includes it on the judges
        # and on every candidate, and any other run leaves it out.
        source = (HERE / "run.py").read_text()
        self.assertIn('if os.environ.get("WINCLI_FRESH") != "1":\n        entries = [e for e in entries '
                      'if not e["fresh"]]', source)
        set2 = [e for e in corpus.CORPUS if e["fresh"] == 2]
        self.assertTrue(set2 and all(e["fresh"] for e in set2))


class JudgesRule(unittest.TestCase):
    """shape.judges_problem and score.py --rule: a reference the two Windows
    judges disagree on is not judged; a check the other Windows does not
    pass although both agree about the result does not hold on Windows."""

    @staticmethod
    def entry(cmp=(), exact=False):
        return {"id": "cmd.x", "cmp": list(cmp), "exact": exact, "files": "skip"}

    def test_exit_class_disagreement_is_not_judged(self):
        import shape
        kind, why = shape.judges_problem(self.entry(), {"exit": 0, "files": None}, {"exit": 1, "files": None})
        self.assertEqual(kind, "not judged")

    def test_exit_only_check_with_different_codes_is_not_judged(self):
        # run 48379107269, tools.winget-install: 0x8A15002B against 1.
        import shape
        found = shape.judges_problem(self.entry(), {"exit": 2316632107, "files": None}, {"exit": 1, "files": None})
        self.assertEqual(found[0], "not judged")
        # With an output check, the same code difference is judged by the check.
        spec = corpus.text()
        ref = shape.compute(self.entry([spec]), {"exit": 2, "stdout": "x\n", "files": {}})
        other = shape.compute(self.entry([spec]), {"exit": 1, "stdout": "x\n", "files": {}})
        self.assertIsNone(shape.judges_problem(self.entry([spec]), ref, other))

    def test_program_missing_on_one_judge_only(self):
        import shape
        found = shape.judges_problem(self.entry(), {"exit": 1, "not_found": False, "files": None},
                                     {"exit": 1, "not_found": True, "files": None})
        self.assertEqual(found[0], "not judged")
        # Missing on both (a line that tests a missing command): judged.
        self.assertIsNone(shape.judges_problem(self.entry(), {"exit": 1, "not_found": True, "files": None},
                                               {"exit": 1, "not_found": True, "files": None}))
        self.assertTrue(shape.PROGRAM_MISSING.search(
            "'winget' is not recognized as an internal or external command,"))

    def test_machine_specific_text_does_not_hold(self):
        # run 48379107269, cmd.redir-2nul: the volume serial number.
        import shape
        spec = corpus.text()
        e = self.entry([spec])
        ref = shape.compute(e, {"exit": 0, "stdout": " Volume Serial Number is 4CDA-EECE\nfailed\n", "files": {}})
        other = shape.compute(e, {"exit": 0, "stdout": " Volume Serial Number is A0A9-C312\nfailed\n", "files": {}})
        self.assertEqual(shape.judges_problem(e, ref, other)[0], "invalid")
        self.assertIsNone(shape.judges_problem(e, ref, ref))

    def test_no_other_judge_changes_nothing(self):
        import shape
        self.assertIsNone(shape.judges_problem(self.entry(), {"exit": 0}, None))
        self.assertIsNone(shape.judges_problem(self.entry(), {"exit": 0}, {"notrun": "not run"}))

    def test_score_excludes_and_lists_them_and_reports_both_rules(self):
        import shape
        root = pathlib.Path(tempfile.mkdtemp(prefix="wincli-rule-"))
        try:
            main = [e for e in corpus.CORPUS if not e["fresh"] and e["truth"]
                    and all(c["k"] == "text" for c in e["cmp"]) and e["cmp"]][:4]
            truth, other, router, wine = {}, {}, {}, {}
            for n, entry in enumerate(main):
                good = shape.compute(entry, {"exit": 0, "stdout": "same\n", "files": {}})
                truth[entry["id"]] = good
                router[entry["id"]] = good
                wine[entry["id"]] = good
                other[entry["id"]] = good
            # 0: the other judge fails where the judge succeeded (not judged);
            # 1: the other judge prints machine-specific text (invalid).
            other[main[0]["id"]] = shape.compute(main[0], {"exit": 1, "stdout": "same\n", "files": {}})
            other[main[1]["id"]] = shape.compute(main[1], {"exit": 0, "stdout": "serial 1234\n", "files": {}})
            router[main[2]["id"]] = shape.compute(main[2], {"exit": 0, "stdout": "different\n", "files": {}})
            for path, data in ((root / "t" / "truth" / "shapes.json", truth),
                               (root / "o" / "truth" / "shapes.json", other),
                               (root / "c" / "router" / "shapes.json", router),
                               (root / "c" / "wine-cmd" / "shapes.json", wine)):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps(data))
            outputs = {}
            for rule in ("two-judges", "judge-only"):
                subprocess.run([sys.executable, "-I", str(HERE / "score.py"), "--truth", str(root / "t"),
                                "--truth-other", str(root / "o"), "--candidates", str(root / "c"),
                                "--out", str(root / rule), "--rule", rule], check=True, capture_output=True)
                outputs[rule] = json.loads((root / rule / "results.json").read_text())
                summary = (root / rule / "summary.md").read_text()
                self.assertIn("Both rules on the main corpus", summary)
            new, old = outputs["two-judges"], outputs["judge-only"]
            self.assertEqual(new[main[0]["id"]]["verdicts"]["router"]["verdict"], "NOT JUDGED")
            self.assertEqual(new[main[1]["id"]]["verdicts"]["router"]["verdict"], "INVALID")
            self.assertEqual(new[main[2]["id"]]["verdicts"]["router"]["verdict"], "PARTIAL")
            self.assertNotIn("oracle", new[main[0]["id"]]["verdicts"])
            self.assertEqual(old[main[0]["id"]]["verdicts"]["router"]["verdict"], "PASS")
            self.assertEqual(old[main[1]["id"]]["verdicts"]["router"]["verdict"], "PASS")
            summary = (root / "two-judges" / "summary.md").read_text()
            self.assertIn("### References the two Windows judges disagree on (not judged, not counted)", summary)
            listed = summary.split("### References the two Windows judges disagree on")[1]
            self.assertIn(f"`{main[0]['id']}`", listed)
            # Excluded from numerator and denominator: two counted (main[2]
            # partial, main[3] pass), against 3 of 4 under judge-only.
            self.assertRegex(summary, r"\| \(d\) tur-winshell \| 1 of 2 \(50\.0 %\) \| 3 of 4 \(75\.0 %\) \|")
        finally:
            shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
