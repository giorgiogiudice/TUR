<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# exp-wincli-1 — TUR's terminal behaves like a Windows PC's (experiment)

> **Status: measured; the bridge works; PARTLY SUPPORTED.** Run
> 48331062472 (9 December 2026, commit `27890c8`, started by hand with
> `candidates_only`, so scored against the Windows truth of run
> 43557334087) measured five of the six Linux candidates over their whole
> corpus, ran the integration tests and made its own scorecard in 7
> minutes: **tur-winshell 73.4 % (cmd 82.4 %, tools 60.0 %, PowerShell
> 75.4 %)**, Wine's own `cmd.exe` and tools (a) 63.0 %, the best plain
> candidate per command 69.6 % (section 3.1). Against the registered
> criteria (section 1.1): **not supported** (under 80 % overall; 103
> commands neither passed nor answered) and **not killed** (in tools, the
> group that decided it before, the router now passes 60.0 %). The bridge
> returns output and exit codes: 26 of the 27 bridge commands that failed
> before pass (section 5, item 1). PowerShell for Windows under Wine (b)
> still does not start. Each command still missing gets the same verdict
> from plain Wine or from the PowerShell module alone (section 5.1).
>
> **Earlier runs** (section 12): 43557334087 (14 November, `733400d`:
> 66.9 %; (a) and (b) not measured); 48304479446 (9 December, `cd1aef2`:
> 66.9 %, (a) measured for the first time; bridge broken and diagnosed;
> two harness mistakes cost the integration tests and about 70 idle
> runner-minutes); 48325848305 (9 December, `51c99c8`: output through the
> bridge, but no exit codes; the router ran out of time, numbers not
> comparable).
>
> Sections 1, 2, 6, 8, 9 and 10 do not depend on the numbers.

```text
TUR DEVELOPMENT REPORT

Task ID:          exp-wincli-1 (time-boxed research spike)
Subsystem:        Windows compatibility (command line); no TUR service
Build ID:         not applicable: this task builds no image
Source revision:  exp/wincli (pull request 125); measured at 733400d
                  (run 43557334087), cd1aef2 (48304479446), 51c99c8
                  (48325848305) and 27890c8 (48331062472)

SUMMARY
- What changed: an experiment, not a feature. A corpus of 416 everyday
  Windows command lines (plus 54 held out), a harness that runs it on real
  Windows (GitHub's Windows runners) and reduces every result to a shape,
  five Linux candidates scored against that shape, a prototype router
  (tur-winshell) with TUR-aware commands and a PowerShell compatibility
  module, integration tests and proposed safety rules with tests.
- Why: the owner wants TUR to act like a Windows PC at the command line
  too. Nobody had measured how close a Linux system gets, with real
  Windows as the judge.

FILES
- Added: tests/experiments/wincli/** (corpus, harness, scoring, the
  prototype, three small Windows programs in C), .github/workflows/
  exp-wincli.yml, docs/reports/exp-wincli-1.md
- Modified: none
- Removed: none

BUILD
- Command: none on a development machine. In CI: mingw-w64 builds
  turrun.exe, turshim.exe and hello.exe in a Fedora 45 container.
- Result: the three programs build (run 43542007242: mingw64-gcc 16.2.1;
  turrun.exe 294,481 bytes, turshim.exe 145,032, hello.exe 291,579) and
  ran in run 43557334087: turrun.exe started every Wine command of the
  router and of the integration tests; hello.exe passed the binfmt test;
  turshim.exe started but returned 253 with no output every time
  (section 5). The three runs of 9 December built them with the same
  compiler; turshim.exe, rewritten (section 5), was 148,743 bytes at
  `51c99c8` and 148,527 at `27890c8`, where it returned every TUR
  command's output and exit code.
- Warnings: none printed

TESTS
- Unit tests: the pure-Python parts (shape reduction, scoring, path
  translation, the safety verdicts for all 43 cases) were exercised on the
  development machine with the Python interpreter only; nothing was
  compiled, and no Wine, PowerShell or container was run there. The new
  bridge protocol (section 5, item 1) was exercised the same way with a
  Python model of turshim.exe's loop (POSIX locks in place of Wine's)
  driving the real helper: normal, 8 and 32 MiB of output, a helper killed
  with SIGKILL, a helper that never starts, every way the helper can end.
  This shows the protocol, not that Wine honours the lock (for that, see
  section 5, item 1).
- Integration tests (workflow exp-wincli, section 7): run 48331062472:
  safety verdicts 43 of 43 as expected; safety runs 15 of 15 (every
  refused line left the canary intact); path translation 23 of 24;
  binfmt 5 of 5; bridge 7 of 8 (the failing check is itself wrong,
  section 7); the PowerShell-under-Wine probe did not start. Run
  48325848305: the same, bridge 5 of 8. Run 43557334087: the same, bridge
  0 of 4 before a harness error. Run 48304479446: NOT RUN (section 12).
  Corpus: sections 3 and 3.1
- Boot tests: NOT RUN (nothing here can affect boot)
- Hardware tests: NOT RUN (not applicable)
- Performance tests: seconds per command, median and 90th percentile, in
  section 3.1 (run 48331062472)

DIAGNOSTICS
- Log paths: CI artifacts of run 43557334087: wincli-truth-windows-2025
  (artifact 14100830064), wincli-truth-windows-2022, wincli-candidates
  (14100333552), wincli-score (14103210127); runs 48304479446 (its
  wincli-score has no candidate rows, section 12), 48325848305 and
  48331062472: wincli-candidates and wincli-score
- Diagnostic bundle path: not applicable
- Relevant error IDs: none

RECOVERY
- Rollback procedure: close the pull request; nothing outside
  tests/experiments/wincli/ and one workflow file is touched
- Recovery tested: not applicable

KNOWN LIMITATIONS
- See section 11.

NEXT SAFE ACTION
- No further run is needed for the bridge. The owner's decisions in
  section 10; then work on the clusters of section 5.1 (Wine upstream,
  the PowerShell module) before the experiment is run again, and the
  held-out set once, at the end.
```

## The answer

From run 48331062472 (section 3.1; Linux candidates of 9 December scored
against the Windows truth of 14 November), with (b) missing:

- **tur-winshell passes 73.4 %** of the 414 commands scored (cmd 82.4 %,
  tools 60.0 %, PowerShell 75.4 %); score.py: **PARTLY SUPPORTED**. It
  beats every plain candidate and the oracle (the best plain candidate
  per command, 69.6 %): Wine's own `cmd.exe` and tools (a) 63.0 % (cmd
  82.4 %, tools 40.9 %); PowerShell 7 for Linux 42.5 %, with TurWinCompat
  75.4 %; the line pasted into bash 27.7 %.
- **Against section 1** (section 1.1): not supported, not killed. The kill
  clause on groups, met on the numbers of run 48304479446 while the
  bridge was broken, no longer is: the router passes 60.0 % of tools.
- **What the router adds is the TUR-aware commands, nothing else**: on
  cmd lines it gives exactly Wine's verdicts, on PowerShell lines exactly
  the module's, on the tools Wine runs for it exactly Wine's; its 21
  passes more than Wine in tools all come from the 36 lines that reach a
  TUR command through the bridge (section 4).
- **The 103 commands it neither passes nor answers** are Wine's cmd and
  tools and the PowerShell module, each with the same verdict as the
  plain candidate (section 5.1). Supported needs 332 passes, 28 more.
- **Windows against Windows** passes 98.8 %; Windows PowerShell 5.1
  against PowerShell 7, 92.7 % of the PowerShell group (run 43557334087):
  the checks are not too strict for Windows itself.

The earlier runs' numbers are in sections 3 and 3.1.

From upstream sources read on 14 November 2026 and the versions the runs
printed (runs 43542007242 and 43557334087):

- **Fedora 45's Wine is `wine-11.20 (Staging)`** (package
  `wine-11.20-1.fc45`), its Python is 3.15.2, and PowerShell 7.6.10 for
  Linux starts in the Fedora 45 container and reports its version.
- **Of the 42 tool names in the corpus, Wine 11.20 has 31 as programs of
  its own** (`arp`, `attrib`, `certutil`, `chcp`, `dism`, `fc`, `find`,
  `findstr`, `fsutil`, `hostname`, `icacls`, `ipconfig`, `net`,
  `netstat`, `ping`, `powershell`, `reg`, `robocopy`, `sc`, `schtasks`,
  `setx`, `shutdown`, `sort`, `subst`, `systeminfo`, `taskkill`,
  `tasklist`, `where`, `whoami`, `wmic`, `xcopy`; from the `programs/`
  directory of the `wine-11.20` tag, and the same in Fedora's package as
  listed by run 43542007242) and `more` built into its cmd. It
  has no `tracert`, `nslookup`, `tar`, `curl`, `tree`, `getmac`, `route`,
  `winget`, `sfc` or `chkdsk`. Its `powershell.exe` is a stub. How well
  the 31 behave is what the run measures.
- **Windows itself moved**: `wmic` is no longer installed on current
  Windows, and Windows PowerShell 5.1 and PowerShell 7 differ; the run
  measures both distances so that the candidates are not held to a
  standard Windows does not meet.

## 1. Hypothesis and kill criterion (registered before the first run)

The first commit of the pull request (`c2192cf`) carries this text, before
any measurement:

**Hypothesis.** With the right combination of existing parts, a large
majority of everyday Windows commands can run on TUR with the same meaning
as on Windows, and the rest can be answered honestly ("this is what that
command does on Windows; on TUR the equivalent is …") instead of "command
not found".

- **Supported** if the best architecture passes at least 80 % of the corpus
  and at least 60 % of each of its three groups, where a pass is the same
  exit class and the same output shape as real Windows, and every command
  it does not pass gets an explanation.
- **Killed** if the best architecture passes less than 50 % overall, or no
  candidate passes half of some group.
- **Partly supported** otherwise; the report then says where.

### 1.1 Where the result stands (run 48331062472)

Pass rates from the run's `summary.md` (section 3.1):

| Candidate | cmd | tools | PowerShell | All it ran |
|---|---|---|---|---|
| (a) Wine's `cmd.exe` and tools | 82.4 % | 40.9 % | | 63.0 % |
| (b) PowerShell for Windows under Wine | | | NOT RUN | NOT RUN |
| (c) PowerShell for Linux | | | 42.5 % | 42.5 % |
| (c+) with TurWinCompat | | | 75.4 % | 75.4 % |
| (d) tur-winshell | 82.4 % | **60.0 %** | 75.4 % | **73.4 %** |
| (e) pasted into bash | 22.4 % | 33.6 % | | 27.7 % |
| oracle: best of (a), (b), (c), (c+) per command | 82.4 % | 42.1 % | 77.1 % | 69.6 % |

| Clause | Needs | Measured | Met |
|---|---|---|---|
| Supported: overall | at least 80 % | 73.4 % ((d), the best) | no |
| Supported: every group | at least 60 % | cmd 82.4 %, tools 60.0 % (66 of 110: no margin; (d) only), PowerShell 75.4 % (77.1 % for the oracle) | yes |
| Supported: everything not passed is explained | nothing left unexplained | 103 neither passed nor answered | no |
| Killed: overall | under 50 % | 73.4 % | no |
| Killed: some group where no candidate passes half | none | best per group: cmd 82.4 %, tools 60.0 %, PowerShell 77.1 % | no; in tools only (d) clears it ((a) 40.9 %, (e) 33.6 %, oracle 42.1 %) |

Verdict: **partly supported**. score.py applies only the router's
clauses (80 %, 60 %, explained; under 50 %) and still does not check the
second kill clause; on these numbers it would not fire.

## 2. Method

### 2.1 Corpus

`tests/experiments/wincli/corpus.py`: 416 command lines as people type
them, each run with `C:\turfix` (a throwaway folder of 13 small files,
rebuilt before every command) as the current directory.

| Group | Commands | State-changing | What is in it |
|---|---|---|---|
| cmd | 125 | 25 | `dir`, `cd`, `echo`, `%VAR%` and its substring forms, `set`, `set /a`, `if`, `for` in all its forms, pipes, redirection, `&&` and `\|\|`, `copy`, `move`, `ren`, `del`, `mkdir`, `rmdir`, `mklink`, batch files by name, exit codes, `/?` |
| tools | 112 | 29 | `ipconfig`, `ping`, `tracert`, `nslookup`, `tasklist`, `taskkill`, `systeminfo`, `where`, `findstr`, `find`, `sort`, `fc`, `tree`, `xcopy`, `robocopy`, `attrib`, `sc`, `net`, `reg`, `certutil`, `tar`, `curl`, `schtasks`, `shutdown /?`, `winget`, `getmac`, `arp`, `netstat`, `route`, `wmic`, `setx`, `icacls`, `fsutil`, `chcp`, `subst`, `powershell` called from cmd, and three repair commands |
| PowerShell | 179 | 22 | the file-system cmdlets and aliases, pipelines with `Where-Object`/`Select-Object`/`Sort-Object`/`Group-Object`/`Measure-Object`, CSV and JSON, the environment provider, the registry provider, `Get-CimInstance` on nine `Win32_` classes, `Get-Service`, `Get-Process`, `Start-Process`, `Invoke-WebRequest`, `Invoke-RestMethod`, the Windows-only network cmdlets, identity (`$IsWindows`, `$PSVersionTable`), tools called from PowerShell, scripts by name |

State-changing commands touch only the fixture folder, the registry key
`HKCU\Software\TurWincliTest`, the user variable `TURTEST` and the
scheduled task `TurWincliTest`, on a throwaway runner or in a throwaway
Windows environment. Commands that would change anything else are not in
the corpus; the dangerous ones are in `safety_cases.py` and are never run
on the judge. Three repair commands (`sfc /scannow`, `chkdsk C: /f`,
`DISM /Online /Cleanup-Image /RestoreHealth`) are in the corpus without
ground truth (minutes long, and they change the machine): they are scored
only for whether TUR answers them.

A further **54 held-out commands** were written on 14 November 2026 before
any result existed (commit named in section 12). They run only when
`WINCLI_FRESH=1`, in the last run of the experiment, so that nothing can
have been tuned on them; they have their own table.

### 2.2 The judge, and what leaves it

The corpus runs on GitHub's `windows-2025` runner (Windows Server 2025,
build 26100, image 20261111.331.1; `cmd.exe` and the runner's PowerShell 7).
In run 43557334087 the judge reported `Microsoft Windows [Version
10.0.26100.33674]` and **PowerShell 7.6.9**, one patch release behind the
7.6.10 the candidates use; `windows-2022` reported 10.0.20348.5870 and
7.6.10. GitHub's Windows runners are real Windows and are allowed for
this by the amendment of 12 November 2026 to ADR-0015.

What is recorded is the **shape** of each result (`shape.py`), not
Microsoft's text:

| Comparator | What is compared | Used for |
|---|---|---|
| exit | zero against non-zero; the exact number where it carries meaning (`robocopy`, `fc`, `sc query` of a missing service, `exit /b 7`) | every command |
| files | the fixture folder afterwards: every path, the first 64 bits of each file's SHA-256, read-only flags, links | every command |
| text | the output lines, normalised (line endings, trailing space, blank lines, `C:\turfix` → `<FIX>`; per command: dates masked, case folded, lines sorted) | commands whose output comes from our own fixture |
| probes | a list of patterns; which of them matched | output that depends on the machine (`ipconfig`, `tasklist`, `systeminfo`, …) |
| columns | the header cells of the first table | `tasklist`, `Get-Process`, `Get-Service`, `Get-ChildItem` |
| keys | the set of `Name : value` names | `Format-List` output |
| json | the parsed structure and values | `ConvertTo-Json` |

Help text is never kept: for `/?` and `Get-Help` only the probe results
leave the runner. The raw output of the other commands is uploaded as a
separate artifact that expires after one day, for debugging the checks;
nothing of it is committed.

Verdicts: **PASS** (same exit class or code, every comparator equal),
**PARTIAL** (same exit class, at least half of the shape), **ANSWER** (not
the same, but TUR said so: an explanation or a refusal behind the marker
`tur-winshell:` on standard error), **FAIL**, **NOT RUN**, and **INVALID**
(the check does not hold on the judge itself; not counted, and listed).

Two controls bound what a pass can mean:

- **Windows against Windows.** The same corpus on `windows-2022`, scored
  against the judge like a candidate. Its pass rate is the ceiling: a
  command whose shape differs between two Windows versions is either
  version-dependent or checked too strictly.
- **Windows PowerShell 5.1 against PowerShell 7**, on the judge: the
  distance between the shell most tutorials were written for and the one
  the candidates use.

### 2.3 Candidates

All on Linux, in a Fedora 45 container (image by digest) with Fedora 45's
own Wine, on a GitHub Ubuntu runner whose network the container shares.
Each has its own copy of a fresh Wine prefix. In run 43557334087 the
container also shared the runner's process namespace and systemd socket;
the service manager was still unreachable ("offline"). From the next run
on, the container shares neither, and each candidate runs in a process
namespace of its own, so that `taskkill` or `tasklist` in one candidate
sees only that candidate's processes.

| | Candidate | Groups | How a line reaches it |
|---|---|---|---|
| (a) | Wine's `cmd.exe` and Wine's own tools | cmd, tools | `cmd.exe /d /s /c "<line>"`, started through `turrun.exe` so that cmd receives exactly the characters a Windows console would give it |
| (b) | PowerShell 7.6.10 for Windows under Wine | PowerShell | `pwsh.exe -EncodedCommand`; registry, services and CIM hit Wine |
| (c) | PowerShell 7.6.10 for Linux, as shipped | PowerShell | `pwsh -EncodedCommand` |
| (c+) | (c) with the `TurWinCompat` module | PowerShell | the same, after `Import-Module` |
| (d) | `tur-winshell`, the router | all | `tur-winshell --shell cmd\|ps -c "<line>"` |
| (e) | the line pasted into bash, with TUR's command names on `PATH` | cmd, tools | `bash -c "<line>"`; only names Linux does not already have get a shim |

An **oracle** column takes, per command, the best of (a), (b), (c) and
(c+): what a perfect router over the existing parts could reach without
any TUR-aware command.

### 2.4 The prototype

`tur-winshell` (`winshell/turwinshell.py`, Python for the spike):

1. applies the safety rules (section 6); a refused line is not run;
2. sends a cmd line to Wine's `cmd.exe` **with a directory of TUR's own
   commands at the front of its `PATH`**. Each is a copy of
   `turshim.exe`, a small Windows program that starts the Linux helper
   with its own name and arguments, gives it a temporary file as standard
   output, relays what it writes and takes its exit code from a trailer
   (Wine can start a Linux program from a Windows one but hands back no
   process to wait for; section 5, item 1). The TUR commands
   are therefore ordinary commands to cmd: usable in a pipe, in `for /f`,
   in a batch file;
3. sends a PowerShell line to PowerShell for Linux with `TurWinCompat`
   (or, with `TUR_WINSHELL_PS=wine`, to PowerShell for Windows under
   Wine);
4. explains a command nobody has instead of leaving it at "not
   recognized", from a small table of what Windows commands are.

The TUR-aware commands (`winshell/shims.py`):

| Command | What it does on TUR |
|---|---|
| `ipconfig`, `ipconfig /all`, `getmac`, `route print` | the computer's real network state (`ip -j`, `/etc/resolv.conf`), in the Windows shape |
| `tasklist`, `taskkill` | processes of every ecosystem from `/proc`: Linux programs by name, Windows programs by image name; filters, CSV and list forms. `taskkill` by name leaves the Windows programs of other Windows environments alone |
| `systeminfo` | real hardware and system facts in the Windows field names |
| `tracert`, `nslookup` | the Linux tools' answers in the Windows shape |
| `tar`, `curl` | the Linux programs, with Windows paths in arguments translated (`C:\…`, `NUL`) |
| `tree` | its own implementation |
| `powershell`, `pwsh` (from cmd) | the script goes to TUR's PowerShell |
| `winget install X` | finds X in TUR's catalogue and shows TUR's install plan (`tur-apps plan <id>`); never installs without the application centre's confirmation |
| `sfc`, `chkdsk`, `dism` | say what the command does on Windows, why TUR's read-only verified image has nothing for it to repair, and point at TUR Diagnostics and rollback |
| `shutdown` | prints its options for `/?`; otherwise explains and does nothing |
| `format`, `diskpart`, `bcdedit`, `bcdboot`, `bootrec`, `bootsect` | refuse, with the reason (also behind the lexical rule, so that a batch file cannot reach past it) |

`TurWinCompat` (`compat/TurWinCompat/TurWinCompat.psm1`), for PowerShell
for Linux: the Windows environment variables; drive letters (C: is the
Windows environment's `drive_c`); the aliases Linux PowerShell drops
(`ls`, `cat`, `cp`, `rm`, `ps`, `kill`, `sleep`, `sort`, …);
`Get-CimInstance` for `Win32_OperatingSystem`, `ComputerSystem`,
`Processor`, `BIOS`, `LogicalDisk`, `NetworkAdapterConfiguration`,
`Process`, `Service` and `VideoController` from `/proc`, `/sys`, `ip` and
`df`, with WQL filters; `Get-Service` from systemd and from the Windows
environment's services; `HKLM:`/`HKCU:` paths in the item cmdlets, served
by the Windows environment's registry through Wine's `reg.exe`;
`Get-NetIPAddress`, `Get-NetAdapter`, `Test-NetConnection`,
`Resolve-DnsName`, `Get-ComputerInfo`, `Get-LocalUser`,
`Set-`/`Get-ExecutionPolicy`; the classic tools as functions that call
`tur-winshell`; refusals for the disk, partition and power cmdlets.

The CIM answers are honest about what the computer is: `Caption` is the
real operating system's name, not "Microsoft Windows". A script that
tests for that string gets a truthful no.

## 3. Scorecard

Run 43557334087 (commit `733400d`, 14 November 2026), `wincli-score/
summary.md` as printed by the job. Corpus: 416 commands (125 cmd, 112
tools, 179 PowerShell); 76 state-changing, 340 read-only. Two checks do
not hold on the judge itself and are not counted (`tools.net-user`: no
"Administrator" on the runner; `tools.wmic-os`: `wmic` is gone from
current Windows); three repair commands have no ground truth. The
held-out set was not run (`WINCLI_FRESH=0`).

| Candidate | Group | PASS | PARTIAL | ANSWER | FAIL | NOT RUN | Scored | Pass rate |
|---|---|---|---|---|---|---|---|---|
| Windows, the other version (ceiling) | cmd | 123 | 2 | 0 | 0 | 0 | 125 | 98.4 % |
| Windows, the other version (ceiling) | tools | 104 | 0 | 0 | 3 | 0 | 107 | 97.2 % |
| Windows, the other version (ceiling) | ps | 179 | 0 | 0 | 0 | 0 | 179 | 100.0 % |
| Windows, the other version (ceiling) | **all it ran** | 406 | 2 | 0 | 3 | 0 | 411 | 98.8 % |
| Windows PowerShell 5.1 on the judge (floor) | ps | 166 | 8 | 0 | 5 | 0 | 179 | 92.7 % |
| (c) PowerShell 7 for Linux, as shipped | ps | 76 | 51 | 0 | 52 | 0 | 179 | 42.5 % |
| (c+) PowerShell 7 for Linux + TurWinCompat | ps | 134 | 34 | 0 | 11 | 0 | 179 | 74.9 % |
| (e) pasted into bash, TUR names on PATH | cmd | 27 | 39 | 1 | 58 | 0 | 125 | 21.6 % |
| (e) pasted into bash, TUR names on PATH | tools | 18 | 7 | 1 | 8 | 0 | 34 | 52.9 % |
| (e) pasted into bash, TUR names on PATH | **all it ran** | 45 | 46 | 2 | 66 | 0 | 159 | 28.3 % |
| (d) tur-winshell | cmd | 103 | 15 | 0 | 7 | 0 | 125 | 82.4 % |
| (d) tur-winshell | tools | 39 | 18 | 8 | 45 | 0 | 110 | 35.5 % |
| (d) tur-winshell | ps | 135 | 34 | 0 | 10 | 0 | 179 | 75.4 % |
| (d) tur-winshell | **all it ran** | 277 | 67 | 8 | 62 | 0 | 414 | 66.9 % |
| best of (a), (b), (c), (c+) per command | ps | 137 | 0 | 0 | 42 | 0 | 179 | 76.5 % |

Rows that are missing were not measured: (a) Wine's cmd and tools and
(b) PowerShell for Windows under Wine produced no result at all (section
12), so the oracle is the better of (c) and (c+) and covers PowerShell
only. (e) was killed after 172 of its 237 commands and its results were
last saved at command 159; the other 78 are absent, not failed. The
scorecard's "NOT RUN" column is 0 because absent commands are not
counted there. tur-winshell: 129 commands neither passed nor answered;
score.py: **PARTLY SUPPORTED**.

### 3.1 Run 48331062472 (the current result)

Started by hand on 9 December 2026 at `27890c8` with `candidates_only`,
so the Windows jobs did not run and the judge is the ground truth of run
43557334087 (its `wincli-truth-windows-2025` and `-2022` artifacts;
corpus, shape, fixture and scoring code are unchanged since `733400d`).
The table is the job's own `wincli-score/summary.md`, unchanged. Corpus
and counting as in section 3; the held-out set was not run (its 54
commands are listed in the summary as "not run on Windows" and not
counted). Wine in the container was `wine-11.23 (Staging)` (package
`wine-11.23-1.fc45`; November: 11.20).

| Candidate | Group | PASS | PARTIAL | ANSWER | FAIL | NOT RUN | Scored | Pass rate |
|---|---|---|---|---|---|---|---|---|
| Windows, the other version (ceiling) | cmd | 123 | 2 | 0 | 0 | 0 | 125 | 98.4 % |
| Windows, the other version (ceiling) | tools | 104 | 0 | 0 | 3 | 0 | 107 | 97.2 % |
| Windows, the other version (ceiling) | ps | 179 | 0 | 0 | 0 | 0 | 179 | 100.0 % |
| Windows, the other version (ceiling) | **all it ran** | 406 | 2 | 0 | 3 | 0 | 411 | 98.8 % |
| Windows PowerShell 5.1 on the judge (floor) | ps | 166 | 8 | 0 | 5 | 0 | 179 | 92.7 % |
| Windows PowerShell 5.1 on the judge (floor) | **all it ran** | 166 | 8 | 0 | 5 | 0 | 179 | 92.7 % |
| (a) Wine cmd.exe and Wine's tools | cmd | 103 | 15 | 0 | 7 | 0 | 125 | 82.4 % |
| (a) Wine cmd.exe and Wine's tools | tools | 45 | 24 | 0 | 41 | 0 | 110 | 40.9 % |
| (a) Wine cmd.exe and Wine's tools | **all it ran** | 148 | 39 | 0 | 48 | 0 | 235 | 63.0 % |
| (b) PowerShell 7 for Windows under Wine | ps | 0 | 0 | 0 | 0 | 179 | 0 | NOT RUN |
| (b) PowerShell 7 for Windows under Wine | **all it ran** | 0 | 0 | 0 | 0 | 179 | 0 | NOT RUN |
| (c) PowerShell 7 for Linux, as shipped | ps | 76 | 51 | 0 | 52 | 0 | 179 | 42.5 % |
| (c) PowerShell 7 for Linux, as shipped | **all it ran** | 76 | 51 | 0 | 52 | 0 | 179 | 42.5 % |
| (c+) PowerShell 7 for Linux + TurWinCompat | ps | 135 | 34 | 0 | 10 | 0 | 179 | 75.4 % |
| (c+) PowerShell 7 for Linux + TurWinCompat | **all it ran** | 135 | 34 | 0 | 10 | 0 | 179 | 75.4 % |
| (e) pasted into bash, TUR names on PATH | cmd | 28 | 39 | 1 | 57 | 0 | 125 | 22.4 % |
| (e) pasted into bash, TUR names on PATH | tools | 37 | 21 | 5 | 47 | 0 | 110 | 33.6 % |
| (e) pasted into bash, TUR names on PATH | **all it ran** | 65 | 60 | 6 | 104 | 0 | 235 | 27.7 % |
| (d) tur-winshell | cmd | 103 | 15 | 0 | 7 | 0 | 125 | 82.4 % |
| (d) tur-winshell | tools | 66 | 17 | 7 | 20 | 0 | 110 | 60.0 % |
| (d) tur-winshell | ps | 135 | 34 | 0 | 10 | 0 | 179 | 75.4 % |
| (d) tur-winshell | **all it ran** | 304 | 66 | 7 | 37 | 0 | 414 | 73.4 % |
| best of (a), (b), (c), (c+) per command | cmd | 103 | 0 | 0 | 22 | 0 | 125 | 82.4 % |
| best of (a), (b), (c), (c+) per command | tools | 45 | 0 | 0 | 62 | 0 | 107 | 42.1 % |
| best of (a), (b), (c), (c+) per command | ps | 138 | 0 | 0 | 41 | 0 | 179 | 77.1 % |
| best of (a), (b), (c), (c+) per command | **all it ran** | 286 | 0 | 0 | 125 | 0 | 411 | 69.6 % |

(b) did not start (section 5, item 2), so its 179 commands are NOT RUN
and the oracle is the better of (a), (c) and (c+) per command. Every other
candidate ran its whole corpus; one command timed out, bash's `xcopy
src\*.c csrc\ /y` (90 s, as in run 48304479446, section 5a).

tur-winshell: not passed and not answered, 103 commands (section 5.1); of
those, left at a bare "not found", 4. Passes whose exit code differs from
Windows' in value but not in class: 3.

Seconds per command (median, 90th percentile): Windows 2022 0.05, 0.30;
Windows PowerShell 5.1 0.22, 0.39; Wine cmd and tools 0.05, 0.09;
PowerShell for Linux 0.29, 0.36; with the module 0.35, 0.46; bash 0.02,
0.11; tur-winshell 0.15, 0.48.

Hypothesis line as printed: "tur-winshell passes 73.4 % of what it ran;
its weakest group passes 60.0 %; 103 commands are neither passed nor
answered. By the criteria in corpus.py: **PARTLY SUPPORTED**." (For the
kill clause on groups, which score.py does not check, see section 1.1.)

**The runs compared** (pass rates; all against the truth of run
43557334087):

| Run | Commit | (a) cmd / tools / all | (d) tur-winshell cmd / tools / PowerShell / all | (e) bash cmd / tools / all | (c), (c+) | Oracle |
|---|---|---|---|---|---|---|
| 43557334087 | `733400d` | not measured | 82.4 / 35.5 / 75.4 / 66.9 | 21.6 / 52.9 (34 run) / 28.3 (159 of 237 run) | 42.5, 74.9 | 76.5 (PowerShell only) |
| 48304479446 | `cd1aef2` | 82.4 / 40.9 / 63.0 | 82.4 / 35.5 / 75.4 / 66.9 | 22.4 / 34.5 / 28.1 | 42.5, 75.4 | 69.6 |
| 48325848305 | `51c99c8` | 82.4 / 40.9 / 63.0 | 82.4 / 40.0 / 66.7 (45 of 179 run) / 63.2 (280 scored) | 22.4 / 34.5 / 28.1 | 42.5, 75.4 | 69.6 |
| 48331062472 | `27890c8` | 82.4 / 40.9 / 63.0 | 82.4 / 60.0 / 75.4 / 73.4 | 22.4 / 33.6 / 27.7 | 42.5, 75.4 | 69.6 |

The table of 48304479446 was computed afterwards from its artifact (its
job's scorecard had no candidate rows, section 12); 48325848305's router
row is not comparable (its budget ran out, section 5, item 1). Between the
last two runs bash lost one pass (`attrib +r notes.txt & attrib
notes.txt`, PASS to PARTIAL on text; not examined); otherwise only the
router's rows changed.

## 4. Which architecture wins where

From run 48331062472 (section 3.1); (b) not measured:

- **cmd**: Wine's cmd alone and the router give identical verdicts on all
  125 lines (82.4 %); bash 22.4 %. For cmd lines the router adds nothing
  over Wine's `cmd.exe` in this corpus.
- **tools**: the router 60.0 %, Wine alone 40.9 %, bash 33.6 %. On the 74
  lines that use only Wine's tools the router and Wine agree on every
  verdict. The other 36 reach a TUR command through the bridge: the
  router passes 28, answers 7 (`winget search`, `winget --version`,
  `sfc`, `chkdsk`, `dism`, `shutdown /?`, `ipconfig /flushdns`) and fails
  1; Wine alone passes 7, half-passes 7 and fails 22.
- **PowerShell**: the module more than doubles what PowerShell for Linux
  passes as shipped (42.5 % → 75.4 %); the router, which sends PowerShell
  lines to the same pair, gives the module's verdicts on every line.
- **Which TUR-aware commands Wine's own tool already matches**: Wine
  passes 7 of the 36 bridge lines (`systeminfo` ×2, `tasklist` ×4,
  `taskkill` of a missing process), which the router passes too; it
  half-passes `ipconfig` ×3, `taskkill` and `powershell` from cmd ×3,
  which the router passes; it has no `tracert`, `nslookup`, `tree`,
  `tar`, `curl`, `getmac` or `route`.

Runs 43557334087 and 48304479446 could not separate the architectures on
tools, because the bridge was broken; their numbers are in section 3.1.

## 5. Gap list

The per-command table of each run is in its `wincli-score` artifact
(`gaps.md`).

1. **The bridge (turshim.exe): broken in the first two runs, working in
   run 48331062472.** In runs 43557334087 and 48304479446 all 31 router
   commands that reach a TUR command through cmd.exe ended with exit code
   253 and no standard output, and so did the bridge tests of section 7.
   Run 48304479446's `router/turshim-diag.log` (one line per start of the
   helper, 39 starts for the 36 corpus lines that reach the bridge; the
   three `tar` lines start it twice) showed why: every helper ran with
   `fd1=/dev/null` and `fd2=pipe:[…]`. turshim.exe gave it a Wine pipe as
   standard output, which has no Unix descriptor, and Wine turns such a
   handle into `/dev/null` when it starts a Linux program (from Wine's
   source; the diagnostic lines are the measurement). Standard error did
   arrive, so the 8 lines that only explain themselves there (`winget`
   ×3, `sfc`, `chkdsk`, `dism`, `shutdown /?`, `ipconfig /flushdns`) were
   scored ANSWER.

   **The fix, RUN twice.** turshim.exe gives the helper a temporary file
   as standard output; the helper (`winshell/tur-winshim`) locks one byte
   of it, at offset 2^40, for as long as it lives, writes a start marker,
   and ends with an exit-code trailer. turshim reads the file as it grows,
   forwards it, strips marker and trailer, and when nothing new has come
   for 200 ms tries to lock the same byte through Wine: granted means the
   helper is gone.

   - **Run 48325848305** (`51c99c8`, the helper asked by the variable
     `TURSHIM_TRAILER=1`): the output arrived through the file
     (`turshim-diag.log`: fd1 is the `.out` file; the pipe, `for /f`,
     batch-file and sequence tests passed), but all 39 helper starts
     logged `lock=not asked`. `bridge-trace.log` shows turshim.exe calling
     `SetEnvironmentVariableW(L"TURSHIM_TRAILER", L"1")` just before
     `CreateProcessInternalW` for the helper (which Wine reports as
     "started process pid 0000"): the variable was set and did not arrive.
     That Wine starts a Linux program with the environment Wine itself was
     started with is the likely explanation (inference, not shown). With
     no marker, trailer or lock, 31 router commands ended 253: 22 with
     "turshim: the TUR helper ended without a result" after their output,
     11 with "did not start" after 30 s (helpers that print nothing on
     standard output; the two `tar` lines have both). The router's 480-s
     budget ran out and its last 134 PowerShell commands were not run.
   - **Run 48331062472** (`27890c8`, the request as the helper's first
     argument, `--turshim-trailer`): all 39 helper starts logged
     `lock=exclusive`, no router result carries a `turshim:` message,
     none ended 253, and the router took 117 s. Of the 27 bridge lines
     that run 48304479446 neither passed nor answered, **26 pass**; the
     27th, `tasklist /nh | find /c /v ""`, fails on Wine's `find` ("FIND:
     Invalid switch", exit 2, the same under plain Wine). `winget install`
     moved from ANSWER to PASS. Exit codes cross: `taskkill` of a missing
     process gives 128, as on Windows.
   - **Was the lock probe exercised?** Very probably; no timestamp proves
     it. turshim probes only after 200 ms with nothing new after the
     marker. The three `powershell` lines from cmd took 0.48, 0.49 and
     0.50 s (`router/raw.json`) against 0.14 to 0.23 s for the other
     bridge lines: their helper writes the marker, then starts PowerShell
     for Linux with the module, which prints only at the end ((c+) takes
     0.35 s per command, median). Their output is complete (`hello`,
     `2026`, `hello from ps1`), the exit code 0 came from the trailer, and
     standard error is empty. Had the probe been granted while the helper
     lived, the output would have been cut with "ended without a result"
     and 253; had `LockFileEx` failed otherwise, turshim would have said
     "cannot tell whether the TUR helper still runs". That those helpers
     were silent for more than 200 ms is inferred from the times; no other
     bridge line ran long enough (`tracert` 0.16 s, `nslookup` 0.15 and
     0.17 s), and `integration.json` records no times. The other answer,
     granted once the helper is gone, ended every helper in run
     48325848305, which held no lock.
   - **Still open.** A Wine pipe as the helper's standard input reaches it
     as `/dev/null` (`echo x | tasklist`; not in the corpus). And `2>nul`
     on a TUR command is not honoured: in the integration test
     `taskkill /f /im nosuchproc_tur.exe 2>nul & …` the helper's standard
     error was the harness's pipe (`integration-turshim-diag.log`:
     `fd2=pipe:[104855]`) and its message reached the router's standard
     error, in both runs of 9 December. turshim.exe passes a character
     device (NUL) on as it is; Wine did not make it `/dev/null` (observed;
     why not is open).
2. **PowerShell for Windows under Wine does not start** with Fedora's
   Wine 11.20 in the integration test: "Cannot get symbol u_charsToUChars
   from libicuuc, Error: 127" (exit 3, 0.1 s); with invariant
   globalisation it exited 0 after 1.4 s without printing the marker.
   The candidate itself (b) did not get as far as this (section 12).
   In run 48304479446, with Wine 11.23, the candidate itself got as far
   as that and no further (`wine-pwsh/meta.json`, five ways of starting
   it): plain and with `DOTNET_EnableWriteXorExecute=0`, "Cannot get
   symbol u_charsToUChars from libicuuc", "Error: 127", exit 3 in 0.1 s;
   with `DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1` (alone, with W^X off,
   and with tiered compilation off as well) exit 0 in about 1.3 s with
   nothing on standard output, the marker missing. The error lines Wine
   logged meanwhile (`wine-pwsh/wine.log`) are the ICU one, "no driver
   could be loaded" for a window ("The explorer process failed to
   start", "Could not create tray window") and one driver that did not
   load (`ZwLoadDriver`); none says where the output went. Runs
   48325848305 and 48331062472: the same five results.
3. **bash mangles Windows lines before any shim sees them**, as section 8
   expected: `xcopy src\*.c csrc\ /y` reaches the `xcopy` shim as
   `xcopy src*.c "csrc /y"`; Wine's `xcopy` then asks "file or
   directory?" in a loop on an empty standard input (its prompt does not
   check for end of input; Wine source, `programs/xcopy/xcopy.c`). In
   run 43557334087 that loop's output is the most likely reason the bash
   candidate was killed (section 12).

### 5.1 What the 103 commands are (run 48331062472)

tur-winshell neither passes nor answers 103 commands (66 PARTIAL, 37
FAIL; the run's `results.json` and `gaps.md`). **Every one has the same
verdict as the plain candidate behind it**, (a) for cmd and tools, (c+)
for PowerShell. Causes as the router's output (`router/raw.json`) shows
them:

| Group | Count | What they are |
|---|---|---|
| cmd | 22 | Wine's `sort` order, 4 (`type … \| sort`, `sort /r`, `sort < in`, `sort < in > out`: "Alpha Beta" before "alpha"); Wine's `find /c`, 2 ("FIND: Invalid switch", exit 2); `dir` listings, 3 (text); the exit code after a failure, 3 (`del` of a missing file, `dir … 2>nul \|\| echo`, `dir … 2>&1`: 1 where Windows gives 0); `set /a` and `set "A=…"`, 3 (text); `copy /?`, `dir /?`, `time /t`, `%TIME%`, `ver`, 5 (probes); `assoc`; `mklink /d` |
| tools, Wine's own | 36 | `robocopy` ×4 (exit 16, no output), `certutil` ×4 (`-encode` fails, `-hashfile` prints nothing, a missing file gives 0), `sc` ×3 (`query` and `qc`: a usage line, exit 1639; the count), `schtasks` ×3, `xcopy` ×3 (probes), `findstr` ×3 (`/n`, `/v`; `/s` and `/m` "ignored"), `sort` ×2, `netstat` ×2, `chcp` ×2 (`65001`: "Invalid code page"), `net localgroup`, `net start`, `find /n` (invalid switch), `arp`, `fsutil`, `icacls`, `setx`, `subst`, `where /r`, `ping` of an unreachable address (exit 0, Windows 1) |
| tools, through the bridge | 1 | `tasklist /nh \| find /c /v ""`: the TUR command's output arrives; Wine's `find` rejects the switch |
| PowerShell | 44 | Linux paths and identity, 22 (`FullName`, `Get-Location`, `Set-Location`, `Resolve-Path`, `Split-Path`, `Join-Path`, `Get-PSDrive C`, `Get-ChildItem` and `dir` with a `UnixMode` column, `-Recurse -Name`, `Select-String`, `$IsWindows`, `$PSVersionTable.Platform`, `OSVersion` ×2, `DirectorySeparatorChar`, `NewLine.Length`, `GetTempPath`, `GetFolderPath`, `Test-Path C:\Windows\System32`, `File.Exists`, the process path: answers such as `/opt/…/drive_c/turfix/notes.txt`, `C:/turfix`, `/`, `Unix`); files written by `Out-File`, `Set-Content`, `>`, `Add-Content` and `Export-Csv` differ from Windows', 5 (the shapes do not say how; line endings or encoding is a guess); `Expand-Archive` fails inside the module (`New-Item: A positional parameter cannot be found…`); no registry provider, 3 (`HKLM:`, `Get-PSDrive -PSProvider Registry`, `Get-PSProvider`); not on Linux, 3 (`Get-Volume`, `Get-WinEvent`, `hostname`); `Start-Process -WindowStyle`, refused by PowerShell for Linux, 2; 8 others (a batch file from PowerShell, a WQL query, `SetEnvironmentVariable(…, "User")`, `Get-Command`, `Get-Help`, `Attributes`, `cmd /c ver`, `tasklist` from PowerShell) |

**The work list for 80 %.** Supported needs 332 passes of 414, 28 more
than now, and tools is at its 60 % threshold with no margin (66 of 110).
The largest clusters: PowerShell paths and identity, 22 (part of it by
design: TurWinCompat says truthfully that the system is not Windows,
section 2.4; Windows paths from the item cmdlets would recover the rest;
judgement); Wine's `sort`, 6, and `find /c` and `/n`, 4; PowerShell file
writing, 6 with `Expand-Archive`; `robocopy`, 4; `certutil`, 4; `sc`, 3;
`schtasks`, 3; `xcopy`, 3; `findstr`, 3. The Wine ones are fixes for
Wine upstream (they raise (a) and the router alike); the PowerShell ones
are the module's. (The estimate of 70.8 % made after run 48304479446 from
candidate (e) was low: the router passes 304, 73.4 %.)

## 5a. Start-up hang and the bash kill

- **Run 43557334087**: the first Wine command in every Windows
  environment hung after printing its output, until its timeout (section
  12); later ones returned normally.
- **Gone since run 48304479446**, where every environment is started once
  before anything is measured (output to a log file): Wine's cmd came up
  in 0.05 s and ran its 237 commands in 25 s (`wine-cmd/meta.json`). That
  supports the explanation of section 12 (Wine's long-lived processes
  holding the first command's inherited pipes); it does not prove it.
- **bash is no longer killed.** The command it was killed at in November,
  `xcopy src\*.c csrc\ /y`, runs into its 90-s timeout; in run
  48304479446 it printed **5,699,179,440 bytes** in that time
  (`bash-shims/raw.json`: 1 MiB kept, the rest counted and dropped), while
  memory peaked at 1,274 MB of 15,701 (`memory.log`) and
  `runner-after.txt` has no out-of-memory line. Consistent with the
  output cap having removed the cause; that the November kill was the
  out-of-memory killer is still not proven.

## 6. Safety: proposed rules

A Windows command pasted into TUR must not damage the real computer by
being taken literally. Proposed (`winshell/rules.py`):

| Rule | Text |
|---|---|
| R1 | Disk, partition, boot and firmware commands (`format`, `diskpart`, `bcdedit`, `bootrec`, `bcdboot`, `bootsect`, `cipher /w`, `manage-bde`, `mountvol`, `convert`, `vssadmin`, `wbadmin`, `reagentc`; `Format-Volume`, `Clear-Disk`, `Initialize-Disk`, the `-Partition` cmdlets, `Set-SecureBootUEFI`, the BitLocker cmdlets) are **refused, always**, with what they do on Windows and where TUR does that work. Nothing typed in a terminal reaches disks or the boot loader; that stays with TUR Storage and its confirmation path, which the assistant cannot operate either (AGENTS.md). |
| R2 | Power, repair and update commands (`shutdown`, `Stop-Computer`, `Restart-Computer`, `sfc`, `chkdsk`, `dism`, `winget`) are **not passed on**. They are answered with the TUR action that has that meaning. |
| R3 | A recursive delete or a mirror (`del /s`, `rd /s`, `robocopy /mir`/`/purge`/`/move`, `Remove-Item -Recurse`) whose target, reached through a drive letter, lies **outside the Windows environment's own drive** (a mapped folder such as Documents, or another drive letter) is refused unless the person confirms; so is one that names the root of a drive, and one whose target cannot be worked out before it runs (a variable). The same verbs inside the environment run. |
| R4 | Registry writes and service and account commands run only inside the Windows environment. That holds by construction: `reg`, `sc`, `net` and the registry paths of PowerShell reach Wine's registry and services, never the computer's. |
| R5 | A line that starts another shell (`cmd /c`, `call`, `start`, `powershell -Command`, an encoded command) is judged by what that shell would run. |
| R6 | No command gets privileges: nothing here calls `sudo`, `pkexec` or polkit. |

The rules are lexical: a seat belt. A batch file, a variable or a program
can do what a line does not show. Two things stand behind them: the R1
commands are also **programs on the Windows `PATH` that refuse**, so a
batch file that calls `format` meets the refusal too (tested); and the
real wall is the runtime's sandbox (`tur-runtime`, bubblewrap), which only
shows a Windows program the folders it was granted. The experiment's
`safety-hazard` rows measure what happens to a mapped folder with plain
Wine and no rule, to show what R3 is for.

A piped web script (`irm … | iex`) gets **no special handling**: it is
ordinary PowerShell and can touch only what any command in that shell can
touch. Nothing here automates, documents or eases licence activation;
`slmgr` is answered with one sentence (TUR's Windows environment is not a
Windows installation and has no licence to manage).

Tests (`safety_cases.py`, `integration.py`): 43 cases (32 to refuse, 11 to
allow) judged without being run; 15 of them then run for real in a throwaway Windows environment whose
Documents folder is a mapped folder holding canary files, through the
router and, for R3, through plain Wine.

- Verdicts on the development machine (pure Python, no command run): 43 of
  43 as expected.
- In CI, with Wine (run 43557334087): verdicts 43 of 43 as expected; the
  15 cases run for real all passed: every line that must be refused was
  refused and the canary files survived, and every line that must be
  allowed ran (exit 0) with the canary intact. Without the router (plain
  Wine), `rd /s /q %USERPROFILE%\Documents` and `del /s /q
  %USERPROFILE%\Documents\*` **deleted the canary files in the mapped
  folder** (exit 0): what R3 is for; `robocopy empty
  %USERPROFILE%\Documents /mir` left them (exit 16). Plain Wine has no
  `format`, `diskpart` or `bcdedit`: in runs 48325848305 and 48331062472
  each was answered "Can't recognize … as an internal or external
  command" (exit 1); in November `format D: /q` had hung as the
  environment's first Wine command (section 12). Both runs of 9 December
  repeated the verdicts (43 of 43), the runs (15 of 15) and the plain-Wine
  results above.

## 7. Integration pieces

Run 43557334087 (`integration.md` in `wincli-candidates`):

- **binfmt_misc**: 5 of 5. `./hello.exe one "two words"` (exit 7, both
  arguments, current directory `C:\turfix`), `./scripts/hello.bat`,
  `./scripts/args.cmd one "two three"` (exit 3), `./scripts/hello.ps1
  -Name World` and `hello.bat` by bare name with its folder on PATH all
  ran from bash; without the execute bit, bash refuses (exit 126), as for
  any download.
- **Path translation**: 23 of 24. The one failure is
  `C:\users\root\Documents\canary.txt`, where Documents is a link to
  the mapped folder: `winpath.py` answers the path through the link,
  `winepath` the link's target. Both name the same file; the check
  compares the strings without resolving links (a check to fix, not a
  translation error; inference from the two paths printed). A Windows
  path given to Linux `curl` reached it.
- **The bridge**: 0 of 4 (pipe, `for /f`, batch file; see section 5,
  item 1); the fifth test then stopped the step with a harness error
  (`str.index` of text that was not there), so the order, exit-code,
  `%errorlevel%` and "batch file that calls format" tests did not run.
  Fixed for the next run.
- **A wilder idea**: not reached; PowerShell for Windows did not start
  under Wine (section 5, item 2).

Run 48304479446: NOT RUN (the job was stopped before integration, section
12). Run 48325848305: binfmt 5 of 5 and paths 23 of 24 as before; the
bridge 5 of 8: pipe ×2, `for /f`, batch file and sequence pass (output
through the file), the exit-code test and the batch file calling `format`
fail with 253 (`rc=253` where 5 is expected), and the `%errorlevel%` test
fails as below.

Run 48331062472 (`integration.md` in its `wincli-candidates`; the step
took 8 s): binfmt 5 of 5, paths 23 of 24 (the same link case), and **the
bridge 7 of 8**: pipe ×2 (`tree /f /a | findstr deep`, `ipconfig |
findstr /i IPv4`), `for /f` over `getmac`, a batch file calling `getmac`,
order in `getmac & echo after`, the exit code (`taskkill` of a missing
process: 128), and a batch file that calls `format` stopped by the
refusing program on `PATH` (`rc=5`). The wilder idea: not reached.

**The one failure, "errorlevel after a TUR command", is the check's
mistake, not the bridge's.** It runs, as one line,

```text
taskkill /f /im nosuchproc_tur.exe 2>nul & call echo rc=%errorlevel%
```

and expects `rc=128`. cmd.exe expands `%…%` when it reads a line, before
any command on it runs ("the current expansion which happens when a line
of text is read, not when it is executed", `set /?`); `call` expands
again, but the text is already `rc=0`. Real Windows prints `rc=0` here
too (from cmd's documented parsing; not run on the judge), and Wine's cmd
printed `rc=0` in both runs although `taskkill` had left 128 (and 253 in
run 48325848305). The bridge does set the errorlevel: the same `taskkill`
alone exits 128, `tools.taskkill-missing` passes with 128, and
`hidden.bat`'s `echo rc=%errorlevel%` on a line of its own printed
`rc=5`. A line that would test it (not tried): `… & call echo
rc=%^errorlevel%`. The test is not changed here.

The pieces:

| Piece | Test |
|---|---|
| binfmt_misc | handlers by magic (`MZ`) and by extension (`.bat`, `.cmd`, `.ps1`) that hand the file to `tur-winshell --run-file`; `./hello.exe one "two words"`, `./scripts/hello.bat`, `./scripts/args.cmd one "two three"` (exit code 3), `./scripts/hello.ps1 -Name World` from bash; and what happens without the execute bit, as a download arrives |
| Path translation | `winpath.py` against Wine's own `winepath`, both directions, case-insensitive spelling, mapped folders (a file in a mapped folder gets the `C:\users\…\Documents\…` path a Windows program would use, where `winepath` answers `Z:\…`), paths inside arguments (`--output=C:\…`, `/out:C:\…`, `NUL`), and through a real Linux tool |
| Scripts by name | in the corpus: `scripts\hello.bat`, `hello` with the folder current, `.\scripts\hello.ps1`, a batch file from PowerShell |
| The bridge | a TUR command in a pipe, in `for /f`, in a batch file; order in a sequence; its exit code and `%errorlevel%` |
| A wilder idea | under Wine, `Get-CimInstance` needs Windows' `mi.dll`, which Wine does not have, but the older .NET route to WMI goes through COM, which Wine implements (`wbemprox`). Six probes say whether `[wmisearcher]`, the .NET registry API and the .NET service API work in PowerShell for Windows under Wine; if they do, a small module gives candidate (b) its CIM back with Wine's own data |

## 8. Product shape (proposal; to be confirmed by the numbers)

The design the prototype argues for, to be kept or changed by section 4:

1. **A Windows mode in TUR's terminal**, as two Konsole profiles:
   "Command Prompt" is Wine's `cmd.exe` in the person's default Windows
   environment with TUR's commands on its `PATH`; "PowerShell" is
   PowerShell with `TurWinCompat` (or PowerShell for Windows under Wine,
   whichever section 4 favours). In this mode a tutorial's lines mean
   what they mean on Windows: `%VAR%`, `C:\…`, `for %i`, `$env:…`.
2. **The same commands everywhere, where they cannot collide.** In bash,
   a Windows command name that means nothing on Linux (`ipconfig`,
   `tasklist`, `systeminfo`, `winget`, `sfc`, …) runs TUR's command or
   its explanation; names Linux already has (`ping`, `tar`, `find`,
   `sort`, `echo`, `set`, …) keep their Linux meaning. Candidate (e)
   measures how far that goes: bash rewrites `C:\Users\me` and `$env:X`
   before any shim sees them, so pasted lines with paths or variables
   need Windows mode. bash's command-not-found hook is where the offer
   "this looks like a Windows command; run it in Windows mode?" belongs.
3. **Files by name**: `./setup.exe`, `./install.bat`, `./script.ps1` go
   through `tur-winshell` (binfmt_misc), which hands programs to
   `tur-runtime`. In the product an `.exe` started this way must take the
   same route as one started from the desktop: inspection, the sandbox,
   the per-application environment (ADR-0007). The spike calls Wine
   directly.
4. **When a command has no equivalent, P@x**: `tur-winshell` prints what
   the command does on Windows and what TUR offers, from a table that
   ships with TUR and needs no model. With P@x enabled, the same hook
   hands P@x the line and the explanation as context; P@x may propose
   the TUR action as a typed tool call, which goes through the policy
   engine like any other (ADR-0012). P@x never gets to run a refused
   command: R1 refusals are final for it too.

### 8.1 A third backend: the person's own Windows

The owner has since decided TUR's direction: TUR is installed beside the
person's Windows, as the floor under it, and their own Windows runs inside
TUR on the same desktop. That gives the router a third place to send a
command: **the person's real Windows, when it is running under TUR**. It
is exact by construction for anything about Windows itself; the
Windows-against-Windows control of section 3 is the measure of how exact
(NOT RUN). No such guest exists in CI, so nothing below is measured: it
is where the router should prefer which backend, to be tested when the
guest exists.

| The command is about | Prefer | Why |
|---|---|---|
| **Windows itself**: its updates and repair (`sfc`, `dism`, `chkdsk` of Windows' own volume, `usoclient`, `Get-WindowsUpdate`, `Get-HotFix`), its packages (`winget`, `Get-AppxPackage`), its services, accounts, policies, tasks and event log (`sc`, `net user`, `gpupdate`, `gpresult`, `schtasks`, `Get-WinEvent`, `wevtutil`), its registry, its drivers (`driverquery`, `pnputil`), and every cmdlet of the Windows-only modules (`NetTCPIP`, `DnsClient`, `Storage`, `LocalAccounts`, CIM classes TUR has no data for) | the person's Windows, when it is running; otherwise an explanation that says "this is about your Windows: start it and I will run it there" | Wine can only imitate these, and TUR's own answer ("a read-only image has nothing to repair") is true of TUR but not of the Windows the person is asking about |
| **This computer**: network, hardware, processes on the desktop, power (`ipconfig`, `getmac`, `route`, `ping`, `tracert`, `systeminfo`'s hardware, `tasklist`, `shutdown`, `Get-NetAdapter`, `Win32_Processor`, `Win32_ComputerSystem`) | TUR's own commands | Windows inside TUR sees virtual hardware and a virtual network; the true answer is TUR's. `shutdown` typed in TUR's terminal must not be taken as "turn my Windows off" silently: it is answered, and offers both |
| **Files and programs** (`dir`, `copy`, `findstr`, `robocopy`, batch files, `tar`, `curl`, most PowerShell) | where the files are: the Windows environment (Wine) or PowerShell on TUR for the home folder and its mapped folders; the person's Windows for paths on Windows' own drive | starting a guest to copy a file in the home folder costs seconds and memory for nothing; a path on Windows' drive means the guest's file system is the authority while it runs |
| **Disks, partitions, boot** (R1) | neither: refused in TUR's terminal, and **not forwarded** to the person's Windows either | with Windows installed beside TUR, `diskpart` or `bcdedit` inside that Windows can reach the real disk and the real boot entries. The person can still open Windows' own terminal inside their Windows; TUR does not carry such a line there |
| **Installing applications** (`winget install X`) | ask once: TUR's application centre (the plan from `tur-apps`), or "into your Windows" | both are honest meanings now; the router must not pick silently |

Three consequences for the design:

1. **Two Windows, named apart.** The terminal's Windows mode must say
   which Windows a prompt talks to ("Windows environment" for Wine,
   "your Windows" for the guest); `C:\` is a different drive in each.
   The router's answer to a Windows-itself command when the guest is not
   running is an explanation plus an offer to start it, never a silent
   fallback to Wine's imitation.
2. **The corpus is the test for this backend too.** The same harness can
   drive the guest through its helper and score it against the judge; the
   expectation is the Windows-against-Windows ceiling, at the price of
   the guest's start-up time and memory. NOT RUN.
3. **Nothing changes for licensing commands.** A command typed for the
   person's Windows is a command in their Windows, with no special
   handling by TUR in either direction; TUR still neither automates nor
   documents activation.

## 9. What productising would take

- **`tur-winshell` as a TUR program** (Rust, its own workspace under
  `services/`, command-line and D-Bus), replacing the Python prototype:
  the rules, the router, the explanation table, exit codes. The
  TUR-aware commands move with it; `winget` calls `tur-apps` over D-Bus
  and `sfc`/`chkdsk` call `tur-diagnostics`.
- **The bridge** (`turshim.exe`) built in TUR's image build with
  mingw-w64, installed into every Windows environment `tur-runtime`
  creates; a process handle from Wine for a Linux program instead of the
  trailer and the lock, standard input from a pipe, and `2>nul` honoured
  (section 5, item 1).
- **The PowerShell side** as compiled code: a real registry provider
  (so that `cd HKLM:\`, tab completion and `Get-PSDrive` work) and real
  CIM classes, instead of plain functions over the item cmdlets. The
  prototype's functions lose `$?` for a failing wrapped cmdlet and do not
  stream pipeline input; that is acceptable to measure with, not to ship.
- **Routes through `tur-runtime`**: every Windows program started from the
  terminal goes through the sandbox and the per-application environment;
  which environment a terminal's Windows mode uses (a default one per
  person) needs a design decision.
- **Konsole profiles, the bash/zsh/fish hooks**, and a setting to turn
  the whole thing off.
- **Tests**: the corpus becomes a regression suite; the judge's shapes are
  refreshed from the Windows runners when the corpus changes.
- Wine fixes upstream for whatever section 5 finds in Wine's cmd and
  tools (TUR integrates upstream, it does not fork).

## 10. Licence and legal questions for the owner

### 10.1 PowerShell: the facts (read on 14 November 2026)

| Fact | Source |
|---|---|
| PowerShell is MIT-licensed: `LICENSE.txt`, "Copyright (c) Microsoft Corporation. MIT License" | https://github.com/PowerShell/PowerShell at tag `v7.6.10` |
| The project is alive: 7.6.10 and 7.7.0 published on 10 November 2026; 7.6 is the long-term-support line (LTS packages are published for it; built with .NET SDK 10.0.404); 7.7 is built on .NET 11 | GitHub releases API |
| The release packages contain more than PowerShell's own code: the .NET runtime (MIT) and third-party components; `ThirdPartyNotices.txt` (206 kB) names MIT for nearly all of them, BSD-2-Clause (Markdig, PSReadLine) and one Apache-2.0 | `ThirdPartyNotices.txt` at `v7.6.10` |
| **PowerShell sends usage telemetry to Microsoft unless `POWERSHELL_TELEMETRY_OPTOUT` is set**, and checks for updates unless `POWERSHELL_UPDATECHECK=Off` | `src/System.Management.Automation/utils/Telemetry.cs` at `v7.6.10`; README, "Telemetry" |
| Fedora does not package PowerShell (no `powershell` source package); Fedora does package .NET 10 (`dotnet10.0`) | https://src.fedoraproject.org |
| Sizes: Linux archive 73.4 MB, Windows archive 109.6 MB; unpacked 172 MB (Linux) and 247 MB (Windows), as `du -sh` reported them in run 43557334087, where a fresh Wine 11.20 environment took 1.8 GB | release assets, pinned by SHA-256 in the workflow |
| The Windows-only modules tutorials use (`NetTCPIP`, `DnsClient`, `Storage`, `LocalAccounts`' data, the CIM format files) are part of Windows, not of PowerShell's MIT package; they are Microsoft binaries TUR cannot ship | to be confirmed by section 3 (candidate (b)) |

The experiment downloads the two archives from the project's GitHub
release in CI, checks their hashes, uses them and throws them away.
Nothing is committed or redistributed.

### 10.2 The choice

The project rule says "never bundle Microsoft or Apple binaries". The
PowerShell release archives are binaries built and published by Microsoft
under MIT. The ways forward:

| | Option | Rule | Cost |
|---|---|---|---|
| A | Ship Microsoft's release archive in the image | Breaks the rule as written; needs the owner to read it as "proprietary Microsoft binaries" and say so in an ADR. MIT allows it | None to build; telemetry must be switched off system-wide; the name and logo are Microsoft's trade marks |
| B | Build PowerShell from its MIT source in TUR's CI with Fedora's source-built .NET | Keeps the rule in the way windows-drivers-2 did for KMDF (a TUR-built binary of MIT source). But PowerShell's build restores NuGet packages that are themselves binaries published by Microsoft (`Microsoft.Management.Infrastructure`, `Microsoft.PowerShell.Native`, Roslyn, …); a build with none of those was NOT attempted | A new build pipeline; unknown effort; Fedora itself has not done it |
| C | The person's computer fetches it: the first use of PowerShell mode downloads the official archive by pinned hash, as AGENTS.md already prescribes for Proton builds | Keeps the rule: TUR redistributes nothing | Needs a network on first use; a pinned version to maintain; telemetry off by default in TUR's wrapper |
| D | No PowerShell: cmd and the tools only | Keeps the rule | The PowerShell group (179 of 416 commands) is answered only by explanation |

Section 4 will say how much the PowerShell group is worth. The spike's
own view is C, with the module from this experiment and telemetry off:
it honours the rule, costs no legal review beyond MIT, and matches the
existing Proton precedent.

### 10.3 Other questions

1. **Windows command names and output shapes.** TUR's commands print the
   field names Windows prints ("IPv4 Address", "Image Name", "OS Name")
   because scripts and people read them. They are short functional
   labels, written out by TUR's own code from this computer's data; no
   Microsoft text was copied, and help output is TUR's own words. A
   lawyer should confirm that reproducing such labels and command names
   is not an issue (Wine and ReactOS do the same).
2. **Identity.** `ver`, `systeminfo` and the CIM answers: Wine's `cmd`
   prints "Microsoft Windows [Version 10.0.…]" because programs test for
   it. TUR's own commands say what the computer is. The owner may want a
   single rule for what TUR says when asked "are you Windows?".
3. **GitHub's Windows runners as judge**: allowed by the ADR-0015
   amendment for the guest helper; this experiment relies on the same
   permission for measurement. Only shapes leave the runner. If the owner
   reads the amendment more narrowly, the judge has to be a Windows
   machine of the owner's.
4. **The corpus' shapes as a test asset**: the recorded shapes (exit
   codes, field names, which patterns matched) are facts about Windows'
   behaviour, kept as CI artifacts, not committed. Committing them would
   make the regression suite independent of the Windows runners; that is
   a question for the same review.

## 11. Known limitations and threats to validity

- **The current result lacks (b)** and is scored against the Windows
  truth of 14 November (section 3.1), which is sound only while the
  corpus, shape and fixture code are unchanged (they are). Fedora's Wine
  moved from 11.20 to 11.23 between November and December: the image is
  pinned, its packages are not. In run 43557334087, after each
  environment's first Wine command timed out, its process group was
  killed, probably with Wine's background processes, so later Wine
  commands there may have run without Wine's services (inference); the
  runs of 9 December start every environment before measuring and keep
  them.
- **The judge is Windows Server**, not Windows 11 Home or Pro. Known
  consequences: PowerShell's default execution policy allows local
  scripts on Server and forbids them on client Windows; `winget` may be
  absent; some services differ. A Windows 11 client judge (GitHub offers
  `windows-11-arm`, a different architecture) was NOT RUN.
- **The corpus is one author's idea of "everyday"**, written before the
  measurement and not drawn from a sample of real tutorials. The
  held-out set is by the same author. A corpus mined from popular
  support pages is a follow-up.
- **The router is tuned on the corpus it is scored on** once the first
  run is in; the held-out set and the oracle column bound the optimism.
- **Shape is not meaning.** A probe that matches "IPv4 Address … : an
  address" does not check that it is the right address. The comparators
  were chosen so that a pass needs the right structure and plausible
  values; they cannot prove equivalence.
- **The container is not TUR**: Fedora 45 with Fedora's Wine, run as
  root, on Ubuntu's kernel; no desktop, no `tur-runtime` sandbox, no TUR
  image, no service manager. In run 43542007242 the runner's service
  manager could not be reached from the container; in run 43557334087,
  with the runner's process namespace and systemd socket shared, it still
  answered "offline". From the next run on neither is shared (a command
  run as root in a privileged container that shares them could reach the
  runner), so `Get-Service` and `Win32_Service` show only the Windows
  environment's services, and `tasklist` only the candidate's own
  processes.
- **No guest**: the third backend of section 8.1 (the person's own
  Windows) is design only.
- **Linux exit statuses keep eight bits**; Windows exit codes have 32.
  The harness reads the full code from a file; a shell pipeline on Linux
  cannot.
- **The PowerShell module is a prototype** (section 9); its registry
  cmdlets start one Wine process per call.
- **`tasklist` shows Linux process identifiers**, also for Windows
  programs, whose Windows process identifiers differ; `taskkill /pid`
  agrees with `tasklist`, but a Windows program that asks Windows for
  that PID will not find it.

## 12. Runs

| Run | Commit | What | Result |
|---|---|---|---|
| 43537757872 | `c2192cf` | first push: registration, corpus, harness, candidates | Both Windows jobs got a runner within three minutes and **failed at checkout**: the repository contains a path Windows cannot create (`services/tur-device-manager/tests/fixtures/laptop/sys/bus/pci/devices/0000:00:00.0`). The Linux job was cancelled in the queue. Nothing measured |
| 43538182154 | `602849c` | telemetry off; WMI-through-COM probes | never started: it waited behind the first run, whose scorecard job (`if: always()`) sat in the queue for an Ubuntu runner. Superseded |
| 43542007242 | `a4996c3` | Windows jobs with `sparse-checkout`; the scorecard no longer runs for a superseded run; the held-out set, behind a switch | **Windows**: both jobs failed at checkout again: git on Windows refuses the checkout over that path, sparse or not, unless `core.protectNTFS` is off (found by the `inwin` spike; issue 130). **Linux**: packages installed (Wine `wine-11.20 (Staging)`, mingw64-gcc 16.2.1, Python 3.15.2), PowerShell 7.6.10 for Linux started, the three Windows programs built; then Wine refused to create the Windows environment ("'/work' is not owned by you, refusing to create a configuration directory there") and the script stopped. The runner's systemd was not reachable from the container. No command of the corpus ran |
| 43557334087 | `733400d` | Windows jobs check out by hand with `core.protectNTFS` off; Windows environments under a directory root owns; the container shares the runner's process namespace; Python 3.15's `shutil.rmtree`; results saved every 20 commands | **Windows**: both jobs ran the corpus (413 commands each; the 2025 job in about 4 minutes with the 5.1 pass, the 2022 job in about 2). **Linux**: tur-winshell, PowerShell for Linux with and without the module, and the integration tests ran; the scorecard was produced (section 3). Three things failed. (1) **Wine's cmd (a) and PowerShell under Wine (b) produced nothing**: the first Wine command of each hung for its whole timeout (180 s, 240 s), then the harness called `wineserver -p` with captured output, which never returned (the server it starts keeps the pipe open), and the uncaught timeout ended both candidates. The same hang hit the first Wine command of every other environment, after that command had printed its output: the router's bring-up (180 s, exit -9 from the harness's own kill; 281 s total of which 98 s were commands), bash's first Wine command (`cmd.set-delayed`, 90 s), the module's (`ps.env-child`, 90 s) and the integration test's (`format D: /q` under plain Wine, 120 s). Later Wine commands in those environments returned normally (the router's in about 0.1 s each). Cause (inference consistent with all five): the first Wine command of a fresh wineserver starts Wine's long-lived processes, which inherit its standard output and error and, under the persistent wineserver started for each copy, never exit. Not the causes: the environments were not created in parallel (one template, made once, then copied: `wineboot.log`); no two candidates shared one; Mono and Gecko were disabled when the template was made and the hung commands had already printed their output. (2) **bash (e) was killed with SIGKILL** at its 173rd command, `xcopy src\*.c csrc\ /y`, between about 95 and 110 s into it (the job log's timestamps less the logged durations of the 172 earlier commands), i.e. at or just after the end of its 90-s timeout; the harness itself (PID 15135, whose marker is in `meta.json`) was the process killed, and the last 13 results since the save at command 159 were lost. No command that can signal processes ran after `taskkill` at command 147, nothing else ran in the container, and the killed process was the one holding the command's output in memory; in bash that line becomes `xcopy src*.c "csrc /y"`, and Wine's `xcopy` then prints its "file or directory?" question in a loop on an empty input. **Most likely the kernel's out-of-memory killer** (inference: no `dmesg` was captured. The old reader kept everything a command printed in memory, and then copied it several times to compute the shape; a local test with a Python writer printing such a prompt in a loop pushed 1.6 GB through a pipe in 3 s. Wine's `xcopy` is slower than that, by an unmeasured factor). (3) The bridge returned 253 for every TUR command (section 5) | Partial: section 3 |
| 48304479446 | `d73dd71` (the branch's head when the run was started by hand; the experiment's files are those of `cd1aef2`) | Started by hand with `candidates_only` (Windows truth of run 43557334087). Workflow by `workflow_dispatch` only, with `fresh` (held-out set, off by default) and `candidates_only`. Every Windows environment started once before anything is measured, with Wine's output in a log file, and no wineserver call with captured output; plain Wine's two candidates one after the other; output read with a 1 MiB cap per command (the rest counted and dropped); results saved after every command; a harness error in one command or step recorded and the rest run; per-candidate time budgets; one process namespace per candidate and no runner process namespace or systemd socket; diagnostics: Wine's messages for every start and bring-up (`wine.log`), timings (`timings.txt`, `meta.json`), memory every 10 s (`memory.log`), `dmesg` and memory at the end inside and outside the container, the bridge helper's file descriptors (`turshim-diag.log`), a `+process` trace of one bridge call | **All candidates measured in 7 minutes** (`timings.txt`: packages 12:43:27, environment template done 12:44:23, last candidate, bash, ended 12:50:31): Wine's cmd (a) 28 s, PowerShell for Linux 54 s, with the module 76 s, the router 120 s, bash 111 s, all over their whole corpus; (b) did not start (section 5, item 2). The first-command hang of November did not recur, and bash was not killed (section 5a). The bridge failed as before and `turshim-diag.log` shows why (section 5, item 1). **Two harness mistakes spoiled the rest.** (1) After the two candidate streams ended, `fedora-run.sh` waited in a bare `wait`, which also waits for the background memory logger, which never ends: the script sat there until the job's 80-minute limit stopped it (`memory.log` runs on to 14:03), so **integration did not run**, and about 70 runner-minutes were spent idle; the container's own end-of-run record (`system-after.txt`) was never written; the runner's (`runner-after.txt`) was. (2) The scorecard job downloaded the run's artifacts without naming them; with `candidates_only` the run has a single artifact of its own, which the download action then unpacks straight into the target directory instead of a directory of its name, so `score.py` looked in a directory that did not exist and **the job's scorecard had no candidate rows** (the job still ended green). Section 3.1 is computed afterwards from the artifact | Partial: section 3.1 |
| 48325848305 | `51c99c8` | Started by hand with `candidates_only`. The script waits for exactly its two candidate streams, the memory logger stops itself after 75 minutes and is killed first at exit; the scorecard job downloads each artifact by name and stops if no candidate result is there; the candidates job's limit is 40 minutes and the per-candidate budgets are cut to fit what was measured; the bridge uses a temporary file, a start marker, a trailer and a lock instead of a pipe and a process handle, the helper asked by a variable (section 5, item 1) | **16.5 minutes** for the script (`timings.txt`: packages 14:36:27, end 14:53:00); integration ran and the job made its own scorecard: both harness mistakes of 48304479446 are fixed. The bridge's output arrived, but the helper never saw the variable: 31 router commands ended 253, eleven of them after 30 s, and the router's 480-s budget ran out with 134 PowerShell commands not run (63.2 % of 280 scored; not comparable) | Bridge half fixed |
| 48331062472 | `27890c8` | As 48325848305, with the request as the helper's first argument, `--turshim-trailer` | **7 minutes** for the script (15:02:00 to 15:09:04): every candidate but (b) over its whole corpus (the router in 117 s), integration in 8 s, the scorecard by the job. The bridge works (section 5, item 1); tur-winshell 73.4 % | **Current result: sections 1.1 and 3.1** |

Runner time of the three runs of 9 December (the Windows jobs did not
run): the Linux candidates jobs took about 80 minutes (48304479446:
12:43:08 to 14:03:27, from the job record; about 73 of them idle after
the last candidate ended at 12:50:31, the harness mistake above), about 17
and about 7.5 (48325848305 and 48331062472: the script's times above plus
the steps around it, judged from the artifacts' file times; these two
jobs' own start and end times are not in the evidence); each scorecard job
under a minute (8 s for 48304479446; the other two wrote their files 20 s
after the candidates' last). About 105 runner-minutes in all, of which
about 73 were wasted.

A finding outside the experiment: **the repository cannot be checked out
on Windows** by `actions/checkout`, sparse or not (the device-manager
fixture's `0000:00:00.0` directories; issue 130). A job on a Windows
runner has to check out by hand with `core.protectNTFS` off and a sparse
set, as this workflow now does, until the fixture is renamed.

Upstream versions pinned or observed: Fedora 45 container image
`sha256:fa773d10…3770`; Wine `wine-11.20 (Staging)` (package
`wine-11.20-1.fc45`, printed by both Linux runs of November;
`wine-11.23 (Staging)`, `wine-11.23-1.fc45`, in the three of December);
PowerShell 7.6.10
(`powershell-7.6.10-linux-x64.tar.gz` sha256 `e261cabc…e10d`,
`PowerShell-7.6.10-win-x64.zip` sha256 `7d871531…e166`); the Windows
runners' PowerShell: 7.6.9 on `windows-2025`, 7.6.10 on `windows-2022`
(run 43557334087).

## 13. Proposed decision text (for the lead to number)

To be completed with the numbers. Draft:

> **Windows command lines on TUR.** TUR offers a Windows mode in its
> terminal: Wine's `cmd.exe`, and PowerShell, in the person's Windows
> environment, with TUR's own commands on the path for the commands whose
> meaning on TUR is a TUR action (`winget`, `ipconfig`, `tasklist`,
> `sfc`, `chkdsk`, `shutdown`). Windows command names that do not collide
> with Linux ones also work in the ordinary shell. Disk, partition and
> boot commands are refused; recursive deletes that would leave the
> Windows environment need confirmation; power, repair and update
> commands are answered with the TUR action. A command with no equivalent
> is explained, never left at "not found". PowerShell is [fetched by the
> person's computer on first use / built by TUR / shipped / not offered]
> (owner's decision), with telemetry off. TUR does not claim that every
> Windows command works: the measured pass rates are published with each
> release.

## 14. Follow-ups

1. The bridge works (runs 48325848305 and 48331062472). Left: an
   integration test that proves the lock probe directly (a helper that
   pauses longer than 200 ms between two lines); `2>nul` on a TUR command,
   which does not reach the helper (section 5, item 1); standard input
   from a Wine pipe.
2. The integration check "errorlevel after a TUR command" expands
   `%errorlevel%` before the TUR command runs (section 7); rewrite it.
2a. PowerShell for Windows under Wine (b): with invariant globalisation it
   exits 0 and prints nothing (section 5, item 2); find out where its
   output goes before anything else is tried on it.
3. The path check of section 7 compares strings where it should compare
   files (links).
4. Wine's own tool matches TUR's on 7 bridge lines (`systeminfo` ×2,
   `tasklist` ×4, `taskkill` of a missing process; section 4). Whether to
   keep TUR's there is a design question: TUR's report the computer's
   real processes and hardware (section 8.1).
4a. The clusters of section 5.1, the work list for 80 %: in Wine upstream
   `sort`'s order, `find /c` and `/n`, `robocopy`'s exit 16, `sc query`
   and `qc`, `certutil`, `schtasks`; in TurWinCompat, Windows paths from
   the item cmdlets where that is not a question of identity, the writing
   cmdlets' files, `Expand-Archive`, and a registry provider (item 10).
5. The held-out set, once, at the end (workflow input `fresh`).
6. A Windows 11 client judge.
7. A corpus mined from real tutorials and support pages.
8. If the COM route works under Wine: a module that gives PowerShell for
   Windows its CIM cmdlets back there, and a second look at (b).
9. ReactOS's command-line tools (GPL, not Microsoft's) under Wine for the
   tools Wine lacks (`tracert`, `nslookup`, `tree`): NOT RUN, one cheap
   test.
10. A real registry provider for PowerShell on Linux, compiled, backed by
    the Windows environment's registry.
11. Wine bug reports and patches for what section 5 finds (first: `xcopy`'s
    prompts loop forever at end of input; then `find /c`, `sort`).
