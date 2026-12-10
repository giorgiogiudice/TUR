<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Draft entry for docs/breakthroughs.md (for the lead to propose to the owner)

Not part of the breakthroughs page until the owner accepts it. Links are
written as they would be from `docs/breakthroughs.md`. Every number is from
run 48457494579 (10 December 2026) and the [report](exp-wincli-1.md),
section 18.

> **Recommendation of the report's author: do not put this on the
> breakthroughs page now.** The page is for things TUR does that no
> desktop system does, shown by measurement. On commands written by someone
> who saw neither the prototype nor its results, it passed 65 %, under the
> 80 % the experiment set itself in advance, and TUR's own layer added 5
> passes to what Wine and PowerShell for Linux do unaided. What remains new
> is the measurement method and an honest negative result about
> generalisation. That belongs in the report, not on a page of
> breakthroughs. The entry below is written so that the owner can read
> what it would say. If the owner wants a line on the page, the
> "where it stands" cell could read: "Measured, not yet good enough: 84 %
> of the project's own corpus, 65 % of unseen commands." The entry would
> be worth reconsidering after a third, sealed held-out set (report,
> section 18.10).

---

## Windows command lines, judged by real Windows (10 December 2026)

People who move from Windows bring years of command lines with them:
`ipconfig`, `dir /b`, `for /f`, `findstr`, `robocopy`, a PowerShell
one-liner from a forum. On Linux most of them end at "command not found".
TUR measured how close it gets, with real Windows as the judge
([report](reports/exp-wincli-1.md)).

**The result, plainly.**

| Commands | Passed | 95 % interval |
|---|---|---|
| **60 written by someone who saw neither the prototype nor any result (unseen)** | **39 (65 %)**; tools 9 of 16 (56 %) | **52 to 76 %** |
| 414 in the project's own corpus, which the prototype was built and checked against | 348 (84 %) | 80 to 87 % |

The unseen number is the one to believe for commands in general. The
corpus number describes the corpus.

**The test.** Every command ran on Windows Server (GitHub's Windows
runners) and on Linux. A result counts as a pass when it has the same exit
class, leaves the same files and has the same *shape* of output as on
Windows: the same lines where the output comes from test files, the same
patterns where it depends on the machine. That is a strict check of
structure, not a promise of identical text. Windows Server 2022, judged the
same way against 2025, passes 99 % of the corpus and all 60 unseen
commands.

**What was tested.** A prototype router sends cmd lines to Wine's own
`cmd.exe`, with TUR's commands placed in front of Wine's through a small
bridge, and PowerShell lines to PowerShell for Linux with a compatibility
module. TUR's commands answer from the real computer (`ipconfig`,
`tasklist`, `winget` through TUR's application centre); `find`,
`findstr`, `sort`, `certutil`, `xcopy` and `robocopy` are written from
Microsoft's documentation where Wine's fall short.

**What the unseen commands showed.**

- Wine and PowerShell for Linux used as they are pass about the same share
  of both sets (55 and 57 %). TUR's own layer adds 123 passes on the corpus
  but **only 5 on the unseen set** (7 gained, 2 lost). Most of the corpus
  result came from fitting the prototype to the corpus's own commands.
- What did carry over: TUR's text and file commands written from
  Microsoft's documentation (7 of the 8 unseen lines that use them pass).
- What did not: the PowerShell compatibility module, which on unseen
  commands broke two that PowerShell for Linux gets right on its own (it
  loses a failing command's error status), and Wine's `cmd.exe` and tools
  where their behaviour or messages differ from Windows (12 of the 21
  unseen commands not passed).
- Measured against the criteria registered before the first run (80 %
  overall, 60 % in each group, and an explanation for every command not
  passed): met in part on the corpus; **none of the three met on the unseen
  set**. Neither of the "killed" conditions is met on either.
- Dangerous commands (`format`, `diskpart`, recursive deletes reaching the
  person's real folders) are refused, and the refusals were tested. Without
  them, plain Wine deleted test files in a mapped Documents folder.

**What is not new, and what is.** Wine has had its own `cmd.exe` and
copies of the Windows tools for years; PowerShell runs on Linux; opening a
Windows command prompt inside Wine is a menu item in Bottles and CrossOver;
measuring a shell against a reference is standard practice for Unix shells.
What a search did not find elsewhere is this measurement: everyday command
lines scored against real Windows, with held-out sets written blind. The
search cannot rule out a small project it did not reach.

**Not shown.**

- That a large majority (80 % or more) of everyday Windows commands works
  on TUR: on unseen commands the interval is 52 to 76 %.
- That TUR's layer, as it stands, adds much beyond Wine and PowerShell for
  Linux on commands it was not built against.
- Anything on TUR itself: the prototype lives in `tests/experiments` and
  ran in a Fedora container on GitHub's machines, not on the TUR image.
- Anything beyond Windows Server as the judge (no Windows 11 judge yet).
- PowerShell for Windows: it does not start under Wine, so only
  PowerShell for Linux was measured.
- Real-world frequency: both the corpus and the unseen set were written by
  AI agents, not sampled from what people type; the unseen set is 60
  commands, measured once, and has now been looked at, so it cannot be
  used as unseen again.
- Streaming through the bridge: a filter fed by a TUR command (`… | find
  "x"`) starts only when its input has ended.

**Next.** A third held-out set, sampled from real tutorials and support
pages and sealed before any fix made from the second, so that the next
measurement is blind again. The PowerShell module passing errors on as
PowerShell does. Wine findings for upstream. The owner's choice on how
PowerShell reaches TUR.
