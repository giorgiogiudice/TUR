// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
//
// turshim.exe: a Windows command whose work is done by a Linux program.
//
// Copied under the name of a command (tracert.exe, winget.exe, ...) into a
// directory at the front of PATH inside the Windows environment, it starts
// the Linux helper named by TUR_WINSHIM with its own name and arguments, so
// that the command can be used from cmd.exe or PowerShell like any other:
// in a pipe, in a for loop, in a batch file.
//
// How the helper's output comes back. When Wine starts a Linux program it
// turns each standard handle into a Unix file descriptor; a handle with no
// Unix descriptor behind it becomes /dev/null. Wine's own pipes (CreatePipe,
// and the pipes cmd.exe makes for `a | b`) live in the wineserver and have
// none, which is why the helper's output went nowhere in runs 43557334087
// and 48304479446 (turshim-diag.log: fd1=/dev/null). A file has one. So:
//
//   1. The helper's standard output is a temporary file (CreateFileW,
//      inheritable, FILE_SHARE_READ|WRITE|DELETE).
//   1b. Its standard error: a second temporary file, whose Windows path
//      goes to the helper on the command line (--turshim-stderr=<UTF-16
//      code units in hexadecimal>); the helper (winshell/tur-winshim,
//      turshimargs.py) opens it and makes it descriptor 2 before anything
//      else, and turshim copies it to its own standard error handle when
//      the helper has ended, then deletes it. Passing the handle in
//      hStdError does nothing: Wine's fork_and_exec
//      (dlls/ntdll/unix/process.c, Wine 11.23) converts only hStdInput and
//      hStdOutput to Unix descriptors and leaves descriptor 2 as the Wine
//      process had it, which is why runs 48325848305 to 48379107269 showed
//      the helper writing to the harness's pipe (fd2=pipe:[...]) although
//      cmd.exe had made turshim's standard error NUL. Whatever cmd.exe made
//      of our standard error (NUL for 2>nul, a file for 2>err.txt, our
//      standard output for 2>&1, the console) receives the copy, so every
//      redirection works. The price: what the helper writes on standard
//      error comes after all of its standard output, and only when it ends
//      (and anything it writes after its trailer, such as the traceback of
//      an interrupt, may be lost).
//   1a. Its standard input, for the commands that read it (reads_input
//      below; shims.READS_STDIN on the Linux side): when turshim's own is
//      a pipe or a disk file (GetFileType), turshim reads it to its end
//      into a third temporary file and gives the helper that file, opened
//      afresh at its start. A Wine pipe has no Unix descriptor and would,
//      by the same mechanism, reach the helper as /dev/null (inferred;
//      measured for standard output only). Anything
//      else (a console, NUL, an unknown handle) is passed on as it is. The
//      limits: the filter starts only once its input has ended, so it
//      cannot follow input that never ends (`ping -t | find "x"`) and does
//      not interleave with its producer; interactive input from a console
//      is passed through, not spooled. Commands that do not read standard
//      input never wait for it.
//   2. Asked with --turshim-trailer (leading arguments, in any order:
//      --turshim-trailer, --turshim-stderr=, --turshim-cmdline=; parsed by
//      winshell/turshimargs.py), the helper (winshell/tur-winshim) takes a
//      POSIX lock on one byte of that file, at offset 2^40, which it holds
//      until it exits (the kernel drops it however the helper ends), then
//      writes the start marker \x1e TURSHIM-UP \x1e. At the end it appends
//      the trailer \x1e TURSHIM-RC=<n> \x1e (winshell/turwinshell.py,
//      shim_main).
//   3. turshim reads the file through a second handle of its own (its own
//      file position), forwards what arrives to its standard output, always
//      holding back the last 40 bytes (a trailer may be in them), and stops
//      at the trailer. Wine hands back no process handle for a Linux
//      program, so when nothing has arrived for 200 ms it asks whether the
//      helper still lives by trying to lock the same byte (LockFileEx,
//      fail immediately): granted means the helper is gone.
//
// The lock probe relies on Wine applying byte-range locks to the Unix file
// with fcntl(F_SETLK) (server/fd.c, set_unix_lock), so that the wineserver's
// attempt conflicts with the helper's lock. That is how Wine's source reads;
// run 48331062472 is consistent with it (the report, section 5, item 1)
// without proving it directly.
//
// The verbatim command line: Wine splits the command line it is given into
// argv for a Linux program by its own rules. turshim passes its own command
// line after its name a second time, as --turshim-cmdline=<UTF-16 code units
// in hexadecimal>, when that fits (TS_RAW_MAX characters), so that a command
// for which the exact characters matter (`find /c /v ""`) can split it the
// way a Windows program does (winshell/wincmdline.py).
//
// Everything goes on the command line because nothing else arrives: Wine
// starts a Linux program with Wine's own Unix environment, not the Windows
// environment block (so a variable set here is not seen), and with only
// standard input and output mapped (so the standard error handle is not).
//
// Built in CI with mingw-w64 (x86_64-w64-mingw32-gcc -O2 -Wall, no extra
// libraries: kernel32 and user32 only); a prototype, not shipped.

#include <windows.h>
#include <string.h>

#define TS_HOLD 40                 // bytes held back: the longest trailer is 23
#define TS_CHUNK 65536             // one read
#define TS_START_WAIT_MS 30000     // for the start marker
#define TS_IDLE_PROBE_MS 200       // no new data for this long: is the helper alive?
#define TS_MARK "\x1eTURSHIM-UP\x1e"
#define TS_MARK_LEN 12
#define TS_LOCK_HIGH 0x100         // the lock byte: offset 2^40 = 0x100 << 32
#define TS_NAME_ROOM 64            // "turshim-" + three 8-digit numbers + extension
#define TS_RAW_MAX 4096            // longest command line also passed verbatim (4 hex digits each)

static WCHAR self[1024];
static WCHAR helper[2048];
static WCHAR cmdline[32768];
static WCHAR out_path[MAX_PATH + TS_NAME_ROOM];
static WCHAR err_path[MAX_PATH + TS_NAME_ROOM];
static WCHAR in_path[MAX_PATH + TS_NAME_ROOM];

// The commands that read standard input; must match shims.READS_STDIN
// (test_wincli.py compares the two lists).
static const WCHAR *const reads_input[] = { L"find", L"findstr", L"sort", L"xcopy", NULL };
static char buf[TS_HOLD + TS_CHUNK];
static DWORD held;              // bytes in buf not yet forwarded
static int out_ok = 1;          // 0 once our standard output refuses data

static void say(const char *text)
{
    DWORD done;
    WriteFile(GetStdHandle(STD_ERROR_HANDLE), text, (DWORD)strlen(text), &done, NULL);
}

static const WCHAR *skip_argv0(const WCHAR *p)
{
    if (*p == L'"')
    {
        p++;
        while (*p && *p != L'"') p++;
        if (*p) p++;
    }
    else
    {
        while (*p && *p != L' ' && *p != L'\t') p++;
    }
    while (*p == L' ' || *p == L'\t') p++;
    return p;
}

// UTF-16 code units of `src`, four lower-case hexadecimal digits each, at
// `dst`; returns the end (terminated). turshimargs.decode_utf16_hex reads it.
static WCHAR *append_utf16_hex(WCHAR *dst, const WCHAR *src)
{
    static const WCHAR hex[] = L"0123456789abcdef";
    for (; *src; src++)
    {
        *dst++ = hex[(*src >> 12) & 15];
        *dst++ = hex[(*src >> 8) & 15];
        *dst++ = hex[(*src >> 4) & 15];
        *dst++ = hex[*src & 15];
    }
    *dst = 0;
    return dst;
}

static WCHAR *append_hex(WCHAR *dst, DWORD value)
{
    static const WCHAR digits[] = L"0123456789abcdef";
    int shift;
    for (shift = 28; shift >= 0; shift -= 4) *dst++ = digits[(value >> shift) & 15];
    *dst = 0;
    return dst;
}

// A new, unique temporary file: GetTempPathW + turshim-<pid>-<tick>-<n><ext>.
// Inheritable, readable and writable, shared for everything. INVALID_HANDLE_VALUE
// (and path[0] == 0) if none could be made.
static HANDLE create_temp(WCHAR *path, const WCHAR *ext)
{
    static DWORD counter;
    SECURITY_ATTRIBUTES sa;
    HANDLE h;
    DWORD n, error;
    WCHAR *end;
    int tries;

    sa.nLength = sizeof(sa);
    sa.lpSecurityDescriptor = NULL;
    sa.bInheritHandle = TRUE;
    for (tries = 0; tries < 100; tries++)
    {
        n = GetTempPathW(MAX_PATH + 1, path);
        if (!n || n > MAX_PATH) break;
        end = path + n;
        lstrcpyW(end, L"turshim-");
        end = append_hex(end + 8, GetCurrentProcessId());
        *end++ = L'-';
        end = append_hex(end, GetTickCount());
        *end++ = L'-';
        end = append_hex(end, counter++);
        lstrcpyW(end, ext);
        h = CreateFileW(path, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        &sa, CREATE_NEW, FILE_ATTRIBUTE_TEMPORARY, NULL);
        if (h != INVALID_HANDLE_VALUE) return h;
        error = GetLastError();
        if (error != ERROR_FILE_EXISTS && error != ERROR_ALREADY_EXISTS) break;
    }
    path[0] = 0;
    return INVALID_HANDLE_VALUE;
}

// A second, non-inheritable handle to a temporary file, with a file position
// of its own. GENERIC_WRITE too, though nothing is written through it: Wine
// turns an exclusive LockFileEx into an fcntl write lock, which needs a
// descriptor open for writing (Wine falls back to a read lock otherwise,
// which would conflict with the helper's lock as well; this avoids relying
// on the fallback).
static HANDLE open_reader(const WCHAR *path)
{
    return CreateFileW(path, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                       NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
}

static void forward(HANDLE out, const char *p, DWORD n)
{
    DWORD done;
    while (n && out_ok)
    {
        // A reader that went away (`... | more` ended): drop the rest, but
        // keep reading the file to its end, for the exit code.
        if (!WriteFile(out, p, n, &done, NULL) || !done)
        {
            out_ok = 0;
            break;
        }
        p += done;
        n -= done;
    }
}

// Forward everything but the last TS_HOLD bytes of buf.
static void forward_all_but_hold(HANDLE out)
{
    if (held <= TS_HOLD) return;
    forward(out, buf, held - TS_HOLD);
    memmove(buf, buf + held - TS_HOLD, TS_HOLD);
    held = TS_HOLD;
}

// The trailer: 0x1e "TURSHIM-RC=" 1 to 10 digits 0x1e, at the very end of
// buf[0..held). 1 with its offset and the code, or 0.
static int find_trailer(DWORD *at, DWORD *code)
{
    DWORD s, i, low, value;

    if (held < 14 || buf[held - 1] != 0x1e) return 0;
    low = held > TS_HOLD ? held - TS_HOLD : 0;
    for (s = held - 14 + 1; s-- > low;)
    {
        if (buf[s] != 0x1e || memcmp(buf + s + 1, "TURSHIM-RC=", 11)) continue;
        if (held - 1 - (s + 12) < 1 || held - 1 - (s + 12) > 10) return 0;
        value = 0;
        for (i = s + 12; i < held - 1; i++)
        {
            if (buf[i] < '0' || buf[i] > '9') return 0;
            value = value * 10 + (DWORD)(buf[i] - '0');
        }
        *at = s;
        *code = value;
        return 1;
    }
    return 0;
}

// Is the helper gone? It holds a lock on the byte at 2^40 for as long as it
// lives; if ours is granted, nobody holds it any more.
static int helper_gone(HANDLE file)
{
    OVERLAPPED ov;
    static int reported;

    ZeroMemory(&ov, sizeof(ov));
    ov.Offset = 0;
    ov.OffsetHigh = TS_LOCK_HIGH;
    if (LockFileEx(file, LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY, 0, 1, 0, &ov))
    {
        UnlockFileEx(file, 0, 1, 0, &ov);
        return 1;
    }
    // ERROR_LOCK_VIOLATION is the expected answer while the helper runs.
    // Anything else is reported once and also taken as "alive": the
    // harness's per-command timeout is the backstop.
    if (GetLastError() != ERROR_LOCK_VIOLATION && !reported)
    {
        reported = 1;
        say("turshim: cannot tell whether the TUR helper still runs (LockFileEx failed); waiting for its result\r\n");
    }
    return 0;
}

static int reads_stdin(const WCHAR *name)
{
    int i;
    for (i = 0; reads_input[i]; i++)
        if (!lstrcmpiW(name, reads_input[i])) return 1;
    return 0;
}

// Read `from` to its end into a new temporary file; an inheritable handle
// to that file, opened afresh at its start, or INVALID_HANDLE_VALUE (and
// in_path[0] == 0) if that could not be done. A pipe ends with
// ERROR_BROKEN_PIPE once every writer has closed it; a disk file with a
// read of 0 bytes.
static HANDLE spool_input(HANDLE from)
{
    SECURITY_ATTRIBUTES sa;
    HANDLE w, r;
    DWORD got, done, off;
    int ok = 1;

    w = create_temp(in_path, L".in");
    if (w == INVALID_HANDLE_VALUE) return INVALID_HANDLE_VALUE;
    for (;;)
    {
        if (!ReadFile(from, buf, TS_CHUNK, &got, NULL) || !got) break;
        for (off = 0; off < got; off += done)
        {
            if (!WriteFile(w, buf + off, got - off, &done, NULL) || !done)
            {
                ok = 0;
                break;
            }
        }
        if (!ok) break;
    }
    CloseHandle(w);
    if (!ok)
    {
        DeleteFileW(in_path);
        in_path[0] = 0;
        return INVALID_HANDLE_VALUE;
    }
    sa.nLength = sizeof(sa);
    sa.lpSecurityDescriptor = NULL;
    sa.bInheritHandle = TRUE;
    r = CreateFileW(in_path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, &sa,
                    OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (r == INVALID_HANDLE_VALUE)
    {
        DeleteFileW(in_path);
        in_path[0] = 0;
    }
    return r;
}

// Copy the standard-error file to our standard error.
static void copy_err(HANDLE err)
{
    HANDLE r = open_reader(err_path);
    DWORD got, done, off;

    if (r == INVALID_HANDLE_VALUE) return;
    for (;;)
    {
        if (!ReadFile(r, buf, TS_CHUNK, &got, NULL) || !got) break;
        for (off = 0; off < got; off += done)
        {
            if (!WriteFile(err, buf + off, got - off, &done, NULL) || !done) break;
        }
        if (off < got) break;
    }
    CloseHandle(r);
}

int main(void)
{
    STARTUPINFOW si;
    PROCESS_INFORMATION pi;
    HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE);
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE), err = GetStdHandle(STD_ERROR_HANDLE);
    HANDLE wf, rf, ef = INVALID_HANDLE_VALUE, sf = INVALID_HANDLE_VALUE, child_err, child_in;
    WCHAR *name, *dot, *p;
    DWORD got, code = 253, at, t0, last, now, type;
    int started = 0;

    if (!GetModuleFileNameW(NULL, self, 1024)) return 253;
    name = self;
    for (p = self; *p; p++) if (*p == L'\\' || *p == L'/') name = p + 1;
    dot = NULL;
    for (p = name; *p; p++) if (*p == L'.') dot = p;
    if (dot) *dot = 0;
    CharLowerW(name);

    got = GetEnvironmentVariableW(L"TUR_WINSHIM", helper, 2048);
    if (!got || got >= 2048)
    {
        say("turshim: TUR_WINSHIM is not set; this command is provided by TUR and needs its helper\r\n");
        return 253;
    }

    // Standard output: a temporary file, and our own reader of it.
    wf = create_temp(out_path, L".out");
    if (wf == INVALID_HANDLE_VALUE)
    {
        say("turshim: could not create a temporary file for the TUR helper's output\r\n");
        return 253;
    }
    rf = open_reader(out_path);
    if (rf == INVALID_HANDLE_VALUE)
    {
        say("turshim: could not open the TUR helper's output file\r\n");
        CloseHandle(wf);
        DeleteFileW(out_path);
        return 253;
    }
    // Standard error: always a temporary file whose path the helper gets on
    // its command line (see 1b. above). If none can be made, the helper's
    // standard error stays where Wine leaves it (the old behaviour).
    ef = create_temp(err_path, L".err");
    child_err = ef != INVALID_HANDLE_VALUE ? ef : err;
    if (ef == INVALID_HANDLE_VALUE) SetHandleInformation(err, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);

    lstrcpyW(cmdline, L"\"");
    lstrcatW(cmdline, helper);
    lstrcatW(cmdline, L"\" ");
    // The request for the start marker, the lock and the trailer goes on the
    // command line, not in a variable. Observed in run 48325848305: a
    // variable set here just before CreateProcessW (SetEnvironmentVariableW
    // in the +process trace) did not arrive in the helper ("not asked"):
    // Wine starts a Linux program with Wine's own Unix environment.
    lstrcatW(cmdline, L"--turshim-trailer ");
    if (err_path[0])
    {
        lstrcatW(cmdline, L"--turshim-stderr=");
        append_utf16_hex(cmdline + lstrlenW(cmdline), err_path);
        lstrcatW(cmdline, L" ");
    }
    p = (WCHAR *)skip_argv0(GetCommandLineW());
    if (lstrlenW(p) <= TS_RAW_MAX)
    {
        lstrcatW(cmdline, L"--turshim-cmdline=");
        append_utf16_hex(cmdline + lstrlenW(cmdline), p);
        lstrcatW(cmdline, L" ");
    }
    if (lstrlenW(cmdline) + lstrlenW(name) + 1 + lstrlenW(p) + 1 >= 32768)
    {
        say("turshim: the command line is too long for the TUR helper\r\n");
        CloseHandle(wf);
        CloseHandle(rf);
        DeleteFileW(out_path);
        if (ef != INVALID_HANDLE_VALUE)
        {
            CloseHandle(ef);
            DeleteFileW(err_path);
        }
        return 253;
    }
    lstrcatW(cmdline, name);
    lstrcatW(cmdline, L" ");
    lstrcatW(cmdline, p);

    // Standard input: spooled for a command that reads it (see 1a. above).
    child_in = in;
    if (reads_stdin(name))
    {
        type = GetFileType(in);
        if (type == FILE_TYPE_PIPE || type == FILE_TYPE_DISK)
        {
            sf = spool_input(in);
            if (sf != INVALID_HANDLE_VALUE) child_in = sf;
        }
    }
    if (child_in == in) SetHandleInformation(in, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);

    ZeroMemory(&si, sizeof(si));
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = child_in;
    si.hStdOutput = wf;
    si.hStdError = child_err;
    ZeroMemory(&pi, sizeof(pi));

    if (!CreateProcessW(helper, cmdline, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi))
    {
        say("turshim: could not start the TUR helper for this command\r\n");
        CloseHandle(wf);
        CloseHandle(rf);
        DeleteFileW(out_path);
        if (ef != INVALID_HANDLE_VALUE)
        {
            CloseHandle(ef);
            DeleteFileW(err_path);
        }
        if (sf != INVALID_HANDLE_VALUE)
        {
            CloseHandle(sf);
            DeleteFileW(in_path);
        }
        return 253;
    }
    // The helper has descriptors of its own now (Wine converted the handles
    // while starting it). A process handle, if there is one, is not used.
    CloseHandle(wf);
    if (ef != INVALID_HANDLE_VALUE) CloseHandle(ef);
    if (sf != INVALID_HANDLE_VALUE) CloseHandle(sf);
    if (pi.hThread) CloseHandle(pi.hThread);
    if (pi.hProcess) CloseHandle(pi.hProcess);

    t0 = last = GetTickCount();
    held = 0;
    for (;;)
    {
        got = 0;
        if (!ReadFile(rf, buf + held, TS_CHUNK, &got, NULL)) got = 0;
        if (got)
        {
            held += got;
            last = GetTickCount();
            if (!started)
            {
                // The start marker, at the very beginning of the file.
                if (held < TS_MARK_LEN && !memcmp(buf, TS_MARK, held)) continue;
                started = 1;
                if (held >= TS_MARK_LEN && !memcmp(buf, TS_MARK, TS_MARK_LEN))
                {
                    held -= TS_MARK_LEN;
                    memmove(buf, buf + TS_MARK_LEN, held);
                }
                // Otherwise something else wrote first: forwarded as output;
                // the lock probe decides when it ends.
            }
            if (find_trailer(&at, &code))
            {
                forward(out, buf, at);
                held = 0;
                break;
            }
            forward_all_but_hold(out);
            if (got < TS_CHUNK) Sleep(5);  // caught up with the writer
            continue;
        }
        now = GetTickCount();
        if (!started)
        {
            if (now - t0 >= TS_START_WAIT_MS)
            {
                say("turshim: the TUR helper did not start\r\n");
                break;
            }
            Sleep(15);
            continue;
        }
        if (now - last >= TS_IDLE_PROBE_MS && helper_gone(rf))
        {
            // Gone: whatever it wrote last, then its trailer if it wrote one.
            for (;;)
            {
                got = 0;
                if (!ReadFile(rf, buf + held, TS_CHUNK, &got, NULL) || !got) break;
                held += got;
                forward_all_but_hold(out);
            }
            if (find_trailer(&at, &code))
            {
                forward(out, buf, at);
            }
            else
            {
                forward(out, buf, held);
                say("turshim: the TUR helper ended without a result\r\n");
                code = 253;
            }
            held = 0;
            break;
        }
        Sleep(15);
    }

    CloseHandle(rf);
    if (err_path[0]) copy_err(err);
    DeleteFileW(out_path);
    if (err_path[0]) DeleteFileW(err_path);
    if (in_path[0]) DeleteFileW(in_path);
    return (int)code;
}
