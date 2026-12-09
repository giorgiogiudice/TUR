<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Draft entry for docs/breakthroughs.md (for the lead to propose to the owner)

Not part of the breakthroughs page until the owner accepts it. Links are
written as they would be from `docs/breakthroughs.md`. Every number is from
run 48379107269 and the [report](exp-wincli-1.md).

---

## Windows command lines, judged by real Windows (9 December 2026)

People who move from Windows bring years of command lines with them:
`ipconfig`, `dir /b`, `for /f`, `findstr`, `robocopy`, a PowerShell
one-liner from a forum. On Linux most of them end at "command not found".
TUR tested how close it can get, with real Windows as the judge
([report](reports/exp-wincli-1.md)).

**The test.** 416 everyday command lines (cmd built-ins, the usual tools,
PowerShell), plus 54 more written in advance and kept back until the end,
were run on Windows Server (GitHub's Windows runners) and on Linux. A
result counts as a pass when it has the same exit class, leaves the same
files and has the same *shape* of output as on Windows: the same lines
where the output comes from test files, the same patterns where it depends
on the machine. That is a strict check of structure, not a promise of
identical text: wording outside the checked patterns, the order of sorted
output and messages on standard error are not compared. Windows Server
2022 judged the same way against 2025 passes 99 %.

**What passes.** A prototype router sends cmd lines to Wine's own
`cmd.exe`, with TUR's commands placed in front of Wine's on its path
through a small bridge, and PowerShell lines to PowerShell for Linux with a
compatibility module. TUR's commands answer from the real computer: its
network for `ipconfig`, its processes for `tasklist`, TUR's application
centre for `winget`. Where Wine's tools fall short, `find`, `findstr`,
`sort`, `certutil`, `xcopy` and `robocopy` are written from Microsoft's
documentation. The module adds the Windows variables, drive letters,
`Win32_` system information, the registry through Wine and Windows-style
paths.

- **83 % of the 414 main commands pass** (cmd 87 %, tools 75 %, PowerShell
  85 %), against 63 % for Wine's own command line alone and 74 % for the
  best existing part chosen per command.
- **50 of the 54 held-back commands pass (93 %)**. They were written on 14
  November, before any result existed, and run only once, at the end.
- Measured against the criteria registered before the first run, the
  result is **partly supported**. TUR clears 80 % overall and 60 % in every
  group, on the main set and on the held-back set. It does not meet the
  third condition, that every command not passed gets an explanation: 62
  main and 4 held-back commands run but come out partly wrong.
- Dangerous commands (`format`, `diskpart`, recursive deletes reaching the
  person's real folders) are refused, and the refusals were tested. Without
  them, plain Wine deleted test files in a mapped Documents folder.

**What is not new, and what is.** Wine has had its own `cmd.exe` and
copies of the Windows tools for years. PowerShell runs on Linux, with a
documented list of what it lacks. Opening a Windows command prompt inside
Wine is a menu item in Bottles and CrossOver. Using a temporary file to get
output back from a Linux program started by Wine is a workaround Wine's
developers suggested. Measuring a shell against a reference is standard
practice for Unix shells and tools. What a search did not find elsewhere
is this combination, Windows' command line answering from the Linux
computer's real state, and this measurement, everyday command lines scored
against real Windows with a held-back set. The search covered Wine,
PowerShell, translators, compatibility tools and published benchmarks. It
cannot rule out a small project it did not reach.

**Limits, plainly.**

- A prototype in `tests/experiments`, not in TUR. It ran in a Fedora
  container on GitHub's machines, not on the TUR image.
- One run carries the final result. The held-back set is small, its
  PowerShell part turned out easier than the main set's, and both sets are
  the project's own choice of everyday commands, not a census.
- What is left is mostly Wine's own command line and tools (fixes belong
  upstream), plus PowerShell answers that truthfully say the computer is
  not Windows.
- PowerShell for Windows does not start under Wine, so only PowerShell for
  Linux was measured.
- A filter fed through the bridge (`… | find "x"`) starts only when its
  input has ended, so it cannot follow a command that never ends.
- `2>nul` after one of TUR's commands does not hide its error messages yet.
  Wine passes a Linux program only its input and output, not its error
  channel; the fix is known.

**Next.** The owner's choice on how PowerShell reaches TUR (fetched on first
use, built, shipped or not offered). Then the open defects. Wine findings
for upstream. A judge running Windows 11 rather than Windows Server. A
second held-back set taken from real tutorials.
