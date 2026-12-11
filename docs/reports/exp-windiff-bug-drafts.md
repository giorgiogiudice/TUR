<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# exp-windiff: bug report drafts for Wine

Drafts a person may file in Wine's bug tracker (bugs.winehq.org), one per
cause found by the windiff experiment
([exp-windiff-1.md](exp-windiff-1.md)). They describe what Windows and Wine
do and give a minimal test. **No patch is attached and none should be**:
Wine does not accept code a language model wrote (report, section 8.2),
and the fixes in TUR's queue (`tests/experiments/windiff/wine-patches`)
were written by one.

Before filing:

- Search the tracker for the function name first. This experiment could
  not search bugs.winehq.org directly (it answers automated requests with
  a bot check); it searched the wine-bugs mailing-list archive with the
  terms named in `triage.tsv`. A duplicate may exist.
- Run the minimal test yourself on the Windows and Wine versions you name.
  The values below are what the windiff check programs printed in run
  48367695435 (9 December 2026) and again in runs 48452232023,
  48585448430 and 48603116245 (10 December):
  Windows Server 2025 Datacenter 24H2, build 26100.33828 (GitHub's
  `windows-latest`, NTFS); Wine 11.23 as Fedora 45 ships it (with Staging's
  patches) and Wine master `9f8c4ae4` (`wine-11.22`), 64-bit, prefix on
  ext4, run as an ordinary user (not root).
- Where a draft says "confirmed by a conformance test", a test in Wine's
  own style (in TUR's patch queue, `tests/experiments/windiff/wine-patches`)
  failed on unpatched Wine master and passed on Windows Server 2025 in CI,
  in the run named. That test is part of a patch a language model wrote; do
  not attach it. The minimal test in the draft says the same thing in a
  few lines.
- Status after run 48603116245 (report section 23): unchanged from run
  48585448430. After run 48585448430 (report section 22): of the eight drafts,
  six are confirmed by a conformance test (1, 2, 3, 6, 7, 8); draft 4 for
  READONLY only, its HIDDEN half not yet seen; draft 5 not seen on its
  own. After run 48452232023 it was five (1, 2, 3, 6, 7) and draft 4 for
  READONLY.
- Say how the difference was found. Suggested wording, to keep in every
  report: *"Found by an automated differential test that runs the same
  small program on Windows and on Wine (the TUR project's windiff
  experiment). The test program below was written with the help of a
  language model; it only calls documented functions and prints their
  results. No patch is attached."*

The minimal tests below have **not been compiled or run** by this
experiment (nothing is built on the development machine; CI ran only the
windiff check programs and the queue's conformance tests). They restate
what those programs did, in a few lines. They are written for MinGW-w64 (`x86_64-w64-mingw32-gcc
test.c -o test.exe -municode` where `wmain` is used) and run in an empty
directory.

---

## 1. MoveFileW / MoveFileExW with a NULL new name and no flags delete the source file (N1)

Suggested component: kernelbase (kernel32).

**Windows**: `MoveFileW(L"a", NULL)` returns FALSE with
`ERROR_PATH_NOT_FOUND` (3); so does `MoveFileExW(L"a", NULL, 0)`. The file
is still there. `MoveFileExW`'s documentation gives a NULL new name a
meaning only together with `MOVEFILE_DELAY_UNTIL_REBOOT`.

**Wine** (11.23 and master): `MoveFileW(L"a", NULL)` returns TRUE and the
file is deleted; the following `MoveFileExW(L"a", NULL, 0)` then fails with
error 2 because the file is gone. Data loss where Windows only fails.

windiff checks: `fsbasic.rename.MoveFile-null-target` (Windows `e=3`, Wine
`ok`), `MoveFileEx-null-target-no-flags` (`e=3` / `e=2`),
`listing-after-null-target` (`a` / empty).

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    HANDLE h = CreateFileA("a.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    BOOL ret;

    CloseHandle(h);
    SetLastError(0xdeadbeef);
    ret = MoveFileW(L"a.txt", NULL);
    printf("MoveFileW(a.txt, NULL) = %d, error %lu, file %s\n", ret, GetLastError(),
           GetFileAttributesA("a.txt") != INVALID_FILE_ATTRIBUTES ? "kept" : "gone");
    DeleteFileA("a.txt");
    return 0;
}
```

Windows prints `= 0, error 3, file kept`; Wine prints `= 1, ..., file gone`.

Confirmed by a conformance test in runs 48367695435, 48452232023,
48585448430 and 48603116245.

---

## 2. SetEndOfFile works through a handle opened without FILE_WRITE_DATA (N3)

Suggested component: wineserver (or ntdll).

**Windows**: `SetEndOfFile` on a handle opened with `FILE_APPEND_DATA` only,
with `GENERIC_READ`, or with `DELETE` only fails with
`ERROR_ACCESS_DENIED` (5) and the file keeps its size.
`NtSetInformationFile`'s documentation: for `FileEndOfFileInformation`
"the caller must have opened the file with the FILE_WRITE_DATA flag set".

**Wine** (11.23 and master): through a `FILE_APPEND_DATA` handle the call
succeeds and truncates the file; through a `GENERIC_READ` handle it fails
with error 87 (`ERROR_INVALID_PARAMETER`); through a `DELETE`-only handle it
failed with error 6 in one test, and in a generated sequence of file
operations (sequence 9, step 35) the same call through a `DELETE`-only
handle succeeded.

windiff checks: `fsbasic.io.append-handle-SetEndOfFile` (Windows `e=5`,
Wine `ok`), `content-after-append`, `SetEndOfFile-read-handle` (`e=5` /
`e=87`), `fuzz.seq-9.steps-020`.

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    static const DWORD access[] = {FILE_APPEND_DATA, GENERIC_READ, DELETE};
    DWORD i, n;
    HANDLE h = CreateFileA("t.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);

    WriteFile(h, "0123456789", 10, &n, NULL);
    CloseHandle(h);
    for (i = 0; i < 3; i++)
    {
        WIN32_FILE_ATTRIBUTE_DATA data;
        BOOL ret;

        h = CreateFileA("t.txt", access[i], FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        NULL, OPEN_EXISTING, 0, NULL);
        SetFilePointer(h, 2, NULL, FILE_BEGIN);
        SetLastError(0xdeadbeef);
        ret = SetEndOfFile(h);
        printf("access %#lx: SetEndOfFile = %d, error %lu", access[i], ret, GetLastError());
        CloseHandle(h);
        GetFileAttributesExA("t.txt", GetFileExInfoStandard, &data);
        printf(", size %lu\n", data.nFileSizeLow);
    }
    DeleteFileA("t.txt");
    return 0;
}
```

Windows prints `SetEndOfFile = 0, error 5, size 10` three times.

Confirmed by a conformance test in runs 48367695435, 48452232023,
48585448430 and 48603116245.

---

## 3. CreateProcess does not start a program named with an unterminated quote (N11)

Suggested component: kernelbase (kernel32).

**Windows**: `CreateProcessW(NULL, L"\"C:\\path\\prog.exe", ...)`, a command
line that opens a quote and never closes it, starts `C:\path\prog.exe`: the
quoted name runs to the end of the line, as `CommandLineToArgvW` splits it.

**Wine** (11.23 and master): the call fails with `ERROR_FILE_NOT_FOUND`
(2): the name is searched for with the quote in it.

windiff checks: `proc.resolve.unterminated-quote.start` (Windows `started`,
Wine `e=2`), `proc.resolve.unterminated-quote.ran`.

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    WCHAR path[MAX_PATH], cmdline[MAX_PATH + 2];
    STARTUPINFOW si = {sizeof(si)};
    PROCESS_INFORMATION pi;
    BOOL ret;

    if (GetEnvironmentVariableA("QUOTE_CHILD", NULL, 0)) return 0;  /* the child */
    SetEnvironmentVariableA("QUOTE_CHILD", "1");
    GetModuleFileNameW(NULL, path, MAX_PATH);
    cmdline[0] = '"';
    lstrcpyW(cmdline + 1, path);  /* no closing quote */
    ret = CreateProcessW(NULL, cmdline, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi);
    printf("CreateProcessW(%ls) = %d, error %lu\n", cmdline, ret, ret ? 0 : GetLastError());
    if (ret) { WaitForSingleObject(pi.hProcess, 5000); CloseHandle(pi.hProcess); CloseHandle(pi.hThread); }
    return 0;
}
```

Windows prints `= 1`; Wine prints `= 0, error 2`.

Confirmed by a conformance test in runs 48367695435, 48452232023,
48585448430 and 48603116245.

---

## 4. SetFileTime clears FILE_ATTRIBUTE_READONLY (and HIDDEN, SYSTEM) (N8, first part)

Suggested component: ntdll.

**Windows**: a file is made read-only; its times are then set with
`SetFileTime` through a handle opened with `FILE_WRITE_ATTRIBUTES`; the
file is still read-only. ([MS-FSA] 2.1.5.15.2 changes the attributes only
"If InputBuffer.FileAttributes != 0".)

**Wine** (11.23 and master): `SetFileTime` sends `FileBasicInformation`
with `FileAttributes` 0, and `NtSetInformationFile` passes that 0 to
`fd_set_file_info()`, which gives the file write permission again
(clearing READONLY) and removes the extended attribute that holds HIDDEN
and SYSTEM. In the wine-8.0 sources the call was still guarded by `&&
info->FileAttributes`; in wine-9.0 it is not (two tags compared, not
bisected). `SetFileAttributesW` adds `FILE_ATTRIBUTE_NORMAL` "to make sure
it's not zero", which suggests the guard was meant to stay.

Confirmed for READONLY by a conformance test in runs 48452232023,
48585448430 and 48603116245: after `SetFileTime` the source had 0x20 on unpatched Wine
master (READONLY gone), and the test passed on Windows. HIDDEN and SYSTEM
being cleared the same way follows from the code, **not yet seen**: in
that test the file was read-only, and unpatched Wine had never stored
HIDDEN on it (draft 8); with TUR's patch, which fixes drafts 4, 5 and 8
together, the source kept both bits, which does not separate this half.
The test below uses a separate hidden file, which is not read-only, for
that half.

windiff check: `fsbasic.rename.CopyFile-copies-attributes` (Windows
`a=0x23`, Wine `a=0x20`; this and draft 8 together).

```c
#include <windows.h>
#include <stdio.h>

static void touch(const char *name, DWORD attrs)
{
    FILETIME ft = {0xc7512000, 0x01c08d95};  /* 2001-02-03 04:00 UTC */
    HANDLE h = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);

    CloseHandle(h);
    SetFileAttributesA(name, attrs);
    printf("%s before SetFileTime: %#lx\n", name, GetFileAttributesA(name));
    h = CreateFileA(name, FILE_WRITE_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    NULL, OPEN_EXISTING, 0, NULL);
    printf("SetFileTime = %d\n", SetFileTime(h, NULL, NULL, &ft));
    CloseHandle(h);
    printf("%s after SetFileTime: %#lx\n", name, GetFileAttributesA(name));
    SetFileAttributesA(name, FILE_ATTRIBUTE_NORMAL);
    DeleteFileA(name);
}

int main(void)
{
    touch("ro.txt", FILE_ATTRIBUTE_READONLY);
    touch("hid.txt", FILE_ATTRIBUTE_HIDDEN);
    return 0;
}
```

Expected on Windows: the READONLY bit (0x1) of `ro.txt` and the HIDDEN bit
(0x2) of `hid.txt` set before and after. On Wine: `ro.txt` 0x21 before and
0x20 after (measured in the conformance test); `hid.txt` 0x22 before and,
by the code, 0x20 after.

---

## 5. CopyFile gives the copy only FILE_ATTRIBUTE_READONLY of the source (N8, second part)

Suggested component: kernelbase (kernel32).

**Windows**: `CopyFileW` of a read-only hidden file makes a read-only
hidden copy (0x23 in the windiff runs). CopyFile's documentation: "File
attributes for the existing file are copied to the new file."

**Wine**: by Wine's source, `copy_file()` (`dlls/kernelbase/file.c`) ends
with `info.FileAttributes &= FILE_ATTRIBUTE_READONLY` before it sets the
copy's basic information, so HIDDEN and SYSTEM are dropped. **Still not
seen on its own.** Run 48452232023 showed why the windiff runs cannot tell
this apart: the source there was read-only and hidden, and Wine (run as an
ordinary user) never stores HIDDEN on a read-only file (draft 8), so there
was no HIDDEN to copy. The test below therefore copies a hidden file that
is **not** read-only. What Windows prints for it was not measured (the
windiff check copied a read-only hidden file); by the documentation it
keeps HIDDEN. Run it on both before filing; file it if Wine prints 0x20
for the copy and Windows 0x22. Runs 48585448430 and 48603116245 did not settle it either:
with TUR's patch, which changes this line and fixes drafts 4 and 8 at the
same time, the copy of a read-only hidden source was 0x23 as on Windows,
but no build had the other two fixes without this one.

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    HANDLE h = CreateFileA("s.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);

    CloseHandle(h);
    DeleteFileA("c.txt");
    SetFileAttributesA("s.txt", FILE_ATTRIBUTE_HIDDEN);
    printf("CopyFileA = %d\n", CopyFileA("s.txt", "c.txt", TRUE));
    printf("source %#lx, copy %#lx\n", GetFileAttributesA("s.txt"), GetFileAttributesA("c.txt"));
    SetFileAttributesA("s.txt", FILE_ATTRIBUTE_NORMAL);
    SetFileAttributesA("c.txt", FILE_ATTRIBUTE_NORMAL);
    DeleteFileA("s.txt");
    DeleteFileA("c.txt");
    return 0;
}
```

The other half of the windiff finding, that the copy keeps the source's
creation time where Windows gives it a new one, is not this function's
doing: on Linux Wine reports a file's last write time as its creation time
(`get_file_times()` in `dlls/ntdll/unix/file.c`), and a copy keeps the
write time on both systems. That belongs with bug 36958 ("Wine emulates
file creation time instead of fetching it from the underlying filesystem")
and should not be filed separately.

---

## 6. GetFinalPathNameByHandle returns the old name after the file was renamed through another handle (N4)

Suggested component: wineserver.

**Windows**: a file `a` is opened with `GENERIC_READ` and
`FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`; `MoveFileW(L"a",
L"c")` succeeds; `GetFinalPathNameByHandleW` on the first handle returns
`\\?\...\c`.

**Wine** (11.23 and master): it returns `\\?\...\a`, the name the file no
longer has. Only the handle that did the rename (`MoveFileW` opens its own)
learns the new name. Wine's own test suite already expects the new name in
the same situation for `NtQueryInformationFile(FileNameInformation)` and
marks it `todo_wine` (`dlls/ntdll/tests/file.c`,
`test_file_rename_information`, the query on `handle2`), and so does
`test_GetFinalPathNameByHandleW` in `dlls/kernel32/tests/file.c` (wine-11.23
L5806-5807: the final path of a handle after `MoveFileW` renamed its file,
both `todo_wine`). So this is known to Wine's developers by two tests; a
bug for it may or may not exist. Confirmed by a conformance test in runs
48452232023, 48585448430 and 48603116245 (it failed on unpatched Wine
master and passed on Windows; the two `todo_wine` checks of
`test_GetFinalPathNameByHandleW` passed once the fault was fixed). Those
two checks pass on Windows Server 2025 only when the temporary folder has
no 8.3 short name: they compare with a path built from `GetTempPathW`.
On GitHub's Windows runner, whose temporary folder is
`C:\Users\RUNNER~1\...`, they failed in runs 48367695435, 48452232023 and
48585448430, with or without the `todo_wine` (`GetFinalPathNameByHandleW`
returns the long form); in run 48603116245, with `TEMP` and `TMP` set to
`C:\windiff-tmp`, they passed (report sections 22.4, 23.2). If you cite
them, say so. The conformance test compares only the last path
component, and the minimal test below is read by its last component too. Applications that
follow a file across renames (editors, sync clients) get a stale path.

windiff check: `fsbasic.rename.name-of-open-handle-after-rename` (Windows
`\\?\<CWD>\c`, Wine `\\?\<CWD>\a`).

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    WCHAR path[MAX_PATH + 8];
    HANDLE h, f = CreateFileA("a.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    DWORD n;

    CloseHandle(f);
    DeleteFileA("c.txt");
    h = CreateFileA("a.txt", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    NULL, OPEN_EXISTING, 0, NULL);
    printf("MoveFileA = %d\n", MoveFileA("a.txt", "c.txt"));
    n = GetFinalPathNameByHandleW(h, path, MAX_PATH + 8, 0);
    printf("GetFinalPathNameByHandleW = %lu: %ls\n", n, n ? path : L"");
    CloseHandle(h);
    DeleteFileA("c.txt");
    return 0;
}
```

Windows prints a path ending in `\c.txt`; Wine one ending in `\a.txt`.

---

## 7. ExpandEnvironmentStrings: a variable right after a %name% that is not one is not expanded (N13)

Suggested component: ntdll.

**Windows**: with `WD_A=one` and no variable `WD_`, `NOPE` or the empty
name, `ExpandEnvironmentStringsW` gives (return value in brackets):

| Input | Windows | Wine |
|---|---|---|
| `%%WD_A%%` | `%one%` (6) | `%%WD_A%%` (9) |
| `%WD_%WD_A%%` | `%WD_one%` (9) | `%WD_%WD_A%%` (12) |
| `a%%b%%c` | `a%%b%%c` (8) | the same |
| `%%%` | `%%%` (4) | the same |
| `% WD_A %` | `% WD_A %` (9) | the same |
| `%WD_A%x%` | `onex%` (6) | the same |
| `%WD_NOPE%` | `%WD_NOPE%` (10) | the same |

So Windows, on a `%name%` that is not a variable, copies the `%` and the
name and goes on from the closing `%`, which can start the next variable.
Wine (`RtlExpandEnvironmentStrings`, `dlls/ntdll/env.c`) copies the whole
`%name%` including the closing `%` and goes on after it. A string such as
`100% sure %USERNAME%` would therefore not be expanded by Wine (an
inference from the rule and the code; not measured). Strings with a
literal `%` reach this function from `REG_EXPAND_SZ` registry values,
shortcuts and installers.

windiff checks: `proc.env.expand.double-percent-around`,
`proc.env.expand.nested`. Confirmed by a conformance test in runs
48452232023, 48585448430 and 48603116245 (the first two rows of the table: failed on unpatched Wine
master, passed on Windows; the other five rows passed on both).

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    static const WCHAR *in[] = {L"%%WD_A%%", L"%WD_%WD_A%%", L"a%%b%%c", L"%WD_A%x%"};
    WCHAR buf[64];
    DWORD i, n;

    SetEnvironmentVariableW(L"WD_A", L"one");
    for (i = 0; i < 4; i++)
    {
        n = ExpandEnvironmentStringsW(in[i], buf, 64);
        printf("%ls -> %ls (%lu)\n", in[i], buf, n);
    }
    return 0;
}
```

---

## 8. A read-only file cannot be made hidden or system (N8, third part)

Suggested component: ntdll.

**Windows**: `SetFileAttributesW(name, FILE_ATTRIBUTE_READONLY |
FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)` on a file gives it all
three (0x7 in the windiff runs); a file created with
`FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN` is both.

**Wine** (11.23 and master), run as an ordinary user: the same call gives
0x21: READONLY (and ARCHIVE, K4) but not HIDDEN or SYSTEM. On a directory,
where Wine ignores READONLY, the same call keeps HIDDEN and SYSTEM (0x16),
and on a file HIDDEN alone works (0x22). By Wine's source: HIDDEN and
SYSTEM are kept only in the user extended attribute `user.DOSATTRIB`;
`fd_set_file_info()` (`dlls/ntdll/unix/file.c`) first removes the write
permission for READONLY and then writes the attribute, and Linux allows a
user extended attribute to change only when the caller may write the file
(the xattr(7) manual page: "write permission is required to change" one),
so the write fails with `EACCES`, which is only logged as a warning.
`NtCreateFile()` has the same order for a file created read-only (the
server creates it with mode 0444, then the attribute is written). As root
the write succeeds, which may be why it has not been noticed.

windiff checks: `fsbasic.attrs.file.set-0x7` (Windows `a=0x7`, Wine
`a=0x21`), `fsbasic.attrs.file.set-0x7fffffff` (`a=0x1a3127` / `a=0x21`);
together with draft 4 it makes `fsbasic.rename.CopyFile-copies-attributes`
(`a=0x23` / `a=0x20`). Found in run 48452232023, when a fix for drafts 4
and 5 alone did not make that check match. Confirmed by a conformance test
in runs 48585448430 and 48603116245: right after
`SetFileAttributesA(READONLY | HIDDEN)` the file had 0x21 on unpatched
Wine master and both bits on Windows (and on Wine with TUR's patch). Both
runs also show the reverse case on
unpatched Wine, in a generated sequence of file operations: a hidden file
was given `SetFileAttributesW(name, FILE_ATTRIBUTE_READONLY)`, the call
succeeded, and the file was still hidden afterwards (0x3 without ARCHIVE;
sequence 12, set at step 286, read back at step 325 with only failed
operations and a hard link to it in between, after that sequence had already diverged
from Windows, so Windows' file there was another one; it printed 0x1).

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    HANDLE h = CreateFileA("f.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);

    CloseHandle(h);
    printf("SetFileAttributesA = %d\n",
           SetFileAttributesA("f.txt", FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM));
    printf("attributes %#lx\n", GetFileAttributesA("f.txt"));
    SetFileAttributesA("f.txt", FILE_ATTRIBUTE_NORMAL);
    DeleteFileA("f.txt");
    DeleteFileA("g.txt");
    h = CreateFileA("g.txt", GENERIC_WRITE, 0, NULL, CREATE_NEW,
                    FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN, NULL);
    CloseHandle(h);
    printf("created read-only hidden: %#lx\n", GetFileAttributesA("g.txt"));
    SetFileAttributesA("g.txt", FILE_ATTRIBUTE_NORMAL);
    DeleteFileA("g.txt");
    return 0;
}
```

Windows prints `attributes 0x7` (measured by the windiff check); for the
created file READONLY and HIDDEN are expected by the documentation, not
measured (Windows may add ARCHIVE). Wine, not as root, prints 0x21 for
both (the second by the code, not measured). Run it as an ordinary user.
