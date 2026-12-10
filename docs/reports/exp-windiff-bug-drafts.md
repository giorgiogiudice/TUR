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
  48367695435 (9 December 2026): Windows Server 2025 Datacenter 24H2, build
  26100.33828 (GitHub's `windows-latest`, NTFS); Wine 11.23 as Fedora 45
  ships it (with Staging's patches) and Wine master `9f8c4ae4`
  (`wine-11.22`), 64-bit, prefix on ext4.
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

---

## 4. SetFileTime clears FILE_ATTRIBUTE_READONLY and FILE_ATTRIBUTE_HIDDEN (N8, first half)

Suggested component: ntdll.

**Windows**: a file is given `FILE_ATTRIBUTE_READONLY |
FILE_ATTRIBUTE_HIDDEN`; its times are then set with `SetFileTime` through a
handle opened with `FILE_WRITE_ATTRIBUTES`; a copy made afterwards with
`CopyFileW` has attributes 0x23 (both, plus ARCHIVE), so the source kept
them. ([MS-FSA] 2.1.5.15.2 changes the attributes only "If
InputBuffer.FileAttributes != 0".) The source's own attributes after
`SetFileTime` were not printed by the check program; the test below prints
them.

**Wine** (11.23 and master): the copy has 0x20. By Wine's source,
`SetFileTime` sends `FileBasicInformation` with `FileAttributes` 0, and
`NtSetInformationFile` passes that 0 to `fd_set_file_info()`, which gives
the file write permission again (clearing READONLY) and removes the
extended attribute that holds HIDDEN and SYSTEM. In the wine-8.0 sources
the call was still guarded by `&& info->FileAttributes`; in wine-9.0 it is
not (two tags compared, not bisected). `SetFileAttributesW` adds
`FILE_ATTRIBUTE_NORMAL` "to make sure it's not zero", which suggests the
guard was meant to stay.

windiff check: `fsbasic.rename.CopyFile-copies-attributes` (Windows
`a=0x23`, Wine `a=0x20`).

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    HANDLE h = CreateFileA("s.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    FILETIME ft = {0xc7512000, 0x01c08d95};  /* 2001-02-03 04:00 UTC */

    CloseHandle(h);
    SetFileAttributesA("s.txt", FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN);
    printf("before SetFileTime: %#lx\n", GetFileAttributesA("s.txt"));
    h = CreateFileA("s.txt", FILE_WRITE_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    NULL, OPEN_EXISTING, 0, NULL);
    printf("SetFileTime = %d\n", SetFileTime(h, NULL, NULL, &ft));
    CloseHandle(h);
    printf("after SetFileTime: %#lx\n", GetFileAttributesA("s.txt"));
    SetFileAttributesA("s.txt", FILE_ATTRIBUTE_NORMAL);
    DeleteFileA("s.txt");
    return 0;
}
```

Expected on Windows: the READONLY and HIDDEN bits (0x3) are set before
and after. Expected on Wine by its source: 0x23 before, 0x20 after.

---

## 5. CopyFile gives the copy only FILE_ATTRIBUTE_READONLY of the source (N8, second half)

Suggested component: kernelbase (kernel32).

**Windows**: `CopyFileW` of a read-only hidden file makes a read-only
hidden copy (0x23 in the windiff run). CopyFile's documentation: "File
attributes for the existing file are copied to the new file."

**Wine**: by Wine's source, `copy_file()` (`dlls/kernelbase/file.c`) ends
with `info.FileAttributes &= FILE_ATTRIBUTE_READONLY` before it sets the
copy's basic information, so HIDDEN and SYSTEM are dropped. **Not yet seen
on its own**: in the windiff run the source had already lost HIDDEN (draft
4), so the run cannot tell the two apart. Run the test below on Wine before
filing; if it prints 0x21 for the copy, file it.

```c
#include <windows.h>
#include <stdio.h>

int main(void)
{
    HANDLE h = CreateFileA("s.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);

    CloseHandle(h);
    DeleteFileA("c.txt");
    SetFileAttributesA("s.txt", FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN);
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
`test_file_rename_information`, the query on `handle2`), so this is known
to Wine's developers; a bug for it may or may not exist. Applications that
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
`proc.env.expand.nested`.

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
