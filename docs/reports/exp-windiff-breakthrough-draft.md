<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Draft for docs/breakthroughs.md: Windows differences found and fixed by machine

A proposal for the owner, not part of the site. It would go under bet 2, "A
compatibility autopilot", as a dated subsection, after the autopilot's
"Next." paragraph. The bet's row in the table at the top would gain: "**the
loop that finds where Wine differs from Windows and fixes it ran four
times end to end** (six small fixes; one failed at first, was caught, and
its correction held; in the fourth run all six passed every step)". Every
number is from runs 48367695435, 48452232023, 48585448430 and 48603116245
and [the report](exp-windiff-1.md), sections 16 to 18 and 21 to 23. It stays a draft until the owner decides.

---

### Finding and fixing where Wine differs from Windows (9 and 10 December 2026)

The autopilot fixes one application at a time with remedies that already
exist. The next question was whether a machine can find where Wine behaves
differently from Windows in the first place, write the fix to Wine, and prove
it, without a person doing each step.

**What was built** ([report](reports/exp-windiff-1.md)). Small test programs
call documented Windows functions for files, paths, processes and the console,
and print what came back: 3,734 observations. The same programs run on a real
Windows Server 2025 machine in CI, under the Wine that Fedora ships and under
Wine's development version. Every difference is sorted by hand into causes:
already known to Wine's developers, new, harmless, or made by the test set-up.
A second kind of test takes random walks of 400 file operations and compares
every step with Windows. Then an AI agent wrote fixes to Wine, each with a
test in Wine's own style, and CI checked them on both sides.

What was shown:

- **It finds things that are not known.** 503 observations differ, in 65
  causes. 18 are new as far as Wine's tests and its bug archive show, 13 are
  already known (Wine's tests mark them, or a bug records them), 27 are real
  but harmless, 5 came from the test set-up, 2 are undecided. Among the new
  ones: `MoveFile` with no target deletes the file, a file opened only for
  appending can still be cut short, locks that do not stop other programs
  reading, console programs that never see Ctrl+Z as the end of input, and
  Chinese or Japanese characters taking one column in the console instead of
  two.
- **The whole loop ran four times.** In the first run, for each of the three
  smallest new causes, the new test failed on Wine without the fix, the fix
  applied, Wine rebuilt (in seconds with a cache), the observations it was
  meant to change now matched Windows (11 of them, as predicted before the
  run), none of the others got worse, and the test passed on the fixed Wine
  and on real Windows. The second run added three more fixes, again with
  predictions written first. Two of them held every step (a file's name
  after it is renamed, and environment strings with a literal percent
  sign). With all six, 14 observations match Windows, none that matched
  before stopped matching, and 16 of 17 predictions held. In one random
  walk that had already gone a different way from Windows, one step that
  had matched by coincidence no longer does.
- **The correction held.** The third run, with the corrected fix and
  predictions written before it, matched all 19 predictions: 15
  observations now match Windows, none that matched before stopped
  matching (the same single step in the diverged walk aside), every fix's
  test failed on Wine without the fixes and passed with them.
- **All six fixes passed every step.** In the fourth run every fix's test
  also passed on real Windows, with no failure in the lines the fixes
  add or change. Before it, two lines of Wine's own tests that one fix
  changes had failed on GitHub's Windows machine, because its temporary
  folder has a short 8.3 name (`RUNNER~1`) and the lines compare against
  it. The tests were given a temporary folder without a short name, with
  a prediction written first: those two lines and twelve others that had
  failed the same way would pass. They did.
- **A wrong fix was caught.** The remaining new fix (a copied file losing its
  hidden mark) applied and built, but the observation stayed different and
  its own test failed on the fixed Wine. Both were reported by the run
  itself. The evidence pointed to a fault the fix had missed: Wine cannot
  mark a read-only file hidden unless it runs as root, because it keeps
  that mark in a file property that Linux lets only someone allowed to
  write the file change. The fix was corrected, and the corrected version
  held every step in the next run.

**What is not new, and what is.** Checking Wine against Windows with the same
test program is how Wine itself has worked for twenty years: its tests must
pass on Windows, and its CI runs them on Windows machines. Random sequences of
operations compared with a reference system are a known testing technique for
file systems and kernels. AI-written Wine fixes with a test that fails before
and passes after, kept outside Wine because of its rules, appeared in at least
three public projects in 2026. What we did not find anywhere, as of 9 December
2026: random file-operation sequences checked step by step against real
Windows, a corpus of thousands of observations whose differences are sorted
against Wine's own records, and a single run that measures both the fixes and
any regressions of a patch queue against that corpus, with each fix's test
also run on Windows. The parts are known; the combination and the measurement
are what is new, as far as a search can tell.

**Limits, plainly.**

- Five of 18 new causes are fixed, and half of a sixth (4 of 17 if one of
  them, which Wine's own tests turned out to record, is counted as known);
  one of the six fixes needed a second attempt. All six are small
  behaviours of files and processes, chosen because they were tractable.
  The most valuable new cause (locks that do not lock) and one other
  (process priorities) were skipped as too large for this method. This
  shows the loop works and checks itself, not that it fixes a useful share
  of what it finds.
- One fix passed its Windows step only once the Windows machine's
  temporary folder was changed. The fix removes the "known to fail on
  Wine" mark from two lines of Wine's own tests, because they pass with
  the fix; on GitHub's Windows machine they failed in the first three runs,
  with or without the fix, because of the folder's short name. The rule
  was not changed; the test environment was, after the failure was seen
  and with a prediction written before the next run.
- The first two runs took about 36 minutes of CI time each (the third
  and fourth runs' time was not read; in the fourth, Wine's cached build
  was reused and took 34 seconds), and a fix costs seconds of rebuilding; how
  long the AI agent took to write each fix and its test was not measured,
  so "low cost" is shown only for the machines.
- The fixes stay in TUR's own queue. They are not in Wine, and Wine's
  maintainers do not accept code written by an AI model, because its copyright
  status is unsettled (Alexandre Julliard on the developers' list, 9 April
  2026; the project's guidelines were updated to say so). What TUR can offer
  Wine is the findings: what Windows does, shown by a small program. Nor are
  the fixes in TUR's image yet, which installs Fedora's Wine unchanged.
- The tests cover files, paths, processes, the environment and the console
  only. One Windows version is the reference.
- "New" means not found in Wine's tests and not found in the archive of Wine's
  bug mail by the searches listed in the report. Wine's bug tracker itself
  blocks automated reading, so a person should check before anything is
  reported upstream.
- None of the five applications TUR tests was shown to hit these differences.
  They are real differences from Windows, not fixes an application was seen to
  need.

**Next.** Turning the findings into bug reports that a person sends to
Wine (eight drafts are in the report's folder, six of them confirmed by a
test that failed on Wine and passed on Windows).
