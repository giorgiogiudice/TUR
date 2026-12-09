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
//      inheritable, FILE_SHARE_READ|WRITE|DELETE). Its standard error is
//      turshim's own when that is a file or a character device (a console,
//      NUL), otherwise a second temporary file, copied to turshim's standard
//      error at the end (so it comes after all of standard output).
//   2. Asked with --turshim-trailer as its first argument, the helper
//      (winshell/tur-winshim) first takes a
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
// it is UNPROVEN until a CI run shows it.
//
// Known limit: standard input is passed through as it is. A Wine pipe as
// input (`echo x | tasklist`) reaches the helper as /dev/null, for the same
// reason as above.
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

static WCHAR self[1024];
static WCHAR helper[2048];
static WCHAR cmdline[32768];
static WCHAR out_path[MAX_PATH + TS_NAME_ROOM];
static WCHAR err_path[MAX_PATH + TS_NAME_ROOM];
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
    HANDLE wf, rf, ef = INVALID_HANDLE_VALUE, child_err;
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

    lstrcpyW(cmdline, L"\"");
    lstrcatW(cmdline, helper);
    lstrcatW(cmdline, L"\" ");
    // The request for the start marker, the lock and the trailer goes on the
    // command line: Wine starts a Linux program with the environment Wine
    // itself was started with, so a variable set here does not arrive (run
    // 48325848305: SetEnvironmentVariableW in the trace, "not asked" in the
    // helper).
    lstrcatW(cmdline, L"--turshim-trailer ");
    lstrcatW(cmdline, name);
    lstrcatW(cmdline, L" ");
    p = (WCHAR *)skip_argv0(GetCommandLineW());
    if (lstrlenW(cmdline) + lstrlenW(p) + 1 >= 32768) return 253;
    lstrcatW(cmdline, p);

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

    // Standard error: ours if Wine can hand it to a Linux program as it is.
    type = GetFileType(err);
    if (type == FILE_TYPE_DISK || type == FILE_TYPE_CHAR)
    {
        child_err = err;
        SetHandleInformation(err, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    }
    else
    {
        ef = create_temp(err_path, L".err");
        child_err = ef != INVALID_HANDLE_VALUE ? ef : err;
        if (ef == INVALID_HANDLE_VALUE) SetHandleInformation(err, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    }
    SetHandleInformation(in, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);

    ZeroMemory(&si, sizeof(si));
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = in;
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
        return 253;
    }
    // The helper has descriptors of its own now (Wine converted the handles
    // while starting it). A process handle, if there is one, is not used.
    CloseHandle(wf);
    if (ef != INVALID_HANDLE_VALUE) CloseHandle(ef);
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
    return (int)code;
}
