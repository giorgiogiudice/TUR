<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Device d2: revisions of the sealed material

> **Solvers: do not read this file.**

## Revision 0 (entry added on 23 December 2026, after the fact)

- Commitment: `357e0c59824a7ee2e7022b580be2c1b6f38e5a6e856fbddba89e242e443892e7`
- The first seal, in commit d2b9aea. Used for capture run 51208232366,
  which failed.
- Replaced by revision 1 in commit 1e1a259, **before any trial**; no
  candidate existed then. The reason, from that commit: the Windows program
  took the end of a refused data phase for a success, as Wine reports it,
  and then waited for something the device never sends. It now asks the
  device for the result first. The emulator, scorer, sessions and reference
  did not change.

This entry was missing when revisions 1 and 2 were recorded below.

## Revision 1

- Commitment: `628e6f95753de35db0e8bcac8e6ffd76895aebc05b41bb98bd177561dcb4ee65`
- Used for the capture run that made the hand-off bundle, for the three
  blind trials, and for scoring run 51221503755.
- Its tarball stays in the git history (`devices/d2/sealed.tar.gpg` at
  commit 8c073e0) and can be checked against this commitment.

Run 51221503755 stays recorded as it happened: **suite not valid**;
blind-r1 16 of 16, blind-r2 15 of 16, blind-r3 16 of 16.

## Revision 2 (2026-12-23)

- Commitment: `68384037e55843d6fad9048bfd998bdbf43d38c0f599f3e84b1ad98cef2d2309`

**Made after the candidates' first scores were known**, and after their
code and that run's evidence had been read. The candidates are unchanged.

**What changed:** the scorer, and the scorer's own local test. The
emulated device, the protocol, the reference driver, both wrong drivers,
the sessions, the Windows sources and the hand-off bundle did not change.
(The "almost right" driver's own description therefore still says that it
fails four features; the scorer's list is the one that counts.)
There are still 16 features, with the same names. Outside the sealed
material, `device.json` gained `extra_unit_args`, and
`bench/score_all.py` and `bench/manifest.py` the code for it.

**Why:** the scorer draws fresh values for every run, and revision 1 did
not handle all of its own draws correctly. The rates are per scoring of
one driver.

| Fault in revision 1 | Rate | Revision 2 |
|---|---|---|
| Two checks assumed that an area of the storage was blank, and earlier checks could have written there; a correct driver then lost a feature | about 9.7 % (model of the draws) | the area is made blank first, and kept clear of the job beside it |
| A write meant to run past the end of the storage sometimes fitted; a correct driver then lost two features | 2.9 % (exact) | it always runs past the end |
| The "almost right" wrong driver was listed as failing four features, but on some draws one of its defects also shows in a fifth (`refusals`); the suite was then called not valid | 16.4 % (exact; includes the 2.9 % above) | both ways in which such a write can be refused are tried every time, as separate checks, and the expected result is exact: that driver fails five named features and passes eleven; the replay driver fails all; the reference passes all |

The first fault is why blind-r2 lost `instrument-clash` in run
51221503755: the reference driver fails that check too under the same
conditions. The third is why that run's suite was not valid.

**One test was added with knowledge of a candidate.** Every driver now
also answers a few checks on a unit with 16 MiB of storage, the largest
size; before, that size came up in 1 scoring of 14. This was added *after*
a fault in one candidate was found, while diagnosing the first run: scored
locally over many draws, and then in its code, blind-r2 reports a wrong
storage size for that unit. It is a fair requirement (the size was always in the scored
range), but it was not chosen blind, and a feature lost to it must be
reported with that remark.

Each scoring's random seed is now kept in the sealed evidence, so that its
draws can be repeated.

**Checked before sealing**, with the scorer and the emulated device in one
process (no USB, times scaled down): 300 different draws for each suite
driver, over all storage sizes from 3 to 16 MiB. In every one the
reference passed 16 of 16, the replay driver 0, and the "almost right"
driver 11, failing exactly its five features.

## Plan, stated before any result of revision 2 exists

Exactly **one** scoring run of the three unchanged candidates with
revision 2. It is reported whatever it shows, next to run 51221503755,
which keeps its results.
