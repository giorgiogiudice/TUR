<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# exp-windiff-1 — a machine that closes Windows-compatibility gaps by itself (experiment)

> **Status: first comparison done and triaged; the fix loop is prepared
> (three patches, section 16) but not measured.**
> Pull request 124, branch `exp/windiff`. Run 48320467667 (9 December 2026,
> started by hand, scope "reduced") ran the build, the Windows oracle
> (Windows Server 2025, about 1 minute), Fedora 45's Wine 11.23 Staging
> (6 minutes), the harvest (3 minutes) and the report: about 11
> runner-minutes in all. Windows reported 3,666 checks, Wine 3,405; 738
> checks differ. The triage (section 5) puts them into 50 causes: 11 new, 12
> known to Wine, 20 irrelevant, 5 made by the test set-up, 2 undecided. The
> kill criterion is **not met** as triaged (11 new causes in 45 findings
> about Wine), with the sensitivity stated in section 5.3. Not run: Wine
> master, the fix queue, the conformance tests on Windows. The report job's
> Compare step ended with exit code 1 although it had written the report; that
> was a harness defect and is fixed (section 4.4). The earlier run 43540505208
> (14 November) failed in the Windows checkout; its account is kept in
> section 4.5.

```text
TUR DEVELOPMENT REPORT

Task ID:          exp-windiff-1 (time-boxed research spike `windiff`)
Subsystem:        Windows compatibility (Wine); no TUR service is changed
Build ID:         not applicable: this task builds no image
Source revision:  exp/windiff (pull request 124); the commit a number comes
                  from is named next to it

SUMMARY
- What changed: an experiment, not a feature. Check programs in C, built
  once with mingw-w64, print what the documented Windows API did; a runner
  runs the same binaries on GitHub's Windows machine, under Fedora 45's
  Wine and under Wine master built in CI; a differ classes every check
  (same, different, crash, missing export, timeout); a fix queue of Wine
  patches is applied to master and measured again; a harvest job records
  what TUR's real applications hit in Wine.
- Why: to find out whether closing Wine's gaps can be a continuous,
  automated loop rather than something a person does by hand
  (windows-drivers-2 did it by hand for one area).

FILES
- Added: tests/experiments/windiff/** (checks/*.c, wd.h, build.sh; run.py,
  diff.py, harvest.py, winetest_report.py, test_windiff.py; ci/*.sh;
  triage.tsv; wine-patches/ under LGPL-2.1-or-later, with three patches
  since section 16), .github/workflows/exp-windiff.yml,
  docs/reports/exp-windiff-1.md
- Modified: none
- Removed: none

BUILD
- Command: tests/experiments/windiff/checks/build.sh (mingw-w64) and
  ci/wine-build.sh (Wine master), in Fedora 45 containers in CI only;
  nothing was built on a development machine
- Result: run 48320467667: the build job passed; its artifact
  (windiff-bin, build log and toolchain) was not downloaded for this report.
  Run 43540505208: build passed (22 s), Wine build tree passed (16 min)
- Warnings: not read

TESTS
- Unit tests: diff.py on hand-made results and harvest.py's parser of
  Wine's .spec files against a checkout of Wine master, on the development
  machine (Python only, nothing compiled); diff.py re-run on run
  48320467667's results with the new triage.tsv (section 5.4); the Compare
  step's shell run locally with -e -o pipefail on those results, before and
  after the fix (section 4.4)
- Integration tests: workflow exp-windiff, run 48320467667 (scope
  "reduced"): build, windows, wine-fedora and harvest produced results;
  report produced its artifact but the Compare step exited 1 (fixed);
  wine-tree, wine-master and winetests-windows were skipped by the scope
- Boot tests: NOT RUN (nothing here can affect boot)
- Hardware tests: NOT RUN (not applicable)
- Performance tests: NOT RUN

DIAGNOSTICS
- Log paths: artifacts of workflow exp-windiff: windiff-bin (build.log),
  windiff-windows, windiff-wine-fedora, windiff-wine-master (results-*.json,
  per-group standard error, Wine's fixme lines), windiff-harvest,
  windiff-report (summary.md, differences.md, diff.json)
- Diagnostic bundle path: not applicable
- Relevant error IDs: none

RECOVERY
- Rollback procedure: delete tests/experiments/windiff, the workflow and
  this report; nothing else refers to them
- Recovery tested: not applicable

KNOWN LIMITATIONS
- See section 11.

NEXT SAFE ACTION
- One run with scope "full" and queue "all" (section 16.4): it measures the
  harness fixes of section 16.2 and the fix loop of section 16.1 at once;
  then the triage of what the fixes let run (section 16.3).
- The owner's decision in section 8.3: Wine does not take code a language
  model wrote, which changes what "every fix goes upstream" can mean.
```

## The answer

**The finding half works; the fixing half is not measured yet.** One run
compared Windows Server 2025 with Fedora 45's Wine 11.23 Staging on 3,427
checks. 738 differ. After triage, 11 of the 45 causes that are about Wine
are new and relevant, 12 are already recorded by Wine (a `todo_wine` or
`broken()` in its tests, or a bug), 20 are real but irrelevant, 2 are
undecided; 5 more causes (376 checks, half of all differences) were made by
the test set-up. The registered kill criterion (fewer than one new, relevant
cause in ten) is not met: 11 in 45, and it would fire only if a stricter
reading of "new" and a finer cut of the irrelevant causes were applied
together (section 5.3). The best new causes are file-system semantics that
data-handling applications meet: byte-range locks that do not stop reads and
writes, `MoveFile` with no target deleting the file, `SetEndOfFile` through a
handle without write access truncating it, a stale name after a rename
(section 5). The fix loop could not be measured: the queue is empty and Wine
master did not run. What else can be said:

- The engine exists and is small: about 4,200 lines of C in seven programs and a header,
  800 lines of Python and 420 lines of shell. It reported 3,666 observations
  on Windows in 39 groups.
- Half the differences (376) come from the test set-up, and 344 of them
  from two harness defects that are cheap to remove: the console program is called `con.exe`, which Wine (by the pre-Windows-11
  rule) treats as the CON device, so none of the 284 console checks ran; one
  crash in a process group hid 60 checks (section 4.2).
- **Wine's maintainers do not accept code written by a language model**
  (section 8.2: the maintainer's own words on the mailing list in April
  2026, repeated by reviewers in May 2026). The loop this spike was asked to
  test ends with "queue for upstream". For fixes written by P@x or any other
  model that step is closed today. What stays open is narrower and still
  useful: the *finding* (a black-box observation of Windows, a minimal test
  program, a bug report) can go upstream, and a person can write the fix.
  Section 8.3 puts the decision to the owner.
- The harvest idea in the task (read `fixme:` lines from the Windows
  runtime's CI runs) does not work as stated: `tur-runtime` runs every
  application with `WINEDEBUG=fixme-all`, so the applications' logs in runs
  43435958928 and 43458998606 hold no `fixme:` line from an application at
  all (all 218 are from the driver experiment and from prefix creation).
  The spike therefore runs the five applications itself with Wine's default
  diagnostics and reads their import tables (section 3).

## 1. Hypothesis and kill criterion

Stated before anything was measured (commit `81fe016`, before the first
run).

**Hypothesis.** A differential engine works: (1) generate many small test
programs for an API area, (2) run the same .exe on real Windows and on Wine,
(3) diff the observable behaviour, (4) write a fix to Wine, (5) verify on
both, (6) queue for upstream. It finds real, previously unrecorded
differences and fixes a useful share of them at low cost per fix.

**Kill criterion.** If nearly everything the engine finds is already
recorded in Wine's own test suite as a known difference (`todo_wine`) or is
irrelevant to real applications, generic generation is not worth it; then
only the application-driven version remains (differences a real application
in TUR's catalogue actually hits).

**What counts.** A *check* is one observation with a stable name. A
*difference* is a check whose value under Wine is not the value on Windows.
Several differences often have one *cause*; findings are counted in causes,
and the tables give both. A cause is *known* when Wine's tests (`todo_wine`
or a `broken()` that describes it) or bug tracker record it, *irrelevant*
when it is real but nothing an application could depend on, an *artifact*
when the test set-up produced it, *new* otherwise. "Nearly everything" is
taken to mean: fewer than one new, relevant cause in ten.

## 2. The harness

| Piece | What it does |
|---|---|
| `checks/wd.h` | The framework each program includes: `prog --list`, `prog --run GROUP`, one JSON line per check (`{"id":"prog.group.check","v":"..."}`), a last line when the group finished. Values are what the API returned (error codes, counts, attribute bits, names), never handles, addresses, times of day or process identifiers |
| `checks/fsbasic.c` | Sharing modes (a 24 by 24 matrix), deletion (delete-on-close, open files, read-only, through a handle), creation dispositions against six kinds of existing name, attributes, times, hard links and file identity, renaming, copying, `ReplaceFile`, reading, writing, seeking, locks, directory enumeration and wildcards |
| `checks/fsname.c` | 87 special names (reserved devices, trailing dots and spaces, forbidden characters), case (28 pairs of names that differ by a case mapping), long paths, alternate data streams, 100 paths through `GetFullPathNameW`, three `ntdll` path functions and eleven `PathCch` functions, temporary names, volumes, the current directory |
| `checks/proc.c`, `checks/wdchild.c` | 66 command lines as the C runtime and `CommandLineToArgvW` split them, 70 ways of naming the program to `CreateProcessW`, the environment (API, expansion, the C runtime's copy, ten environment blocks given to a child), 38 ways for a process to end and the exit code its parent sees, what a child is started with (flags, standard handles, `STARTUPINFO`) |
| `checks/wdcon.c` (`con.c` in run 48320467667) | In a pseudoconsole of 80 by 25 cells: modes, code pages, the screen buffer (writing, wrapping, scrolling, attributes, sizes, a second buffer, the title), virtual-terminal sequences, input (cooked, raw, records), console handles as files, control events, leaving the console |
| `checks/fuzz.c` | Section 7: generated sequences |
| `checks/wdlaunch.c` | Starts each program with a console without a window and a job that ends everything when the runner stops it. Without it the starting point differs: a program started from a script has a console on Windows and none under Wine |
| `run.py` | Copies the programs to `C:\wdbin`, gives each group an empty `C:\wd\<prog>-<group>` (the same string on every machine, so path lengths are equal), runs every group twice, keeps standard error, marks a check whose value changed between the two runs as unstable |
| `diff.py` | Classes every check per target: same, different, missing-export, crash, timeout, not-emitted, unstable; counts differences and causes with `triage.tsv`; says which differences a patched Wine no longer has and which it gained |
| `ci/wine-build.sh`, `ci/wine-master.sh` (job `wine-master`) | Build Wine master (64-bit, no display, no optional libraries) in a Fedora 45 container; the build tree and a compiler cache are kept between runs, so a patch rebuilds only what it touches. Run the checks; build the queue's conformance tests alone and run them under the unpatched Wine; apply the whole queue, rebuild, run the checks and the tests again (section 16) |
| `winetest_report.py` | Reads the output of Wine's test programs (run under the patched Wine and on Windows) and says whether a failure is in a line the queue added |

Machines:

| Machine | What | Version |
|---|---|---|
| Windows | GitHub's `windows-latest` hosted runner | run 48320467667: image win25-vs2026 20261207.335.1, Windows Server 2025 Datacenter 24H2, build 26100.33828; C: is NTFS with 8.3 names enabled; LongPathsEnabled=1; ACP 65001, OEM 437 |
| Fedora 45 Wine | `dnf install wine` in `fedora:45@sha256:fa773d10…` | run 48320467667: wine-11.23 (Staging), packages wine-11.23-1.fc45 and wine-core-11.23-1.fc45; runner kernel 7.0.0-1020-azure; `/work` reports "ext2/ext3" (the statfs magic of the ext2/3/4 family); Wine runs as the user `tur` |
| Wine master | built in CI from `9f8c4ae4d35c7ff4153267aba9618c026f5f5583` | `git ls-remote` on 14 November 2026: `master` and the tag `wine-11.22` are this commit; run 48320467667: NOT RUN (scope "reduced") |

Choices that matter for reading the results:

- **One oracle.** Windows is whatever `windows-latest` is on the day. Some
  behaviour differs between Windows versions (reserved names changed in
  Windows 11); a difference from this one Windows is not always a
  difference from all of them. Wine's own tests mark those with
  `broken()`; the triage treats a behaviour Wine's tests accept for some
  Windows version as known.
- **Wine runs as an ordinary user, not root**, because root may write to
  read-only files.
- **64-bit programs only.**
- **The jobs are green when they produced evidence.** A difference is a
  finding.

## 3. Choosing areas by evidence

### 3.1 The runtime's own CI logs

Run 43435958928 (windows-runtime, `main`, 13 November 2026: 7-Zip,
Notepad++, PuTTY, VLC, Inno Setup) and run 43458998606 (windows-drivers),
all artifacts, searched for `fixme:` and `err:` lines:

| Artifact | Files | `fixme:` lines | From |
|---|---|---|---|
| windows-runtime-applications | 118 | 0 | the applications run with `WINEDEBUG=fixme-all` (`services/tur-runtime/src/runtime_cmd.rs`) |
| windows-runtime-autopilot | 259 | 0 | `WINEDEBUG=-all` |
| windows-runtime-casefold | 471 | 0 | as above |
| windows-runtime-evidence | 23 | 0 | as above |
| windows-drivers-evidence | 154 | 78 | prefix creation (`winediag:loader_init` 46, `actctx:parse_depend_manifests` 16) and the driver host |
| kmdf-run-evidence | 56 | 140 | the driver host: `MmGetSystemRoutineAddress` 24, `wineusb:pdo_pnp` 16, the kernel stubs windows-drivers-2 lists |

So the runtime's logs cannot say where applications touch Wine's gaps. That
is a finding for the runtime too: the compatibility autopilot classifies
failures from Wine's messages, and with `fixme-all` it never sees the
`fixme:` line that often precedes a failure. Section 9 proposes keeping
them in a file.

### 3.2 The spike's own harvest

The `harvest` job (`ci/harvest.sh`) fetches the five applications at the
hashes pinned in `tests/windows-runtime/apps.json`, installs or unpacks
them in Fedora 45's Wine on a virtual display, uses each briefly with
Wine's default diagnostics, and counts (`harvest.py`):

- `fixme:` and `err:` sites and unimplemented-function aborts, by channel
  and function, with the applications that hit them;
- every function the applications' programs and libraries import
  (`objdump -p`), set against Wine master's `.spec` files: implemented,
  stub, absent, or in a DLL or API set Wine does not have.

Result (run 48320467667, Wine 11.23 Staging, the five applications at their
pinned hashes): 41 distinct `fixme:` sites, no `err:` site, no
unimplemented-function abort. Inno Setup hits the most (Restart Manager
`RmStartSession`/`RmRegisterResources`/`RmGetList`/`RmEndSession`,
`ShutdownBlockReasonCreate`, `SfcIsFileProtected`, taskbar progress);
Notepad++ hits dark-mode theming (`SetPreferredAppMode`, `FlushMenuThemes`)
and `CryptDecodeObjectEx`; 7-Zip `NtQuerySystemInformation` and
`LsaAddAccountRights`; VLC `SetProcessMitigationPolicy`. None of them is in
the areas the checks cover, except `GetTempPath2W`. The import census did not
work: `imports.tsv` holds only its header and every column is 0 for all 427
files (probably the parser does not match this objdump's output: an
inference, not checked); it also scanned Wine's own prefix directories
("Common Files", "Internet Explorer", "Windows NT").

The driver experiment's stubs (windows-drivers-2, section 5) are kernel
functions. They cannot be put through this engine: a hosted Windows runner
does not load an unsigned test driver, so there is no oracle for them here.
NOT RUN, and not runnable on hosted runners.

### 3.3 The two areas named in the task

File-system semantics and process and console behaviour are in the first
slice as asked (section 2). They were written before the harvest ran; the
harvest decides the next area.

## 4. What was measured

Run 48320467667, 9 December 2026, started by hand with scope "reduced":
build, the Windows oracle (about 1 minute), Fedora 45's Wine (6 minutes),
the harvest (3 minutes) and the report; about 11 runner-minutes in all. The
artifacts were read for this report. The run was started on the branch's
head at the time, `540f65e` (the experiment's files are those of `56fcbda`).

### 4.1 Numbers

What `diff.py` wrote (`windiff-report`, summary.md):

| Machine | Checks reported | Groups | Groups not finished |
|---|---|---|---|
| Windows (the reference) | 3,666 | 39 | proc.env |
| Fedora 45 Wine 11.23 Staging | 3,405 | 35 | con.(list), proc.resolve, proc.startup |

| Target | same | different | missing-export | crash | timeout | not-emitted | unstable | after-divergence | compared | differing |
|---|---|---|---|---|---|---|---|---|---|---|
| fedora-11.23 | 2,689 | 391 | 0 | 63 | 0 | 284 | 3 | 236 | 3,427 | 738 |
| Wine master 9f8c4ae4 | NOT RUN | | | | | | | | | |

Differing checks by group: every console check (con.input 38, con.misc 74,
con.modes 71, con.screen 74, con.vt 27); fsbasic.attrs 37, create 21,
delete 18, find 7, io 14, links 4, rename 9, share 1, times 13;
fsname.case 4, fullpath 18, longpath 43, names 69, ntpath 21, pathcch 3,
streams 17, volume 10; one in each of the twelve generated sequences;
proc.cmdline 4, proc.exit 3, proc.resolve 65 of 97, proc.startup 61 of 175;
proc.env 0 (Windows reported only its first 16 checks).

Before triage `diff.py` reported "38 distinct causes": that number is only
the 38 groups with a difference, because an untriaged difference is filed
under its group's name. The triage below forms the real causes: 50.

### 4.2 Why groups did not finish

- **con.(list), Wine.** `run-fedora.log`: "con.exe: could not list its
  groups". The program is called `con.exe`. Wine applies the rule Windows
  had before Windows 11, under which `CON` with any extension, in any
  directory, is the console device; the same run shows it
  (`RtlDosPathNameToNtPathName("C:\foo\nul.txt")` = c0000033 and
  `GetFullPathName("CON.txt")` = `\\.\CON` under Wine, a plain file on
  Windows Server 2025). So `C:\wdbin\con.exe` cannot be started, `--list`
  prints nothing, and none of the 284 console checks ran. The runner does
  not keep the launcher's exit code or the standard error of `--list`, so
  the log shows nothing more; the inference rests on those two checks.
  Fixable in the harness by renaming the program (section 15). Whether the
  pseudoconsole then works in a container without a display is not known
  yet: Wine's `conhost` does not need one, but that is untested here.
- **proc.resolve and proc.startup, Wine.** Both programs ended with exit
  code 5, which is 0xC0000005 (access violation) cut to the 8 bits of a Unix
  exit status. They crashed at `CreateProcessW(NULL, NULL, ...)` and at
  `CreateProcessW` with a NULL `lpProcessInformation`, where Windows returns
  ERROR_INVALID_PARAMETER (Wine's `CreateProcessInternalW` uses both
  pointers without checking, `dlls/kernelbase/process.c` lines 559 and 579).
  The 60 checks after the crash were never run: they count as "crash" in
  the table but are unmeasured (artifact A5).
- **proc.env, Windows.** The program crashed with 0xC0000005 (rc
  3221225477) after its 16th check, at `SetEnvironmentVariableW(NULL,
  L"1")`: Windows faults on a NULL name, Wine returns an error. The check
  program crashes the reference; the 74 checks after it have no Windows
  value and are not compared. A harness defect (section 15).

### 4.3 The reference itself

Two checks changed between the two runs on Windows and were left out:

- `fsname.volume.GetTempFileName.unique-0x10000`: Windows treats 0x10000 as
  0 and makes a unique name from the clock (`ab5405.tmp`, then
  `ab5415.tmp`). The check prints that name: a harness defect (it should
  print only whether a file was made and the name's form). It also shows
  that the difference predicted in the previous version of this report for
  this check does not exist: Windows masks to 16 bits as Wine does.
- `fsname.streams.create-stream-on-directory`: "ok" in the first run,
  e=80 (exists) in the second, although the listing just before shows the
  directory did not exist yet. Not explained by the logs; the check should
  list the directory's streams before creating one.

Under Wine, `fsname.volume.GetTempFileName.unique-0x10000` is unstable for
the same reason, and `fsbasic.rename.ReplaceFile-listing-at-end` lists a
leftover temporary file with a random name (`rf354E.tmp`): Wine's
`ReplaceFileW` leaves one behind when the replaced file is open. Not
compared (unstable), noted as a lead.

`diff.py` has an ordering defect in the generated sequences: it walks the
check names in sorted order, so `listing-at-end` comes before `steps-000`.
In ten sequences the final listing therefore counts as the "first
difference" and the step chunk where the sequence really diverged is filed
as after-divergence. The number of differences is unchanged; same is 11
too low and after-divergence 11 too high (2,689 and 236 would be 2,700 and
225). The triage files each of those ten listings under the cause of its
real first divergent step (section 7).

### 4.4 The Compare step's false failure

The report job wrote `report.md`, `differences.md` and `diff.json`, and the
step still ended with exit code 1: the step runs with `-e -o pipefail`, and
the group that builds `report.md` ends with
`cat "$art/windiff-wine-master/wine-master.md" 2>/dev/null`, a file that a
"reduced" run does not have. The fix (in `.github/workflows/exp-windiff.yml`,
job `report`) adds `|| true` to the three `cat`s of optional files; the step
still fails when there are no Windows results or when `diff.py` fails.
Checked by running the step's shell locally with `bash -eo pipefail` on this
run's results: before the fix exit 1, after it exit 0, and exit 1 with the
Windows results removed.

### 4.5 The earlier run

Run 43540505208 (14 November 2026) ran every Linux job; both Windows jobs
died in `actions/checkout`, which could not write a device-manager fixture
named `0000:00:00.0`. The Windows jobs now check out only
`tests/experiments/windiff` by hand with `core.protectNTFS` off, as
exp-wincli does. That run's Linux artifacts expired unread.

## 5. Found, already known, new

### 5.1 Method and what limited it

The classes are the ones fixed in section 1: a cause is "*known* when
Wine's tests (`todo_wine` or a `broken()` that describes it) or bug tracker
record it, *irrelevant* when it is real but nothing an application could
depend on, an *artifact* when the test set-up produced it, *new*
otherwise"; new causes must also be relevant. Section 2 adds: "the triage
treats a behaviour Wine's tests accept for some Windows version as known."

Done for every cause: Wine's tests were read at the tag `wine-11.23`
(commit `6a4bd25bb98dd0a840bef4a5ee8e8f4e07f3a987`, sparse checkout of
`dlls/{kernel32,kernelbase,ntdll,msvcrt,ucrtbase}`, `server`,
`programs/conhost`) by function name and behaviour, with a script that lists
every call of the function with a `todo_wine` or `broken()` within three
lines, then by reading the tests. Wine's source was read to name the
function responsible. The bug tracker could not be searched directly:
bugs.winehq.org answers automated requests with a bot check, and this spike
did not go around it. It was searched through the wine-bugs mailing-list
archive (`list.winehq.org/hyperkitty/search`, list wine-bugs), to which
Bugzilla mails every new bug and every change, and through a web search; the
search terms are in the notes of `triage.tsv`. A "new" cause therefore means
"not in Wine's tests at wine-11.23 and not found in the wine-bugs archive by
the terms listed". Fedora's Wine is Wine Staging; Staging's patches were not
read.

Rules applied to relevance, stated so a reviewer can disagree with them:
a difference where Windows refuses an argument and Wine accepts it is
irrelevant (an application that works on Windows does not pass it), unless
Wine's acceptance destroys data or crashes in this run; an error-code-only
difference on a call that fails on both machines is irrelevant. Where the
note says "judgement", the class is a judgement call.

### 5.2 The causes

50 causes. The evidence column is short; the full evidence, with links, is
the note of the cause in `tests/experiments/windiff/triage.tsv`. Links to
Wine's source are at the tag wine-11.23
(`https://gitlab.winehq.org/wine/wine/-/blob/wine-11.23/...`).

| Cause | Checks | Class | Evidence |
|---|---|---|---|
| N1 `MoveFile`/`MoveFileEx` with a NULL new name deletes the source file | 3 | new | Windows e=3, file kept; `dlls/kernelbase/file.c` L2667 `if (!dest) return DeleteFileW( source );`. No test passes a NULL target; wine-bugs "MoveFile NULL", "MoveFileEx NULL": nothing |
| N2 byte-range locks do not stop `ReadFile`/`WriteFile` through another handle | 2 | new | Windows e=33; Wine reads and writes. Locks are fcntl (advisory) in `server/fd.c`. `test_LockFile` (kernel32/tests/file.c L2292) tests lock against lock only; wine-bugs "LockFile ReadFile", "mandatory lock", "ERROR_LOCK_VIOLATION", "byte range lock": nearest is bug 1142 (2002, Excel's "file in use" prompt), not this |
| N3 `SetEndOfFile` works through a handle without FILE_WRITE_DATA (append-only, DELETE-only) and truncates | 5 | new | Windows e=5; Wine cuts the file to 2 bytes (later reads then hit EOF); generated sequence 9 diverges on the same call through a DELETE-only handle. No test; wine-bugs "FILE_APPEND_DATA SetEndOfFile": 0 hits |
| N4 `GetFinalPathNameByHandle` returns the old name after a rename | 1 | new | Windows `...\c`, Wine `...\a`. No rename case in kernel32/tests/file.c L5640-5840; wine-bugs "GetFinalPathNameByHandle rename": 0 |
| N5 msvcrt's argv splitting differs from Windows' msvcrt.dll (`""` inside quotes; argv[0] with `\"`) | 4 | new | Windows' msvcrt.dll agrees with `CommandLineToArgvW` on these lines, Wine's `cmdline_to_argv` (`dlls/msvcrt/data.c` L85) does not. Bug 46721 (fixed in 4.4) made Wine adopt the `""` rule that now differs from msvcrt.dll; a fix has to tell msvcrt.dll from the newer CRTs. That the programs use msvcrt.dll is an inference (mingw-w64's default; build log not read) |
| N6 `CreateProcess` ignores IDLE/HIGH/REALTIME priority classes | 4 | new | Windows child 0x40/0x80/0x100, Wine always 0x20; `CreateProcessInternalW` only WARNs "ignoring some flags" (process.c L565). No test; wine-bugs: nothing |
| N7 `OpenProcess` succeeds for a process that exited and whose handles are closed | 1 | new | Windows e=87, Wine a handle; PID polling loops never end. Mechanism in `server/process.c` not verified (inference). No test; wine-bugs: nothing |
| N8 `CopyFile` drops HIDDEN/READONLY and copies the creation time | 2 | new | Windows a=0x23, new creation time; Wine a=0x20, old creation time. `copy_file()` masks to READONLY (file.c L603); Staging's kernel32-CopyFileEx patch also touches it (bug 56573 is a different symptom) |
| N9 `SetFileTime` with write time 0xFFFFFFFF does not keep later writes from changing it | 2 | new | Documented in `SetFileTime`. Wine's tests only check that -1 is accepted (ntdll/tests/file.c L1525); wine-bugs: nothing |
| N10 the volume flags of C: lack FILE_SUPPORTS_HARD_LINKS, FILE_UNICODE_ON_DISK, case-sensitive search, sparse files | 1 | new | Fixed set in `dlls/ntdll/unix/file.c` L7398 although hard links work in the same run; applications that probe the flag copy instead. Low relevance, still a feature probe |
| N11 `CreateProcess` does not start `"prog.exe` with an unterminated quote | 2 | new | Windows starts it; `get_file_name()` (process.c L88) then looks for the name with the quote. No test; wine-bugs "unterminated quote": nothing |
| K1 DOS device names follow the pre-Windows-11 rules (`NUL.txt`, `C:\foo\COM1`, `C:\con:` are devices) | 57 | known | ntdll/tests/path.c L177 `"...\\nul.txt", 1000, 6, TRUE }, /* fails on win11 */` with `broken(ret == 0)` (L196); L335 `C:\con\con` with the alternative result `/* win11 */` |
| K2 `DeleteFile`/`RemoveDirectory` with other handles open: Windows removes the name at once | 11 | known | ntdll/tests/file.c L3529 `todo_wine ok( res == STATUS_OBJECT_NAME_NOT_FOUND \|\| broken(res == STATUS_DELETE_PENDING) )`; Wine's `DeleteFileW` uses FILE_DELETE_ON_CLOSE (kernelbase/file.c L1137). Includes sequence 2's first divergence |
| K3 a delete-pending file can still be opened and queried by name | 9 | known | ntdll/tests/file.c L3313 `todo_wine ok( res == STATUS_DELETE_PENDING )`, L3317 todo_wine "CreateFile should fail", L3297 todo_wine `fsi.DeletePending` |
| K4 FILE_ATTRIBUTE_ARCHIVE on every regular file, never NORMAL | 23 | known | ntdll/tests/file.c L1603 `todo_wine ok( ... == FILE_ATTRIBUTE_NORMAL )` |
| K5 `CreateFile` TRUNCATE_EXISTING without GENERIC_WRITE is accepted | 6 | known | kernel32/tests/file.c L4636 "FIXME: remove the condition below once Wine is fixed", todo_wine L4639. Five generated sequences (1, 4, 5, 6, 10) first diverge on it |
| K6 `SetFileTime` through a read handle succeeds | 1 | known | kernel32/tests/file.c L4626 todo_wine "SetFileTime should fail" |
| K7 a case-only rename keeps the old case | 2 | known | kernel32/tests/file.c L2095 todo_wine "MoveFile failed to change casing on same file" |
| K8 a directory with open children can be renamed | 2 | known | ntdll/tests/file.c L1924 `todo_wine ok( res == STATUS_ACCESS_DENIED )` |
| K9 `GetFullPathName("")` fails without setting the last error | 5 | known | kernel32/tests/path.c L2028: Wine's test accepts 0xdeadbeef or ERROR_INVALID_NAME |
| K10 `GetFullPathName("C:")` ends in a backslash | 2 | known | kernel32/tests/path.c L779 accepts both forms |
| K11 no alternate data streams | 20 | known | bug 59340 "Win32 streams support (filename:streamname:$DATA)" |
| K12 8.3 names are hashed (`LONG~TZE.TEX`) | 4 | known | bug 18292 "Make 8.3 names for LFNs more Windows-like" |
| I1 `CreateProcessW` crashes on NULL arguments | 2 | irrelevant | Windows refuses; a robustness bug worth reporting (section 4.2) |
| I2 attribute bits not stored (TEMPORARY, OFFLINE, NOT_CONTENT_INDEXED, PINNED, ...) | 18 | irrelevant | only HIDDEN/SYSTEM kept (`XATTR_ATTRIBS_MASK`, unix/file.c L186); hints nobody reads back (judgement) |
| I3 READONLY on a directory is ignored | 5 | irrelevant | Microsoft: "not honored on directories"; Wine WARNs on purpose (unix/file.c L1440) |
| I4 `C:\` lacks HIDDEN/SYSTEM | 1 | irrelevant | root directory attributes |
| I5 CREATE_ALWAYS over a hidden/system file is allowed | 5 | irrelevant | Windows refuses (documented); Wine does what was asked |
| I6 invalid or useless arguments Windows refuses and Wine accepts harmlessly | 17 | irrelevant | 15 mechanisms (privilege, reserved bits, unaligned unbuffered read, undefined flags, dates past 2107/30827, seek to 2^63-1, DETACHED with NEW_CONSOLE, ...). Wine reads past a plain STARTUPINFO given with EXTENDED_STARTUPINFO_PRESENT (stack addresses in 17 fixme lines): worth a report |
| I7 a different error code on a call that fails on both | 24 | irrelevant | 14 mechanisms (trailing backslash on a file, CREATE_NEW on a directory, missing drive, NUL device, ...), incl. the first divergence of sequences 3, 7, 8 (judgement) |
| I8 `\\?\` with an over-long component, `.` or no drive: other codes | 7 | irrelevant | both fail |
| I9 no MAX_PATH limit for programs that are not long-path aware | 38 | irrelevant | the checks have no longPathAware manifest, so Windows refuses; Wine accepts |
| I10 `CreateDirectory("con")` etc. | 7 | irrelevant | impossible on Windows |
| I11 COM¹, LPT³ are reserved on Windows | 8 | irrelevant | Microsoft's "Naming Files" |
| I12 a name with a lone surrogate | 2 | irrelevant | not representable in UTF-8 names |
| I13 Cherokee and Georgian case folding | 2 | irrelevant | NTFS's $UpCase table versus current Unicode |
| I14 an inner component ending in several dots loses one | 4 | irrelevant | `collapse_path()` (ntdll/path.c L476); Microsoft: names should not end in a period (judgement) |
| I15 letter case of drive letters, system directory, module names | 9 | irrelevant | names are case-insensitive |
| I16 path edge cases (file part of a UNC root, `\\?`, buffer content on failure, `\\?\C:/`) | 8 | irrelevant | unspecified or documented-invalid |
| I17 volume functions accept arguments Windows refuses | 4 | irrelevant | judgement |
| I18 `STARTUPINFO.lpDesktop` empty | 26 | irrelevant | inherited from the first process (kernel32/tests/process.c L757) |
| I19 an INVALID_HANDLE_VALUE standard handle arrives as NULL | 2 | irrelevant | both mean "none" (judgement) |
| I20 terminating the main thread | 1 | irrelevant | Windows keeps the process alive through its loader threads |
| A1 the console program is called `con.exe` | 284 | artifact | section 4.2 |
| A2 a GNU `dir.exe` on the Windows runner's PATH | 2 | artifact | Windows stderr: "dir: cannot access 'with': No such file or directory" |
| A3 the Windows job runs at BELOW_NORMAL priority | 24 | artifact | every child without a priority flag reports 0x4000; children inherit IDLE and BELOW_NORMAL (CreateProcess docs) |
| A4 `/work` is ext4 (times from 1901-12-13 to 2446-05-10) | 6 | artifact | Wine's values are exactly those limits |
| A5 checks not run after a crash in the same program | 60 | artifact | section 4.2 |
| U1 creation time not kept on CREATE_ALWAYS, no NTFS tunnelling | 2 | untriaged | bugs 36958 ("Wine emulates file creation time") and 52385 (matched "file system tunneling") may record it; their text could not be read past the bot check |
| U2 renaming a hard-linked name while another link is open without FILE_SHARE_DELETE | 1 | untriaged | sequence 12, step 42: Windows succeeds, Wine e=32; the sharing rule across links is not established and was not searched |

The three new causes most likely to matter to real applications:

1. **N2, locks that do not lock.** Databases and accounting or office
   programs that share a file between processes (or machines) rely on
   `LockFile` making a region unreadable and unwritable for others (the
   documented behaviour; that file-sharing databases of the Jet/Access kind
   depend on it is an inference, not tested here). Under Wine a second
   process reads half-written records or overwrites a locked region without
   an error.
2. **N1 and N3, calls that destroy data where Windows only fails.** A
   `MoveFile` whose target string is unset deletes the file; a
   `SetEndOfFile` through a handle opened for appending or deleting
   truncates it. On Windows both are harmless failures, so code paths that
   hit them go unnoticed until the data is gone.
3. **N4 and N9, file identity and time stamps.** Editors, sync clients and
   backup tools follow a file across a rename with `GetFinalPathNameByHandle`
   and keep its write time with `SetFileTime(-1)`; under Wine they get the
   old path and a changed time stamp, which leads to duplicate uploads or
   "file changed on disk" prompts.

N5 (argument splitting in msvcrt) touches the most programs (everything
built with mingw-w64), but the right fix depends on which C runtime a
program uses, and the existing bug 46721 went the other way.

### 5.3 The kill criterion

| Findings about Wine (artifacts excluded) | causes | checks |
|---|---|---|
| new, relevant | 11 | 27 |
| known | 12 | 142 |
| irrelevant | 20 | 190 |
| untriaged | 2 | 3 |
| total | 45 | 362 |
| artifact (not findings about Wine) | 5 | 376 |

The criterion counts causes: new and relevant causes are 11 of 45 = 24%
(24% to 29% whatever the two untriaged causes turn out to be; 22% if the
five artifact causes are counted as findings too). That is well above one in
ten: **the criterion is not met**; the general engine survives this run.
Counted in checks, the share is 27 of 362 = 7.5%, because the known and
irrelevant causes are the big table-driven ones (device names, attributes,
long paths); the registered criterion is in causes.

How robust that is, since both the grouping and "relevant" are judgements:

| Variant | new | findings | share |
|---|---|---|---|
| as triaged | 11 | 45 | 24% |
| strict "new": only N1, N2, N3, N4, N9, N11 (source line or documentation and a clear application impact) | 6 | 45 | 13% |
| the two parameter buckets I6 and I7 split into one cause per mechanism (15 and 14) | 11 | 72 | 15% |
| both at once | 6 | 72 | 8% |

The verdict holds unless both conservative choices are made together. Known
causes are 12 of 45 (27%): the premise of the kill criterion, that nearly
everything the engine finds is already in Wine's tests, is not what this run
shows.

### 5.4 The triage file and the re-run

`tests/experiments/windiff/triage.tsv` now holds 220 patterns for the 50
causes, in `diff.py`'s format (pattern, cause, status, note; first match
wins; the full evidence is on the pattern that the first check of each cause
matches, which is the note `differences.md` shows). Re-run locally exactly as
the Compare step does (label `fedora-11.23`):

| Target | new | known | irrelevant | artifact | untriaged |
|---|---|---|---|---|---|
| fedora-11.23 | 27 / 11 | 142 / 12 | 190 / 20 | 376 / 5 | 3 / 2 |

27 + 142 + 190 + 376 + 3 = 738 checks; 11 + 12 + 20 + 5 + 2 = 50 causes.
No difference falls through to the per-group "untriaged" default.

## 6. The fix loop

**NOT RUN.** The queue (`tests/experiments/windiff/wine-patches/series`) is
empty and the scope "reduced" does not build Wine master, so run 48320467667
measured no fix. The loop is built: `ci/wine-master.sh` applies each patch to
master (and reports whether it also applies to the Fedora release), rebuilds,
runs every check again, and `diff.py` lists the checks that now match Windows
and any that stopped matching. A patch that adds to Wine's conformance tests
has its test program run under the patched Wine and, by the
`winetests-windows` job, on real Windows, which is how Wine itself validates
a test. That job did not run either.

Effort per fix: NOT RUN. Of the three predictions in the previous version of
this report, one is confirmed (`MoveFile` with a NULL target deletes the
file: N1), one could not be checked (console modes: no console check ran),
one was wrong (`GetTempFileName` with 0x10000: Windows treats it as 0 too).

## 7. The wild variant: generated sequences

`checks/fuzz.c` is a property-based test with Windows as the oracle. From a
seed, a pseudo-random walk of 400 steps over 20 kinds of file operation
(open with random access, sharing, disposition and flags; close; read;
write; delete; rename with and without replace; set and get attributes;
make and remove directories; truncate; lock and unlock; copy; size;
disposition through a handle; hard link) on seven names and six handle
slots. The walk is the same for the same seed on every machine; each step
records its error code; twenty steps are one check. The first chunk in
which Wine's record differs from Windows's names the step at which
behaviour diverged; later chunks of that sequence are not counted, because
the state is different from there on. Twelve seeds, 4,800 steps.

What it is for: states no hand-written check thought of, such as a file
that is delete-pending, locked, read-only and hard-linked at once.

Result (run 48320467667): all twelve sequences diverge, between step 0 and
step 56. The first divergent steps:

| Sequence | Step | Windows | Wine | Cause |
|---|---|---|---|---|
| 1, 4, 5, 6, 10 | 0, 29, 0, 31, 33 | `open(..., TRUNCATE_EXISTING)` without GENERIC_WRITE: 87 | 2 or 3 | K5 (known) |
| 2 | 44 | `stat(d)` after `del(d)` with d still open: e=2 | exists | K2 (known) |
| 3 | 21 | `MoveFileEx` into a missing directory: 87 | 3 | I7 (error code) |
| 7 | 56 | TRUNCATE_EXISTING on a directory: 87 | 80 | I7 (error code) |
| 8 | 41 | `UnlockFile` through an append-only handle: 5 | 158 | I7 (error code) |
| 9 | 35 | `SetEndOfFile` through a DELETE-only handle: 5 | succeeds | N3 (new) |
| 11 | 54 | `LockFile` through a DELETE-only handle: 5 | succeeds | I6 (refused argument) |
| 12 | 42 | `MoveFileEx(REPLACE)` of a hard-linked name while another link is open without FILE_SHARE_DELETE: succeeds | 32 | U2 (undecided) |

The question for this run was whether a sequence diverges at a step whose
cause no hand-written check shows. Sequences 9 and 12 do: sequence 9 shows
that N3 is not limited to append-only handles, and sequence 12 found a
sharing case with hard links that no hand-written check covers. The other
ten repeat known causes or error codes, and five of twelve end on the same
known cause in their first 33 steps; generating fewer TRUNCATE_EXISTING
opens without write access would let the walks get further. (Because of
the ordering defect in section 4.3, diff.py counted these ten sequences'
final listings instead of the steps above; the triage files each listing
under its step's cause.)

Coverage-guided generation (instrumenting Wine and steering the walk toward
unexecuted code) was not attempted: NOT RUN.

## 8. Clean-room discipline, and what Wine says about contributions

### 8.1 What this spike did

Windows was observed only as a black box: programs written here call
documented functions and print what came back; the Windows job uploads
that text and nothing else. No Microsoft source code, leaked code,
disassembly or decompilation of a Microsoft binary was read, and no
Microsoft binary was downloaded, copied off the runner or committed. The
harvest reads the import tables of the five third-party applications, not
of Windows. The checks use `GetProcAddress` for functions that newer
headers declare, never a table read from a Microsoft DLL.

One thing to weigh (section 12, question 3): the author of the checks and
of any patch in the queue is a language model. What it was trained on is
not known to this project. Wine's maintainers name exactly that as a
reason (below).

### 8.2 What Wine's project says

Fetched on 14 November 2026. Wine's wiki (`gitlab.winehq.org/wine/wine/-/wikis`,
where `wiki.winehq.org` redirects) and `testbot.winehq.org` answered
automated requests with a bot-protection page, and this spike did not go
around it; **the wiki's current wording has to be read by a person in a
browser.** What follows is marked as read directly or as quoted by others.

| Question | What is said | Source | Read |
|---|---|---|---|
| Sign-off | "signoffs are no longer required on merge requests. This is replaced by the requirement to explicitly approve your own merge request if it contains commits authored by someone else" | Alexandre Julliard, wine-devel, "Merge requests documentation", 11 July 2022, list.winehq.org thread `PQ7VNGOKOFB4KQTVGVOSLJOD3VK6MHRD` | directly |
| Real name | "the real name requirement on commits now extends to Gitlab as well. Please make sure to use your real name in your Gitlab profile so that it matches your commits." | same message | directly |
| How patches are sent | "Mailing patches to wine-devel is now officially discouraged" (merge requests on gitlab.winehq.org) | same message | directly |
| Code from a language model | "Clean room is not even the main issue. In order to ship any code, we need a proper authorship record, and an LGPL-compatible license. The legal copyright/licensing status of LLM output is currently not well defined, so we can't accept such code." | Alexandre Julliard, wine-devel, 9 April 2026, message `PKPXWOWINTTYWEE5CKLDXGNDBDFCAET4` | directly |
| The same, in review | "Was AI used to generate any of this code? ... our clean room guidlines ... prohibit LLM generated code." (spelling as in the original) | Connor McAdams, merge request 10813, 4 May 2026, wine-gitlab message `TOHK6X7DFYNLD6BBD5WI3Z2OSRDSZMLN` | directly |
| The same, a contributor withdrawing | "I realized that LLM-generated code is not allowed and this MR contains some LLM-generated code" | Daniel Lu, merge request 10985, 27 May 2026, wine-gitlab message `53OD52NESPF5IXVCCOUOOTHHC4R3GJ3Z` | directly |
| Clean room, wiki | "Don't use an LLM tool to generate code. There's no guarantee that the training material of that LLM respects our Clean Room Guidelines, or that its output is compatible with the LGPL." | Clean Room Guidelines, as quoted in github.com/chaoss/wg-ai-alignment issue 108 (16 September 2026) | quoted by others; **not verified at the wiki** |
| Who may not contribute, wiki | "Some people cannot contribute to Wine because of potential copyright violation. This would be anyone who has seen Microsoft Windows source code (stolen, under an NDA, disassembled, or otherwise)." | Developer FAQ, from a search index of a mirror | **not verified at the wiki** |
| Clean room, wiki | "Don't look at any Microsoft source code, even if it's made "public" under some license" | Clean Room Guidelines, same kind of source | **not verified at the wiki** |
| Tests on real Windows | Merge requests run `test-win10-21h2-32` and `test-win10-21h2-64` on runners tagged `win10-21h2`, executing `winetest.exe` | `tools/gitlab/test.yml` in Wine's source tree | directly |

Not found: any statement about help from a model that stops short of
writing code (finding a difference, writing a bug report, reviewing).
Related projects, as context only: Mesa allows it with mandatory disclosure
(`docs.mesa3d.org/submittingpatches.html`: "Disclosure is always required
when "AI" was involved in the creative process"); Proton's maintainer
points to Wine's rule for anything that can go upstream (ValveSoftware/Proton
issue 8072, 3 October 2026). ReactOS, DXVK, Wine Staging: no stated policy
found in one search each.

Note on the earlier report: windows-drivers-2, section 10, drafts a
proposal to wine-devel for sixteen patches. Those patches were also
written by a model. The same rule applies to them; that draft should not
be sent as it stands.

### 8.3 What that means for the loop

| Step | Can it go upstream? |
|---|---|
| A difference observed on Windows by a black-box program | Yes: it is a fact about Windows. A bug report in Wine's tracker with the program's output is the ordinary way |
| The small test program that shows it | Open. It is code a model wrote. As an attachment to a bug report it is evidence, not a contribution to Wine's tree; whether Wine's people want even that is their call, and it should be said plainly in the report that a model wrote it |
| A test in Wine's test suite, a fix in Wine | No, as Wine's maintainers put it today, when a model wrote them |
| The same fix written by a person from the bug report | Yes, under that person's real name, if they have not read the model's patch. Someone who has read it is in the position Wine's clean-room rule describes for other people's code: that is for Wine to judge, not for TUR |

So the honest shape of the loop today is: the machine finds, minimises and
reports; people fix upstream; TUR may carry its own queue in the meantime,
for its own image, under the LGPL, saying what it is. Carrying a queue
upstream will not take is a cost that grows with every Wine release
(AGENTS.md: "Integrate upstream projects rather than forking them. Patches
live in a small queue, each with a stated reason").

## 9. As a standing TUR service

A design, not built. Names are proposals.

```text
   inputs                          engine (CI, nightly)                     outputs
   ------                          --------------------                     -------
   check corpus (this spike)  -->  build once (mingw-w64)                   dashboard: "differences from
   generated sequences        -->  run: Windows runner (oracle)               Windows: N open, M fixed this
   autopilot results          -->       Wine TUR ships                        week", per area, per cause
     (failure class, function)          Wine master                         bug reports upstream (a person
   consented problem reports  -->       TUR's queue on top                    sends them)
     (component "windows")         diff, triage, bisect                     TUR's queue, each patch with its
   harvest of catalogue apps  -->  regressions: a check that matched         check; dropped when upstream
     (fixme sites, imports)          and no longer does                       fixes the cause
                                                                            image update: the Wine TUR ships
                                                                              plus the queue
```

**Nightly.** One workflow on a schedule: the corpus against the pinned
Windows image, the Wine in TUR's image, Wine master at that night's commit
(recorded), and TUR's queue on master. About 25 runner-minutes when Wine's
tree is cached (an estimate: the "reduced" run 48320467667 took about 11
runner-minutes without Wine master; a run with Wine master has not been timed
since run 43540505208's 17 minutes).
Results are appended to a small history (one JSON line per check per night
is too much; one line per *change* of a check's class is enough).

**Dashboard.** A static page made by the workflow from the history:
differences open, by area and by cause; closed this week and by what
(upstream commit, or TUR's queue); new this week (a regression in Wine
master is news upstream wants the same day); the oldest open causes. Each
cause links to its check's source, the Windows value, the Wine value, and
the bug report if one was filed. Numbers are counts of causes, never a
percentage of "compatibility" (AGENTS.md: never claim compatibility that
was not measured).

**From one person's failure to a test.**

1. An application fails under Wine on someone's computer. The autopilot
   (`docs/architecture/compat-autopilot.md`) already classes the failure
   and writes `result.json`. Two additions make it an input here: keep
   Wine's `fixme:` and `err:` lines of the failing run in the result (today
   `fixme-all` hides them), and for the class `unimplemented-function`
   (`TUR-WINDOWS-COMPAT-007`) the function's name is already there.
2. With consent, the person sends a problem report
   (`docs/architecture/problem-reports.md`): component `windows`, the
   autopilot's failure class, the functions named, the application's
   identity (name, version, installer hash), nothing from the person's
   files. The receiver's signature already groups duplicates by error code,
   component and version; adding the function name to the signature for
   this component would group by cause.
3. The engine turns a signature into a *target*: the functions and the
   failure class say which area to generate checks for. A maintainer (or
   P@x, proposing) writes or generates the checks; they join the corpus
   only when they are deterministic on Windows (two runs agree) and fail on
   the Wine the report came from.
4. The nightly run shows the difference. A fix lands in TUR's queue or
   upstream; the check turns to "same"; the report's issue is marked
   `fixed` with the image version (`mark-fixed`), and the person's
   `tur-diag report status` says so.
5. Everyone gets it with the next image update. The autopilot's catalogue
   record for that application stops needing its workaround when the check
   passes without it.

**What it does not do.** It never sends anything from a user's machine by
itself (ADR-0024). It never runs a user's application on the Windows
runner: only check programs written for the corpus, so no third-party or
Microsoft binary is uploaded anywhere. It does not rate applications.

**Regressions upstream.** The same corpus on Wine master every night is a
regression detector for Wine: a check that matched Windows last night and
does not tonight, bisected over that day's commits (Wine merges about 30 a
day; five builds with the cached tree). That is a contribution Wine's rules
do not stand in the way of: a bug report naming the commit.

## 10. What productising would take

| Item | Work | Depends on |
|---|---|---|
| A place for the corpus and engine outside `tests/experiments` | move to `tests/windiff` (or its own repository), a schema for results in `schemas/`, the workflow on a schedule and added to `gate.yml`'s list | owner's go |
| History and dashboard | a JSON-lines history kept as a release asset or a branch, a static page | the above |
| A pinned oracle | `windows-latest` moves; pin `windows-2025` and record its image version every night, re-baseline deliberately when it changes; a second oracle (Windows 11 client) needs a self-hosted machine and a licence | legal review of ADR-0015's amendment for this use |
| Triage that scales | `triage.tsv` by hand works for hundreds of causes; beyond that, an index of Wine's tests (function, `todo_wine` lines) built nightly, and the tracker's search, to pre-fill "known" | none |
| The queue in the image | TUR's image would have to build Wine with the queue instead of installing Fedora's package: its own package, rebuilt for every Fedora Wine update. This is the largest cost and is an ADR ("never track an unpinned upstream branch", "patches live in a small queue") | owner's decision in 8.3 |
| Autopilot and problem-report inputs | keep `fixme:`/`err:` lines in `result.json`; a report field for the functions named; signature by function for component `windows` | their owners |
| More areas | each area is a C file of checks; registry, time zones and locale, `msvcrt`, sockets, GDI text metrics, COM marshalling are candidates the harvest should rank | harvest results |
| 32-bit programs, a display | the checks build for i686 unchanged; windows and messages need Wine built with a display driver and a virtual display | none |

## 11. Limits

- One comparison, one Wine (Fedora 45's 11.23 Staging), one run: the fix
  loop, Wine master and the conformance tests on Windows did not run.
- One Windows version is the oracle (section 2).
- No console check has run under Wine yet (artifact A1); console checks
  run in a pseudoconsole, a console in a window is not covered.
- The triage is one reviewer's reading. Bugs.winehq.org could not be
  searched directly (bot check); "new" means not found in Wine's tests at
  wine-11.23 nor in the wine-bugs archive by the listed terms. Wine
  Staging's patches were not read, though Fedora ships Staging. Relevance
  and the cut between causes are judgements, and the kill criterion is
  sensitive to them (section 5.3).
- Wine's scratch directories live on ext4 under `/work`; time stamps and
  anything file-system specific are those of ext4, which need not be the
  file system of a TUR user's disk.
- Wine master is built without a display driver, fonts or optional
  libraries; nothing here exercises windows, graphics, sound or the
  network.
- The checks print what the API returned. Timing, performance and anything
  that needs two machines are out of reach.
- Table-driven checks are many observations of few functions: the number
  of checks says how much was observed, not how much of Windows was
  covered.
- The workflow is not in `gate.yml`'s list (spikes may not edit it), so the
  `gate` status of a commit that starts it stays pending until another
  listed workflow finishes; that is the documented behaviour for an
  unlisted workflow.

## 12. Licence and legal questions for the owner

1. **Upstream.** Wine does not accept code a language model wrote. Does TUR
   (a) send findings only (bug reports with the black-box observation, said
   to come from an automated differential test), (b) also ask Wine's
   maintainers whether they want the test programs attached, or (c) carry
   its own queue and not go upstream? This report recommends (a) now, (b)
   as a question on wine-devel signed by the owner, and (c) only for fixes
   an application in the catalogue needs.
2. **The sixteen driver patches** (windows-drivers-2, section 10) have the
   same author. The draft proposal to wine-devel there should be withdrawn
   or rewritten as a report of findings.
3. **Clean room.** The model's training material is unknown to TUR. If the
   owner wants TUR's own queue to be defensible as clean, the rule would be:
   a patch is written only from the check's output and Wine's source, and
   its commit message says so. That is what this spike did; it cannot prove
   more.
4. **The Windows runner.** ADR-0015's amendment allows GitHub's hosted
   Windows machines "to build and test the guest-side helper". The task
   text extends that to this spike. For a standing nightly service the
   amendment should say so in words, and the lawyer's review of Microsoft's
   terms (named in ADR-0015) should cover "running our own test programs on
   hosted Windows to learn how the documented API behaves, and publishing
   the results".
5. **Publishing results.** The dashboard would publish, per check, what
   Windows returned. These are facts observed through the public API, the
   same kind Wine's own test suite records; a lawyer should confirm before
   it is public.
6. **Licences.** The engine is TUR's code (noncommercial licence); the
   queue is LGPL-2.1-or-later and kept in a directory marked so. If the
   test corpus is ever to be given to Wine or others, TUR's licence does
   not allow that use by commercial parties; the corpus would need a
   second, permissive licence, which is the owner's to grant.

## 13. Proposed decision text

For the lead to number and place; not an ADR.

> **Differential testing against Windows.** TUR keeps a corpus of small
> test programs that record what the documented Windows API does, and runs
> it every night on a hosted Windows machine and on the Wine it ships and
> on Wine's development branch. The differences are counted by cause and
> shown; nothing is called compatible that was not measured. Windows is
> observed only through its public interface: no Microsoft source,
> disassembly or binary is read, copied or kept. Findings go to Wine as bug
> reports sent by a person. TUR does not submit model-written code to
> Wine, in keeping with Wine's stated rule. TUR may carry a small queue of
> its own fixes for applications in its catalogue, each tied to the check
> that shows it and dropped when upstream closes the cause.

## 14. Follow-ups

1. Done: one hand-started run with scope "reduced" (48320467667),
   sections 4, 5 and 7 filled, triage in `triage.tsv`.
2. The next run, in the order of section 15.
3. The fix loop on the first new, relevant causes; effort per fix.
4. The owner's answers to section 12, question 1 first; the new causes
   (N1 to N11) are candidates for bug reports sent by a person.
5. `tur-runtime`: keep Wine's `fixme:` and `err:` lines of a failing run
   (section 3.1).
6. Rank the next areas from the harvest once its import census works.

## 15. What the next run should be

Recommendations in order of value per runner-minute, written after run
48320467667. Items 1 to 6 are implemented since (section 16, not run),
except the shorter TRUNCATE_EXISTING walks of item 3, which would change
every generated sequence and the triage of all twelve.

1. **Make the console groups run under Wine.** Rename `con.exe` (for
   example `wdcon.exe`; the check ids can keep the prefix `con`), and let
   `run.py` keep the exit code and standard error of `--list` so a program
   that cannot be listed says why. 284 checks, a third of what this run
   lost.
2. **Stop one crash from hiding a group.** Move the parameter-error checks
   (`CreateProcessW` with NULL arguments, `SetEnvironmentVariableW(NULL)`)
   into a child process or to the end of their group, so that proc.resolve,
   proc.startup (60 checks) and proc.env on Windows (74 checks) are
   compared.
3. **Fix the reference's two unstable checks and diff.py's order.** Print
   only the form of the temporary name in `GetTempFileName.unique-0x10000`;
   list the directory's streams before `create-stream-on-directory`; have
   `diff.py` walk `steps-NNN` in order and `listing-at-end` last. Make the
   generated walks open with TRUNCATE_EXISTING only with write access, so
   they get past step 33.
4. **Write the first fix for the best new cause and put it in the queue**,
   so that a run with scope "full" measures the loop (apply, rebuild,
   re-run, effort per fix). N1 (`MoveFileWithProgressW` with a NULL target,
   one line in `dlls/kernelbase/file.c`) is the smallest; N2 (locks against
   reads and writes) the most valuable and much larger. Whoever writes it,
   section 8.3 decides what may go upstream.
5. **Repair the harvest's import census** (no rows at all in this run)
   before ranking the next areas by it.
6. Take the run's commit into the report artifact, so a report can name the
   commit its numbers come from.

## 16. The fix loop, prepared for one run with scope "full"

**NOT RUN.** Everything in this section is written and checked by reading
and by local tests that compile nothing (section 16.5); none of it has run
in CI. Patches, check programs and workflow changed after run 48320467667.

### 16.1 The fix queue

Three patches in `tests/experiments/windiff/wine-patches` (LGPL-2.1-or-later,
`series` in this order), each against Wine master `9f8c4ae4` (`wine-11.22`,
the pin of `ci/wine-pin.sh`), made with `git format-patch` from the files
downloaded at that commit, and checked with `patch -p1 --dry-run` and
`git apply --check` in order on a tree of those files. They also apply to
`wine-11.23` (what Fedora 45 ships, without Staging's patches). Each was
written from the checks' output on Windows, Microsoft's documentation and
Wine's source only (section 8); the author line is a placeholder and none is
for Wine (section 8.3).

| Patch | Cause | Change | Conformance test (Wine style, `ok()`) | Checks it should turn from different to same |
|---|---|---|---|---|
| 0001 | N1 | `MoveFileWithProgressW` (behind `MoveFileW`, `MoveFileExW`, `MoveFileA`, `MoveFileExA`): a NULL target without `MOVEFILE_DELAY_UNTIL_REBOOT` fails with `ERROR_PATH_NOT_FOUND`; it used to call `DeleteFileW` | `test_move_file_null_target` (`dlls/kernel32/tests/file.c`): `MoveFileW(src, NULL)` and `MoveFileExW(src, NULL, 0)` fail with error 3 and the file is still there | `fsbasic.rename.MoveFile-null-target`, `MoveFileEx-null-target-no-flags` (Wine's e=2 there was the file already deleted by the call before: with the fix both give 3), `listing-after-null-target`: 3 |
| 0002 | N3 | the server's access check for `set_file_info` asks for `FILE_WRITE_DATA` when the class is `FileEndOfFileInformation`, as `NtSetInformationFile`'s documentation requires ("The caller must have opened the file with the FILE_WRITE_DATA flag set"); one line in `server/fd.c`, `get_set_info_class_access` | `test_eof_access` (`file.c`): `SetEndOfFile` through handles opened with `GENERIC_READ`, `FILE_APPEND_DATA` and `DELETE` fails with `ERROR_ACCESS_DENIED`, the size stays 10 | `fsbasic.io.append-handle-SetEndOfFile`, `content-after-append`, `overlapped-read-at-2`, `overlapped-read-short` (they read the file the call truncated), `SetEndOfFile-read-handle` (Wine's e=87 came from `ftruncate` on a read-only descriptor; triaged I7), and sequence 9's first divergent chunk `fuzz.seq-9.steps-020`: 6 |
| 0003 | N11 | `get_file_name` in `dlls/kernelbase/process.c`: a command line that opens a quote and never closes it names the program up to its end; before, the word-by-word search kept the quote in the name and never found the program | `test_unterminated_quote` (`dlls/kernel32/tests/process.c`): `CreateProcessW(NULL, "\"<own path>", ..., CREATE_SUSPENDED)` succeeds; the child is terminated at once | `proc.resolve.unterminated-quote.start`, `.ran`: 2 |

In all, 11 checks of 4 causes (N1, N3, N11 and one I7) are expected to
match Windows under Wine master with the queue, if master behaves for them
as Fedora's 11.23 did (an inference: master was not measured). What could
regress, from reading the code: 0001, a Wine component that relies on
`MoveFileExW(x, NULL, 0)` deleting `x` (none found in `kernel32`,
`kernelbase`, `ntdll`, `msvcrt`, `server`; the rest of Wine was not
searched; msvcrt's `_wrename(old, NULL)` now fails instead of deleting);
0002, anything that sets the end of a file through a handle without
`FILE_WRITE_DATA`, in Wine itself or in an application that works only
because Wine allowed it (of Wine's tests at `wine-11.23` that call
`SetEndOfFile`, one, in `kernel32/tests/loader.c`, uses a read-only handle;
it ignores the result, and the call already failed under Wine with
`ftruncate`'s EINVAL); 0003, only command lines
that start with an unclosed quote, which failed in every case before.
Skipped: N6 (priority classes). A correct fix is not small: Windows lets
children inherit IDLE and BELOW_NORMAL (artifact A3), resolves two classes
given at once (the check saw IDLE win over HIGH), and Wine's server ties
priority classes to thread scheduling; the checks do not pin down enough of
that to write it from observation.

### 16.2 Harness fixes

| Defect (run 48320467667) | Fix |
|---|---|
| A1: the console program `con.exe` is the CON device under Wine; 284 checks never ran | the program is `checks/wdcon.c` → `wdcon.exe`; its checks, groups, logs and scratch directories keep the name `con` (`run.py` maps the file name). `run.py` now keeps the exit code and standard error of `--list` |
| `proc.env` crashed Windows at `SetEnvironmentVariableW(NULL, ...)`: 74 checks without a reference | `wd.h` can run one check in a child copy of the program (`prog --guard GROUP NAME`, `wd_guarded`); a crash of the child becomes the check's value `crash=0x<code>` and the group goes on |
| A5: `proc.resolve` (`CreateProcessW(NULL, NULL, ...)`) and `proc.startup` (a NULL `lpProcessInformation`) crashed Wine; 63 checks never ran | the same guard for `both-null`, `null-process-information`, `null-startupinfo`. Any other crash in a group is still the end of that group (each group is one process), but the program now prints the last check before the exception and `run.py` records it (`crash_after`) |
| `GetTempFileName.unique-0x10000` printed a name made from the clock | it prints the name's form (directory, prefix, suffix, whether the middle is the returned number in hexadecimal, whether the file exists) |
| `create-stream-on-directory` was "ok", then e=80 | not explained by reading `fsname.c`: the scratch directory is new for every run and `d` did not exist. Two diagnostic checks before it (`mkdir-for-stream`, `streams-of-new-directory`) say whether `d` was made there and which streams it has |
| `diff.py` walked `listing-at-end` before `steps-000` | sequences are walked in the order they ran, the listing last; `test_windiff.py` tests it. On run 48320467667's results: same 2,700, after-divergence 225, differing 738 as before |
| `harvest`: `imports.tsv` had only its header | the parser expected an older `objdump -p` format; binutils now prints `VMA  <none>  HINT  NAME` (`bfd/peXXigen.c`). Both forms are parsed (tested), and Wine's own folders under Program Files are left out |
| `winetest_report.py` did not recognise the summary line of Wine's tests (it has had an "as flaky" count since Wine 7) | fixed and tested |
| the Windows job's test loop ran with `-e`: the first test program with a failure (its exit code is the number of failures) would have stopped the loop; Windows' `timeout.exe` could shadow Git's; the test programs read the loop's standard input | the status is kept per program, Git's `/usr/bin/timeout` is named, standard input is `/dev/null`. The same `"cmd; status=$?"` defect, under `-e`, was in the `harvest` and Wine steps and is fixed |

`triage.tsv` was changed only where the harness fixes require it: the ten
sequences are filed by their first divergent step chunk instead of their
listing; A1 and A5 apply only to the classes they explain (`not-emitted`,
`crash`; `diff.py` reads an optional fifth field), so that what those checks
report once they run is not swallowed; one new line, I21, for
`proc.env.set-null-name` (Windows crashes, Wine returns 203). `diff.py`
re-run on run 48320467667's results with the new triage: the same 738
differences in the same 50 causes (27 / 11 new, 142 / 12 known, 190 / 20
irrelevant, 376 / 5 artifacts, 3 / 2 untriaged); only the ten sequence ids
changed.

### 16.3 To triage again after the run

The 284 console checks (now compared; untriaged unless they match), the 61
`proc.resolve` checks after `both-null` and `proc.startup.null-startupinfo`
(A5 no longer applies once they run), the 74 `proc.env` checks that gain a
reference, `proc.env.set-null-name` (I21, filed from the two values seen),
`fsname.volume.GetTempFileName.unique-0x10000` and the three stream checks
(caught by K11's `fsname.streams.*`), the `_env.self` canary of the console
groups, and for the target master with the queue, sequence 9 from its new
first divergent chunk on.

### 16.4 The run

Scope "full", queue "all". The jobs and their expected runner-minutes:

| Job | What | Realistic | Worst case (limit) |
|---|---|---|---|
| build | check programs, mingw-w64 | 1 | 10 |
| windows | the checks on Windows | 2 | 20 |
| wine-fedora | the checks under Fedora's Wine (the console groups and the 61 resolve checks now run) | 8 | 30 |
| harvest | its cache key changes with `harvest.py`: runs again | 4 | 25 |
| wine-master | cold build (16 min in run 43540505208), checks, the queue's tests alone under the unpatched Wine, the queue, the checks and tests again, cache save | 45 | 100 |
| winetests-windows | the two test programs on Windows | 3 | 20 |
| report | comparison of four targets | 1 | 10 |

About 64 runner-minutes in all (Windows minutes are 5 of them) and about 50
minutes from start to report; a run that hits every limit would cost 215.
`wine-tree` is gone: in run 43540505208 it built the tree, the cache save
took 6 s and `wine-master` built everything again (an inference from the
step times; the logs expired). One job now builds once and rebuilds only
what the queue touches; the tree is still saved for later runs
(`actions/cache/save`, allowed to fail). The input `queue: none` measures
master without the queue.

### 16.5 How this was checked

By reading, and on the development machine without compiling anything:
`patch --dry-run` and `git apply --check` of the series on files downloaded
from `gitlab.winehq.org` at `9f8c4ae4` (two compared with the GitHub mirror:
identical blobs) and at `wine-11.23`; the test-only and fix-only selections
of `ci/wine-master.sh` (`git apply --include`/`--exclude`) on the same
tree; `gcc -fsyntax-only` of the three new Wine tests, of the changed
`get_file_name` and of `wd.h` with the new guard, against small stand-in
headers (not Wine's or mingw-w64's); `run.py` driven by a fake `wine` that
lists, crashes and hangs; `diff.py`, `harvest.py`'s parser and
`winetest_report.py` by `test_windiff.py`; `bash -n` of every script; the
workflow parsed with PyYAML. Not checked: that Wine builds with the patches,
that the tests pass on Windows and under the patched Wine and fail under the
unpatched one (the run does that), and that the check programs compile
with mingw-w64 (only the new code was syntax-checked, against stand-ins).
