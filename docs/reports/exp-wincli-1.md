<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# exp-wincli-1 — TUR's terminal behaves like a Windows PC's (experiment)

> **Status: PARTLY SUPPORTED on the project's own corpus; well below the
> registered bar on unseen commands.** Run 48457494579 (10 December 2026,
> started by hand with `fresh`) gives three numbers for tur-winshell,
> judged against Windows Server 2025:
>
> | Set | Passes | 95 % interval | What it measures |
> |---|---|---|---|
> | Main corpus, 414 commands | **348 (84.1 %)**; cmd 87.2, tools 75.5, PowerShell 87.2 % | 80.2 to 87.3 % | the commands TUR's layer was built and checked against |
> | Held-out set 1, 54 commands (14 November, same author; seen since 9 December) | **50 (92.6 %)** | 82.4 to 97.1 % | new lines of the same author's kinds |
> | **Held-out set 2, 60 commands (10 December, another author, an agent session that saw no implementation and no result)** | **39 (65.0 %)**; cmd 66.7, **tools 56.2**, PowerShell 69.2 % | **52.4 to 75.8 %** | **the only measurement on commands nobody fitted to** |
>
> **What they mean.** On the unseen set TUR's own layer (the router, the
> bridge, TUR's commands, the PowerShell module) adds **5 passes** over
> Wine and PowerShell for Linux used as they are (7 gained, 2 lost);
> on the main corpus it adds 123. The existing parts themselves do about
> equally well on both (54.7 and 56.7 %). Most of the main corpus's
> advantage therefore came from fitting TUR's layer to the main corpus's
> own commands; TUR's text and file commands, written from Microsoft's
> documentation, are the part that carried over (7 of the 8 set-2 lines
> through them pass), while the module broke two lines that PowerShell for
> Linux passes unaided. Against the registered criteria (section 1): on
> the main corpus the 80 % and 60 % clauses hold and "every command not
> passed is answered" does not (57 are not); **on set 2 none of the three
> holds** (65.0 %, tools under 60 %, 19 unanswered). Kill clauses: not met
> on any set. The 84.1 % is not the rate to expect on everyday commands in
> general. Set 2 has now been seen; the next measurement of generalisation
> needs a third set (section 18.10).
>
> The fixes of 10 December (section 17) gave exactly the predicted 4 passes
> and 1 answer; no verdict got worse for any candidate; the bridge passes
> 20 of 20 integration tests, **`2>nul`, `2>file` and `2>&1` on a TUR
> command now work**; the module's new tests pass 11 of 12. PowerShell for
> Windows under Wine (candidate (b)) still does not start. Section 18 has
> the details.
>
> **How strict a pass is** (section 2.2): the same exit class (or exact
> code where it carries meaning), the same fixture tree afterwards, and the
> same *shape* of output: normalised text for output from the fixture,
> pattern matches for machine-dependent output. It is not "identical
> output". The scrutiny of section 4.1 found no pass of the router that
> rests on an accident, one judge result that is itself a failure
> (`winget install`, which costs the router a pass and gives Wine one), and
> that the held-out set's PowerShell part is easier than the main corpus'.
>
> **Earlier runs** (section 12): 14 November (`733400d`, 66.9 %, Wine's
> candidates did not produce results), three runs on the morning of 9
> December that fixed the harness and the bridge (73.4 % at `27890c8`), and
> run 48379107269 on 9 December (`4b0b595`: 83.1 % main, 92.6 % set 1),
> which sections 3 to 16 describe.

```text
TUR DEVELOPMENT REPORT

Task ID:          exp-wincli-1 (time-boxed research spike)
Subsystem:        Windows compatibility (command line); no TUR service
Build ID:         not applicable: this task builds no image
Source revision:  exp/wincli (pull request 125); latest run 48457494579
                  (10 December, head 80faf03 as reported); before it
                  4b0b595 (run 48379107269), 733400d, cd1aef2, 51c99c8,
                  27890c8

SUMMARY
- What changed: an experiment, not a feature. A corpus of 416 everyday
  Windows command lines plus two held-out sets (54 and 60), a harness that runs it on real
  Windows (GitHub's Windows runners) and reduces every result to a shape,
  six Linux candidates scored against that shape, a prototype router
  (tur-winshell) with TUR-aware commands, a bridge from Wine's cmd.exe to
  Linux programs and a PowerShell compatibility module, integration tests
  and proposed safety rules with tests.
- Why: the owner wants TUR to act like a Windows PC at the command line
  too. Nobody had measured how close a Linux system gets, with real
  Windows as the judge (section 16).

FILES
- Added: tests/experiments/wincli/** (corpus, harness, scoring, the
  prototype, three small Windows programs in C), .github/workflows/
  exp-wincli.yml, docs/reports/exp-wincli-1.md
- Modified: none
- Removed: none

BUILD
- Command: none on a development machine. In CI: mingw-w64 builds
  turrun.exe, turshim.exe and hello.exe in a Fedora 45 container.
- Result: built in every run since 43542007242 (mingw64-gcc 16.2.1);
  they ran in runs 48379107269 and 48457494579.
- Warnings: none printed

TESTS
- Unit tests: the pure-Python parts (shape reduction, scoring, path
  translation, the documented behaviour of the new commands, the safety
  verdicts) on the development machine with the Python interpreter only;
  nothing was compiled, and no Wine, PowerShell or container was run there.
- Integration tests (workflow exp-wincli, sections 7 and 18.5), run
  48457494579: safety verdicts 43 of 43 as expected; safety runs 15 of 15
  (every refused line left the canary intact); path translation 23 of 24
  (the failing check compares strings where it should compare files);
  binfmt 5 of 5; bridge 20 of 20 (`2>nul`, `2>file`, `2>&1` included);
  module 11 of 12 (`Get-WinEvent` is explained but exits 0); PowerShell
  for Windows under Wine did not start.
- Corpus: sections 3 and 18; the judge's own consistency: Windows Server
  2022 against 2025 passes 99.0 % of the main corpus and 60 of 60 of
  held-out set 2.
- Boot tests: NOT RUN (nothing here can affect boot)
- Hardware tests: NOT RUN (not applicable)
- Performance tests: seconds per command, median and 90th percentile,
  section 3

DIAGNOSTICS
- Log paths: CI artifacts of run 48457494579: wincli-truth-windows-2025,
  wincli-truth-windows-2022, wincli-truth-raw-windows-2025 and -2022,
  wincli-candidates, wincli-score (the judges' raw output is kept for a
  short time only; the shapes are kept); likewise for run 48379107269
- Diagnostic bundle path: not applicable
- Relevant error IDs: none

RECOVERY
- Rollback procedure: close the pull request; nothing outside
  tests/experiments/wincli/ and one workflow file is touched
- Recovery tested: not applicable

KNOWN LIMITATIONS
- See section 11.

NEXT SAFE ACTION
- The owner's decisions in sections 10 and 1.2. The question "how close
  does TUR get on everyday commands?" now has two answers that differ by
  19 points (section 18); if the feature is taken up, seal a third
  held-out set before any fix made from set 2 (section 18.10), then the
  work list of sections 14 and 18.9.
```

## The answer

From run 48457494579 (section 18), with (b) missing:

- **On 60 unseen commands by another author (held-out set 2), tur-winshell
  passes 39: 65.0 %** (95 % interval 52.4 to 75.8 %; cmd 12 of 18, tools
  9 of 16, PowerShell 18 of 26). On the **main corpus** it passes 348 of
  414, **84.1 %** (80.2 to 87.3 %), and on held-out set 1 (same author as
  the main corpus) 50 of 54, 92.6 %. The 19-point gap between the corpus
  and the unseen set is the run's most important result.
- **What TUR's own layer adds** over Wine and PowerShell for Linux used
  as they are: 123 passes on the main corpus, 16 on set 1, **5 on set 2**
  (7 gained, 2 lost to the module). The existing parts pass 54.7 % of the
  main corpus and 56.7 % of set 2: set 2 is not harder for them; TUR's
  layer was fitted to the main corpus's commands. TUR's documented text
  and file commands carried over; the module did not (section 18.7).
- **Against section 1**: on the main corpus the 80 % and 60 % clauses hold
  and the third does not (57 unanswered); on set 2 none of the three holds
  (65.0 %, tools 56.2 %, 19 unanswered). Neither kill clause fires on any
  set. A large majority in the registered sense (80 %) of everyday
  commands is shown for the corpus, not for unseen commands (18.8).
- **The 21 set-2 commands not passed**: 12 Wine's `cmd.exe` or tools, 7
  TUR's layer (6 defects, among them two lines the module breaks, and 1
  by design), 2 PowerShell for Linux, none the check (18.6).
- **The fixes of 10 December** gave the 4 passes and 1 answer section 17
  predicted, and no verdict got worse; `2>nul` on a TUR command works.

From run 48379107269 (section 3), with (b) missing, kept for the record:

- **tur-winshell passes 83.1 %** of the 414 main-corpus commands it ran
  (cmd 109 of 125, 87.2 %; tools 83 of 110, 75.5 %; PowerShell 152 of
  179, 84.9 %), half-passes 43, answers 8 with an explanation and fails 19.
  On the **held-out set**, which was written on 14 November before any
  result existed and never run before, it passes **50 of 54 (92.6 %)**:
  cmd 12 of 13, tools 12 of 15, PowerShell 26 of 26. Both together: 394
  of 468, 84.2 %.
- **Against section 1**: the overall clause (80 %) and the group clause
  (60 %) hold on the main corpus, the held-out set and both; "every command
  not passed is answered" does not (62 and 4). score.py's verdict for all
  three: **PARTLY SUPPORTED**. Neither kill clause fires.
- **What the router adds over the parts it is made of**: the best plain
  candidate per command (Wine's `cmd.exe` and tools, or PowerShell for
  Linux with the module) passes 303 of 411 main-corpus commands (73.7 %)
  and 42 of 54 held-out (77.8 %). The difference is TUR's own commands
  behind the bridge: on every cmd and tools line that names none of TUR's
  commands the router and Wine's `cmd.exe` give the same verdict.
- **What is left** is Wine's `cmd.exe` and tools (35 of the 62 main-corpus
  commands, and all 4 held-out ones) and PowerShell answers that are
  identity by design or need a registry provider (27); section 5.1.
- **Windows against Windows** passes 99.0 %; Windows PowerShell 5.1 against
  PowerShell 7, 92.2 % of the PowerShell group: the checks are not too
  strict for Windows itself.
- **The margin is small and the evidence is one run.** The 80 % clause is
  met by 12 commands; the 95 % interval for 344 of 414 is 79.1 to 86.6 %,
  for 50 of 54 82.1 to 97.9 % (Clopper-Pearson). The main corpus was used
  to verify today's changes, so its gain is partly in-sample; the held-out
  set is the out-of-sample check, and its PowerShell part is easier than
  the main corpus' (section 4.1).

From upstream sources and the versions the runs printed:

- **Fedora 45's Wine was `wine-11.23 (Staging)`** in every run of 9 December
  (`wine-11.20` in November), Python 3.15.2, PowerShell 7.6.10 for Linux.
  The judge reported `Microsoft Windows [Version 10.0.26100.33828]` and
  PowerShell 7.6.10 (in November 10.0.26100.33674 and 7.6.9); the ceiling
  `10.0.20348.5870` and 7.6.10.
- **Of the 42 tool names in the corpus, Wine has 31 as programs of its
  own** (`arp`, `attrib`, `certutil`, `chcp`, `dism`, `fc`, `find`,
  `findstr`, `fsutil`, `hostname`, `icacls`, `ipconfig`, `net`, `netstat`,
  `ping`, `powershell`, `reg`, `robocopy`, `sc`, `schtasks`, `setx`,
  `shutdown`, `sort`, `subst`, `systeminfo`, `taskkill`, `tasklist`,
  `where`, `whoami`, `wmic`, `xcopy`) and `more` built into its cmd. It
  has no `tracert`, `nslookup`, `tar`, `curl`, `tree`, `getmac`, `route`,
  `winget`, `sfc` or `chkdsk`; its `powershell.exe` is a stub.
- **Windows itself moves**: `wmic` is gone from current Windows, and between
  November and December the judge's `winget install` changed from success
  to an error (section 4.1).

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

### 1.1 Where the result stands (run 48457494579)

From the run's `summary.md`, rule judge-only (section 18.2 has every
candidate):

| Clause | Needs | Main corpus (414) | Held-out set 1 (54; same author; seen) | **Held-out set 2 (60; another author; unseen)** |
|---|---|---|---|---|
| Supported: overall | at least 80 % | 84.1 % (348; 80.2 to 87.3 %): yes | 92.6 % (50): yes | **65.0 % (39; 52.4 to 75.8 %): no** |
| Supported: every group | at least 60 % | cmd 87.2, tools 75.5, PowerShell 87.2: yes | 92.3, 80.0, 100: yes | cmd 66.7, **tools 56.2**, PowerShell 69.2: **no** |
| Supported: everything not passed is explained | none left | 57 left: no | 4 left: no | 19 left: no |
| Killed: overall | under 50 % | no | no | no |
| Killed: a group where no candidate passes half | none | no | no | no (tools: 9 of 16) |
| score.py's verdict | | PARTLY SUPPORTED | PARTLY SUPPORTED | PARTLY SUPPORTED (here: only "not killed") |

What TUR's own layer adds over Wine and PowerShell for Linux used as they
are: +123 commands on the main corpus, +16 on set 1, **+5 on set 2**
(section 18.7).

#### The previous run, 48379107269 (kept for the record)

Pass rates from the run's `summary.md`:

| Candidate | Main: cmd | tools | PowerShell | all | Held-out: all | Both: all |
|---|---|---|---|---|---|---|
| (a) Wine's `cmd.exe` and tools | 82.4 % | 41.8 % | | 63.4 % | 57.1 % (16 of 28) | 62.7 % |
| (b) PowerShell for Windows under Wine | | | NOT RUN | NOT RUN | NOT RUN | NOT RUN |
| (c) PowerShell for Linux | | | 42.5 % | 42.5 % | 69.2 % (18 of 26) | 45.9 % |
| (c+) with TurWinCompat | | | 84.9 % | 84.9 % | 100.0 % (26 of 26) | 86.8 % |
| (d) tur-winshell | **87.2 %** | **75.5 %** | **84.9 %** | **83.1 %** | **92.6 %** (50 of 54) | **84.2 %** |
| (e) pasted into bash | 22.4 % | 43.6 % | | 32.3 % | 25.0 % | 31.6 % |
| oracle: best of (a), (b), (c), (c+) per command | 82.4 % | 43.0 % | 86.0 % | 73.7 % | 77.8 % | 74.2 % |

| Clause | Needs | Main corpus | Held-out set | Both | Met |
|---|---|---|---|---|---|
| Supported: overall | at least 80 % | 83.1 % (344 of 414; 332 needed) | 92.6 % (50 of 54) | 84.2 % (394 of 468) | yes, all three |
| Supported: every group | at least 60 % | cmd 87.2, tools 75.5, PowerShell 84.9 | cmd 92.3, tools 80.0, PowerShell 100 | cmd 87.7, tools 76.0, PowerShell 86.8 | yes, all three |
| Supported: everything not passed is explained | none left | 62 neither passed nor answered (2 at a bare "not found") | 4 | 66 | **no** |
| Killed: overall | under 50 % | 83.1 % | 92.6 % | 84.2 % | no |
| Killed: a group where no candidate passes half | none | best per group: 87.2, 75.5, 86.0 | 92.3, 80.0, 100 | 87.7, 76.0, 87.8 | no |

Verdict (score.py, for each set): **PARTLY SUPPORTED**.

### 1.2 Is the third clause the right bar? (for the owner)

The registered "supported" needs every command that is not passed to be
answered. As written and as score.py applies it, an answer is TUR saying,
behind the marker `tur-winshell:` on standard error, that it cannot do
what Windows does. Of the 62 main-corpus commands left, 35 are Wine's own
`cmd.exe` and tools doing something slightly different from Windows
(`set /a` printing nothing, `sc query` missing, a time format; two of them
are checks Windows 2022 fails too), and 16 are
PowerShell telling the truth about the system (`$IsWindows` is `False`).
All but two run and get it partly wrong; the two are `Get-Volume` and
`Get-WinEvent`, which PowerShell for Linux does not have. To make
them "answered" the router would have to recognise in advance every case
where Wine's program will differ from Windows and print a note, which is
the same work as fixing them; or print a note on every line, which would
make the clause meaningless.

The report's view (judgement, not measured): the clause was written with
the "command not found" case in mind, which the router nearly meets (2 of
414 end at a bare "not found", the two cmdlets above, which the module
could answer). As a bar for *partial* results it looks mis-specified: a
system that runs real programs can hardly meet it; even Windows 2022 would
leave 4 commands unexplained against Windows 2025. The criteria are not
changed here; the owner may want to say whether a restated clause (for
example "no command ends at a bare not found, and every refusal is
explained") is what was meant, for future experiments.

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
any result existed (commit `a4996c3`). They run only when
`WINCLI_FRESH=1` and ran once, in the final run (48379107269); they have
their own table.

### 2.2 The judge, and what leaves it

The corpus runs on GitHub's `windows-2025` runner (Windows Server 2025,
build 26100; `cmd.exe` and the runner's PowerShell 7). In the final run
the judge reported `Microsoft Windows [Version 10.0.26100.33828]` and
PowerShell 7.6.10, the version the candidates use (in November
10.0.26100.33674 and 7.6.9); `windows-2022` reported 10.0.20348.5870 and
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
Each has its own copy of a fresh Wine prefix. The container shares
neither the runner's process namespace nor its systemd socket (in November
it shared both, and the service manager was still unreachable), and each
candidate runs in a process namespace of its own, so that `taskkill` or `tasklist` in one candidate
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
   output (and its spooled standard input to the filters), relays what it
   writes and takes its exit code from a trailer (Wine can start a Linux
   program from a Windows one but hands back no process to wait for;
   section 5). The TUR commands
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
| `find`, `findstr`, `sort`, `certutil`, `xcopy`, `robocopy` | implementations from Microsoft's documentation of each command (section 15.2), replacing Wine's programs of the same names in TUR's Windows mode only |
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
`tur-winshell`; refusals for the disk, partition and power cmdlets; and,
for the final run, a Windows view of files on a drive letter (section
15.4).

The CIM answers are honest about what the computer is: `Caption` is the
real operating system's name, not "Microsoft Windows". A script that
tests for that string gets a truthful no.

## 3. Scorecard (run 48379107269)

`wincli-score/summary.md` as the job printed it (re-computed locally from
the artifacts with the branch's `score.py`: identical). Main corpus: 416
commands (125 cmd, 112 tools, 179 PowerShell); 76 state-changing. Two
checks do not hold on the judge itself and are not counted
(`tools.net-user`: no "Administrator" on the runner; `tools.wmic-os`:
`wmic` is gone); three repair commands have no ground truth and are scored
only for whether TUR answers them. (b) did not start, so the oracle is the
best of (a), (c) and (c+).

| Candidate | Group | PASS | PARTIAL | ANSWER | FAIL | NOT RUN | Scored | Pass rate |
|---|---|---|---|---|---|---|---|---|
| Windows, the other version (ceiling) | **all it ran** | 407 | 2 | 0 | 2 | 0 | 411 | 99.0 % |
| Windows PowerShell 5.1 on the judge (floor) | ps | 165 | 8 | 0 | 6 | 0 | 179 | 92.2 % |
| (a) Wine cmd.exe and Wine's tools | cmd | 103 | 15 | 0 | 7 | 0 | 125 | 82.4 % |
| (a) Wine cmd.exe and Wine's tools | tools | 46 | 24 | 0 | 40 | 0 | 110 | 41.8 % |
| (a) Wine cmd.exe and Wine's tools | **all it ran** | 149 | 39 | 0 | 47 | 0 | 235 | 63.4 % |
| (b) PowerShell 7 for Windows under Wine | ps | 0 | 0 | 0 | 0 | 179 | 0 | NOT RUN |
| (c) PowerShell 7 for Linux, as shipped | ps | 76 | 51 | 0 | 52 | 0 | 179 | 42.5 % |
| (c+) PowerShell 7 for Linux + TurWinCompat | ps | 152 | 22 | 0 | 5 | 0 | 179 | 84.9 % |
| (e) pasted into bash, TUR names on PATH | cmd | 28 | 39 | 1 | 57 | 0 | 125 | 22.4 % |
| (e) pasted into bash, TUR names on PATH | tools | 48 | 15 | 7 | 40 | 0 | 110 | 43.6 % |
| (e) pasted into bash, TUR names on PATH | **all it ran** | 76 | 54 | 8 | 97 | 0 | 235 | 32.3 % |
| (d) tur-winshell | cmd | 109 | 12 | 0 | 4 | 0 | 125 | 87.2 % |
| (d) tur-winshell | tools | 83 | 9 | 8 | 10 | 0 | 110 | 75.5 % |
| (d) tur-winshell | ps | 152 | 22 | 0 | 5 | 0 | 179 | 84.9 % |
| (d) tur-winshell | **all it ran** | **344** | 43 | 8 | 19 | 0 | 414 | **83.1 %** |
| best of (a), (b), (c), (c+) per command | cmd | 103 | 0 | 0 | 22 | 0 | 125 | 82.4 % |
| best of (a), (b), (c), (c+) per command | tools | 46 | 0 | 0 | 61 | 0 | 107 | 43.0 % |
| best of (a), (b), (c), (c+) per command | ps | 154 | 0 | 0 | 25 | 0 | 179 | 86.0 % |
| best of (a), (b), (c), (c+) per command | **all it ran** | 303 | 0 | 0 | 108 | 0 | 411 | 73.7 % |

(The ceiling's groups: cmd 123 of 125, tools 105 of 107, PowerShell 179 of
179.)

**Held-out set** (54 commands written on 14 November 2026, commit
`a4996c3`, before any result existed; run for the first time):

| Candidate | Group | PASS | PARTIAL | ANSWER | FAIL | Scored | Pass rate |
|---|---|---|---|---|---|---|---|
| Windows, the other version (ceiling) | **all it ran** | 54 | 0 | 0 | 0 | 54 | 100.0 % |
| Windows PowerShell 5.1 on the judge (floor) | ps | 25 | 0 | 0 | 1 | 26 | 96.2 % |
| (a) Wine cmd.exe and Wine's tools | cmd / tools | 11 / 5 | 1 / 3 | 0 / 0 | 1 / 7 | 13 / 15 | 84.6 % / 33.3 % |
| (c) PowerShell 7 for Linux, as shipped | ps | 18 | 3 | 0 | 5 | 26 | 69.2 % |
| (c+) PowerShell 7 for Linux + TurWinCompat | ps | 26 | 0 | 0 | 0 | 26 | 100.0 % |
| (e) pasted into bash | **all it ran** | 7 | 6 | 1 | 14 | 28 | 25.0 % |
| (d) tur-winshell | cmd / tools / ps | 12 / 12 / 26 | 1 / 1 / 0 | 0 | 0 / 2 / 0 | 13 / 15 / 26 | 92.3 % / 80.0 % / 100.0 % |
| (d) tur-winshell | **all it ran** | **50** | 2 | 0 | 2 | 54 | **92.6 %** |
| best of (a), (b), (c), (c+) per command | **all it ran** | 42 | 0 | 0 | 12 | 54 | 77.8 % |

**Both together**: tur-winshell 394 of 468 (84.2 %; cmd 121 of 138, tools 95
of 125, PowerShell 178 of 205); (a) 62.7 %; oracle 74.2 %; ceiling 99.1 %.

Seconds per command (median, 90th percentile, both sets): Windows 2022
0.08, 0.39; Windows PowerShell 5.1 0.26, 0.50; Wine's cmd and tools 0.05,
0.09; PowerShell for Linux 0.29, 0.38, with the module 0.42, 0.51; bash
0.02, 0.12; tur-winshell 0.19, 0.53. No command of any candidate timed out.
Passes whose exit code differs from Windows' in value but not in class: 6
(4 of bash, and `winget install` for Wine and for Windows 2022, section
4.1; none of the router).

**The runs compared** (pass rates in %):

| Run | Commit | Judge | (a) cmd / tools / all | (d) cmd / tools / PowerShell / all | (c+) | Oracle |
|---|---|---|---|---|---|---|
| 43557334087 | `733400d` | 14 Nov | not measured | 82.4 / 35.5 / 75.4 / 66.9 | 74.9 | 76.5 (PowerShell only) |
| 48304479446 | `cd1aef2` | 14 Nov | 82.4 / 40.9 / 63.0 | 82.4 / 35.5 / 75.4 / 66.9 | 75.4 | 69.6 |
| 48331062472 | `27890c8` | 14 Nov | 82.4 / 40.9 / 63.0 | 82.4 / 60.0 / 75.4 / 73.4 | 75.4 | 69.6 |
| **48379107269** | `4b0b595` | 9 Dec | 82.4 / 41.8 / 63.4 | **87.2 / 75.5 / 84.9 / 83.1** | 84.9 | 73.7 |

Run 48325848305 (`51c99c8`) is left out: its router ran out of time.

## 4. Which architecture wins where

- **cmd**: Wine's `cmd.exe` alone 82.4 %, the router 87.2 %. The six lines
  the router wins (`… | find /c /v ""` ×2, `sort` ×4 through a pipe or a
  redirection) all reach TUR's `find` or `sort` through the bridge; on
  every other cmd line the two agree.
- **tools**: the router 75.5 %, Wine alone 41.8 %, bash 43.6 %. On every
  line that names none of TUR's commands the two give the same verdict. Of the 27 tools lines the router does not
  pass, 8 are answered (`winget` ×3, `sfc`, `chkdsk`, `dism`, `shutdown
  /?`, `ipconfig /flushdns`) and 19 are Wine's programs.
- **PowerShell**: the module doubles what PowerShell for Linux passes as
  shipped (42.5 % → 84.9 %); the router gives the module's verdict on every
  line. The module also *costs* two lines that plain PowerShell for Linux
  passes (`(Get-Command Get-ChildItem).CommandType` and `Get-Help
  Get-ChildItem`: it wraps the cmdlet in a function), which is why the
  oracle's PowerShell row (154) is above the router's (152).
- **bash** is not a way to run Windows lines (32.3 %): it rewrites `\`,
  `%` and `$` before any shim sees them (section 8).

### 4.1 Trying to break the result

Everything below is pure-Python analysis of the run's artifacts
(`results.json`, the judge's and the candidates' `shapes.json`, the
candidates' `raw.json`, the diagnostic logs) and of the git history; the
judge's raw output had expired, so Windows is seen through its shapes.

**(a) Is the held-out set unseen, and comparable?**

- *Unseen.* `git log -p --follow -- tests/experiments/wincli/corpus.py`:
  the 54 entries were added in `a4996c3` (14 November 2026, 04:40 +0300),
  between run 43537757872 (failed at checkout, nothing measured) and run
  43542007242 (no command ran); the first results came from run 43557334087
  on `733400d`. `733400d` changed only two main-corpus timeouts; no commit
  since, today's included, touches `corpus.py`. The held-out lines were
  never run before this run (`WINCLI_FRESH` was 0). Not provable: that
  nothing in today's code was shaped by reading them. Today's commit
  (`4b0b595`) says only ten were seen on screen and none of those is served
  by a changed command; the new code (`textshims.py`, `fileshims.py`,
  `wincmdline.py`, `TurWinView.ps1`) contains no fixture file name, no
  held-out argument and no expected output (grep). Seven held-out lines do
  use the new commands (`find /v`, `find /v /c`, `findstr /b`, `findstr
  /e`, `xcopy` of one file, `robocopy /s … /np`, `certutil -hashfile …
  SHA1`), all with switches Microsoft documents.
- *Comparable?* Partly. Composition (main corpus of 416, held-out 54):

  | | Main | Held-out |
  |---|---|---|
  | cmd / tools / PowerShell | 30 / 27 / 43 % | 24 / 28 / 48 % |
  | state-changing | 18 % | 20 % |
  | with a pipe | 18 % | 28 % |
  | judged by text / probes / exit and files only / columns, keys, JSON | 51 / 33 / 13 / 4 % | 69 / 30 / 2 / 0 % |
  | lines through the six new TUR commands | 40 (10 %) | 8 (15 %) |
  | lines through the module's new Windows view (inference) | 18 | 1 (`Get-ChildItem -Recurse -Filter *.md -Name`) |
  | Wine alone: cmd / tools | 82.4 / 41.8 % | 84.6 / 33.3 % |
  | PowerShell for Linux as shipped / with the module | 42.5 / 84.9 % | **69.2 / 100 %** |
  | Windows PowerShell 5.1 (floor) / Windows 2022 (ceiling) | 92.2 / 99.0 % | 96.2 / 100 % |
  | oracle / router | 73.7 / 83.1 % | 77.8 / 92.6 % |

  **cmd and tools are not easier** in the held-out set: Wine alone does
  about as well on cmd and worse on tools, and the router's held-out tools
  rate (80.0 %) comes from TUR commands (7 of its 12 passes are lines Wine
  alone does not pass: 5 through today's commands, 3 through November's
  `curl`, `nslookup` and `tar`). **The PowerShell part is easier**: 18 of
  its 26 lines are platform-neutral language (`"{0:N2}" -f`, `-join`,
  `Substring`, `Select-Object -First`), which PowerShell for Linux passes
  without help; only 8 need the module (two `Win32_` classes, two registry
  paths, `Get-Service`, `$env:windir`, `whoami` from PowerShell, a
  recursive `-Name`). Its 26 of 26 is not evidence that the module would
  pass the main corpus' harder PowerShell kinds (`[Environment]`,
  providers, `Start-Process`).
- *What it supports*: TUR's commands and the module generalise to unseen
  lines of the kinds they were written for (router over the oracle: +8 of
  54 held-out, +41 of 411 main). *What it does not*: that 92.6 % is the
  rate to expect on everyday commands in general; reweighted by the main
  corpus' group sizes the held-out rates give 92.4 %, which inherits the
  easy PowerShell part. The difference between 83.1 % and 92.6 % is not
  significant on these sizes (Fisher's exact test, two-sided, p = 0.08).
  **95 % interval for 50 of 54: 82.1 to 97.9 %** (Clopper-Pearson; Wilson
  82.4 to 97.1 %); per group: cmd 12 of 13, 64 to 100 %; tools 12 of 15,
  52 to 96 %; PowerShell 26 of 26, 87 to 100 %.

**(b) Every verdict that changed since run 48331062472** (router, main
corpus: 41 up, 1 down, 1 sideways; 304 + 41 − 1 = 344). The judge changed
between the two runs (14 November against 9 December), so the run's
candidates were also scored against the November judge: 345 passes. Only
three main-corpus judge shapes differ: the volume serial number in
`cmd.redir-2nul`'s text, the runner's variables in `cmd.set-quoted`'s (both
fail on every candidate and on Windows 2022 either way), and `tools.winget-install`'s exit
code.

| Became PASS | Lines | What the router printed, against the judge's shape |
|---|---|---|
| TUR `sort` | `type notes.txt \| sort`, `sort /r`, `sort < notes.txt`, `sort < … > sorted.txt & type`, `sort notes.txt`, `sort /r … /o sorted.txt` | `alpha`, `Alpha Beta`, `beta`, `gamma` (and reversed), as Windows; for `/o` and the redirection the output file's hash matches Windows' |
| TUR `find` | `dir /b \| find /c /v ""` (8), `type notes.txt \| find /c /v ""` (4), `tasklist /nh \| find /c /v ""` (16, a probe for a positive number), `find /n "a" notes.txt` | the counts are the line counts; `find /n` prints the header and `[1]alpha` … `[4]Alpha Beta` (the check folds case, so `NOTES.TXT` against Windows' header is not compared) |
| TUR `findstr` | `/n /i alpha` (`1:alpha`, `4:Alpha Beta`), `/v beta`, `/s /i /m "alpha" *.txt *.md` | the same lines; `/s /m` in a different order (`notes.txt` first), which the check sorts away |
| TUR `certutil` | `-hashfile … SHA256`, `MD5`, of a missing file, `-encode` | the right SHA-256 and MD5 of `notes.txt`; exit 2147942402 for the missing file, as Windows; `notes.b64` byte-identical to Windows' (file hash) |
| TUR `robocopy` | `/e`, `/mir …`, `*.c /njh /njs`, a second `/e` with nothing to do | exit 1, 1, 1, 0 exactly (the check is exact) and the destination tree identical to Windows'; robocopy's own text is not compared (its banner reads "robocopy (TUR)") |
| TUR `xcopy` | `/e /i /y`, `/s /i /q`, `src\*.c csrc\ /y` | `3 File(s) copied`, `2 File(s) copied`; trees identical |
| module: files on a Windows drive | `Set-Content`, `Add-Content`, `Out-File`, `>`, `Export-Csv` | the file written is byte-identical to Windows' (CRLF): `Out-File` length 6 = `text\r\n` |
| module: Windows paths | `(Get-Location).Path`, `Set-Location docs; …`, `Resolve-Path`, `Split-Path`, `Join-Path`, `-Recurse -Name`, `Test-Path C:\Windows\System32` | `C:\turfix`, `C:\turfix\docs`, `C:\users\root\Desktop`, `sub\deep.txt`, `True` |
| module: the rest | `Get-ChildItem` and `dir` (Windows' column headers and `d----`/`-a---` rows), `Select-String` (`notes.txt:2:beta`), `Expand-Archive` round trip, `hostname` | as Windows in shape; `Expand-Archive`'s listing in a different order, sorted away by the check |

No pass in the list rests on empty output, an error message or a count
that is right by accident: every changed line printed the content the
check is about, and the counts are the fixture's real line counts. What
the list does show is what the checks leave out: robocopy's and xcopy's
wording beyond the summary line, the order of `findstr /s` and of
recursive listings (sorted on purpose), the case of `find`'s file header,
the time format in `Get-ChildItem`'s rows (PowerShell for Linux prints a
narrow no-break space before `PM`).

The sideways change: `.\scripts\hello.bat` from PowerShell moved from FAIL
to PARTIAL, but for a wrong reason. The module's new hook did catch the
path to a batch file (so PowerShell does call `PreCommandLookupAction` for
it, an open question of section 15), but the command it built ran `python3
--run-file …` without the path of `tur-winshell`: the router printed
Python's own usage message and exited 0, which matches Windows' exit class.
A defect in `TurWinView.ps1` (inference from the output and the code, line
476: the inner `GetNewClosure()` copies only the hook's local variables,
`$file`, not `$winshell` from the enclosing closure). The fix: copy it to a
local variable first, or build the block as text with the path in it, as
the `find`/`hostname` functions above it do.

The same kind of check over the 8 held-out lines the router passes and
Wine alone does not (`echo abc | find /v "x"`, `find /v /c "zzz" data.csv`,
`findstr /b /i "a"`, `robocopy src dst /s … & dir /b dst`, `certutil
-hashfile data.csv SHA1`, `curl -s -o NUL -w "%{content_type}"`, `nslookup
-type=ns example.com`, `tar -cf … & tar -tf`): each printed the real answer
(the SHA-1 of `data.csv` against a probe built from it; Cloudflare's name
servers; `text/html; charset=utf-8`).

Of the router's 18 read-only passes judged on the exit code alone, 11
expect a failure and would pass for any failure (`dir` and `type` of a
missing file, `Get-Item -ErrorAction Stop`, `Get-Process` and `Get-Service`
of a missing name, `certutil` of a missing file, `findstr` with no match,
`ping` of a bad host, `reg query` of a missing key, `where` of nothing,
`taskkill` of nothing). Each printed the right error (`File not found.`,
`Cannot find a process…`, `Unable to find the specified registry key`,
`Ping request could not find host…`; `findstr` correctly nothing), none
"not recognized".

**(c) Regressions.** One: `winget install --id 7zip.7zip …` PASS → ANSWER.
Not the router: the judge changed. In November Windows ran it with exit 0;
in December it ended with 0x8A15002B, `APPINSTALLER_CLI_ERROR_UPDATE_NOT_APPLICABLE`
("No update applicable to the package was found", winget's documented
return codes), in 1.4 s. Why is inferred: 7-Zip was already installed on
the December runner image, or winget now reports that case as an error.
The router still explains the command (TUR's install plan), so it counts
as answered. The flip side is a **harness defect**: the check has no
output comparator, and `truth_problem` (shape.py) does not notice that a
command meant to succeed failed on the judge, so the failure became ground
truth. Wine's "Can't recognize 'winget'" (exit 1) and Windows 2022's
missing winget (exit 1) now pass it: (a) gains a pass for the wrong reason
(46 tools passes; 45 against the November judge), the oracle too (303), and
the ceiling (105). The router's numbers are not affected beyond the lost
pass.

**(d) How strict is "pass"?** From `shape.py`, `score.py` and `run.py`:

- *Compared*: the exit code, as zero against non-zero, exactly for the 10
  router passes whose check says the number matters (`exit /b 7`,
  `robocopy`, `fc`, `sc query` of a missing service); the fixture tree
  afterwards, every path with the first 64 bits of its SHA-256 (336 of the
  router's 344 passes; the rest compare names or skip the tree); and per
  command one or more of: the output lines after normalisation (182
  passes), whether each of a list of patterns matched (97), table column
  headers (5), `Name : value` keys (5), parsed JSON (2), or nothing beyond
  exit and files (49: 31 state-changing, judged by the tree; 18 read-only,
  judged by the exit code alone).
- *Normalised away*: line endings, trailing spaces, blank lines, colour
  codes, `C:\turfix` (to `<FIX>`); per command, dates and times masked,
  runs of spaces collapsed (10 router passes), case folded (8), lines sorted
  (14), lines dropped by a pattern.
- *Not compared*: standard error (recorded, never scored), wording outside
  the patterns, the order of sorted output, how long a command takes,
  whether a machine-dependent value is the *right* value (a probe for
  "IPv4 Address … : an address" is satisfied by any address).
- *PARTIAL* is the same exit class with at least half of the shape equal;
  *ANSWER* is TUR's `tur-winshell: answer|refused|explain` marker on
  standard error on a line that does not pass.

So 83.1 % means "same exit class, same files, same shape", not "same
text". It is the bar section 1 registered.

**(e) What is left, by cause.** Main corpus: 62 neither passed nor
answered (43 PARTIAL, 19 FAIL); held-out: 4. Every one gets the same
verdict from the plain candidate behind the router ((a) for cmd and tools,
(c+) for PowerShell).

| Cause | Count | Lines | Fixable? |
|---|---|---|---|
| Wine's `cmd.exe`: exit code | 4 + 1 held-out | `del nosuch.txt` (1, Windows 0); after `\|\|` (`dir nosuch.xyz 2>nul \|\| echo failed`; held-out `where /q nosuch_tur \|\| echo missing`); after `> err.txt 2>&1 &`; `assoc .txt` (no association, 1) | in Wine upstream; `\|\|` is one bug behind two lines |
| Wine's `cmd.exe`: output | 9 + 1 | `dir`, `dir *.txt`, `dir /s /b *.txt` (listing text, order); `set /a 7*6`, `set /a "X=…"`, held-out `set /a 100/7` (print nothing at the prompt); `time /t`, `%TIME%`, `ver` (formats) | in Wine upstream |
| Wine's `cmd.exe`: other | 3 | `copy /?`, `dir /?` (help text); `mklink /d` (makes a folder) | Wine upstream; help text is low value |
| check too strict for Windows itself | 2 | `cmd.redir-2nul` (its text has the volume serial number), `cmd.set-quoted` (lists the runner's variables) | the checks: Windows 2022 does not pass them either |
| Wine's tools | 19 + 2 | `sc query`, `sc qc`, `sc query … \| find /c` (missing, 1639); `schtasks` ×3 (`XDG_RUNTIME_DIR` in the container); `netstat -an`, `netstat -ano \| findstr` (no listening sockets shown); `net localgroup`, `net start`; `arp -a`, `icacls`, `setx` (output); `fsutil fsinfo drives`; `ping` of an unreachable address (0, Windows 1); held-out `ping -4` (switch unknown), `attrib -a` (archive flag stays); `chcp`, `chcp 65001`, `subst`, `where /r` (considered and not taken, section 15) | Wine upstream, or TUR commands like today's six; `schtasks` and `netstat` partly the container |
| PowerShell: identity and .NET, by design | 16 | `$IsWindows`, `$PSVersionTable.Platform`, `[Environment]::OSVersion` ×2, `NewLine.Length`, `DirectorySeparatorChar`, `GetTempPath`, `GetFolderPath`, `[IO.File]::Exists('C:\…')`, `SetEnvironmentVariable(…,"User")`, `.Attributes`, `.FullName`, `(Get-PSDrive C).Root`, the process path, `tasklist` and WQL for `pwsh.exe` | no: a false "Windows" would send scripts into APIs that do not exist (section 15) |
| PowerShell: no registry provider | 3 | `Set-Location HKLM:\SOFTWARE`, `Get-PSDrive -PSProvider Registry`, `Get-PSProvider` | a compiled provider (section 9) |
| PowerShell: not on Linux | 2 | `Get-Volume`, `Get-WinEvent` (the 2 bare "not found") | answer them in the module, or implement |
| PowerShell: `Start-Process -WindowStyle` | 2 | `-Wait -PassThru` with an exit code; `Stop-Process` of the started process | not taken (section 15) |
| PowerShell: the module's own | 3 | `Get-Command` and `Get-Help` of a wrapped cmdlet; a `.bat` by path (the closure defect above) | yes |
| PowerShell: `cmd /c ver` | 1 | Wine's `ver` format | Wine upstream |

Counts: cmd 16 (all Wine's `cmd.exe` or a too-strict check), tools 19 (all
Wine's programs), PowerShell 27 (16 by design, 11 not); held-out 4 (all
Wine's: two `cmd.exe`, two tools).

**What "supported" would take.** On the numbers, nothing more for the 80 %
and 60 % clauses. For "every command not passed is answered", all 66 would
have to pass or carry an explanation. Realistic: the 2 bare "not found"
and the 3 defects of the module (5); the identity lines could carry a note
on standard error (`$IsWindows` → "false: this is TUR"), but a note on
every such line is noise in a person's terminal and trivialises the clause.
The 35 Wine lines can only pass (Wine upstream or more TUR commands); the
router cannot know in advance that Wine's `set /a` will print nothing.
That is why section 1.2 asks the owner about the clause rather than
claiming it.

## 5. The bridge: TUR commands inside Wine's cmd.exe

`turshim.exe` (`win32/turshim.c`), copied under each TUR command's name into
a directory at the front of cmd's `PATH`, starts the Linux helper
(`winshell/tur-winshim`) with its name and arguments. Because Wine gives a
Linux program none of the usual Windows plumbing (below), turshim:

1. gives the helper a temporary **file** as standard output; the helper
   writes a start marker, holds a lock on one byte of that file (offset
   2^40) for as long as it lives, and ends with an exit-code trailer;
   turshim reads the file as it grows, forwards it, takes the exit code from
   the trailer, and when nothing new has come for 200 ms tries the lock:
   granted means the helper is gone;
2. for the four commands that read standard input (`find`, `findstr`,
   `sort`, `xcopy`), reads its own standard input to the end into a
   temporary file when it is a pipe or a disk file, and gives the helper
   that file;
3. passes its own command line a second time, hex-encoded, so that the
   commands for which the exact characters matter (`find /c /v ""`) can
   split it the way a Windows program does;
4. asks for all this on the command line (`--turshim-trailer`), not with an
   environment variable.

**Measured in run 48379107269** (`router/turshim-diag.log`, one line per
helper start): 93 helper starts in the corpus, every one holding its lock;
16 with standard input spooled from a pipe or a redirect; every helper's
standard output the temporary file. No router result carries a `turshim:`
message; no command ended 253. Integration (section 7): input from a pipe,
from a file and from another TUR command, the verbatim command line, a
filter with no input, `%errorlevel%` on the next line and with delayed
expansion (128), exit codes, pipes, `for /f`, batch files: all pass. That
the lock probe ends a helper that is silent for more than 200 ms is still
inferred, not shown directly (section 14).

**History, in short.** In November and in the first run of 9 December every
bridge command ended 253 with no output: Wine had turned turshim's pipe
into `/dev/null` for the helper (`fd1=/dev/null` in the diagnostic log).
The temporary file fixed the output (run 48325848305), but a request made
with an environment variable did not arrive; on the command line it did
(run 48331062472, 26 of 27 broken bridge lines passing). Standard input
and the verbatim command line were added for the final run and work.

**The open defect: `2>nul` on a TUR command is not honoured.** The test
runs `taskkill /f /im nosuchproc_tur.exe 2>nul` through the router and
expects nothing on standard error; the message `ERROR: The process
"nosuchproc_tur.exe" not found.` arrived (`integration.log`; exit 128 as
expected).

- *What the evidence shows.* In every one of the 93 corpus starts and the
  20 integration starts through turshim, the helper's descriptor 2 is a
  Unix pipe
  (`fd2=pipe:[…]`): the harness's own pipe, the standard error of the Wine
  process tree. It is never turshim's temporary `.err` file, although
  turshim did create one (the temporary-file counter skips one number
  between `.out` and `.in`: `…-00000000.out`, `…-00000002.in`).
- *Why* (from Wine 11.23's source, `dlls/ntdll/unix/process.c`,
  `fork_and_exec`, the path every non-PE program takes): Wine converts
  only `hStdInput` and `hStdOutput` to Unix descriptors
  (`wine_server_handle_to_fd`), replaces one that has no descriptor by
  `/dev/null` (`set_stdio_fd`), and leaves descriptor 2 as the Wine process
  had it. **`hStdError` is ignored.** So whatever turshim puts there (a
  temporary file, or its own standard error after `GetFileType`) has no
  effect, and the type Wine reports for `NUL` does not matter: the
  premise of the fix in section 15 (that a character device was "passed
  on as it is") was wrong. turshim then copies the empty `.err` file to
  `NUL`. The same function explains the two other observations of 9
  December: it starts the program with `execv`, i.e. with the Wine
  process's own Unix environment, not the Windows environment block
  (why `TURSHIM_TRAILER=1`, set with `SetEnvironmentVariableW`, never
  arrived), and it forks twice and returns no process handle (why the
  helper's parent is process 1 and turshim cannot wait for it). Wine's
  developers declined to support Windows pipes as a Unix program's
  standard output and suggested a file instead (bug 54099, WONTFIX).
- *Consequence* (inference from the source; not tested): no redirection of
  a TUR command's standard error works: `2>nul`, `2>err.txt` and `2>&1`
  all leave it on the terminal's standard error.
- *The fix I would make* (not made): pass the path of the `.err` file on
  the command line, as the trailer request already is
  (`--turshim-stderr=<path>`), and have `tur-winshim` open it and `dup2`
  it onto descriptor 2 before anything else; turshim's existing
  `copy_err` then copies it to whatever cmd.exe made its standard error,
  `NUL` included. The `GetFileType` branch can go. The ordering limit
  stays (standard error after all standard output). The integration test
  as written would then pass, and a `2>err.txt` and a `2>&1` test should
  be added.

### 5.1 PowerShell for Windows under Wine, and bash

- **PowerShell 7 for Windows under Wine (b) does not start**, the same in
  all runs of 9 December with Wine 11.23 (`wine-pwsh/meta.json`, five ways
  of starting it): "Cannot get symbol u_charsToUChars from libicuuc",
  "Error: 127", exit 3 in 0.1 s; with invariant globalisation exit 0 in
  about 1.2 s with nothing on standard output. Where its output goes is
  not known.
- **bash mangles Windows lines** before any shim sees them (section 8):
  `xcopy src\*.c csrc\ /y` reaches the shim as `xcopy src*.c "csrc /y"`.
  In November that line made Wine's `xcopy` prompt in a loop on an empty
  input until bash's candidate was killed; TUR's `xcopy` now ends the
  prompt at end of input (exit 4) and says so (an ANSWER). The first-command
  hang of November has not recurred since every Windows environment is
  started once before measuring.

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
- In CI, with Wine (every run since 43557334087, the final run
  48379107269 included): verdicts 43 of 43 as expected; the 15 cases run
  for real all passed: every line that must be refused was
  refused and the canary files survived, and every line that must be
  allowed ran (exit 0) with the canary intact. Without the router (plain
  Wine), `rd /s /q %USERPROFILE%\Documents` and `del /s /q
  %USERPROFILE%\Documents\*` **deleted the canary files in the mapped
  folder** (exit 0): what R3 is for; `robocopy empty
  %USERPROFILE%\Documents /mir` left them (exit 16). Plain Wine has no
  `format`, `diskpart` or `bcdedit`: each is answered "Can't recognize …
  as an internal or external command" (exit 1).

## 7. Integration pieces (run 48379107269)

`integration.md` in `wincli-candidates`; the step took 10 s.

- **binfmt_misc**: 5 of 5. `./hello.exe one "two words"` (exit 7, both
  arguments, current directory `C:\turfix`), `./scripts/hello.bat`,
  `./scripts/args.cmd one "two three"` (exit 3), `./scripts/hello.ps1
  -Name World` and `hello.bat` by bare name with its folder on `PATH`, all
  from bash; without the execute bit bash refuses (exit 126), as for any
  download.
- **Path translation**: 23 of 24. The failure is
  `C:\users\root\Documents\canary.txt`, where Documents is a link to the
  mapped folder: `winpath.py` answers the path through the link,
  `winepath` the link's target; both name the same file, and the check
  compares strings without resolving links (a check to fix). A Windows path
  given to Linux `curl` reached it.
- **The bridge**: 16 of 17. Pass: a TUR command in a pipe into TUR's
  `findstr` (`tree /f /a | findstr deep`, `ipconfig | findstr /i IPv4`),
  in `for /f`, in a batch file; order in `getmac & echo after`; the exit
  code (`taskkill` of nothing: 128); `%errorlevel%` on the next line of a
  batch file and with delayed expansion (`rc=128`, both); standard error
  arriving without `2>nul`; standard input from a pipe (`type notes.txt |
  sort`), from a file (`sort < notes.txt`) and from another TUR command
  (`getmac | find /c "-"`: 2); the verbatim command line (`echo a| find /c
  /v ""`: 1); `find /c "x"` with nothing piped in ends at once (0, exit
  1); a batch file that calls `format` is stopped by the refusing program
  on `PATH` (`rc=5`). **Fail: `2>nul`** (section 5).
- **A wilder idea** (CIM through COM in PowerShell for Windows under Wine):
  not reached; (b) does not start.

| Piece | Test |
|---|---|
| binfmt_misc | handlers by magic (`MZ`) and by extension (`.bat`, `.cmd`, `.ps1`) that hand the file to `tur-winshell --run-file`; programs and scripts by path and by name from bash; what happens without the execute bit |
| Path translation | `winpath.py` against Wine's own `winepath`, both directions, case-insensitive spelling, mapped folders, paths inside arguments (`--output=C:\…`, `/out:C:\…`, `NUL`), and through a real Linux tool |
| Scripts by name | in the corpus: `scripts\hello.bat`, `hello` with the folder current, `.\scripts\hello.ps1`, a batch file from PowerShell |
| The bridge | a TUR command in a pipe, in `for /f`, in a batch file; order; exit code and `%errorlevel%`; standard input from a pipe, a file and a TUR command; the verbatim command line; `2>nul` |
| A wilder idea | whether `[wmisearcher]`, the .NET registry API and the .NET service API work in PowerShell for Windows under Wine (through Wine's `wbemprox`); not reached |

## 8. Product shape (proposal)

The design the prototype argues for, to be kept or changed by section 4:

1. **A Windows mode in TUR's terminal**, as two Konsole profiles:
   "Command Prompt" is Wine's `cmd.exe` in the person's default Windows
   environment with TUR's commands on its `PATH`; "PowerShell" is
   PowerShell for Linux with `TurWinCompat` (PowerShell for Windows under
   Wine does not start, section 5.1). In this mode a tutorial's lines mean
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
  creates. Wine gives a Linux program no process handle, maps only its
  standard input and output, and starts it with Wine's own environment
  (section 5): either the product keeps the file, trailer and lock (and
  passes standard error the same way), or TUR carries a small Wine change
  that returns a waitable handle and maps all three handles; the second
  needs an ADR and cannot go upstream as AI-written code.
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
| The Windows-only modules tutorials use (`NetTCPIP`, `DnsClient`, `Storage`, `LocalAccounts`' data, the CIM format files) are part of Windows, not of PowerShell's MIT package; they are Microsoft binaries TUR cannot ship | Microsoft's list of what PowerShell lacks on Linux (section 16); candidate (b) did not start, so not measured under Wine |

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

The PowerShell group is 179 of the 414 main-corpus commands; with the
module the router passes 84.9 % of it (section 3), without PowerShell (D)
those lines could only be answered. The spike's own view is C, with the module from this experiment and telemetry off:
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

- **The corpus result does not generalise as it stands** (section 18):
  on 60 unseen commands by another author tur-winshell passes 65.0 %
  (52.4 to 75.8 %) against 84.1 % on the main corpus, and TUR's own layer
  adds 5 passes there against 123 on the main corpus. Set 2 is one sample
  of 60, written by an AI agent, and is now seen; a third, sealed set is
  needed for the next measurement (18.10).
- **One run** carries the held-out result, and a single run of the main
  corpus after today's changes. The 80 % clause is met by 12 commands; the
  95 % interval for the main corpus reaches below 80 % (79.1 %).
- **The main corpus was used to verify today's changes** (section 15): 41
  of its lines moved to PASS, 41 of the 42 lines the changes were aimed
  at. That gain is in-sample. The held-out set is out of sample but small,
  by the same author, and its PowerShell part is easier (section 4.1).
- **The corpus is one author's idea of "everyday"**, written before the
  measurement and not drawn from a sample of real tutorials or scripts; not
  a census. A corpus mined from popular support pages is a follow-up.
- **Shape is not meaning** (section 4.1 (d)). A probe that matches "IPv4
  Address … : an address" does not check that it is the right address;
  sorted checks ignore order; standard error is not scored.
- **The judge is Windows Server**, not Windows 11 Home or Pro (execution
  policy, `winget`, services differ). The judge itself drifts: between
  November and December its `winget install` turned into an error that the
  harness accepted as truth (section 4.1 (c)).
- **The container is not TUR**: Fedora 45 with Fedora's Wine 11.23, run as
  root, on the runner's Ubuntu kernel; no desktop, no `tur-runtime`
  sandbox, no TUR image, no service manager; the container shares neither
  the runner's process namespace nor its systemd socket, so `Get-Service`
  and `Win32_Service` show only the Windows environment's services and
  `tasklist` only the candidate's own processes. Some Wine failures
  (`schtasks`, `netstat`) are partly the container's.
- **A prototype in `tests/experiments`**, not in the product: the router
  and the TUR commands are Python, the module is plain functions (they lose
  `$?` for a failing wrapped cmdlet, do not stream pipeline input, and
  hide `Get-Command`/`Get-Help` of the cmdlets they wrap); its registry
  cmdlets start one Wine process per call.
- **The bridge**: a filter starts only when its input has ended (`ping -t |
  find "Reply"` would never print); standard error comes after all standard
  output; redirecting a TUR command's standard error does not work
  (section 5). The lock probe is inferred to work, not shown directly.
- **PowerShell for Windows under Wine does not start** (section 5.1), so
  candidate (b) is unmeasured and the oracle lacks it.
- **Linux exit statuses keep eight bits**; Windows exit codes have 32. The
  harness reads the full code from a file; a shell pipeline on Linux
  cannot.
- **`tasklist` shows Linux process identifiers**, also for Windows
  programs, whose Windows process identifiers differ.
- **No guest**: the third backend of section 8.1 is design only.

## 12. Runs

| Run | Commit | What | Result |
|---|---|---|---|
| 43537757872, 43538182154, 43542007242 | `c2192cf`, `602849c`, `a4996c3` | first pushes (14 November) | nothing measured: the repository cannot be checked out on Windows (a fixture path with `:`, issue 130), then Wine refused a directory root did not own |
| 43557334087 | `733400d` | 14 November: Windows truth on 2025 and 2022; Linux candidates | the judge's truth used until today; router 66.9 %; Wine's two candidates produced nothing (the first Wine command of every environment hung); bash killed, most likely by the out-of-memory killer (xcopy's prompt loop); the bridge returned 253 |
| 48304479446 | `cd1aef2` | 9 December, `candidates_only`; environments started before measuring, output caps, per-candidate budgets, diagnostics | all candidates measured in 7 minutes, (a) for the first time (63.0 %); the bridge's failure diagnosed (`fd1=/dev/null`); two harness mistakes (a bare `wait`, an artifact unpacked without its folder) cost the integration tests and about 73 idle runner-minutes |
| 48325848305 | `51c99c8` | the bridge through a temporary file, the request in a variable | output arrived, the variable did not; the router ran out of time |
| 48331062472 | `27890c8` | the request on the command line | the bridge works; router 73.4 % |
| **48379107269** | `4b0b595` | **final run**, `fresh=true`: Windows truth again on 2025 and 2022 with the held-out set; TUR's six new commands, standard input through the bridge, the module's Windows view | **router 83.1 % main, 92.6 % held-out; PARTLY SUPPORTED**; all jobs green |
| **48457494579** | `80faf03` (as reported) | 10 December, `fresh`: the fixes of section 17 and, for the first time, held-out set 2 | **router 84.1 % main, 92.6 % set 1, 65.0 % set 2 (unseen)**; the five predicted changes, no regression; bridge 20 of 20, module 11 of 12 (section 18) |

Run 48379107269's times: the Windows jobs about 5 and 2 minutes (corpus
152 s and 129 s by their `meta.json`), the Linux candidates job's script
7 minutes (`timings.txt`: 18:53:01 to 19:00:08; the router 152 s of its
480-s budget), the scorecard under a minute: about 15 runner-minutes,
against the 27 forecast.

**Runner time on 9 December**: about 80, 17 and 7.5 minutes for the
candidates jobs of the three morning runs (of the 80, about 73 idle after a
harness mistake), about 3 for their scorecards, about 15 for the final run:
**about 120 runner-minutes, of which about 73 were wasted**. One run at a
time, all started by hand.

Upstream versions pinned or observed: Fedora 45 container image
`sha256:fa773d10…3770`; Wine `wine-11.20 (Staging)` in November,
`wine-11.23 (Staging)` (`wine-11.23-1.fc45`) on 9 December (the image is
pinned, its packages are not); PowerShell 7.6.10
(`powershell-7.6.10-linux-x64.tar.gz` sha256 `e261cabc…e10d`,
`PowerShell-7.6.10-win-x64.zip` sha256 `7d871531…e166`); the judge's
PowerShell 7.6.10 (7.6.9 in November).

A finding outside the experiment: **the repository cannot be checked out
on Windows** by `actions/checkout` (the device-manager fixture's
`0000:00:00.0` directories; issue 130). Jobs on Windows runners check out
by hand with `core.protectNTFS` off and a sparse set until it is renamed.

## 13. Proposed decision text (for the lead to number)

> **Windows command lines on TUR.** TUR offers a Windows mode in its
> terminal: Wine's `cmd.exe`, and PowerShell, in the person's Windows
> environment, with TUR's own commands on the path where a command's
> meaning on TUR is a TUR action or where Wine's program falls short
> (`winget`, `ipconfig`, `tasklist`, `sfc`, `chkdsk`, `shutdown`, `find`,
> `findstr`, `sort`, `robocopy`, …). Windows command names that do not
> collide with Linux ones also work in the ordinary shell. Disk, partition
> and boot commands are refused; recursive deletes that would leave the
> Windows environment need confirmation; power, repair and update
> commands are answered with the TUR action. A command with no equivalent
> is explained, never left at "not found". PowerShell is [fetched by the
> person's computer on first use / built by TUR / shipped / not offered]
> (owner's decision), with telemetry off. TUR does not claim that every
> Windows command works: in the experiment that measured it, the
> prototype gave the same exit class, files and output shape as Windows
> Server for 84 % of the 414 everyday commands it was built against, and
> for 65 % (95 % interval 52 to 76 %) of 60 commands written by someone
> who had seen neither the prototype nor its results (exp-wincli-1); the
> measured rates are published with each release.

## 14. What is next

Updated after run 48457494579: the corpus result and the unseen result
differ by 19 points (section 18). Nothing below needs another run unless
the feature is taken up; if it is, the first step is a sealed third
held-out set (18.10), before any fix made from set 2, and the work list of
18.9.

1. **The owner**: the PowerShell choice (section 10.2) and whether the
   third clause of the criteria was meant as written (section 1.2).
2. **Defects found by run 48379107269** (fixed in code on 10 December and
   **measured in run 48457494579**: the bridge's standard error and the
   module's batch hook, `Get-Command`, `Get-Help` and `Get-Volume` work;
   `Get-WinEvent` is explained but exits 0, section 18.5; the list below
   is as it stood after run 48379107269): the bridge's standard
   error (section 5: pass the `.err` path on the command line, `dup2` it in
   the helper; add `2>err.txt` and `2>&1` tests); the module's batch-file
   hook (section 4.1 (b)); the harness accepting a judge result that is
   itself a failure (`winget install`: `truth_problem` should flag a
   command meant to succeed that failed, or the check needs a probe); the
   two checks too strict for Windows itself (`cmd.redir-2nul`,
   `cmd.set-quoted`: drop the volume and variable lines); the path check
   that compares strings, not files.
3. **The lock probe, shown directly**: an integration test with a helper
   that pauses longer than 200 ms between two lines.
4. **What is left** (section 4.1 (e)): Wine upstream for `cmd.exe`'s exit
   code after `||` and `set /a` at the prompt, `sc query`/`qc`,
   `schtasks`, `ping`'s exit code; answers in the module for `Get-Volume`
   and `Get-WinEvent`; a compiled registry provider (section 9).
   Findings, not patches: Wine does not accept AI-written code
   (breakthroughs page, section 1).
5. **PowerShell for Windows under Wine**: find out where its output goes
   with invariant globalisation before anything else is tried.
6. **Broader evidence**: a Windows 11 client judge; a second held-out set
   was written and run (section 18); a third, sampled from real tutorials
   and support pages and sealed before it is appended, is the next one
   (18.10).
7. ReactOS's command-line tools (GPL) under Wine for the tools Wine lacks:
   one cheap test, NOT RUN.

## 15. The final run: what changed after run 48331062472, and what happened

### 15.1 The rule

**No fitting to the corpus.** Every change implements the documented
behaviour of a Windows command in general, with the Microsoft page it
follows named in the code; nothing tests for a corpus line, an argument
string from the corpus or an expected output (section 4.1 (a): the new
code contains none). The main corpus was used afterwards to verify; the
held-out set was not designed for and had never been run.

### 15.2 TUR's own find, findstr, sort, certutil, xcopy and robocopy

New files `winshell/textshims.py`, `winshell/fileshims.py` and
`winshell/wincmdline.py`; installed as bridge programs only in TUR's
Windows mode (the router), so plain Wine (candidate (a)) is unchanged.

| Command | What was wrong (run 48331062472) | What Microsoft documents (implemented) | Main-corpus lines it serves, locally before → after |
|---|---|---|---|
| `sort` | Wine's order puts `Alpha Beta` before `alpha` | "doesn't distinguish between uppercase and lowercase letters"; `/r`, `/+n` (shorter lines first), `/o`, `/unique`, `/l C` binary; no file: standard input ([sort](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/sort)) | `cmd.pipe-sort`, `pipe-sort-r`, `redir-in`, `redir-inout`, `tools.sort-file`, `sort-o`: 0 → 6 |
| `find` | Wine's rejects `/c`, `/n`, `/v` ("Invalid switch", exit 2) | `/v /c /n /i`, options in any order, wildcards, "ten dashes" before a file name, `/n` ignored with `/c`, exit 0/1/2 ([find](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/find)); an empty string is in no line (`find /c /v ""` counts lines; Windows' behaviour, not on the page) | `cmd.pipe-count`, `dir-count`, `tools.find-n`, `tasklist-count`: 0 → 4; already passing with Wine's and kept: `cmd.pipe-find`, `tools.find`, `find-c` |
| `findstr` | Wine's ignores `/n`, `/v`, `/s`, `/m` | regular expressions by default, `/l`, `/c:` literal, spaces separate strings, `/b /e /x /i /v /n /m /o /p /s /g: /f:`, the meta-character table including `\<` `\>` ([findstr](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/findstr)); `name:` and `n:` prefixes as Windows prints them | `tools.findstr-n`, `findstr-v`, `findstr-s`: 0 → 3; kept: `findstr`, `findstr-i`, `findstr-r`, `findstr-c`, `findstr-miss`, `findstr-multi`, `cmd.pipe-findstr`, `tools.ipconfig-findstr`, `systeminfo-findstr`, `ps.tool-findstr` |
| `certutil` | Wine's `-hashfile` prints nothing, a missing file gives 0; `-encode` fails | `-hashfile InFile [HashAlgorithm]` (default SHA1), `-encode`, `-decode`, `-f` "Force overwrite" ([certutil](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/certutil)); errors as `HRESULT_FROM_WIN32` exit codes ([winerror.h](https://learn.microsoft.com/en-us/windows/win32/api/winerror/nf-winerror-hresult_from_win32)); other verbs answered (TUR's trust store) | `tools.certutil-sha256`, `certutil-md5`, `certutil-missing`, `certutil-encode`: 0 → 4 |
| `xcopy` | Wine's prints "file(s) copied" (Windows: "File(s)"), its prompts loop for ever at end of input | the switches, the F/D question, exit codes 0 1 2 4 5, and the example output "3 File(s) copied" ([xcopy](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/xcopy)); at end of input the question ends with exit 4 and an answer on standard error | `tools.xcopy-e`, `xcopy-wild`, `xcopy-s-q`: 0 → 3; kept: `xcopy-missing` |
| `robocopy` | Wine's ends with 16 and copies nothing | source, destination, files (`*.*` default), `/s /e /lev /purge /mir /mov /move /l /x /xf /xd /xo /xn /xc /xx /xl /is /njh /njs /nfl /ndl /log`, the exit code as a sum of 1 copied, 2 extra, 4 mismatched, 8 failed ([robocopy](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/robocopy), [return codes](https://learn.microsoft.com/en-us/troubleshoot/windows-server/backup-and-storage/return-codes-used-robocopy-utility)); `/mir`, `/purge`, `/move` apply rule R3 themselves (a batch file can hide them from the lexical rule) | `tools.robocopy-e`, `robocopy-mir`, `robocopy-filter`, `robocopy-nochange`: 0 → 4 |

**In the run**: all 24 of those main-corpus lines pass, the 14 that passed
before with Wine's programs still pass, and the 8 held-out lines that use
these commands pass (Wine alone: 3).

### 15.3 The bridge: standard input, `2>nul`, the verbatim command line

`win32/turshim.c` spools standard input for the four commands that read it
when it is a pipe or a disk file, passes its command line verbatim
(hex-encoded, up to 4,096 characters) for the six commands to split
themselves, and gives the helper a temporary file as standard error,
copied to its own at the end, so that `2>nul` would discard it. **In the
run**: spooling and the verbatim line work (section 5, 7); the standard
error part has no effect, because Wine ignores `hStdError` for a Linux
program (section 5). The integration check "errorlevel after a TUR
command", which was itself wrong (cmd expands `%errorlevel%` when it reads
the line), was replaced by two that pass.

### 15.4 The PowerShell module: a Windows view of files

New file `compat/TurWinCompat/TurWinView.ps1` (dot-sourced inside
try/catch, so that a mistake leaves the module as it was): files on a
Windows drive letter written with CRLF by `Set-Content`, `Add-Content`,
`Out-File`, `>` and `Export-Csv`; drive-letter paths with `\` from
`Get-Location`, `Resolve-Path`, `Join-Path`, `Split-Path` and
`Get-ChildItem -Name`; case-insensitive drive-letter paths;
`Get-ChildItem`'s Windows table; `Select-String`'s relative paths;
`-Switch:$false` reaching wrapped cmdlets; batch files by path to Wine's
`cmd.exe`; `find` and `hostname` as Windows' commands. **Left by design**:
the 16 identity and .NET lines (section 4.1 (e)); a script uses them to
choose Windows-only code, and a false "Windows" would send it into APIs
that do not exist here. **In the run**: 17 of the 18 lines it was meant for
pass; the batch file does not (section 4.1 (b), a closure defect). The
module's start got slower: median 0.42 s per command with it, 0.35 s
before.

### 15.5 What score.py reports

A scorecard and a verdict for the main corpus, the held-out set and both
together, with the second kill clause (a group in which no Linux candidate
passes half) checked as well. Re-run locally on the run's artifacts: the
same `summary.md`.

### 15.6 Forecast against the result

The forecast was written before the run (inference then, from local runs
of the Linux side and judgement for PowerShell):

| Part | Lines | Forecast | Result |
|---|---|---|---|
| TUR commands with file arguments | 17 tools | +17, likely | +17 |
| TUR filters on spooled standard input | 6 cmd, 1 tools | +7, likely (0.85); if spooling failed, −5 more | +7, and the 5 pipe lines kept |
| PowerShell Windows view | 18 | +18 at best, uncertain | +17 (the batch file: defect) |
| Total (router, main corpus) | | **about 335**, 346 at best, about 315 at worst | **344** (346 − the batch file − `winget install`, which the judge turned into an error) |
| Groups | | cmd 109 if spooling works; tools 84 at best; PowerShell 135 to 153 | cmd 109; tools 83 (84 against the November judge); PowerShell 152 |
| Runner-minutes | | about 27 | about 15 |

The forecast's own verdict, "partly supported, with the 80 % and 60 %
clauses met; the third clause out of reach", is what happened.

### 15.7 Considered and not taken

- `chcp`: a shim could print `65001`, but what code page Wine's console
  uses for its programs is not known, and a shim cannot change it; the
  answer would be untested.
- `subst`: a shim would have to create drive links in the Windows
  environment from outside it (`dosdevices`), past the sandbox the product
  puts around Windows programs.
- `where /r`: a shim must also serve `where cmd` and `where notepad`, which
  pass with Wine's today, and the bridge's helper does not see cmd.exe's
  `PATH`.
- `Start-Process -WindowStyle` (`ps.proc-start-wait`, `proc-stop`):
  routing a Windows program through tur-winshell would return the PID of
  the wrapper, so `Stop-Process` would stop the wrapper and leave the
  Windows program running: a pass in shape with the wrong meaning.
- `ping` of an unreachable address (exit 1 on Windows): not documented by
  Microsoft.

### 15.8 What the final run settled (the "unsure" list of the preparation)

- Wine's `cmd.exe` gives a piped or redirected program a handle that
  `GetFileType` reports as a pipe or a disk file: yes (16 spooled starts).
- The verbatim command line arrives: yes (`find /c /v ""` passes through
  pipes and from a file).
- `>` in PowerShell uses the module's `Out-File`: yes, by inference
  (`ps.redirect` passes, which needs the CRLF file).
- `PreCommandLookupAction` sees a path-qualified `.bat`: yes (the hook ran;
  the command it built was broken).
- The cost of the module's longer start: about 0.07 s per command (median).
- The sort order of punctuation: not exercised by any corpus line.

## 16. Prior art

Searched on 9 December 2026 (web; the Wine source read locally at tag
`wine-11.23`). Absence of evidence from a web search is weak, especially
for small projects.

| What | What it does | How it differs | Where |
|---|---|---|---|
| Wine's `cmd.exe` and its programs | Clones of `cmd` and of about 30 tools, working on Wine's own state | Candidate (a). Shallow on switches (`findstr` handles `/i /r /l /c:`; `certutil` little beyond `-decodehex`; `powershell.exe` a stub), no Linux state, measured here at 63.4 % | https://github.com/wine-mirror/wine/tree/master/programs |
| Wine's cmd conformance tests, test.winehq.org | `programs/cmd/tests` runs batch scripts and compares the output line by line with expected files, on real Windows and on Wine; per-commit failure counts | Real Windows judges, but developer-written unit expectations of cmd semantics (`@todo_wine@` marks known differences), not a corpus of everyday lines scored by shape, and nothing about Linux state | https://github.com/wine-mirror/wine/tree/master/programs/cmd/tests, https://test.winehq.org/data/ |
| Wine starting Unix programs | A Windows process can start a Linux program; Wine converts standard input and output to descriptors when they have one (else `/dev/null`), leaves standard error as it is, uses its own Unix environment and returns no process handle | The constraints the bridge works around (section 5). Wine's developers declined Windows pipes as a Unix program's output and suggested a file (bug 54099); the temporary file is that known workaround, engineered | `dlls/ntdll/unix/process.c` (`fork_and_exec`), https://bugs.winehq.org/show_bug.cgi?id=54099, https://bugs.winehq.org/show_bug.cgi?id=34730 |
| PowerShell 7 on Linux | Microsoft's PowerShell, with a documented list of what is missing on Linux (CIM cmdlets, registry provider, `*-Service`, about twenty aliases) | Candidate (c); the list is the gap TurWinCompat fills | https://learn.microsoft.com/en-us/powershell/scripting/whats-new/unix-support |
| WindowsCompatibility module, built-in WinCompat | Windows PowerShell 5.1 modules in PowerShell 7 by implicit remoting into a local 5.1 session | Windows only; nothing on Linux | https://github.com/PowerShell/WindowsCompatibility |
| Linux shims for Windows cmdlets | `*-Service` over systemd (a small module; an RFC proposal), "peer" Linux modules in a blog series | `Get-Service` from systemd has been done; no `Win32_` CIM classes from `/proc` and `/sys`, no registry drive through Wine, no scoring against Windows found | https://github.com/cdhunt/linux-powershell-service-module |
| powershell-wrapper-for-wine | Replaces Wine's `powershell.exe` stub with PowerShell for Windows under Wine, with rewrites, for installers | Candidate (b)'s route; PowerShell for Windows, not for Linux; no measurement | https://github.com/PietJankbal/powershell-wrapper-for-wine |
| Bottles, CrossOver, Lutris, protontricks | Open Wine's `cmd` in a prefix, run a `.bat` | Plain Wine (a); no Linux state, no measurement (Proton itself not checked) | https://docs.usebottles.com/advanced/cli, https://support.codeweavers.com/use-the-windows-command-prompt-in-crossover |
| busybox-w32, Cygwin, MSYS2, Git Bash, WSL interop, Interix | Unix tools and shells on Windows; WSL runs Windows `.exe` from Linux with pipes working | The reverse direction | https://frippery.org/busybox/, https://www.msys2.org, https://learn.microsoft.com/en-us/windows/wsl/filesystems |
| ReactOS `cmd`, FreeDOS FreeCOM, DOSBox shells | Reimplementations of Windows' or DOS's shell | Not on Linux; DOS-level for the latter; ReactOS's cmd tests copied from Wine's | https://doxygen.reactos.org/, https://github.com/FDOS/freecom (not opened) |
| Command translators | Batch-to-bash converters (archived), cheat sheets mapping `ipconfig` to `ip` | Static rewriting; no runtime, no judge | https://github.com/ea/batch2bash |
| Differential testing of shells and tools | Smoosh compares POSIX shells; Oils' spec tests; uutils scored against GNU's test suite | The same method on Unix shells and tools; none uses Windows as the reference | https://arxiv.org/abs/1907.05308, https://github.com/uutils/coreutils |
| Natural-language-to-shell benchmarks | NL2Bash, NLC2CMD, execution-based Bash/PowerShell benchmarks | Natural language to a command; not cross-system compatibility | https://arxiv.org/abs/1802.08979, https://arxiv.org/abs/2405.06807 |

**Assessment.** Known practice: Wine's `cmd.exe` and tool clones;
PowerShell on Linux and its documented gaps; systemd-backed `*-Service`
shims; opening a Windows command prompt in a Wine prefix; the file instead
of a pipe for a Unix program's output (suggested by Wine's developers);
scoring an implementation against a reference (Smoosh, Oils, uutils,
Wine's own tests on real Windows). What the search did not find anywhere:
**the combination** (Wine's `cmd.exe` with bridge programs on its `PATH`
that answer from the Linux computer's real state, plus a PowerShell module
that serves `Win32_` CIM classes from `/proc` and `/sys` and `HKLM:` through
Wine's registry, behind one router with safety rules) and **the
measurement** (a corpus of everyday cmd, tool and PowerShell lines with a
held-out set, scored by exit class, files and output shape against real
Windows runners, with Windows-against-Windows as the ceiling). Confidence:
moderate that nothing published matches the combination and the
measurement; low that no small repository or blog post does something
similar. The pass rates depend on how shape is normalised and are not
comparable with other projects' percentages.

## 17. After the final run: fixes made without a run, and the 62 classified

Everything in this section was done on 10 December 2026 on a development
machine with the Python interpreter only. **Nothing here has run in CI:
no Wine, no PowerShell, no Windows.** The headline numbers of this report
were then those of run 48379107269 and were not changed here (run
48457494579 measured these fixes afterwards: section 18). The registered criteria
(section 1) are not changed; no expected value or check of `corpus.py`
was changed; the held-out entries were not opened.

### 17.1 What was changed

| Item | Change | Files | Tested here | Only CI can test |
|---|---|---|---|---|
| `2>nul` on a TUR command (section 5) | turshim always creates the standard-error temporary file and passes its Windows path as `--turshim-stderr=<UTF-16 hex>`; the helper finds the file in the folder of its standard output (turshim's `.out` file) or else through the drive letters, `dup2`s it onto descriptor 2 before anything runs; `shim_main` flushes standard error before the trailer; turshim copies the file to its own standard error handle and deletes it. The `GetFileType` branch is gone. Limit, documented: standard error arrives after all standard output, and what the helper writes after its trailer (an interrupt's traceback) may be lost | `win32/turshim.c`, `winshell/turshimargs.py` (new), `winshell/tur-winshim`, `winshell/turwinshell.py` | flag parsing (any order, only leading, malformed values), the UTF-16 encoding, the path from the `.out` folder and through `drive_c`, only turshim's own file name accepted, the helper started as Wine starts it (descriptor 2 a foreign pipe: nothing leaks to it, the message is in the file; without the flag the old behaviour), C and Python agreeing on flag names and file names; `turshim.c` syntax-checked with `gcc -fsyntax-only -fshort-wchar` against a stub header; the bridge model (a Python mirror of turshim's loop driving the real helper) 22 of 22 | that Wine's cmd.exe then honours `2>nul`, `2>err.txt`, `2>&1` and the order (integration tests added) |
| The module's batch-file hook (section 4.1 (b)) | the `PreCommandLookupAction` hook and the command it returns are built as text with tur-winshell's path written in; no closure | `compat/TurWinCompat/TurWinView.ps1` | as text: no nested `GetNewClosure`, the command string | that `.\scripts\hello.bat` runs (new integration group `module`; the corpus line `ps.bat-from-ps`) |
| `Get-Command` / `Get-Help` of wrapped cmdlets | every function that forwards to the cmdlet of its own name starts with `.ForwardHelpTargetName <module>\<cmdlet>` / `.ForwardHelpCategory Cmdlet` (what `[ProxyCommand]::Create` writes); `Get-Help` of exactly such a name without `-Category` adds `-Category Cmdlet` (PowerShell's help system returns both the function's and the cmdlet's topic, and `Get-Help` then lists two: `HelpSystem.ExactMatchHelp`, `GetHelpCommand`); `Get-Command` of exactly such names without a filter of its own adds `-CommandType Cmdlet`. Not done: a full proxy command with the cmdlet's parameter block and a steppable pipeline (it changes how every argument is bound; not something to change blind) | `TurWinView.ps1`, `TurWinCompat.psm1` | as text: every forwarding function carries the comment and is in the table, and nothing else is | that both answer as on Windows (integration group `module`; corpus lines `ps.get-command`, `ps.get-help`) |
| `truth_problem` took a judge failure as the truth (section 4.1 (c)) | `shape.judges_problem`: a reference the two Windows judges disagree on (one cannot find the program and the other can; different exit classes; an exit-code-only check with different codes) is **NOT JUDGED**; `run.py` records `not_found` in every shape from now on; `score.py --rule judge-only` (the default: the registered rule, that of run 48379107269, which decides the verdict) or `two-judges`; the scorecard lists both kinds and shows both rules side by side | `shape.py`, `score.py`, `run.py` | unit tests of each case and of the scorecard; re-scoring run 48379107269's artifacts (17.2) | nothing beyond the next scorecard |
| Checks stricter than Windows (`cmd.redir-2nul`, `cmd.set-quoted`) | not loosened; applied mechanically to the existing INVALID rule: a check the other Windows does not pass although both agree about the result does not hold on Windows (17.3) | `shape.py`, `score.py` | as above | |
| The two bare "not recognized" (17.4) | `Get-Volume` implemented for the drive letters from the same `df` data as `Win32_LogicalDisk` (documented properties; health `Unknown`, not claimed); read-only Windows-only cmdlets that read what TUR keeps elsewhere (`Get-WinEvent`, `Get-EventLog`, `Get-WmiObject`, `Get-HotFix`, `Get-AppxPackage`, `Get-Disk`, `Get-Partition`, `Get-PhysicalDisk`, `Get-ScheduledTask`, `Get-MpComputerStatus`, `Get-NetFirewallRule`) explained with the `tur-winshell: explain:` marker and an error | `TurWinCompat.psm1` | as text: every cmdlet in the router's explanation table is implemented or explained by the module (PowerShell lines never reach that table) | that they answer (integration group `module`; corpus lines `ps.volume`, `ps.win-event`) |

`python3 -B tests/experiments/wincli/test_wincli.py`: 64 tests, all pass
(42 before).

### 17.2 The main corpus re-scored both ways (from run 48379107269's artifacts)

| Candidate | judge-only (the run's rule) | two-judges (new, shown beside it) |
|---|---|---|
| (d) tur-winshell | **344 of 414 (83.1 %)** | 344 of 409 (84.1 %) |
| (a) Wine's cmd.exe and tools | 149 of 235 (63.4 %) | 148 of 230 (64.3 %) |
| (c+) PowerShell for Linux with the module | 152 of 179 (84.9 %) | 152 of 179 (84.9 %) |
| oracle | 303 of 411 (73.7 %) | 302 of 406 (74.4 %) |
| Windows 2022 (ceiling) | 407 of 411 (99.0 %) | 406 of 406 (100 %, by construction) |
| router: neither passed nor answered | 62 | 60 |

`judge-only` reproduces the run's `summary.md` except for what the new
code adds (a clause in the first sentence, the both-rules table and its
note); every number in it is the run's. **The headline stays 83.1 %**: the new rule
excludes five commands the router does not pass (three answered `winget`
lines, two PARTIALs), so it raises every rate, including Wine's, which
loses its false `winget install` pass and still rises. The held-out set
does not change under the new rule (the ceiling passed all 54; the router
stays at 50 of 54, 4 unanswered). Excluded under `two-judges`, not judged:
`tools.winget-install` (an exit-code-only check: 0x8A15002B on 2025, 1 on
2022 where winget is missing), `tools.winget-search` and
`tools.winget-version` (0 on 2025, 1 on 2022). The rule cannot tell which
judge is right, so it also drops the two lines where the judge itself was
fine and only 2022 lacked winget; the router answered all three.

### 17.3 The two checks stricter than Windows

From the judges' recorded shapes: `cmd.redir-2nul`'s text holds the line
`Volume Serial Number is 4CDA-EECE` on 2025 and `… A0A9-C312` on 2022;
`cmd.set-quoted` lists every variable starting with A, among them
`ACTIONS_ORCHESTRATION_ID=…truth.windows-2025` against `…windows-2022`.
Both values belong to the machine and the run (the November and December
judges, both Windows 2025, also differed in exactly these lines, section
4.1 (b)). So **real Windows does not pass either check as written**, not
even the same Windows version a month apart. They are now INVALID under the
existing rule, mechanically, for every candidate: two commands fewer in
every denominator; the router loses two PARTIALs (62 → 60 unanswered);
the ceiling's cmd group becomes 123 of 123. A cost: `cmd.redir-2nul` was
also the only main-corpus line showing Wine's wrong exit code after `||`
(the router returned 1, Windows 0), which now leaves the count with it.

### 17.4 The 62 main-corpus commands neither passed nor answered

Classified from the artifacts (the router's output against the judge's
shape, and the plain candidate's verdict). (a) a TUR defect, fixable by a
general rule; (b) Wine's `cmd.exe` or tools differ from Windows; (c)
PowerShell for Linux differs from Windows (most of it truthfully: the
computer is not Windows); (d) a judge- or check-side problem.

| Class | Count | Commands | Done |
|---|---|---|---|
| (a) TUR defect | 5 | `ps.bat-from-ps` (closure), `ps.get-command`, `ps.get-help` (wrapper functions), `ps.volume`, `ps.win-event` (bare "not recognized") | all five fixed in code (17.1), not measured |
| (b) Wine's cmd.exe | 14 | `cmd.assoc` (no `.txt` association in a fresh environment), `cmd.del-missing` (exit 1, Windows 0), `cmd.dir`, `cmd.dir-wild` (`..`, "files"/"directories" wording, order), `cmd.dir-s-wild` (order), `cmd.help-copy`, `cmd.help-dir` (one-line help), `cmd.mklink` (`/d` makes a folder named `doclink?`), `cmd.redir-2to1` (exit 1 after `&`, Windows 0), `cmd.set-a`, `cmd.set-a-expr` (`set /a` prints nothing), `cmd.time-t` ("Current Time is …"), `cmd.var-time` (no seconds), `cmd.ver` (`Microsoft Windows 10.0.19045`) | proposal (17.5) |
| (b) Wine's tools | 19 | `tools.arp`, `tools.icacls`, `tools.setx` (no output), `tools.chcp` (code page 0), `tools.chcp-utf8` ("Invalid code page"), `tools.fsutil-drives` (no `fsinfo`), `tools.net-localgroup` (not implemented), `tools.net-start` (Wine's own service names), `tools.netstat`, `tools.netstat-pipe` (no listening sockets shown; partly the container), `tools.ping-fail` (exit 0 at 100 % loss), `tools.sc-count`, `tools.sc-qc`, `tools.sc-query` (1639, usage), `tools.schtasks-create`, `-delete`, `-query` ("XDG_RUNTIME_DIR is invalid": the container has no user session), `tools.subst` (the drive does not appear), `tools.where-r` (nothing found) | proposal (17.5) |
| (b) Wine's `ver`, from PowerShell | 1 | `ps.tool-cmd` (`cmd /c ver`) | proposal |
| (c) PowerShell for Linux: identity and .NET, truthful by design | 16 | `ps.iswindows`, `ps.platform`, `ps.os-platform`, `ps.os-major`, `ps.newline-length`, `ps.dir-separator`, `ps.temp-path`, `ps.env-folder`, `ps.dotnet-file-exists`, `ps.env-setuser` (.NET's User scope does nothing on Unix), `ps.item-attributes` (`Normal`), `ps.gci-fullname`, `ps.psdrive-c` (provider paths stay Linux paths, section 15.4), `ps.proc-path`, `ps.cim-query`, `ps.tool-tasklist` (a Linux process is `pwsh`, not `pwsh.exe`) | none: left truthful (section 15.4) |
| (c) PowerShell for Linux: missing pieces | 5 | `ps.providers`, `ps.reg-cd`, `ps.reg-drives` (no registry provider: compiled code, section 9); `ps.proc-start-wait`, `ps.proc-stop` (`-WindowStyle` refused on Linux) | proposal |
| (d) check stricter than Windows | 2 | `cmd.redir-2nul`, `cmd.set-quoted` | INVALID under the existing rule (17.3) |

Counts: (a) 5, (b) 34, (c) 21, (d) 2; 62 in all. The report's earlier
split (35 Wine, 27 PowerShell, section 4.1 (e)) is the same lines: its 35
included the two checks of (d), its 27 the five of (a).

**Predicted effect, if the fixes work** (judgement, not measured). Four of
the five (a) lines can turn into passes (`ps.bat-from-ps`,
`ps.get-command`, `ps.get-help`, `ps.volume`); `ps.win-event` can only be
answered (Windows succeeds, TUR explains and fails). Main corpus under the
run's rule: **from 344 of 414 (83.1 %) to between 344 and 348 (83.1 % to
84.1 %)**, about 347 expected (each of the four judged about 0.7 to 0.8
likely: the batch hook had already been seen to fire, `Get-Help -Category
Cmdlet` and `Get-Command -CommandType Cmdlet` are documented parameters,
`Get-Volume` reuses code that passes `ps.cim-disk`); unanswered from 62 to
57 at best. Under `two-judges`: 344 to 348 of 409 (84.1 % to 85.1 %), 60
to 55 unanswered. The downside: `TurWinView.ps1` was edited without a
PowerShell to parse it; if it fails to load, the module's try/catch drops
the whole Windows view and about 17 passes with it (to about 79 %). The
edits were checked by reading and by a bracket count only. No fix touches
cmd or tools lines, and standard error is not scored, so the `2>nul` fix
changes no corpus verdict; it should turn the failing bridge integration
test into a pass. The held-out set is not predicted (not opened).

### 17.5 What "answered" could honestly mean for (b) and (c) (proposal, not built)

The registered criterion counts as answered only a line on which TUR says
it cannot do what Windows does (`tur-winshell: answer|refused|explain`).
For (b) and (c) the command runs and gets it partly wrong; nothing here
knows that at run time.

- **A table of known differences, said in one line while still running
  the command.** The router (cmd lines) and the module (PowerShell lines)
  would match a line against documented differences, for example
  "`set /a` at the prompt: Wine's cmd.exe does not print the result; it is
  in the variable", "`sc query`: the Windows environment's services, not
  this computer's; Wine's `sc` lists none", "`$IsWindows` is False: this is
  TUR; Windows-only APIs are not available", and print that on standard
  error with a marker of its own (`tur-winshell: differs:`), then run the
  line as now. A first step would be bounded: the table, the marker, and a
  count in the scorecard of how many not-passed lines carry it, **without**
  `score.py` counting `differs` as an answer.
- **Why not count it now.** Every entry would be written from this
  corpus's 55 known failures, so its coverage of them is 100 % by
  construction and says nothing; and a note on every line that might
  differ is exactly what section 1.2 calls noise. Whether a `differs` note
  is an answer is the owner's question of section 1.2, not something to
  settle by changing `score.py`. Its honest value would be measured on new
  lines (a second held-out set).
- **What would remove lines instead.** (b): Wine upstream (`set /a`,
  `||`/`&` exit codes, `sc`, `ping`'s exit code; findings, not patches) or
  more TUR commands like the six of section 15.2 (`sc` and `schtasks` over
  the Windows environment, `chcp`); the three `schtasks` lines may need
  only `XDG_RUNTIME_DIR` in the candidates' container, which a TUR desktop
  session has (a harness change, not made: it changes every candidate's
  environment and is untested). (c): a compiled registry provider (3
  lines); a `Start-Process` wrapper that accepts `-WindowStyle` (it has no
  effect on a console program without a window) would change 2 lines but
  section 15.7's objection stands for `ps.proc-start-wait` (`cmd.exe` is
  not a Linux program); the 16 identity lines stay truthful.

### 17.6 CI scripts touched, against the checklist

Touched: `run.py` (one field recorded per command) and `integration.py`
(three bridge tests, the `module` group). `fedora-run.sh` and
`.github/workflows/exp-wincli.yml` are unchanged; they were walked too.

1. *Background processes*: `fedora-run.sh`'s memory logger ends by itself
   after 4500 s, is killed in the EXIT trap, and is never waited for; the
   two candidate streams are waited for by PID. `run.py` and
   `integration.py` start nothing in the background. Pass.
2. *Artifacts*: the scorecard downloads each artifact by name into its own
   path; the candidates_only path downloads by pattern and then checks both
   truth files and the candidates' shapes, failing loudly; every upload has
   `if: always()`. Pass.
3. *`set -e`/`pipefail`*: optional commands end in `|| true`; the build is a
   `gcc | tee` pipeline that fails the script under `pipefail` on purpose;
   the versions block is `{ …; } | tee` whose commands all succeed or are
   guarded. Nothing touched here. Pass.
4. *Inputs*: `only` reaches run.py on both sides and score.py treats a
   missing judge entry as not run (the new rule returns nothing without the
   other judge's entry); `fresh` runs the Windows jobs; `candidates_only`
   with `truth_run` scores against an older judge whose shapes lack
   `not_found`, which the new rule then ignores (the rest of the rule
   works on fields every run has). Note: `truth_run` still defaults to the
   November judge (43557334087); 48379107269 is the newer one. Not changed.
5. *Results after every unit*: run.py saves after every command;
   integration.py writes after every group (the `module` group included).
   Pass.
6. *Time limits*: per command (corpus timeouts; integration 60 to 180 s per
   call), per group (wild 600 s into the script; `module` 180 s, new), per
   step (integration 900 s; candidates by budget plus 360 s), per job
   (truth 30, candidates 40, scorecard 10 minutes), against about 15
   minutes measured for the whole run. The three new bridge tests take the
   existing 180 s per call (measured well under a second each). Pass.
7. *What a push starts*: `exp-wincli` is `workflow_dispatch` only. The
   commits touch `tests/experiments/wincli/**` and this report, which no
   push or pull-request path filter matches; pull request 125 as a whole
   contains `.github/workflows/exp-wincli.yml`, so a push to it starts
   `base-mirror` (pull-request paths `.github/workflows/**`) and `gate`
   (every pull request; again when `base-mirror` completes). Nothing else.

### 17.7 Held-out set 2 (written 10 December 2026; not run)

Held-out set 1 (54 commands, 14 November) is no longer unseen: its results
were inspected after run 48379107269, and an earlier agent saw four of its
entries by accident (`f-dir-md`, `f-iwr-head`, `f-env-count`,
`f-whoami-sid`). A second held-out set was therefore written on 10 December
2026: 60 commands (18 cmd, 16 tools, 26 PowerShell), ids `<group>.g-*`,
`fresh` = 2 in `corpus.py`. Its author read only lines 1 to 615 of
`corpus.py` (the main corpus, not set 1), `fixture.py`, `shape.py` and
`safety_cases.py`, and no implementation, no result and no report. The
block was appended unchanged in a commit of its own, after the fixes of
commits 10bcf97 to 86cd266, so the order is visible in git. One of its
lines, `tools.g-certutil-sha1`, is by chance the same command and check as
set 1's `tools.f-certutil-sha1`, whose result has been seen.

Like set 1, set 2 runs only with `WINCLI_FRESH=1` (workflow input `fresh`),
on both Windows judges and on every candidate. `score.py` reports the main
corpus, set 1, the main corpus with set 1 (the combination of run
48379107269, unchanged), and set 2 each on its own, with a verdict line
for each; the two held-out sets are never merged, and the main corpus alone
decides the verdict sentence it decided before. Re-scoring run
48379107269's artifacts with the new `score.py` gives the same figures
(344 of 414 main, 50 of 54 set 1) and reports set 2 as not run.

**Set 2 has not been run.** There are no results for it. (It has since:
section 18.)

## 18. Run 48457494579: the fixes measured, and the first unseen set

**The most important result of this run: on 60 commands written by
another author, who saw no implementation and no result, tur-winshell
passes 39 (65.0 %; 95 % interval 52.4 to 75.8 %, Wilson), against 348 of
414 (84.1 %) on the main corpus.** On the unseen set the tools group passes
9 of 16 (56.2 %), under the registered 60 %. On those 60 commands TUR's own
layer (the router, the bridge, TUR's commands and the PowerShell module)
adds **5 passes** over the existing parts it is made of, Wine and
PowerShell for Linux used as they are (7 gained, 2 lost), against **123**
on the main corpus. The main corpus's 84.1 % is therefore not the rate to
expect on everyday commands written by someone else; on this evidence that
rate is nearer two thirds, with a wide interval.

**Held-out set 2 is no longer unseen.** This section lists its results
command by command, with their causes. Any later measurement of how well
TUR generalises needs a third, new set (18.10). A fix made from 18.6 is
in-sample for set 2: set 2's rate after such a fix would not show
generalisation.

Nothing in this section changed code, the corpus, a check or the scorer.

### 18.1 The run

Run 48457494579, 10 December 2026, started by hand with `fresh` (both
held-out sets), on branch head `80faf03` as the lead reports (the artifacts
do not record the commit; the scorecard has the tables for set 2 that this
commit added). It measured the fixes of commits `10bcf97` to `86cd266`
(section 17.1) and, for the first time, held-out set 2 (section 17.7). The
versions are those of run 48379107269: judge `10.0.26100.33828`, the other
Windows `10.0.20348.5870`, PowerShell 7.6.10 on both and on Linux, Fedora
45's `wine-11.23 (Staging)`, Python 3.15.2. The judges' corpus times were
126 s and 116 s, the router's 285 s for 530 entries (budget 480 s). The
lead reports about 18 minutes for the run; the artifacts give no total.

Re-scored on the development machine with the committed `score.py` from
the downloaded artifacts: under `--rule judge-only` (the registered rule,
the default) `summary.md` is byte-identical to the run's and `results.json`
identical in content. Under `--rule two-judges` the main corpus is 348 of
409 (85.1 %) with 55 neither passed nor answered; neither held-out set
changes.

### 18.2 The three sets side by side

Rule judge-only. "Existing parts" is computed here from `results.json` and
is not in the scorecard: per command, the better of (a) Wine's `cmd.exe`
and tools and (c) PowerShell for Linux as shipped. It contains no TUR code.
The scorecard's oracle also takes (c+), which contains TUR's module.

| Candidate | Main corpus | Set 1 (14 November; seen) | **Set 2 (10 December; unseen)** |
|---|---|---|---|
| Windows 2022 (ceiling) | 407 of 411 (99.0 %) | 54 of 54 (100 %) | 60 of 60 (100 %) |
| Windows PowerShell 5.1 (floor; PowerShell only) | 165 of 179 (92.2 %) | 25 of 26 (96.2 %) | 24 of 26 (92.3 %) |
| (a) Wine's `cmd.exe` and tools | 149 of 235 (63.4 %) | 16 of 28 (57.1 %) | 16 of 34 (47.1 %) |
| (b) PowerShell for Windows under Wine | NOT RUN | NOT RUN | NOT RUN |
| (c) PowerShell for Linux as shipped | 76 of 179 (42.5 %) | 18 of 26 (69.2 %) | 18 of 26 (69.2 %) |
| (c+) with TurWinCompat | 156 of 179 (87.2 %) | 26 of 26 (100 %) | 18 of 26 (69.2 %) |
| (e) pasted into bash | 76 of 235 (32.3 %) | 7 of 28 (25.0 %) | 5 of 34 (14.7 %) |
| **(d) tur-winshell** | **348 of 414 (84.1 %)** | **50 of 54 (92.6 %)** | **39 of 60 (65.0 %)** |
| (d): cmd / tools / PowerShell | 87.2 / 75.5 / 87.2 % | 92.3 / 80.0 / 100 % | 66.7 / **56.2** / 69.2 % |
| (d): 95 % interval (Wilson) | 80.2 to 87.3 % | 82.4 to 97.1 % | **52.4 to 75.8 %** |
| (d): neither passed nor answered | 57 | 4 | 19 |
| oracle: best of (a), (b), (c), (c+) | 305 of 411 (74.2 %) | 42 of 54 (77.8 %) | 36 of 60 (60.0 %) |
| existing parts: best of (a), (c) | 225 of 411 (54.7 %) | 34 of 54 (63.0 %) | 34 of 60 (56.7 %) |
| verdict (score.py) | PARTLY SUPPORTED | PARTLY SUPPORTED | PARTLY SUPPORTED |

The main corpus and set 2 have the same group mix (30 % cmd, 27 % tools,
43 % PowerShell); set 1 has more PowerShell (48 %). The main corpus with
set 1, the combination of run 48379107269, is 398 of 468 (85.0 %). Both
Windows versions agree on all 60 lines of set 2: no check in it fails on
Windows.

The same verdict label covers different results. On the main corpus and
set 1 only the third "supported" clause fails. On set 2 all three fail
(65.0 % against 80 %, tools 56.2 % against 60 %, 19 unanswered), and the
result is "partly supported" only because neither kill clause fires
(65.0 % is above 50 %; the router passes 9 of 16 tools lines, more than
half, although that group's interval, 33.2 to 76.9 %, reaches below 50 %).

### 18.3 Section 17's prediction against the outcome

| Command | Run 48379107269 | Predicted (17.4) | This run | The router's output now |
|---|---|---|---|---|
| `ps.bat-from-ps` | PARTIAL (`Unknown option: --run-file`: the hook lost tur-winshell's path) | pass | **PASS** | `hello from bat`, exit 0 |
| `ps.get-command` | PARTIAL (`Function`) | pass | **PASS** | `Cmdlet` |
| `ps.get-help` | PARTIAL (a list of two topics, the function's and the cmdlet's) | pass | **PASS** | the cmdlet's one topic |
| `ps.volume` | FAIL (not recognized; the router's note came after PowerShell's error and was not taken as an answer) | pass | **PASS** | `C` |
| `ps.win-event` | FAIL (the same) | answered only | **ANSWER** | the module's `explain` note and an error; exit 0, as Windows' |

All five came out as predicted: four passes, one answer, nothing that did
neither. Main corpus under the registered rule: predicted 344 to 348
(about 347), outcome **348 (84.1 %)**, the top of the range; unanswered
57, the predicted best. Under two-judges: predicted 344 to 348 of 409,
outcome 348 of 409 (85.1 %), 55 unanswered. The named risk, that
`TurWinView.ps1` would not load and take about 17 passes with it, did not
happen: the module loads (18.5) and (c+) rose from 152 to 156. The `2>nul`
fix was predicted to change no corpus verdict, and no cmd or tools verdict
changed. No prediction was made for either held-out set.

### 18.4 Every verdict that changed since run 48379107269

Both runs' artifacts re-scored with the same committed `score.py`
(judge-only) and compared command by command, for every candidate:

| Candidate | Main corpus: changed | Which | Set 1 |
|---|---|---|---|
| (d) tur-winshell | 5, all better | the five of 18.3 | none |
| (c+) PowerShell for Linux with the module | 5, all better | the same five (the router sends PowerShell lines to it) | none |
| oracle | 2, better | `ps.bat-from-ps`, `ps.volume` (FAIL to PASS). `ps.get-command` and `ps.get-help` were already passed by (c) as shipped: the module had broken them | none |
| (a), (c), (e), the ceiling, the floor | none | | none |

**No verdict got worse for any candidate**, on the main corpus or on set 1.
There is no regression to show.

### 18.5 Integration

| Group | Run 48379107269 | This run |
|---|---|---|
| safety verdicts | 43 of 43 | 43 of 43 |
| safety runs | 15 of 15 | 15 of 15; plain Wine without the router again deleted the canary twice |
| paths | 23 of 24 | 23 of 24: the same failing check (`C:\users\root\Documents\canary.txt`, strings compared where files should be) |
| binfmt | 5 of 5 | 5 of 5 (a `.bat` without the execute bit still does not run, as before) |
| bridge | 16 of 17 (`2>nul` failed) | **20 of 20**: `2>nul` discards, standard error still arrives without it, `2>err.txt` fills the file, `2>&1` joins, and the order is standard output first, then standard error |
| module (new) | | **11 of 12**: the module loads with its Windows view; a batch file by path with and without arguments; `Get-Command` of a wrapped cmdlet (type, parameters, `-All` still shows the function); `Get-Help` one topic, `-?` forwarded; the wrapper keeps the Windows view; `Get-Volume` and its error for a missing letter. **Fails**: `Get-WinEvent` is explained, but the exit code is 0 |
| wild | PowerShell for Windows under Wine does not start | unchanged |

Why `Get-WinEvent` exits 0: the explanation is a plain function that calls
`Write-Error`; its comment expects `$?` to be false, and the run shows it
is not. Set 2's `ps.g-dollar-q` (`$?` true after a failing wrapped
`Get-Item`) and `ps.g-bad-param` (exit 0 after a bad parameter to the
wrapped `Get-ChildItem`) show the same thing (18.6): one likely cause, the
module's functions do not pass a failure on to their caller. This is an
inference from three observations; section 11 already listed "they lose
`$?` for a failing wrapped cmdlet".

### 18.6 Held-out set 2: the 21 commands not passed

The categories of 17.4: (a) TUR's layer, (b) Wine's `cmd.exe` or tools,
(c) PowerShell for Linux, (d) the check or the judge. Each was classified
from the router's raw output against the judge's, and the plain candidates'
outputs.

| Command | Verdict | Class | What happens (raw output) |
|---|---|---|---|
| `cmd.g-call-rc` | FAIL | (b) | output as on Windows (`first=a second=b`, `rc=3`); `cmd /c` ends with exit 3, Windows 0: Wine's exit code after `&` (as `cmd.redir-2to1`) |
| `cmd.g-errorlevel-after` | FAIL | (b) | `nomatch` as on Windows; exit 1, Windows 0: the same Wine behaviour. TUR's `find` runs in this line and behaves as Windows' |
| `cmd.g-help-del` | PARTIAL | (b) | Wine's one-line `del /?` (as `cmd.help-copy`) |
| `cmd.g-move-rename` | PARTIAL | (b) | the file is renamed, but Wine's `move` prints nothing; Windows `1 file(s) moved.` |
| `cmd.g-redir-stderr` | PARTIAL | (b) | Wine's `type` says `File not found.` and `Failed to open 'nosuch.txt'`; Windows `The system cannot find the file specified.` |
| `cmd.g-seta-plus` | PARTIAL | (b) | `set /a` at the prompt prints nothing (as `cmd.set-a`) |
| `tools.g-fc-b` | FAIL | (b) | Wine's `fc /b`: exit 2, no output; Windows lists the differing bytes, exit 1 |
| `tools.g-forfiles` | ANSWER | (b) | Wine has no `forfiles`. TUR answers, but its note names `'c echo @file'`, not `forfiles`: the router takes the name from Wine's error message, which quotes the whole line, and `rules.head_of` cuts at the last `/`. A defect in TUR's answer; the scorer counts it as answered |
| `tools.g-more-skip` | PARTIAL | (b) | Wine's built-in `more` takes `+2` for a file name (`Failed to open '+2'`) |
| `tools.g-reg-delete-value` | PARTIAL | (b) | the value is deleted and the query then fails, as on Windows, but Wine's `reg` says `reg: The operation completed successfully` where Windows says `The operation completed successfully.` |
| `tools.g-tasklist-badswitch` | FAIL | (a), defect | TUR's `tasklist` (it lists the Linux processes: `bash`, `python3`, `wineserver`) ignores the unknown switch `/zz` and exits 0; Windows prints `ERROR: Invalid argument/option` and exits 1 (Wine's own `tasklist` also ignores it) |
| `tools.g-tasklist-pid4` | PARTIAL | (a), by design | TUR's `tasklist` reports the computer's real process 4 (`"wineserver","4","Services","0","15,636 K"`); on Windows process 4 is `System`. Truthful, like the identity lines of 17.4; nothing to fix without making something up |
| `tools.g-whoami-groups` | FAIL | (b) | Wine's `whoami` has no `/groups`: exit 1, no output |
| `ps.g-bad-param` | FAIL | (a), defect; **worse than (c)** | the module's `Get-ChildItem` function (`TurWinView.ps1` line 281, `@args`) hands the bad parameter on; the error is printed at the module's line and the exit code is 0. Windows and PowerShell for Linux as shipped exit 1 |
| `ps.g-dollar-q` | PARTIAL | (a), defect; **worse than (c)** | `$?` after the module's `Get-Item` is `True`; Windows and PowerShell as shipped `False` |
| `ps.g-gcm-native` | PARTIAL | (a), defect | the module defines `findstr` as a global function, whose `Source` is empty; Windows `C:\Windows\system32\findstr.exe`. PowerShell as shipped finds no `findstr` at all |
| `ps.g-reg-kind` | FAIL | (a), defect | the module's registry view (over Wine's `reg`) throws in its QWORD conversion (`[Convert]::ToInt64`: "Could not find any recognizable digits"); whether Wine's `reg` wrote or printed the value in an unexpected form is not visible in the output. PowerShell as shipped has no `HKCU:` drive |
| `ps.g-reg-props` | PARTIAL | (a), defect | `.Property` lists `(default)` besides `A` and `B`; Windows lists only the values that are set |
| `ps.g-schtask` | ANSWER | (c) | PowerShell for Linux has no ScheduledTasks module. The module explains `Get-ScheduledTask`, but the line's first cmdlet, `New-ScheduledTaskAction`, still ends at a bare "not recognized" |
| `ps.g-svc-display` | PARTIAL | (b) | the module's `Get-Service` reads the Windows environment's services from Wine's registry, and Wine names Winmgmt `Windows Management Instrumentation Service`; Windows `Windows Management Instrumentation`. PowerShell for Linux has no `Get-Service` |
| `ps.g-tee` | FAIL | (c) | `Tee-Object` writes `x` and a Linux line end (2 bytes); Windows CR LF (3 bytes). Truthful, as `ps.newline-length` (Windows PowerShell 5.1 fails this line too) |

| Class | Count | Commands |
|---|---|---|
| (a) TUR's layer | **7** (6 defects, 1 by design) | `tools.g-tasklist-badswitch`, `tools.g-tasklist-pid4` (by design), `ps.g-bad-param`, `ps.g-dollar-q`, `ps.g-gcm-native`, `ps.g-reg-kind`, `ps.g-reg-props` |
| (b) Wine | **12** (11 Wine's `cmd.exe` and tools, 1 Wine's service data through the module) | the 6 cmd lines; `tools.g-fc-b`, `-forfiles`, `-more-skip`, `-reg-delete-value`, `-whoami-groups`; `ps.g-svc-display` |
| (c) PowerShell for Linux | **2** | `ps.g-schtask`, `ps.g-tee` |
| (d) check or judge | **0** | |

19 of the 21 are neither passed nor answered (all but `tools.g-forfiles`
and `ps.g-schtask`). Two of the 7 in (a) are lines that PowerShell for
Linux **as shipped passes and TUR's module breaks**. In addition, one TUR
defect sits inside a counted answer (`tools.g-forfiles`, the wrong name).

Nine of the 21 fail in ways the main corpus or section 11 had already
shown and that were not fixed (`set /a`, one-line help, Wine's exit code
after `&` twice, the module's lost `$?` twice, Linux line ends, Wine's own
service names, Linux process numbers in `tasklist`); twelve are kinds the
main corpus did not test (18.7).

### 18.7 The generalisation gap

**The interval.** 39 of 60: 52.4 to 75.8 % (Wilson; Clopper-Pearson 51.6 to
76.9 %). The main corpus, 348 of 414: 80.2 to 87.3 %. The difference, 19.1
points, has a 95 % interval of 7.6 to 32.1 points (Newcombe); Fisher's
exact test gives p = 0.001. By group on set 2: cmd 12 of 18 (43.7 to
83.7 %), tools 9 of 16 (33.2 to 76.9 %), PowerShell 18 of 26 (50.0 to
83.5 %). One line of set 2, `tools.g-certutil-sha1`, is the same command
and check as a seen line of set 1 and passes; without it set 2 is 38 of 59
(64.4 %).

**What TUR's own layer adds**, against the existing parts with no TUR code
(18.2), command by command:

| Set | Existing parts pass | tur-winshell passes | TUR gains | TUR loses | Net | Of the commands the existing parts miss, TUR passes |
|---|---|---|---|---|---|---|
| Main corpus | 225 of 411 (54.7 %) | 348 of 414 (84.1 %) | 124 | 1 (`tools.winget-install`, the judge's own error taken as truth, 4.1 (c)) | **+123** (29.4 points) | 124 of 186: **66.7 %** (59.6 to 73.0 %) |
| Set 1 | 34 of 54 (63.0 %) | 50 of 54 (92.6 %) | 16 | 0 | **+16** (29.6 points) | 16 of 20: **80 %** (58.4 to 91.9 %) |
| Set 2 | 34 of 60 (56.7 %) | 39 of 60 (65.0 %) | 7 | 2 (`ps.g-bad-param`, `ps.g-dollar-q`) | **+5** (8.3 points) | 7 of 26: **26.9 %** (13.7 to 46.1 %) |

Against the scorecard's oracle, which contains the module: +43, +8 and +3.
By group, of what the existing parts miss: main corpus cmd 6 of 22, tools
38 of 61, PowerShell 80 of 103; set 2 cmd 1 of 7 (`g-pipe-find-c`, through
TUR's `find`), tools 4 of 11 (`find /n /i`, `findstr /s /n`, `robocopy
/l`, `certutil`), PowerShell 2 of 8 (`g-args-cmd`, `g-resolve-relative`)
with 2 lost. Applied to set 2's 7, 11 and 8, the main corpus's group rates
would have predicted about 15 conversions; there were 7.

What this says (judgement from the numbers above):

1. **Set 2 is not harder for the existing parts.** They pass 54.7 % of the
   main corpus and 56.7 % of set 2, with the same group mix (Fisher p =
   0.89). Within the groups it differs: set 2 is harder for Wine's
   `cmd.exe` (61.1 against 82.4 %, p = 0.06) and tools (31.2 against
   43.0 %), easier for PowerShell for Linux as shipped (69.2 against
   42.5 %).
2. **The drop is in TUR's layer.** It passes two thirds of what the
   existing parts miss on the main corpus, four fifths on set 1, a quarter
   on set 2 (main against set 2: p = 0.0002).
3. **What carried over** is TUR's own text and file commands, written
   from Microsoft's documentation of each command in general (section
   15.1): 8 lines of set 2 go through `find`, `findstr`, `sort`,
   `robocopy` or `certutil`, and 7 pass; the eighth
   (`cmd.g-errorlevel-after`) fails on Wine's exit code, not on TUR's
   `find`.
4. **What did not carry over** is chiefly the PowerShell module: on the
   main corpus it turns 80 of the 103 lines PowerShell for Linux misses
   into passes and breaks none; on set 1, 8 of 8; on set 2, 2 of 8, and
   it breaks 2 that PowerShell as shipped passes. It was built and checked
   against the main corpus's PowerShell lines, and on new ones it fails in
   its registry view, its tool functions and the error status of every
   cmdlet it wraps. TUR's `tasklist` fails both set-2 lines that reach it;
   cmd's built-ins, where TUR does nothing, fail as Wine's do.
5. **Set 1 and set 2 measured different things.** Set 1 was written by the
   main corpus's author on the same day as the main corpus; its 80 %
   measured how TUR generalises to new lines of that author's kinds. Set 2,
   by another author four weeks later, is the first measurement on someone
   else's commands. **Most of the main corpus's advantage came from fitting
   the router, the shims and the module to the main corpus's own commands**:
   their kinds, their options, and what their checks look at.
6. **How much** (an extrapolation from 26 commands, an order of magnitude
   only): if TUR's layer passed the main corpus's 186 misses at set 2's
   rate (27 %; 14 to 46 %), the main corpus would pass about 275 of 411
   (67 %; 61 to 76 %) instead of 348. On that reading, about 74 of the 124
   commands TUR's layer adds on the main corpus, some 18 of its 84 points,
   would not be expected to carry over to another author's commands.

**What set 2 has that the main corpus lacks** (counted from `corpus.py`):

- **Checks on output text where the main corpus checked only exit code and
  files.** 77 % of set 2's checks compare text (the main corpus 51 %, set 1
  69 %); 13 % of the main corpus's lines are judged on exit code and files
  alone. The main corpus's `move`, `type nosuch.txt` and `fc` lines are
  such lines and pass; set 2 compares the text of `move` and of `type`'s
  error message, and Wine's differ. (Set 1 is text-heavy too and passed
  92.6 %, so text alone does not explain the gap.)
- **Error status.** `$?` after a cmdlet, an unknown parameter to a cmdlet
  and an unknown switch to a tool appear only in set 2. 12 lines of set 2
  test a failing command or an exit status; the router passes 5 of them
  (42 %), against 34 of the other 48 (71 %).
- **Options of known tools that the main corpus does not use**: `fc /b`,
  `more +2`, `whoami /groups`, `tasklist /fi "pid eq 4"`, `find /n /i`,
  `findstr /s /n`, `sort /+12`, `robocopy /l`. The four that go through
  TUR's text and file commands pass; TUR's `tasklist` gives the Linux
  process 4 (by design); Wine's programs fail theirs.
- **A tool not in the main corpus**: `forfiles`.
- **PowerShell**: registry value kinds and `.Property`, `Get-Command`'s
  `Source` for a native tool, `Tee-Object` to a file, `Register-ScheduledTask`.

All three sets were written by AI agents, by sessions of the same model
(the commits `c2192cf`, `a4996c3` and `7db2f73` carry the same co-author
line); "another author" means another session, which had not seen the
implementation. None of the sets is a sample of real use, and set 2 is one
sample of 60. A set written by people, or sampled from what people
actually type, could differ from set 2 in either direction; that the gap
appears even between two sessions of one model gives no reason to expect
it to be smaller there.

### 18.8 What the registered hypothesis is entitled to claim now

Registered (section 1): "a large majority of everyday Windows commands can
run on TUR with the same meaning as on Windows", supported at 80 % overall
and 60 % in each group, with every command not passed answered.

- **On the main corpus**: the 80 % and 60 % clauses hold (84.1 %, interval
  80.2 to 87.3 %; weakest group tools, 75.5 %); the third does not (57).
  Partly supported. This is the corpus TUR's layer was built and checked
  against; the number describes this corpus.
- **On set 1** (the same author; seen): 92.6 %, the same pattern.
- **On unseen commands by another author** (set 2): **none of the three
  "supported" clauses holds**: 65.0 %, with the whole interval (52.4 to
  75.8 %) below 80 %; the tools group at 56.2 %, under 60 %; 19 commands
  unanswered. Neither kill clause fires. On set 2, score.py's "partly
  supported" means "not killed", not "two of three conditions met".
- **What can be claimed**: on the project's own corpus of 414 everyday
  commands, the prototype gives the same exit class, files and output
  shape as Windows for 84 %. On 60 commands written later by someone who
  saw neither the prototype nor its results, it does so for 65 % (95 %
  interval 52 to 76 %), below the 80 % the experiment set itself; on
  those, TUR's own layer adds 5 passes to what Wine and PowerShell for
  Linux do unaided.
- **What cannot be claimed**: that a large majority, in the registered
  sense of 80 %, of everyday Windows commands works on TUR; that 84 % is
  the rate a person should expect; or that TUR's layer, as it stands, adds
  much on commands it was not built against.

### 18.9 What would most raise the unseen-set rate (not implemented)

Ordered by how general each item is (how likely it is to help on commands
nobody has written yet), not by how many of set 2's 21 it would fix; set
2's counts are given only to show where its failures sit. Anything changed
after reading 18.6 is in-sample for set 2.

**Wine's `cmd.exe` and tools** (12 of set 2's 21; 34 of the main corpus's 57):

1. `cmd.exe`'s built-ins can be fixed only in Wine's `cmd.exe`: TUR puts
   nothing in front of a built-in. The exit code of `cmd /c` after `&`,
   `call` and `if errorlevel`; `set /a` printing its result at the prompt;
   the full `/?` texts; the messages of `move`, `type` and the others.
   Findings for Wine upstream (Wine does not accept AI-written code:
   breakthroughs page, section 1), or a small patch queue with a stated
   reason per patch (AGENTS.md), not a fork.
2. Tools: widen the one approach that did carry over. TUR's own
   implementation of a tool, written from Microsoft's documentation of the
   whole command (every documented switch, message and exit code), not of
   the switches in a corpus. Candidates where Wine's program is partial:
   `fc`, `more` (the built-in), `whoami`, `reg`, `forfiles`, `sc`,
   `schtasks`, `chcp`.

**PowerShell for Linux** (2 of 21; 21 of the main corpus's 57):

3. Line ends: `Tee-Object`, `Set-Content` and `Out-File` write LF. A
   Windows-mode default of CR LF for files written in the Windows
   environment's folders would be a deliberate departure from PowerShell
   for Linux and touches the truthfulness rule of 17.4: the owner's choice.
4. Missing Windows modules: explain every cmdlet of a module PowerShell
   for Linux lacks (ScheduledTasks, and the others of the explanation
   table), not only its `Get-` cmdlet, so that no line ends at a bare "not
   recognized".

**TUR's own layer** (7 of 21):

5. **The module's wrappers must pass errors on as the cmdlet would**: a
   failing wrapped cmdlet leaves `$?` false and the script's exit code as
   PowerShell sets it, and so do the explanation functions. This comes
   first because it makes TUR worse than PowerShell as shipped. Section
   17.1 named the means and did not build them: proxy commands with the
   cmdlet's parameter block and a steppable pipeline, and
   `$PSCmdlet.WriteError`.
6. **A differential test that needs no Windows**: TUR's layer must never
   turn a pass of the part it wraps into a failure. Run every wrapped
   cmdlet and every TUR command, with valid input, a bad parameter or
   switch, a missing item, with and without `-ErrorAction`, through (c)
   and (c+), and through Wine's program and TUR's, and flag every
   difference in exit code, `$?` and error text. In this run it would
   have flagged `ps.g-bad-param` and `ps.g-dollar-q`, and before 10
   December `ps.get-command` and `ps.get-help`.
7. The module's registry view: every value kind (QWORD, multi-string,
   expandable string, binary), the default value only when it is set,
   `.Property` as Windows gives it. Tested by a round trip through Wine's
   own `reg` for every documented kind, not against corpus lines.
8. TUR's own commands: the documented error and exit code for an unknown
   switch, in every one of them; `Get-Command` of a tool function giving
   the path of the program in the Windows environment's `system32` where
   one exists.
9. The router's explanations: take the command's name from the line TUR
   parsed, not from Wine's error message (`tools.g-forfiles`).

### 18.10 A third held-out set, so that the next measurement is blind

- **Who writes it**: someone who has seen neither the implementation, nor
  any result, nor this report, nor sets 1 and 2: a new agent session that
  has not worked on wincli, or a person; preferably not only another
  session of the model that wrote the main corpus and both earlier sets.
  Record who, and with what instructions (for set 2 the instructions were
  not recorded).
- **What they may read**: the check format only (the check kinds in
  `shape.py`, the fixture tree in `fixture.py`, the list of what must never
  run in `safety_cases.py`) and a dozen example entries chosen to show the
  format. Not the main corpus: set 2's author read it, which may have
  steered the set toward or away from its kinds.
- **Where the commands come from**: sampled rather than invented. A list
  of public sources fixed in advance (the examples on Microsoft's command
  reference pages, widely read tutorials, answered questions on help
  sites), a selection rule written down before sampling (for example, the
  first example on each page that fits the fixture), and the source
  recorded for every line. "Everyday" then means a sample, not an
  author's idea.
- **Size and mix**: about 120 commands in the main corpus's mix (36 cmd,
  32 tools, 52 PowerShell) gives an overall interval of about ±8.5 points
  at 65 %; testing the 60 % tools clause to about ±10 points needs about
  95 tools lines. The runner cost is small (the router took 285 s for 530
  entries in this run).
- **When it is appended**: sealed first. The author's file stays outside
  the repository, with the lead; its SHA-256 is committed now, before any
  fix made in response to set 2. After the last fix the file is appended
  unchanged in a commit of its own, the hash is checked, and the next
  hand-started run with `fresh` measures it. Nobody who changes the code
  sees the file before that run.
- **After the run**: reported on its own, scored once under the registered
  rule, never merged with another set; from then on it counts as seen,
  like sets 1 and 2.

### 18.11 Status of the two held-out sets

Set 1 has been seen since run 48379107269 (9 December). Set 2 has been
seen since this section was written (10 December): every per-command
result of it is above. Neither can measure generalisation again.
`python3 -B tests/experiments/wincli/test_wincli.py`: 69 tests, all pass
(64 at the end of 17.1; commit `80faf03`, which scores the sets
separately, added five); this section changed nothing they cover.
