<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# exp-windiff-1 — a machine that closes Windows-compatibility gaps by itself (experiment)

> **Status: the fix loop has run four times. Run 48603116245 (section 23),
> with the Windows tests given a temporary folder without a short name:
> all six patches passed all five steps, 19 of 19 predictions held, and
> the cached Wine tree was reused (34 s). Run 48585448430 (section 22) had
> measured the six patches with 0004 corrected: all six held steps 1 to
> 5a, and on Windows two lines of Wine's own test that 0005 un-marks
> failed, as predicted, because of the runner's short temporary path
> (section 22.4). Run 48452232023 (section 21) had caught the first 0004
> failing. Triage of the larger comparison done (section 17). Prior art
> searched (section 18).**
> Pull request 124, branch `exp/windiff`. Run 48367695435 (9 December 2026,
> started by hand on `9491d63`, scope "full", queue "all"), every job green,
> about 37 runner-minutes (Wine master's cold build 819 s): Windows Server
> 2025 reported 3,734 checks in 39 groups; Fedora 45's Wine 11.23 Staging and
> Wine master (`9f8c4ae4`, wine-11.22) differ from it in 503 checks each,
> master with the three queued patches in 493. 11 checks turned from
> different to same by `diff.py`'s count (15 by raw value), none from same to
> different; each patch's new conformance test failed on unpatched master,
> passed on patched master and passed on Windows. Triaged: 65 causes, of them
> **18 new** in 60 findings about Wine (30%): the kill criterion is not met;
> it fires only if a strict reading of "new" and a split of the two parameter
> buckets are applied together (section 17.4). The second half of the
> hypothesis, "fixes a useful share at low cost", is **not shown**: three
> fixes, the three smallest, of 18 new causes, kept in TUR's queue (section
> 1.1). The morning's reduced run 48320467667 (sections 4 to 7) and the
> failed run 43540505208 (section 4.5) are kept as they were measured.
> Run 48452232023 (10 December, `4f69ab4`, 36 minutes): 14 checks from
> different to same (6 causes), 0 from same to different; 16 of 17
> predictions held; 5 of 18 new causes now fixed with every step held, 4 of
> 17 if N4 is counted as known; "useful share at low cost" still **not
> shown** (section 21.5). Run 48585448430 (10 December, `0c37075`): 15
> checks from different to same (7 causes), 0 from same to different;
> 19 of 19 predictions held; 5 of 18 new causes fixed and the attribute
> half of N8 (4 of 17 and N8's half if N4 is known); still **not shown**
> (section 22.5). Run 48603116245 (10 December, `9df15c4`): the same 15
> checks and 0 regressions; on Windows 0 failures in added lines; the
> share fixed unchanged, still **not shown** (section 23.5).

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
  triage.tsv, predictions.tsv; wine-patches/ under LGPL-2.1-or-later, with
  six patches since section 20), .github/workflows/exp-windiff.yml,
  docs/reports/exp-windiff-1.md, docs/reports/exp-windiff-breakthrough-draft.md
  (a proposal for the owner, not a page of the site),
  docs/reports/exp-windiff-bug-drafts.md
- Modified: none
- Removed: none

BUILD
- Command: tests/experiments/windiff/checks/build.sh (mingw-w64) and
  ci/wine-build.sh (Wine master), in Fedora 45 containers in CI only;
  nothing was built on a development machine
- Result: run 48603116245: build passed; the cached Wine master tree
  was reused, the baseline build compiling only the 9 files the queue
  changes, from the compiler cache, in 34 s; the six patches applied and
  each built (0-5 s) (section 23.4).
  Run 48585448430: build passed; the six patches (0004 and 0005
  corrected) applied to master and to wine-11.23 and each built (0-5 s);
  Wine master built from scratch in 178 s with every compile served from
  the restored compiler cache (section 22.6).
  Run 48452232023: build passed; the six patches applied to master
  and to wine-11.23 and each built (2-10 s); the unpatched tree, restored
  from the cache, was rebuilt in full in 1,175 s (section 21.6).
  Run 48367695435: build passed; Wine master built cold in 819 s,
  the three patches applied to master (and apply to wine-11.23) and the
  patched tree rebuilt in 2 s (five files recompiled, wineserver,
  kernelbase.dll and kernel32_test.exe relinked, `wine-make-patched.log`).
  Run 48320467667: build passed. Run 43540505208: build passed (22 s), Wine
  build tree passed (16 min)
- Warnings: not read

TESTS
- Unit tests: diff.py on hand-made results and harvest.py's parser of
  Wine's .spec files against a checkout of Wine master, on the development
  machine (Python only, nothing compiled; `test_windiff.py`: 8 of 8 pass);
  diff.py re-run locally exactly as the Compare step does on run
  48367695435's results with the new triage.tsv (section 17.4) and on run
  48320467667's (section 17.4), and on run 48452232023's (section 21; it
  reproduces that run's summary.md), and on run 48585448430's (section
  22; it reproduces summary.md and differences.md byte for byte), and on
  run 48603116245's (section 23; it reproduces summary.md,
  differences.md and diff.json byte for byte)
- Integration tests: workflow exp-windiff, run 48603116245 (scope "full",
  queue "all", the same six patches; Windows tests with `TEMP` and `TMP`
  set to `C:\windiff-tmp`): 19 of 19 predictions held; every patch's test
  failed on unpatched master and passed on patched master and on Windows
  (0 failures in added lines on Windows); job conclusions not read for
  this write-up (section 23).
  Run 48585448430 (scope "full",
  queue "all", six patches, 0004 and 0005 corrected): 19 of 19
  predictions held; every patch's test failed on unpatched master and
  passed on patched master; on Windows 0 failures in added lines except
  kernel32 file.c 5853 and 5854, two lines of Wine's own test that 0005
  un-marks, failing on the runner's short temporary path as predicted
  (section 22.4); job conclusions not read for this write-up.
  Run 48452232023 (scope "full",
  queue "all", six patches): every job green; 16 of 17 predictions held;
  patch 0004's prediction and its conformance test failed (section 21).
  Run 48367695435 (scope "full", queue "all"): every job green; the queue's
  conformance tests run under unpatched and patched Wine master and on
  Windows (section 16). Run
  48320467667 (scope "reduced"): Compare exited 1 (fixed since)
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
- Run 48603116245 showed the cached Wine tree reused and 0005's two
  un-marked lines passing on Windows with a long-form temporary folder
  (section 23); what is still not shown is listed in section 23.6. A6
  and A7 (section 17) are still not done.
- The owner's decision in section 8.3: Wine does not take code a language
  model wrote, which changes what "every fix goes upstream" can mean.
- The owner's decision on the breakthroughs entry
  (docs/reports/exp-windiff-breakthrough-draft.md).
```

## The answer

**The loop closes, for small causes; whether it is worth it is not shown.**
One hand-started run (48367695435, about 37 runner-minutes) did every step
the task asked for, for each of three fixes: the fix's new conformance test
failed on unpatched Wine master, the patch applied (to master and to
wine-11.23), Wine rebuilt, the checks that showed the cause turned to
"same" with no check turning from "same" to "different", and the test
passed on patched Wine and on Windows Server 2025 (section 16). What that
does and does not establish:

- **Finding works, and the larger comparison confirms it.** 3,734 checks;
  503 differ under both Fedora's Wine 11.23 and Wine master. Triaged into 65
  causes: 18 new, 13 known to Wine, 27 irrelevant, 5 made by the set-up, 2
  undecided. New causes are 18 of 60 findings about Wine (30%), above the
  kill criterion's one in ten unless two conservative readings are combined
  (section 17.4). The console checks and the environment group, compared for
  the first time, added seven new causes (among them `ReadFile` ignoring Ctrl+Z, full-width
  characters taking one cell, `ExpandEnvironmentStrings` not expanding a
  variable after an undefined one, a missing export that kills a console
  program) and one known one (no virtual-terminal processing, bug 49780).
- **Fixing works for the three smallest causes.** `MoveFile` with no target
  deleting the file (N1), `SetEndOfFile` through a handle without write
  access (N3), an unterminated quote in `CreateProcess` (N11): 15 lines
  added and 4 removed in Wine's code, 102 lines of tests. 11 checks now match Windows
  (`diff.py`'s count; 15 by raw value), 0 regress. Of 29 checks that changed
  but still differ, 1 is run-to-run noise and 28 are steps of generated
  sequences that moved closer to Windows (23) or stayed as far (5); none
  moved away (section 16.3).
- **The second run: six patches, five held, one failed and was caught**
  (run 48452232023, section 21). 0004 to 0006 joined the queue with
  predictions written beforehand. 0005 (a file's name after a rename) and
  0006 (`ExpandEnvironmentStrings`) held every step; 0004 (`CopyFile` and
  the hidden attribute) applied and built, but its check stayed different
  and its own test failed on the patched Wine: a third fault (Wine cannot
  store HIDDEN on a read-only file when it does not run as root) that the
  first version missed. It was corrected and run again (next point). 14 checks match
  Windows, 0 by the strict measure regress; one step of a generated walk
  that had already left Windows' path no longer matches. 0005 also made
  two `todo_wine` checks of Wine's own tests pass, so N4 is known to Wine
  by two tests.
- **The third run: the correction held, and one step is not clean** (run
  48585448430, section 22). With 0004 corrected, all 19 predictions
  written before the run held, among them `CopyFile-copies-attributes`
  turning to "same"; every patch's test failed on unpatched Wine and passed
  on patched Wine; 15 checks match Windows (7 causes), 0 regress by the
  strict measure, and the same one step of a diverged walk as before by
  the step-level one. On Windows, two lines of Wine's own
  `test_GetFinalPathNameByHandleW` whose `todo_wine` 0005 removes fail:
  they compare with the runner's temporary path in its 8.3 short form
  (`RUNNER~1`), and they failed with the same messages in both earlier
  runs, before 0005 touched them. 0005's own new test and its ntdll
  assertion pass on Windows. By the loop's mechanical rule 0005 does not
  pass its Windows step in this run (section 22.4).
- **The fourth run: all six patches pass every step** (run 48603116245,
  section 23). The Windows test job now gives Wine's tests a temporary
  folder without a short name (`C:\windiff-tmp`). As predicted before the
  run, the two un-marked lines pass on Windows, and so do the other 12
  assertions of the same function that had failed the same way: kernel32
  `file` on Windows went from 35 failures to 21, ntdll `file` from 29 to 27
  (two reparse-point assertions with the same cause, not predicted). The
  checks are the same as in the third run (15 fixed, 0 regressed; one
  irrelevant check that was unstable on Windows before was compared this
  time), and the cached Wine tree was reused: 34 s instead of 178 s.
- **"A useful share at low cost" is not met as registered.** After four
  runs: 5 of 18 new causes fixed and the attribute half of N8 (4 of 17
  and N8's half if N4 is counted as known; sections 22.5, 23.5), all six of them
  small file-system and process behaviours chosen because they were
  tractable; the two most valuable new
  causes (locks, priority classes) were skipped as too large; nothing reaches
  a user: Wine's maintainers do not accept code a language model wrote
  (section 8.2) and TUR's image installs Fedora's Wine, not Wine with a
  queue (section 10). The CI cost is small (the first run: 37 runner-minutes,
  about 12 per fix if divided evenly; seconds of rebuild per patch in all
  four runs); the agent's own time was not measured.
- **Prior art (section 18).** Windows as the oracle for the same binary is
  Wine's own method; random operation sequences against a reference are a
  known technique; AI-written Wine patches with fail-before, pass-after
  tests, kept out of upstream, appeared in at least three public projects in
  2026. Not found: generated file-operation sequences with real Windows as
  the step-by-step oracle, and a measured loop over an independent check
  corpus that reports regressions as well as fixes. That is a combination,
  not a first.
- **The harvest does not point at these areas yet.** The five catalogue
  applications hit none of the checked functions except `GetTempPath2W`
  (section 3.2). The fixes are real differences from Windows, not fixes an
  application in TUR's catalogue was shown to need.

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

### 1.1 Where each part stands (run 48367695435)

| Registered part | Status | Evidence |
|---|---|---|
| (1)-(3) generate, run on both, diff | done | 3,734 checks on Windows, all 39 groups finished; 503 differ under Wine 11.23 and under master (section 17) |
| (4) write a fix to Wine | done for 6 causes | patches 0001-0006, each with a Wine-style conformance test (sections 16.1, 20.2); 0004 failed and was corrected (section 21.7); the correction held in runs 48585448430 and 48603116245 (sections 22, 23) |
| (5) verify on both | done | run 48603116245: every patch's test fails on unpatched master and passes on patched master and on Windows Server 2025, 0 failures in added lines there, with Wine's tests given a temporary folder without a short name; 15 checks fixed, 0 regressed by the strict measure, 1 step of a diverged walk by the step-level one (section 23). Before it, run 48585448430: every patch's test fails on unpatched master and passes on patched master; on Windows 0 failures in added lines except two lines of Wine's own test that 0005 un-marks, which fail on the runner's short temporary path, as they did before 0005 touched them (section 22.4); 15 checks fixed, 0 regressed by the strict measure, 1 step of a diverged walk by the step-level one. Before it, run 48452232023: five patches' tests fail on unpatched master, pass on patched master and on Windows; 0004's fails on patched master; the checks: 14 fixed, 0 regressed by the strict measure, 1 step of a diverged walk by the step-level one (section 21) |
| (6) queue for upstream | closed | Wine does not accept model-written code (section 8.2); the queue stays TUR's |
| "finds real, previously unrecorded differences" | supported | 18 new causes in 60 findings (30%); 7 of the 18 came from groups compared for the first time (5 console, 2 environment) |
| kill criterion (fewer than one new, relevant cause in ten) | not met | fires only if the strict reading of "new" and the split of I6/I7 are applied together: 9 of 101 (section 17.4), as in the first run (6 of 72) |
| "fixes a useful share of them at low cost per fix" | not shown | after run 48603116245: unchanged from run 48585448430 (section 23.5). After run 48585448430: 5 of 18 new causes and the attribute half of N8 (28%, or 33% counting the half), 4 of 17 and the half with N4 counted as known; all six fixes small file-system and process behaviours chosen because they were tractable; seconds of CI build per fix; agent cost not measured (section 22.5). After run 48452232023: 5 of 18 new causes (28%), 4 of 17 with N4 counted as known, at seconds of CI build per fix and an unmeasured agent cost; one in six failed at the first attempt (section 21.5). Before it: the registration gives no number for "useful share" or "low cost", so it is read by its words. Low cost: shown for the three smallest causes in CI (one 37-minute run, 2 s rebuild), not for the agent's time (not measured). Useful share: 3 of the 11 new causes of the first run, 3 of 18 now, 11 of 503 differing checks; picked for being small, while the two judged most valuable (N2, N6) were skipped as too large; and the fixes reach no user (not upstream, not in TUR's image). Three small fixes in one run are a proof that the loop works, not that it fixes a useful share |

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
| Wine master | built in CI from `9f8c4ae4d35c7ff4153267aba9618c026f5f5583` | `git ls-remote` on 14 November 2026: `master` and the tag `wine-11.22` are this commit; run 48320467667: NOT RUN (scope "reduced"); run 48367695435: built (`wine-version-build.txt`: wine-11.22), 64-bit, runner kernel 7.0.0-1020-azure |

Run 48367695435 used the Windows image win25-vs2026 20261129.326.1 (Windows
Server 2025 Datacenter 24H2, build 26100.33828, 8.3 names on,
LongPathsEnabled=1) and the same Fedora packages (wine-11.23-1.fc45, Staging;
runner kernel 7.0.0-1018-aws).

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

This section is the first run, 48320467667. Run 48367695435 is section 16.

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

The triage of the first run, 48320467667. The triage of run 48367695435,
with the console and environment groups, is section 17.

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

Run 48320467667 measured no fix (empty queue, no Wine master). The loop was
measured in run 48367695435: section 16. Of the three predictions in the
first version of this report, one was confirmed (`MoveFile` with a NULL
target deletes the file: N1, fixed since), one was wrong (`GetTempFileName`
with 0x10000: Windows treats it as 0 too), and the third (console modes)
holds in part: Windows refuses undefined mode bits and Wine accepts them
(I6), and Windows' pseudoconsole starts with virtual-terminal processing on
(K13).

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

Run 48367695435: the same twelve first divergences under Fedora's Wine and
Wine master. With the queue, sequence 9 gets past step 35 (patch 0002) and
next diverges at step 54, `link(d/x, d)` with `d` an open file shared only
for deletion: Windows 32, Wine 3, an error-code difference (I7). Patch 0002
also changed 33 chunks, in all twelve sequences (section 16.3).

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

Checked again on 9 December 2026 (section 18): nothing newer from Wine;
the Developer FAQ is quoted by a news site in October 2026 as answering
"No.".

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
(recorded), and TUR's queue on master. Run 48367695435 took about 37
runner-minutes with a cold Wine build (819 s); with the tree cached, about
25 is an estimate, not measured (run 48603116245 reused the tree, and its
unpatched build took 34 s, section 23.4; that run's runner-minutes were
not read).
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

- The fix loop ran four times (runs 48367695435, 48452232023,
  48585448430 and 48603116245; sections 16, 21, 22, 23), on three and then
  six small fixes, all against the same Wine master commit. The runs say
  the steps work for these fixes; they say nothing about how often they
  work for other causes.
- One Windows version is the oracle (section 2).
- Console checks run in a pseudoconsole, which Wine always hosts headless;
  a console in a window is not covered. 26 con.misc checks (control events,
  `FreeConsole`, aliases) have not run under Wine yet (A6), and 7 con.screen
  checks have no Windows value (A7).
- The triage is one reviewer's reading. Bugs.winehq.org could not be
  searched directly (bot check); "new" means not found in Wine's tests at
  wine-11.23 nor in the wine-bugs archive by the listed terms. Wine
  Staging's patches were not read, though Fedora ships Staging. Relevance
  and the cut between causes are judgements, and the kill criterion is
  sensitive to them (sections 5.3, 17.4).
- The checks cover files, paths, processes, the environment and the
  console only.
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

1. Done: run 48320467667 (scope "reduced", sections 4 to 7) and run
   48367695435 (scope "full", queue "all", sections 16 and 17).
2. Harness: guard `GetConsoleHistoryInfo` and `GetConsoleSelectionInfo` so
   the 26 con.misc checks after them run under Wine (A6); guard
   `CreateConsoleScreenBuffer(..., 2, NULL)`, which crashes Windows (A7);
   `create-stream-on-directory` is still "ok" then e=80 on Windows although
   the new diagnostic checks show a fresh directory with no streams both
   times (unexplained); `differences.md` lists sequence chunks after the
   first divergence under "untriaged: fuzz.seq-N" (section 17.1: not counted,
   but misleading; `diff.py` should label them).
3. The next fixes: section 19.
4. The owner's answers to section 12, question 1 first; the new causes are
   candidates for bug reports sent by a person.
5. `tur-runtime`: keep Wine's `fixme:` and `err:` lines of a failing run
   (section 3.1).
6. Rank the next areas from the harvest: its import census works since this
   run (33,471 imported functions of the five applications, none absent in
   Wine; it also counted an Inno Setup test package and the harness's
   `work/` folder, to be left out).

## 15. What the next run should be

The list written after run 48320467667 (rename the console program, guard
the crashing checks, fix the unstable checks and `diff.py`'s order, put a
first fix in the queue, repair the import census, name the commit) was
implemented and measured in run 48367695435 (section 16.4), except shorter
TRUNCATE_EXISTING walks. Next, in one branch commit and one run: the fixes
of section 19 with their tests, the guards of A6 and A7, and twelve more
seeds whose walks open with TRUNCATE_EXISTING only with write access (new
seeds rather than changed walks, so that the twelve existing sequences stay
comparable with this run).

## 16. The fix loop, measured (run 48367695435)

Run 48367695435, 9 December 2026, started by hand on `9491d63` with scope
"full" and queue "all". Every job green. The prediction written before the
run (section 16.1 of the previous version: "11 checks of 4 causes (N1, N3,
N11 and one I7) are expected to match Windows under Wine master with the
queue") is exactly what `diff.py` reported.

### 16.1 The fix queue

Three patches in `tests/experiments/windiff/wine-patches` (LGPL-2.1-or-later,
`series` in this order), against Wine master `9f8c4ae4` (`wine-11.22`).
Each was written from the checks' output on Windows, Microsoft's
documentation and Wine's source only (section 8); the author line is a
placeholder and none is for Wine (section 8.3).

| Patch | Cause | Change | Conformance test (Wine style, `ok()`) | Checks it was to turn from different to same (all did) |
|---|---|---|---|---|
| 0001 | N1 | `MoveFileWithProgressW` (behind `MoveFileW`, `MoveFileExW`, `MoveFileA`, `MoveFileExA`): a NULL target without `MOVEFILE_DELAY_UNTIL_REBOOT` fails with `ERROR_PATH_NOT_FOUND`; it used to call `DeleteFileW` | `test_move_file_null_target` (`dlls/kernel32/tests/file.c`): `MoveFileW(src, NULL)` and `MoveFileExW(src, NULL, 0)` fail with error 3 and the file is still there | `fsbasic.rename.MoveFile-null-target`, `MoveFileEx-null-target-no-flags` (Wine's e=2 there was the file already deleted by the call before: with the fix both give 3), `listing-after-null-target`: 3 |
| 0002 | N3 | the server's access check for `set_file_info` asks for `FILE_WRITE_DATA` when the class is `FileEndOfFileInformation`, as `NtSetInformationFile`'s documentation requires ("The caller must have opened the file with the FILE_WRITE_DATA flag set"); one line in `server/fd.c`, `get_set_info_class_access` | `test_eof_access` (`file.c`): `SetEndOfFile` through handles opened with `GENERIC_READ`, `FILE_APPEND_DATA` and `DELETE` fails with `ERROR_ACCESS_DENIED`, the size stays 10 | `fsbasic.io.append-handle-SetEndOfFile`, `content-after-append`, `overlapped-read-at-2`, `overlapped-read-short` (they read the file the call truncated), `SetEndOfFile-read-handle` (Wine's e=87 came from `ftruncate` on a read-only descriptor; triaged I7), and sequence 9's first divergent chunk `fuzz.seq-9.steps-020`: 6 |
| 0003 | N11 | `get_file_name` in `dlls/kernelbase/process.c`: a command line that opens a quote and never closes it names the program up to its end; before, the word-by-word search kept the quote in the name and never found the program | `test_unterminated_quote` (`dlls/kernel32/tests/process.c`): `CreateProcessW(NULL, "\"<own path>", ..., CREATE_SUSPENDED)` succeeds; the child is terminated at once | `proc.resolve.unterminated-quote.start`, `.ran`: 2 |

What could regress, from reading the code before the run: 0001, a Wine
component that relies on `MoveFileExW(x, NULL, 0)` deleting `x` (none found
in `kernel32`, `kernelbase`, `ntdll`, `msvcrt`, `server`; msvcrt's
`_wrename(old, NULL)` now fails instead of deleting); 0002, anything that
sets the end of a file through a handle without `FILE_WRITE_DATA`; 0003,
only command lines that start with an unclosed quote. Skipped: N6 (priority
classes) and N2 (locks), section 19.

### 16.2 The five facts, per fix

Sources: `windiff-wine-master/wine-master.md`, `apply-*.log` (empty: clean),
`wine-make-patched.log`, `patched-diffstat-built.txt`,
`windiff-winetests-windows/*.txt` and `added.diff` (which lines belong to
which test function), `windiff-report/summary.md`.

| Fix | 1. Test fails before (unpatched master) | 2. Applies | 3. Builds | 4. Checks fixed, regressions | 5a. Test passes after (patched master) | 5b. Passes on Windows |
|---|---|---|---|---|---|---|
| 0001 N1 `MoveFile` NULL target | 6 failures, all in `test_move_file_null_target` (file.c 6594-6622): lines 6609, 6610, 6611, 6616, 6617, 6620 ("MoveFileW succeeded", "source was removed", ...) | master and wine-11.23 | yes (`kernelbase/file.c` recompiled, `kernelbase.dll` relinked) | 3: `MoveFile-null-target`, `MoveFileEx-null-target-no-flags`, `listing-after-null-target` | 0 failures in the function | 0 failures in the function |
| 0002 N3 `SetEndOfFile` access | 6 failures, all in `test_eof_access` (file.c 6826-6870): 6856, 6857 three times, 6862 twice (GENERIC_READ: error 87; FILE_APPEND_DATA: succeeded, size 2; DELETE: error 6, size 2 left by the call before) | master and wine-11.23 | yes (`server/fd.c`, `wineserver` relinked) | 6 by `diff.py`: the 4 `fsbasic.io` checks of N3, `SetEndOfFile-read-handle` (triaged I7) and `fuzz.seq-9.steps-020`; 4 more sequence chunks by raw value (section 16.3) | 0 failures in the function; kernel32 `file` has 0 failures in all | 0 failures in the function |
| 0003 N11 unterminated quote | 1 failure, in `test_unterminated_quote` (process.c 5713-5737): line 5730, "CreateProcessW(...) failed, error 2" | master and wine-11.23 | yes (`kernelbase/process.c`) | 2: `unterminated-quote.start`, `.ran` (`.ran` was not reported before) | 0 failures in the function | 0 failures in the function |
| all three | 13 failures in added lines (12 file, 1 process) | 3 of 3 | 2 s with the compiler cache, after an 819 s cold build | 11 checks, 4 causes; **0** from same to different | 0 in added lines | kernel32 `file`: 35 failures, none in added lines (short-name temp paths, `*.` patterns, a trailing slash: the runner, not the queue); `process`: 0 failures |

Two qualifications. The kernel32 `process` test has 43 failures under both
unpatched and patched master; the sets differ by two lines: 5730 (the fix)
is gone, and 1741 "Wrong console mode" appears. That line is in
`test_Console`, which compares console modes that are never initialised when
the test runs without a console, as in this container (`modeIn` is set only
if `GetConsoleMode` succeeds, `kernel32/tests/process.c` L1609 and L1649;
the values at L1731 differ between the two runs too). It is outside the
added lines and not caused by the queue (an inference from the code).
Second, "passes on Windows" means no failure was reported in the added lines
and no skip message names them; Wine's test output does not list passing
`ok()` calls.

### 16.3 What else changed: the 29

Compared check by check against Windows, master and master with the queue
differ in 15 checks that turned from different to same (the 11 above and 4
sequence chunks after their sequence's first divergence, which `diff.py`
does not count), **0 that turned from same to different**, and 29 that
differ from Windows in both but changed. For each of the 29, three
references: Fedora's Wine 11.23 (another Wine, run in another job: it agrees
with master in every one of the 3,734 values except the one below), the two
passes inside each run (`run.py` marks a check unstable when they disagree),
and, for the sequences, each of the 20 steps of a chunk against Windows.

| Kind | Checks | What changed | Verdict |
|---|---|---|---|
| (a) noise | 1: `fsbasic.rename.ReplaceFile-listing-at-end` | unstable in all three Wine runs (two passes disagree); the leftover temporary file has a random name each time (`rf8095.tmp`, `rfB78A.tmp`, `rf3488.tmp`, ...) | run-to-run noise; not compared by `diff.py` |
| (b) closer to Windows | 23 sequence chunks in 12 sequences (22 after the first divergence, and `fuzz.seq-8.steps-040`, sequence 8's first divergent chunk) | in each, one or two steps now match Windows that did not; in 22 of them it is a `trunc` whose `SetEndOfFile` now fails with 5 as on Windows; in `seq-5.steps-180` it is the size and a read of a file that is no longer truncated | patch 0002 moved the walks onto Windows' path; mismatching steps in these chunks 163 on master, 137 with the queue |
| (b') changed, as far | 5 chunks (`seq-10.steps-180`, `seq-5.steps-360`, `seq-7.steps-160`, `seq-7.steps-200`, `seq-8.steps-160`) | a `trunc` (or a size) on a handle slot that on Windows is already closed (Windows `6/6`, invalid handle): the walks had diverged earlier; master `0/0`, with the queue `0/5` | the same number of mismatching steps; neither closer nor further |
| (c) further from Windows | 0 | no step that matched Windows on master stops matching with the queue | none |

All 28 sequence chunks are identical in Fedora's run and master's, and
stable within each run, so they are deterministic effects of patch 0002,
not noise. Defensible statement: **zero regressions by the strict measure
(same to different), and none by the step-level measure either**; the 29
are one known-unstable listing and 28 sequence chunks of which 23 moved
toward Windows and 5 changed without moving.

### 16.4 What changed in the harness results

| Defect (run 48320467667) | Fix | Result in run 48367695435 |
|---|---|---|
| A1: `con.exe` is the CON device under Wine; 284 checks never ran | the program is `wdcon.exe`; `run.py` keeps `--list`'s exit code and standard error | the five console groups ran under both Wines: 257 of the 284 checks reported, 83 differ (56 by value, 27 not reported); con.misc's child stops at `GetConsoleHistoryInfo`, which Wine does not export (N12; the 27 unreported checks are A6) |
| `proc.env` crashed Windows: 74 checks without a reference | one check runs in a child copy (`wd_guarded`) | Windows reports 82 proc.env checks, `set-null-name` = `crash=0xc0000005` (I21); 15 differ |
| A5: two crashes ended proc.resolve and proc.startup under Wine; 63 checks never ran | the same guard | 272 checks of the two groups compared, none in class crash; the guarded calls report `crash=0xc0000005` under Wine (I1) |
| `GetTempFileName.unique-0x10000` printed a clock-made name | prints the name's form | stable, same on both |
| `create-stream-on-directory`: "ok", then e=80 on Windows | two diagnostic checks before it | still "ok", then e=80; the diagnostics show a fresh directory with no streams both times: unexplained |
| `diff.py` walked the listing first | sequences walked in run order | every sequence filed by its first divergent step chunk; the same twelve as in the first run |
| the import census had no rows | both `objdump` formats parsed | 33,471 imported functions; none absent in Wine |
| the Windows test loop stopped at the first failing program | statuses kept per program | both test programs ran (exit 35 and 0) |

### 16.5 Runner-minutes

About 37 runner-minutes for the whole run (the lead's sum of the job
times; not re-read here). Of these, the wine-master job's own log accounts
for 819 s of cold build (the compiler cache had 1.5% hits), 342 s of checks
under master, 4 s for the queue's tests alone, 2 s for the patched rebuild
and 342 s of checks again. Predicted beforehand: about 64 realistic, 215 in
the worst case. The fix loop's marginal cost per fix in CI is small; the
cost that matters, the agent's time to write a patch and its test, was not
measured.

### 16.6 How the queue was checked before the run

`patch --dry-run` and `git apply --check` of the series on files downloaded
from `gitlab.winehq.org` at `9f8c4ae4` and at `wine-11.23`; the test-only
and fix-only selections of `ci/wine-master.sh`; `gcc -fsyntax-only` of the
new code against stand-in headers; `run.py` with a fake `wine`; `diff.py`,
the harvest parser and `winetest_report.py` by `test_windiff.py`; `bash -n`
of every script; the workflow parsed with PyYAML. The run then checked what
those could not: that Wine builds with the patches and that the tests fail
and pass where they should.

## 17. Triage of run 48367695435

Same definitions and evidence standard as section 5.1: "known" needs a
`todo_wine` (or a `broken()` that describes it) in Wine's tests at
`wine-11.23` or a bug number, with the line or the bug's text; "new" needs
the search, stated in the note; "artifact" needs proof from logs or source.
The full evidence is in each cause's note in `triage.tsv`; bugs were read
through the wine-bugs archive (`list.winehq.org/hyperkitty`, list wine-bugs).

### 17.1 Why the sequences appeared as untriaged

They were not re-keyed. All twelve sequences diverge first in the same chunk
as in run 48320467667 (sequence 9 too, on both unpatched Wines), and those
twelve chunks are triaged. What `differences.md` listed as "untriaged:
fuzz.seq-N" (18 to 20 rows each) are the chunks **after** the first
divergence: `differences.md` lists every row with a class
"after-divergence", and `diff.py` calls the triage without a class for them,
so no line limited by the fifth field can name them. They are not counted in
any table (summary, triage, kill criterion). A catch-all pattern was not
added: it would also swallow a sequence whose first divergence moves to an
untriaged chunk, which is exactly what happened to sequence 9 with the queue
(its new first divergence, step 54, is now triaged as I7). The right fix is
in `diff.py` (label after-divergence rows instead of triaging them), which
this report may not change.

### 17.2 The console: the environment or Wine?

The console checks run in a container without a display, in a pseudoconsole.
That Wine hosts it with `conhost --headless` is not the container's doing:
`CreatePseudoConsole` always starts conhost headless
(`dlls/kernelbase/console.c` L2251), on any machine, and a console program
started from a Unix terminal runs headless too (`--unix`). The missing display
shows only in the logs of con.screen and con.vt (`nodrv_CreateWindow`, "The
explorer process failed to start"); no compared check depends on a window
(the window-dependent calls, the title and `GetConsoleWindow`, either have
no Windows value (A7) or did not run (A6)). Of the 83 console differences:
none is made by the missing display; 1 is the harness crashing Windows (A7);
27 are unmeasured after Wine aborted at a missing export (N12 and A6); 1
follows from the headless mode itself (an all-black colour table, I26); the
rest are Wine's console implementation, chiefly the absence of
virtual-terminal processing (K13, 25 checks).

### 17.3 New causes, and lines added to old ones

| Cause | Checks | Class | Evidence (short) |
|---|---|---|---|
| N12 `GetConsoleHistoryInfo` not exported: a program importing it aborts (EXCEPTION_WINE_STUB 0x80000100) | 1 | new (relevance low: excluded in the strict reading) | stderr "unimplemented function KERNEL32.dll.GetConsoleHistoryInfo, aborting"; `kernel32.spec` L613 `# @ stub GetConsoleHistoryInfo`; no test; wine-bugs: 0 |
| N13 `ExpandEnvironmentStrings`: after an undefined `%name%` Windows rescans from the closing `%`, Wine copies `%name%` whole | 2 | new | `%%WD_A%%` gives `%one%` on Windows; `ntdll/env.c` L422-428; no such case in Wine's tests; wine-bugs: no match |
| N14 `GetEnvironmentVariableW` with a buffer over 32,768 characters says "too small"; values over 32,766 are cut | 2 | new (relevance low: excluded) | `kernelbase/process.c` L1695 (USHORT wraps), `ntdll/rtlstr.c` L180; the 40,000-character half is past the documented limit |
| N15 `ReadFile` on the console does not end input at Ctrl+Z | 2 | new | Windows n=0, Wine returns 0x1A; no test; wine-bugs: no match |
| N16 full-width characters take one cell | 1 | new | Windows cursor 4,0 after two CJK characters, Wine 2,0; no width logic in conhost; wine-bugs: no match |
| N17 wrapping off: text past the last column goes back to where the write started | 2 | new (relevance low: excluded) | `conhost.c` L2167, L2180; Wine's test writes only up to the edge |
| N18 `ScrollConsoleScreenBuffer` refuses a rectangle past the buffer or a negative destination | 1 | new (excluded: the two conditions are not separated) | `conhost.c` L2447-2452; no negative destination in Wine's tests |
| K13 no virtual-terminal processing (off by default; sequences stored as text when on) | 25 | known | bug 49780 "wineconsole mistakenly reports VT sequence support" (2020, still open in December 2025; bugs 57468 and 56597 duplicates); Wine's pseudoconsole test masks the bit (`console.c` L5359) |
| I22 Wine appends WINE*, SystemDrive, SystemRoot to every process's environment, unsorted | 5 | irrelevant | `ntdll/unix/env.c` L1032-1063, deliberate |
| I23 window rectangles in a pseudoconsole: Windows succeeds without effect, Wine follows the documentation | 2 | irrelevant (judgement) | the documentation says the call fails |
| I24 a stack overflow ends with exit code 1 under Wine, 0xC00000FD on Windows | 1 | irrelevant (crashes on both) | `ntdll/unix/virtual.c` L4644-4650, `abort_thread(1)` |
| I25 `GetConsoleMode` adds ENABLE_EXTENDED_FLAGS on Windows | 3 | irrelevant (judgement) | values only |
| I26 an all-black colour table in Wine's headless console | 1 | irrelevant (judgement) | `window.c` L1812 fills it only with a window |
| I27 `SetFilePointer` on a console succeeds on Windows | 1 | irrelevant (judgement) | documented as not for non-seeking devices |
| A6 con.misc checks not reported after the abort of N12 | 27 | artifact | the child ends at the call; fix: guard it |
| A7 con.screen crashes Windows at `CreateConsoleScreenBuffer` type 2 with no data | 1 (and 7 without a reference) | artifact | Windows child 0xC0000005 after `second-buffer.reactivate-first` |
| added to K1 (device names in a directory) | 1 | known (by mechanism, judgement) | `C:\wd\CONOUT$` is the console under Wine; same function `RtlIsDosDeviceName_U` (`ntdll/path.c` L73-124) |
| added to I1, I6, I7, I15 | 1, 17, 10, 2 | irrelevant | rules of section 5.1: refused arguments Wine accepts, error codes on calls that fail on both, letter case of names |

The new causes most likely to matter: N13 (a defined variable after a
literal `%` is not expanded: registry values, shortcuts, installers), N16
(every CJK console program), N15 (programs that read standard input with
`ReadFile` until end of input).

### 17.4 Counts and the kill criterion

`diff.py` re-run locally exactly as the workflow's Compare step does
(labels `fedora-11.23`, `master`, `master+queue`, `--base master --fixed
"master+queue"`):

| Target | new | known | irrelevant | artifact | untriaged | sum |
|---|---|---|---|---|---|---|
| fedora-11.23 | 38 / 18 | 168 / 13 | 234 / 27 | 60 / 5 | 3 / 2 | 503 / 65 |
| master | 38 / 18 | 168 / 13 | 234 / 27 | 60 / 5 | 3 / 2 | 503 / 65 |
| master+queue | 28 / 15 | 168 / 13 | 234 / 27 | 60 / 5 | 3 / 2 | 493 / 62 |

No difference falls through to a per-group "untriaged" entry; the only
untriaged causes are U1 and U2 from the first run. Re-running run
48320467667's results with the new file gives the first run's findings
unchanged (27 / 11, 142 / 12, 190 / 20, 3 / 2); its 376 artifact checks are
now 6 causes (A1 257, A6 27, A5 60, A3 24, A4 6, A2 2), because the 27
con.misc checks of A6 were not-emitted in both runs and cannot be told apart.

| Variant | new | findings | share |
|---|---|---|---|
| as triaged | 18 | 60 | 30% |
| U1 and U2 counted as new | 20 | 60 | 33% |
| artifacts counted as findings | 18 | 65 | 28% |
| strict "new": the first run's six (N1, N2, N3, N4, N9, N11) plus N13, N15, N16 | 9 | 60 | 15% |
| I6 and I7 split into one cause per mechanism (23 and 20) | 18 | 101 | 18% |
| both at once | 9 | 101 | **9%** |
| in checks rather than causes | 38 | 443 | 9% |

As in the first run (6 of 72), the criterion fires only when the strict
reading and the split are applied together; the registered measure is
causes. Known causes are 13 of 60 (22%): the kill criterion's premise, that
nearly everything is already in Wine's tests, is not what either run shows.

## 18. Prior art

Searched on 9 December 2026 (web search, the Wine source tree, the wine-devel
and wine-gitlab archives; papers by abstract). "Read" means the page itself
was fetched; "snippet" means only a search result. Not readable: Wine's wiki
(Clean Room Guidelines, Developer FAQ) and bugs.winehq.org (bot checks, not
bypassed), two paper PDFs.

| Work | What it does | How it differs from this spike | Source | Read |
|---|---|---|---|---|
| Wine's conformance tests | every test must pass on Windows; `todo_wine` marks known Wine failures, `broken()` accepted Windows behaviour; cross-built with MinGW | the same oracle idea, hand-written assertions, not recorded output diffed and triaged | Wine Developer's Guide, testing chapter (old copy: goma.googlesource.com/wine/+/refs/tags/wine-20040121/documentation/testing.sgml); `include/wine/test.h` | read |
| Wine's merge-request CI, WineTestBot, test.winehq.org | merge requests run winetest under Wine and on Windows 10 runners; the TestBot runs test patches on Windows VMs; test.winehq.org collects results from many Windows versions | long-established, multi-version; this spike adds nothing to the oracle idea | `tools/gitlab/test.yml` (raw.githubusercontent.com/wine-mirror/wine/master/tools/gitlab/test.yml); wine-devel thread KHYL4A27CIMWUVI4P2EXTPIYRKQH3EF4 | read; snippet |
| qarmin/Win32Fuzzer | calls about 7,300 Win32 functions with random arguments under Wine, looking for crashes | crash-only, no Windows comparison, no fixes | github.com/qarmin/Win32Fuzzer | read |
| SemperSupra WineBot PR 142, agent-dispatch PR 1010 (Oct-Nov 2026) | a plan for Windows/Wine differential qualification; one program on hosted Windows and Wine runners | 30 fixed cases, no generated sequences, no patches | github.com/SemperSupra/WineBot/pull/142, github.com/SemperSupra/agent-dispatch/pull/1010 | read |
| vbscript.rs issue 94 (Sep 2026) | generated VBScript on vbscript.rs and Wine, Windows' cscript as tie-breaker | a proposal for one interpreter; fixes sent as human merge requests | github.com/francisdb/vbscript.rs/issues/94 | read |
| gVisor's syscall tests | one suite runs under gVisor and under Linux, which is the reference | hand-written tests, not generated sequences; the closest structure | github.com/google/gvisor, test/syscalls/README.md | read |
| syzkaller differential prototype (D. Vyukov, LKML, Aug 2021) | random syscall programs on two kernels, error codes compared; false positives "the major issue" | the technique of section 7, on kernels | lkml.iu.edu/hypermail/linux/kernel/2108.1/02504.html | read |
| Groce, Holzmann, Joshi, ICSE 2007; MCFS (HotStorage 2021), Metis, DIFFuzzer, Hydra; SibylFS (SOSP 2015) | random or model-checked file-system operation sequences against a reference file system or a formal model, comparing return codes and state | the direct ancestors of the generated walks; Linux file systems, no Windows | cefns.nau.edu/~adg326/icse07.pdf; fsl.cs.sunysb.edu/docs/mcfs/mcfs-hotstorage21.pdf; 6826.csail.mit.edu/2019/papers/sibylfs.pdf | snippet |
| WSL1 with the Linux Test Project; ReactOS rostests | an existing suite run on a re-implementation (`todo_ros` in ReactOS's copy of Wine's tests) | existing suites, no generation; no automated comparison with Windows results found for ReactOS | learn.microsoft.com/archive/blogs/wsl/testing-the-windows-subsystem-for-linux; doxygen.reactos.org (wine/test.h) | snippet |
| PokeEMU, EmuFuzzer, "Testing CPU emulators" (ISSTA 2009) | generated instruction tests with real hardware as the oracle | the same oracle logic one layer down | people.eecs.berkeley.edu/~dawnsong (PokeEMU paper) | snippet |
| livingstaccato/space-wine (April 2026) | Claude-written `NtLockFile`/`UnlockFileEx` patches in an "upstream-first Wine patch queue"; GitHub Actions compares patched and unpatched Wine; claims Windows ground truth from standalone tools | the closest precedent for the fix loop; narrow (locks, fonts, an edit control), no survey of differences, how Windows runs are automated is not stated | github.com/livingstaccato/space-wine; wine-devel thread RSJSNJF6VLLWWJQUV7QNOFAU72VNGCGY | read (opening post only) |
| Grys73/wine (October 2026) | seven Claude-written Wine fixes with conformance tests said to pass on Windows 11 and Wine, kept out of upstream because of the rule | the same patch, test and policy stance; no systematic finding, no CI evidence stated | github.com/Grys73/wine | read |
| unxed/fix-it-in-wine (November 2026) | an agent skill for fixing Wine bugs: a test that fails on stock Wine and passes with the change; "code the agent writes is never offered to Wine" | starts from an application's bug; no Windows run evident | github.com/unxed/fix-it-in-wine/pull/10 | read |
| WineBench | a model re-implements a removed Wine function, judged by Wine's tests (14-20% pass) | Wine's tests as oracle, not Windows | github.com/banxiangao/winebench | snippet |
| Google's AI-powered patching, CodeMender, OSS-Fuzz; Anthropic's C compiler project | model-written fixes checked by sanitizer reproduction and tests; the compiler project used GCC as a known-good oracle | not compatibility layers; the GCC case is the nearest reference-oracle analogue | research.google/pubs/ai-powered-patching-the-future-of-automated-vulnerability-fixes/; anthropic.com/engineering/building-c-compiler | snippet |

**Wine's policy, current.** Alexandre Julliard on wine-devel, 9 April 2026
(read): "The legal copyright/licensing status of LLM output is currently not
well defined, so we can't accept such code." A wine-devel post of 27 April
2026 says the Clean Room Guidelines page "has been updated to include a note
about LLM code" (message IRNAUE5R6S43K4ZFYCHFK5Y6XLFN6WVE); the note's
wording ("Don't use an LLM tool to generate code. ...") is known only as
quoted by others (section 8.2). The Developer FAQ is quoted by a news site in
October 2026 as answering "No." with "The copyright and licensing status of
LLM-generated code is not well-defined" (mixed-news.com; not verified at the
wiki). Reviewers enforce it (merge request 10813, May 2026). Nothing newer
from Wine was found; nothing either way about bug reports or findings made
with a model's help.

**Assessment.** Known practice, with sources above: Windows as the oracle
for the same test binary (Wine since the early 2000s, in its CI today);
classing differences as known or new (`todo_wine`, `broken()`, the
TestBot); random operation sequences against a reference, comparing error
codes (Groce 2007 onwards, syzkaller's prototype, the file-system fuzzers);
model-written Wine patches with fail-before, pass-after tests held outside
upstream because of the rule (space-wine, Grys73/wine, fix-it-in-wine, all
2026). Not found, as of 9 December 2026: generated file-operation sequences
run on Wine with real Windows as the step-by-step oracle; a recorded-output
differ over thousands of named checks whose differences are triaged against
`todo_wine` lines and Wine's bugs; and one run that measures fixes and
regressions of a patch queue against such an independent corpus, with each
patch's own test also run on Windows. That is new in combination and in
measurement, not in any part. How sure: moderately (the search agent put
it at about 70% that no closer public system exists). It could miss
paywalled or non-English work, private tools at CodeWeavers or Valve, Wine
bug reports (unreadable here), and replies in the space-wine thread that
were not visible; most neighbours are weeks old, so "not found" is the
claim, never "first".

## 19. The next fixes

From the new causes still open. Size is the change in Wine plus its test;
risk is what could break.

| Cause | Change | Size | Risk | Verdict |
|---|---|---|---|---|
| N8 `CopyFile` drops HIDDEN/READONLY, copies the creation time | `copy_file()` (`kernelbase/file.c` L603): keep the source's attributes (`info.FileAttributes &= FILE_ATTRIBUTE_READONLY` today) and leave the creation time unset so the copy keeps its own | small: a few lines and a test | low on master; conflicts with Staging's kernel32-CopyFileEx patch (Fedora's package) | **next, 1** |
| N4 `GetFinalPathNameByHandle` after a rename | the server updates the name only of the handle that renamed (`set_fd_name`, `server/fd.c` L2969-2972); update the other open handles of the same inode | small to medium: about 20-30 lines in the server and a test | medium: server bookkeeping; children of a renamed directory stay stale (a partial fix, to be said) | **next, 2** |
| N13 `ExpandEnvironmentStrings` after an undefined name | on a name that is not a variable, copy the `%` and rescan from the closing `%` (`ntdll/env.c` L422-428) | small: a few lines, test rows in the existing tables | medium: every expansion in Wine goes through it (registry, wineboot); Windows' rule beyond the two checks is an inference to pin down with more rows on Windows first | **next, 3** |
| N15 Ctrl+Z ends `ReadFile` input | conhost's cooked and raw read paths return 0 bytes for a leading 0x1A on the byte (not the Unicode) read | small to medium | medium: the C runtime handles 0x1A itself; must not change `ReadConsole` | the alternate |
| N10 volume flags | add the flags to the fixed set (`ntdll/unix/file.c` L7398) | one line | wrong where the Unix file system lacks hard links (FAT, some FUSE mounts): needs a per-file-system answer | small but low value |
| N5 msvcrt argv splitting | an `_MSVCR_VER == 0` branch in `cmdline_to_argv` | small | bug 46721 changed the rule deliberately; which CRT the checks used is an inference | decide first which CRT, then small |
| N7 `OpenProcess` of an exited process | unknown: the mechanism in `server/process.c` is not established | unknown | unknown | diagnose before fixing |
| N9 `SetFileTime(-1)` must freeze the write time | per-handle state in the server and restoring the time after each write through that handle | medium to large | writes are done by the client on the Unix descriptor, not the server | too large for this method |
| N2 locks against reads and writes | every `ReadFile`/`WriteFile` would have to check the server's locks; reads and writes go straight to the Unix descriptor | large, architectural, with a performance cost | high | too large for this method |
| N6 priority classes | inheritance, two classes at once, the server's scheduling | large | medium | too large (section 16.1) |
| N16 full-width characters, K13 VT processing | cell widths and an escape-sequence parser in conhost | large | medium | too large; K13 is known upstream |

"Too large for this method" means: not writable from the checks' output
alone in one agent session with a test that pins the behaviour down, or
needing a design decision in Wine's architecture.

The first three rows were written as patches 0004 to 0006 on 10 December
2026, not yet built or run: section 20.

## 20. The next three fixes, written (not yet built or run)

Written on 10 December 2026 on the development machine, from run
48367695435's artifacts, Microsoft's public documentation and Wine's source
(files downloaded one by one from `gitlab.winehq.org/wine/wine/-/raw/` at
`9f8c4ae4` and at `wine-11.23`, read-only; no Windows source, disassembly or
ReactOS code). **Nothing here had been compiled or run when it was
written; run 48452232023 measured it since (section 21).** No measured
number of sections 1 to 19 changes; the triage file got two notes, not new
statuses (20.1).

### 20.1 The three causes, read again

| Cause | Windows (run 48367695435) | Wine 11.23 and master | What the code says | Verdict |
|---|---|---|---|---|
| N8 | `fsbasic.rename.CopyFile-copies-attributes` = `a=0x23`; `CopyFile-copies-times` = `write=kept creation=new` | `a=0x20`; `write=kept creation=kept` | Two separate faults for the attributes, and none in CopyFile for the time. (1) The check calls `SetFileTime` on the read-only hidden source first; `SetFileTime` sends `FileBasicInformation` with `FileAttributes` 0, and `NtSetInformationFile` (`dlls/ntdll/unix/file.c` L4915) passes the 0 to `fd_set_file_info()`, which clears READONLY and removes the HIDDEN extended attribute. wine-8.0 had `if (status == STATUS_SUCCESS && info->FileAttributes)`; wine-9.0 has not (two tags compared, not bisected). That is why Wine's copy is 0x20, not 0x21. (2) `copy_file()` (`dlls/kernelbase/file.c` L603) keeps only READONLY. (3) Creation time: Wine on Linux reports the write time as the creation time (`get_file_times()`, `*creation = *mtime`), so a copy that keeps the write time (as on Windows) always shows the old creation time: the mechanism of U1, not of CopyFile | small and safe for the attributes (two one-line changes); the time half is out of reach here. Patch 0004 |
| N4 | `fsbasic.rename.name-of-open-handle-after-rename` = `\\?\<CWD>\c` | `\\?\<CWD>\a` | `set_fd_name()` (`server/fd.c` L2969-2975) gives the new NT and Unix name only to the fd that renamed (`MoveFileW` opens its own handle); `GetFinalPathNameByHandleW` reads `fd->nt_name` of the other handle. **Correction to the triage**: Wine's own test records the same fault for `FileNameInformation` (`dlls/ntdll/tests/file.c` L1753, `todo_wine ok( !lstrcmpiW(fni->FileName, newpath + 2), ...)` on `handle2` after a rename through `handle`), which the first search (kernel32 tests only) missed; by section 5.1's rule N4 is *known*. Its status in `triage.tsv` stays as measured until the report is counted again; the note says so | small (about 25 lines in the server); medium risk (server bookkeeping). Patch 0005 |
| N13 | `proc.env.expand.double-percent-around` = `6 [%one%]`, `nested` = `9 [%WD_one%]` | `9 [%%WD_A%%]`, `12 [%WD_%WD_A%%]` | `RtlExpandEnvironmentStrings` (`dlls/ntdll/env.c` L422-428) copies an undefined `%name%` with its closing `%` and goes on after it; Windows goes on *from* the closing `%`. A port of the function to Python, with the old and the new rule, reproduces Wine's two values with the old rule, gives all 19 Windows values of `proc.env.expand.*` with the new rule, and gives the same strings and counts under both rules for every row of Wine's existing tests (`kernel32/tests/environ.c`, `ntdll/tests/env.c`) at every buffer size from 0 to 39 | small (the `len++` goes); every expansion in Wine goes through it, but only strings with an undefined `%name%` followed by a defined one change. Patch 0006 |

None turned out larger than it looked, so no other "new" cause was taken
instead. Bug tracker: searched only through the wine-bugs archive
(`list.winehq.org/hyperkitty/search`, list wine-bugs, 10 December 2026):
"SetFileTime read-only", "SetFileTime hidden", "SetFileTime readonly",
"readonly attribute cleared", "hidden attribute lost", "loses hidden
attribute", "CopyFile hidden": nothing; "SetFileTime attributes": bugs 41194
(ntfs-3g times) and 36958 (creation time); "CopyFile attributes",
"CopyFile read-only": bug 56573 only (a Staging-only uninitialised read,
closed); "GetFinalPathNameByHandle": 47787, 39569, 44648, 34851, 36073, none
about renames; "ExpandEnvironmentStrings": 34804, 42469, 52128, other
functions.

### 20.2 The patches

LGPL-2.1-or-later, in `tests/experiments/windiff/wine-patches`, after 0001
to 0003 in `series`; the author line is the same placeholder.

| Patch | Change | Sources stated in the patch | Conformance test (Wine style) | Assertions that must fail on unpatched master |
|---|---|---|---|---|
| 0004 | `copy_file()`: the copy gets the source's attributes masked to those [MS-FSA] lets `FileBasicInformation` set (READONLY, HIDDEN, SYSTEM, ARCHIVE, TEMPORARY, OFFLINE, NOT_CONTENT_INDEXED) instead of READONLY only; `NtSetInformationFile(FileBasicInformation)` calls `fd_set_file_info()` only when `FileAttributes` is not 0 | CopyFile on Microsoft Learn ("File attributes for the existing file are copied to the new file"); [MS-FSA] 2.1.5.15.2 ("If InputBuffer.FileAttributes != 0"); the windiff observation; Wine's source (wine-8.0's guard, `SetFileAttributesW`'s "make sure it's not zero") | `test_CopyFile_attributes`, `dlls/kernel32/tests/file.c`: a read-only hidden file is copied (`CopyFileA(..., TRUE)`): the copy has both bits; `SetFileTime` through a `FILE_WRITE_ATTRIBUTES` handle: the source keeps both bits. Masked to the two bits, because Wine adds ARCHIVE to every file (K4) | file.c 1272 (copy 0x21), 1286 (source 0x20): 2 |
| 0005 | `set_fd_name()`: after a successful rename, every other fd of the same inode whose Unix name is the old one gets the new Unix and NT name (and its `closed` record the new Unix name, so delete-on-close removes the renamed file). Handles opened through another hard link keep their name; handles below a renamed directory are not changed (a partial fix, said in the patch) | the windiff observation; Wine's own `todo_wine` test; Wine's source | `test_GetFinalPathNameByHandle_rename`, `dlls/kernel32/tests/file.c`: open with full sharing, `MoveFileW` by name, the handle's final path ends in the new name (only the last component is compared: the runner's temporary directory may be given in 8.3 form); and the `todo_wine` of `dlls/ntdll/tests/file.c` L1753 removed (the statement put on one line, so that the whole of it is an added line for `winetest_report.py`) | kernel32 file.c 5939; ntdll file.c 1753, twice (`test_file_rename_information` runs for `FileRenameInformation` and `FileRenameInformationEx`): 3 |
| 0006 | `RtlExpandEnvironmentStrings`: on a name that is not a variable, copy the `%` and the name and continue at the closing `%` | the windiff observation; Wine's source | `test_ExpandEnvironmentStrings_undefined`, `dlls/kernel32/tests/environ.c`: seven rows taken from the Windows values with the variable renamed (`TVAR`=`WINE` as in the existing table): `%%TVAR%%` -> `%WINE%`, `%TVAR_%TVAR%%` -> `%TVAR_WINE%`, and five rows that keep their value on both rules (`a%%b%%c`, `%%%`, `% TVAR %`, `%TVAR%x%`, `%TVAR2%`) | environ.c 697 and 698 for rows 0 and 1: 4 |

Line numbers are those of the tree with all six patches' tests applied (as
`ci/wine-master.sh` builds it). With the queue the tests must pass under
patched master and on Windows. No `todo_wine` is used for what a patch
fixes. The two test files the queue now also changes, `kernel32/tests/environ.c` and `ntdll/tests/file.c`,
are built already (`wine-build.sh` enables the tests of kernel32,
kernelbase and ntdll) and `collect_winetests` picks up every test file the
queue changes, so `kernel32_test.exe environ` and `ntdll_test.exe file` now
run under unpatched and patched master and on Windows with no further
harness change.

### 20.3 Predictions

In `tests/experiments/windiff/predictions.tsv`, which the Compare step now
judges (`diff.py --predict`, with `--kept` so that a patch the harness left
out is reported as such, not as a wrong prediction). For 0004 to 0006:

| Check | Patch | Predicted with the queue |
|---|---|---|
| `fsbasic.rename.CopyFile-copies-attributes` | 0004 | same (`a=0x23`) |
| `fsbasic.rename.CopyFile-copies-times` | 0004 | still different (`creation=kept`: Wine's creation time is the write time) |
| `fsbasic.rename.CopyFile-onto-hidden` | 0004 | still different (I5, untouched) |
| `fsbasic.rename.name-of-open-handle-after-rename` | 0005 | same |
| `proc.env.expand.double-percent-around` | 0006 | same (`6 [%one%]`) |
| `proc.env.expand.nested` | 0006 | same (`9 [%WD_one%]`) |

So 4 more checks from different to same (15 with 0001 to 0003 by
`diff.py`'s count), 3 causes (N8 stays open for its time half), none from
same to different. The judgement run on run 48367695435's own results
(which had only 0001 to 0003) gives 13 of 17 as predicted and the four new
"same" rows not as predicted, as it must. What else could change, from the
code: generated sequences copy files (`copy` steps) and may now carry HIDDEN
or SYSTEM into a copy, and with 0005 a delete-on-close handle that outlives
a rename now deletes the renamed file; none of the twelve first-divergent
chunks contains such a step (each chunk's mismatching steps were listed),
so changes are expected only in chunks after the first divergence, which
are not counted. Test outcomes predicted: on unpatched master 9 failures in
the new added lines (2 + 3 + 4) besides the 13 of 0001 to 0003; under
patched master and on Windows 0. One exception is possible on Windows: if
Server 2025 returns the 8.3 form of the temporary directory from
`FileNameInformation`, ntdll file.c 1753 fails there, and then the
unchanged assertion two lines above it (L1748, on the renaming handle)
fails too; that would be the runner, not the patch.

### 20.4 How the patches were checked without building

- **Context.** For every hunk, `git apply --check` and `git apply` against
  the downloaded files of `9f8c4ae4` and of `wine-11.23` (pristine trees:
  the downloaded files with 0001 to 0003 reverse-applied), in five
  selections: the whole series in order; the tests only, in order (step 3);
  the fixes only, cumulatively (the harness's fallback); each new patch
  alone on the unpatched tree; 0004 to 0006 without 0001 to 0003. All
  applied in both trees. The files the new patches touch are identical in
  the two trees except `dlls/ntdll/tests/file.c`, where wine-11.23 changed
  the lines after the `todo_wine`; that hunk is made with two lines of
  context (both identical in the two trees) instead of three, so it applies
  to both.
- **Code, by reading.** Declarations at the top of each block; every
  identifier checked against the file it is used in (`strdup`, `malloc`,
  `memcpy`, `LIST_FOR_EACH_ENTRY` are used elsewhere in `server/fd.c`;
  `wcsrchr` is declared in the same header as the `wcscpy`/`wcscat` that
  `kernel32/tests/file.c` already uses; `environ.c` does not include
  `<string.h>`, so its test does not call `memset`); format strings (`%lu`
  and `%#lx` for DWORD, `%u` for `unsigned int`); `fd->closed` is set for
  every fd on an inode's `open` list (`open_fd`, `dup_fd_object`).
- **The expansion rule**, by the Python port (20.1).
- **The harness**, by running `ci/wine-master.sh` with stand-ins for make,
  Wine and `runuser` on the downloaded tree: all patches good; a test of
  0004 that does not compile (0004's test left out in both steps, its fix
  kept and measured); a fix of 0005 that does not compile (0005 left out,
  0006 still applied and measured); 0001 that does not apply (0001 and
  0002, whose context depends on it, left out; 0003 to 0006 measured).
- **Not done**: no compiler (`gcc -fsyntax-only` against stand-in headers,
  as in section 16.6, was not run this time: the task forbade compilers on
  this machine), no Wine run, no Windows run.

Confidence, said plainly: that the patches apply to master and to
wine-11.23, high (checked mechanically). That they compile: 0006 high (a
deleted line and a comment); 0004 high (a guard and a mask of existing
constants; the test uses only calls the file already uses); 0005 fairly
high (new loop in the server written against the struct as it is; a
mistake would show as a build failure, which the harness now isolates).
That the tests fail and pass where predicted: 0006 high (the rule is pinned
by 19 Windows values); 0004 high for the copy assertion, fairly high for
the `SetFileTime` assertion (Windows' direct value for the source was not
printed by the check program, only implied by the copy's 0x23); 0005 high
for the kernel32 test, medium for the de-`todo_wine`d ntdll assertion on
Windows (the 8.3 question above).

### 20.5 The harness: one bad patch no longer sinks the queue

Until now a patch that did not build made `wine-master.sh` drop all the
queue's tests and, failing that, try the fixes one by one; a test that did
not compile in the tests-only step meant no test ran at all. Now both steps
go patch by patch, rebuilding after each (seconds with the cached tree):

- tests-only step: a patch whose tests do not apply or do not build is
  left out of the step and logged; the other tests are built and run;
- whole-queue step: a patch that does not apply is skipped; one that does
  not build is rebuilt without its tests and kept if its fix builds, else
  reversed and left out; the patches after it are still applied and
  measured. Every outcome goes to `wine-master.md` when it happens, and the
  kept patches to `patches-kept.txt` (for `diff.py --kept`).
- Hard time limits: the whole build script 3000 s (the cold build took 819
  s), each incremental make 900 s (the patched rebuild took 2 s), the
  wine-11.23 fetch 300 s. `wine-build.sh` itself is unchanged, so the
  cached tree's key stays valid.

The workflow: the Compare step passes `--predict` and `--kept`; the Windows
test job, which now runs four test programs (kernel32 file, process,
environ; ntdll file) of at most 180 s each, has a step limit of 18 minutes
and a job limit of 25 (were 15 and 20), and when it receives no test
programs it says "queue=none" and passes if that was the input, and fails
with an error otherwise.

The pre-run checklist, walked on the final files:

| Point | Result |
|---|---|
| 1. background processes, `wait`, loggers | `wine-master.sh`, `wine-build.sh`, `wine-common.sh`, `wine-fedora.sh` and the workflow start nothing with `&` and have no `wait`. `harvest.sh` starts `Xvfb &` without keeping its PID and ends it with `pkill Xvfb`; the container's end is the hard end. Not changed (changing `harvest.sh` would invalidate the harvest cache for no gain); a `wait` on it does not exist, so none can hang |
| 2. artifacts | every `download-artifact` names one artifact and has its own path, except the report's, which takes `windiff-*` by pattern into per-artifact directories on purpose. Consumers: the Windows and Wine jobs fail on a missing `windiff-bin`; the Windows test job now fails loudly on missing test programs when queue=all; Compare fails without Windows results and treats the others as optional (`[ -s ]`). Every upload has `if: always()` |
| 3. `set -e`/`pipefail` | workflow steps run `bash -eo pipefail`: optional `cat`/`ls`/`du`/`tail`/`head` end in `\|\| true`; Compare's `{ ...; } \| tee` group ends in `cat ... \|\| true`, so it cannot fail the step after the report was written, and `diff.py` failing still does (it runs before, outside the group). `wine-master.sh` runs `-uo pipefail` without `-e` on purpose and checks each status itself; the new `[ ... ] && log` lines are harmless there |
| 4. inputs | scope reduced: `wine-master` and the Windows test job are skipped (`if: inputs.scope == 'full'`), `report` still runs (`needs` with `!cancelled()`), Compare leaves the master columns out and judges no prediction (no `--fixed`). scope full, queue none: `wine-master` measures master only and writes no test programs; the Windows test job says so and passes; Compare has no `master+queue`. scope full, queue all: everything. `only`: passed to `run.py` on all three machines; it does not affect the conformance tests. If `wine-master` fails, the Windows test job is skipped (`needs`), and Compare still runs |
| 5. results after every unit, per-patch failure | `run.py` rewrites its results after every group; `wine-master.md` gets a line per patch as it is applied and built; a bad patch is now isolated as described above |
| 6. time limits | build job 10 min (measured 42 s); Windows 20/15 (about 2 min); Fedora's Wine 30/25 (about 7 min); `wine-master` 100/90 (the whole run took 37 min, its cold build 14), with the new command limits inside; Windows tests 25/18 (four programs, 180 s each at most); harvest 25 (3 min); report 10. `run.py` limits each group to 120 s; there is no limit on the whole of `run.py` inside `run_checks` (it is in `wine-common.sh`, which the harvest cache key includes; the step limit bounds it) |
| 7. what a push starts | `exp-windiff` only by hand (`workflow_dispatch`). A push of this branch (pull request 124) starts `gate` (every pull request) and `base-mirror` (its paths include `.github/workflows/**`, and this change edits `exp-windiff.yml`); no other workflow's paths match `tests/experiments/**` or `docs/reports/**` |

### 20.6 Bug report drafts

`docs/reports/exp-windiff-bug-drafts.md`: one plain draft per cause for
0001 to 0006 (seven, because N8 is two faults), with the Windows and Wine
behaviour, a minimal test (not compiled here), and no patch; draft 5
(CopyFile and HIDDEN on its own) is marked as not yet seen on its own and
to be confirmed before filing, and draft 6 notes that Wine's tests already
record N4.

## 21. The fix loop, measured again (run 48452232023)

Run 48452232023, 10 December 2026, started by hand on `4f69ab4` (the
Compare step's first line names the commit), scope "full", queue "all":
the six patches of `series`, 0001 to 0006, with the predictions of
section 20.3 in `predictions.tsv`. Every job green. Wall time 36 minutes.
Every number below was read again from the run's artifacts, and `diff.py`
re-run locally exactly as the Compare step runs it reproduces the run's
`summary.md` line for line. **One prediction failed: patch 0004 did not
make its check match Windows, and its own conformance test failed on the
patched Wine. The first attempt at this fix failed the loop, and the loop
caught it** (21.7).

### 21.1 The five steps, per patch

Sources: `windiff-wine-master/wine-master.md` and `apply-*.log` (all
empty), `wine-make-*.log`, `windiff-winetests-windows/*.txt` and
`added.diff`, `windiff-report/summary.md`. Line numbers are those of the
tree with all six patches' tests applied. "Builds" is the incremental
make after the patch was applied (the harness of section 20.5 rebuilds
after each patch).

| Patch | Applies to master / to wine-11.23 | Builds | 1. Test fails before, in added lines (unpatched master, tests only) | 4. Checks changed as predicted | 5a. Test after (patched master), added lines | 5b. Test on Windows Server 2025, added lines |
|---|---|---|---|---|---|---|
| 0001 N1 | yes / yes | 10 s | 6: file.c 6697, 6698, 6699, 6704, 6705, 6708 | 3 of 3 | 0 failures | 0 failures |
| 0002 N3 | yes / yes | 6 s | 6: file.c 6945 (three times), 6944, 6950 (twice) | 6 of 6 | 0 | 0 |
| 0003 N11 | yes / yes | 5 s | 1: process.c 5730 | 2 of 2 | 0 | 0 |
| 0004 N8 | yes / yes | 6 s | 2: file.c 1272 "copy has attributes 0x21", 1286 "source has attributes 0x20" | **2 of 3**: `CopyFile-copies-times` and `CopyFile-onto-hidden` still differ, as predicted; **`CopyFile-copies-attributes` NOT**: `a=0x20` became `a=0x21`, Windows `a=0x23` | **2 failures**: 1272 "copy has attributes 0x21", 1286 "source has attributes 0x21" | 0 |
| 0005 N4 | yes / yes | 8 s | 3: kernel32 file.c 5939; ntdll file.c 1753 (twice, once per information class) | 1 of 1 | 0 failures; **2 todo_wine checks of an existing test now pass** (file.c 5851, 5852; 21.4) | 0 (the 8.3 risk for ntdll 1753, section 20.3, did not happen) |
| 0006 N13 | yes / yes | 2 s | 4: environ.c 697 and 698, rows 0 and 1 | 2 of 2 | 0 | 0 |
| all six | 6 of 6 | patched build 0 s after the six | 22 (environ 4, file 15, process 1, ntdll 2), as predicted (13 + 9) | 16 of 17 | 2 (both 0004) | 0 |

So 0001 to 0003 held every step again; 0005 and 0006 held every step the
first time they ran (0005 with the qualification of 21.4); 0004 failed
steps 4 and 5a. Kept by the harness: all six (`patches-kept.txt`); no
patch was left out, so the per-patch fallback of section 20.5 was not
exercised by a real failure. The build of 0004 recompiled
`dlls/kernelbase/file.c` and `dlls/ntdll/unix/file.c` and relinked
`kernelbase.dll` and `ntdll.so` (`wine-make-0004-*.log`): the patch was
built and loaded; it did not do enough.

### 21.2 Predictions

`diff.py --predict`, as the Compare step printed it: 17 predicted checks,
16 as predicted, 1 not; none turned to "same" without a prediction.

| Check | Patch | Predicted | master | master+queue | Verdict |
|---|---|---|---|---|---|
| `fsbasic.rename.MoveFile-null-target` | 0001 | same | different | same | as predicted |
| `fsbasic.rename.MoveFileEx-null-target-no-flags` | 0001 | same | different | same | as predicted |
| `fsbasic.rename.listing-after-null-target` | 0001 | same | different | same | as predicted |
| `fsbasic.io.append-handle-SetEndOfFile` | 0002 | same | different | same | as predicted |
| `fsbasic.io.content-after-append` | 0002 | same | different | same | as predicted |
| `fsbasic.io.overlapped-read-at-2` | 0002 | same | different | same | as predicted |
| `fsbasic.io.overlapped-read-short` | 0002 | same | different | same | as predicted |
| `fsbasic.io.SetEndOfFile-read-handle` | 0002 | same | different | same | as predicted |
| `fuzz.seq-9.steps-020` | 0002 | same | different | same | as predicted |
| `proc.resolve.unterminated-quote.start` | 0003 | same | different | same | as predicted |
| `proc.resolve.unterminated-quote.ran` | 0003 | same | not-emitted | same | as predicted |
| `fsbasic.rename.CopyFile-copies-attributes` | 0004 | same | different | different | **NOT as predicted** |
| `fsbasic.rename.CopyFile-copies-times` | 0004 | different | different | different | as predicted |
| `fsbasic.rename.CopyFile-onto-hidden` | 0004 | different | different | different | as predicted |
| `fsbasic.rename.name-of-open-handle-after-rename` | 0005 | same | different | same | as predicted |
| `proc.env.expand.double-percent-around` | 0006 | same | different | same | as predicted |
| `proc.env.expand.nested` | 0006 | same | different | same | as predicted |

Section 20.3 predicted "4 more checks from different to same (15 with
0001 to 0003 by `diff.py`'s count), 3 causes". Measured: 14 checks (3 more
than the 11 of 0001 to 0003, not 4), 6 causes in `diff.py`'s list (N1,
N3, N4, N11, N13 and I7, the one `SetEndOfFile-read-handle` check), of
which the new ones are N4 and N13 (2, not 3: N8's attribute half failed).

### 21.3 Regressions, by the two readings of section 16.3

Checks compared check by check against Windows, master and master with the
queue (values, not only classes):

| Kind | Checks | What changed |
|---|---|---|
| different to same | 18 | the 14 above, and 4 sequence chunks after their sequence's first divergence that now match completely (`seq-2.steps-100`, `seq-4.steps-280`, `seq-5.steps-080`, `seq-11.steps-100`), which `diff.py` does not count |
| **same to different (strict regressions)** | **0** | of the 3,005 checks `diff.py` classed "same" on master |
| changed, still different | 36 | 1 run-to-run noise (`ReplaceFile-listing-at-end`, unstable in every Wine run); 1 `CopyFile-copies-attributes` (0x20 to 0x21: READONLY now kept, HIDDEN missing, 21.7); 34 sequence items, below |

Step by step for the 38 sequence chunks that changed (the 34 still
different and the 4 that now match), against Windows: 203 mismatching
steps on master, 166 with the queue. 32 chunks moved closer (no step lost,
at least one gained), 5 stayed as far (`seq-5.steps-360`, `seq-7.steps-160`,
`seq-7.steps-200`, `seq-8.steps-160`, `seq-10.steps-180`: a `trunc` or a size
on a handle that is already closed on Windows, as in section 16.3), and
**1 has a step that matched Windows on master and no longer does**:
`fuzz.seq-2.steps-380`, step 391, `del(c)`: Windows 0, master 0, with the
queue 2 (the chunk as a whole went from 10 mismatching steps to 9: two
other steps now match). The final listing of sequence 2 changed too
(master `a/|b|d|e`, with the queue `a/|b|e`, Windows `a|b|d/|e`), still
different. Every changed chunk is stable within each run, and master's
value equals Fedora's Wine in all of them, so none is noise.

That one step is a consequence of a state that had already diverged
(inference from the steps, not traced in Wine): at step 356 Windows
refuses `move(c,d,1)` (5, `d` is a directory there) while Wine moves `c`
onto the file `d`; `c` had been opened at step 336 with
`FILE_FLAG_DELETE_ON_CLOSE`; with patch 0005 the renamed file is now
deleted when that handle closes, as Windows does for a renamed
delete-on-close file (sequence 5, steps 105, 112, 114 and 115, shows the
same pattern on its own: `b` opened delete-on-close, renamed to `a`, the
handle closed, `link(d/x,a)` then gives 2 on Windows and with the queue, 3
on master). On master `copy(d,c,0)` at step 380 recreated `c`, so the
later `del(c)` matched Windows by coincidence; with the queue `d` is gone,
`c` is not recreated, and `del(c)` fails. Defensible statement: **zero
regressions by the strict measure; by the step-level measure one step, in
a chunk after sequence 2's first divergence, where the walk had already
left Windows' path** (section 16.3 counted none; this run counts one).

Which patches made which changes: master's values are identical in runs
48367695435 and 48452232023 except `ReplaceFile-listing-at-end` (noise) and
`proc.exit.code.stack-overflow` (below); with the queue, the two runs
differ in 12 checks, the effects of 0004 to 0006: `CopyFile-copies-attributes`,
`name-of-open-handle-after-rename`, the two `expand` checks, those two
noisy checks, and 6 sequence items (`seq-2.steps-360`, `steps-380` and the
listing, `seq-4.steps-300`, `seq-5.steps-100`, `steps-120`), all of them
`del`, `copy`, `link` and `rmdir` results on files a delete-on-close
handle had renamed: 0005, as section 20.3 said could happen ("only in
chunks after the first divergence, which are not counted"). Fedora's Wine
and master differ in 2 of 3,735 values: the noisy listing, and
`proc.exit.code.stack-overflow` (Fedora 0x1, master 0xC00000FD as on
Windows; in run 48367695435 master gave 0x1: not deterministic under
master, I24).

### 21.4 Failures outside the added lines

The four test programs' outputs compared line by line, unpatched against
patched master (temporary names, pointers and thread ids masked), and each
against Windows:

| Test | Unpatched master | Patched master | What differs, line by line | Windows Server 2025 |
|---|---|---|---|---|
| kernel32 `file` | 15 failures, all in added lines | summary "4 failures": 2 in added lines (0004) **and 2 "Test succeeded inside todo block" outside them**, file.c 5851 and 5852 | the 13 added-line failures of 0001, 0002, 0005 gone; 1286's value 0x20 to 0x21; 5851 and 5852 from "Test marked todo" to "Test succeeded inside todo block"; todo count 241 to 239 | 35 failures, none in added lines; the same 35 messages as in run 48367695435 (short-name temporary paths, `*.` patterns, a trailing slash) |
| kernel32 `process` | 49 (44 "Test failed" lines) | 48 (43) | 5730 gone; 1731 "Console:OutputMode expected ..." with another uninitialised value (section 16.2); the 5 counted but unprinted failures are the same in both | 0 |
| kernel32 `environ` | 4, all in added lines | 0 | only those 4 | 0 |
| ntdll `file` | 2, both 1753 | 0 | only 1753 twice; the rest is pointers and temporary names | 29, none in added lines, none near line 1753 (`io.Status` expectations of Server 2025, short-name paths) |

So the queue added no failure outside its lines except one kind: patch
0005 made two existing `todo_wine` checks pass. They are in
`test_GetFinalPathNameByHandleW` (wine-11.23 `kernel32/tests/file.c`
L5806-5807): after `MoveFileW` renames the file, the open handle's final
path must be the new name, marked `todo_wine`. Wine's harness counts a
todo that passes as a failure (the summary said 4, the exit status was 4),
the check programs cannot see it, and `winetest_report.py` did not show it
(it counted todo successes only inside the added lines). It is not a
behaviour regression: it is Wine's own test recording the very fault 0005
fixes, so **N4 is known by two of Wine's tests**, not one (section 20.1
found the ntdll one). A Wine-style patch must remove those two
`todo_wine`; the corrected 0005 does (21.8).

### 21.5 Triage before and after, and the open question

`diff.py`'s triage of this run (differing checks / distinct causes):

| Target | new | known | irrelevant | artifact | untriaged | differing |
|---|---|---|---|---|---|---|
| fedora-11.23 | 38 / 18 | 168 / 13 | 233 / 26 | 60 / 5 | 3 / 2 | 502 |
| master (before) | 38 / 18 | 168 / 13 | 232 / 25 | 60 / 5 | 3 / 2 | 501 |
| master+queue (after) | 25 / 13 | 168 / 13 | 232 / 25 | 60 / 5 | 3 / 2 | 488 |

Irrelevant stays at 232 / 25 with the queue although `SetEndOfFile-read-handle`
(I7) now matches: sequence 9's first divergence moves to `steps-040`, also
I7. Against run 48367695435 counted with the same file (section 17.4:
503 / 65), master has two fewer irrelevant checks: I24 (master matched
Windows this time, above) and I20 (`TerminateThread-main` was unstable on
Windows this time and is not compared).

The registered question, "fixes a useful share of them at low cost per
fix", after two runs of the loop:

| Reading | New causes fixed (all five steps held) | Share | In checks |
|---|---|---|---|
| as triaged (N4 new) | 5 of 18: N1, N3, N4, N11, N13 | 28% | 13 of 38 new-cause checks |
| N4 reclassified as known (sections 20.1, 21.4) | 4 of 17, and one known cause | 24% | 12 of 37 |
| strict "new" of section 17.4 (9 causes) | 5 of 9 | 56% | |
| strict, N4 known | 4 of 8 | 50% | |
| attempted | 6 tried, 5 held, 1 (N8's attribute half) failed and was caught | | 14 of 501 differing checks (2.8%) |

Cost, as far as the record shows. CI: the run took 36 minutes of wall
time and 45 job-minutes (the jobs' rounded minutes: build 1, harvest 0,
Wine master 34, Fedora's Wine 8, Windows 2, the queue's tests on Windows
0, Compare 0; run 48367695435: 36). Of Wine master's 34 minutes, 1,175 s
were the baseline build, which should have been a reuse (21.6); the queue
itself cost 33 s to build its tests, 37 s to build the six patches one by
one, 0 s for the final build, a second pass of the checks (358 s, once per
queue, not per fix) and the test runs (not timed). The agent's time to
write a patch and its test: **not measured**. The only record is commit
times (0001 to 0003 on 9 December; 0004 to 0006 with their tests and the
harness change of section 20.5 committed at 03:57 on 10 December, the
commit before at 22:17 on 9 December), an upper bound that includes other
work, not a measurement; the diagnosis and correction of 0004 (this
section) is a further, also unmeasured, cost.

What this run shows: the loop runs end to end for a queue of six; five
fixes held every step; the one that did not was flagged by two
independent parts of the loop (the prediction and the patch's own test);
its CI cost per fix is seconds of build. What it does not show: that the
share is "useful". The fixes were chosen for being small; the causes
judged most valuable (N2 locks, N6 priorities) are still too large for
this method; none of the five applications in TUR's catalogue was shown to
need any of them (section 3.2); none reaches a user (not upstream, not in
TUR's image); one in six failed at the first attempt; and the agent's cost
is unknown. **The second half of the hypothesis stays "not shown".**

### 21.6 Timings, and why the build was not reused

| Step (Wine master job) | Run 48367695435 | Run 48452232023 |
|---|---|---|
| unpatched build | 819 s, cold | 1,175 s, "reused" tree rebuilt in full |
| checks under master | 342 s | 359 s |
| queue's tests, unpatched | 4 s | 33 s (six patches, one at a time) |
| patches, one by one | (not per patch) | 10, 6, 5, 6, 8, 2 s |
| patched build | 2 s | 0 s |
| checks with the queue | 342 s | 358 s |

The cached tree was restored and its stamp matched, but make rebuilt
everything. Evidence: there is no `wine-configure.log` in the artifact
(the from-scratch branch of `wine-build.sh` writes one; run 48367695435's
has it), so the reuse branch ran; `wine-make-baseline.log` starts with
`config.status --recheck` ("running CONFIG_SHELL=/bin/sh /bin/sh
/work/winebuild/src/configure ... CC=ccache gcc CFLAGS=-O2 -g0 --no-create
--no-recursion") and then compiles all 4,266 objects, as the cold build
did; the harvest job's cache from run 48367695435 was restored in this run
(the job took 0 minutes and its artifact has the same size as that run's),
so caches saved by run 48367695435 do reach this run. Two faults, one a fact and
one an inference:

1. **The recheck dropped the cross compiler's settings (fact).** The
   recheck repeats only the arguments of the first configure and
   autoconf's precious variables; `wine-build.sh` passed `x86_64_CC` and
   `CROSSCFLAGS` in the environment, and they are not precious. After the
   recheck the 3,997 PE compiles ran as `x86_64-w64-mingw32-gcc ... -g -O2`
   (run 48367695435: `ccache x86_64-w64-mingw32-gcc ... -O2 -g0`): no
   compiler cache, and debug information (build tree 1.9 GB against 672 MB).
   The host compiles kept `ccache gcc` and hit the cache (883 hits in the
   counters against 544 after run 48367695435's baseline).
2. **Why make reran configure at all (inference, the job log was not
   read).** The reuse branch runs `git checkout -q -- .`. After the cache
   restore every file has a new inode and ctime, so git's index no longer
   matches any file's stat data, and `checkout` with paths rewrites every
   such file instead of comparing contents: every source, and `configure`,
   became newer than its object and than `config.status`. This fits all
   4,266 objects being rebuilt although no source changed.

Also: the restore was an exact key hit, so the job did not save the cache
again (`cache-hit != 'true'`); the next run would have restored the same
tree and rebuilt it again. Both faults are fixed in `wine-build.sh` (21.8);
that change alters the cache key and the stamp, so the next run builds
from scratch once (with the old compiler cache through `restore-keys`,
whose PE entries were made with `-O2 -g0` and should hit), and the runs
after it reuse the tree.

### 21.7 Patch 0004: why HIDDEN was missing

**The evidence.**

| Observation | Windows | Wine, unpatched (master; Fedora's 11.23 the same) | Wine with 0004 |
|---|---|---|---|
| `test_CopyFile_attributes` file.c 1272: the copy | passes (no failure) | "copy has attributes 0x21" | "copy has attributes 0x21" |
| file.c 1286: the source after `SetFileTime` | passes | "source has attributes 0x20" | "source has attributes 0x21" |
| `fsbasic.rename.CopyFile-copies-attributes` | `a=0x23` | `a=0x20` | `a=0x21` |
| `fsbasic.attrs.file.set-0x2` (HIDDEN) | `a=0x2` | `a=0x22` | `a=0x22` |
| `fsbasic.attrs.file.set-0x4` (SYSTEM) | `a=0x4` | `a=0x24` | `a=0x24` |
| `fsbasic.attrs.file.set-0x7` (READONLY, HIDDEN, SYSTEM) | `a=0x7` | **`a=0x21`** | `a=0x21` |
| `fsbasic.attrs.file.set-0x7fffffff` | `a=0x1a3127` | `a=0x21` | `a=0x21` |
| `fsbasic.attrs.dir.set-0x7`, on a directory | `a=0x17` | **`a=0x16`** | `a=0x16` |

**What it means.** The run's file system stores HIDDEN and SYSTEM:
`file.set-0x2` and `file.set-0x4` read them back (0x22, 0x24) under all
three Wines; the Fedora job records its `/work` as "ext2/ext3"
(`versions-fedora.txt`, the name `stat -f` gives ext4; the Wine master
job does not record it, and runs on the same kind of runner). So the environment can hold user extended attributes, and
reading (b), "the environment cannot store HIDDEN", is ruled out by the
run's own checks. What it cannot do is store them **together with
READONLY on a file**: `file.set-0x7` gives 0x21 (HIDDEN and SYSTEM lost),
while on a directory, where Wine ignores READONLY and keeps the write
permission, the same call keeps both (0x16). Wine's source says why:

- HIDDEN and SYSTEM live only in the user extended attribute
  `user.DOSATTRIB` (`XATTR_ATTRIBS_MASK`, `dlls/ntdll/unix/file.c` L186;
  written by `fd_set_dos_attrib`, L1414; read back by `get_file_info`,
  L1512, and `fd_get_file_info`).
- `fd_set_file_info` (L1432) first removes the write permission for
  READONLY (`fchmod`, L1449), then calls `fd_set_dos_attrib` (L1455); a
  failure there other than `ENOTSUP` is only a `WARN`, which the runs do
  not log (`WINEDEBUG=-all` for the tests, default channels for the
  checks).
- Linux changes a user extended attribute only if the caller may write
  the file: the xattr(7) manual page, "write permission is required to
  change" an extended user attribute. The checks and the tests run as the
  user "tur", not root, on purpose (`wine-common.sh`: "root may write to
  read-only files, which would hide what Wine does"). So the attribute
  write fails with `EACCES` on the file just made read-only.
- `NtCreateFile` has the same order: the server creates a file with
  FILE_ATTRIBUTE_READONLY with mode 0444 (`server/file.c` L224), and only
  then `NtCreateFile` writes `user.DOSATTRIB` (L4405), which fails the
  same way.

Applied to the test: `SetFileAttributesA(source, READONLY | HIDDEN)` never
stored HIDDEN, so the source was 0x21 from the start; `CopyFile` had no
HIDDEN to copy (0004's change to `copy_file` was not exercised: 0x21 is
what the old code gives too), and the copy, created read-only, could not
have taken HIDDEN anyway; `SetFileTime` cleared READONLY without 0004
(0x20) and kept it with 0004 (0x21). The check program follows the same
path (`SetFileAttributesW(L"a", READONLY | HIDDEN)`, `SetFileTime`,
`CopyFileW`): 0x20 without, 0x21 with. **What the run proves about 0004's
two changes**: the `SetFileTime` guard works (the source keeps READONLY:
1286 went from 0x20 to 0x21 while Windows passes); the `copy_file` mask is
untested; and the first version missed a third fault, which section 20.1
did not see because the check program never printed the source's
attributes after `SetFileAttributesW`, and the triage had filed
`file.set-0x7` and `file.set-0x7fffffff` under K4 and I2 (ARCHIVE, unstored
bits) by a catch-all pattern although their values also show HIDDEN and
SYSTEM lost. By mechanism they belong with N8; `triage.tsv` is not changed
here (statuses stay as measured until the report is counted again, as for
N4).

**Decision: (a), a corrected patch.** 0004 now also changes
`fd_set_dos_attrib`: when writing or removing `user.DOSATTRIB` fails with
`EACCES` on a file whose owner has no write permission, it gives the owner
write permission, retries, and puts the mode back, keeping the first
error if the retry cannot be made. That covers both orders above
(`SetFileAttributes` on a file it has just made read-only, and a file
created read-only), and also removing HIDDEN from a read-only file. Why it
should now work, step by step for the test: `SetFileAttributesA(R|H)`
stores HIDDEN on the retry, so the source is 0x23; `copy_file` reads 0x23
and creates the copy read-only, the create-time write of `user.DOSATTRIB`
succeeds on the retry, and so does the final `NtSetInformationFile`, so
the copy is 0x23; `SetFileTime` sends attributes 0 and the guard leaves
them alone, so the source stays 0x23. A new assertion right after
`SetFileAttributesA` (file.c 1268) checks the step that failed directly.
The cost of the change: the mode of a read-only file is widened for the
owner for the time of one `fsetxattr` (another process opening it for
writing in that instant would succeed), and only on the path that failed
before; root, for whom the first write succeeds, never takes it. Its
prediction in `predictions.tsv` stays as it was ("same", `a=0x23`); two
rows were added for the checks whose value it changes without making them
match (`file.set-0x7` and `file.set-0x7fffffff`: 0x21 to 0x27, still
different by ARCHIVE). Confidence: high that the mechanism is the one
above (three independent observations agree: the test's two lines,
`file.set-0x7`, `dir.set-0x7`; and the source); fairly high that the
corrected patch passes (not compiled; the retry uses only calls the file
already uses on the same descriptors: `fstat`, `fchmod`, `fsetxattr`).

The plain statement: **the first attempt at this fix failed the loop.**
It applied and built; its prediction said the check would match Windows,
and it did not; its own test, which passes on Windows, failed on the
patched Wine. Both were reported by the run without anyone looking for
them, and the check-program totals alone (14 fixed, 0 regressed) would
not have shown it.

### 21.8 What changed after the run

| File | Change |
|---|---|
| `wine-patches/0004-...patch` | the third fault: `fd_set_dos_attrib` retries with the owner's write permission (`dlls/ntdll/unix/file.c`, 25 lines and a rename of the old function to `fd_write_dos_attrib`); the test checks the source right after `SetFileAttributesA`; the message names xattr(7) |
| `wine-patches/0005-...patch` | removes the two `todo_wine` of `test_GetFinalPathNameByHandleW` that 0005 makes pass (21.4); the message says so. The server change is unchanged |
| `predictions.tsv` | header note on run 48452232023; 0004's row notes the failure; two rows for the corrected 0004 |
| `winetest_report.py`, `test_windiff.py` | "Test succeeded inside todo block" outside the added lines is counted (a new column) and listed; a test with run 48452232023's two lines; on this run's outputs it reproduces the tables above and shows the two todo successes |
| `ci/wine-build.sh` | the reuse branch refreshes git's index before `checkout -- .`; the compilers and flags are configure arguments, so a recheck keeps them; the branch taken is written to `wine-tree.txt` |
| `ci/wine-master.sh` | `wine-master.md`'s build line says whether the tree was reused or built (from `wine-tree.txt`) instead of "or the reuse of a cached tree" |
| `wine-patches/README.md`, `exp-windiff-bug-drafts.md`, `exp-windiff-breakthrough-draft.md` | brought in line with this section |

Checked without building (as in section 20.4): the whole series, the
tests only, the fixes only, each of 0004 to 0006 alone and 0004 to 0006
without 0001 to 0003 apply with `git apply` to the downloaded files of
`9f8c4ae4` and of `wine-11.23`, and reversing the series gives the trees
back; the tree with the series applied equals the patched files the
patches were made from. Not done: no compiler, no Wine, no Windows.

The pre-run checklist, walked on the final files of the changed CI
scripts (`wine-build.sh`, `wine-master.sh`, `winetest_report.py`; the
workflow is unchanged):

| Point | Result |
|---|---|
| 1. background processes, `wait` | none added; the three files start nothing with `&` and have no `wait` |
| 2. artifact names and paths | `wine-tree.txt` is written to `/work/evidence`, which the `windiff-wine-master` upload already takes whole; no artifact name or path changed; `report-LABEL.json` keeps its keys and gains one |
| 3. `set -e`/`pipefail`, optional commands | `wine-build.sh` and `wine-master.sh` run `-uo pipefail` without `-e`; `update-index --refresh` exits 1 when a file differs, so it ends in `\|\| true`; the two new `echo \| tee` pipelines cannot fail on their own; `cut ... 2>/dev/null \| head` in the log line yields an empty text, not a failure, if the file is missing |
| 4. each input value's path | `wine-tree.txt` exists on both branches of `wine-build.sh`; if the build script fails before writing it, `wine-master.sh` exits before the log line; queue=none and scope reduced are not touched |
| 5. results per unit | unchanged: `wine-master.md` still gets a line per step and per patch; `winetest_report.py` still writes one row per test program |
| 6. time limits | unchanged: the build script 3,000 s (the full rebuild took 1,175 s), each incremental make 900 s, the step 90 and the job 100 minutes; the next run's one cold build is expected under 819 s with the old compiler cache, 1,175 s at worst |
| 7. what a push starts | `exp-windiff` only by hand; a push of these files to the branch of pull request 124 starts `gate` and no other workflow (no path of `base-mirror` changes: the workflow file is untouched) |

### 21.9 What the next run should show

Written before any run of the corrected 0004 and 0005 (run 48585448430
measured them since, and every item below held: section 22):

- Checks: `CopyFile-copies-attributes` same (`a=0x23`); `file.set-0x7` and
  `file.set-0x7fffffff` still different, `a=0x27`; every other check as in
  this run, so 15 checks from different to same by `diff.py`'s count and 0
  from same to different. First divergent sequence chunks unchanged (no
  walk sets READONLY and HIDDEN together, and the one hidden file before a
  first divergence, sequence 11's `c` at step 50, is not touched before the
  divergence at step 54); chunks after a first divergence may change.
- Tests on unpatched master, failures in added lines: 25 (environ 4; file
  18: 0004's 1268, 1274 and 1288, 0005's 5853, 5854 and 5941, 0001's six
  and 0002's six; process 1; ntdll 2).
- On patched master: 0 in added lines and 0 todo successes outside them.
- On Windows: 0 in added lines **except kernel32 file.c 5853 and 5854**:
  the two de-`todo_wine`d assertions compare the final path with one built
  from `GetTempPath`, which on this runner is the short form
  (`RUNNER~1`); they failed on Windows in both runs so far with the same
  messages ("Expected length 53, got 60", at 5806-5807 and 5851-5852).
  That is the runner, not the patch; any other failure in added lines on
  Windows would be a wrong prediction.

## 22. The fix loop, a third time (run 48585448430)

Run 48585448430, 10 December 2026, started by hand on `0c37075` (the
first line of `windiff-report/report.md` names the commit), scope "full",
queue "all": the six patches of `series` with 0004 and 0005 as corrected
in section 21.8, the build-cache fix and the todo-success column, judged
against `predictions.tsv` and against the predictions written in section
21.9 before the run. All eight artifacts were uploaded, the report among
them. Every number below was read from those artifacts (the file is named
with it); `diff.py` re-run locally exactly as the Compare step runs it
reproduces the run's `summary.md` and `differences.md` byte for byte. The
jobs' conclusions, the wall time and the job-minutes were **not read** for
this section: they come from GitHub's API, which was not called while
writing it. **Every prediction written before the run held, and the
corrected 0004 held every step. One step is not clean: on Windows, two
lines of Wine's own test that 0005 un-marks fail, as section 21.9
predicted, for a reason that is the runner's, not the fix's (22.4).**

### 22.1 The five steps, per patch

Sources: `windiff-wine-master/wine-master.md` and `apply-*.log` (all six
empty), `wine-make-*.log`, `windiff-wine-master/winetests/*.txt`,
`windiff-winetests-windows/*.windows.txt`, `report-windows.md` and
`added.diff`, `windiff-report/summary.md`. Line numbers are those of the
tree with all six patches' tests applied; the corrected 0004's test is two
lines longer, so every line after it moved by two since run 48452232023.
"Builds" is the incremental make after the patch was applied.

| Patch | Applies to master / to wine-11.23 | Builds | 1. Test fails before, in added lines (unpatched master, tests only) | 4. Checks changed as predicted | 5a. Test after (patched master), added lines | 5b. Test on Windows Server 2025, added lines |
|---|---|---|---|---|---|---|
| 0001 N1 | yes / yes | 5 s | 6: file.c 6699, 6700, 6701, 6706, 6707, 6710 | 3 of 3 | 0 failures | 0 failures |
| 0002 N3 | yes / yes | 0 s | 6: file.c 6947 (three times), 6946, 6952 (twice) | 6 of 6 | 0 | 0 |
| 0003 N11 | yes / yes | 1 s | 1: process.c 5730 | 2 of 2 | 0 | 0 |
| 0004 N8 | yes / yes | 2 s | 3: file.c 1268 "source has attributes 0x21 after SetFileAttributesA", 1274 "copy has attributes 0x21", 1288 "source has attributes 0x20" | **5 of 5**: `CopyFile-copies-attributes` now same (`a=0x23`); `file.set-0x7` and `file.set-0x7fffffff` from `a=0x21` to `a=0x27`, still different; `CopyFile-copies-times` and `CopyFile-onto-hidden` still different | 0 | 0 |
| 0005 N4 | yes / yes | 1 s | 5: kernel32 file.c 5853 and 5854 (the two lines whose `todo_wine` it removes), 5941; ntdll file.c 1753 (twice, once per information class) | 1 of 1 | 0; 0 todo successes outside the added lines | **2 failures: file.c 5853 and 5854**, the two un-marked lines (22.4); file.c 5941 and ntdll file.c 1753 pass |
| 0006 N13 | yes / yes | 1 s | 4: environ.c 697 and 698, rows 0 and 1 | 2 of 2 | 0 | 0 |
| all six | 6 of 6 (`patches-kept.txt`) | the queue's tests 16 s; patched build 0 s after the six | 25 (environ 4, file 18, process 1, ntdll 2), as predicted in 21.9 | 19 of 19 | 0 in added lines | 2 (both 0005's un-marked lines), as predicted in 21.9 |

So steps 1 to 5a held for all six patches, and step 5b for five. For
0005, 5b held for the test the patch adds (`test_GetFinalPathNameByHandle_rename`,
file.c 5941) and for the ntdll assertion whose `todo_wine` it removes
(1753), and not for the two kernel32 lines whose `todo_wine` it removes.
By the loop's mechanical rule (no failure in added lines on Windows) 0005
does not pass 5b in this run; this report does not change the rule after
the fact. Section 22.4 gives the evidence that the two lines fail on this
runner for a reason unrelated to the fix. The corrected 0004's build
recompiled `dlls/ntdll/unix/file.c` and `dlls/kernelbase/file.c` and
relinked `ntdll.so` and `kernelbase.dll` (`wine-make-0004-*.log`). The
whole queue changes 80 lines added and 12 removed in Wine's code, 239
added and 4 removed in its tests (`patched-diffstat.txt`: 9 files, 319
insertions, 16 deletions).

### 22.2 Predictions

`diff.py --predict`, as the Compare step printed it (`summary.md`): 19
predicted checks, 19 as predicted, none turned to "same" without a
prediction. The 14 rows of 0001 to 0003, 0005 and 0006 came out as in
section 21.2; the five rows of 0004:

| Check | Predicted | master | master+queue | Verdict |
|---|---|---|---|---|
| `fsbasic.rename.CopyFile-copies-attributes` | same | different | same (`a=0x23`) | as predicted |
| `fsbasic.attrs.file.set-0x7` | different | different | different (`a=0x27`, Windows `a=0x7`) | as predicted |
| `fsbasic.attrs.file.set-0x7fffffff` | different | different | different (`a=0x27`, Windows `a=0x1a3127`) | as predicted |
| `fsbasic.rename.CopyFile-copies-times` | different | different | different | as predicted |
| `fsbasic.rename.CopyFile-onto-hidden` | different | different | different | as predicted |

The predictions of section 21.9, which `diff.py` does not judge, one by
one:

| Written before the run (21.9) | Measured | Source |
|---|---|---|
| `CopyFile-copies-attributes` same (`a=0x23`) | same | `summary.md` |
| `file.set-0x7` and `file.set-0x7fffffff` still different, `a=0x27` | `ok then a=0x27` both | `differences.md` |
| 15 checks from different to same, 0 from same to different | 15 (7 causes: N1 3, N3 5, N4 1, N8 1, N11 2, N13 2, I7 1), 0 | `summary.md` |
| first divergent sequence chunks unchanged; later chunks may change | unchanged; two chunks after sequence 12's first divergence changed (22.3) | `results-patched.json` of both runs |
| unpatched master: 25 failures in added lines, at the lines listed | 25, at exactly those lines | `wine-master.md` |
| patched master: 0 in added lines, 0 todo successes outside them | 0 and 0 | `wine-master.md` |
| Windows: 0 in added lines except kernel32 file.c 5853 and 5854 | exactly those two, "Expected length 53, got 60" and the path | `report-windows.md` |

### 22.3 Regressions, by the two readings of section 16.3

Checks compared one by one against Windows, master and master with the
queue (values, not only classes; `results-*.json`):

| Kind | Checks | What changed |
|---|---|---|
| different to same | 19 | the 15 above, and the same 4 sequence chunks after their sequence's first divergence as in run 48452232023 (`seq-2.steps-100`, `seq-4.steps-280`, `seq-5.steps-080`, `seq-11.steps-100`), which `diff.py` does not count |
| **same to different (strict regressions)** | **0** | of the 3,004 checks `diff.py` classed "same" on master |
| changed, still different | 39 | 1 run-to-run noise (`ReplaceFile-listing-at-end`, unstable in every Wine run); `file.set-0x7` and `file.set-0x7fffffff` (0x21 to 0x27, predicted); 36 sequence items (35 step chunks and sequence 2's final listing) |

Step by step for the 40 step chunks that changed (35 still different, 5
now matching: the 4 above and `fuzz.seq-9.steps-020`), against Windows:
211 mismatching steps on master, 172 with the queue. 34 chunks moved
closer (no step lost, at least one gained), 5 stayed as far (the same five
as in section 21.3), and **1 has a step that matched Windows on master and
no longer does: the same one as in run 48452232023**, `fuzz.seq-2.steps-380`,
step 391, `del(c)`: Windows 0, master 0, with the queue 2, the chunk going
from 10 mismatching steps to 9. Its values are identical in the two runs,
so the explanation of section 21.3 stands (a consequence of 0005 in a walk
that had already left Windows' path at step 356). By the strict measure,
zero regressions; by the step-level measure, that one step, again.

What the corrected 0004 changed in the walks: two chunks after sequence
12's first divergence (`steps-040`), `seq-12.steps-320` and `steps-340`,
each gained one step. `stat(e)` at step 325 and `stat(d)` at step 342
(`GetFileAttributesW` without ARCHIVE) were 3 (READONLY and HIDDEN) on
master and are 1 with the queue, as on Windows. From the steps (not traced
in Wine): on Wine, `e` became a hidden file at step 238 (`move(d/x,e,0)`,
which Windows refused, so the walks had different files by then), and
step 286, `attr(e,1)`, set READONLY alone; master kept HIDDEN, the
corrected 0004 removed it (between steps 286 and 325 the walk only failed
to change `e` and, at step 320, made `c` a hard link to it, which step 332
renamed to `d`: hence the same value at step 342). That is the third case of section 21.7's
mechanism ("removing HIDDEN from a read-only file"), seen here for the
first time in a run. These two chunks account for the rise from 203 and
166 mismatching steps in run 48452232023 to 211 and 172.

Against run 48452232023, value by value: Windows differs in 1 of 3,734
checks (`proc.exit.code.TerminateThread-main`, unstable on Windows in both
runs, not compared, I20); master in 2 (the noisy listing, and
`proc.exit.code.stack-overflow`); master with the queue in 7, all named
above (the three 0004 checks, the two sequence 12 chunks, the noisy listing,
`stack-overflow`). The corrected 0005 changed only its test, as intended:
no check value moved because of it. `stack-overflow` (I24) is 0x1 under
master, master with the queue and Fedora's Wine in this run, 0xC00000FD
under master in run 48452232023 and 0x1 in run 48367695435: not
deterministic under master, as section 21.3 said. Fedora's Wine and master
differ in 1 value in this run, the noisy listing.

### 22.4 Failures outside the added lines, and the two lines that fail on Windows

| Test | Unpatched master | Patched master | Windows Server 2025 |
|---|---|---|---|
| kernel32 `environ` | 4, all in added lines | 0 | 0 |
| kernel32 `file` | 18, all in added lines (239 marked todo) | 0 (239 marked todo, 0 todo successes) | 35, of them 2 in added lines (5853, 5854) |
| kernel32 `process` | 49 counted, 44 printed; 1 in added lines (5730) | 48 counted, 43 printed; none in added lines | 0 |
| ntdll `file` | 2, both 1753 | 0 | 29, none in added lines |

**kernel32 `process` under Wine.** The 48 failures under patched master
are not new: the 43 printed messages, with line numbers, addresses and
temporary names masked, are the same set as under patched master in runs
48452232023 and 48367695435, and the 44 under unpatched master the same as
in run 48452232023. They are failures of Wine master's own `process` test
in this environment (section 16.2 explains one of them, a console mode
that is never initialised); the queue's only line there, 5730, is among
the unpatched ones and gone with the queue. No todo succeeded outside the
added lines in any test (the column added in section 21.8 is 0 everywhere).

**kernel32 file.c 5853 and 5854 on Windows.** What is evidence:

- The run's Windows output
  (`windiff-winetests-windows/kernel32_test.exe.file.windows.txt`): `file.c:5853:
  Expected length 53, got 60` and `file.c:5854: Expected
  L"C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\test_renamed.dat", got
  L"\\\\?\\C:\\Users\\runneradmin\\AppData\\Local\\Temp\\test_renamed.dat"`.
- The same two messages are in run 48452232023's Windows output at
  file.c 5851 and 5852, and in run 48367695435's at 5806 and 5807, where
  the lines still carried `todo_wine`. `todo_wine` has no effect on
  Windows, so they failed there too; they were not counted in added lines
  because they were not added lines then. Both runs' `report-windows.md`
  give kernel32 `file` 35 failures on Windows; the 35 messages, line
  numbers masked, are the same set in runs 48452232023 and 48585448430.
  The runner image was the same (`win25-vs2026 20261129.326.1`,
  `windows-version.txt` identical in the two runs).
- Wine's test (`test_GetFinalPathNameByHandleW`, unchanged by 0005 except
  for the two removed `todo_wine`) builds the expected path from
  `GetTempPathW` plus `test_renamed.dat`, compares it with the result from
  its fifth character on (`wcscmp(test_path, result_path + 4)`, skipping
  `\\?\`) and checks the length as `lstrlenW(test_path) + 4`. 53 + 4 = 57,
  against 60: the 3 characters are the difference between `runneradmin`
  (11) and `RUNNER~1` (8). So `GetTempPathW` on this runner returns the
  user folder in its 8.3 short form, and `GetFinalPathNameByHandleW`
  returns the long form; the file name itself matches.
- Six other pairs of assertions in the same function, which 0005 does not
  touch (5813-5814, 5824-5825, 5834-5835, 5844-5845, 5884-5885,
  5895-5896), fail on Windows in all three runs with the same short-form
  against long-form pattern.
- Under Wine the two lines failed without the fix (`Expected length 48,
  got 44`, the old name `test.dat`) and pass with it.

What is inference: that the short form comes from the runner's `TEMP`
setting (the variable was not printed); and that the two lines pass on a
Windows machine whose temporary folder has no short component, such as,
presumably, Wine's own test machines (not measured). That the failure is
unrelated to the fix follows from the evidence above (same lines, same
messages, same runner image, before and after 0005 touched them; the
differing part is the directory, not the renamed file's name), not from
a run without the fix on Windows, which the loop does not make.

**What it means for 0005.** The step "its test passes on Windows" is met
by the test 0005 adds (file.c 5941, which compares only the last path
component for exactly this reason, section 20.2) and by the ntdll
assertion it un-marks (1753, twice). The two kernel32 lines it un-marks
pass on patched Wine but fail on this Windows runner. The patch is right
to remove their `todo_wine` (a Wine-style patch must, since they pass with
the fix: section 21.4), and section 21.9 said in advance that they would
fail here; still, in this run the loop's Windows check of 0005's added
lines shows two failures, and the only thing that separates them from a
real failure is the reading above. Not done, for the lead to decide: run
the Windows test job with a long-form temporary folder, so that these
lines can pass there, or record such lines in the harness as known
runner failures; either changes the harness and needs its own run.

### 22.5 Triage before and after, and the registered question

`diff.py`'s triage of this run (`summary.md`; differing checks / distinct
causes):

| Target | new | known | irrelevant | artifact | untriaged | differing |
|---|---|---|---|---|---|---|
| fedora-11.23 | 38 / 18 | 168 / 13 | 233 / 26 | 60 / 5 | 3 / 2 | 502 |
| master (before) | 38 / 18 | 168 / 13 | 233 / 26 | 60 / 5 | 3 / 2 | 502 |
| master+queue (after) | 24 / 13 | 168 / 13 | 233 / 26 | 60 / 5 | 3 / 2 | 488 |

502 - 15 = 487, and 488 because sequence 9's first divergence moves from
`steps-020` (fixed) to `steps-040` (I7), as in run 48452232023. Master has
one more irrelevant check and cause than in run 48452232023 (232 / 25):
I24, `stack-overflow`, differed this time (22.3). The 13 new causes left
with the queue (`diff.json`): N2, N5, N6, N7, N8, N9, N10, N12, N14, N15,
N16, N17, N18. N8 is still among them through `CopyFile-copies-times`,
the half that section 20.1 found to be Wine's creation time (the mechanism
of U1), not `CopyFile`.

The registered question, "fixes a useful share of them at low cost per
fix", after three runs of the loop:

| Reading | New causes fixed (every check of the cause matches Windows) | Share | In checks |
|---|---|---|---|
| as triaged (N4 new) | 5 of 18: N1, N3, N4, N11, N13; and N8's attribute half (1 of its 2 checks) | 28% (33% if N8's half is counted as a cause) | 14 of 38 new-cause checks |
| N4 reclassified as known (sections 20.1, 21.4) | 4 of 17 and N8's half; and one known cause, N4 | 24% (29%) | 13 of 37 |
| strict "new" of section 17.4 (9 causes; N8 is not one) | 5 of 9 | 56% | |
| strict, N4 known | 4 of 8 | 50% | |
| attempted | 6 tried; all six held steps 1 to 5a, five held 5b, 0005 held it for its own test but not for two un-marked lines (22.4) | | 15 of 502 differing checks (3.0%) |

Compared with run 48452232023 (section 21.5), the corrected 0004 adds
N8's attribute half and one check; no further cause is fully fixed.

Cost, as far as the record shows. CI, Wine master job (`wine-master.md`):
unpatched build 178 s (22.6), checks 342 s under master and 341 s with the
queue, the queue's tests 16 s, the six patches 5, 0, 1, 2, 1 and 1 s, the
patched build 0 s. Wall time and job-minutes: not read for this run (run
48452232023: 36 minutes, 45 job-minutes). The agent's time: **not
measured**. The correction of 0004 and 0005 after run 48452232023 was
committed at 05:56 on 10 December, the commit before at 04:01; those two
hours also include waiting for and writing up that run, so they are an
upper bound that includes other work, not a measurement.

What three runs show: the loop runs end to end for a queue of six; it
caught a wrong fix by two independent signals (prediction and the patch's
own test) and then verified the correction with predictions written in
advance, all of which held; its CI cost per fix is seconds of build. What
they do not show: a "useful" share. All six fixes are small file-system
and process behaviours (1 to 33 lines added to Wine's code each), chosen
because they were tractable; the causes judged most valuable (N2 locks, N6
priority classes) are untouched; none of the five applications in TUR's
catalogue was shown to need any of them (section 3.2); none reaches a user
(not upstream, since Wine does not accept code a language model wrote,
section 8.2; not in TUR's image, which installs Fedora's Wine); one in six
needed a second attempt; and the agent's cost is unknown. **The second
half of the hypothesis stays "not shown".** Nothing here says anything
about Wine's compatibility with Windows in general: 3,734 checks of files,
paths, processes, the environment and the console, against one Windows
version.

### 22.6 The build cache

| Step (Wine master job) | Run 48367695435 | Run 48452232023 | Run 48585448430 |
|---|---|---|---|
| unpatched build | 819 s, cold | 1,175 s, "reused" tree rebuilt in full | 178 s, from scratch with the compiler cache |
| checks under master | 342 s | 359 s | 342 s |
| queue's tests, unpatched | 4 s | 33 s | 16 s |
| patches, one by one | (not per patch) | 10, 6, 5, 6, 8, 2 s | 5, 0, 1, 2, 1, 1 s |
| patched build | 2 s | 0 s | 0 s |
| checks with the queue | 342 s | 358 s | 341 s |

Evidence. `wine-tree.txt`: "wine: building 9f8c4ae4... from scratch
(ccache: Hits: 544 / 37459 (1.45%))", the branch section 21.6 said the
first run after the fix would take, because the fix changed the cache key
and the stamp; `wine-configure.log` is present (the from-scratch branch
writes it). The compiler cache was restored: its counters before the
build, 544 hits of 37,459 cacheable calls, are exactly those run
48367695435 left (its `ccache-stats.txt`), so `restore-keys` brought that
run's compiler cache (run 48452232023 saved none, section 21.6). After the
build (`ccache-stats.txt`): 38,003 hits of 74,918, misses unchanged at
36,915, so all 37,459 cacheable compiles of this build were served from
the cache. All 3,997 PE compiles ran as `ccache x86_64-w64-mingw32-gcc
... -O2 -g0` (`wine-make-baseline.log`; run 48452232023: 3,997 with `-g
-O2` and no ccache), and the build tree is 672 MB (`winebuild-size.txt`;
1.9 GB in run 48452232023, 672 MB in run 48367695435). So the first of the
two faults of section 21.6, the recheck dropping the cross compiler's
settings, no longer applies to this build.

What this run does **not** show: the reuse path. It did not reuse a tree,
as announced; whether the reuse branch now keeps the restored tree without
a full rebuild (the second fault of section 21.6) is shown only by the
next run, whose `wine-tree.txt` should say "reusing the cached tree" and
whose baseline make should compile next to nothing. Whether this run saved
its tree to the cache was not checked (the job log was not read; the save
step runs when the restore was not an exact hit, which the from-scratch
branch implies but does not prove).

### 22.7 What is still not shown, and what the next run should show

(Run 48603116245 measured the predictions below since, and every one held:
section 23.)

Not shown, or not measured:

- the reuse of the cached Wine tree (22.6);
- the agent's time per fix (22.5);
- a fix an application needs: the harvest is unchanged (`windiff-harvest/summary.md`
  is identical to run 48452232023's) and still does not point at these
  areas;
- 0005's two un-marked lines passing on any Windows machine (22.4);
- draft 5 (`CopyFile` alone dropping HIDDEN) and the HIDDEN half of draft 4
  (`SetFileTime` clearing HIDDEN) on their own: with the corrected 0004
  the three faults are fixed together, and no build had only some of them;
- the triage file counted again: N4 is still "new" in `triage.tsv`, and
  `file.set-0x7` and `file.set-0x7fffffff` are still filed under K4 and I2
  although by mechanism they belong with N8 (sections 20.1, 21.7).

Written before the next run: `wine-tree.txt` says "reusing the cached tree
for 9f8c4ae4..." and the baseline make recompiles next to nothing; every
check and test result as in this run, apart from the values known to vary
(`ReplaceFile-listing-at-end`, `stack-overflow` under Wine,
`TerminateThread-main` on Windows); 19 of 19 predictions.

The harness is changed for that run, as 22.4 describes and by the owner's
leave ("do what you think is best", 10 December 2026): the Windows test job
gives Wine's test programs a temporary folder whose path has no short form
(`C:\windiff-tmp`, as `TEMP` and `TMP`), instead of the runner's
`C:\Users\RUNNER~1\...`. The rule of the loop is not changed. Written
before the run: on Windows, file.c 5853 and 5854 pass, so that no failure
is left in added lines and 0005 passes its Windows step; the six untouched
pairs of assertions of the same test function that failed the same way
pass too, so that kernel32 `file` on Windows reports 21 failures or fewer
instead of 35. If 5853 or 5854 still fails, the short name was not the
cause and 22.4's inference is wrong.

## 23. The fix loop, a fourth time (run 48603116245)

Run 48603116245, 10 December 2026, started by hand on `9df15c4` (the first
line of `windiff-report/report.md` names the commit), scope "full", queue
"all". The queue was the one of section 22: `patches-kept.txt`,
`patched-diffstat.txt` and `added.diff` are identical to run 48585448430's.
The one change was in the harness: the Windows test job gave Wine's test
programs `C:\windiff-tmp` as `TEMP` and `TMP` (section 22.7). All eight
artifacts were uploaded (`artifacts.txt` of the download lists eight).
Every number below was read from those artifacts, and the file is named
with it. `diff.py`, re-run locally exactly as the Compare step runs it,
reproduces the run's `summary.md`, `differences.md` and `diff.json` byte
for byte. The jobs' conclusions, the wall time and the job-minutes were
**not read** from the artifacts: they come from GitHub's API, which was
not called while writing this section. **Every prediction written in
section 22.7 held. With the long-form temporary folder, the two lines of
Wine's own test that 0005 un-marks pass on Windows, so all six patches
pass all five steps of the loop in this run. The cached Wine tree was
reused: the unpatched build took 34 s.** The loop's rule did not change;
the patches did not change.

### 23.1 The predictions of section 22.7, one by one

| Written before the run (22.7) | Measured | Source |
|---|---|---|
| `wine-tree.txt` says "reusing the cached tree for 9f8c4ae4..." | "wine: reusing the cached tree for 9f8c4ae4d35c7ff4153267aba9618c026f5f5583" | `wine-tree.txt` |
| the baseline make recompiles next to nothing | 9 compiles, exactly the 9 files the queue changes, all served from the compiler cache, then relinks (23.4); the build step took 34 s | `wine-make-baseline.log`, `ccache-stats.txt`, `wine-master.md` |
| every check as in run 48585448430, apart from the values known to vary | every value the same under all four machines except two: `ReplaceFile-listing-at-end` (a temporary name, unstable in every Wine run) and `TerminateThread-main`, stable on Windows this time and so compared (23.3); `stack-overflow` was 0x1 under all three Wines in both runs | `results-*.json` of both runs |
| every test result under Wine as in that run | the same failure messages in all four test programs, temporary names masked, except one value in kernel32 `process`, `process.c:1731` "Console:OutputMode expected ...": an uninitialised value (sections 16.2, 21.4), not in 22.7's list | `winetests/*.txt` of both runs |
| 19 of 19 predictions | 19 of 19; none turned to "same" without a prediction | `summary.md` |
| on Windows, file.c 5853 and 5854 pass, so 0005 passes its Windows step | no failure at either line; 0 failures in added lines in all four test programs | `report-windows.md`, `kernel32_test.exe.file.windows.txt` |
| the six untouched pairs of `test_GetFinalPathNameByHandleW` pass too; kernel32 `file` on Windows 21 failures or fewer instead of 35 | all six pairs pass; exactly 21 | the same two files |
| "If 5853 or 5854 still fails, the short name was not the cause" | neither fails | the same two files |

Not predicted: ntdll `file` on Windows went from 29 failures to 27 (23.2).

### 23.2 The five steps, per patch, and Windows

Sources as in section 22.1, from this run. Line numbers are unchanged
since run 48585448430 (`added.diff` is identical).

| Patch | Applies to master / to wine-11.23 | Builds | 1. Test fails before, in added lines (unpatched master, tests only) | 4. Checks changed as predicted | 5a. Test after (patched master), added lines | 5b. Test on Windows Server 2025, added lines |
|---|---|---|---|---|---|---|
| 0001 N1 | yes / yes | 5 s | 6 | 3 of 3 | 0 failures | 0 failures |
| 0002 N3 | yes / yes | 0 s | 6 | 6 of 6 | 0 | 0 |
| 0003 N11 | yes / yes | 1 s | 1 | 2 of 2 | 0 | 0 |
| 0004 N8 | yes / yes | 2 s | 3 | 5 of 5 | 0 | 0 |
| 0005 N4 | yes / yes | 1 s | 5: kernel32 file.c 5853, 5854, 5941; ntdll file.c 1753 twice | 1 of 1 | 0; 0 todo successes outside the added lines | **0** (run 48585448430: 2, file.c 5853 and 5854) |
| 0006 N13 | yes / yes | 1 s | 4 | 2 of 2 | 0 | 0 |
| all six | 6 of 6 (`patches-kept.txt`) | the queue's tests 19 s; patched build 0 s after the six | 25 (environ 4, file 18, process 1, ntdll 2), at the same lines and with the same messages as in run 48585448430 | 19 of 19 | 0 in added lines, 0 todo successes anywhere | 0 |

So all six patches pass all five steps in this run, by the loop's
unchanged rule. For 0005 the difference from run 48585448430 is the
environment of the Windows test job, not the patch: the change was made
after the failure was seen, and was announced before this run with a
prediction that could have failed (22.7).

Windows Server 2025, test by test (`report-windows.md`; run 48585448430 in
brackets):

| Test | Failures | In added lines | Tests executed |
|---|---|---|---|
| kernel32 `environ` | 0 (0) | 0 (0) | 448 (448) |
| kernel32 `file` | **21 (35)** | **0 (2)** | 571,573 (571,639) |
| kernel32 `process` | 0 (0) | 0 (0) | 3,737 (3,737) |
| ntdll `file` | **27 (29)** | 0 (0) | 2,896 (2,896) |

**kernel32 `file`.** The 14 failures that disappeared are exactly
5813-5814, 5824-5825, 5834-5835, 5844-5845, 5853-5854, 5884-5885 and
5895-5896 of `test_GetFinalPathNameByHandleW`: the two un-marked lines and
the six pairs section 22.4 named. The 21 left are the same messages as in
run 48585448430: `file.c:439` (creating "testfi/", error 267), 19 at
`file.c:3263` (`FindFirstFile` patterns such as `*.` and `<`) and
`file.c:7080` (error 267). The number of tests executed fell by 66 with
0 skipped in both runs; the output gives no count per test function, and
why is **not explained** here.

**ntdll `file`: not predicted.** Two failures disappeared, both in
`test_reparse_points` (`dlls/ntdll/tests/file.c`): line 6605, "expected
path `\\?\C:\Users\RUNNER~1\AppData\Local\Temp\testreparse_dirlink`, got
`\\?\C:\Users\runneradmin\...`", and line 7111, the same for
`testreparse_filelink` without the `\\?\` prefix. It is the same cause, a
path built from the short temporary folder compared with the long one
Windows returns. Section 22.7 did not predict it because it named only
kernel32 `file`; section 21.4 had already counted "short-name paths"
among ntdll's 29. The 27 left are 26 `io.Status` expectations and
`file.c:6882` ("got 0xc0000103"), the same messages as before.

`environ` and `process` on Windows are unchanged; `environ`'s output
differs only in the lines that print the runner's host name.

**What this does to the reading of section 22.4.** The inference there,
that the 14 assertions failed because `GetTempPathW` gave the user folder
in 8.3 form, now has a run behind it: same runner image
(`windows-version.txt` identical: win25-vs2026 20261129.326.1, build
26100.33828), same test binaries (`added.diff`, `patches-kept.txt`
identical), only `TEMP` and `TMP` changed, and all 14 pass, with the two
reparse-point lines of ntdll. What remains inference: that the short
component is what matters, rather than another property of the old
folder; the change moved the folder as well as removing the short name.

**A small flaw in the harness line.** `temp-folder.txt` reads "Temporary
folder for the tests: C:\windiff-tmp (the runner's own: /tmp)". The second
value is the `TEMP` of the Git Bash shell that runs the step, which that
shell sets to `/tmp`; it is not the Windows `TEMP` the runner gives
programs, so the file does not document the short path. The short path
is documented by the failure messages of the earlier runs (22.4). Not
fixed here.

### 23.3 Checks: the one value that moved

| Target | new | known | irrelevant | artifact | untriaged | differing | unstable |
|---|---|---|---|---|---|---|---|
| fedora-11.23 | 38 / 18 | 168 / 13 | **234 / 27** | 60 / 5 | 3 / 2 | **503** | **2** |
| master (before) | 38 / 18 | 168 / 13 | **234 / 27** | 60 / 5 | 3 / 2 | **503** | **2** |
| master+queue (after) | 24 / 13 | 168 / 13 | **234 / 27** | 60 / 5 | 3 / 2 | **489** | **2** |

(`summary.md`; differing checks / distinct causes; run 48585448430: 233 /
26, 502 and 488, unstable 3.) The whole difference is one check,
`proc.exit.code.TerminateThread-main` (I20, irrelevant). Windows gave
0xfffffffe in both runs; in run 48585448430 the value was unstable on
Windows (`results-windows.json`: `unstable: true`), so `diff.py` did not
compare it; in this run it was stable, so it was compared, and all three
Wines give 0x00000001. `TerminateThread-main` on Windows is one of the
three values section 22.7 listed as known to vary; it was compared, and
differed, in run 48367695435 as well (section 21.5). Windows now has 1
unstable check instead of 2 (`fsname.streams.create-stream-on-directory`
in both runs; `summary.md`, "Reference: 3734 checks, 1 unstable"), which
is why the "unstable" column of each Wine fell from 3 to 2.

Unchanged: 15 checks from different to same (7 causes: N1 3, N3 5, N4 1,
N8 1, N11 2, N13 2, I7 1), 0 from same to different. Value by value
against run 48585448430 (`results-*.json`): Fedora's Wine, master and
master with the queue differ only in `ReplaceFile-listing-at-end`, whose
temporary name changes in every run; Windows only in
`TerminateThread-main`'s stability. Since every compared value is the same
as in run 48585448430, the step-level comparison of section 22.3 is the
same: 211 mismatching steps on master, 172 with the queue, and the same
one step, `fuzz.seq-2.steps-380` step 391. The Wine master job ran on
another runner kernel than in run 48585448430 (`diff.json`: 7.0.0-1018-aws
against 7.0.0-1020-azure), with no value changed by it.
`windiff-harvest/summary.md` is identical to that run's.

### 23.4 The build cache

| Step (Wine master job) | Run 48367695435 | Run 48452232023 | Run 48585448430 | Run 48603116245 |
|---|---|---|---|---|
| unpatched build | 819 s, cold | 1,175 s, "reused" tree rebuilt in full | 178 s, from scratch with the compiler cache | **34 s, cached tree reused** |
| checks under master | 342 s | 359 s | 342 s | 330 s |
| queue's tests, unpatched | 4 s | 33 s | 16 s | 19 s |
| patches, one by one | (not per patch) | 10, 6, 5, 6, 8, 2 s | 5, 0, 1, 2, 1, 1 s | 5, 0, 1, 2, 1, 1 s |
| patched build | 2 s | 0 s | 0 s | 0 s |
| checks with the queue | 342 s | 358 s | 341 s | 330 s |

Evidence (`wine-master.md`, `wine-tree.txt`, `wine-make-baseline.log`,
`ccache-stats.txt`, `winebuild-size.txt`). The reuse branch ran: there is
no `wine-configure.log` (the from-scratch branch writes one), and the
baseline log has no `config.status --recheck`. The log has 231 lines
(run 48585448430: 43,842). It compiles 9 objects, from exactly the 9
files of `patched-diffstat.txt`: `dlls/ntdll/unix/file.c`, `server/fd.c`
(with `ccache gcc`), and `dlls/kernel32/tests/environ.c`, `file.c`,
`process.c`, `dlls/kernelbase/file.c`, `process.c`, `dlls/ntdll/env.c`,
`dlls/ntdll/tests/file.c` (with `ccache x86_64-w64-mingw32-gcc ... -O2
-g0`). It then relinks `ntdll.so`, `wineserver` and 23 other Unix
libraries, and `kernel32_test.exe`, `kernelbase.dll`, `ntdll.dll` and
`ntdll_test.exe`. The compiler cache's counters after the build: 38,012
hits of 74,927 cacheable calls, misses 36,915; after run 48585448430's
build: 38,003 of 74,918, misses 36,915. So 9 cacheable calls, 9 hits, no
miss. The build tree is 672 MB, as in run 48585448430.

Why those 9 files (inference from `wine-build.sh` and the workflow, not
from a log): the workflow saves the cache at the end of the job, after
the queue was applied, so the saved tree held the patched sources and
their objects. The reuse branch's `checkout -- .` puts back master's
version of exactly the files the queue changed, which are then newer
than their objects; run 48585448430's from-scratch build had compiled
those master versions, hence the hits. This also assumes the restored
cache was the one run 48585448430 saved: it is the only run whose
`wine-build.sh` matches the stamp, but the restore step's key is not in
the artifacts. So both faults of section 21.6 are gone, and "next to
nothing" means nine compiles from the cache and the relinks they cause.

Not read: whether this run saved its cache (the restore should have been
an exact hit, for which the workflow skips the save; the job log was not
read), and the job's minutes. The lead read 13 minutes for the Wine
master job on GitHub's run page, against 16 in run 48585448430; that
figure is not in the artifacts and was not checked here.

### 23.5 The registered question

Nothing moved. New causes fixed: 5 of 18 and the attribute half of N8 (4
of 17 and the half if N4 is counted as known), in 14 of 38 new-cause
checks; the strict readings 5 of 9 and 4 of 8 (section 22.5). The one
check that moved (23.3) is irrelevant (I20) and touches no new cause.
Attempted: 6 tried; in this run all six held steps 1 to 5b; 15 of 503
differing checks (3.0%). The agent's time: **not measured**. The second
half of the hypothesis stays **"not shown"**, for the reasons of section
22.5: the fixes are small and were chosen because they were tractable,
the causes judged most valuable are untouched, no application in TUR's
catalogue was shown to need them, and they reach no user (not upstream,
since Wine does not accept code a language model wrote, section 8.2; not
in TUR's image).

### 23.6 What is still not shown

From the list of section 22.7, the reuse of the cached tree (23.4) and
0005's two un-marked lines passing on a Windows machine (23.2) are now
shown. Still not shown, or not measured:

- the agent's time per fix (22.5);
- a fix an application needs: the harvest is unchanged
  (`windiff-harvest/summary.md` is identical to run 48585448430's);
- draft 5 (`CopyFile` alone dropping HIDDEN) and the HIDDEN half of draft
  4 (`SetFileTime` clearing HIDDEN) on their own;
- the triage file counted again: N4 is still "new" in `triage.tsv`, and
  `file.set-0x7` and `file.set-0x7fffffff` are still filed under K4 and
  I2;
- that the short name, and not another property of the old temporary
  folder, made the 14 kernel32 and 2 ntdll assertions fail (23.2);
- why kernel32 `file` executed 66 fewer tests on Windows (23.2);
- the runner's own Windows `TEMP` (`temp-folder.txt` records the shell's,
  23.2);
- whether this run saved its build cache, and its job-minutes (23.4).
