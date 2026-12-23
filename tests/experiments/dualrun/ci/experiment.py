#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The dualrun experiment: a real Windows, installed "natively", started as TUR's guest and back.

    experiment.py --phase NAME --work DIR --iso WINDOWS.iso --out DIR
                  [--budget-minutes M] [--install-minutes M] [--job-started EPOCH --job-minutes M]

One phase per invocation, each its own workflow step with an upload after it (run
48440550631 lost its runner an hour into one long step and kept nothing). The phases, in
this order (PHASES; the workflow's default selection is DEFAULT_PHASES, the first eleven):

  install         the unattended installation (stand-in PC), then TUR's partition; if Windows
                  restarts when asked to shut down, it is asked again once and its own record
                  of why is collected in the restarted start
  native0         the first native start after the installation; the baseline facts, taken at
                  the agent and again once Windows has written its boot record (H10, about 180 s)
  native0b        the control for TUR's firmware entry (report 5.17): an entry as TUR's installer
                  makes it ("Fedora", TUR_ENTRY_DESCRIPTION) written into the stand-in PC's own
                  variables, first in BootOrder, pointing at Windows' own boot manager; then one
                  native start and full shutdown before any guest session. A copy of the store
                  from before is kept on the runner (never uploaded); if this start does not reach
                  the agent, the copy is put back and verified by one more native start, and the
                  trips run without the entry (write_tur_entry, Experiment.phase_native0b)
  native0c        the second control start (report 5.19): one more native start with TUR's entry first,
                  before any guest session, the same checks and the same safety net as native0b
  trip-1..trip-5  the five registered round trips of H1 (TRIP_PLAN): the disk as TUR's guest
                  in DIRECT mode (facts, Windows' disk check, shutdown or the power button,
                  detach with its count of writes outside Windows' partitions, the launcher's
                  survey and check-list), then Windows by itself. A trip whose native start
                  does not reach the agent meets H1's kill: the later trips and `states` are
                  not started; `final` still runs
  states          Fast Startup and hibernation of the real Windows against the check-list; a
                  Fast Startup volume started anyway on a layer that is thrown away; ends with
                  Windows fully shut down by itself and accepted by the check-list, or a cleaning
                  start (native start, full shutdown) runs and is recorded as such
  resume-matrix   (report 5.27; selected by name) hibernate and resume again and again (--matrix-attempts), the
                  firmware's boot order alternating between TUR's entry first and Windows' first; one row per
                  attempt in OUT/matrix.json and matrix.md, written at once; Fisher's exact test at the end
                  (ci/matrix.py); the order at entry is put back and read back
  final           Windows' disk check, chkdsk, boot records of every start, the boot partition
                  against before the first guest session, boot drivers against the baseline
  guest-hv-basic, guest-hv-full, controller   (measured in run 48592965021; selectable, not in
                  the default selection) protected sessions with the enlightenment sets, AHCI and
                  Secure Boot enforced, each thrown away

After EVERY start, once no machine runs and no view is attached, the EFI system partition's
manifest is taken, the boot configuration's objects and display orders are read from it, and
both firmware variable stores are read (boot_state): what changed since the previous snapshot
is attributed to that one start, and where TUR's entry stands in the PC's BootOrder. The
guest's store is also snapshotted as TUR wrote it, before the first guest start. The
manifests are separate small files, OUT/boot-state/NN-<start>.json; results.json and
results.md hold only the differences. In every start Windows is also asked how the start
before it ended (guestscripts.END_REASONS, read by previous_end, which splits at a resume as
well as at a start), and which devices it knows and has present (compared start by start).
For the first EARLY_FOR_S seconds of every start the screen is read every EARLY_EVERY_S
seconds (watchdog.EarlyScreens) for repair or recovery screens. Every end request's answer is
kept; a request through the agent that shows no sign of taking effect after END_SIGN_AFTER_S
is followed by the ACPI power button, a screenshot and only then the power cut (end()).

What a later phase needs is kept between invocations in WORK/vm/state.json (never under
OUT: it holds the random Windows password): the budget's end, the baseline, the last
boot-state snapshot, whether the trips were stopped, the heartbeat's last lines. OUT/results.json
and results.md are cumulative: loaded, added to, saved. The scenarios that are not phases
(faults, layers, files, integration, seamless, savedstate) can still be run with --phase NAME
from this command line; the workflow has no step for them and they have not been run in the
phased form. remoteapp never runs.

While a phase runs, ci/heartbeat.py reports outward every 2 minutes (a GitHub check run)
and writes OUT/host-monitor.jsonl every 30 s. Exit 0 when the harness ran, whatever it
found; exit 1 when the harness itself failed (a Python exception in the phase).

A phase's status in results.json (phases.*.status) is "ran" only when the phase did what it is
for, whatever it found. A phase that refused or returned before its work says so instead
("refused: ...", "not run: ..."; Experiment.did_not_do_its_work), with exit 0 as before: the later
phases and the uploads depend on it. A phase is made of named parts (ci/parts.py: done, failed or
not done); one part asked for and not done, and the status is "not done: <parts>". The workflow's
last step (ci/outcome.py) turns the run red when a selected phase's status is anything but "ran".

Runs on one CI runner, never on a development machine. The Windows is
Microsoft's evaluation medium (tests/experiments/dualrun/README.md says how
it is obtained and what is never kept). Two virtual machine configurations
share one raw disk image:

  pc     stands in for the person's computer: the disk as a plain file on an
         emulated NVMe controller, its own firmware variables, SMBIOS
         strings, TPM and network address. Windows is installed here and
         "starts natively" here.
  guest  stands in for TUR's guest: the same disk attached as a loop device
         and given through tur-dualrun's device-mapper view (or a layer over
         it), its own firmware variables rebuilt before every start as a
         mirror of the PC's with BootNext = Windows' entry (report 5.19, arm
         A), other SMBIOS strings unless carried, another TPM or none, Hyper-V
         enlightenments, no sleep states, -no-reboot.

Both are QEMU/KVM. Nothing here is a bare-metal result.

Every phase is independent after the installation and records what it
saw; a failure is a finding, the next phase still runs. Results go to
OUT/results.json as they are produced, and OUT/results.md with every save.

Time is bounded at four levels: the installation (--install-minutes), the
whole harness (--budget-minutes, also cut to 25 minutes before the job's
own limit; its end is computed once, by the first phase, and kept in the
state file), each phase (its workflow step's limit, PHASE_MINUTES, less
PHASE_MARGIN_MINUTES so that the phase ends itself before GitHub stops the
step), and every single wait inside a phase (winvm.DEADLINE: no wait for
the agent, a script or a shutdown runs past the phase's end). While it
waits for the agent, a watchdog (ci/watchdog.py) samples disk, processor and
screen every minute into the start's timeline.jsonl and stops a start that
is dead instead of slow. Scenario `remoteapp` (Remote Desktop) is never run:
the owner's licence decision of 16 November 2026 (report section 2.1).
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import pathlib
import random
import re
import shutil
import string
import struct
import subprocess
import sys
import time
import traceback

HERE = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "ci"))
sys.dont_write_bytecode = True

import cleanup as cleanup_mod  # noqa: E402
import clock  # noqa: E402
import guestscripts as gs  # noqa: E402
import heartbeat  # noqa: E402
import matrix  # noqa: E402
import stallcpu  # noqa: E402
import watchdog  # noqa: E402
import winvm  # noqa: E402
from dualrunlib import ntfs, ovmfvars, qemu  # noqa: E402
from dualrunlib.qmp import QmpError  # noqa: E402
from parts import DONE, FAILED, NOT_DONE, Parts, missing  # noqa: E402
from winvm import Agent, AgentError, Machine  # noqa: E402

LAUNCHER = str(HERE / "tur-dualrun")
os.environ["MTOOLS_SKIP_CHECK"] = "1"      # mtools' geometry check does not apply to partitions
MIB = 1024 * 1024
GIB = 1024 * MIB

PC_IDENTITY = {
    "manufacturer": "Example Computers", "product": "Deskbox 5", "version": "1.0", "serial": "PC-SN-0001",
    "uuid": "11111111-2222-3333-4444-555555555555", "sku": "DB5", "family": "Deskbox",
    "board_manufacturer": "Example Computers", "board_product": "DB5-MB", "board_version": "A1",
    "board_serial": "MB-SN-0001", "chassis_manufacturer": "Example Computers", "chassis_serial": "CH-SN-0001",
    "bios_vendor": "Example Firmware", "bios_version": "F.10", "bios_date": "03/14/2024",
}
PC_DISK_SERIAL, PC_MAC = "PCNVME0001", "52:54:00:aa:00:01"
GUEST_IDENTITY = {"uuid": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"}
GUEST_DISK_SERIAL, GUEST_MAC = "TURGUEST0001", "52:54:00:bb:00:02"

# The machines' sizes, also used by ci/preflight.py (its memory check and its QEMU starts).
# Run 48440550631 gave the stand-in PC 4 processors and 8 GiB on a host of 4 and 16 and lost
# its runner; now the host keeps a processor and most of its memory. Windows 11 needs 2 and 4 GiB.
PC_CPUS, PC_MEMORY_MB = 3, 6144
GUEST_CPUS, GUEST_MEMORY_MB = 2, 4096
HOST_RESERVE_MB = 4096          # what the host must keep beside the stand-in PC (preflight's memory check)

# The phased run, in this order. A phase's limit in minutes is its workflow step's timeout-minutes
# (.github/workflows/exp-dualrun.yml; ci/test_phases.py checks that the two agree). From the
# measured minutes of run 48592965021 (results.json phases.*.minutes) with margins:
#   install   20.5 measured, of which Setup 12: --install-minutes 45 (default) + 20 = 65
#   native0   2.8, plus about 1.5 kept running for Windows' boot record and two snapshots: 8
#   trip-N    guest-plain 2.2 + native1 1.4 = 3.6, plus the disk check, two snapshots, the survey
#             and (trip 5) the boot record: about 4.5 to 6; a guest that never answers costs at
#             most TRIP_GUEST_TIMEOUT_S before the native start: 10
#   states    never run: six starts at about 1.5 to 2.5 each, a hibernation, a resume: 19
#   final     2.5, plus a snapshot: 8
#   guest-hv-basic 1.0, guest-hv-full 1.1, controller 1.5 (two sessions): 8, 8, 12
# The limits are ceilings, not estimates: a trip that runs out of time stops the trips after it (it
# cannot be told from a Windows that no longer starts), which would waste a run, while a loose limit
# costs nothing unless something hangs. So: native0 10, a trip 15, states 30, final 10.
# native0b (never run): the entry written and read back (a second), two snapshots, one native start as
# native-1 to native-5 of run 48619184277 (agent 42.7 to 48.8 s, 20 s, facts, shutdown 11 to 15 s):
# about 2.5 minutes. Its worst case is the safety net: the start waits NATIVE_TIMEOUT_S (240 s) and the
# power button (90 s), a snapshot, the copy is put back, and one more native start may wait as long
# again: about 12.5 minutes, so 18 (the phase ends itself at 15, PHASE_MARGIN_MINUTES).
# native0b measured 1.9 minutes in run 48649937193 (agent 45.2 s), against its 18.
# native0c (report 5.19, the second control start; never run): the same start as native0b without the write,
# so about 2 minutes. Its limit is sized from the safety net, as native0b's, but without native0b's slack: the
# start waits at most NATIVE_TIMEOUT_S (240 s), the power button 90 s, a snapshot (about 10 s), the copy put back,
# the verifying start at most 240 s more, 20 s, facts, a shutdown (12 s) and a snapshot: about 11 minutes; with
# PHASE_MARGIN_MINUTES (3) that is 14, so 15. In the worst case the verifying start is cut by the phase's own end;
# the store from before is back by then (it is put back before that start), so the trips run without the entry.
# Default selection: 65 + 10 + 18 + 15 + 5 x 15 + 30 + 10 = 223, inside the default budget 240 (job 270).
# All fourteen: 251, inside the budget option 315 (job 345), no longer inside 240. PHASE_MARGIN_MINUTES of each
# limit is kept for the phase to end itself; the minutes the guard and upload steps take between phases are not
# in these limits (seconds each), and final's limit is kept back from every phase before it (final_reserve_minutes).
# states (30): measured 10.9 in run 48649937193, including a power cut 181.7 s after the shutdown request and a
# cleaning start; the forced shutdown after exit 1271 (end()) and the guest at its lock screen (about 3 to 4.5
# minutes, states_locked_guest) keep it near 12 to 15 of the 27 it may use.
# The separating run (report 5.22, 5.23): states-a with TUR's stand-in entry first, swap (Windows' own entry
# first, TUR's second, written as native0b writes and checked by one native start with native0b's safety net),
# states-b with Windows' entry first, then the guest at its lock screen as its own phase. Sizes from run
# 48674813843 (AMD EPYC 7763, the slower host): states took 21.9 minutes there with a Fast Startup shutdown that
# hung (power cut at 481.8 s) and a resume that stalled (248.9 s without the agent, then 90 s of power button).
# In these two passes every such wait ends after SEPARATING_WAIT_S with the evidence taken (the hang is a known
# outcome now), so one pass takes about 11 to 14 minutes when nothing hangs and about 21 when both hang; the same
# 30 as `states` (the same code, the same limits; it ends itself at 27). swap: one native start, about 2.5;
# its safety net about 11; 15, as native0c. locked-guest: a protected guest start (32.7 s on that host), 20 s,
# the lock, at most 120 s of power button, then `shutdown` (1271, then /f, at most 300 s), the discard and a
# snapshot: about 4 to 5, worst about 9; 12 (it ends itself at 9).
# Separating selection: 65 + 10 + 18 + 30 + 15 + 30 + 12 + 10 = 190, inside the default budget 240 (job 270).
# resume-matrix (report 5.27): see MATRIX_* below. Its attempts and its restoring take at most MATRIX_TOTAL_MINUTES (110)
# from its start, by its own clock; the step's limit is 120. Its selection: 65 + 10 + 120 + 10 = 205 of the default 240.
PHASES = ["install", "native0", "native0b", "native0c", "trip-1", "trip-2", "trip-3", "trip-4", "trip-5", "states",
          "states-a", "swap", "states-b", "locked-guest", "resume-matrix", "final", "guest-hv-basic", "guest-hv-full",
          "controller"]
# The workflow's selection when its input `phases` is empty: arm A's eleven, unchanged.
DEFAULT_PHASES = ["install", "native0", "native0b", "native0c", "trip-1", "trip-2", "trip-3", "trip-4", "trip-5",
                  "states", "final"]
# Dispatched by naming them in `phases` (report 5.23).
SEPARATING_PHASES = ["install", "native0", "native0b", "states-a", "swap", "states-b", "locked-guest", "final"]
MATRIX_PHASES = ["install", "native0", "resume-matrix", "final"]
PHASE_MINUTES = {"native0": 10, "native0b": 18, "native0c": 15, "trip-1": 15, "trip-2": 15, "trip-3": 15,
                 "trip-4": 15, "trip-5": 15, "states": 30, "states-a": 30, "swap": 15, "states-b": 30,
                 "locked-guest": 12, "resume-matrix": 120, "final": 10, "guest-hv-basic": 8, "guest-hv-full": 8,
                 "controller": 12}
# The phases that carry report 5.22's extra instruments (wait_screen, stall_poke, BOOTSTAT.DAT per snapshot).
INSTRUMENTED_PHASES = {"states-a", "swap", "states-b", "locked-guest", "resume-matrix"}
AGENT_LOG_MOST = 20000          # characters of TUR's agent's own log kept per reading
NO_AGENT_BUTTON_S = 90          # a start without an agent gets the power button this long, then the power cut
SEPARATING_WAIT_S = 180         # states-a/states-b: an end request or a resume is given up after this long
# The resume matrix (report 5.27). One attempt: the entry order written, a cold native start (about 52 s to the agent in
# run 51222898415), MATRIX_SETTLE_S, `shutdown /h` (7 s), the disk read, the power-on (42 s to the agent), a shutdown
# (33 s, locked), the disk read: about 3 minutes. An attempt whose resume stalls: 180 s of waiting, 10 of registers,
# 25 of screens and a key, 90 of power button, the cut, a cleaning start: about 8. The clock that bounds it all:
# no wait of an attempt runs past MATRIX_ATTEMPT_MOST_MINUTES; no attempt starts with less than
# MATRIX_ATTEMPT_LEAST_MINUTES left; attempts end MATRIX_CLOSING_MINUTES before MATRIX_TOTAL_MINUTES, which covers a
# last shutdown's END_GRACE_SECONDS, the power cut, the order put back and the last snapshot. If all sixteen stalled,
# about twelve would fit: six of each order.
# With the history `fast-startup` there is one start more: 89 s (a start, MATRIX_SETTLE_S, the Fast Startup shutdown,
# the disk read), 72 s (the start from it, MATRIX_SETTLE_S, the hibernation, the disk read), 86 s (the resume, its
# record, the shutdown, the disk read): 247 s, about 4.1 minutes; sixteen take 66 and the setup up to 3. An attempt whose
# resume stalls: 89 + 72 + 325 + 65 (a cleaning start) = 551 s, about 9.2. If one order always stalls, fifteen fit; if
# every resume stalls, eleven (six and five: too few for "ran").
# Measured in run 51242775389, with report 5.30's additions (Windows' stop errors read once or twice an attempt, 1 to 2 s,
# up to 20 after a restart; the machine's state at a good resume, 1 to 2 s, at most 15; at a stall, a few more): a good
# attempt 234 s, one whose Windows crashes at the shutdown 306, a stalled resume 542, a stalled start from Fast Startup
# with its cleaning start 475, a silent agent about 275 with the second channel and 570 without; the setup 2 minutes.
# Sixteen: 64 minutes if all is well, 82 with the last run's mixture, 84 if every one crashes. If every second one stalls
# and the others crash, 14 fit; if every one stalls, 11 (too few for "ran"). The limits below did not have to change.
MATRIX_ATTEMPTS = (4, 8, 12, 16)
MATRIX_TOTAL_MINUTES = 110
MATRIX_CLOSING_MINUTES = 4
MATRIX_ATTEMPT_MOST_MINUTES = {matrix.COLD: 14, matrix.FAST: 16}        # the longer one: a recovery AND a stall fit
MATRIX_ATTEMPT_LEAST_MINUTES = 9
MATRIX_WAIT_S = 180             # a cold start's or a resume's agent, a hibernation, a shutdown
MATRIX_SETTLE_S = 15            # as `states` before its hibernation
RESUME_FIRST_ASK_S = 20         # a resumed agent does not announce itself: it is asked from here on (40 before report 5.32)
RESUME_ASK_TIMEOUT_S = 4        # up to 40 s after the start; the early screen samples (every 5 s) go on between
SECOND_CHANNEL_AFTER_S = 75     # the agent silent this long: it is asked on the second serial port (report 5.30)
# The clock run (report 5.32): phase resume-matrix with --clock-conditions, instead of the matrix. One attempt: a cold start
# (44 to 49 s to the agent in run 51268409935), MATRIX_SETTLE_S, the Fast Startup shutdown (12), the disk read (3), the start
# from it (31 to 34), its record (5), a shutdown (10), the disk read: about 136 s. One that stalls: 317 (120 of waiting, 45 of
# registers, screens, a key and a short power button, the cut, a cleaning start of 70). The setup is up to 2.5 minutes. Twelve:
# 30 minutes if all is well, 35 to 41 with 2 to 4 stalls. It ends itself CLOCK_TOTAL_MINUTES after its start: the
# twelfth still starts if up to seven of the eleven before it stalled.
CLOCK_TOTAL_MINUTES = 60
CLOCK_CLOSING_MINUTES = 3
CLOCK_ATTEMPT_MOST_MINUTES = 9
CLOCK_ATTEMPT_LEAST_MINUTES = 6
CLOCK_RETURN_WAIT_S = 120       # good ones took at most 34.2 s; a stall is judged on STALL_WINDOW_S (90) of one picture
CLOCK_BUTTON_S = 10             # the power button was never obeyed by a stalled start (eight of eight): not 90 s again
CLOCK_LINE_S = 5                # between the two readings of the interrupt lines
MATRIX_GIVE_UP_AFTER = 3        # attempts in a row that measured nothing: the harness, not Windows, is the matter
STATES_PARTS = ["prepare", "fast-startup-shutdown", "guest-started-anyway", "start-after-fast-startup", "hibernate",
                "resume", "shutdown-after-resume", "left-shut-down-cleanly"]
SILENT = "silent"               # inside a part: Windows was running and TUR's agent did not answer (watchdog.SILENT)
WAIT_SCREEN_EVERY_S = 30        # a screenshot while an end, a hibernation or a resume is waited for
BOOTSTAT = "EFI/Microsoft/Boot/BOOTSTAT.DAT"
INSTALL_DEFAULT_MINUTES = 45    # the workflow's default install_minutes (Setup took 12 in run 48592965021)
INSTALL_EXTRA_MINUTES = 20      # the install step's limit: --install-minutes plus this (sign-in, facts, shutdown, partition)
INSTALL_NEEDS_MINUTES = 30      # the installation is not started with less of the budget left
PHASE_MARGIN_MINUTES = 3        # a phase ends itself this long before its step's limit
END_GRACE_SECONDS = 120         # a clean shutdown may use this much of that margin (rather than cut the power)

# H1's round trips as registered before any run: README H1 asks for at least five native->guest->native
# trips; report section 5.1 (the plan written with the registration) fixes trips 1 and 2 without the
# PC's identity, 3 to 5 with it carried, trip 5 without a TPM, and the guest closed by Windows' own
# shutdown or by the ACPI power button from the host. Odd trips: shutdown; even trips: power button.
TRIP_PLAN = {1: ("generic", "guest"), 2: ("generic", "guest"), 3: ("carried", "guest"),
             4: ("carried", "guest"), 5: ("carried", "none")}
# NOT registered: the enlightenments. Trip 1 as guest-plain of run 48592965021 (none, no memory device),
# so the two runs compare; trips 2 to 5 the full set with Hyper-V's memory device, as guest-hv-full,
# which that run showed to start. Recorded in every trip's record.
TRIP_HYPERV = {1: "none", 2: "full", 3: "full", 4: "full", 5: "full"}
TRIP_GUEST_TIMEOUT_S = 180      # guest starts reached the agent in 20.7 to 41.4 s in run 48592965021
NATIVE_TIMEOUT_S = 240          # native starts: 33.5 to 43.9 s
POWER_BUTTON_WAIT_S = 120       # then Windows is asked to shut down itself, rather than cut the power
# Windows writes its boot record (Diagnostics-Performance 100) after the start has settled: run
# 48592965021's restarted installation start (boot 93.3 s) wrote it 107 s after it began, and native-1,
# shut down about 80 s after QEMU started, has none. Starts whose record H10 compares are kept running
# until QEMU has run this long: native-0, guest-2 and native-2 (a guest with the enlightenments and the
# native start after it; report 5.17), native-5, native-final.
BOOT_RECORD_AFTER_S = 180
BOOT_RECORD_TRIPS = {2: ("guest", "native"), 5: ("native",)}
# An end request through the agent (shutdown, Fast Startup shutdown, hibernation) that shows no sign of
# taking effect this long after it was sent is followed by the ACPI power button, POWER_BUTTON_AFTER_REQUEST_S
# of waiting, a screenshot, and only then the power cut. Run 48619184277: every end through the agent or the
# power button was over in 5 to 15 s except the installation's shutdown (208.8 s, Windows visibly going
# down) and the shutdown after the resume (never; cut after 421 s). The signs looked for at that moment
# (any one is enough):
#   outside   QEMU has exited; the screen reads as going down (GOING_DOWN);
#   inside    the agent no longer answers a liveness probe (Windows ends the session's processes early in
#             a shutdown).
# With a sign, the wait goes on to the request's own limit (420 s, as before), then the power button;
# without one (QEMU runs, the agent answers, the screen does not say it is going down), the power button
# at once, and Windows' own record since the request is read through the agent first (User32 1074,
# Kernel-Power 109). Worst case per end: 120 + at most 70 (the probe: 10 s for the agent, a screenshot
# read in at most 30 s, 30 s for the record) + 60 + a screenshot, about 4.5 minutes without a sign;
# 420 + 60 + a screenshot, about 8.5 minutes, with one. Every wait is cut to the phase's end (winvm.DEADLINE,
# END_GRACE_SECONDS past it), after which only the screenshot and the power cut remain.
END_SIGN_AFTER_S = 120
POWER_BUTTON_AFTER_REQUEST_S = 60
GOING_DOWN = re.compile(r"shutting down|restarting|signing out|logging off|getting windows ready|don.?t turn off"
                        r"|working on updates|hibernating")
# TUR's own firmware entry on a real PC: today shim's fallback creates it, named "Fedora", first in
# BootOrder, for \EFI\fedora\shimx64.efi (ADR-0013, ADR-0018). Phase native0b writes an entry with that
# description, first, but pointing at Windows' own boot manager so that every start still reaches Windows.
TUR_ENTRY_DESCRIPTION = "Fedora"
# Report 5.19, arm A: the guest's store is rebuilt before every guest start as a mirror of the PC's, started
# through BootNext, and QEMU runs the guest with -no-reboot. A restart asked for inside the guest then ends QEMU
# (SHUTDOWN reason "guest-reset"); the harness records it, rebuilds the store and starts again, at most this
# many times per session; one more fails the phase, with the evidence (restart_guest).
GUEST_RESTARTS_MAX = 2
GUEST_RESET = "guest-reset"
# `shutdown` answers 1271 ("The machine is locked and cannot be shut down without the force option") on a
# locked Windows (state-resume of run 48649937193). That answer is kept as the measurement; then the same
# request is sent once more with /f, and its answer and how long Windows then took are kept too (_ask_end).
LOCKED_EXIT = 1271
LOCKED_GUEST_NEEDS_MINUTES = 6  # states_locked_guest: a protected guest start, the lock, the power button
# Scenarios of the earlier single-step design: reachable with --phase NAME, not wired into the workflow.
ESTIMATE_MINUTES = {
    "faults": 30, "layers": 40, "files": 12, "integration": 14, "seamless": 12, "remoteapp": 16, "savedstate": 14,
}
OPTIONAL_PHASES = ["faults", "layers", "files", "integration", "seamless", "savedstate"]
# Never run, whatever is asked: no Remote Desktop (the owner's licence decision).
ALWAYS_EXCLUDED = {"remoteapp"}
# The job's own limit must leave this much after the harness stops: cleanup and the evidence's upload.
JOB_RESERVE_MINUTES = 25
# What a later phase needs, between invocations. Never under OUT: it holds the Windows password.
STATE_NAME = "state.json"


def load_state(vm: pathlib.Path) -> dict:
    try:
        return json.loads((vm / STATE_NAME).read_text())
    except (OSError, ValueError):
        return {}


def save_state(vm: pathlib.Path, state: dict) -> None:
    """Replace the state file atomically, readable by this user only."""
    vm.mkdir(parents=True, exist_ok=True)
    temporary = vm / (STATE_NAME + ".new")
    fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w") as handle:
        json.dump(state, handle, indent=1, default=str)
        handle.write("\n")
    os.replace(temporary, vm / STATE_NAME)


def phase_limit_minutes(name: str, install_minutes: float) -> float:
    if name == "install":
        return install_minutes + INSTALL_EXTRA_MINUTES
    return PHASE_MINUTES.get(name) or ESTIMATE_MINUTES.get(name, 30) + 10


def final_follows(name: str, selected: str | None = None) -> bool:
    """Whether phase `final` runs after `name` in this job (the workflow's PHASES_SELECTED, else PHASES)."""
    names = [n for n in (selected if selected is not None else os.environ.get("PHASES_SELECTED", "")).split(",") if n]
    order = names or PHASES
    if name == "final" or "final" not in order:
        return False
    return name not in order or order.index(name) < order.index("final")


def final_reserve_minutes(name: str) -> float:
    """What every phase before `final` leaves of the budget for it: final's own limit."""
    return PHASE_MINUTES["final"] if final_follows(name) else 0


def parse_utc(text) -> float | None:
    """Seconds since the epoch of an ISO time as Windows prints it ('2026-12-10T16:44:39.5000000Z'), to the second."""
    try:
        import calendar
        return float(calendar.timegm(time.strptime(str(text)[:19], "%Y-%m-%dT%H:%M:%S")))
    except (ValueError, TypeError):
        return None


RESUMES = {"0x1": "resume from Fast Startup (boot type 0x1)", "0x2": "resume from hibernation (boot type 0x2)"}
UNEXPECTED = {"Kernel-Power/41", "EventLog/6008", "WER-SystemErrorReporting/1001", "BugCheck/1001"}


def boot_type_of(event: dict) -> str | None:
    """The boot type Kernel-Boot 27 states ('0x0' a full start, '0x1' from Fast Startup, '0x2' a resume)."""
    found = re.search(r"boot type was (0x[0-9a-f]+)", str(event.get("m") or "").lower())
    return found.group(1) if found else None


def request_kind(message: str) -> str:
    """What a User32 1074 asked for: 'restart', 'power off', 'shut down' (shutdown.exe's /s: "initiated the
    shutdown of ... Shutdown Type: shutdown"; run 48619184277 printed it as "other", anomaly 6) or 'other'."""
    low = str(message or "").lower()
    if "shutdown type: restart" in low or "initiated the restart" in low:
        return "restart"
    if "shutdown type: power off" in low or "initiated the power off" in low:
        return "power off"
    if "shutdown type: shutdown" in low or "initiated the shutdown of" in low:
        return "shut down"
    return "restart" if "restart" in low else "power off" if "power off" in low else "other"


def previous_end(record: dict, now: float | None = None) -> dict:
    """How the start before this one ended, by Windows' own record (guestscripts.END_REASONS).

    Windows' log is cut into segments, each beginning where a start or a resume begins:
      a start    Kernel-General 12 ("the operating system started");
      a resume   Kernel-Boot 27 with boot type 0x1 (from Fast Startup) or 0x2 (from hibernation); its
                 segment begins at the Kernel-Power 107 ("resumed from sleep") just before it (in run
                 48619184277 its time lies a second after the 42, not at the resume itself), so the 42
                 ("entering sleep") stays with the segment that ended in it.
    Windows' boot time (LastBootUpTime) does not change across a resume, so it cannot be the cut (run
    48619184277 read the start after a Fast Startup shutdown and the one after a hibernation against
    the full shutdown before them, anomaly 3). This start is the last segment; if that is a start whose
    Kernel-General 12 lies more than 120 s from Windows' boot time, its own 12 was not found and the
    cut falls back to the boot time. The segment before it says how it ended (a request, a clean stop,
    entering sleep); this start's own 41/6008/1001 say it was unexpected. Events dated after the moment
    of reading (`now`, else the record's own `now`, Windows' clock) are dropped: a start during Setup,
    with Windows' clock off, is dated hours after the run in every record (anomaly 8). A pure function
    of the record (ci/test_phases.py, also against the end records of run 48619184277)."""
    boot = parse_utc(record.get("boot"))
    if now is None:
        now = parse_utc(record.get("now"))
    timed = sorted((e for e in record.get("events") or [] if parse_utc(e.get("t")) is not None),
                   key=lambda e: parse_utc(e["t"]))
    events = [e for e in timed if now is None or parse_utc(e["t"]) <= now + 60]
    future = [f"{e.get('t', '')[:19]} {e.get('p')}/{e.get('id')}" for e in timed if e not in events]
    if boot is None:
        return {"verdict": "not known: Windows did not say when this start began", "events": len(events)}
    key = lambda e: f"{e.get('p')}/{e.get('id')}"
    marks: list[tuple[int, str]] = []          # (index where the segment begins, what began it)
    for i, e in enumerate(events):
        if key(e) == "Kernel-General/12":
            marks.append((i, "start"))
        elif key(e) == "Kernel-Boot/27" and boot_type_of(e) in RESUMES:
            begin, floor = i, marks[-1][0] if marks else -1
            for j in range(i - 1, floor, -1):
                if key(events[j]) == "Kernel-Power/107":
                    begin = j
                    break
                if key(events[j]) == "Kernel-Power/42":
                    break
            marks.append((begin, RESUMES[boot_type_of(e)]))
    if marks and not (marks[-1][1] == "start" and abs(parse_utc(events[marks[-1][0]]["t"]) - boot) > 120):
        split, this_start = marks[-1][0], marks[-1][1]
        previous = marks[-2][0] if len(marks) > 1 else None
    else:
        split = next((i for i, e in enumerate(events) if parse_utc(e["t"]) >= boot - 1), len(events))
        this_start = "start (its own record not found: cut at Windows' boot time)"
        previous = max((i for i, _ in marks if i < split), default=None)
    now_events = events[split:]
    window = events[previous + 1:split] if previous is not None else events[:split]
    seen_now = {key(e) for e in now_events}
    seen_before = {key(e) for e in window}
    requests = [str(e.get("m", "")) for e in window if key(e) == "User32/1074"]
    out = {"this_start": this_start,
           "requested": [m[:200] for m in requests],
           "clean_stop_recorded": bool(seen_before & {"EventLog/6006", "Kernel-General/13"}),
           "sleep_recorded": "Kernel-Power/42" in seen_before,
           "unexpected_recorded": sorted(seen_now & UNEXPECTED),
           "boot_type": next((e.get("m", "")[:120] for e in now_events if key(e) == "Kernel-Boot/27"), None),
           "licence_monitor": [e.get("m", "")[:200] for e in events if "WLMS" in str(e.get("p"))][-3:],
           "events": len(events)}
    if future:
        out["dropped_as_after_reading"] = future[:5]
    kinds = [request_kind(m) for m in requests]
    asked = f", asked: {', '.join(kinds)}" if kinds else ""
    if out["unexpected_recorded"]:
        verdict = "unexpected: " + ", ".join(out["unexpected_recorded"])
    elif out["sleep_recorded"] and not out["clean_stop_recorded"]:
        verdict = {RESUMES["0x1"]: "Fast Startup shutdown", RESUMES["0x2"]: "hibernation"}.get(
            this_start, "sleep or hibernation") + asked
    elif out["clean_stop_recorded"] or requests:
        verdict = "clean" + (asked or ", no request recorded")
    else:
        verdict = "not recorded"
    out["verdict"] = verdict
    return out


def _boot_order(value: bytes | None) -> list[int]:
    value = value or b""
    return list(struct.unpack(f"<{len(value) // 2}H", value[:len(value) // 2 * 2]))


def verify_tur_entry(data: bytes, before: dict, number: str, expected: bytes) -> list[str]:
    """What is wrong with a store that should hold `before` plus TUR's entry first in BootOrder ([] = nothing).
    Read with the harness's own reader (dualrunlib/ovmfvars.py)."""
    try:
        now = ovmfvars.current(data)
    except Exception as error:  # noqa: BLE001
        return [f"the store cannot be read back: {type(error).__name__}: {error}"[:200]]
    problems = []
    name = f"Boot{number}"
    if now.get(name) != expected:
        problems.append(f"{name} is not there with the value written")
    order, old = _boot_order(now.get("BootOrder")), _boot_order(before.get("BootOrder"))
    if not order or order[0] != int(number, 16):
        problems.append(f"{name} is not first in BootOrder")
    if order[1:] != [n for n in old if n != int(number, 16)]:
        problems.append("the rest of BootOrder is not as before")
    changed = sorted(k for k, v in before.items() if k != "BootOrder" and now.get(k) != v)
    # BootOrder itself is new in a store that never had one (the firmware's blank template: run 48646976259's
    # preflight refused its own correct write for this); its content is checked above.
    added = sorted(set(now) - set(before) - {name, "BootOrder"})
    if changed or added:
        problems.append(f"other variables differ: changed {changed[:5]}, added {added[:5]}")
    return problems


def write_tur_entry(path: pathlib.Path, esp: dict, description: str = TUR_ENTRY_DESCRIPTION) -> dict:
    """TUR's entry in a firmware variable store, first in BootOrder, pointing at Windows' boot manager on
    the EFI system partition `esp` (index, part_guid, first_lba, sectors): the launcher's own writer
    (ovmfvars.add_windows_entry, as for the guest's entry), here with TUR's description.

    Written to memory first and checked; then to a new file that replaces the store atomically; then
    read back from the file and checked again. If either check fails the store is left (or put back) as
    it was, and the record says why. Never raises for a store it cannot change. Used by phase native0b
    and by ci/preflight.py (on a blank copy of the firmware's template)."""
    record: dict = {"description": description, "points_at": ovmfvars.BOOTMGFW, "written": False}
    try:
        original = path.read_bytes()
        before = ovmfvars.current(original)
        data = bytearray(original)
        number = ovmfvars.add_windows_entry(data, esp["index"], esp["part_guid"], esp["first_lba"], esp["sectors"],
                                            description=description)
        expected = ovmfvars.load_option(description, esp["index"], esp["part_guid"], esp["first_lba"], esp["sectors"])
    except Exception as error:  # noqa: BLE001  (ovmfvars.VarsError: not a store, or full)
        record["error"] = f"not written: {type(error).__name__}: {error}"[:300]
        return record
    record.update(number=number, value_sha256=hashlib.sha256(expected).hexdigest()[:16],
                  boot_order_before=[f"{n:04X}" for n in _boot_order(before.get("BootOrder"))])
    problems = verify_tur_entry(bytes(data), before, number, expected)
    if problems:
        record["error"] = "not written: the change made in memory is not as intended: " + "; ".join(problems)
        return record
    temporary = path.with_name(path.name + ".new")
    try:
        with open(temporary, "wb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
        problems = verify_tur_entry(path.read_bytes(), before, number, expected)
    except OSError as error:
        problems = [f"{type(error).__name__}: {error}"[:200]]
    if problems:
        try:
            path.write_bytes(original)
            record["put_back"] = path.read_bytes() == original
        except OSError as error:
            record["put_back"] = f"failed: {error}"[:200]
        record["error"] = "written, but not as intended when read back: " + "; ".join(problems)
        return record
    record["written"] = True
    record["verified"] = "read back from the file with dualrunlib/ovmfvars.py: the entry, first in BootOrder, nothing else changed"
    record["boot_order_after"] = ovmfvars.boot_entries(path.read_bytes())["boot_order"]
    return record


def write_boot_order(path: pathlib.Path, order: list[str], remove: tuple | list = ()) -> dict:
    """A new BootOrder (`order`, four-digit numbers) in a firmware variable store, with write_tur_entry's care
    (phase swap, report 5.22): every number must name an entry of the store and every entry of the old order
    must be in the new one; checked in memory, written to a new file that replaces the store atomically, read
    back and checked again (BootOrder as asked, every other variable as before, none added or removed); if
    either check fails the store is left (or put back) as it was. Never raises for a store it cannot change.
    `remove`: entries of the old order that are deleted with it (the resume matrix takes away TUR's stand-in entry if
    it wrote it itself)."""
    record: dict = {"order_asked": list(order), "written": False}
    if remove:
        record["removed"] = list(remove)
    gone = {f"Boot{n}" for n in remove}
    try:
        original = path.read_bytes()
        before = ovmfvars.current(original)
        old = [f"{n:04X}" for n in _boot_order(before.get("BootOrder"))]
        record["boot_order_before"] = old
        missing = [n for n in order if f"Boot{n}" not in before]
        if missing or sorted([*order, *remove]) != sorted(old):
            record["error"] = (f"not written: the new order must hold exactly the old one's entries "
                               f"(old {old}, asked {order}, without an entry: {missing})")
            return record
        value = struct.pack(f"<{len(order)}H", *[int(n, 16) for n in order])
        data = bytearray(original)
        ovmfvars.set_variable(data, "BootOrder", value)
        for name in gone:
            ovmfvars.delete_variable(data, name)
    except Exception as error:  # noqa: BLE001  (ovmfvars.VarsError: not a store, or full)
        record["error"] = f"not written: {type(error).__name__}: {error}"[:300]
        return record

    def problems_of(data: bytes) -> list[str]:
        try:
            now = ovmfvars.current(data)
        except Exception as error:  # noqa: BLE001
            return [f"the store cannot be read back: {type(error).__name__}: {error}"[:200]]
        found = []
        if now.get("BootOrder") != value:
            found.append(f"BootOrder is not {order}")
        found += [f"{name} is still there" for name in gone if name in now]
        others = sorted(k for k in set(now) | set(before)
                        if k != "BootOrder" and k not in gone and now.get(k) != before.get(k))
        if others:
            found.append(f"other variables differ: {others[:5]}")
        return found

    problems = problems_of(bytes(data))
    if problems:
        record["error"] = "not written: the change made in memory is not as intended: " + "; ".join(problems)
        return record
    temporary = path.with_name(path.name + ".new")
    try:
        with open(temporary, "wb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
        problems = problems_of(path.read_bytes())
    except OSError as error:
        problems = [f"{type(error).__name__}: {error}"[:200]]
    if problems:
        try:
            path.write_bytes(original)
            record["put_back"] = path.read_bytes() == original
        except OSError as error:
            record["put_back"] = f"failed: {error}"[:200]
        record["error"] = "written, but not as intended when read back: " + "; ".join(problems)
        return record
    record.update(written=True, boot_order_after=ovmfvars.boot_entries(path.read_bytes())["boot_order"],
                  verified="read back from the file: BootOrder as asked, every other variable as before")
    return record


def tur_entry_status(digest: dict | None, tur: dict | None) -> dict | None:
    """Where TUR's entry stands in a store's digest (Experiment.vars_digest): whether it still exists with the
    value written, its position in BootOrder, and what is first."""
    if not tur or not tur.get("number") or not digest or "variables" not in digest:
        return None
    number = tur["number"]
    entries = (digest.get("boot") or {}).get("entries") or {}
    order = (digest.get("boot") or {}).get("boot_order") or []
    status = {"number": number, "exists": f"Boot{number}" in digest["variables"],
              "same_value": digest["variables"].get(f"Boot{number}") == tur.get("value_sha256"),
              "position": order.index(number) if number in order else None, "of": len(order),
              "first": f"{order[0]} {entries.get(order[0], {}).get('description')}" if order else None}
    elsewhere = sorted(n for n, e in entries.items() if e.get("description") == tur.get("description") and n != number)
    if elsewhere:
        status["same_description_also_in"] = elsewhere
    if tur.get("stage") in ("restored", "not written"):
        status["note"] = f"the harness {'removed it' if tur['stage'] == 'restored' else 'never wrote it'}"
    return status


class BudgetExhausted(Exception):
    """The time budget ran out inside a scenario: stop it, keep what it recorded."""


def sh(*argv: str, check: bool = True, timeout: float | None = None, env: dict | None = None,
       stdin: str | None = None) -> subprocess.CompletedProcess:
    done = subprocess.run(list(argv), capture_output=True, text=True, timeout=timeout, env=env, input=stdin)
    if check and done.returncode != 0:
        raise RuntimeError(f"{' '.join(argv[:6])}…: exit {done.returncode}: {done.stderr.strip()[-500:]}")
    return done


def tool(*argv: str, root: bool = True, env_extra: dict | None = None) -> tuple[int, dict, str]:
    """Run tur-dualrun; returns (exit code, its JSON, its stderr)."""
    command = [sys.executable, LAUNCHER, *argv]
    if root:
        keep = ["--preserve-env=TUR_DUALRUN_TEST_KILL_COMMIT_AFTER"] if env_extra else []
        command = ["sudo", *keep, *command]
    env = dict(os.environ, **(env_extra or {}))
    try:
        done = subprocess.run(command, capture_output=True, text=True, env=env, timeout=1200)
    except subprocess.TimeoutExpired:
        return 124, {"error": f"tur-dualrun {argv[0]}: no answer within 1200 s"}, ""
    try:
        value = json.loads(done.stdout)
    except ValueError:
        value = {"unparsed": done.stdout[-500:]}
    return done.returncode, value, done.stderr


def sparse_sha(path: pathlib.Path, start: int = 0, length: int | None = None) -> str:
    """SHA-256 over the data extents of a sparse file (offsets included), skipping holes."""
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        end = os.fstat(handle.fileno()).st_size if length is None else start + length
        position = start
        while position < end:
            try:
                data_at = os.lseek(handle.fileno(), position, os.SEEK_DATA)
            except OSError:
                break
            if data_at >= end:
                break
            hole_at = min(os.lseek(handle.fileno(), data_at, os.SEEK_HOLE), end)
            digest.update(f"{data_at}:{hole_at - data_at};".encode())
            os.lseek(handle.fileno(), data_at, os.SEEK_SET)
            remaining = hole_at - data_at
            while remaining > 0:
                chunk = handle.read(min(8 * MIB, remaining))
                if not chunk:
                    break
                digest.update(chunk)
                remaining -= len(chunk)
            position = hole_at
    return digest.hexdigest()


def content_sha(path: pathlib.Path, start: int, length: int) -> str:
    """SHA-256 of a byte range, holes read as zeros (content, whatever the allocation)."""
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        handle.seek(start)
        remaining = length
        while remaining > 0:
            chunk = handle.read(min(8 * MIB, remaining))
            if not chunk:
                break
            digest.update(chunk)
            remaining -= len(chunk)
    return digest.hexdigest()


class Session:
    def __init__(self, kind: str, tag: str):
        self.kind, self.tag = kind, tag
        self.machine: Machine | None = None
        self.loop: str | None = None
        self.record: dict | None = None
        self.overlay: str | None = None
        self.info: dict = {"tag": tag, "kind": kind}
        self.ready = False
        self.start_before: str | None = None    # the native start before this one (note_stop_errors)


class Experiment:
    def __init__(self, args):
        self.work = pathlib.Path(args.work)
        self.out = pathlib.Path(args.out)
        self.vm = self.work / "vm"
        self.store = self.work / "store"
        self.iso = pathlib.Path(args.iso)
        self.disk = self.vm / "windows.img"
        self.phase = args.phase
        self.install_minutes = args.install_minutes
        for directory in (self.vm, self.store, self.out, self.out / "sessions", self.out / "facts"):
            directory.mkdir(parents=True, exist_ok=True)
        self.state = load_state(self.vm)
        now = time.time()
        # The budget's end: computed by the first phase, kept, and only ever shortened by later invocations.
        budget_end = now + args.budget_minutes * 60
        if args.job_started and args.job_minutes:
            # Whatever the steps before took, stop early enough for cleanup and upload to run as ordinary steps.
            budget_end = min(budget_end, args.job_started + (args.job_minutes - JOB_RESERVE_MINUTES) * 60)
        if self.state.get("budget_deadline"):
            budget_end = min(float(self.state["budget_deadline"]), budget_end if args.job_started else float("inf"))
        self.state["budget_deadline"] = budget_end
        self.budget_deadline = budget_end
        self.phase_started = now
        self.phase_minutes = phase_limit_minutes(self.phase, self.install_minutes)
        # This phase's own end: before its step's limit, never past the budget, and leaving final its minutes.
        self.final_reserve = final_reserve_minutes(self.phase)
        self.deadline = min(self.budget_deadline - self.final_reserve * 60,
                            now + (self.phase_minutes - PHASE_MARGIN_MINUTES) * 60)
        winvm.DEADLINE = self.deadline
        self.firmware = qemu.firmware()
        self.password = self.state.get("password") or (
            "".join(random.SystemRandom().choice(string.ascii_letters + string.digits) for _ in range(14)) + "aZ7")
        self.uid = os.getuid()
        self.results: dict = self.load_results()
        meta = self.results["meta"]
        meta.update({"budget_minutes": args.budget_minutes, "install_minutes": args.install_minutes,
                     "budget_ends_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(self.budget_deadline)),
                     "watchdog": watchdog.DEFAULTS, "firmware": self.firmware,
                     "machines": {"pc_cpus": PC_CPUS, "pc_memory_mb": PC_MEMORY_MB, "guest_cpus": GUEST_CPUS,
                                  "guest_memory_mb": GUEST_MEMORY_MB, "qemu_nice": winvm.QEMU_NICE,
                                  "qemu_oom_score_adj": winvm.QEMU_OOM_SCORE_ADJ}})
        self.tur_partition: dict | None = self.state.get("tur_partition")
        self.guest_vars = self.vm / "vars-guest.fd"
        self.pc_vars = self.vm / "vars-pc.fd"
        self.counter = 0
        self.open_loops: set[str] = set()   # loop devices of attached views (no snapshot while one is open)
        self.esp_error: str | None = None
        self.esp_bcd: dict | None = None
        self.esp_bootstat: bytes | None = None
        self.windows_ok = self.state.get("windows_ok", True)
        self.hb: heartbeat.Heartbeat | None = None
        self.phase_outcome: str | None = None  # why this phase did not do its work (did_not_do_its_work)
        self.phase_failures: list[str] = []  # a measured failure that fails the phase's step (restart_guest)
        self.parts: Parts | None = None        # this phase's named parts (declare_parts)
        self.newest_native: Session | None = None  # the newest native start of this phase
        self.matrix_record: dict | None = None  # phase resume-matrix's record while it runs (note_stop_errors)
        self.stop_errors_seen: set = set()
        self.last_look: dict | None = None     # the newest volume_and_check() of `states`
        self.matrix_attempts = getattr(args, "matrix_attempts", 16)
        self.matrix_first = matrix.WINDOWS if getattr(args, "matrix_first", "tur") == "windows" else matrix.TUR
        self.matrix_history = getattr(args, "matrix_history", matrix.FAST)
        self.clock_conditions = getattr(args, "clock_conditions", None) or []
        self.clock_condition: str | None = None     # what pc_cfg builds now; None: the stand-in PC as always
        self.no_agent_button_s = CLOCK_BUTTON_S if self.clock_conditions and self.phase == "resume-matrix" else NO_AGENT_BUTTON_S
        self.instruments = self.phase in INSTRUMENTED_PHASES
        # How long `states` waits for an end request and for a resume (states-a/states-b: SEPARATING_WAIT_S).
        short = {"states-a": SEPARATING_WAIT_S, "states-b": SEPARATING_WAIT_S, "resume-matrix": MATRIX_WAIT_S}.get(self.phase)
        self.end_wait_s = short or 420
        self.resume_wait_s = short or NATIVE_TIMEOUT_S

    # -- bookkeeping --------------------------------------------------------

    def load_results(self) -> dict:
        """The results of the phases before this one (cumulative), or a fresh record."""
        path = self.out / "results.json"
        if path.exists():
            try:
                value = json.loads(path.read_text())
                for key, empty in (("meta", {}), ("sessions", []), ("scenarios", {}), ("phases", {})):
                    value.setdefault(key, empty)
                return value
            except (OSError, ValueError) as error:
                broken = path.with_name(f"results-unreadable-{int(time.time())}.json.txt")
                shutil.copyfile(path, broken)
                self.log(f"results.json could not be read ({error}); kept as {broken.name}, starting a new one")
        return {"meta": {"started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                         "dispatched_by": os.environ.get("DISPATCHED_BY", ""),
                         "commit": os.environ.get("GITHUB_SHA", ""), "run": os.environ.get("GITHUB_RUN_ID", "")},
                "sessions": [], "scenarios": {}, "phases": {}}

    def log(self, message: str) -> None:
        print(f"[{time.strftime('%H:%M:%S')}] {message}", flush=True)
        if self.__dict__.get("hb") is not None:
            self.hb.note(doing=message.strip())

    def doing(self, what: str) -> None:
        """What the heartbeat says this phase is doing (also logged)."""
        self.log(what)

    def save(self) -> None:
        temporary = self.out / "results.json.new"
        temporary.write_text(json.dumps(self.results, indent=1, default=str) + "\n")
        os.replace(temporary, self.out / "results.json")
        try:                    # results.md too, so a job that is stopped from outside still has it
            import summary
            summary.write(self.out)
        except Exception as error:  # noqa: BLE001
            self.log(f"results.md not written: {type(error).__name__}: {error}")
        self.save_state()

    def declare_parts(self, names: list[str]) -> Parts:
        """The parts this phase is asked to do (ci/parts.py), each "not done: not reached" until it is set; kept in
        the phase's record and saved with every change."""
        self.parts = Parts(names, saved=self.save)
        self.results["phases"].setdefault(self.phase, {})["parts"] = self.parts.records
        self.save()
        return self.parts

    def files_of(self, *tags: str) -> list[str]:
        """The evidence of these starts, as paths under OUT."""
        found = []
        for tag in tags:
            if (self.out / "sessions" / tag).is_dir():
                found.append(f"sessions/{tag}/")
            found += [f"facts/{name}" for name in (f"{tag}.json", f"{tag}-end-record.json")
                      if (self.out / "facts" / name).exists()]
        return found

    def did_not_do_its_work(self, outcome: str) -> None:
        """This phase returns without having done what it is for: its status is `outcome` ("refused: <reason>" or
        "not run: <reason>") instead of "ran" (run_phase). Not for a measured failure: a start that never reached
        the agent, or a Windows that would not shut down, is what the phase was run to find out.

        Run 48697718409 recorded "ran" for a swap that was refused and for a locked guest that never started."""
        self.phase_outcome = " ".join(outcome.split())[:500]
        self.log(f"  this phase did not do its work: {self.phase_outcome}")

    def save_state(self) -> None:
        self.state["windows_ok"] = self.windows_ok
        if self.tur_partition is not None:
            self.state["tur_partition"] = self.tur_partition
        if self.hb is not None and self.hb.check_run_id is not None:
            self.state["check_run_id"] = self.hb.check_run_id
        try:
            save_state(self.vm, self.state)
        except OSError as error:
            self.log(f"the state file was not written: {error}")

    def minutes_left(self) -> float:
        """Of this phase (its own end, cut to the budget)."""
        return (self.deadline - time.time()) / 60

    def budget_minutes_left(self) -> float:
        return (self.budget_deadline - time.time()) / 60

    def check_budget(self, tag: str) -> None:
        if self.minutes_left() < 1:
            raise BudgetExhausted(f"{tag}: not started, the time budget is used up")

    def host_facts(self) -> None:
        meta = self.results["meta"]
        meta["qemu"] = sh("qemu-system-x86_64", "--version").stdout.splitlines()[0]
        meta["kernel"] = os.uname().release
        devices = sh("qemu-system-x86_64", "-device", "help", check=False).stdout
        meta["qemu_has"] = {name: (f'"{name}"' in devices) for name in ("hv-balloon", "vmbus-bridge", "nvme", "tpm-crb")}
        meta["dm_targets"] = sorted(line.split()[0] for line in sh("sudo", "dmsetup", "targets", check=False).stdout.splitlines() if line.split())
        meta["cpu"] = next((line.split(":", 1)[1].strip() for line in pathlib.Path("/proc/cpuinfo").read_text().splitlines()
                            if line.startswith("model name")), "")
        meta["host_cpus"] = os.cpu_count()
        meta["host"] = heartbeat.host_line()       # model, processors, kernel, virtualisation flags (report 5.22)
        flags = set(next((line.split(":", 1)[1].split() for line in pathlib.Path("/proc/cpuinfo").read_text()
                          .splitlines() if line.startswith("flags")), []))
        meta["cpu_vendor"] = next((line.split(":", 1)[1].strip() for line in pathlib.Path("/proc/cpuinfo").read_text()
                                   .splitlines() if line.startswith("vendor_id")), "")
        meta["cpu_flags_of_interest"] = sorted(flags & {"hypervisor", "vmx", "svm", "x2apic", "tsc_deadline_timer",
                                                       "constant_tsc", "nonstop_tsc", "npt", "ept", "avic", "vgif",
                                                       "tsc_known_freq", "rdtscp"})
        meta["host_memory_mb"] = int(next(line.split()[1] for line in pathlib.Path("/proc/meminfo").read_text().splitlines()
                                          if line.startswith("MemTotal"))) // 1024
        for name in ("media.json", "terms.json"):
            path = self.out / name
            if path.exists():
                meta[name.split(".")[0]] = json.loads(path.read_text())
        self.save()

    # -- machines -----------------------------------------------------------

    def pc_cfg(self) -> dict:
        # The second serial port only where the matrix runs, and in the final start after it, which may take up a session
        # that was saved with the port there (report 5.30). The other phases' stand-in PC is unchanged.
        second = self.phase == "resume-matrix" or (self.phase == "final" and bool(self.state.get("matrix")))
        condition = self.clock_condition
        if self.phase == "final" and self.state.get("left_not_shut_down"):
            condition = self.state.get("clock_condition")       # it may take up a session saved on that machine
        return {
            **({"second_channel": True} if second else {}),
            "memory_mb": PC_MEMORY_MB, "cpus": PC_CPUS, "code": self.firmware["code"], "vars": str(self.pc_vars),
            "identity": PC_IDENTITY, "hyperv": [],
            "disk": {"path": str(self.disk), "format": "raw", "controller": "nvme", "serial": PC_DISK_SERIAL},
            "net": {"restrict": True, "mac": PC_MAC},
            **(clock.machine(condition) if condition else {}),
        }

    def start_native(self, tag: str, *, timeout: float = 900, cfg_extra: dict | None = None,
                     expect_resume: bool = False) -> Session:
        self.check_budget(tag)
        s = Session("native", tag)
        cfg = self.pc_cfg()
        cfg.update(cfg_extra or {})
        s.machine = Machine(f"pc-{tag}", cfg, self.out / "sessions" / tag, self.vm / "run" / tag, self.vm / "tpm-pc")
        # Whose stop error this start would find in Windows' log: the start before, or, if that was a cleaning start in
        # which nothing could be read, the one before it.
        last = self.newest_native
        s.start_before = None if last is None else last.start_before if not last.ready and re.search(
            r"-(clean|before|recovery(-2)?)$", last.tag) else last.tag
        self.newest_native = s
        self.doing(f"native start: {tag}")
        s.machine.start()
        s.info["qemu_priority"] = s.machine.oom
        self._wait_ready(s, timeout, expect_resume)
        return s

    def attach(self, tag: str, *, mode: str = "direct", hidden: str = "auto", guest_mb: int = GUEST_MEMORY_MB,
               allow_hibernated: bool = False) -> tuple[Session, int, dict]:
        """Loop device, check-list, view (and layer). Returns the session and the launcher's answer."""
        s = Session("guest", tag)
        s.loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        sh("sudo", "udevadm", "settle", check=False)
        arguments = ["attach", s.loop, "--state", str(self.store), "--owner", str(self.uid), "--mode", mode,
                     "--hidden", hidden, "--guest-mb", str(guest_mb), "--reserve-mb", "1024"]
        if mode == "protected":
            s.overlay = str(self.vm / f"layer-{tag}.qcow2")
            pathlib.Path(s.overlay).unlink(missing_ok=True)
            arguments += ["--overlay", s.overlay]
        if allow_hibernated:
            arguments.append("--experiment-allow-hibernated")
        self.open_loops.add(s.loop)
        code, value, err = tool(*arguments)
        if code == 0:
            s.record = value
        else:
            self.release_loop(s)
        s.info["attach"] = {"exit": code, "refusals": [r["code"] for r in value.get("refusals", [])] if code else [],
                            "mode": mode, "hidden_as": value.get("hidden_as"), "notes": value.get("notes"),
                            "give": value.get("give"), "hide": value.get("hide"),
                            "error": None if code == 0 else (value.get("error") or err[-300:])}
        return s, code, value

    def release_loop(self, s: Session) -> None:
        if s.loop:
            sh("sudo", "losetup", "-d", s.loop, check=False)
            sh("sudo", "udevadm", "settle", check=False)
            self.open_loops.discard(s.loop)
            s.loop = None

    def start_guest(self, tag: str, *, mode: str = "direct", identity: str = "generic", tpm: str = "guest",
                    controller: str = "nvme", hidden: str = "auto", balloon: bool = True, hyperv: bool | str = True,
                    memory_mb: int = GUEST_MEMORY_MB, cpus: int = GUEST_CPUS, net: dict | None = None,
                    timeout: float = 900,
                    allow_hibernated: bool = False, vars_template: str | None = None,
                    incoming: str | None = None, attached: Session | None = None,
                    usb_disks: list | None = None) -> Session:
        self.check_budget(tag)
        if attached is None:
            s, code, value = self.attach(tag, mode=mode, hidden=hidden, guest_mb=memory_mb,
                                         allow_hibernated=allow_hibernated)
            if code != 0:
                s.info["refused"] = True
                return s
        else:
            s = attached
        record = s.record
        # Report 5.19, arm A: the guest's store is rebuilt before EVERY guest start (runs 1 to 3 wrote it once),
        # as a mirror of the stand-in PC's with BootNext = Windows' entry (build_guest_store). A protected
        # session gets its own throw-away file, built the same way, thrown away with its layer.
        variables = self.guest_vars
        if vars_template or mode == "protected":
            variables = self.vm / f"vars-{tag}.fd"
        s.vars_path, s.vars_template = variables, vars_template
        if incoming is None or not variables.exists():
            self.build_guest_store(s)
            if variables == self.guest_vars:
                self.guest_vars_written(tag)
        carried = identity == "carried"
        # hyperv: True = the automatic fallback over HYPERV_SETS (the scenarios outside the phased run);
        # "none"/False, "basic" (HYPERV_SETS[1]) or "full" (HYPERV_SETS[0]) = exactly that set, no fallback.
        asked = "auto" if hyperv is True else ("none" if hyperv is False else hyperv)
        flags = {"auto": [], "none": [], "basic": qemu.HYPERV_SETS[1], "full": qemu.HYPERV_SETS[0]}[asked]
        cfg = {
            "memory_mb": memory_mb, "cpus": cpus, "code": self.firmware["code"], "vars": str(variables),
            "identity": PC_IDENTITY if carried else GUEST_IDENTITY,
            "hyperv_auto": asked == "auto", "hyperv": flags, "no_sleep_states": True, "no_reboot": True,
            "balloon": (balloon and asked != "none"
                        and bool(self.results["meta"].get("qemu_has", {}).get("hv-balloon"))),
            "disk": {"path": getattr(s, "overlay", None) if mode == "protected" else record["device"],
                     "format": "qcow2" if mode == "protected" else "raw", "controller": controller,
                     "serial": PC_DISK_SERIAL if carried else GUEST_DISK_SERIAL},
            "net": dict({"restrict": True, "mac": PC_MAC if carried else GUEST_MAC}, **(net or {})),
            "usb_disks": usb_disks or [],
        }
        if incoming:
            cfg["incoming"] = incoming
        tpm_dir = {"guest": self.vm / "tpm-guest", "pc": self.vm / "tpm-pc", "none": None}[tpm]
        s.info.update(mode=mode, identity=identity, tpm=tpm, controller=controller, memory_mb=memory_mb, cpus=cpus,
                      hyperv_asked=asked, balloon_asked=bool(cfg["balloon"]))
        s.guest_cfg, s.tpm_dir = cfg, tpm_dir          # for a start again after a restart inside the guest
        s.machine = Machine(f"guest-{tag}", cfg, self.out / "sessions" / tag, self.vm / "run" / tag, tpm_dir)
        self.doing(f"guest start: {tag} (mode {mode}, identity {identity}, tpm {tpm}, {controller}, "
                   f"enlightenments {asked})")
        # udev may have put the node's owner back after a change event; the helper set it once.
        sh("sudo", "chown", str(self.uid), record["node"], check=False)
        try:
            s.machine.start()
        except (RuntimeError, QmpError, AgentError) as error:
            # QEMU may be running without a control socket or agent socket: stop it now.
            s.info["start_error"] = f"{type(error).__name__}: {error}"[-400:]
            s.machine.kill()
            return s
        s.info["hyperv"] = s.machine.hyperv_used             # the set that actually ran
        s.info["balloon_device"] = bool(s.machine.cfg.get("balloon"))
        s.info["qemu_priority"] = s.machine.oom
        if incoming is None:
            self._wait_ready(s, timeout, False)
        return s

    def _wait_ready(self, s: Session, timeout: float, expect_resume: bool, on_dead=None,
                    raise_on_budget: bool = True) -> None:
        """Wait for the agent's hello: at most `timeout`, never past the budget, and not after the watchdog says dead.

        While waiting, the early screen samples (watchdog.EarlyScreens: every 5 s for the first 90 s) and the
        watchdog's minute samples are taken. The time to the agent is when its hello arrived (the reader
        thread stamps it), not when this loop looked. `on_dead(verdict, watch)` may handle a verdict (and
        return True to keep waiting). A guest whose QEMU ended with a restart (-no-reboot) before the hello is
        started again (restart_guest), and this wait begins anew with the full `timeout`. raise_on_budget=False
        (inside end()): the budget running out is recorded, not raised, so that the session is still closed."""
        m = s.machine
        hello = None
        deadline = min(time.time() + timeout, self.deadline)
        disks = [s.overlay, str(self.disk)] if s.overlay else [str(self.disk)]
        s.watch = watch = watchdog.Watch(m, disks, self.work)
        s.early = watchdog.EarlyScreens(m)
        verdict = None
        self.doing(f"{s.tag}: waiting for the agent")
        while time.time() < deadline and m.alive():
            self.early_sample(s)
            hello = m.agent.wait_hello(min(s.early.seconds_to_next(15), max(1, deadline - time.time())), m.alive)
            if hello:
                break
            if expect_resume or m.seconds() > 60:
                self.wait_screen(s, "resume" if expect_resume else "agent")
            if expect_resume and m.seconds() > RESUME_FIRST_ASK_S:
                # Not before the moment by which every stall so far had happened (its last disk request and its last
                # picture within 9 s, report 5.31): a question is an interrupt of the serial port. "To agent" is then an
                # upper bound, about 5 s wide; until report 5.32 it was about 41 s for every resume.
                s.info.setdefault("agent_first_asked_at_s", m.seconds())
                try:
                    if m.agent.ps("'alive'", timeout=10 if m.seconds() > 40 else RESUME_ASK_TIMEOUT_S).strip().endswith("alive"):
                        hello = {"ev": "resumed"}
                        break
                except AgentError:
                    pass
            if m.seconds() > SECOND_CHANNEL_AFTER_S and self.ask_second_channel(s):
                hello = {"ev": "answered on the second serial port"}
                break
            if watch.due():
                sample = watch.sample()
                if self.hb is not None:
                    self.hb.note(screen=sample.get("text") or "")
                if len(watch.timeline) % 4 == 1:
                    disk = sample.get("disk_bytes")
                    self.log(f"  {s.tag}: {m.seconds():.0f} s, disk {disk / GIB if disk else 0:.1f} GiB, "
                             f"processor {sample.get('cpu_share')}, screen says: {sample.get('text', '')[:160]}")
                verdict = watch.verdict()
                if verdict and on_dead is not None and on_dead(verdict, watch):
                    verdict = None
                    continue
                if verdict:
                    self.log(f"  {s.tag}: watchdog stops the wait: {verdict['kind']}: {verdict['reason']}")
                    break
        received = (hello or {}).get("received_epoch")
        s.info["start_to_agent_s"] = (round(received - m.started, 1) if isinstance(received, (int, float))
                                      else m.seconds()) if hello else None
        s.info["hello"] = hello
        s.info["watch_samples"] = len(watch.timeline)
        s.info["early_screens"] = s.early.summary()
        # A repair or recovery screen seen on the way, even if Windows got past it (H1's kill is "needs repair").
        seen = sorted({sample.get("dead_end") for sample in watch.timeline if sample.get("dead_end")})
        if seen:
            s.info["dead_end_screens_seen"] = seen
        s.ready = bool(hello)
        # Which entry the firmware started, by its own line on the first early sample that names one (report
        # 5.19; native and guest starts alike); "not read" rather than a guess.
        s.info["firmware_loaded"] = watchdog.firmware_loaded(s.early.samples)
        s.info["firmware_entry"] = self.firmware_entry(s)
        if not hello and s.kind == "guest" and not m.alive() and m.exit_reason() == GUEST_RESET:
            # -no-reboot: Windows (or the firmware) asked for a restart and QEMU ended. Start again, at most
            # GUEST_RESTARTS_MAX times (restart_guest); then the no-agent record below.
            if self.restart_guest(s, "before the agent's hello"):
                self._wait_ready(s, timeout, expect_resume, on_dead, raise_on_budget)
                return
        if not hello:
            picture, text = m.screenshot("no-agent", keep=True)
            s.looks = [*getattr(s, "looks", []), {"t": m.seconds(), "screen": watchdog.screen_hash(picture), "text": text}]
            s.info["no_agent"] = {"qemu_alive": m.alive(), "after_s": m.seconds(), "screen_text": text,
                                  "watchdog": verdict, "timeline": str(watch.path.relative_to(self.out))}
            if not m.alive():
                s.info["no_agent"]["qemu_exit_reason"] = m.exit_reason() or "none given (no SHUTDOWN event)"
                s.info["no_agent"]["qemu_exit_event"] = m.exit_event()
                self.judge_silence(s)
            self.log(f"  {s.tag}: NO AGENT after {m.seconds():.0f} s; screen: {text[:200]}")
            if verdict is None and m.alive() and time.time() >= self.deadline - 1 and raise_on_budget:
                s.info["no_agent"]["stopped_by"] = "the time budget"
                self.results["sessions"].append(s.info)
                self.save()
                raise BudgetExhausted(f"{s.tag}: the time budget ran out while waiting for the agent")
        else:
            self.log(f"  {s.tag}: agent after {s.info['start_to_agent_s']} s")

    def ask_second_channel(self, s: Session) -> bool:
        """The first serial port is silent: the agent's second process, on the second port, every 30 s (report 5.30).
        If it answers, this start goes on through it; that it was needed, and what the agent logged, are recorded."""
        m = s.machine
        second = getattr(m, "agent2", None)
        if second is None or m.agent is second or time.time() - getattr(s, "second_asked", 0.0) < 30:
            return False
        s.second_asked = time.time()
        record = s.info.setdefault("second_channel", {"asked_at_s": [], "answered": False})
        record["asked_at_s"].append(m.seconds())
        try:
            record["answered"] = second.ps("'alive'", timeout=10, alive=m.alive).strip().endswith("alive")
        except AgentError as error:
            record["error"] = str(error)[:120]
        if not record["answered"]:
            return False
        m.agent = second
        self.log(f"  {s.tag}: the first serial port is silent, the second answered after {m.seconds():.0f} s")
        s.info["agent_log"] = self.read_agent_log(m)
        return True

    @staticmethod
    def read_agent_log(m: Machine) -> list[str]:
        try:
            said = m.agent.ps(gs.AGENT_LOG, timeout=30).strip()
            # 60 lines at most (guestscripts.AGENT_LOG). 3,000 characters cut the first port's lines off, unsaid (report 5.32).
            return ([f"[the first {len(said) - AGENT_LOG_MOST} characters left out]"] if len(said) > AGENT_LOG_MOST else []) \
                + said[-AGENT_LOG_MOST:].splitlines()
        except AgentError as error:
            return [f"not read: {error}"[:200]]

    def early_sample(self, s: Session) -> None:
        """One early screen sample if one is due (the first 90 s of a start), recorded in the session."""
        early = getattr(s, "early", None)
        if early is None or s.machine is None or not s.machine.alive() or not early.due():
            return
        sample = early.sample()
        if self.hb is not None and sample.get("text"):
            self.hb.note(screen=sample["text"])
        if sample.get("repair"):
            self.log(f"  {s.tag}: a {sample['repair']} screen at {sample['t']} s: {sample['text'][:120]}")
            s.info["repair_screens_seen"] = sorted(set(s.info.get("repair_screens_seen") or []) | {sample["repair"]})

    def settle(self, s: Session, seconds: float) -> None:
        """Let a start that reached the agent settle for `seconds` (the pauses of runs 1 and 2, unchanged),
        taking the early screen samples that fall due meanwhile."""
        left = float(seconds)
        early = getattr(s, "early", None)
        while left > 0:
            self.early_sample(s)
            step = min(left, early.seconds_to_next(left) if early is not None else left)
            time.sleep(step)
            left -= step
        if early is not None:
            s.info["early_screens"] = early.summary()

    def device_changes(self, s: Session, value: dict, *, compare_with: dict | None = None,
                       keep: bool = True) -> dict:
        """Which devices this start's facts list that the start before did not, and which it lost, by
        instance identifier: known devices against the start before (any kind), present devices against
        the start before of the same kind (native or guest). `compare_with`: another facts reading of the
        same start instead (the second facts of native-0 and native-final). The full lists stay in the
        facts file; results get at most 20 of each. A protected session's devices are thrown away with its
        layer, so they are not kept as the next start's comparison (`keep`)."""
        devices = [d for d in value.get("devices") or [] if isinstance(d, dict) and d.get("id")]
        if not devices:
            return {"not_listed": "the facts hold no device list"}
        known = sorted({d["id"] for d in devices})
        present = sorted({d["id"] for d in devices if d.get("present")})
        names = {d["id"]: f"{d.get('class') or '?'}: {d.get('name') or ''}".strip() for d in devices}
        kind = "guest" if s.kind == "guest" else "native"

        def listed(ids: list, labels: dict) -> list:
            return [f"{i} ({labels.get(i, '')})"[:150] for i in ids[:20]] + ([f"... {len(ids) - 20} more"] if len(ids) > 20 else [])

        out: dict = {"known": len(known), "present": len(present)}
        previous = compare_with or self.state.get("devices_previous") or {}
        labels = dict(previous.get("names") or {}, **names)
        for what, now, before, since in (
                ("known", known, previous.get("known"), previous.get("known_tag")),
                ("present", present, previous.get(f"present_{kind}") if compare_with is None else previous.get("present"),
                 previous.get(f"present_{kind}_tag") if compare_with is None else previous.get("tag"))):
            if before is None:
                continue
            out[f"{what}_since"] = since
            out[f"{what}_added"] = listed(sorted(set(now) - set(before)), labels)
            out[f"{what}_gone"] = listed(sorted(set(before) - set(now)), labels)
        if compare_with is None and keep:
            store = dict(self.state.get("devices_previous") or {})
            store.update({"known": known, "known_tag": s.tag, f"present_{kind}": present, f"present_{kind}_tag": s.tag,
                          "names": dict(store.get("names") or {}, **names)})
            self.state["devices_previous"] = store
        return out

    def facts(self, s: Session, tag: str | None = None, key: str = "facts") -> dict | None:
        """Windows' facts (guestscripts.FACTS) into facts/<tag>.json, a summary into the session; and, for the
        first reading of a start, how the start before ended. key="facts_late": a second reading of the
        same start (native-0, native-final, at about 180 s), compared with the first."""
        tag = tag or s.tag
        self.doing(f"{tag}: facts")
        try:
            value = s.machine.agent.json(gs.FACTS, timeout=420)
        except (AgentError, ValueError) as error:
            s.info[f"{key}_error"] = str(error)[:300]
            return None
        (self.out / "facts" / f"{tag}.json").write_text(json.dumps(value, indent=1) + "\n")
        if key != "facts":
            first = getattr(s, "first_facts", None) or {}
            first_devices = [d for d in first.get("devices") or [] if isinstance(d, dict) and d.get("id")]
            changes = self.device_changes(s, value, compare_with={
                "known": sorted({d["id"] for d in first_devices}), "known_tag": s.tag,
                "present": sorted({d["id"] for d in first_devices if d.get("present")}), "tag": s.tag,
                "names": {d["id"]: f"{d.get('class') or '?'}: {d.get('name') or ''}" for d in first_devices}}) \
                if first_devices else {"not_compared": "the first facts of this start hold no device list"}
            s.info[key] = {"file": f"facts/{tag}.json", "after_s": s.machine.seconds(),
                           "devices_present": value.get("devices_present"), "devices_known": value.get("devices_known"),
                           "devices_changes": changes, "boot_type": value.get("boot_type")}
            return value
        s.first_facts = value
        licence = value.get("licence", {})
        s.info["facts"] = {
            "windows": f"{value.get('caption')} {value.get('version')}", "after_s": s.machine.seconds(),
            "computer": value.get("computer"), "product": value.get("product"),
            "licence_status": licence.get("status"), "licence_reason": licence.get("reason"),
            "grace_minutes": licence.get("grace_minutes"), "rearms_left": licence.get("rearms_left"),
            "machine_guid": value.get("machine_guid"),
            "devices_present": value.get("devices_present"), "devices_known": value.get("devices_known"),
            "devices_changes": self.device_changes(s, value, keep=not (s.kind == "guest"
                                                                       and s.info.get("mode") == "protected")),
            "devices_with_problems": value.get("devices_with_problems"),
            "boot_drivers": value.get("boot_drivers"), "tpm": value.get("tpm"), "secure_boot": value.get("secure_boot"),
            "volumes": value.get("volumes"), "partitions": value.get("partitions"), "disks": value.get("disks"),
            "power": value.get("power"), "boot_type": value.get("boot_type"), "firmware": value.get("firmware"),
            "windows_boot_utc": value.get("boot"),
            "storage_events": {e["k"]: e["n"] for e in value.get("system_events", [])
                               if any(w in e["k"].lower() for w in ("ntfs", "disk", "stornvme", "storahci", "volmgr"))},
            "licensing_events": value.get("licensing_events"),
        }
        self.end_record(s, tag)
        return value

    def end_record(self, s: Session, tag: str | None = None, key: str = "previous_end") -> dict | None:
        """Windows' own record of how the start before this one ended (the full events in facts/<tag>-end-record.json)."""
        tag = tag or s.tag
        asked_at = time.time()
        try:
            record = s.machine.agent.json(gs.END_REASONS, timeout=120)
        except (AgentError, ValueError) as error:
            s.info[key] = {"error": str(error)[:200]}
            return None
        (self.out / "facts" / f"{tag}-end-record.json").write_text(json.dumps(record, indent=1) + "\n")
        # The moment of reading: Windows' own clock when the record has it, else this host's (5 minutes' slack).
        now = None if record.get("now") else asked_at + 300
        s.info[key] = dict(previous_end(record, now=now), file=f"facts/{tag}-end-record.json")
        return record

    def wait_for_boot_record(self, s: Session) -> None:
        """Keep a start running until Windows has written its boot record (H10), then read it."""
        m = s.machine
        wait = BOOT_RECORD_AFTER_S - m.seconds()
        if wait > 0:
            self.doing(f"{s.tag}: running until Windows writes its boot record ({wait:.0f} s)")
            self.settle(s, max(0.0, min(wait, self.deadline - time.time() - 90)))
        s.info["kept_running_for_boot_record_s"] = m.seconds()
        boot = parse_utc((s.info.get("facts") or {}).get("windows_boot_utc") or (s.info.get("hello") or {}).get("boot"))
        try:
            rows = m.agent.json(gs.BOOT_TIMES, timeout=120)
        except (AgentError, ValueError) as error:
            s.info["windows_boot_record"] = {"error": str(error)[:200]}
            return
        rows = rows if isinstance(rows, list) else [rows]
        mine = [r for r in rows if boot is not None and (parse_utc(r.get("time")) or 0) >= boot]
        first = min(mine, key=lambda r: parse_utc(r.get("time")) or 0) if mine else {}
        s.info["windows_boot_record"] = (
            {"boot_ms": first.get("boot_ms"), "main_ms": first.get("main_ms"), "written_utc": first.get("time")}
            if mine else {"none": f"not written {m.seconds():.0f} s after QEMU started"})

    # The ways of ending a start that ask Windows through TUR's agent.
    AGENT_ENDS = {"shutdown": "shutdown /s /t 0", "hybrid": "shutdown /s /hybrid /t 0", "hibernate": "shutdown /h"}
    # The same with /f: sent only after an answer of LOCKED_EXIT (_ask_end).
    AGENT_ENDS_FORCED = {"shutdown": "shutdown /s /f /t 0", "hybrid": "shutdown /s /hybrid /f /t 0",
                         "hibernate": "shutdown /h /f"}

    def end(self, s: Session, how: str = "shutdown", timeout: float = 420) -> None:
        """End the machine; for a direct guest session also remove the view.

        `end_seconds` is from the request to the moment QEMU was seen to exit (run 48592965021 recorded
        a 60 s wait for the agent's answer as native-0's shutdown). Every request is kept with its time,
        and a request through the agent with what the command printed and its exit code (end_requests).
        If Windows starts again instead of going down (the installation of that run), TUR's agent says
        hello again: Windows' record of why is read in that start, and Windows is asked once more. If
        a request through the agent shows no sign of taking effect after END_SIGN_AFTER_S (see there),
        the ACPI power button follows, then a screenshot, then the power cut; with a sign, the wait goes
        on to `timeout` first. If the ACPI power button is not obeyed (the guest's trips 2 and 4),
        Windows is asked to shut down itself before the power is cut. A clean end may run
        END_GRACE_SECONDS into the phase's margin. A `shutdown` that answers 1271 (locked) is sent once more
        with /f (_ask_end).

        A guest runs with -no-reboot (report 5.19): if its QEMU ended with a restart (SHUTDOWN reason
        "guest-reset"), before the end request or instead of obeying it, that is recorded as "guest restarted
        itself" (not a shutdown), the store is rebuilt with BootNext, the guest is started again and ended again
        the same way (restart_guest; at most GUEST_RESTARTS_MAX times). Then the guest's store after the
        session is compared with the mirror it started with (guest_store_after)."""
        m = s.machine
        if s.kind == "guest" and m is not None and m.process is not None and not m.alive() \
                and m.exit_reason() == GUEST_RESET:
            if self.restart_guest(s, "after the agent's hello, before the end request" if s.ready
                                  else "before the end request"):
                self._wait_ready(s, TRIP_GUEST_TIMEOUT_S, False, raise_on_budget=False)
        self._stop(s, how, timeout)
        while s.kind == "guest" and s.machine is not None and s.machine.exit_reason() == GUEST_RESET:
            if not self.restart_guest(s, f"when asked to end ({how}): it restarted instead"):
                break
            self._wait_ready(s, TRIP_GUEST_TIMEOUT_S, False, raise_on_budget=False)
            if s.ready:
                # Windows' own record of why it restarted, in the start that followed (as for the installation).
                self.end_record(s, f"{s.tag}-restart-{len(s.info['guest_restarted_itself'])}", key="restart_record")
            self._stop(s, how, timeout)
        self.guest_store_after(s)
        if s.kind == "guest" and s.record is not None and s.record["mode"] == "direct":
            self.detach(s)
        if s.kind == "native":
            self.results["sessions"].append(s.info)
            self.save()

    def _stop(self, s: Session, how: str, timeout: float) -> None:
        """end()'s machine part: the requests, the waits, the power button and the power cut."""
        m = s.machine
        if m is not None and m.alive():
            self.doing(f"{s.tag}: {how}")
            saved = winvm.DEADLINE
            winvm.DEADLINE = self.deadline + END_GRACE_SECONDS
            try:
                started = s.end_started = time.time()
                s.info["end_requested_after_s"] = m.seconds()
                if not s.ready and how != "kill":
                    self.stall_capture(s)
                    self.judge_silence(s)
                if not s.ready and how != "kill" and self.stall_poke(s, "no agent"):
                    s.ready = True                      # a key press brought the agent back: end it as asked
                    s.info["woken_by_a_key_press"] = True
                if not s.ready and how != "kill":
                    how, timeout = "powerdown", self.no_agent_button_s      # no agent to ask: the power button, briefly, then off
                if m.qmp is None:
                    how = "kill"                        # no control socket: nothing else can stop it
                if how == "kill":
                    m.kill()
                elif how == "powerdown":
                    self._ask_end(s, how, started)
                    exited = self._wait_end(s, how, timeout)
                    if not exited and s.ready and m.alive():
                        s.info["power_button_not_obeyed_after_s"] = round(time.time() - started)
                        self.log(f"  {s.tag}: the power button was not obeyed; Windows is asked to shut down")
                        self._ask_end(s, "shutdown", started)
                        exited = self._wait_end(s, "shutdown", 300)
                    self._cut_if_running(s, started)
                else:
                    self._ask_end(s, how, started)
                    exited = self._wait_end(s, how, min(timeout, END_SIGN_AFTER_S))
                    if not exited and m.alive():
                        probe = self._going_down(s, started)
                        if probe["going_down"]:
                            exited = self._wait_end(s, how, max(0.0, timeout - (time.time() - started)))
                        if not exited and m.alive():
                            self.log(f"  {s.tag}: {how} not done after {time.time() - started:.0f} s; "
                                     "the ACPI power button, then a screenshot, then the power cut")
                            self.stall_poke(s, f"{how} not done")
                            self._ask_end(s, "powerdown", started, step="the power button after the request")
                            exited = self._wait_end(s, "powerdown", POWER_BUTTON_AFTER_REQUEST_S)
                            s.info["power_button_after_request"] = {
                                "pressed_after_s": next((r["at_s"] for r in reversed(s.info["end_requests"])
                                                         if r["how"] == "powerdown"), None),
                                "obeyed": bool(exited)}
                    self._cut_if_running(s, started)
                s.info["end"] = how
                exited_at = getattr(m, "exited_at", None) or time.time()
                s.info["end_seconds"] = round(max(0.0, exited_at - started), 1)
                locked = s.info.get("locked_at_end")
                if locked and locked.get("forced_sent_epoch") and "seconds_from_forced_request_to_exit" not in locked:
                    # How long Windows took once asked with /f (the power cut, if it came, is in end_requests).
                    locked["seconds_from_forced_request_to_exit"] = round(max(0.0, exited_at - locked.pop(
                        "forced_sent_epoch")), 1)
                    locked["ended_by_power_cut"] = bool(s.info.get("forced_off"))
            finally:
                winvm.DEADLINE = saved
            exit_reason = m.exit_reason()
            if exit_reason:
                # Verbatim, whatever it is (only "guest-reset" starts the guest again: end()).
                s.info["qemu_exit_reason"] = exit_reason
                s.info["qemu_exit_event"] = m.exit_event()
            if s.kind == "native" or (s.kind == "guest" and s.info.get("mode") == "direct"):
                # What the disk saw last: phase final says whether it follows a power cut.
                self.state["last_end"] = {"start": s.tag, "end": s.info.get("end"),
                                          "forced_off": bool(s.info.get("forced_off")),
                                          "power_button_after_request": s.info.get("power_button_after_request")}
        elif m is not None:
            m._after_exit()

    # -- the guest's store (report 5.19, arm A) ----------------------------------------------

    def build_guest_store(self, s: Session) -> dict:
        """Before EVERY guest start: the guest's store as a mirror of the stand-in PC's, by the launcher's own
        `vars --mirror-from` (dualrunlib/ovmfvars.guest_mirror): the firmware's blank template (or the session's
        own, e.g. Microsoft's keys enrolled), every Boot#### and BootOrder of the PC's store with their numbers,
        values and attributes, and BootNext = Windows' own entry (ovmfvars.windows_entry; TUR's own entry, which
        in these runs points at the same file, excluded by its number). Written to the session's store file
        (WORK/vm, never OUT); a copy is kept in memory to compare with the store after the session.

        If the launcher cannot build it (no Windows entry, the store full or unreadable), the store is built as
        in runs 1 to 3 (TUR's own entry first in a blank template) and `built_as` says so: such a start is not
        one of arm A. Recorded in s.info["guest_store"] (the latest attempt; earlier ones in the restarts)."""
        variables = s.vars_path
        variables.unlink(missing_ok=True)
        session_file = str(pathlib.Path(s.record["state"]) / "session.json")
        arguments = ["vars", "--mirror-from", str(self.pc_vars), "--boot-next", "windows", "--session", session_file,
                     "--out", str(variables)]
        if s.vars_template:
            arguments += ["--template", s.vars_template]
        tur = self.state.get("tur_entry") or {}
        if tur.get("number"):
            arguments += ["--exclude", tur["number"]]
        code, value, err = tool(*arguments, root=False)
        if code == 0 and variables.exists():
            record = {"built_as": "mirror of the stand-in PC's store, BootNext = Windows' entry (arm A)",
                      **{k: value.get(k) for k in ("windows_entry", "boot_next", "excluded", "copied", "boot_order",
                                                   "template_entries_removed")}}
        else:
            record = {"built_as": "fallback: TUR's own entry first in a blank template, as in runs 48592965021 to "
                                  "48649937193 (NOT arm A)",
                      "mirror_error": (value.get("error") if isinstance(value, dict) else None) or err[-300:]}
            self.log(f"  {s.tag}: the guest's store could not be built as a mirror: {record['mirror_error']}")
            variables.unlink(missing_ok=True)
            arguments = ["vars", "--session", session_file, "--out", str(variables)]
            if s.vars_template:
                arguments += ["--template", s.vars_template]
            code, value, err = tool(*arguments, root=False)
            record["fallback_entry"] = value if code == 0 else {"error": err[-300:]}
            if code != 0 or not variables.exists():
                shutil.copyfile(s.vars_template or self.firmware["vars_blank"], variables)
                record["built_as"] = "fallback: the blank template as it is (NOT arm A)"
        s.guest_mirror = variables.read_bytes()
        record["mirror_sha256"] = hashlib.sha256(s.guest_mirror).hexdigest()[:16]
        s.info["guest_store"] = record
        return record

    def store_against_mirror(self, s: Session) -> dict:
        """The session's store as it is now against the mirror of its first start (ovmfvars.diff)."""
        mirror = getattr(s, "guest_mirror", None)
        if mirror is None:
            return {"not_compared": "no mirror was kept for this session"}
        try:
            now = s.vars_path.read_bytes()
            return dict(ovmfvars.diff(mirror, now), sha256=hashlib.sha256(now).hexdigest()[:16])
        except Exception as error:  # noqa: BLE001
            return {"error": f"{type(error).__name__}: {error}"[:200]}

    def rearm_guest_store(self, s: Session) -> dict:
        """After a restart inside the guest: the store is kept as the session left it (the firmware's own variables
        stay; the mirror kept for the final comparison stays the first start's). Only BootNext is looked at: if
        it is still there, it is left as it is (never written twice); if the firmware spent it, it is set again
        to Windows' entry by the same rule and exclusion, on the store as it now is; if the rule now finds none,
        to the number chosen at the session's first start, and the record says so."""
        record: dict = {"store_against_mirror": self.store_against_mirror(s)}
        try:
            data = bytearray(s.vars_path.read_bytes())
            present = ovmfvars.boot_next(bytes(data))
            record["boot_next_before_rearm"] = f"{present:04X}" if present is not None else "gone"
            if present is not None:
                record["rearmed"] = "no: BootNext was still there, left as it was"
                return record
            esp_guid = None
            try:
                esp_guid = (json.loads((pathlib.Path(s.record["state"]) / "session.json").read_text()).get("esp")
                            or {}).get("part_guid")
            except (OSError, ValueError, KeyError, TypeError):
                pass
            tur = (self.state.get("tur_entry") or {}).get("number")
            try:
                number = int(ovmfvars.windows_entry(bytes(data), exclude=[tur] if tur else [],
                                                    esp_guid=esp_guid)["number"], 16)
                record["rearmed"] = f"BootNext set again to {number:04X} (the same rule, on the store as it is now)"
            except ovmfvars.VarsError as error:
                first = (s.info.get("guest_store") or {}).get("boot_next")
                if not first:
                    record["rearmed"] = f"no: the rule finds no Windows entry now ({error}) and none was chosen before"
                    return record
                number = int(first, 16)
                record["rearmed"] = (f"BootNext set again to {number:04X}, the number chosen at the first start: the "
                                     f"rule finds none now ({str(error)[:200]})")
            ovmfvars.set_boot_next(data, number)
            temporary = s.vars_path.with_name(s.vars_path.name + ".new")
            temporary.write_bytes(data)
            os.replace(temporary, s.vars_path)
            if ovmfvars.boot_next(s.vars_path.read_bytes()) != number:
                record["rearmed"] += "; NOT read back"
        except Exception as error:  # noqa: BLE001  (the restart goes ahead; the record says what failed)
            record["rearm_error"] = f"{type(error).__name__}: {error}"[:200]
        return record

    def guest_store_after(self, s: Session) -> None:
        """Once the guest's QEMU has ended: the store against the mirror it started with (ovmfvars.diff): what
        Windows or the firmware added, removed or changed, whether BootNext is gone, the boot entries decoded."""
        mirror = getattr(s, "guest_mirror", None)
        record = s.info.get("guest_store")
        if s.kind != "guest" or mirror is None or record is None or "after_session" in record:
            return
        try:
            after = s.vars_path.read_bytes()
            record["after_session"] = dict(ovmfvars.diff(mirror, after),
                                           after_sha256=hashlib.sha256(after).hexdigest()[:16])
        except Exception as error:  # noqa: BLE001  (an unreadable store is recorded, never fatal)
            record["after_session"] = {"error": f"{type(error).__name__}: {error}"[:200]}

    def restart_guest(self, s: Session, when: str) -> bool:
        """The guest restarted itself: under -no-reboot its QEMU ended with SHUTDOWN reason "guest-reset". Recorded
        as such (when, after how long, QEMU's SHUTDOWN event verbatim, the entry the firmware had loaded, the store
        against the session's mirror at that moment, BootNext present or gone), then the same guest is started
        again (same disk, view, TPM, identity) on the SAME store: a store lives for one session, restarts
        included, so whatever the firmware wrote once into a fresh store stays (report 5.20; rebuilding it could
        repeat a once-per-fresh-store reset at every start). The store is only re-armed (rearm_guest_store). At
        most GUEST_RESTARTS_MAX times per session: one more is recorded, the guest is not started again, and the
        phase fails (phase_failures) with this evidence. Returns whether a new start began."""
        m = s.machine
        if s.info.get("guest_restart_limit"):
            return False                    # already at the limit: recorded once, never started again
        restarts = s.info.setdefault("guest_restarted_itself", [])
        early = getattr(s, "early", None)
        entry = {"when": when, "attempt": len(restarts) + 1,
                 "qemu_ended_after_s": round((m.exited_at or time.time()) - m.started, 1) if m.started else None,
                 "qemu_exit_reason": m.exit_reason(), "qemu_exit_event": m.exit_event(),
                 "early_exit": getattr(m, "early_exit", None), "agent_had_answered": bool(s.ready),
                 "firmware_loaded": watchdog.firmware_loaded(early.samples if early is not None else [])}
        restarts.append(entry)
        m._after_exit()
        self.log(f"  {s.tag}: the guest restarted itself ({when}; QEMU ended after {entry['qemu_ended_after_s']} s)")
        if len(restarts) > GUEST_RESTARTS_MAX:
            entry["store_against_mirror"] = self.store_against_mirror(s)
            s.info["guest_restart_limit"] = (f"the guest restarted itself {len(restarts)} times; not started again "
                                             f"(at most {GUEST_RESTARTS_MAX} starts again per session)")
            self.phase_failures.append(f"{s.tag}: {s.info['guest_restart_limit']}")
            return False
        entry.update(self.rearm_guest_store(s))
        again = Machine(m.name, s.guest_cfg, m.out, m.run, s.tpm_dir)
        again.shots = getattr(m, "shots", 0)
        s.machine, s.ready = again, False
        self.doing(f"{s.tag}: guest start again after its restart ({len(restarts)} of at most {GUEST_RESTARTS_MAX})")
        try:
            again.start()
        except (RuntimeError, QmpError, AgentError) as error:
            s.info["start_error"] = f"start again after a restart: {type(error).__name__}: {error}"[-400:]
            again.kill()
            return False
        return True

    # -- report 5.22's instruments (INSTRUMENTED_PHASES) ------------------------------------------

    def wait_screen(self, s: Session, what: str) -> None:
        """While an end, a hibernation or a resume is waited for: every WAIT_SCREEN_EVERY_S a screenshot, its
        pixel hash, the text read from it and QEMU's processor time, into OUT/sessions/<start>/wait-screens.jsonl.
        The picture is kept (a PNG, which the artifact guard allows) only when it differs from the last one kept."""
        m = s.machine
        if not self.instruments or m is None or not m.alive():
            return
        now = time.time()
        if now - getattr(s, "wait_screen_at", 0.0) < WAIT_SCREEN_EVERY_S:
            return
        s.wait_screen_at = now
        picture, text = m.screenshot(f"wait-{what}", keep=True)
        digest = watchdog.screen_hash(picture) if picture is not None else None
        kept = picture is not None and digest != getattr(s, "wait_screen_kept", None)
        if kept:
            s.wait_screen_kept = digest
        elif picture is not None:
            picture.unlink(missing_ok=True)
        record = {"t": m.seconds(), "waiting_for": what, "screen": digest[:16] if digest else None,
                  "text": " ".join(text.split())[:200], "picture": picture.name if kept else None,
                  "qemu_cpu_s": m.cpu_seconds()}
        s.looks = [*getattr(s, "looks", []), record]
        try:
            with open(m.out / "wait-screens.jsonl", "a") as handle:
                handle.write(json.dumps(record) + "\n")
        except OSError:
            pass
        s.info["wait_screens"] = s.info.get("wait_screens", 0) + 1

    def firmware_entry(self, s: Session) -> dict | None:
        """The entry the firmware loaded at this start as its variable store holds it: the program it names, whether
        it passes optional data, and what therefore runs before Windows' boot manager (report 5.24).

        TUR's stand-in "Fedora" names Windows' own bootmgfw.efi (write_tur_entry), so the firmware starts the same
        file from the same partition as through Windows' entry: no shim, no GRUB. What differs is what the firmware
        hands over: Windows' own entry carries optional data, the stand-in none, and BootCurrent has its number."""
        number = (s.info.get("firmware_loaded") or {}).get("number")
        if not number or s.machine is None:
            return None
        entry = (self.firmware_entries(pathlib.Path(s.machine.cfg["vars"])).get("entries") or {}).get(number)
        if entry is None:
            return {"number": number, "not_read": "no such entry in the variable store when it was read"}
        program = "\\" + str(entry.get("path")).split("/\\", 1)[1] if "/\\" in str(entry.get("path")) else None
        direct = (program or "").lower() == ovmfvars.BOOTMGFW.lower()
        return {"number": number, "description": entry.get("description"), "program": program or entry.get("path"),
                "optional_data": entry.get("optional") or "none",
                "chain": f"the firmware starts {program}, Windows' own boot manager, with nothing in between" if direct
                         else "the firmware starts this program; what it starts then is not known to the harness"}

    def stall_capture(self, s: Session) -> None:
        """A native start that never reached the agent: where its virtual processors are, before the harness sends
        a key or the power button (ci/stallcpu.py, which also says what may be kept: registers and a dozen
        instructions, never memory contents). In every phase, not only the instrumented ones: it costs about 10 s
        and happens only when a start has already failed. Never ends the phase."""
        m = s.machine
        if s.kind != "native" or m is None or not m.alive() or m.qmp is None or "stall_cpu" in s.info:
            return
        self.doing(f"{s.tag}: no agent; where the virtual processors are")
        record = stallcpu.capture(m)
        try:
            # Reading the registers may itself have woken it: then neither the key nor the button did.
            record["agent_answers_after"] = m.agent.ps("'alive'", timeout=5, alive=m.alive).strip().endswith("alive")
        except Exception as error:  # noqa: BLE001
            record["agent_answers_after"] = False
            record["agent_error"] = str(error)[:120]
        s.info["stall_cpu"] = record
        self.log(f"  {s.tag}: virtual processors: {json.dumps(record['vcpus'])[:300]}; errors: {len(record['errors'])}")

    def judge_silence(self, s: Session) -> str | None:
        """A start whose agent did not answer: stalled, or a running Windows with a silent agent, or QEMU gone
        (watchdog.judge_silence), from what was captured BEFORE any key or button; into s.info["no_agent"]. Judged
        once per start. "No agent" used to be read as "stalled" (report 5.26, gap 4)."""
        missing_agent = s.info.get("no_agent")
        if missing_agent is None or s.machine is None:
            return None
        if "state" not in missing_agent:
            early, watch = getattr(s, "early", None), getattr(s, "watch", None)
            looks = [*(early.samples if early else []), *(watch.timeline if watch else []), *getattr(s, "looks", [])]
            missing_agent.update(watchdog.judge_silence(looks, (s.info.get("stall_cpu") or {}).get("vcpus"),
                                                        s.machine.alive()))
            self.log(f"  {s.tag}: no agent: {missing_agent['state']}; {json.dumps(missing_agent['evidence'])}")
        return missing_agent["state"]

    def without_agent(self, s: Session) -> tuple[str, str]:
        """What a start without the agent means for a part: (FAILED | NOT_DONE | SILENT, why)."""
        record = s.info.get("no_agent") or {}
        state, after = record.get("state"), record.get("after_s")
        if state == watchdog.STALLED:
            return FAILED, f"{s.tag} stalled: no agent in {after} s, {json.dumps(record.get('evidence'))}"
        if state == watchdog.ENDED:
            reason = str(record.get("qemu_exit_reason"))
            return (FAILED if reason.startswith("guest") else NOT_DONE), f"{s.tag}: QEMU ended before the agent answered ({reason})"
        return SILENT, f"{s.tag}: no answer from the agent in {after} s, and no evidence of a stall"

    def stall_poke(self, s: Session, why: str) -> bool:
        """Report 5.22: before the power button for a start that seems stalled, one key press, 10 s, a screenshot,
        and whether the agent answers then (the power button "woke" the stalled resume of run 48674813843). The
        record goes into s.info["stall_pokes"]. Returns True if the agent answered."""
        m = s.machine
        if not self.instruments or m is None or not m.alive() or m.qmp is None:
            return False
        before_cpu = m.cpu_seconds()
        _, before = m.screenshot("stall-before-key", keep=True)
        m.key("shift")
        time.sleep(10)
        picture, after = m.screenshot("stall-after-key", keep=True)
        record = {"why": why, "at_s": m.seconds(), "key": "shift", "screen_before": " ".join(before.split())[:160],
                  "screen_10s_after": " ".join(after.split())[:160],
                  "qemu_cpu_s_in_the_10s": (round(m.cpu_seconds() - before_cpu, 2)
                                            if isinstance(before_cpu, (int, float)) and m.cpu_seconds() is not None
                                            else None)}
        try:
            record["agent_answers"] = m.agent.ps("'alive'", timeout=10, alive=m.alive).strip().endswith("alive")
        except AgentError as error:
            record["agent_answers"] = False
            record["agent_error"] = str(error)[:120]
        s.info.setdefault("stall_pokes", []).append(record)
        self.log(f"  {s.tag}: a key press ({why}); agent answers afterwards: {record['agent_answers']}")
        return bool(record["agent_answers"])

    def keep_bootstat(self, name: str, data: bytes | None) -> dict | None:
        """BOOTSTAT.DAT, Windows' boot status log on its boot partition (65,536 bytes in run 48649937193), kept for
        this snapshot as a JSON file TUR writes (boot-state/NN-<after>-bootstat.json): its size and SHA-256, where
        its non-zero runs are and how long (offsets and lengths only), and the byte ranges changed since the
        previous snapshot. Never its content: nothing of Windows' disk is uploaded, in any encoding (the artifact
        guard removes every `.dat` file for that reason). No BCD hive and nothing else of the partition is kept."""
        if data is None:
            return None
        runs, at = [], 0
        while at < len(data):
            if data[at] == 0:
                at += 1
                continue
            end = at
            while end < len(data) and (data[end] != 0 or any(data[end:end + 16])):
                end += 1
            runs.append({"offset": at, "bytes": end - at})
            at = end
        previous_path = self.vm / "bootstat-previous.bin"
        changed = None
        try:
            previous = previous_path.read_bytes()
            changed, i = [], 0
            while i < max(len(previous), len(data)):
                if (previous[i:i + 1] or b"") != (data[i:i + 1] or b""):
                    j = i
                    while j < max(len(previous), len(data)) and (previous[j:j + 1] or b"") != (data[j:j + 1] or b""):
                        j += 1
                    changed.append([i, j])
                    i = j
                else:
                    i += 1
        except OSError:
            pass
        previous_path.write_bytes(data)
        record = {"path": BOOTSTAT, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(),
                  "nonzero_runs": runs, "changed_since_previous_snapshot": changed}
        (self.out / "boot-state").mkdir(exist_ok=True)
        (self.out / name).write_text(json.dumps(record) + "\n")
        return {"file": name, "bytes": len(data), "changed_ranges": None if changed is None else len(changed)}

    def _cut_if_running(self, s: Session, started: float) -> None:
        """The last resort: a screenshot (kept), then the power cut, both recorded with their times."""
        m = s.machine
        if m.alive():
            _, text = m.screenshot("did-not-stop", keep=True)
            s.info["forced_off"] = {"after_s": round(time.time() - started), "screen_text": text}
            s.info.setdefault("end_requests", []).append({"how": "power cut", "at_s": round(time.time() - started, 1)})
            m.kill()

    def _going_down(self, s: Session, started: float) -> dict:
        """END_SIGN_AFTER_S after a request through the agent and QEMU still runs: is Windows going down?
        Signs: QEMU exited meanwhile; the agent no longer answers (10 s); the screen reads as going down.
        If the agent answers, Windows' own record since the request is read (guestscripts.shutdown_records)."""
        m = s.machine
        probe: dict = {"at_s": round(time.time() - started, 1)}
        try:
            probe["agent_answers"] = m.agent.ps("'alive'", timeout=10, alive=m.alive).strip().endswith("alive")
        except AgentError as error:
            probe["agent_answers"] = False
            probe["agent_error"] = str(error)[:120]
        _, text = m.screenshot("end-probe", keep=False)
        probe["screen_text"] = " ".join(text.split())[:200]
        probe["screen_says_going_down"] = bool(GOING_DOWN.search(text.lower()))
        if probe["agent_answers"]:
            since = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(started))
            try:
                probe["windows_recorded_since_request"] = m.agent.json(gs.shutdown_records(since), timeout=30)
            except (AgentError, ValueError) as error:
                probe["windows_recorded_since_request"] = {"error": str(error)[:200]}
        probe["qemu_exited"] = not m.alive()
        probe["going_down"] = probe["qemu_exited"] or not probe["agent_answers"] or probe["screen_says_going_down"]
        s.info["end_probe"] = probe
        self.log(f"  {s.tag}: {probe['at_s']:.0f} s after the request: "
                 f"{'going down' if probe['going_down'] else 'NO sign of going down'} "
                 f"(agent answers {probe['agent_answers']}, screen: {probe['screen_text'][:80]})")
        return probe

    def _ask_end(self, s: Session, how: str, started: float | None = None, step: str | None = None,
                 forced: bool = False) -> None:
        """Send one end request and keep it: its time (seconds after the first request), and for a request
        through the agent what the command printed and its exit code (guestscripts.end_request).

        A request through the agent that answers LOCKED_EXIT (1271: "The machine is locked and cannot be shut
        down without the force option"; state-resume of run 48649937193) is kept as it is (the measurement of
        what an ordinary request does), and the same request is sent once more with /f (AGENT_ENDS_FORCED); its
        answer is kept too, and end() records how long Windows then took (locked_at_end). Wherever `shutdown`
        is asked for, not only in states. The power button and the power cut stay the last resort."""
        m = s.machine
        started = started or getattr(s, "end_started", None) or time.time()
        request: dict = {"how": how, "at_s": round(time.time() - started, 1)}
        if step:
            request["step"] = step
        if forced:
            request["command"] = self.AGENT_ENDS_FORCED[how]
        try:
            if how == "powerdown":
                m.qmp.command("system_powerdown")
                request["answer"] = "sent"
            else:
                command = self.AGENT_ENDS_FORCED[how] if forced else self.AGENT_ENDS[how]
                said = m.agent.ps(gs.end_request(command), timeout=60, alive=m.alive)
                lines = said.strip().splitlines()
                code = next((line.split("=", 1)[1].strip() for line in lines if line.startswith("exit=")), None)
                request["exit"] = int(code) if code and code.lstrip("-").isdigit() else code
                request["printed"] = " ".join(line for line in lines if not line.startswith("exit="))[:300]
        except (AgentError, QmpError) as error:
            if str(error) == winvm.MACHINE_GONE:
                s.info["end_answer"] = request["answer"] = "QEMU exited before the agent answered"
            else:
                s.info["end_error"] = request["error"] = str(error)[:200]
        s.info.setdefault("end_requests", []).append(request)
        if not forced and how in self.AGENT_ENDS_FORCED and request.get("exit") == LOCKED_EXIT:
            self.log(f"  {s.tag}: {self.AGENT_ENDS[how]} answered {LOCKED_EXIT} (locked); asked again with /f")
            s.info["locked_at_end"] = {"first_answer": {k: request.get(k) for k in ("how", "at_s", "exit", "printed")},
                                       "asked_again_with": self.AGENT_ENDS_FORCED[how],
                                       "forced_sent_epoch": time.time()}
            self._ask_end(s, how, started, step=f"forced after exit {LOCKED_EXIT} (locked)", forced=True)
            forced_request = s.info["end_requests"][-1]
            s.info["locked_at_end"]["forced_answer"] = {k: forced_request.get(k)
                                                        for k in ("at_s", "exit", "printed", "answer", "error")
                                                        if forced_request.get(k) is not None}

    def _wait_end(self, s: Session, how: str, timeout: float) -> bool:
        """Wait for QEMU to exit; if Windows restarts instead (a new hello), read why and ask once more."""
        m = s.machine
        deadline = time.time() + winvm.bounded(timeout)
        while time.time() < deadline:
            if m.wait_exit(min(3.0, max(0.1, deadline - time.time()))):
                return True
            self.wait_screen(s, how)
            if how in self.AGENT_ENDS and s.ready and "restarted_instead" not in s.info:
                hello = m.agent.wait_hello(1, m.alive)
                if hello:
                    s.info["restarted_instead"] = {"seen_after_s": round(m.seconds()), "boot": hello.get("boot")}
                    self.log(f"  {s.tag}: Windows started again instead of going down; asking why, then once more")
                    self.end_record(s, f"{s.tag}-restarted", key="restart_record")
                    self.note_stop_errors(s, s.tag, itself=True)
                    try:
                        s.info["restarted_instead"]["pending"] = m.agent.json(gs.PENDING_RESTART, timeout=60,)
                    except (AgentError, ValueError) as error:
                        s.info["restarted_instead"]["pending"] = {"error": str(error)[:200]}
                    self._ask_end(s, how)
                    deadline = time.time() + winvm.bounded(timeout)
        return not m.alive()

    def detach(self, s: Session, force: bool = True) -> dict:
        self.doing(f"{s.tag}: detach")
        code, value, err = tool("detach", s.loop, "--state", str(self.store), *(["--force"] if force else []))
        after = value.pop("after", {}) if isinstance(value, dict) else {}
        # dropped_writes: the launcher's count of writes outside Windows' partitions (device-mapper's
        # counters on the hidden ranges; report section 3.2.1). Run 48592965021 threw it away.
        s.info["detach"] = {"exit": code, "partition_table": value.get("partition_table"),
                            "token_changed": value.get("base_token_before") != value.get("base_token_after"),
                            "dropped_writes": value.get("dropped_writes"),
                            "notice": (value.get("notice") or {}).get("code"),
                            "error": None if code == 0 else (value.get("error") or err[-300:])}
        s.info["volume_after"] = self.volume_state(after)
        self.release_loop(s)
        s.info["tur_partition_unchanged"] = self.tur_unchanged()
        s.record = None
        self.results["sessions"].append(s.info)
        self.save()
        return value

    def finish_layer(self, s: Session, action: str, **extra) -> tuple[int, dict]:
        """discard or commit a protected session's layer; the launcher removes the view."""
        arguments = [action, s.loop, "--state", str(self.store)]
        if extra.get("rate"):
            arguments += ["--rate", str(extra["rate"])]
        env = {"TUR_DUALRUN_TEST_KILL_COMMIT_AFTER": str(extra["kill_after"])} if extra.get("kill_after") else None
        code, value, err = tool(*arguments, env_extra=env)
        value.pop("after", None)
        s.info[action] = dict(value, exit=code, stderr=err[-300:] if code else "")
        return code, value

    def close_layer_session(self, s: Session) -> None:
        self.release_loop(s)
        s.info["tur_partition_unchanged"] = self.tur_unchanged()
        s.record = None
        self.results["sessions"].append(s.info)
        self.save()

    @staticmethod
    def volume_state(survey: dict) -> dict:
        out = {}
        for part in survey.get("partitions", []):
            content = part.get("content", {})
            if part.get("role") == "windows-data" and content.get("kind") == "ntfs":
                state = content.get("ntfs", {})
                journal = state.get("journal") or {}
                out[f"p{part['index']} {content.get('label')}"] = {
                    "dirty": state.get("dirty"), "journal_clean": state.get("journal_clean"),
                    "hibernation": state.get("hibernation"),
                    "hiberfil": {k: (state.get("hiberfil") or {}).get(k) for k in ("present", "size", "magic_text", "head_hex")},
                    "restart_pages": [{k: p.get(k) for k in ("magic", "version", "flags", "client_in_use", "clean")}
                                      for p in journal.get("pages", [])],
                    "errors": state.get("errors"),
                }
            if part.get("role") == "esp":
                out["boot configuration"] = part.get("esp", {}).get("bcd") or {"error": part.get("esp", {}).get("bcd_error")}
                out["fallback loader is Windows' own"] = part.get("esp", {}).get("fallback_loader_is_windows")
        return out

    def inspect(self) -> tuple[dict, dict]:
        """The launcher's survey and decision of the disk as it lies (through a loop device)."""
        self.doing("the launcher's survey of the disk")
        loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        sh("sudo", "udevadm", "settle", check=False)
        try:
            _, survey, _ = tool("inspect", loop)
            code, decision, _ = tool("check", loop, "--guest-mb", str(GUEST_MEMORY_MB), "--reserve-mb", "1024")
        finally:
            sh("sudo", "losetup", "-d", loop, check=False)
            sh("sudo", "udevadm", "settle", check=False)
        answer = decision.get("decision", {})
        return self.volume_state(survey), {"exit": code, "refusals": [r["code"] for r in answer.get("refusals", [])],
                                           "notes": answer.get("notes")}

    def tur_unchanged(self) -> bool | None:
        if not self.tur_partition:
            return None
        return content_sha(self.disk, self.tur_partition["offset"], self.tur_partition["bytes"]) == self.tur_partition["sha256"]

    def esp_manifest(self, tag: str) -> dict:
        """The EFI system partition's files with their SHA-256 (the launcher's reader, through a loop device),
        and the boot configuration's objects and display orders in self.esp_bcd (the launcher's BCD reader).

        {} when it could not be read; the reason is in self.esp_error."""
        self.esp_error = None
        self.esp_bcd = None
        self.esp_bootstat = None
        loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        sh("sudo", "udevadm", "settle", check=False)
        dest = self.vm / f"esp-{tag}"
        shutil.rmtree(dest, ignore_errors=True)
        try:
            keep = ["--keep", BOOTSTAT] if self.instruments else []
            code, _, err = tool("esp-backup", loop, "--dest", str(dest), "--manifest-only", *keep)
            sh("sudo", "chown", "-R", f"{self.uid}", str(dest), check=False)
            if code != 0:
                self.esp_error = f"esp-backup exit {code}: {err[-200:]}"
                return {}
            manifest = json.loads((dest / "manifest.json").read_text())
            self.esp_bcd = manifest.get("bcd")
            kept = next((p for p in (dest / "files").rglob("*") if p.is_file()
                         and str(p.relative_to(dest / "files")).lower() == BOOTSTAT.lower()), None) \
                if keep and (dest / "files").exists() else None
            self.esp_bootstat = kept.read_bytes() if kept is not None else None
            return manifest["files"]
        except (OSError, ValueError, KeyError) as error:
            self.esp_error = f"{type(error).__name__}: {error}"[:200]
            return {}
        finally:
            sh("sudo", "losetup", "-d", loop, check=False)
            sh("sudo", "udevadm", "settle", check=False)

    @staticmethod
    def vars_digest(path: pathlib.Path) -> dict | None:
        """A firmware variable store, summarised: its boot entries, and each variable's name with a short
        hash of its value (the store itself is never copied to OUT)."""
        if not path.exists():
            return None
        return Experiment.digest_store(path.read_bytes())

    @staticmethod
    def digest_store(data: bytes) -> dict:
        """vars_digest of a store already read."""
        try:
            # `all`: every valid variable of the store, of any vendor GUID, so that a variable written by a vendor
            # driver or by Windows under its own GUID is seen too (report 5.22; `variables` holds the global ones).
            every = {}
            for v in ovmfvars.variables(data):
                if v["valid"]:
                    every[f"{v['name']}-{v['guid']}"] = hashlib.sha256(v["data"]).hexdigest()[:16]
            return {"boot": ovmfvars.boot_entries(data),
                    "variables": {name: hashlib.sha256(value).hexdigest()[:16]
                                  for name, value in sorted(ovmfvars.current(data).items())},
                    "all": dict(sorted(every.items()))}
        except Exception as error:  # noqa: BLE001
            return {"error": f"{type(error).__name__}: {error}"[:200]}

    @staticmethod
    def bcd_diff(before: dict | None, after: dict | None) -> dict:
        """What changed in the boot configuration's objects and display orders (dualrunlib/bcd.listing)."""
        if not isinstance(before, dict) or not isinstance(after, dict) or "objects" not in before \
                or "objects" not in after:
            return {"bcd_compared": False}
        old, new = before["objects"], after["objects"]
        describe = lambda guid, o: f"{guid} {o.get('type')} {o.get('description') or ''}".strip()
        out: dict = {"bcd_objects": len(new)}
        added = [describe(g, new[g]) for g in sorted(set(new) - set(old))]
        removed = [describe(g, old[g]) for g in sorted(set(old) - set(new))]
        changed = [describe(g, new[g]) for g in sorted(set(old) & set(new)) if old[g] != new[g]]
        for key, value in (("bcd_added", added), ("bcd_removed", removed), ("bcd_changed", changed)):
            if value:
                out[key] = value
        for order in ("firmware_display_order", "bootmgr_display_order"):
            if before.get(order) != after.get(order):
                out[f"bcd_{order}_before"], out[f"bcd_{order}_after"] = before.get(order), after.get(order)
        return out

    @staticmethod
    def boot_state_diff(before: dict, after: dict) -> dict:
        """What changed between two snapshots: files of the EFI system partition, the boot configuration's
        objects, and firmware variables."""
        out: dict = {}
        old, new = before.get("esp") or {}, after.get("esp") or {}
        if old and new:
            out["esp_added"] = sorted(set(new) - set(old))
            out["esp_removed"] = sorted(set(old) - set(new))
            out["esp_changed"] = sorted(k for k in old if k in new and old[k].get("sha256") != new[k].get("sha256"))
        else:
            out["esp_compared"] = False
        if "bcd" in before or "bcd" in after:
            out.update(Experiment.bcd_diff(before.get("bcd"), after.get("bcd")))
        for store in ("pc_vars", "guest_vars"):
            a, b = before.get(store) or {}, after.get(store) or {}
            if "variables" not in a or "variables" not in b:
                out[f"{store}_compared"] = False if (a or b) else None
                continue
            va, vb = a["variables"], b["variables"]
            changed = sorted(set(va) ^ set(vb) | {k for k in va if k in vb and va[k] != vb[k]})
            out[f"{store}_changed"] = changed
            if "all" in a and "all" in b:
                xa, xb = a["all"], b["all"]
                every = sorted(set(xa) ^ set(xb) | {k for k in xa if k in xb and xa[k] != xb[k]})
                if set(every) != {f"{name}-{ovmfvars.GLOBAL}" for name in changed}:
                    out[f"{store}_all_changed"] = every          # only when a non-global variable changed too
            if a.get("boot") != b.get("boot"):
                out[f"{store}_boot_before"], out[f"{store}_boot_after"] = a.get("boot"), b.get("boot")
        return out

    def boot_state(self, after: str, s: Session | None = None, session_vars: pathlib.Path | None = None) -> dict | None:
        """After a start: the boot partition's manifest, the boot configuration's objects and display orders,
        and both firmware variable stores, compared with the snapshot before, so that every change is
        attributed to exactly this one start (the control for the three boot files of run 48592965021 that
        changed without attribution); and where TUR's entry stands in the PC's BootOrder (phase native0b).

        Only while no machine runs and no view is attached (it reads the disk through a loop device of its
        own). The full snapshot goes to OUT/boot-state/NN-<after>.json; results hold only the difference.
        `session_vars`: a protected session's own copy of the guest's variables (thrown away with it)."""
        if winvm.LIVE or self.open_loops:
            entry = {"after": after, "not_taken": "a machine was running or a view was attached"}
            self.results.setdefault("boot_state", []).append(entry)
            return entry
        self.doing(f"after {after}: the boot partition's manifest and the firmware variables")
        manifest = self.esp_manifest("snapshot")
        snapshot = {"after": after, "utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "esp": manifest,
                    "bcd": self.esp_bcd,
                    "pc_vars": self.vars_digest(self.pc_vars), "guest_vars": self.vars_digest(self.guest_vars)}
        number = int(self.state.get("boot_state_count", 0)) + 1
        name = f"boot-state/{number:02d}-{after}.json"
        record = dict(snapshot, esp_error=self.esp_error)
        if self.esp_bootstat is not None:
            record["bootstat"] = self.keep_bootstat(f"boot-state/{number:02d}-{after}-bootstat.json", self.esp_bootstat)
        tur = tur_entry_status(snapshot["pc_vars"], self.state.get("tur_entry"))
        if tur is not None:
            record["tur_entry"] = tur
        if session_vars is not None:
            record["session_vars"] = self.vars_digest(session_vars)
        (self.out / "boot-state").mkdir(exist_ok=True)
        (self.out / name).write_text(json.dumps(record, sort_keys=True) + "\n")
        previous = self.state.get("boot_state_previous")
        entry: dict = {"after": after, "file": name, "esp_files": len(manifest)}
        if record.get("bootstat"):
            entry["bootstat"] = record["bootstat"]
        if snapshot["pc_vars"] and "all" in snapshot["pc_vars"]:
            entry["pc_vars_names"] = sorted(snapshot["pc_vars"]["all"])      # every name, every vendor
        if self.esp_error:
            entry["esp_error"] = self.esp_error
        if tur is not None:
            entry["tur_entry"] = tur
        if previous:
            entry["since"] = previous.get("after")
            if previous.get("guest_vars_after"):
                entry["guest_vars_since"] = previous["guest_vars_after"]
            entry.update(self.boot_state_diff(previous, snapshot))
        mirror = getattr(s, "guest_mirror", None) if s is not None else None
        if session_vars is not None and record["session_vars"] and (mirror is not None or snapshot["guest_vars"]):
            # What Windows and the firmware wrote into the protected session's own copy, against what that copy
            # started as: its own mirror (arm A: built for this session and thrown away with it).
            start = self.digest_store(mirror) if mirror is not None else snapshot["guest_vars"]
            entry["session_vars_changed"] = self.boot_state_diff(
                {"guest_vars": start}, {"guest_vars": record["session_vars"]}).get("guest_vars_changed")
        # Kept as it is, unreadable parts included: the next comparison then says it could not compare,
        # rather than give one start the changes of two.
        self.state["boot_state_previous"] = snapshot
        self.state["boot_state_count"] = number
        self.results.setdefault("boot_state", []).append(entry)
        if s is not None:
            s.info["boot_state_after"] = {k: v for k, v in entry.items() if k not in ("file",)}
        self.save()
        return entry

    def guest_vars_written(self, tag: str) -> None:
        """The guest's variable store as TUR's launcher wrote it, before a direct guest start (`tag`) has run (since
        report 5.19, before EVERY one: the store is rebuilt as a mirror each time): its digest replaces the guest's
        part of the last snapshot, so that the snapshot after that start compares with what TUR wrote (run
        48619184277 had no snapshot of it and could not compare guest-1), and the rebuild is not counted as a
        change made by the start. A file of its own in OUT/boot-state; nothing else is read (a view is attached
        at this moment)."""
        digest = self.vars_digest(self.guest_vars)
        number = int(self.state.get("boot_state_count", 0)) + 1
        label = f"TUR wrote the guest's variables (before {tag})"
        name = f"boot-state/{number:02d}-guest-vars-written-{tag}.json"
        (self.out / "boot-state").mkdir(exist_ok=True)
        (self.out / name).write_text(json.dumps({"after": label, "guest_vars": digest}, sort_keys=True) + "\n")
        previous = self.state.get("boot_state_previous") or {"after": None}
        entry: dict = {"after": label, "file": name, "guest_vars_only": True,
                       "guest_vars_boot": (digest or {}).get("boot") or digest}
        if previous.get("guest_vars") is not None:
            entry.update({k: v for k, v in self.boot_state_diff({"guest_vars": previous["guest_vars"]},
                                                                {"guest_vars": digest}).items()
                          if k.startswith("guest_vars")})
        self.state["boot_state_previous"] = dict(previous, guest_vars=digest, guest_vars_after=label)
        self.state["boot_state_count"] = number
        self.results.setdefault("boot_state", []).append(entry)
        self.save()

    def firmware_entries(self, path: pathlib.Path) -> dict:
        try:
            return ovmfvars.boot_entries(path.read_bytes())
        except Exception as error:  # noqa: BLE001
            return {"error": str(error)}

    # -- installation -------------------------------------------------------

    def install(self) -> bool:
        scenario = self.results["scenarios"].setdefault("install", {})
        sh("truncate", "-s", "100G", str(self.disk))
        shutil.copyfile(self.firmware["vars_blank"], self.pc_vars)
        answer = self.vm / "answer"
        (answer / "dualrun").mkdir(parents=True, exist_ok=True)
        index = 1
        terms = self.results["meta"].get("terms", {})
        for image in terms.get("images", []):
            if "eval" in (image.get("name", "") + image.get("edition_id", "")).lower():
                index = image["index"]
        scenario["image_index"] = index
        scenario["images_on_medium"] = terms.get("images")
        text = (HERE / "guest" / "autounattend.xml.in").read_text()
        text = text.replace("@PASSWORD@", self.password).replace("@WINDOWS_MB@", "70000") \
                   .replace("@DATA_MB@", "2048").replace("@IMAGE_INDEX@", str(index))
        (answer / "autounattend.xml").write_text(text)
        (answer / "dualrun" / "setup.cmd").write_text(
            (HERE / "guest" / "setup.cmd").read_text().replace("@PASSWORD@", self.password).replace("\n", "\r\n"))
        shutil.copyfile(HERE / "guest" / "agent.ps1", answer / "dualrun" / "agent.ps1")
        answer_iso = self.vm / "answer.iso"
        sh("xorriso", "-as", "mkisofs", "-J", "-R", "-V", "DUALRUN", "-o", str(answer_iso), str(answer))
        shutil.rmtree(answer)
        cfg = {"cdroms": [{"path": str(self.iso), "bootindex": 0}, {"path": str(answer_iso)}]}
        base = self.pc_cfg()
        base["disk"]["bootindex"] = 1
        cfg["disk"] = base["disk"]
        s = Session("native", "install")
        s.machine = Machine("pc-install", dict(base, **cfg), self.out / "sessions" / "install",
                            self.vm / "run" / "install", self.vm / "tpm-pc")
        self.doing("installation: start")
        m = s.machine
        m.start()
        scenario["hyperv"] = m.hyperv_used
        scenario["qemu_priority"] = s.info["qemu_priority"] = m.oom
        self.press_boot_key(m)
        # The longest the unattended Setup may take, and never past the budget (a minute kept for the rest).
        limit = max(60.0, min(self.install_minutes * 60, (self.deadline - time.time()) - 60))
        scenario["limit_minutes"] = round(limit / 60, 1)
        retry = {"left": 1}

        def on_dead(verdict: dict, watch) -> bool:
            # A missed "press any key to boot from CD" leaves the firmware with an empty disk: reset once, press again.
            if (verdict.get("pattern") != "firmware-no-boot" or not retry["left"]
                    or (watchdog.allocated([self.disk]) or 0) >= GIB or m.qmp is None):
                return False
            retry["left"] = 0
            scenario["boot_retry"] = {"after_s": m.seconds(), "screen_text": verdict.get("text")}
            self.log("installation: the firmware found nothing to start; reset and press a key again (once)")
            try:
                m.qmp.command("system_reset")
            except QmpError as error:
                scenario["boot_retry"]["error"] = str(error)[:200]
                return False
            self.press_boot_key(m)
            watch.restart_window()
            return True

        self._wait_ready(s, limit, False, on_dead=on_dead)
        scenario["seconds"] = s.info.get("start_to_agent_s")
        scenario["agent"] = s.ready
        scenario["timeline"] = str((s.machine.out / "timeline.jsonl").relative_to(self.out))
        if not s.ready:
            scenario["no_agent"] = s.info.get("no_agent")
            verdict = (s.info.get("no_agent") or {}).get("watchdog")
            scenario["stopped_by"] = (f"the watchdog: {verdict['kind']}: {verdict['reason']}" if verdict
                                      else f"the installation limit ({scenario['limit_minutes']} minutes)"
                                      if m.alive() else "QEMU exited")
            s.machine.kill()
            self.results["sessions"].append(s.info)
            self.save()
            return False
        time.sleep(60)          # let the first sign-in finish its own work
        value = self.facts(s, "install")
        scenario["windows"] = s.info.get("facts", {}).get("windows")
        try:
            s.machine.agent.ps(gs.MAKE_DOCS, timeout=120)
            scenario["power_states_offered"] = (value or {}).get("power", {}).get("sleep_states")
        except AgentError as error:
            scenario["setup_error"] = str(error)[:200]
        # Run 48592965021: asked to shut down here, Windows started again instead and sat idle until it was
        # powered off after 421 s. Nothing in the answer file or setup.cmd asks for a restart; what Windows
        # itself has pending is recorded first, and end() reads Windows' record of a restart and asks again.
        self.doing("installation: what Windows has pending before it is asked to shut down")
        try:
            scenario["pending_before_shutdown"] = s.machine.agent.json(gs.PENDING_RESTART, timeout=60)
        except (AgentError, ValueError) as error:
            scenario["pending_before_shutdown"] = {"error": str(error)[:200]}
        self.end(s, "shutdown")
        scenario["end"] = {k: s.info.get(k) for k in ("end", "end_seconds", "end_answer", "end_error", "forced_off",
                                                       "restarted_instead", "restart_record")
                           if s.info.get(k) is not None}
        scenario["firmware_entries_after_install"] = self.firmware_entries(self.pc_vars)
        answer_iso.unlink(missing_ok=True)
        self.add_tur_partition()
        scenario["disk_allocated_gib"] = round(os.stat(self.disk).st_blocks * 512 / GIB, 1)
        self.save()
        return True

    def press_boot_key(self, m: Machine, seconds: float = 60) -> None:
        """Answer "Press any key to boot from CD or DVD" (only around a start of the installation medium).

        60 s: the prompt comes after the firmware's start, slower under nested virtualisation; Setup's
        first reboot, when the prompt must NOT be answered, is many minutes later."""
        until = time.time() + seconds
        while time.time() < until and m.alive():
            m.key("ret")
            time.sleep(0.7)

    def add_tur_partition(self) -> None:
        """A 1 GiB Linux partition with ext4 in the free space: what TUR's installer would add."""
        scenario = self.results["scenarios"]["install"]
        before = sh("sgdisk", "-p", str(self.disk)).stdout
        # Type and name as the installer of pull request 112 makes it: Linux root (x86-64), "TUR".
        sh("sgdisk", "-n", "0:0:+1G", "-t", "0:8304", "-c", "0:TUR", str(self.disk))
        listing = sh("sgdisk", "-p", str(self.disk)).stdout
        scenario["partition_table"] = listing.strip().splitlines()[-8:]
        line = [l.split() for l in listing.splitlines() if l.split() and l.split()[-1] == "TUR"][0]
        number, first, last = int(line[0]), int(line[1]), int(line[2])
        offset, size = first * 512, (last - first + 1) * 512
        made = sh("mkfs.ext4", "-q", "-F", "-L", "tur-root", "-E", f"offset={offset}", str(self.disk), f"{size // 1024}k",
                  check=False)
        with open(self.disk, "r+b") as handle:
            handle.seek(offset + 512 * MIB)
            handle.write(random.Random(7).randbytes(8 * MIB))
        self.tur_partition = {"number": number, "offset": offset, "bytes": size,
                              "sha256": content_sha(self.disk, offset, size),
                              "ext4": made.returncode == 0, "partitions_before": len(before.splitlines())}
        scenario["tur_partition"] = self.tur_partition

    # -- scenarios ----------------------------------------------------------

    def volume_and_check(self) -> dict:
        volume, check = self.inspect()
        return {"volume": volume, "check": check}

    @staticmethod
    def system_hibernation(volume: dict) -> str | None:
        """The hibernation state TUR's reader gives for the volume labelled Windows (C:)."""
        for name, state in volume.items():
            if name.endswith(" Windows") and isinstance(state, dict):
                return state.get("hibernation")
        return None

    def scenario_states(self, out: dict, suffix: str = "", locked_guest: bool = True) -> None:
        """What a real Windows leaves on its disk after Fast Startup and after hibernation, and what the
        check-list says; a Fast Startup volume started anyway, on a layer that is thrown away. The stand-in
        PC offers S3 and S4 (run 48592965021: hibernation and Fast Startup offered, Fast Startup on); TUR's
        guest offers neither. Ends with Windows shut down by itself and accepted by the check-list, after a
        cleaning start if need be (states_leave_clean), or records that it could not.

        The phases states-a and states-b (report 5.22) run this same code with `suffix` "-a"/"-b" on every
        start's name, without the locked guest (its own phase there), and with end requests and the resume
        given up after SEPARATING_WAIT_S (self.end_wait_s, self.resume_wait_s) instead of 420 and 240 s.

        In named parts (STATES_PARTS; ci/parts.py). A part whose start finds a running Windows with a silent agent
        is tried once more after one recovery (recover), then given up as "not done: agent silent twice", and the
        scenario goes on (report 5.26: one silent agent had cost the hibernation and the resume)."""
        def native(tag: str, **kwargs) -> Session:
            kwargs.setdefault("timeout", NATIVE_TIMEOUT_S)
            return self.start_native(tag + suffix, **kwargs)

        def state(tag: str) -> str:
            return tag + suffix

        out["entry_first_in_the_pcs_boot_order"] = (self.firmware_entries(self.pc_vars).get("boot_order") or [None])[0]
        out["waits_given_up_after_s"] = {"end_request": self.end_wait_s, "resume": self.resume_wait_s}

        refusing = ("TUR-DUALRUN-010", "TUR-DUALRUN-011")
        parts = self.declare_parts([*STATES_PARTS, *(["locked-guest"] if locked_guest else [])])
        starts: list[Session] = []

        def look(key: str) -> tuple[str | None, bool]:
            """The disk as it lies, kept as out[key]: (the hibernation file's state, whether the check-list refused)."""
            self.last_look = self.volume_and_check()
            return kept(key)

        def kept(key: str) -> tuple[str | None, bool]:
            """The newest look at the disk (look, save_session), under this key."""
            out[key] = self.last_look
            return (self.system_hibernation(out[key]["volume"]),
                    any(code in refusing for code in out[key]["check"]["refusals"]))

        def silent(s: Session) -> tuple[str, str]:
            """End a start whose agent did not answer, and say what that was. A session the power button left on
            the disk (Fast Startup is on) goes under its own name: nobody asked for a hibernation."""
            self.end(s, "shutdown", timeout=self.end_wait_s)
            self.boot_state(s.tag, s)
            left, refused = look("after_a_start_without_agent")
            if left == "hibernated":
                out.setdefault("saved_by_the_power_button", []).append(
                    {"start": s.tag, "ended_by": self.ended_by(s), "left_on_disk": left, "refused": refused})
            return self.without_agent(s)

        def part(name: str, work) -> str:
            """One part: work(again) -> (result, why); after a silent agent one recovery (recover) and once more."""
            began, first = time.time(), len(starts)
            result, why = self.twice(out, f"state-recovery-{name}{suffix}", work, lambda: look("after_a_recovery"))
            parts.set(name, result, why, time.time() - began, self.files_of(*[s.tag for s in starts[first:]]))
            return result

        # 1. Hibernation on with a full hibernation file (a reduced one serves Fast Startup only), Fast
        #    Startup on; then a FULL shutdown (shutdown /s): the starting point, which must be accepted.
        def prepare(again: str) -> tuple[str, str]:
            s = native("state-prepare" + again)
            starts.append(s)
            if not s.ready:
                return silent(s)
            try:
                out["hibernation_setup"] = s.machine.agent.ps(
                    "powercfg /h on 2>&1; powercfg /h /type full 2>&1; powercfg /a; "
                    r"Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' HiberbootEnabled 1; "
                    r"'HiberbootEnabled=' + (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power').HiberbootEnabled",
                    timeout=120).strip()[-900:]
            except AgentError as error:
                out["hibernation_setup"] = f"error: {error}"
            self.end(s, "shutdown")
            self.boot_state(s.tag, s)
            look("after_full_shutdown")
            if out["hibernation_setup"].startswith("error:"):
                return NOT_DONE, f"hibernation could not be set up ({out['hibernation_setup']})"
            return (DONE, "") if self.ended_by(s) == self.AGENT_ENDS["shutdown"] else \
                (FAILED, f"the full shutdown was ended by {self.ended_by(s)}")

        part("prepare", prepare)
        if starts[-1].info.get("no_agent") and (starts[-1].info["no_agent"].get("state") != watchdog.SILENT):
            out["stopped"] = "the first start of this scenario did not reach the agent"
            self.did_not_do_its_work(f"not run: {out['stopped']}; nothing after it was measured")
            self.states_leave_clean(out, starts, suffix)
            return

        # 2. A Fast Startup shutdown (shutdown /s /hybrid): must be refused.
        def fast(again: str) -> tuple[str, str]:
            s = native("state-fast" + again)
            starts.append(s)
            if not s.ready:
                return silent(s)
            if not again:
                self.facts(s)
            result, why = self.save_session(s, "hybrid", lambda: self.boot_state(s.tag, s))
            out["fast_startup_left_on_disk"], out["fast_startup_refused"] = kept("after_fast_startup_shutdown")
            return result, why

        fast_result = part("fast-startup-shutdown", fast)

        # 3. What Windows does if it is started anyway as TUR's guest: only in a protected session, thrown
        #    away. Its resume loader may stop at a menu (watchdog pattern resume-failed): a finding.
        began = time.time()
        g = self.start_guest(state("state-fast-anyway"), mode="protected", allow_hibernated=True,
                             timeout=TRIP_GUEST_TIMEOUT_S, hyperv="full", balloon=True)
        starts.append(g)
        if g.machine:
            if g.ready:
                self.settle(g, 20)
                self.facts(g)
            self.end(g, "shutdown")
            self.finish_layer(g, "discard")
            self.close_layer_session(g)
            self.boot_state(state("state-fast-anyway"), g, session_vars=self.vm / f"vars-{state('state-fast-anyway')}.fd")
        else:
            self.results["sessions"].append(g.info)
        # Its store: a mirror of the PC's with BootNext, built for this session into its own throw-away file
        # (vars-state-fast-anyway.fd under WORK/vm), compared with that mirror afterwards, removed with WORK.
        anyway = {k: g.info.get(k) for k in ("attach", "start_to_agent_s", "no_agent", "dead_end_screens_seen",
                                             "start_error", "firmware_loaded", "guest_store", "guest_restarted_itself")}
        anyway["discard"] = {k: (g.info.get("discard") or {}).get(k) for k in ("exit", "discarded", "layer_outside_windows")}
        anyway["boot_type"] = (g.info.get("facts") or {}).get("boot_type")
        out["started_anyway_in_a_protected_session"] = anyway
        if g.info.get("start_to_agent_s") is not None:
            result, why = DONE, ""
        elif g.machine:
            result, why = self.without_agent(g)          # thrown away with its layer: no second try
            result = NOT_DONE if result == SILENT else result
        else:
            result, why = NOT_DONE, self.refused_guest(g.info.get("attach"))
        parts.set("guest-started-anyway", result, why, time.time() - began, self.files_of(g.tag))

        # 4. Windows by itself from its Fast Startup (it should be a Fast Startup start, boot type 1).
        live: list[Session] = []          # the running start that the hibernation can be asked of

        def after_fast(again: str) -> tuple[str, str]:
            if again:                      # the recovery used up the saved session: make another first
                result, why = fast("-for-the-next")
                if result != DONE:
                    return (result if result == SILENT else NOT_DONE), f"no Fast Startup session to start from: {why}"
            s = native("state-after-fast" + again)
            starts.append(s)
            if not s.ready:
                out["native_start_after_fast_startup"] = {"start_to_agent_s": None, "no_agent": s.info.get("no_agent")}
                return silent(s)
            self.settle(s, 15)
            self.facts(s)
            live.append(s)
            said = str((s.info.get("facts") or {}).get("boot_type") or "")
            out["native_start_after_fast_startup"] = {"start_to_agent_s": s.info.get("start_to_agent_s"),
                                                      "boot_type": said or None, "no_agent": None}
            return self.from_fast_startup(said)

        if fast_result == DONE:
            part("start-after-fast-startup", after_fast)
        elif fast_result == FAILED:
            parts.not_asked("start-after-fast-startup", "Windows left no Fast Startup session to start from")
        else:
            parts.set("start-after-fast-startup", NOT_DONE, "the Fast Startup shutdown before it was not done")

        # 5. Hibernation (shutdown /h), of that start if it is there, else of a start of its own: must be refused.
        def hibernate(again: str) -> tuple[str, str]:
            if live:
                s = live.pop()
            else:
                s = native("state-hibernate" + again)
                starts.append(s)
                if not s.ready:
                    return silent(s)
                self.settle(s, 15)
            result, why = self.save_session(s, "hibernate", lambda: self.boot_state(s.tag, s))
            left, refused = kept("after_hibernation")
            if self.ended_by(s) == self.AGENT_ENDS["hibernate"]:
                out["hibernation_left_on_disk"], out["hibernation_refused"] = left, refused
            elif left == "hibernated":     # asked, not done, and then the power button saved a session of its own
                out.setdefault("saved_by_the_power_button", []).append(
                    {"start": s.tag, "ended_by": self.ended_by(s), "left_on_disk": left, "refused": refused})
            return result, why

        hibernated = part("hibernate", hibernate)
        parts["hibernate"]["evidence"] = parts["hibernate"]["evidence"] or self.files_of(starts[-1].tag)

        # 6. Windows resumes by itself (TUR's agent was running when it hibernated: no new hello, so it is
        #    asked whether it is alive), then a FULL shutdown.
        def resume(again: str) -> tuple[str, str]:
            if again:                      # the image is used up: hibernate once more first
                result, why = hibernate("-for-the-next")
                if result != DONE:
                    return (result if result == SILENT else NOT_DONE), f"no hibernation to resume from: {why}"
            s = native("state-resume" + again, expect_resume=True, timeout=self.resume_wait_s)
            starts.append(s)
            resumed = out["native_resume"] = {k: s.info.get(k) for k in ("start_to_agent_s", "hello", "no_agent",
                                                                        "firmware_entry")}
            if s.ready:
                self.facts(s)
            self.end(s, "shutdown", timeout=self.end_wait_s)
            if s.info.get("stall_cpu"):
                resumed["stall_cpu"] = s.info["stall_cpu"]
            self.boot_state(s.tag, s)
            left, refused = look("after_resume_and_full_shutdown")
            # The full shutdown after the resume: the first answer (1271 in run 48649937193), and, if Windows
            # was locked, the answer to the request with /f and how long Windows then took (_ask_end).
            out["shutdown_after_resume"] = {k: s.info.get(k) for k in ("end_requests", "locked_at_end", "end_seconds",
                                                                        "end_probe", "forced_off")}
            if s.info.get("start_to_agent_s") is None:
                if left == "hibernated":
                    out.setdefault("saved_by_the_power_button", []).append(
                        {"start": s.tag, "ended_by": self.ended_by(s), "left_on_disk": left, "refused": refused,
                         "note": "or still the hibernation that was not resumed"})
                return self.without_agent(s)
            said = str((s.info.get("facts") or {}).get("boot_type") or "")
            resumed["boot_type"] = said or None
            if "0x2" in said:
                return DONE, ""
            return (FAILED, f"Windows started, but did not resume ({said})") if said else \
                (NOT_DONE, "Windows answered, but its boot type was not read")

        if hibernated == DONE:
            part("resume", resume)
        elif hibernated == FAILED:
            parts.not_asked("resume", "Windows did not hibernate, so there is nothing to resume")
        else:
            parts.set("resume", NOT_DONE, "the hibernation before it was not done")
        asked = [r for r in (out.get("shutdown_after_resume") or {}).get("end_requests") or [] if r["how"] == "shutdown"]
        if not asked:
            parts.not_asked("shutdown-after-resume", "no resumed Windows was there to be asked")
        else:
            s = next(s for s in reversed(starts) if s.tag.startswith("state-resume"))
            sent = not str(asked[0].get("error") or "").startswith(("cannot send", "not sent", "not connected"))
            itself = self.ended_by(s) == self.AGENT_ENDS["shutdown"]
            parts.set("shutdown-after-resume", (DONE if itself else FAILED) if sent else NOT_DONE,
                      "" if itself else f"ended by {self.ended_by(s)}; first answer: {asked[0]}",
                      s.info.get("end_seconds"), self.files_of(s.tag))

        began = time.time()
        self.states_leave_clean(out, starts, suffix)
        parts.set("left-shut-down-cleanly", DONE if out["ends_clean"] else FAILED,
                  "" if out["ends_clean"] else str(self.state.get("left_not_shut_down")), time.time() - began)
        if locked_guest:
            began = time.time()
            self.states_locked_guest(out)
            why = self.locked_guest_missing(out["locked_guest"])
            parts.set("locked-guest", NOT_DONE if why else DONE, why or "", time.time() - began,
                      self.files_of("state-locked-guest"))

    def states_locked_guest(self, out: dict, into: dict | None = None, tag: str = "state-locked-guest") -> None:
        """Report 5.19's open point: is the ACPI power button obeyed by a GUEST at its lock screen? (On the locked
        native start after the resume it was not, in run 48649937193; in four guest sessions, each unlocked
        after a fresh start, it was.) One protected guest session after the scenario has left Windows shut down
        cleanly (generic identity, guest TPM, the full set, a mirror store; its layer and its store thrown away,
        so nothing of it reaches the disk or the later starts): 20 s, Windows locked through TUR's agent
        (guestscripts.LOCK_SCREEN), then only the power button and POWER_BUTTON_WAIT_S of waiting; if it is not
        obeyed, end() asks Windows (1271 expected, then /f) and the power cut stays last. Run only with
        LOCKED_GUEST_NEEDS_MINUTES of the phase left: run 48649937193's states took 10.9 of its 27 minutes, a
        protected guest start about 2.5 to 4.5 more (agent 24.3 s, 20 s, the lock, at most 120 s of power button,
        a forced shutdown, the discard)."""
        target = out if into is None else into
        if not out.get("ends_clean"):
            target["locked_guest"] = {"not_run": "Windows was not left shut down cleanly by the scenario"}
            return
        if self.minutes_left() < LOCKED_GUEST_NEEDS_MINUTES:
            target["locked_guest"] = {"not_run": f"{self.minutes_left():.1f} minutes left of the phase; "
                                                 f"{LOCKED_GUEST_NEEDS_MINUTES} needed"}
            return
        record: dict = {"why": "is the ACPI power button obeyed by a guest at its lock screen (report 5.19)"}
        g = self.start_guest(tag, mode="protected", timeout=TRIP_GUEST_TIMEOUT_S, hyperv="full", balloon=True)
        if g.machine:
            if g.ready:
                self.settle(g, 20)
                try:
                    said = g.machine.agent.ps(gs.LOCK_SCREEN, timeout=60).strip()
                    record["lock"] = said[-200:]
                    record["locked"] = "logonui=0" not in said and "logonui=" in said
                except AgentError as error:
                    record["lock_error"] = str(error)[:200]
            self.end(g, "powerdown", timeout=POWER_BUTTON_WAIT_S)
            self.finish_layer(g, "discard")
            self.close_layer_session(g)
            self.boot_state(tag, g, session_vars=self.vm / f"vars-{tag}.fd")
        else:
            self.results["sessions"].append(g.info)
        record.update({k: g.info.get(k) for k in (
            "attach", "start_error", "start_to_agent_s", "no_agent", "end", "end_seconds", "end_requests",
            "power_button_not_obeyed_after_s", "locked_at_end", "forced_off", "guest_restarted_itself")})
        record["power_button_obeyed"] = bool(g.ready) and not g.info.get("power_button_not_obeyed_after_s") \
            and not g.info.get("forced_off") if g.machine else None
        record["discard"] = {k: (g.info.get("discard") or {}).get(k) for k in ("exit", "discarded",
                                                                               "layer_outside_windows")}
        target["locked_guest"] = record
        self.save()

    @staticmethod
    def how_it_ended(s: Session) -> dict:
        """One start's end in a few fields (the full record is in the session)."""
        return {"start": s.tag, "end": s.info.get("end"), "end_seconds": s.info.get("end_seconds"),
                "forced_off": bool(s.info.get("forced_off")),
                "power_button_after_request": s.info.get("power_button_after_request"),
                "no_sign_of_going_down": (s.info.get("end_probe") or {}).get("going_down") is False}

    def states_leave_clean(self, out: dict, starts: list | None = None, suffix: str = "") -> None:
        """Windows must leave this scenario shut down by itself and accepted by the check-list. Two verdicts,
        and `ends_clean` only if both hold (run 48619184277 computed it from the check-list alone and called
        a power cut clean, anomaly 1):
          windows_shut_down_itself   no start of the scenario was ended by a power cut;
          checklist_accepts_at_end   the check-list's last answer is "may start" and the hibernation file
                                     is not a saved session.
        If either fails, a cleaning start runs (Windows by itself, then a full shutdown), recorded as such,
        and the verdicts are taken again for it; phase final says whether it follows a power cut."""
        starts = starts or []
        last = self.last_look

        def clean(look: dict | None) -> bool:
            return bool(look) and look["check"]["exit"] == 0 and \
                self.system_hibernation(look["volume"]) in ntfs.NO_SAVED_SESSION

        out["ends"] = [self.how_it_ended(s) for s in starts]
        forced = [s.tag for s in starts if s.info.get("forced_off")]
        out["windows_shut_down_itself"] = not forced
        out["checklist_accepts_at_end"] = clean(last)
        if forced:
            out["forced_off"] = forced
        if out["windows_shut_down_itself"] and out["checklist_accepts_at_end"]:
            out["ends_clean"] = True
            return
        why = "; ".join(filter(None, [f"forced off: {', '.join(forced)}" if forced else "",
                                      "" if out["checklist_accepts_at_end"] else "the check-list does not accept the disk"]))
        self.doing(f"states: {why}; a cleaning start (Windows by itself, then a full shutdown)")
        s = self.cleaning_start(f"state-clean{suffix}", f"cleaning start before final ({why})")
        out["after_cleaning_start"] = self.volume_and_check()
        out["cleaning_start"] = {"why": why, "start_to_agent_s": s.info.get("start_to_agent_s"),
                                 "no_agent": s.info.get("no_agent"), "previous_end": s.info.get("previous_end"),
                                 **self.how_it_ended(s)}
        cleaned_itself = not s.info.get("forced_off")
        accepted = clean(out["after_cleaning_start"])
        out["after_cleaning"] = {"windows_shut_down_itself": cleaned_itself, "checklist_accepts_at_end": accepted}
        out["ends_clean"] = cleaned_itself and accepted
        if not out["ends_clean"]:
            self.state["left_not_shut_down"] = (
                "phase states could not leave Windows shut down by itself and accepted by the check-list, "
                f"even after its cleaning start (shut down itself: {cleaned_itself}, accepted: {accepted})")
            out["not_clean_because"] = {"check": out["after_cleaning_start"]["check"],
                                        "hibernation": self.system_hibernation(out["after_cleaning_start"]["volume"]),
                                        "cleaning_start_forced_off": not cleaned_itself}

    def cleaning_start(self, tag: str, purpose: str, *, quick: bool = False) -> Session:
        """Windows by itself, then a full shutdown, and the snapshot: what `states` runs when it cannot leave
        Windows shut down cleanly (states_leave_clean), and what swap runs before it changes the order. `quick`
        (recoveries, the resume matrix): Windows' record of the start before instead of all its facts, the phase's
        own waits, no snapshot. What TUR's agent wrote about itself is kept (guestscripts.AGENT_LOG)."""
        s = self.start_native(tag, timeout=min(NATIVE_TIMEOUT_S, self.resume_wait_s) if quick else NATIVE_TIMEOUT_S,
                              expect_resume=True)
        s.info["purpose"] = purpose
        if s.ready:
            if quick:
                self.end_record(s)
                self.note_stop_errors(s, s.start_before)
            else:
                self.facts(s)
            s.info["agent_log"] = self.read_agent_log(s.machine)
        self.end(s, "shutdown", timeout=self.end_wait_s if quick else 420)
        if not quick:
            self.boot_state(tag, s)
        return s

    def recover(self, out: dict, tag: str, why: str) -> bool:
        """The one recovery after a silent agent (report 5.27): the silent start has been ended already (the power
        button, else the power cut); now a native start with the boot order as it is, the agent waited for as
        always, and a FULL shutdown. If the button left a Fast Startup session this start uses it up, so the
        start after it is a cold one. True if Windows came, answered and shut itself down. Never repeated: the
        callers try their part once more, and only once."""
        s = self.cleaning_start(tag, f"recovery after a silent agent: {why}", quick=True)
        good = s.info.get("start_to_agent_s") is not None and not s.info.get("forced_off")
        out.setdefault("recoveries", []).append({"why": why, "worked": good, "no_agent": s.info.get("no_agent"),
                                                 "agent_log": s.info.get("agent_log"), **self.how_it_ended(s)})
        self.save()
        return good

    def twice(self, out: dict, recovery: str, work, recovered=lambda: None) -> tuple[str, str]:
        """work(again) -> (result, why), and after a silent agent one recovery start (named `recovery`) and
        work("-again"): never a third time. `recovered` runs after the recovery, before the second try."""
        result, why = work("")
        if result != SILENT:
            return result, why
        worked = self.recover(out, recovery, why)
        recovered()
        result, why2 = work("-again") if worked else (SILENT, "the recovery start did not work either")
        if result == SILENT:
            return NOT_DONE, f"agent silent twice ({why}; then {why2})"
        return result, "; ".join(filter(None, [why2, f"at the second try, after a silent agent ({why})"]))

    def save_session(self, s: Session, how: str, snapshot=lambda: None) -> tuple[str, str]:
        """A running Windows told to end with a saved session (`hybrid`: a Fast Startup shutdown; `hibernate`), and
        what the disk then holds, by TUR's own reader: (DONE | FAILED | NOT_DONE, why). The look is self.last_look.
        The states phases and the resume matrix both end their sessions here."""
        self.end(s, how, timeout=self.end_wait_s)
        snapshot()
        self.last_look = self.volume_and_check()
        return self.saved_session_result(s, how, self.system_hibernation(self.last_look["volume"]))

    @staticmethod
    def from_fast_startup(said: str) -> tuple[str, str]:
        """Whether a start after a Fast Startup shutdown took up its session, by the boot type Windows logged."""
        if "0x1" in said:
            return DONE, ""
        return (FAILED, f"Windows started, but not from its Fast Startup session ({said})") if said else \
            (NOT_DONE, "Windows started, but its boot type was not read")

    @staticmethod
    def ended_by(s: Session) -> str:
        """What ended this start in the end: the last request (its command), the power button or the power cut."""
        if s.info.get("forced_off"):
            return "the power cut"
        requests = s.info.get("end_requests") or []
        if not requests:
            return "nothing the harness asked for"
        how = requests[-1]["how"]
        return "the power button" if how == "powerdown" else Experiment.AGENT_ENDS.get(how, how)

    def saved_session_result(self, s: Session, how: str, left: str | None) -> tuple[str, str]:
        """Whether `shutdown /h` or `/s /hybrid` was done: Windows ended by itself and the disk holds a saved
        session. (DONE | FAILED | NOT_DONE, why)."""
        request = next((r for r in s.info.get("end_requests") or [] if r["how"] == how), None)
        if request is None:
            return NOT_DONE, f"{s.tag}: {self.AGENT_ENDS[how]} was never sent"
        error = str(request.get("error") or "")
        if error.startswith(("cannot send", "not sent", "not connected")):
            return NOT_DONE, f"{s.tag}: {self.AGENT_ENDS[how]} could not be sent ({error})"
        if self.ended_by(s) != self.AGENT_ENDS[how]:
            return FAILED, f"{s.tag}: {self.AGENT_ENDS[how]} did not end Windows; {self.ended_by(s)} did, after " \
                           f"{s.info.get('end_seconds')} s"
        if left == "hibernated":
            return DONE, ""
        if left in ntfs.NO_SAVED_SESSION:
            return FAILED, f"{s.tag}: Windows ended, but its hibernation file holds no saved session ({left})"
        return NOT_DONE, f"{s.tag}: the hibernation file could not be read or understood ({left})"

    @staticmethod
    def clean_disk(look: dict | None) -> bool:
        """The check-list says "may start" and the hibernation file is not a saved session (states_leave_clean)."""
        return bool(look) and look["check"]["exit"] == 0 and \
            Experiment.system_hibernation(look["volume"]) in ntfs.NO_SAVED_SESSION

    def scenario_faults(self, out: dict) -> None:
        """Power cuts: QEMU killed at chosen moments; the launcher killed; Windows' own check afterwards."""
        points = [("during-start", 25), ("idle", None), ("while-writing", None), ("during-shutdown", None)]
        cuts = []
        previous = None
        for name, delay in points:
            cut: dict = {"point": name}
            g = self.start_guest(f"cut-{name}", timeout=30 if delay else 900)
            if not g.machine:
                cut["refused"] = g.info.get("attach")
                self.results["sessions"].append(g.info)
                cuts.append(cut)
                continue
            if previous is not None and g.ready:
                # This start is also the follow-up start of the previous cut.
                try:
                    previous["windows_check_in_next_start"] = g.machine.agent.json(gs.DISK_CHECK, timeout=900)
                except (AgentError, ValueError) as error:
                    previous["windows_check_in_next_start"] = {"error": str(error)[:200]}
            if delay:
                time.sleep(max(0, delay - g.machine.seconds()))
            elif g.ready:
                try:
                    if name == "idle":
                        time.sleep(20)
                    elif name == "while-writing":
                        g.machine.agent.ps(gs.START_LOAD, timeout=60)
                        time.sleep(8)
                    else:
                        g.machine.agent.ps("shutdown /s /t 0", timeout=30)
                        time.sleep(4)
                except AgentError as error:
                    cut["error"] = str(error)[:200]
            cut["killed_after_s"] = g.machine.seconds()
            cut["agent_was_up"] = g.ready
            self.end(g, "kill")
            cut["volume_after"] = g.info.get("volume_after")
            cut["tur_partition_unchanged"] = g.info.get("tur_partition_unchanged")
            _, decision = self.inspect()
            cut["check_after"] = decision
            cuts.append(cut)
            previous = cut
            out["cuts"] = cuts
            self.save()

        # The launcher dies while the guest runs; `recover` must shut Windows down properly.
        died: dict = {}
        s, code, value = self.attach("launcher-killed")
        if code == 0:
            run_dir = self.vm / "run" / "launcher-killed"
            run_dir.mkdir(parents=True, exist_ok=True)
            if not self.guest_vars.exists():
                tool("vars", "--session", str(pathlib.Path(s.record["state"]) / "session.json"),
                     "--out", str(self.guest_vars), root=False)
            cfg = {"name": "guest-launcher-killed", "memory_mb": GUEST_MEMORY_MB, "cpus": GUEST_CPUS,
                   "code": self.firmware["code"],
                   "vars": str(self.guest_vars), "identity": PC_IDENTITY, "hyperv": qemu.HYPERV_SETS[1],
                   "no_sleep_states": True, "net": {"restrict": True, "mac": PC_MAC},
                   "disk": {"path": s.record["device"], "format": "raw", "controller": "nvme", "serial": PC_DISK_SERIAL},
                   "qmp": str(run_dir / "qmp.sock"), "serial": str(run_dir / "serial.sock")}
            (run_dir / "config.json").write_text(json.dumps(cfg))
            launcher = subprocess.Popen([sys.executable, LAUNCHER, "run", "--config", str(run_dir / "config.json"),
                                         "--run", str(run_dir)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            time.sleep(5)
            agent = Agent(cfg["serial"], self.out / "sessions" / "launcher-killed-serial.log")
            started = time.time()
            try:
                agent.connect()
                hello = agent.wait_hello(900)
                died["agent_after_s"] = round(time.time() - started + 5, 1) if hello else None
                if previous is not None and hello:
                    try:
                        previous["windows_check_in_next_start"] = agent.json(gs.DISK_CHECK, timeout=900)
                        agent.ps(gs.CLEAN_LOAD, timeout=300)
                    except (AgentError, ValueError) as error:
                        previous["windows_check_in_next_start"] = {"error": str(error)[:200]}
                launcher.kill()
                launcher.wait()
                died["launcher_killed"] = True
                time.sleep(3)
                record = json.loads((run_dir / "run.json").read_text()) if (run_dir / "run.json").exists() else {}
                died["guest_survived_the_launcher"] = bool(record) and pathlib.Path(f"/proc/{record.get('pid')}").exists()
                code, recovered, err = tool("recover", s.loop, "--state", str(self.store), "--run", str(run_dir),
                                            "--wait", str(int(max(5, winvm.bounded(300)))), "--kill")
                recovered.pop("after", None)
                died["recover"] = dict(recovered, exit=code, stderr=err[-200:] if code else "")
            except AgentError as error:
                died["error"] = str(error)
                launcher.kill()
                tool("recover", s.loop, "--state", str(self.store), "--run", str(run_dir), "--wait", "5", "--kill")
            finally:
                agent.close()
            self.release_loop(s)
            volume, decision = self.inspect()
            died["volume_after"], died["check_after"] = volume, decision
            died["tur_partition_unchanged"] = self.tur_unchanged()
        else:
            died["refused"] = s.info.get("attach")
        out["launcher_killed"] = died
        self.save()

        n = self.start_native("after-cuts")
        final: dict = {"start_to_agent_s": n.info.get("start_to_agent_s"), "no_agent": n.info.get("no_agent")}
        if n.ready:
            try:
                final["disk_check"] = n.machine.agent.json(gs.DISK_CHECK, timeout=900)
                final["chkdsk"] = n.machine.agent.json(gs.CHKDSK, timeout=1500)
                final["cleanup"] = n.machine.agent.ps(gs.CLEAN_LOAD, timeout=300).strip()
                final["documents"] = n.machine.agent.json(gs.DOC_HASHES, timeout=120).get("count")
            except (AgentError, ValueError) as error:
                final["error"] = str(error)[:300]
            self.facts(n)
        self.end(n, "shutdown")
        out["native_start_after_all_cuts"] = final

    def scenario_layers(self, out: dict) -> None:
        """Protected sessions: throw away, keep, interrupted keep, undo, repair of the boot configuration."""
        n = self.start_native("layers-before")
        before = None
        if n.ready:
            try:
                n.machine.agent.ps(gs.MAKE_DOCS, timeout=120)
                before = n.machine.agent.json(gs.DOC_HASHES, timeout=120)
            except (AgentError, ValueError) as error:
                out["error"] = str(error)[:200]
        self.end(n, "shutdown")
        out["documents_before"] = (before or {}).get("count")
        if before is None:
            self.did_not_do_its_work("not run: no list of documents from the native start before the sessions")
            return
        disk_before = sparse_sha(self.disk)

        # 1. A destructive session, thrown away.
        g = self.start_guest("layer-discard", mode="protected")
        one: dict = {"attach": g.info.get("attach"), "start_to_agent_s": g.info.get("start_to_agent_s")}
        if g.machine:
            if g.ready:
                try:
                    one["destroyed"] = g.machine.agent.ps(gs.DESTROY, timeout=300).strip()[-40:]
                    one["inside_after"] = g.machine.agent.json(gs.DOC_HASHES, timeout=120)
                except (AgentError, ValueError) as error:
                    one["error"] = str(error)[:200]
            self.end(g, "shutdown")
            one["layer_bytes"] = os.path.getsize(g.overlay) if os.path.exists(g.overlay) else None
            self.finish_layer(g, "discard")
            one["discard"] = g.info.get("discard", {}).get("exit")
            self.close_layer_session(g)
        one["disk_identical_after_discard"] = sparse_sha(self.disk) == disk_before
        n = self.start_native("layer-discard-native")
        if n.ready:
            try:
                after = n.machine.agent.json(gs.DOC_HASHES, timeout=120)
                one["documents_as_before_natively"] = after == before
                one["native_view"] = {"count": after.get("count"), "public_folder": after.get("public")}
            except (AgentError, ValueError) as error:
                one["error_native"] = str(error)[:200]
        self.end(n, "shutdown")
        out["thrown_away"] = one
        self.save()

        # 2. A kept session: commit, then Windows by itself sees the change.
        def kept(tag: str, marker: str, big_mb: int = 0, **commit) -> dict:
            result: dict = {}
            g = self.start_guest(tag, mode="protected")
            result["attach"] = g.info.get("attach")
            if not g.machine:
                self.results["sessions"].append(g.info)
                return result
            if g.ready:
                try:
                    script = f"Set-Content C:\\dualrun\\marker.txt '{marker}'; Add-Content C:\\dualrun\\docs\\doc01.txt '{marker}'"
                    if big_mb:
                        script += (f"; $b = New-Object byte[] (8MB); (New-Object Random).NextBytes($b); "
                                   f"1..{big_mb // 8} | ForEach-Object {{ [IO.File]::WriteAllBytes(\"C:\\dualrun\\keep$($_).bin\", $b) }}")
                    g.machine.agent.ps(script + "; 'ok'", timeout=600)
                    result["written"] = True
                except AgentError as error:
                    result["error"] = str(error)[:200]
            self.end(g, "shutdown")
            result["layer_bytes"] = os.path.getsize(g.overlay) if os.path.exists(g.overlay) else None
            code, value = self.finish_layer(g, "commit", **commit)
            result["commit"] = {k: value.get(k) for k in ("committed", "resumed", "interrupted_for_test", "bytes_in_layer",
                                                           "commit_seconds", "seconds_before_kill", "error", "refusals")}
            result["commit"]["exit"] = code
            result["session"] = g
            return result

        def native_view(tag: str) -> dict:
            n = self.start_native(tag)
            view: dict = {"start_to_agent_s": n.info.get("start_to_agent_s"), "no_agent": n.info.get("no_agent")}
            if n.ready:
                try:
                    seen = n.machine.agent.json(gs.DOC_HASHES, timeout=120)
                    view.update(marker=seen.get("marker"), marker_text=seen.get("marker_text"), documents=seen.get("count"))
                    view["disk_check"] = n.machine.agent.json(gs.DISK_CHECK, timeout=900)
                    view["keep_files"] = n.machine.agent.ps(
                        "@(Get-ChildItem C:\\dualrun -Filter 'keep*.bin').Count", timeout=60).strip()
                except (AgentError, ValueError) as error:
                    view["error"] = str(error)[:200]
            self.end(n, "shutdown")
            return view

        two = kept("layer-keep", "kept-session-1")
        g = two.pop("session", None)
        if g is not None:
            self.close_layer_session(g)
        two["native"] = native_view("layer-keep-native")
        # The restore point of that commit is now stale: Windows ran by itself since.
        loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        code, value, _ = tool("undo", loop, "--state", str(self.store))
        sh("sudo", "losetup", "-d", loop, check=False)
        two["undo_after_a_native_start"] = {"exit": code, "refusals": [r["code"] for r in value.get("refusals", [])]}
        out["kept"] = two
        self.save()

        # 3. A kept session whose commit is interrupted, then run again.
        three = kept("layer-interrupted", "kept-session-2", big_mb=640, rate=96 * MIB, kill_after=3.0)
        g = three.pop("session", None)
        if g is not None:
            three["volume_after_interruption"], three["check_after_interruption"] = None, None
            code, value = self.finish_layer(g, "commit")
            three["second_run"] = {k: value.get(k) for k in ("committed", "resumed", "commit_seconds", "error")}
            three["second_run"]["exit"] = code
            # 4. Undo it straight away (the disk is as the commit left it), then look natively.
            code, value, err = tool("undo", g.loop, "--state", str(self.store))
            value.pop("after", None)
            three["undo"] = dict({k: value.get(k) for k in ("undone", "bytes_restored", "error")}, exit=code)
            self.close_layer_session(g)
        three["native_after_undo"] = native_view("layer-undo-native")
        out["interrupted_then_undone"] = three
        self.save()

        # 5. Windows' boot configuration damaged; restored from outside from TUR's copy of the person's file.
        five: dict = {}
        loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        sh("sudo", "udevadm", "settle", check=False)
        backup = self.vm / "esp-copy"
        try:
            code, value, err = tool("esp-backup", loop, "--dest", str(backup))
            five["copy_taken"] = value if code == 0 else err[-200:]
            esp = f"{loop}p1"
            original = backup / "files" / "EFI" / "Microsoft" / "Boot" / "BCD"
            sh("sudo", "chmod", "-R", "a+rX", str(backup))
            if not original.exists():
                found = [p for p in (backup / "files").rglob("*") if p.name.upper() == "BCD"]
                original = found[0] if found else original
            garbage = self.vm / "garbage"
            garbage.write_bytes(b"this is not a boot configuration\n" * 300)
            sh("sudo", "env", "MTOOLS_SKIP_CHECK=1", "mcopy", "-o", "-i", esp, str(garbage), "::EFI/Microsoft/Boot/BCD")
            sh("sudo", "blockdev", "--flushbufs", esp, check=False)
        finally:
            sh("sudo", "losetup", "-d", loop, check=False)
        n = self.start_native("bcd-damaged", timeout=150)
        five["damaged_start"] = {"agent": n.ready, "screen_text": (n.info.get("no_agent") or {}).get("screen_text")}
        self.end(n, "kill" if not n.ready else "shutdown")
        loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        sh("sudo", "udevadm", "settle", check=False)
        try:
            sh("sudo", "env", "MTOOLS_SKIP_CHECK=1", "mcopy", "-o", "-i", f"{loop}p1", str(original), "::EFI/Microsoft/Boot/BCD")
            sh("sudo", "blockdev", "--flushbufs", f"{loop}p1", check=False)
            five["restored_from_outside"] = True
        except RuntimeError as error:
            five["restored_from_outside"] = False
            five["error"] = str(error)[-200:]
        finally:
            sh("sudo", "losetup", "-d", loop, check=False)
            sh("sudo", "rm", "-rf", str(backup), check=False)
        n = self.start_native("bcd-restored")
        five["start_after_restore"] = {"agent": n.ready, "start_to_agent_s": n.info.get("start_to_agent_s")}
        if not n.ready:
            self.windows_ok = False
        self.end(n, "shutdown" if n.ready else "kill")
        out["boot_configuration_repaired_from_outside"] = five

    def scenario_files(self, out: dict) -> None:
        """The same files both ways: written by TUR while the guest is down, and through the guest."""
        loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        sh("sudo", "udevadm", "settle", check=False)
        point = self.vm / "mnt"
        point.mkdir(exist_ok=True)
        text = f"written by TUR at {time.strftime('%H:%M:%S')} while Windows was down"
        try:
            code, decision, _ = tool("check", loop, "--guest-mb", str(GUEST_MEMORY_MB), "--reserve-mb", "1024")
            out["check_before_mount"] = {"exit": code, "notes": decision.get("decision", {}).get("notes")}
            driver = None
            for candidate in ("ntfs3", "ntfs-3g"):
                done = sh("sudo", "mount", "-t", candidate, "-o", "rw,windows_names" if candidate == "ntfs3" else "rw",
                          f"{loop}p3", str(point), check=False)
                if done.returncode == 0:
                    driver = candidate
                    break
                out.setdefault("mount_errors", {})[candidate] = done.stderr.strip()[-160:]
            out["driver"] = driver
            if driver:
                target = point / "Users" / "Public" / "Documents" / "from-tur.txt"
                sh("sudo", "sh", "-c", f"printf '%s' \"$1\" > \"$2\"", "sh", text, str(target))
                out["written_by_tur"] = True
                sh("sudo", "umount", str(point))
        finally:
            sh("sudo", "umount", str(point), check=False)
            sh("sudo", "losetup", "-d", loop, check=False)
        out["volume_after_tur_wrote"], out["check_after_tur_wrote"] = self.inspect()
        g = self.start_guest("files-guest", identity="carried")
        if g.machine and g.ready:
            try:
                seen = g.machine.agent.ps(r"Get-Content C:\Users\Public\Documents\from-tur.txt", timeout=60).strip()
                out["guest_sees_tur_file"] = seen == text
                out["windows_check_after_tur_wrote"] = g.machine.agent.json(gs.DISK_CHECK, timeout=900)
                g.machine.agent.ps(r"Set-Content C:\Users\Public\Documents\from-guest.txt 'written through the guest'; 'ok'",
                                   timeout=60)
            except (AgentError, ValueError) as error:
                out["error"] = str(error)[:200]
        if g.machine:
            self.end(g, "shutdown")
        else:
            self.results["sessions"].append(g.info)
        out["volume_after_guest"] = g.info.get("volume_after")
        loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        sh("sudo", "udevadm", "settle", check=False)
        try:
            for candidate in ("ntfs3", "ntfs-3g"):
                if sh("sudo", "mount", "-t", candidate, "-o", "ro", f"{loop}p3", str(point), check=False).returncode == 0:
                    target = point / "Users" / "Public" / "Documents" / "from-guest.txt"
                    done = sh("sudo", "cat", str(target), check=False)
                    out["tur_sees_guest_file"] = "written through the guest" in done.stdout
                    out["read_back_with"] = candidate
                    sh("sudo", "umount", str(point))
                    break
        finally:
            sh("sudo", "umount", str(point), check=False)
            sh("sudo", "losetup", "-d", loop, check=False)

    def scenario_integration(self, out: dict) -> None:
        """Memory given back, a USB device handed over, shutdown on close: with Windows' built-in drivers."""
        stick = self.vm / "stick.img"
        sh("truncate", "-s", "64M", str(stick))
        sh("mkfs.vfat", "-n", "TURSTICK", str(stick))
        note = self.vm / "hello.txt"
        note.write_text("a file on a USB device handed to the guest\n")
        sh("mcopy", "-i", str(stick), str(note), "::hello.txt")
        g = self.start_guest("integration", identity="carried")
        if not (g.machine and g.ready):
            out["error"] = g.info.get("no_agent") or g.info.get("attach")
            if g.machine:
                self.end(g, "kill")
            else:
                self.results["sessions"].append(g.info)
            self.did_not_do_its_work("not run: the guest did not reach the agent, or was refused")
            return
        m = g.machine
        out["hyperv"], out["balloon_device"] = g.info.get("hyperv"), g.info.get("balloon_device")
        memory: dict = {}
        try:
            time.sleep(75)
            memory["rss_mb_idle"] = m.rss_mb()
            memory["guest_before"] = m.agent.json("Get-CimInstance Win32_OperatingSystem | Select-Object TotalVisibleMemorySize, FreePhysicalMemory | ConvertTo-Json -Compress", timeout=60)
            if g.info.get("balloon_device"):
                try:
                    memory["status_report"] = m.qmp.command("query-hv-balloon-status-report")
                except QmpError as error:
                    memory["status_report"] = f"error: {error}"
                target = 3 * GIB
                asked = None
                for attempt in range(12):
                    try:
                        m.qmp.command("balloon", value=target)
                        asked = attempt
                        break
                    except QmpError as error:
                        memory["balloon_error"] = str(error)
                        time.sleep(10)
                memory["balloon_accepted_after_attempts"] = asked
                if asked is not None:
                    time.sleep(60)
                    memory["rss_mb_after_balloon_to_3gib"] = m.rss_mb()
                    try:
                        memory["balloon_actual_mb"] = m.qmp.command("query-balloon").get("actual", 0) // MIB
                    except QmpError as error:
                        memory["balloon_actual_mb"] = f"error: {error}"
                    memory["guest_ballooned"] = m.agent.json("Get-CimInstance Win32_OperatingSystem | Select-Object TotalVisibleMemorySize, FreePhysicalMemory | ConvertTo-Json -Compress", timeout=60)
                    m.qmp.command("balloon", value=GUEST_MEMORY_MB * MIB)
                    time.sleep(30)
                    memory["rss_mb_after_giving_back"] = m.rss_mb()
                    memory["guest_restored"] = m.agent.json("Get-CimInstance Win32_OperatingSystem | Select-Object TotalVisibleMemorySize, FreePhysicalMemory | ConvertTo-Json -Compress", timeout=60)
        except (AgentError, QmpError, ValueError) as error:
            memory["error"] = str(error)[:300]
        out["memory"] = memory

        usb: dict = {}
        try:
            started = time.time()
            m.qmp.command("human-monitor-command", **{"command-line": f"drive_add 0 if=none,id=stick,format=raw,file={stick}"})
            m.qmp.command("device_add", driver="usb-storage", drive="stick", bus="xhci.0", removable=True, id="stickdev")
            script = ("$v = $null; 1..40 | ForEach-Object { if (-not $v) { $v = Get-Volume | Where-Object FileSystemLabel -eq 'TURSTICK'; "
                      "if (-not $v) { Start-Sleep -Milliseconds 500 } } }; "
                      "if ($v) { \"$($v.DriveLetter):\"; Get-Content \"$($v.DriveLetter):\\hello.txt\" } else { 'not seen' }")
            usb["guest_saw"] = m.agent.ps(script, timeout=120).strip()
            usb["seconds_to_appear"] = round(time.time() - started, 1)
            m.qmp.command("device_del", id="stickdev")
            time.sleep(5)
            usb["after_removal"] = m.agent.ps("@(Get-Volume | Where-Object FileSystemLabel -eq 'TURSTICK').Count", timeout=60).strip()
        except (AgentError, QmpError) as error:
            usb["error"] = str(error)[:300]
        out["usb_device"] = usb
        self.facts(g)
        self.end(g, "powerdown")
        out["close"] = {"how": "ACPI power button from the host", "seconds_to_power_off": g.info.get("end_seconds"),
                        "forced": g.info.get("forced_off"), "volume_after": g.info.get("volume_after")}

    def scenario_seamless(self, out: dict) -> None:
        import seamless
        seamless.run_agent_route(self, out)

    def scenario_remoteapp(self, out: dict) -> None:
        import seamless
        seamless.run_remoteapp(self, out)

    def scenario_controller(self, out: dict, hyperv: bool | str = True) -> None:
        """Installed on NVMe, started on AHCI; and Secure Boot enforced. Both on a layer that is thrown away.

        `hyperv`: as start_guest's (the phase passes the set phases guest-hv-* showed to work, or "none")."""
        for tag, kwargs in (("on-ahci", {"controller": "ahci"}),
                            ("secure-boot-enforced", {"vars_template": self.firmware.get("vars_enrolled")})):
            if tag == "secure-boot-enforced" and not self.firmware.get("vars_enrolled"):
                out[tag] = {"not_run": "no firmware variables with Microsoft's keys on this runner"}
                continue
            g = self.start_guest(tag, mode="protected", timeout=TRIP_GUEST_TIMEOUT_S, hyperv=hyperv,
                                 balloon=hyperv is True, **kwargs)
            result: dict = {"attach": g.info.get("attach"), "start_to_agent_s": g.info.get("start_to_agent_s"),
                            "no_agent": g.info.get("no_agent"), "guest_store": g.info.get("guest_store"),
                            "hyperv": g.info.get("hyperv"), "start_error": g.info.get("start_error")}
            if g.machine:
                if g.ready:
                    value = self.facts(g) or {}
                    result["secure_boot"] = value.get("secure_boot")
                    result["disks"] = value.get("disks")
                    result["boot_drivers"] = value.get("boot_drivers")
                self.end(g, "shutdown" if g.ready else "kill")
                self.finish_layer(g, "discard")
                self.close_layer_session(g)
                # Protected and thrown away: the boot partition must be as before (a check of discard); the
                # session's own copy of the guest's variables shows what Windows wrote there.
                self.boot_state(tag, g, session_vars=self.vm / f"vars-{tag}.fd")
            else:
                self.results["sessions"].append(g.info)
            out[tag] = result
            self.save()

    def scenario_savedstate(self, out: dict) -> None:
        """Can a running guest be saved to a file and resumed (the way to a near-instant start)?"""
        ahci_works = bool(self.results["scenarios"].get("controller", {}).get("on-ahci", {}).get("start_to_agent_s"))
        for controller in ("nvme", "ahci"):
            if controller == "ahci" and not ahci_works:
                out[controller] = {"not_run": "Windows did not start on AHCI in the controller scenario, or it was not run"}
                continue
            tag = f"saved-{controller}"
            g = self.start_guest(tag, mode="protected", controller=controller, tpm="none", balloon=False)
            result: dict = {"attach": g.info.get("attach"), "start_to_agent_s": g.info.get("start_to_agent_s")}
            out[controller] = result
            if not (g.machine and g.ready):
                if g.machine:
                    self.end(g, "kill")
                    self.finish_layer(g, "discard")
                    self.close_layer_session(g)
                else:
                    self.results["sessions"].append(g.info)
                continue
            m = g.machine
            state = self.vm / f"{tag}.state"
            try:
                m.agent.ps("Set-Content C:\\dualrun\\before-save.txt 'x'; 'ok'", timeout=60)
                time.sleep(20)
                m.qmp.command("stop")
                started = time.time()
                m.qmp.command("migrate", uri=f"exec:cat > {state}")
                status = {}
                limit = winvm.bounded(600)
                while time.time() - started < limit:
                    status = m.qmp.command("query-migrate")
                    if status.get("status") in ("completed", "failed", "cancelled"):
                        break
                    time.sleep(1)
                result["save"] = {"status": status.get("status"), "error": status.get("error-desc"),
                                  "seconds": round(time.time() - started, 1),
                                  "bytes": state.stat().st_size if state.exists() else 0}
            except (QmpError, AgentError) as error:
                result["save"] = {"status": "refused", "error": str(error)[:300]}
            if result["save"].get("status") == "completed":
                m.kill()
                s2 = Session("guest", tag + "-resumed")
                s2.loop, s2.record, s2.overlay = g.loop, g.record, g.overlay
                s2 = self.start_guest(tag + "-resumed", mode="protected", controller=controller, tpm="none",
                                      balloon=False, incoming=f"exec:cat {state}", attached=s2,
                                      vars_template=None)
                resumed: dict = {"start_error": s2.info.get("start_error")}
                if s2.machine and s2.machine.alive():
                    started = time.time()
                    answer = None
                    limit = winvm.bounded(180)
                    while time.time() - started < limit and s2.machine.alive():
                        try:
                            status = s2.machine.qmp.command("query-status")
                            if status.get("status") == "paused" and time.time() - started > 3:
                                s2.machine.qmp.command("cont")
                            answer = s2.machine.agent.ps("Test-Path C:\\dualrun\\before-save.txt", timeout=10).strip()
                            break
                        except (AgentError, QmpError):
                            time.sleep(1)
                    resumed["agent_answered"] = answer
                    resumed["seconds_from_start_to_answer"] = round(time.time() - s2.machine.started, 1) if answer else None
                    self.end(s2, "shutdown" if answer else "kill")
                result["resume"] = resumed
                g.machine = None
                state.unlink(missing_ok=True)
                self.finish_layer(s2, "discard")
                self.close_layer_session(s2)
            else:
                try:
                    m.qmp.command("cont")
                except QmpError:
                    pass
                self.end(g, "shutdown")
                state.unlink(missing_ok=True)
                self.finish_layer(g, "discard")
                self.close_layer_session(g)
            self.save()

    def scenario_final(self, out: dict) -> None:
        """Windows by itself, at the end: its own disk check, its boot timings, what changed on the boot partition."""
        if self.state.get("left_not_shut_down"):
            out["windows_was_left"] = self.state["left_not_shut_down"]
        # What the disk saw last before this start (end() keeps it): whether final follows a power cut.
        last = self.state.get("last_end") or {}
        out["follows"] = last or "not recorded"
        out["follows_a_power_cut"] = bool(last.get("forced_off")) if last else None
        n = self.start_native("native-final", timeout=NATIVE_TIMEOUT_S)
        n.info["follows"] = out["follows"]
        out["start_to_agent_s"] = n.info.get("start_to_agent_s")
        if n.ready:
            try:
                # The facts at the agent and again at about 180 s (devices present: 57 or 59, report 5.16).
                value = self.facts(n) or {}
                out["previous_end"] = n.info.get("previous_end")
                out["boot_drivers"] = value.get("boot_drivers")
                out["disk_check"] = n.machine.agent.json(gs.DISK_CHECK, timeout=900)
                out["chkdsk"] = n.machine.agent.json(gs.CHKDSK, timeout=1500)
                self.wait_for_boot_record(n)
                self.facts(n, f"{n.tag}-late", key="facts_late")
                out["facts_late"] = n.info.get("facts_late")
                out["windows_boot_records"] = n.machine.agent.json(gs.BOOT_TIMES, timeout=120)
                out["documents"] = n.machine.agent.json(gs.DOC_HASHES, timeout=120).get("count")
            except (AgentError, ValueError) as error:
                out["error"] = str(error)[:300]
        else:
            out["no_agent"] = n.info.get("no_agent")
        self.end(n, "shutdown")
        self.boot_state("native-final", n)
        out["boot_records_by_start"] = self.boot_records_by_start(out.get("windows_boot_records"))
        # Taken by phase native0 before any guest session; kept in the state file (never in the results).
        before = self.state.get("esp_before") or {}
        after = (self.state.get("boot_state_previous") or {}).get("esp") or {}
        out["boot_partition_files"] = {
            "before": len(before), "after": len(after),
            "compared": bool(before and after) or "no manifest from before the guest sessions, or none after this start",
            "added": sorted(set(after) - set(before)), "removed": sorted(set(before) - set(after)),
            "changed": sorted(k for k in before if k in after and before[k]["sha256"] != after[k]["sha256"]),
        }
        baseline = self.state.get("baseline_boot_drivers")
        if baseline is not None and out.get("boot_drivers") is not None:
            out["boot_drivers_same_as_before_any_guest_session"] = baseline == out["boot_drivers"]
            out["boot_drivers_added"] = sorted(set(out["boot_drivers"]) - set(baseline))
            out["boot_drivers_removed"] = sorted(set(baseline) - set(out["boot_drivers"]))
        out["pc_firmware_entries"] = self.firmware_entries(self.pc_vars)
        out["tur_partition_unchanged"] = self.tur_unchanged()
        out["disk_allocated_gib"] = round(os.stat(self.disk).st_blocks * 512 / GIB, 1)

    def boot_records_by_start(self, rows) -> list:
        """Windows' boot records (H10) matched to the starts of this run; for a start without one, why."""
        rows = [r for r in (rows if isinstance(rows, list) else [rows] if rows else []) if parse_utc(r.get("time"))]
        starts = [(parse_utc((s.get("facts") or {}).get("windows_boot_utc")), s) for s in self.results["sessions"]]
        starts = sorted(((b, s) for b, s in starts if b is not None), key=lambda pair: pair[0])
        out = []
        for index, (boot, s) in enumerate(starts):
            following = starts[index + 1][0] if index + 1 < len(starts) else float("inf")
            mine = [r for r in rows if boot <= parse_utc(r["time"]) < following]
            entry = {"start": s.get("tag"), "boot_utc": (s.get("facts") or {}).get("windows_boot_utc")}
            if mine:
                first = min(mine, key=lambda r: parse_utc(r["time"]))
                entry.update(boot_ms=first.get("boot_ms"), written_utc=first.get("time"))
            elif s.get("mode") == "protected":
                entry["none"] = "a protected session: what Windows wrote went to a layer that was thrown away"
            else:
                entry["none"] = (f"none: the start was ended {s.get('end_requested_after_s')} s after QEMU started, "
                                 f"before Windows writes its record (about {BOOT_RECORD_AFTER_S} s kept where it matters)")
            out.append(entry)
        return out

    # -- phases -------------------------------------------------------------

    def phase_install(self, out: dict) -> None:
        # The password is kept before Setup starts: a later phase must be able to sign in.
        self.state["password"] = self.password
        self.state["installed"] = False
        self.save_state()
        installed = self.install()
        self.state["installed"] = installed
        if installed:
            self.state["installed_windows"] = {k: out.get(k) for k in ("windows", "image_index", "seconds",
                                                                       "disk_allocated_gib")}
            self.state["tur_partition"] = self.tur_partition
        else:
            self.did_not_do_its_work(f"not finished: Windows was not installed; stopped by {out.get('stopped_by')}")

    def phase_native0(self, out: dict) -> None:
        """Before any guest session: the boot state as the installation left it, the first native start, the baseline."""
        # The snapshot as the installation left it: the reference every later start is compared with, and
        # final's "before any guest session" (kept in the state file, never in the results).
        first = self.boot_state("installation")
        self.state["esp_before"] = (self.state.get("boot_state_previous") or {}).get("esp") or {}
        out["boot_state_before"] = {k: (first or {}).get(k) for k in ("file", "esp_files", "esp_error", "not_taken")}
        s = self.start_native("native-0", timeout=NATIVE_TIMEOUT_S)
        if not s.ready:
            self.stall_capture(s)
            if self.judge_silence(s) == watchdog.SILENT:       # Windows runs, TUR's agent is silent: once more
                self.end(s, "shutdown")
                out["silent_first"] = s.info.get("no_agent")
                s = self.start_native("native-0-again", timeout=NATIVE_TIMEOUT_S, expect_resume=True)
                if not s.ready:
                    self.stall_capture(s)
                    self.judge_silence(s)
        out["start_to_agent_s"] = s.info.get("start_to_agent_s")
        if not s.ready:
            out["error"] = "the first native start after the installation did not reach the agent"
            out["no_agent"] = s.info.get("no_agent")
            silent = (s.info.get("no_agent") or {}).get("state") == watchdog.SILENT
            self.end(s, "kill")
            self.boot_state("native-0", s)
            self.windows_ok = silent            # a silent agent is no evidence that Windows does not start
            if silent:
                self.did_not_do_its_work("not done: agent silent twice; no baseline was taken")
            return
        # The facts at the agent (run 48619184277 waited 45 s first) and again once Windows has written its
        # boot record, about 180 s after QEMU started: devices present 57 or 59 (report 5.16).
        baseline = self.facts(s)
        out["previous_end"] = s.info.get("previous_end")         # how the installation's last start ended
        out["baseline_boot_drivers"] = (baseline or {}).get("boot_drivers")
        self.state["baseline_boot_drivers"] = out["baseline_boot_drivers"]
        self.wait_for_boot_record(s)
        out["windows_boot_record"] = s.info.get("windows_boot_record")
        self.facts(s, f"{s.tag}-late", key="facts_late")
        out["facts_late"] = s.info.get("facts_late")
        self.end(s, "shutdown")
        out["end_seconds"] = s.info.get("end_seconds")
        out["forced_off"] = s.info.get("forced_off")
        out["boot_state_after"] = self.boot_state("native-0", s)
        out["pc_firmware_entries"] = self.firmware_entries(self.pc_vars)

    # -- TUR's firmware entry (phase native0b) --------------------------------

    TUR_BACKUP = "vars-pc.before-tur-entry.fd"     # under WORK/vm: never under OUT, removed with WORK

    def esp_partition(self) -> dict | None:
        """The EFI system partition as the launcher's survey reads it (index, GUID, first sector, length)."""
        loop = sh("sudo", "losetup", "--find", "--show", "--partscan", "--direct-io=on", str(self.disk)).stdout.strip()
        sh("sudo", "udevadm", "settle", check=False)
        try:
            _, survey, _ = tool("inspect", loop)
        finally:
            sh("sudo", "losetup", "-d", loop, check=False)
            sh("sudo", "udevadm", "settle", check=False)
        esp = next((p for p in survey.get("partitions", []) if p.get("role") == "esp"), None)
        if not esp or not all(esp.get(k) is not None for k in ("index", "part_guid", "first_lba", "sectors")):
            return None
        return {k: esp[k] for k in ("index", "part_guid", "first_lba", "sectors")}

    def restore_pc_vars(self, why: str) -> dict:
        """Put back the stand-in PC's variable store as it was before TUR's entry was written (the copy under
        WORK/vm), check it byte for byte, and record why. The entry is then gone for the rest of the run."""
        tur = self.state.setdefault("tur_entry", {})
        record: dict = {"why": why}
        try:
            original = pathlib.Path(tur["backup"]).read_bytes()
            temporary = self.pc_vars.with_name(self.pc_vars.name + ".new")
            temporary.write_bytes(original)
            os.replace(temporary, self.pc_vars)
            record["restored"] = self.pc_vars.read_bytes() == original
        except (OSError, KeyError) as error:
            record["restored"] = False
            record["error"] = f"{type(error).__name__}: {error}"[:200]
        tur.update(stage="restored" if record["restored"] else "restore failed", restored_because=why,
                   restored_utc=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()))
        self.log(f"TUR's firmware entry: the store from before it was put back ({why}): {record}")
        self.save_state()
        return record

    def phase_native0b(self, out: dict) -> None:
        """The control for TUR's firmware entry, before any guest session (report 5.17).

        1. The EFI system partition's identity from the launcher's survey; a copy of the PC's variable store
           under WORK/vm (never uploaded; removed with WORK).
        2. TUR's entry written by the launcher's own writer (write_tur_entry: "Fedora", first in BootOrder,
           pointing at \\EFI\\Microsoft\\Boot\\bootmgfw.efi), checked in memory and read back from the file.
           If that fails the store is as before: no start, and the trips run without the entry.
        3. A snapshot (only the variables can have changed), then one native start: 20 s, facts, a full
           shutdown, the snapshot. What Windows by itself did with a foreign first entry is the result.
        4. If that start does not reach the agent: the power button and the power cut as for any start, the
           snapshot, the copy put back and checked, one more native start to verify; the trips then run
           without the entry, or, if Windows does not start with its own variables either, not at all
           (windows_ok false; final still runs). If the phase runs out of time on the way, the copy is put
           back before it ends; if its step is stopped from outside, the next phase puts it back
           (run_phase: state tur_entry.stage)."""
        out["description"] = TUR_ENTRY_DESCRIPTION
        out["points_at"] = f"{ovmfvars.BOOTMGFW}: Windows' own boot manager, so that every start still reaches Windows"
        esp = self.esp_partition()
        out["esp"] = esp
        if esp is None:
            self.state["tur_entry"] = {"stage": "not written", "why": "the EFI system partition could not be read"}
            out["result"] = "not written: the EFI system partition could not be read; the trips run without the entry"
            self.did_not_do_its_work(f"not run: {out['result']}")
            return
        backup = self.vm / self.TUR_BACKUP
        fd = os.open(backup, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "wb") as handle:
            handle.write(self.pc_vars.read_bytes())
            handle.flush()
            os.fsync(handle.fileno())
        self.state["tur_entry"] = {"stage": "writing", "backup": str(backup), "description": TUR_ENTRY_DESCRIPTION}
        self.save_state()
        write = write_tur_entry(self.pc_vars, esp)
        out["write"] = write
        if not write.get("written"):
            same = self.pc_vars.read_bytes() == backup.read_bytes()
            if not same:
                out["restore"] = self.restore_pc_vars("the entry was not written as intended")
            self.state["tur_entry"].update(stage="not written", why=write.get("error"))
            out["result"] = f"not written ({write.get('error')}); the store is as before; the trips run without the entry"
            self.did_not_do_its_work(f"not run: {out['result']}")
            return
        self.state["tur_entry"].update(stage="written", number=write["number"], value_sha256=write["value_sha256"])
        self.save_state()
        out["boot_state_written"] = self.boot_state("tur-entry-written")
        self.state["tur_entry"]["stage"] = "starting"
        self.save_state()
        self.control_start(out, "native-0b", restore_on_budget=True)

    def phase_native0c(self, out: dict) -> None:
        """The second control start (report 5.19; one control start was confound 3 of 5.18): one more native
        start with TUR's entry first, as native0b left it (not written again), still before any guest session.
        The same checks as native0b (control_start: 20 s, facts, a full shutdown, the snapshot with where TUR's
        entry stands and which firmware variables the start wrote, the entry the firmware loaded) and the same
        safety net if this start does not reach the agent (the store from before TUR's entry put back and
        checked, one more start, native-0c-restored, to verify). Not started if TUR's entry is not in place.

        Unlike native0b, a step stopped from outside, or the phase's time running out during the start, does NOT
        put the store back: the entry has started Windows once already (native-0b), and a lost step says
        nothing against it. The record then says the phase did not finish, and the trips run with the entry."""
        tur = self.state.get("tur_entry") or {}
        out["description"] = TUR_ENTRY_DESCRIPTION
        out["points_at"] = f"{ovmfvars.BOOTMGFW}: Windows' own boot manager, as in native0b"
        if tur.get("stage") != "in place for the trips":
            out["result"] = (f"not started: TUR's entry is not in place (stage {tur.get('stage')!r}); a control start "
                             "needs it")
            self.did_not_do_its_work(f"refused: {out['result']}")
            return
        tur["stage"] = "starting native-0c"
        self.save_state()
        try:
            self.control_start(out, "native-0c", restore_on_budget=False)
        except BudgetExhausted:
            if tur.get("stage") in ("starting native-0c", "reached the agent"):
                tur["stage"] = "in place for the trips"
                self.save_state()
            raise

    def control_start(self, out: dict, tag: str, restore_on_budget: bool) -> None:
        """One native start with TUR's entry first, and its safety net (phases native0b and native0c)."""
        try:
            s = self.start_native(tag, timeout=NATIVE_TIMEOUT_S)
        except BudgetExhausted:
            if restore_on_budget:
                out["restore"] = self.restore_pc_vars(f"the phase's time ran out before or during {tag}'s start")
            raise
        out["start_to_agent_s"] = s.info.get("start_to_agent_s")
        out["firmware_loaded"] = s.info.get("firmware_loaded")
        if s.ready:
            self.state["tur_entry"]["stage"] = "reached the agent"
            self.save_state()
            self.settle(s, 20)
            facts = self.facts(s) or {}
            out["previous_end"] = s.info.get("previous_end")
            out["boot_drivers_same_as_baseline"] = (None if self.state.get("baseline_boot_drivers") is None
                                                    else facts.get("boot_drivers") == self.state["baseline_boot_drivers"])
            out["firmware_boot_device"] = (s.info.get("facts") or {}).get("firmware")
            self.end(s, "shutdown")
            out["end"] = self.how_it_ended(s)
            after = self.boot_state(tag, s)
            out["boot_state_after"] = after
            out["tur_entry_after"] = (after or {}).get("tur_entry")
            out["pc_vars_changed_by_this_start"] = (after or {}).get("pc_vars_changed")
            self.state["tur_entry"]["stage"] = "in place for the trips"
            out["result"] = ("written, Windows started by itself with it; " if tag == "native-0b" else
                             "Windows started by itself with TUR's entry first, a second time; ") + \
                f"after the start: {json.dumps(out['tur_entry_after'])}"
            return
        out["no_agent"] = s.info.get("no_agent")
        self.end(s, "shutdown")             # no agent: the power button for 90 s, then the power cut (end())
        self.boot_state(tag, s)
        out["restore"] = self.restore_pc_vars(f"{tag} did not reach the agent")
        n = self.start_native(f"{tag}-restored", timeout=NATIVE_TIMEOUT_S)
        n.info["purpose"] = "verifies the stand-in PC's variables as they were before TUR's entry"
        out["verify_start"] = {"start_to_agent_s": n.info.get("start_to_agent_s"), "no_agent": n.info.get("no_agent")}
        if n.ready:
            self.settle(n, 20)
            self.facts(n)
            out["verify_start"]["previous_end"] = n.info.get("previous_end")
            self.end(n, "shutdown")
            out["result"] = (f"{tag} did not reach the agent with TUR's entry; with the variables from before it "
                             "Windows started: the trips run without the entry")
        else:
            self.end(n, "shutdown")
            self.windows_ok = False
            out["result"] = (f"{tag} did not reach the agent with TUR's entry, nor {tag}-restored with the "
                             "variables from before it: Windows does not start by itself; the trips and states are "
                             "not run, final still runs")
        self.boot_state(f"{tag}-restored", n)

    # -- the separating run (report 5.22): states with TUR's entry first, then with Windows' first ---------

    def phase_states_a(self, out: dict) -> None:
        """`states` with TUR's stand-in entry first (as native0b left it): every native start through it."""
        self.scenario_states(out, suffix="-a", locked_guest=False)

    def phase_states_b(self, out: dict) -> None:
        """`states` again, the same code and limits, after swap: Windows' own entry first, TUR's second."""
        self.scenario_states(out, suffix="-b", locked_guest=False)

    SWAP_BACKUP = "vars-pc.before-swap.fd"         # under WORK/vm: never under OUT, removed with WORK

    def phase_swap(self, out: dict) -> None:
        """Between states-a and states-b (report 5.22): the stand-in PC's BootOrder changed to Windows' own entry
        first and TUR's second, the rest as it was (write_boot_order: the launcher's writer, checked in memory,
        replaced atomically, read back), then one ordinary native start, as native0b, with native0b's safety net:
        if it does not reach the agent, the store from before the swap is put back and verified by one more
        start (native-swap-restored), and states-b is not run (it would repeat states-a).

        Refused, and recorded, unless TUR's entry is in place and Windows is shut down cleanly: if the disk is
        not clean (the check-list, the hibernation file, or states-a's own verdict), a cleaning start runs first
        (cleaning_start) and the disk is looked at again; still not clean: no swap, states-b not run."""
        tur = self.state.get("tur_entry") or {}
        self.state["swap"] = {"stage": "not started"}
        if tur.get("stage") != "in place for the trips" or not tur.get("number"):
            out["result"] = f"refused: TUR's entry is not in place (stage {tur.get('stage')!r}); nothing to swap"
            self.state["swap"]["why"] = out["result"]
            self.did_not_do_its_work(out["result"])
            return
        out["before"] = self.volume_and_check()
        left = self.state.get("left_not_shut_down")
        if left or not self.clean_disk(out["before"]):
            why = left or "the check-list does not accept the disk"
            s = self.cleaning_start("native-swap-clean", f"cleaning start before the swap ({why})")
            out["cleaning_start"] = {"why": why, **self.how_it_ended(s)}
            out["after_cleaning_start"] = self.volume_and_check()
            if s.info.get("forced_off") or not self.clean_disk(out["after_cleaning_start"]):
                out["result"] = "refused: Windows is not shut down cleanly, even after a cleaning start"
                refused = out["after_cleaning_start"]["check"]["refusals"]
                out["result"] += (f" (forced off: {bool(s.info.get('forced_off'))}; the check-list: "
                                  f"{', '.join(refused) or 'accepts'}; hibernation file: "
                                  f"{self.system_hibernation(out['after_cleaning_start']['volume'])})")
                self.state["swap"]["why"] = out["result"]
                self.did_not_do_its_work(out["result"])
                return
            self.state.pop("left_not_shut_down", None)
        data = self.pc_vars.read_bytes()
        try:
            windows = ovmfvars.windows_entry(data, exclude=[tur["number"]])["number"]
        except ovmfvars.VarsError as error:
            out["result"] = f"refused: no Windows entry in the PC's BootOrder ({error})"[:400]
            self.state["swap"]["why"] = out["result"]
            self.did_not_do_its_work(out["result"])
            return
        old = [f"{n:04X}" for n in _boot_order(ovmfvars.current(data).get("BootOrder"))]
        order = [windows, tur["number"]] + [n for n in old if n not in (windows, tur["number"])]
        backup = self.vm / self.SWAP_BACKUP
        fd = os.open(backup, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        self.state["swap"] = {"stage": "writing", "backup": str(backup), "order": order}
        self.save_state()
        write = write_boot_order(self.pc_vars, order)
        out["write"] = write
        if not write.get("written"):
            if self.pc_vars.read_bytes() != backup.read_bytes():
                out["restore"] = self.restore_before_swap("the order was not written as intended")
            self.state["swap"].update(stage="not written", why=write.get("error"))
            out["result"] = f"not written ({write.get('error')}); states-b is not run"
            self.did_not_do_its_work(f"not run: {out['result']}")
            return
        self.state["swap"]["stage"] = "starting"
        self.save_state()
        out["boot_state_written"] = self.boot_state("swap-written")
        s = self.start_native("native-swap", timeout=NATIVE_TIMEOUT_S)
        out["start_to_agent_s"] = s.info.get("start_to_agent_s")
        out["firmware_loaded"] = s.info.get("firmware_loaded")
        if s.ready:
            self.settle(s, 20)
            self.facts(s)
            out["previous_end"] = s.info.get("previous_end")
            self.end(s, "shutdown")
            out["end"] = self.how_it_ended(s)
            after = self.boot_state("native-swap", s)
            out["boot_state_after"] = after
            out["pc_vars_changed_by_this_start"] = (after or {}).get("pc_vars_changed")
            out["boot_order_after"] = ((after or {}).get("pc_vars_boot_after") or {}).get("boot_order") or \
                self.firmware_entries(self.pc_vars).get("boot_order")
            self.state["swap"]["stage"] = "done"
            out["result"] = f"Windows' entry {windows} first, TUR's {tur['number']} second; Windows started by itself"
            return
        out["no_agent"] = s.info.get("no_agent")
        self.end(s, "shutdown")
        self.boot_state("native-swap", s)
        out["restore"] = self.restore_before_swap("native-swap did not reach the agent")
        n = self.start_native("native-swap-restored", timeout=NATIVE_TIMEOUT_S)
        n.info["purpose"] = "verifies the stand-in PC's variables as they were before the swap"
        out["verify_start"] = {"start_to_agent_s": n.info.get("start_to_agent_s"), "no_agent": n.info.get("no_agent")}
        if n.ready:
            self.settle(n, 20)
            self.facts(n)
            self.end(n, "shutdown")
            out["result"] = "native-swap did not reach the agent; with the order from before Windows started: states-b " \
                            "is not run"
        else:
            self.end(n, "shutdown")
            self.windows_ok = False
            out["result"] = "native-swap did not reach the agent, nor native-swap-restored: Windows does not start " \
                            "by itself; states-b and locked-guest are not run, final still runs"
        self.boot_state("native-swap-restored", n)

    def restore_before_swap(self, why: str) -> dict:
        """The stand-in PC's store as it was before the swap (TUR's entry first), checked byte for byte."""
        swap = self.state.setdefault("swap", {})
        record: dict = {"why": why}
        try:
            original = pathlib.Path(swap["backup"]).read_bytes()
            temporary = self.pc_vars.with_name(self.pc_vars.name + ".new")
            temporary.write_bytes(original)
            os.replace(temporary, self.pc_vars)
            record["restored"] = self.pc_vars.read_bytes() == original
        except (OSError, KeyError) as error:
            record["restored"] = False
            record["error"] = f"{type(error).__name__}: {error}"[:200]
        swap.update(stage="restored" if record["restored"] else "restore failed", restored_because=why)
        self.save_state()
        return record

    def phase_locked_guest(self, out: dict) -> None:
        """The guest at its lock screen closed by the power button (report 5.19), as its own phase (report 5.22),
        so that it runs whatever `states` leaves of its time. Needs Windows shut down cleanly (a protected session
        is attached only to a disk the check-list accepts)."""
        if self.state.get("left_not_shut_down"):
            out["locked_guest"] = {"not_run": f"Windows was not left shut down cleanly: {self.state['left_not_shut_down']}"}
            self.did_not_do_its_work(f"not run: {out['locked_guest']['not_run']}")
            return
        self.states_locked_guest(dict(out, ends_clean=True), into=out, tag="locked-guest")
        why = self.locked_guest_missing(out["locked_guest"])
        if why:
            self.did_not_do_its_work(why)

    def locked_guest_missing(self, record: dict) -> str | None:
        """Why the power button at a guest's lock screen was not measured, or None if it was."""
        if record.get("not_run"):
            return f"not run: {record['not_run']}"
        if (record.get("attach") or {}).get("exit"):
            return self.refused_guest(record["attach"])
        if record.get("start_error") or record.get("start_to_agent_s") is None:
            return "not run: the guest did not reach the agent, so it was never at its lock screen"
        if not record.get("locked"):
            return ("not run: Windows was not seen to be locked before the power button "
                    f"({record.get('lock_error') or record.get('lock')})")
        return None

    # -- the resume matrix (report 5.27) -------------------------------------------------------------------

    def phase_resume_matrix(self, out: dict) -> None:
        """Does a resume from hibernation fail more often with TUR's stand-in entry first in the firmware's boot
        order than with Windows' own first? `--matrix-attempts` hibernate-and-resume attempts on one Windows, the
        order alternating every attempt, each recorded at once (matrix.json, matrix.md, the heartbeat's check run).
        `--matrix-history`: what the hibernated session has behind it. `fast-startup` (the default): a Fast Startup
        shutdown and the start from it, the states phases' own steps (save_session, from_fast_startup, twice), as in
        the run whose resume failed on an Intel host; `cold`: a cold start with Fast Startup off.

        Parts: setup (hibernation on, Fast Startup on or off, TUR's entry there), one per order (done with
        matrix.needed() attempts that powered on a verified hibernation), and the boot order put back to what it was at entry. Counting, the
        test and the reading: ci/matrix.py. Nothing here repeats on its own: the attempts are a fixed list.

        With `--clock-conditions` the phase is the clock run instead (clock_run, report 5.32)."""
        if self.clock_conditions:
            self.clock_run(out)
            return
        per_order = {matrix.TUR: "tur-first", matrix.WINDOWS: "windows-first"}
        parts = self.declare_parts(["setup", *per_order.values(), "boot-order-restored"])
        ends = min(self.deadline, self.phase_started + (MATRIX_TOTAL_MINUTES - MATRIX_CLOSING_MINUTES) * 60)
        rows: list[dict] = []
        record = out["matrix"] = {"attempts_asked": self.matrix_attempts, "first": self.matrix_first,
                                  "history": self.matrix_history, "first_asked_after_s": RESUME_FIRST_ASK_S,
                                  "needed_per_order": matrix.needed(self.matrix_attempts), "rows": rows}
        self.matrix_record = record
        fast = self.matrix_history == matrix.FAST
        needed = matrix.needed(self.matrix_attempts * (2 if fast else 1))
        record["power_ons_needed_per_order"] = needed
        self.state["left_not_shut_down"] = "phase resume-matrix did not finish"      # until its end says otherwise
        self.matrix_save(record)
        try:
            began = time.time()
            why = self.matrix_setup(out)
            parts.set("setup", NOT_DONE if why else DONE, why or "", time.time() - began,
                      self.files_of(*out.get("setup_starts", [])))
            if not why:
                idle = 0
                for number, order in enumerate(matrix.orders(self.matrix_attempts, self.matrix_first), start=1):
                    left = (ends - time.time()) / 60
                    if left < MATRIX_ATTEMPT_LEAST_MINUTES:
                        record["stopped"] = f"the time budget: {left:.1f} minutes left before attempt {number}"
                        break
                    row = self.matrix_attempt(number, order, min(
                        ends, time.time() + MATRIX_ATTEMPT_MOST_MINUTES[self.matrix_history] * 60), record)
                    self.matrix_save(record)
                    idle = 0 if matrix.kind(row) in (*matrix.MEASURED, *matrix.BEFORE) or any(
                        matrix.kind(p) in matrix.MEASURED for p in row.get("power_ons") or []) else idle + 1
                    if idle >= MATRIX_GIVE_UP_AFTER:
                        record["stopped"] = f"{idle} attempts in a row measured nothing; the last: {row['outcome']}"
                        break
                record["reading"] = matrix.reading(rows, self.matrix_attempts)
                record["pooled"] = matrix.pooled(rows, self.matrix_attempts, self.matrix_history)
                record["stop_error_reading"] = matrix.stop_error_reading(rows, self.matrix_attempts)
                counts, starts = record["reading"]["counts"], record["pooled"]["counts"]
                for order, name in per_order.items():
                    measured = starts[order]["measured"]
                    mine = [r for r in rows if r["order"] == order]
                    early = sum(counts[order][k] for k in matrix.BEFORE)
                    parts.set(name, DONE if measured >= needed else NOT_DONE,
                              f"{measured} of {self.matrix_attempts // 2 * (2 if fast else 1)} power-ons from a saved session "
                              f"measured, {needed} needed"
                              + (f"; {early} failed at Fast Startup, before the hibernation" if early else "")
                              + (f"; stopped: {record['stopped']}" if record.get("stopped") else ""),
                              sum(r.get("seconds") or 0 for r in mine), ["matrix.json", "matrix.md"])
            else:
                self.did_not_do_its_work(f"not done: setup: {why}")
        finally:
            for machine in list(winvm.LIVE):
                machine.kill()
            stopped = [r["attempt"] for r in rows if r.get("stop_errors")]
            if stopped:
                # The attempts all ran and are all kept; the step fails so that it shows (report 5.30).
                self.phase_failures.append(f"Windows had a stop error in attempt {', '.join(map(str, stopped))} of {len(rows)} "
                                           "(the matrix went on; its parts say what was done)")
            self.matrix_save(record)
            began = time.time()
            restored = out["boot_order_restored"] = self.matrix_restore("the phase ends")
            parts.set("boot-order-restored", DONE if restored.get("restored") else NOT_DONE, restored.get("why", ""),
                      time.time() - began)
        self.boot_state("resume-matrix")
        if self.clean_disk(self.last_look):
            self.state.pop("left_not_shut_down", None)
        else:
            self.state["left_not_shut_down"] = "phase resume-matrix ended with a Windows that was not shut down cleanly"
            out["left_not_shut_down"] = True

    def matrix_save(self, record: dict) -> None:
        """matrix.json, matrix.md and the check run's line, now: a runner that dies keeps what it had measured."""
        self.write_now("matrix.json", json.dumps(record, indent=1, default=str) + "\n")
        self.write_now("matrix.md", matrix.markdown(record))
        if self.hb is not None:
            self.hb.progress = f"Resume matrix (T/W: whose entry first; R resumed, F fresh, S stalled, " \
                               f"d/f Fast Startup shutdown/resume failed, x not done, ~ no answer from the agent, ! stop error; " \
                               f"history {self.matrix_history}): " \
                               f"{matrix.compact(record['rows']) or 'none yet'}"
        self.save()

    def matrix_setup(self, out: dict) -> str | None:
        """What the attempts need: Windows shut down cleanly, hibernation on, Fast Startup on (history
        `fast-startup`) or off (`cold`) (one start, with the one recovery), TUR's stand-in entry in the store (native0b's, else written here as there). The boot
        order at entry is kept in the state file first. Returns why it could not be done, or None."""
        fast = self.matrix_history == matrix.FAST
        why = self.hibernation_on(out, fast)
        if why:
            return why
        entry = self.firmware_entries(self.pc_vars).get("boot_order") or []
        tur = self.state.get("tur_entry") or {}
        number = tur.get("number") if tur.get("stage") == "in place for the trips" else None
        state = self.state["matrix"] = {"stage": "running", "order_at_entry": entry, "wrote_entry": None}
        self.save_state()
        if number is None:
            esp = self.esp_partition()
            if esp is None:
                return "the EFI system partition could not be read, so TUR's entry could not be written"
            write = out["tur_entry_written"] = write_tur_entry(self.pc_vars, esp)
            if not write.get("written"):
                return f"TUR's entry was not written ({write.get('error')})"
            number = state["wrote_entry"] = write["number"]
        try:
            windows = ovmfvars.windows_entry(self.pc_vars.read_bytes(), exclude=[number])["number"]
        except (OSError, ovmfvars.VarsError) as error:
            return f"no Windows entry in the PC's BootOrder ({error})"
        state.update(tur=number, windows=windows)
        self.save_state()
        out["entries"] = {"at_entry": entry, "tur": number, "windows": windows, "tur_written_by_this_phase": state["wrote_entry"]}
        return None

    def hibernation_on(self, out: dict, fast: bool) -> str | None:
        """Windows shut down cleanly, hibernation on, Fast Startup as asked: one start, with the one recovery. Returns why it
        could not be done, or None. The matrix and the clock run begin with it."""
        tags = out["setup_starts"] = []
        self.last_look = self.volume_and_check()
        for again in ("", "-again"):
            s = self.start_native(f"matrix-setup{again}", timeout=NATIVE_TIMEOUT_S, expect_resume=True)
            tags.append(s.tag)
            if s.ready:
                try:
                    out["hibernation_setup"] = s.machine.agent.ps(gs.matrix_setup(fast), timeout=120).strip()[-900:]
                except AgentError as error:
                    out["hibernation_setup"] = f"error: {error}"
                self.note_stop_errors(s, None)          # what was there before the matrix is not the matrix's
            self.end(s, "shutdown", timeout=self.end_wait_s)
            if s.info.get("start_to_agent_s") is not None:
                break
            result, why = self.without_agent(s)
            if result != SILENT or again:
                return "agent silent twice" if result == SILENT else why
            tags.append("matrix-setup-recovery")
            if not self.recover(out, "matrix-setup-recovery", why):
                return "agent silent twice (the recovery start did not work)"
        said = out.get("hibernation_setup") or "error: Windows was not asked"
        if f"HiberbootEnabled={int(fast)}" not in said or "HibernateEnabled=1" not in said:
            return f"hibernation could not be set up ({said[-200:]})"
        self.last_look = self.volume_and_check()
        return None

    def matrix_restore(self, why: str) -> dict:
        """The stand-in PC's BootOrder as it was when the matrix began, and TUR's entry gone if the matrix wrote it:
        written with the swap's care and read back. An entry the firmware or Windows added meanwhile stays, last."""
        state = self.state.get("matrix") or {}
        record: dict = {"because": why, "restored": False}
        if state.get("stage") != "running":
            return dict(record, restored=True, why="the matrix had not changed the order")
        now = self.firmware_entries(self.pc_vars).get("boot_order") or []
        gone = [n for n in [state.get("wrote_entry")] if n and n in now]
        target = [n for n in state["order_at_entry"] if n in now]
        added = [n for n in now if n not in target and n not in gone]
        if target != state["order_at_entry"]:
            record["why"] = f"entries of the order at entry are gone: {sorted(set(state['order_at_entry']) - set(target))}"
        write = record["write"] = write_boot_order(self.pc_vars, target + added, remove=gone)
        record["boot_order"] = self.firmware_entries(self.pc_vars).get("boot_order")
        record["restored"] = bool(write.get("written")) and (record["boot_order"] or [])[:len(target)] == state["order_at_entry"]
        if added:
            record["why"] = f"entries added meanwhile are kept, last: {added}"
        if not record["restored"]:
            record.setdefault("why", write.get("error") or "the order read back is not the one at entry")
        state["stage"] = "restored" if record["restored"] else "restore failed"
        self.save_state()
        return record

    def note_stop_errors(self, s: Session, crashed: str | None, itself: bool = False) -> None:
        """Report 5.30: the stop errors Windows has logged since the last look (guestscripts.STOP_ERRORS: three records of
        its event log, no dump), each put into the row of the attempt whose start `crashed` had it. Which start that was
        follows from where this is read: in the start that restarted itself (`itself`), else in the start after it. Read
        after every restart, in every cleaning start and at every attempt's first start, so none is missed; only a stop
        error at the very end of the last attempt would be, and phase final's disk check lists those events."""
        record = self.matrix_record
        if record is None or not s.ready:
            return
        new: list[dict] = []
        for look in range(3 if itself else 1):
            if look:
                time.sleep(10)                  # Windows logs it about half a minute after the start: perhaps not yet
            try:
                value = s.machine.agent.json(gs.STOP_ERRORS, timeout=60)
            except (AgentError, ValueError) as error:
                s.info["stop_errors_not_read"] = str(error)[:200]
                continue
            new = matrix.new_stop_errors(value, self.stop_errors_seen, parse_utc)
            if new:
                break
        for e in new:
            e.update(start=crashed, read_in=s.tag, restarted_by_itself=itself,
                     automatic_restart_is_set=value.get("restarts_after_stop_error"))
        found = re.match(r"(?:matrix|clock)-(\d+)-(.*)", crashed or "")
        row = next((r for r in record["rows"] if found and r["attempt"] == int(found.group(1))), None)
        if row is None:
            if new:
                record.setdefault("stop_errors_elsewhere", []).extend(new)
            return
        where = {"resume": matrix.FROM_HIBERNATION}.get(found.group(2)) or (
            matrix.FROM_FAST if found.group(2).startswith("after-fast") else f"another start ({found.group(2)})")
        for e in new:
            row.setdefault("stop_errors", []).append(dict(e, after=where))
            self.log(f"  {crashed}: STOP ERROR {e['code']} ({', '.join(e['parameters'])}), after {where}")
        if itself and not new:
            row.setdefault("restarted_without_a_stop_error", []).append(crashed)

    # -- the clock run (report 5.32) -----------------------------------------------------------------------

    def clock_run(self, out: dict) -> None:
        """Does another clock for the stand-in PC, or the absence of its second serial port, avoid the stalls at the start
        from Fast Startup? `--matrix-attempts` attempts over the conditions of `--clock-conditions` (ci/clock.py: what each
        changes, the order, the counts, the rules). One attempt: a cold start, the Fast Startup shutdown, the start from
        it, a full shutdown, all on the same machine; no hibernation, and the firmware's boot order as it is. Each is
        recorded at once (clock.json, clock.md, the heartbeat's check run), and nothing repeats on its own.

        Parts: setup, and one per condition (done with clock.needed() measured attempts)."""
        conditions = self.clock_conditions
        blocks = self.matrix_attempts // len(conditions)
        parts = self.declare_parts(["setup", *conditions])
        ends = min(self.deadline, self.phase_started + (CLOCK_TOTAL_MINUTES - CLOCK_CLOSING_MINUTES) * 60)
        rows: list[dict] = []
        planned = clock.plan(conditions, self.matrix_attempts)
        record = out["clock_run"] = {"conditions": conditions, "attempts_asked": self.matrix_attempts, "attempts_planned": len(planned),
                                     "machines": {n: clock.machine(n) for n in conditions},
                                     "needed_per_condition": clock.needed(blocks), "dropped": {}, "rows": rows}
        self.matrix_record = record                     # note_stop_errors puts them into its rows
        self.state["left_not_shut_down"] = "phase resume-matrix (the clock run) did not finish"
        self.clock_save(record)
        try:
            began = time.time()
            self.set_clock(clock.TODAY)
            why = "" if planned else f"{self.matrix_attempts} attempts are fewer than the {len(conditions)} conditions"
            why = why or self.hibernation_on(out, True) or ""
            if not why and self.clean_disk(self.last_look):
                self.clock_probe(record)
            parts.set("setup", NOT_DONE if why else DONE, why, time.time() - began, self.files_of(*out.get("setup_starts", [])))
            if why:
                self.did_not_do_its_work(f"not done: setup: {why}")
                return
            idle: dict[str, int] = {}
            for number, condition in enumerate(planned, start=1):
                left = (ends - time.time()) / 60
                if left < CLOCK_ATTEMPT_LEAST_MINUTES:
                    record["stopped"] = f"the time budget: {left:.1f} minutes left before attempt {number}"
                    break
                if condition in record["dropped"]:
                    continue
                row = self.clock_attempt(number, condition, min(ends, time.time() + CLOCK_ATTEMPT_MOST_MINUTES * 60), record)
                self.clock_save(record)
                idle[condition] = 0 if matrix.kind(row) in clock.MEASURED else idle.get(condition, 0) + 1
                if idle[condition] >= clock.DROP_AFTER:
                    record["dropped"][condition] = f"{idle[condition]} attempts in a row measured nothing; the last: {row['outcome']}"
                if len(record["dropped"]) == len(conditions):
                    record["stopped"] = "every condition was given up"
                    break
            record["reading"] = clock.reading(rows, conditions, blocks, record.get("probe"))
            for name, counts in record["reading"]["counts"].items():
                least = clock.needed(blocks)
                mine = [r for r in rows if r["condition"] == name]
                parts.set(name, DONE if counts["measured"] >= least else NOT_DONE,
                          f"{counts['measured']} of {blocks} starts from Fast Startup measured, {least} needed"
                          + (f"; given up: {record['dropped'][name]}" if name in record["dropped"] else "")
                          + (f"; stopped: {record['stopped']}" if record.get("stopped") else ""),
                          sum(r.get("seconds") or 0 for r in mine), ["clock.json", "clock.md"])
        finally:
            for machine in list(winvm.LIVE):
                machine.kill()
            stopped = [r["attempt"] for r in rows if r.get("stop_errors")]
            if stopped:
                self.phase_failures.append(f"Windows had a stop error in attempt {', '.join(map(str, stopped))} of {len(rows)} "
                                           "(the clock run went on; its parts say what was done)")
            self.clock_save(record)
        self.boot_state("resume-matrix")
        if self.clean_disk(self.last_look):
            self.state.pop("left_not_shut_down", None)
        else:
            self.state["left_not_shut_down"] = "phase resume-matrix (the clock run) ended with a Windows that was not shut down cleanly"
            out["left_not_shut_down"] = True

    def set_clock(self, condition: str) -> None:
        """What the stand-in PC is made of from now on; in the state file, for a phase final after a stopped step."""
        self.clock_condition = self.state["clock_condition"] = condition
        self.save_state()

    def clock_save(self, record: dict) -> None:
        """clock.json, clock.md and the check run's line, now (as matrix_save)."""
        self.write_now("clock.json", json.dumps(record, indent=1, default=str) + "\n")
        self.write_now("clock.md", clock.markdown(record))
        if self.hb is not None:
            self.hb.progress = "Clock run (attempt:condition=outcome; R resumed from Fast Startup, F fresh, S stalled, d its shutdown " \
                               f"failed, x not done, ! stop error): {clock.compact(record['rows']) or 'none yet'}"
        self.save()

    def clock_line(self, s: Session, wait: float) -> dict:
        """Two readings of the interrupt lines, `wait` seconds apart (the settling of a cold start is such a wait)."""
        first = stallcpu.clock_sample(s.machine)
        self.settle(s, wait)
        last = stallcpu.clock_sample(s.machine)
        s.info["interrupt_lines"] = [first, last]
        return {"rate": clock.rate(first, last), "pins": last.get("pins")}

    def clock_probe(self, record: dict) -> None:
        """One cold start with the invariant time counter, if no condition has it: does Windows then leave the I/O APIC's
        clock line alone? About 70 s, and no attempt: nothing is said of stalls. Whatever happens here stops nothing."""
        if any(clock.split(n)[0] == clock.INVTSC for n in self.clock_conditions):
            return
        probe = record["probe"] = {"clock": clock.INVTSC}
        self.set_clock(clock.INVTSC)
        try:
            s = self.start_native("clock-probe", timeout=self.resume_wait_s)
            probe["seconds_to_agent"] = s.info.get("start_to_agent_s")
            if s.ready:
                probe["clock_line_per_s"] = self.clock_line(s, CLOCK_LINE_S)["rate"]
            probe["offered_to_windows"] = stallcpu.invariant_tsc(s.machine)
            self.end(s, "shutdown", timeout=self.end_wait_s)
            self.last_look = self.volume_and_check()
        except (RuntimeError, BudgetExhausted) as error:        # QEMU did not start with it, or the time ran out
            probe["error"] = str(error)[-300:]
            for machine in list(winvm.LIVE):
                machine.kill()
            self.last_look = self.volume_and_check()
        if self.clean_disk(self.last_look):
            self.set_clock(clock.TODAY)         # else the first attempt's cleaning start still uses this machine
        self.clock_save(record)

    def clock_attempt(self, number: int, condition: str, ends: float, record: dict) -> dict:
        """One attempt, its row in the record whatever happens (as matrix_attempt). No wait in it runs past `ends`."""
        row = {"attempt": number, "condition": condition, "outcome": f"{matrix.NOT_DONE}: not finished",
               "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "cpu": self.results["meta"].get("cpu"), "files": []}
        steps = Parts(clock.STEPS, saved=lambda: self.clock_save(record))
        row["steps"] = steps.records
        record["rows"].append(row)
        tags: list[str] = []
        began, whole = time.time(), self.deadline
        self.deadline = winvm.DEADLINE = min(whole, ends)
        try:
            self.clock_steps(row, steps, f"clock-{number:02d}", condition, tags)
        except BudgetExhausted as error:
            # The outcome, if there is one already (a stall whose cleaning start ran out of time), stays.
            if matrix.kind(row) == matrix.NOT_DONE:
                row["outcome"] = f"{matrix.NOT_DONE}: the attempt's time ran out ({error})"
            for machine in list(winvm.LIVE):
                machine.kill()
            self.last_look = None               # not known to be clean: the next attempt begins with a cleaning start
        except Exception as error:
            row["outcome"] = f"{matrix.NOT_DONE}: harness error: {type(error).__name__}: {error}"[:300]
            raise
        finally:
            self.deadline = winvm.DEADLINE = whole
            row["seconds"] = round(time.time() - began, 1)
            row["files"] = self.files_of(*tags)
            self.log(f"=== clock run, attempt {number} ({condition}): {row['outcome']} in {row['seconds']:.0f} s")
        return row

    def clock_steps(self, row: dict, steps: Parts, tag: str, condition: str, tags: list[str]) -> None:
        """A cold start, the Fast Startup shutdown, the start from it, a full shutdown; after anything else a cleaning start
        ON THE SAME MACHINE, because it may take up the session that was saved there."""
        def start(name: str, wait: float) -> tuple[Session, float]:
            began = time.time()
            s = self.start_native(f"{tag}-{name}", timeout=wait)
            tags.append(s.tag)
            return s, began

        def end(s: Session) -> None:
            self.end(s, "shutdown", timeout=self.end_wait_s)
            self.last_look = self.volume_and_check()

        def clean(name: str, why: str) -> Session:
            s = self.cleaning_start(f"{tag}-{name}", why, quick=True)
            tags.append(s.tag)
            self.last_look = self.volume_and_check()
            row.setdefault("cleaning_starts", []).append({"why": why, "clean": self.clean_disk(self.last_look), **self.how_it_ended(s)})
            return s

        if not self.clean_disk(self.last_look):
            row["cleaned_first_with"] = self.clock_condition
            clean("before", "Windows was not shut down cleanly before this attempt")
            if not self.clean_disk(self.last_look):
                row["outcome"] = f"{matrix.NOT_DONE}: Windows could not be shut down cleanly before the attempt"
                return
        self.set_clock(condition)

        # The cold start. Without an answer the attempt is given up: no recovery, no second try.
        s, began = start("start", self.resume_wait_s)
        row["hyperv"], row["cold_start_seconds_to_agent"] = s.machine.hyperv_used, s.info.get("start_to_agent_s")
        if not s.ready:
            end(s)
            why = self.without_agent(s)[1]
            steps.set("start", NOT_DONE, why, time.time() - began, self.files_of(s.tag))
            row["outcome"] = f"{matrix.NOT_DONE}: the cold start: {why}"
            if s.info.get("forced_off"):
                self.last_look = None
            return
        line = self.clock_line(s, MATRIX_SETTLE_S)
        row["clock_line_cold_per_s"], row["pins_cold"] = line["rate"], line["pins"]
        before = self.boot_now(s)
        s.info["agent_log"] = self.read_agent_log(s.machine)
        self.note_stop_errors(s, s.start_before)
        steps.set("start", DONE, "", time.time() - began, self.files_of(s.tag))

        began = time.time()
        result, why = self.save_session(s, "hybrid")
        row["fast_startup_shutdown_seconds"] = s.info.get("end_seconds")
        steps.set("fast-startup-shutdown", result, why, time.time() - began, self.files_of(s.tag))
        if result != DONE:
            row["outcome"] = f"{matrix.FAST_SHUTDOWN if result == FAILED else matrix.NOT_DONE}: {why}"
            if s.info.get("forced_off"):
                self.last_look = None
            return

        # The return from Fast Startup: what this run is about.
        s, began = start("after-fast", CLOCK_RETURN_WAIT_S)
        row["seconds_to_agent"] = s.info.get("start_to_agent_s")
        if s.ready:
            now = self.boot_now(s)
            mark, clock_now = parse_utc(before.get("now")), parse_utc(now.get("now"))
            since = matrix.after_mark(now.get("boot_types"), mark, clock_now, parse_utc) if mark and clock_now else []
            row["boot_type"] = said = str(since[0].get("type")) if since else ""
            row["outcome"] = {"0x1": matrix.RESUMED, "0x0": matrix.FRESH}.get(said, f"{matrix.NOT_DONE}: boot type {said or 'not read'}")
            line = self.clock_line(s, CLOCK_LINE_S)
            row["clock_line_return_per_s"], row["pins_return"] = line["rate"], line["pins"]
            if len(since) > 1:
                self.note_stop_errors(s, s.tag, itself=True)
            kind = matrix.kind(row)
            steps.set("start-from-fast-startup", DONE if kind == matrix.RESUMED else FAILED if kind == matrix.FRESH else NOT_DONE,
                      f"Windows logged boot type {said or 'none'}", time.time() - began, self.files_of(s.tag))
            began = time.time()
            end(s)
            row["last_shutdown_seconds"] = s.info.get("end_seconds")
            tidy = not s.info.get("forced_off") and self.clean_disk(self.last_look)
            steps.set("shutdown", DONE if tidy else FAILED, "" if tidy else f"ended by {self.ended_by(s)}",
                      time.time() - began, self.files_of(s.tag))
            if not tidy:
                self.last_look = None
            return
        end(s)
        why = self.without_agent(s)[1]
        missing_agent = s.info.get("no_agent") or {}
        stalled = missing_agent.get("state") == watchdog.STALLED
        row["no_agent"], row["processors"] = missing_agent.get("evidence"), (missing_agent.get("evidence") or {}).get("processors")
        row["outcome"] = f"{matrix.STALLED if stalled else matrix.NOT_DONE}: {why}"      # kept now: the cleaning start may run out of time
        steps.set("start-from-fast-startup", FAILED if stalled else NOT_DONE, why, time.time() - began, self.files_of(s.tag))
        self.last_look = None                   # until the cleaning start has said otherwise
        began = time.time()
        c = clean("clean", f"after this attempt: {matrix.kind(row)}, ended by {self.ended_by(s)}")
        steps.set("shutdown", DONE if self.clean_disk(self.last_look) else FAILED, "by the cleaning start", time.time() - began, self.files_of(c.tag))
        if missing_agent.get("state") == watchdog.SILENT:
            seen = {"from": matrix.FROM_FAST, "outcome": row["outcome"]}
            self.judge_by_log(seen, c.tag, before)
            row["outcome"] = seen["outcome"] if matrix.kind(seen) in matrix.MEASURED else f"{row['outcome']}; {seen['why']}"

    def write_now(self, name: str, text: str) -> None:
        """A file of the evidence, whole and on the disk: a runner that dies keeps what it had measured."""
        temporary = self.out / (name + ".new")
        with open(temporary, "w") as handle:
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, self.out / name)

    def boot_now(self, s: Session) -> dict:
        """guestscripts.BOOT_NOW, asked up to three times; {} if it was never answered."""
        for _ in range(3):
            try:
                value = s.machine.agent.json(gs.BOOT_NOW, timeout=60)
                types = value.get("boot_types")
                value["boot_types"] = types if isinstance(types, list) else [types] if types else []
                return value
            except (AgentError, ValueError) as error:
                s.info["boot_now_error"] = str(error)[:200]
                time.sleep(5)
        return {}

    def matrix_attempt(self, number: int, order: str, ends: float, record: dict) -> dict:
        """One attempt, its row added to the record's rows whatever happens, its steps saved as they end. No wait in it runs past `ends`."""
        row = {"attempt": number, "order": order, "outcome": f"{matrix.NOT_DONE}: not finished",
               "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
               "hibernate_seconds": None, "image_verified": None, "seconds_to_agent": None, "boot_type": None,
               "cpu": self.results["meta"].get("cpu"), "files": []}
        steps = Parts(matrix.STEPS[self.matrix_history], saved=lambda: self.matrix_save(record))
        row["steps"] = steps.records
        record["rows"].append(row)
        tags: list[str] = []
        began, whole = time.time(), self.deadline
        self.deadline = winvm.DEADLINE = min(whole, ends)
        try:
            self.matrix_steps(row, steps, f"matrix-{number:02d}", order, tags)
        except BudgetExhausted as error:
            row["outcome"] = f"{matrix.NOT_DONE}: the attempt's time ran out ({error})"
            for machine in list(winvm.LIVE):
                machine.kill()
            self.last_look = None           # not known to be clean: the next attempt begins with a cleaning start
        except Exception as error:
            row["outcome"] = f"{matrix.NOT_DONE}: harness error: {type(error).__name__}: {error}"[:300]
            raise
        finally:
            self.deadline = winvm.DEADLINE = whole
            row["seconds"] = round(time.time() - began, 1)
            row["files"] = self.files_of(*tags)
            self.log(f"=== matrix attempt {number} ({order}): {row['outcome']} in {row['seconds']:.0f} s")
        return row

    def matrix_steps(self, row: dict, steps: Parts, tag: str, order: str, tags: list[str]) -> None:
        """The order written and read back; Windows shut down cleanly; a start (history `fast-startup`: ended by a Fast
        Startup shutdown, and the start from that); `shutdown /h`; the image read on the disk; the power-on; what
        came of it; and Windows left shut down cleanly for the next attempt. Each step's result is in row["steps"];
        the row's outcome names the first that went wrong, and nothing after it is asked."""
        fast = self.matrix_history == matrix.FAST
        starts = row["power_ons"] = []      # every power-on from a saved session (report 5.30), one entry each

        def power_on(which: str, outcome: str, why: str, agent: str, entry_read: str | None) -> None:
            if entry_read == other:
                outcome, why = f"{matrix.NOT_DONE}: the firmware started Boot{other}, not Boot{wanted}", why
            starts.append({"from": which, "outcome": outcome, "why": why, "agent": agent})

        def loaded(s: Session) -> str | None:
            if (s.info.get("second_channel") or {}).get("answered"):
                row.setdefault("answered_on_the_second_port", []).append(s.tag)
            return (s.info.get("firmware_loaded") or {}).get("number")

        state = self.state["matrix"]
        tur, windows = state["tur"], state["windows"]
        wanted, other = (tur, windows) if order == matrix.TUR else (windows, tur)
        now = self.firmware_entries(self.pc_vars).get("boot_order") or []
        new = [wanted, other] + [n for n in now if n not in (wanted, other)]
        row["boot_order"] = new
        write = write_boot_order(self.pc_vars, new) if now != new else {"written": True}
        steps.set("order", DONE if write.get("written") else NOT_DONE, write.get("error") or "")
        if not write.get("written"):
            row["outcome"] = f"{matrix.NOT_DONE}: the order was not written ({write.get('error')})"
            return

        def clean(name: str, why: str) -> Session:
            s = self.cleaning_start(name, why, quick=True)
            tags.append(s.tag)
            self.last_look = self.volume_and_check()
            row.setdefault("cleaning_starts", []).append(
                {"why": why, "clean": self.clean_disk(self.last_look), **self.how_it_ended(s)})
            return s

        def clean_and_read(why: str, since: dict, key: str) -> Session | None:
            """The cleaning start after an attempt that did not end well, and the boot types Windows had logged since the
            session was saved (run 48674813843's stalled resume had logged 0x2). None if the attempt's time ran out in
            it: that must not cost the outcome, which the row has already."""
            try:
                c = clean(f"{tag}-clean", why)
                row[key] = self.boot_types_since(c, since)
                return c
            except BudgetExhausted as error:
                row["cleaning_start_not_done"] = str(error)[:200]
                for machine in list(winvm.LIVE):
                    machine.kill()
                self.last_look = None
                return None

        def wrong_entry(s: Session) -> bool:
            """The firmware's own line names the OTHER order's entry (an unreadable line decides nothing)."""
            read = (s.info.get("firmware_loaded") or {}).get("number")
            row.setdefault("firmware_loaded", []).append(read)
            return read == other

        def step(name: str, work, recovery: str) -> str:
            """One step with a start in it: work(again), once more after one recovery (twice), as `states` does. If it
            was not done, the row's outcome says so and the steps after it are not asked."""
            began, first = time.time(), len(tags)

            def recovered() -> None:
                tags.append(recovery)
                self.last_look = self.volume_and_check()

            result, why = self.twice(row, recovery, work, recovered)
            steps.set(name, result, why, time.time() - began, self.files_of(*tags[first:]))
            if result != DONE:
                early = {"fast-startup-shutdown": matrix.FAST_SHUTDOWN, "start-from-fast-startup": matrix.FAST_RESUME}
                row["outcome"] = f"{early[name]}: {why}" if result == FAILED and name in early else \
                    f"{matrix.NOT_DONE}: {f'the start before the hibernation: {why}' if result == FAILED else why}"
                if live:                    # a Windows that started, but not as asked: nothing more is measured on it
                    s = live.pop()
                    self.end(s, "shutdown", timeout=self.end_wait_s)
                    self.last_look = self.volume_and_check()
                if name == "start-from-fast-startup" and result == FAILED and not self.clean_disk(self.last_look):
                    clean_and_read(f"after this attempt: {matrix.FAST_RESUME}", before,
                                   "boot_types_logged_since_the_fast_startup_shutdown")
                elif (self.state.get("last_end") or {}).get("forced_off"):
                    self.last_look = None   # a power cut: the next attempt begins with a cleaning start
            return result

        before: dict = {}
        live: list[Session] = []            # the start that runs now
        wrong: list[bool] = []

        def start(name: str) -> tuple[str, str]:
            s = self.start_native(f"{tag}-{name}", timeout=self.resume_wait_s)
            tags.append(s.tag)
            if s.ready:
                row.setdefault("cold_start_seconds_to_agent", s.info.get("start_to_agent_s"))
                wrong.append(wrong_entry(s))
                live.append(s)
                return DONE, ""
            self.end(s, "shutdown", timeout=self.end_wait_s)
            self.last_look = self.volume_and_check()
            newest_silent[:] = [s]
            return self.without_agent(s)

        newest_silent: list[Session] = []

        def windows_now() -> dict:
            """Settled, then Windows' boot time, its clock and its newest boot types."""
            self.settle(live[-1], MATRIX_SETTLE_S)
            return self.boot_now(live[-1])

        if not self.clean_disk(self.last_look):
            s = clean(f"{tag}-before", "Windows was not shut down cleanly before this attempt")
            if s.info.get("forced_off") or not self.clean_disk(self.last_look):
                row["outcome"] = f"{matrix.NOT_DONE}: Windows could not be shut down cleanly before the attempt"
                return

        # The cold start. A silent agent: one recovery, once more; then this attempt is given up.
        if step("start", lambda again: start(("start" if fast else "cold") + again), f"{tag}-recovery") != DONE:
            return
        before = windows_now()
        # In every attempt, not only after a cleaning start: it covers the starts of the attempt before too (report 5.32).
        live[-1].info["agent_log"] = self.read_agent_log(live[-1].machine)
        self.note_stop_errors(live[-1], live[-1].start_before)
        row["cold_boot_type"] = ((before.get("boot_types") or [{}])[0] or {}).get("type")

        if fast:
            def fast_shutdown() -> tuple[str, str]:
                s = live.pop()
                result, why = self.save_session(s, "hybrid")
                row["fast_startup_shutdown_seconds"] = s.info.get("end_seconds")
                row["fast_startup_image"] = dict(self.image_facts(self.last_look), asked=self.AGENT_ENDS["hybrid"],
                                                 written_by=self.ended_by(s))
                return result, why

            def from_fast(again: str) -> tuple[str, str]:
                nonlocal before
                if again:                   # the recovery used up the saved session: make another first
                    result, why = start("start-for-the-next")
                    if result == DONE:
                        before = windows_now()
                        result, why = fast_shutdown()
                    if result != DONE:
                        return (result if result == SILENT else NOT_DONE), f"no Fast Startup session to start from: {why}"
                result, why = start("after-fast" + again)
                if result != DONE:
                    if not again:
                        s = newest_silent[0]
                        stalled = (s.info.get("no_agent") or {}).get("state") == watchdog.STALLED
                        # A silent one is judged below, once the recovery start has read Windows' log.
                        power_on(matrix.FROM_FAST, matrix.STALLED if stalled else f"{matrix.NOT_DONE}: {why}", why,
                                 matrix.SILENT_AGENT, loaded(s))
                        row["fast_startup_image_afterwards"] = self.image_facts(self.last_look)
                    return result, why
                row["fast_startup_seconds_to_agent"] = live[-1].info.get("start_to_agent_s")
                shut, before = before, windows_now()
                mark, now = parse_utc(shut.get("now")), parse_utc(before.get("now"))
                since = matrix.after_mark(before.get("boot_types"), mark, now, parse_utc) if mark and now else []
                row["fast_startup_boot_type"] = said = str(since[0].get("type")) if since else ""
                if not again:               # one per attempt counts, the first; the second try only leads to the hibernation
                    power_on(matrix.FROM_FAST, {"0x1": matrix.RESUMED, "0x0": matrix.FRESH}.get(
                        said, f"{matrix.NOT_DONE}: boot type {said or 'not read'}"), f"Windows logged boot type {said or 'none'}",
                             matrix.ANSWERED, loaded(live[-1]))
                return self.from_fast_startup(said)

            if step("fast-startup-shutdown", lambda again: fast_shutdown(), f"{tag}-recovery") != DONE:
                return
            saved_at = before
            result = step("start-from-fast-startup", from_fast, f"{tag}-recovery-2")
            if starts and starts[0]["agent"] == matrix.SILENT_AGENT and matrix.kind(starts[0]) == matrix.NOT_DONE \
                    and "firmware started" not in starts[0]["outcome"]:
                self.judge_by_log(starts[0], f"{tag}-recovery-2", saved_at)
            if result != DONE:
                return

        # The hibernation, and what the disk says of it: TUR's own reader, never Windows' word.
        began, s = time.time(), live.pop()
        result, why = self.save_session(s, "hibernate")
        row["hibernate_seconds"] = s.info.get("end_seconds")
        row["image"] = dict(self.image_facts(self.last_look), asked="shutdown /h", written_by=self.ended_by(s))
        row["image_verified"] = result == DONE and row["image"]["resume_element"] is True
        if result == DONE and not row["image_verified"]:
            result, why = NOT_DONE, f"the boot configuration's resume element is {row['image']['resume_element']}"
        steps.set("hibernate", result, why, time.time() - began, self.files_of(s.tag))
        if not row["image_verified"]:
            row["outcome"] = f"{matrix.NOT_DONE}: no verified hibernation to resume from: {why}"
            if s.info.get("forced_off"):
                self.last_look = None
            return
        if any(wrong):
            row["outcome"] = f"{matrix.NOT_DONE}: the firmware started Boot{other}, not Boot{wanted}, before the hibernation"
            return

        # The power-on.
        began = time.time()
        s = self.start_native(f"{tag}-resume", expect_resume=True, timeout=self.resume_wait_s)
        tags.append(s.tag)
        row["seconds_to_agent"] = s.info.get("start_to_agent_s")
        if s.ready:
            after = self.boot_now(s)
            row["agent"] = matrix.ANSWERED
            outcome, row["why"] = matrix.answered(before, after, parse_utc)
            if matrix.kind({"outcome": outcome}) == matrix.RESUMED and "no boot type" in row["why"]:
                time.sleep(10)                                  # the event may not have been written yet
                outcome, row["why"] = matrix.answered(before, self.boot_now(s) or after, parse_utc)
            if len(matrix.after_mark(after.get("boot_types"), parse_utc(before.get("now")) or 0,
                                     parse_utc(after.get("now")) or 0, parse_utc)) > 1:
                self.note_stop_errors(s, s.tag, itself=True)    # it restarted before it was asked to shut down
            row["good_resume_state"] = stallcpu.capture_good(s.machine)
            s.info["agent_log"] = self.read_agent_log(s.machine)
            self.end_record(s)
            row["windows_says_of_the_start_before"] = (s.info.get("previous_end") or {}).get("verdict")
            row["boot_type"] = self.boot_type_since(s, before) or None
        self.end(s, "shutdown", timeout=self.end_wait_s)
        row["last_shutdown_seconds"] = s.info.get("end_seconds") if s.ready else None
        if s.ready:
            row["last_shutdown_button"] = s.info.get("power_button_after_request")
        self.last_look = look = self.volume_and_check()
        row["image_afterwards"] = self.image_facts(look)
        if row["seconds_to_agent"] is None:
            result, why = self.without_agent(s)
            row["no_agent"] = (s.info.get("no_agent") or {}).get("evidence")
            row["woken_by_a_key_press"] = bool(s.info.get("woken_by_a_key_press"))
            stalled = (s.info.get("no_agent") or {}).get("state") == watchdog.STALLED
            row["agent"] = matrix.SILENT_AGENT
            outcome, row["why"] = (matrix.STALLED if stalled else f"{matrix.NOT_DONE}: {why}"), why
        wrong_at_resume = wrong_entry(s)
        if wrong_at_resume:
            outcome = f"{matrix.NOT_DONE}: the firmware started Boot{other}, not Boot{wanted}, at the resume"
        # Kept now: the cleaning start below may run out of the attempt's time, and must not cost the outcome.
        row["outcome"] = outcome
        kind = matrix.kind(row)
        power_on(matrix.FROM_HIBERNATION, outcome, row.get("why") or "", row["agent"], loaded(s))
        steps.set("power-on", DONE if kind == matrix.RESUMED else FAILED if kind in matrix.MEASURED else NOT_DONE,
                  row.get("why") or outcome, time.time() - began, self.files_of(s.tag))
        if s.info.get("forced_off") or row["seconds_to_agent"] is None or not self.clean_disk(look):
            c = clean_and_read(f"after this attempt: {matrix.kind(row)}, ended by {self.ended_by(s)}", before,
                               "boot_types_logged_since_the_hibernation")
            silent = (s.info.get("no_agent") or {}).get("state") == watchdog.SILENT and not wrong_at_resume
            if c is not None and silent:
                # The rule of report 5.30: Windows' own log says what a power-on with a silent agent was, or nothing does.
                self.judge_by_log(starts[-1], c.tag, before)
                row["why"] = starts[-1]["why"]
                if matrix.kind(starts[-1]) in matrix.MEASURED:
                    row["outcome"] = starts[-1]["outcome"]
                    steps.set("power-on", DONE if matrix.kind(row) == matrix.RESUMED else FAILED, row["why"])

    def judge_by_log(self, power_on: dict, read_in: str, before: dict) -> None:
        """A power-on whose agent was silent and that was not stalled, by Windows' log as the start `read_in` read it
        (matrix.by_windows_log): its outcome becomes "resumed" or "fresh start", marked as judged so, or stays not done."""
        try:
            record = json.loads((self.out / "facts" / f"{read_in}-end-record.json").read_text())
        except (OSError, ValueError):
            record = {}
        outcome, why = matrix.by_windows_log(record.get("events") or [], parse_utc(before.get("now")),
                                             parse_utc(record.get("now")), parse_utc, matrix.RESUME_TYPE[power_on["from"]])
        power_on["why"] = why
        if outcome is not None:
            power_on["outcome"] = f"{outcome}: the agent silent, by Windows' own log"

    def boot_types_since(self, s: Session, before: dict) -> list[str]:
        """The boot types in this start's end record that Windows logged after it was told to hibernate."""
        try:
            record = json.loads((self.out / "facts" / f"{s.tag}-end-record.json").read_text())
        except (OSError, ValueError):
            return []
        mark, now = parse_utc(before.get("now")), parse_utc(record.get("now"))
        if mark is None:
            return []
        events = [e for e in record.get("events") or [] if e.get("p") == "Kernel-Boot" and e.get("id") == 27]
        return [boot_type_of(e) or "?" for e in matrix.after_mark(events, mark, now or float("inf"), parse_utc)]

    def boot_type_since(self, s: Session, before: dict) -> str | None:
        return (self.boot_types_since(s, before) or [None])[0]

    def image_facts(self, look: dict) -> dict:
        """The hibernation file and the boot configuration's resume element as TUR's reader finds them: the state,
        the signature, the size and the first 64 bytes that every survey already keeps. No memory contents."""
        volume = look.get("volume") or {}
        windows = next((v for k, v in volume.items() if k.endswith(" Windows") and isinstance(v, dict)), {})
        header = windows.get("hiberfil") or {}
        return {"state": windows.get("hibernation"), "signature": header.get("magic_text"), "size": header.get("size"),
                "head_hex": header.get("head_hex"),
                "resume_element": (volume.get("boot configuration") or {}).get("resume_pending"),
                "refusals": (look.get("check") or {}).get("refusals")}

    @staticmethod
    def refused_guest(attach: dict | None) -> str:
        """The outcome of a phase whose only guest the launcher did not attach."""
        attach = attach or {}
        why = "; ".join(filter(None, [", ".join(attach.get("refusals") or []), attach.get("error")]))
        return f"refused: the launcher did not let the guest start ({why or 'no reason given'})"

    def phase_trip(self, out: dict, number: int) -> None:
        """One registered round trip of H1: the disk as TUR's guest in DIRECT mode, then Windows by itself.

        If the native start does not reach the agent, H1's kill criterion is met ("needs repair ... to
        start in either direction"): the later trips and `states` are not started, because a further
        direct session on a disk Windows cannot start from by itself could only make it worse and its
        results could not be attributed; `final` still runs, as a second native attempt. A guest start
        that fails while the native one works is recorded as the kill met in the guest direction; the
        later trips still run (Windows is unharmed, and the other identities are their own question)."""
        identity, tpm = TRIP_PLAN[number]
        hyperv = TRIP_HYPERV[number]
        closing = "shutdown" if number % 2 else "powerdown"
        out.update(trip=number, identity=identity, tpm=tpm, hyperv_asked=hyperv, balloon_asked=hyperv == "full",
                   guest_closed_by="Windows' own shutdown" if closing == "shutdown" else "the ACPI power button")
        tag = f"guest-{number}"
        g = self.start_guest(tag, identity=identity, tpm=tpm, hyperv=hyperv, balloon=hyperv == "full",
                             timeout=TRIP_GUEST_TIMEOUT_S)
        via_layer = False
        if g.info.get("refused"):
            # The check-list refused a volume Windows shut down completely: a finding about the check-list.
            # Record what it saw and still measure the trip through a layer that is committed at the end
            # (the experiment switch exists only for protected mode).
            out["direct_start_refused"] = g.info.get("attach")
            out["volume_when_refused"], out["check_when_refused"] = self.inspect()
            self.results["sessions"].append(g.info)
            g = self.start_guest(f"{tag}-layer", mode="protected", allow_hibernated=True, identity=identity,
                                 tpm=tpm, hyperv=hyperv, balloon=hyperv == "full", timeout=TRIP_GUEST_TIMEOUT_S)
            via_layer = True
        out["via_layer"] = via_layer
        if g.info.get("refused") or not g.machine:
            out["guest"] = {"refused": g.info.get("attach"), "start_error": g.info.get("start_error")}
            self.results["sessions"].append(g.info)
            self.did_not_do_its_work(self.refused_guest(g.info.get("attach")) + "; only the native start ran")
        else:
            if g.ready:
                self.settle(g, 30)
                self.facts(g)
                self.doing(f"{tag}: Windows' own disk check")
                try:
                    g.info["disk_check"] = g.machine.agent.json(gs.DISK_CHECK, timeout=600)
                except (AgentError, ValueError) as error:
                    g.info["disk_check"] = {"error": str(error)[:200]}
                if "guest" in BOOT_RECORD_TRIPS.get(number, ()):
                    self.wait_for_boot_record(g)
            self.end(g, closing, timeout=POWER_BUTTON_WAIT_S if closing == "powerdown" else 420)
            if via_layer:
                code, value = self.finish_layer(g, "commit")
                out["committed_layer"] = {"exit": code, "committed": value.get("committed"),
                                          "seconds": value.get("commit_seconds"), "bytes": value.get("bytes_in_layer")}
                self.close_layer_session(g)
            out["guest"] = {k: g.info.get(k) for k in (
                "start_to_agent_s", "hyperv", "balloon_device", "end", "end_seconds", "end_answer", "end_error",
                "power_button_not_obeyed_after_s", "restarted_instead", "forced_off", "no_agent",
                "dead_end_screens_seen", "repair_screens_seen", "early_screens", "end_requests", "end_probe",
                "power_button_after_request", "disk_check", "detach", "tur_partition_unchanged", "volume_after",
                "previous_end", "windows_boot_record", "qemu_priority", "start_error", "firmware_loaded", "guest_store",
                "guest_restarted_itself", "guest_restart_limit", "locked_at_end", "qemu_exit_reason")}
            out["guest"]["identity_reported"] = {k: ((g.info.get("facts") or {}).get("product") or {}).get(k)
                                                 for k in ("name", "uuid", "serial")}
            out["guest"]["devices"] = {k: (g.info.get("facts") or {}).get(k)
                                       for k in ("devices_present", "devices_known", "devices_changes")}
            out["check_after_guest"] = self.volume_and_check()
            out["boot_state_after_guest"] = self.boot_state(tag, g)
        started = time.time()
        try:
            n = self.start_native(f"native-{number}", timeout=NATIVE_TIMEOUT_S)
        except BudgetExhausted:
            # Not a measured failure: the phase's time ran out before or during the native start. The later
            # trips are still not started (a trip is native -> guest -> native; two direct sessions without a
            # native start between them would not be the registered trip), but H1's kill is not claimed.
            self.stop_trips(out, number, f"Windows by itself was not seen to start: the phase's time ran out "
                                         f"{time.time() - started:.0f} s into its native start", kill=False)
            raise
        if n.ready:
            self.settle(n, 20)
            self.facts(n)
            if "native" in BOOT_RECORD_TRIPS.get(number, ()):
                self.wait_for_boot_record(n)
        self.end(n, "shutdown")
        out["native"] = {k: n.info.get(k) for k in (
            "start_to_agent_s", "end_seconds", "end_answer", "end_error", "restarted_instead", "forced_off", "no_agent",
            "dead_end_screens_seen", "repair_screens_seen", "early_screens", "end_requests", "end_probe",
            "power_button_after_request", "previous_end", "windows_boot_record", "qemu_priority", "firmware_loaded",
            "locked_at_end", "qemu_exit_reason")}
        out["native"]["devices"] = {k: (n.info.get("facts") or {}).get(k)
                                    for k in ("devices_present", "devices_known", "devices_changes")}
        out["native"]["boot_drivers_same_as_baseline"] = (
            None if not (n.info.get("facts") or {}).get("boot_drivers") or self.state.get("baseline_boot_drivers") is None
            else n.info["facts"]["boot_drivers"] == self.state["baseline_boot_drivers"])
        out["boot_state_after_native"] = self.boot_state(f"native-{number}", n)
        guest_ok = bool(g.ready)
        # Repair or recovery screens: the watchdog's minute samples and the early samples (every 5 s for the
        # first 90 s). H1's kill counts recovery, stop errors and a failed resume (watchdog.KILL_SCREENS),
        # as before; a disk repair or an update being undone is recorded, not a kill by itself.
        repairs = sorted(set(g.info.get("dead_end_screens_seen") or []) | set(n.info.get("dead_end_screens_seen") or [])
                         | set(g.info.get("repair_screens_seen") or []) | set(n.info.get("repair_screens_seen") or []))
        out["h1"] = {"guest_reached_agent": guest_ok, "native_reached_agent": n.ready,
                     "repair_or_recovery_screens_seen": repairs,
                     "screens_sampled_early": {"guest": (g.info.get("early_screens") or {}).get("samples"),
                                               "native": (n.info.get("early_screens") or {}).get("samples")},
                     "kill_criterion_met": (not guest_ok) or (not n.ready) or bool(watchdog.KILL_SCREENS & set(repairs))}
        if not n.ready:
            self.stop_trips(out, number, "Windows by itself did not reach the agent after the guest session")
            if not guest_ok:
                self.windows_ok = False
                out["stopped"] = f"after trip {number}: Windows reached the agent in neither configuration"

    def stop_trips(self, out: dict, number: int, why: str, kill: bool = True) -> None:
        self.state["trips_stopped"] = (f"H1's kill criterion met in trip {number}: {why}" if kill
                                       else f"trip {number} was cut short: {why}")
        out["stops_the_later_trips"] = self.state["trips_stopped"]
        self.save_state()

    def phase_final(self, out: dict) -> None:
        self.scenario_final(out)

    def _guest_hv(self, out: dict, which: str) -> None:
        tag = f"guest-hv-{which}"
        g = self.start_guest(tag, mode="protected", hyperv=which, balloon=(which == "full"), timeout=TRIP_GUEST_TIMEOUT_S)
        out.update({k: g.info.get(k) for k in ("attach", "start_error", "hyperv_asked", "hyperv", "balloon_asked",
                                               "balloon_device", "start_to_agent_s", "no_agent")})
        if g.machine:
            if g.ready:
                self.settle(g, 20)
                value = self.facts(g) or {}
                out["devices_with_problems"] = value.get("devices_with_problems")
                out["boot_type"] = value.get("boot_type")
            self.end(g, "shutdown" if g.ready else "kill")
            out["end_seconds"], out["forced_off"] = g.info.get("end_seconds"), g.info.get("forced_off")
            self.finish_layer(g, "discard")
            out["discard"] = (g.info.get("discard") or {}).get("exit")
            self.close_layer_session(g)
            out["tur_partition_unchanged"] = g.info.get("tur_partition_unchanged")
            out["boot_state_after"] = self.boot_state(tag, g, session_vars=self.vm / f"vars-{tag}.fd")
        else:
            self.results["sessions"].append(g.info)
            self.did_not_do_its_work(self.refused_guest(g.info.get("attach")))
        self.state.setdefault("hyperv_works", {})[which] = bool(g.ready and g.info.get("start_error") is None)

    def phase_guest_hv_basic(self, out: dict) -> None:
        self._guest_hv(out, "basic")

    def phase_guest_hv_full(self, out: dict) -> None:
        self._guest_hv(out, "full")

    def phase_controller(self, out: dict) -> None:
        works = self.state.get("hyperv_works", {})
        choice = "full" if works.get("full") else "basic" if works.get("basic") else "none"
        out["hyperv_chosen"] = choice
        out["hyperv_chosen_because"] = {"full": works.get("full"), "basic": works.get("basic")}
        self.scenario_controller(out, hyperv=choice)
        parts = {tag: out.get(tag) or {} for tag in ("on-ahci", "secure-boot-enforced")}
        why = [f"{tag}: {part.get('not_run') or self.refused_guest(part.get('attach'))}" for tag, part in parts.items()
               if part.get("not_run") or (part.get("attach") or {}).get("exit")]
        if len(why) == len(parts):
            self.did_not_do_its_work("not run: neither part ran (" + "; ".join(why) + ")")

    # -- driver -------------------------------------------------------------

    def cleanup(self) -> dict:
        """No QEMU, no view, no loop device, no stale layer: only what this experiment made under its work directory."""
        report = cleanup_mod.clean(self.work)
        for stale in self.store.glob("*/session.json"):
            sh("sudo", "rm", "-f", str(stale), str(stale.parent / "shadow.img"), check=False)
        for stale in self.store.glob("*/layer.json"):
            sh("sudo", "rm", "-f", str(stale), check=False)
        return report

    def heartbeat_machine(self):
        return winvm.LIVE[-1] if winvm.LIVE else None

    def skip_reason(self, name: str) -> str | None:
        if name in ALWAYS_EXCLUDED:
            return "excluded: no Remote Desktop (the owner's licence decision of 16 November 2026)"
        if name != "install" and not self.state.get("installed"):
            return "the installation did not finish (or did not run in this job)"
        if not self.windows_ok and name != "final":
            return "Windows no longer starts; see the earlier phases"
        if name.startswith(("trip-", "states", "resume-matrix")) and self.state.get("trips_stopped"):
            return f"not started: {self.state['trips_stopped']}"
        if name == "states-b" and (self.state.get("swap") or {}).get("stage") != "done":
            swap = self.state.get("swap") or {}
            return (f"not started: the order was not swapped (swap: {swap.get('stage', 'not run')}"
                    f"{'; ' + str(swap['why'])[:200] if swap.get('why') else ''}); states-b would repeat states-a")
        if name == "install":
            need, reserve = INSTALL_NEEDS_MINUTES, 0
        else:
            need, reserve = PHASE_MINUTES.get(name) or ESTIMATE_MINUTES.get(name, 30), self.final_reserve
        if self.budget_minutes_left() < need + reserve:
            kept = f", {reserve} kept for final" if reserve else ""
            return f"time budget: {self.budget_minutes_left():.0f} minutes left, about {need} needed{kept}"
        return None

    def run_phase(self, name: str, env: dict | None = None) -> int:
        """One phase. Returns 0 when the harness ran (whatever it found), 1 when it failed."""
        self.hb = heartbeat.Heartbeat(name, self.out, self.work, image=self.disk,
                                      check_run_id=self.state.get("check_run_id"), env=env,
                                      secrets=[self.password], machine=self.heartbeat_machine,
                                      history=self.state.get("heartbeat_history") or [])
        self.hb.start()
        crashed = False
        record: dict = {"started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(self.phase_started)),
                        "limit_minutes": self.phase_minutes,
                        "ends_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(self.deadline)),
                        "budget_minutes_left": round(self.budget_minutes_left(), 1)}
        self.results["phases"][name] = record
        try:
            # A step stopped by its limit can leave its QEMU running (it has its own session): this
            # phase's first act is to remove what is left, and to record that something was.
            self.doing(f"phase {name}: removing what an earlier step left")
            left = self.cleanup()
            if left.get("processes") or left.get("views_removed") or left.get("loops_detached"):
                record["left_by_an_earlier_step"] = left
            if "qemu" not in self.results["meta"]:
                self.host_facts()
            # Phase native0b's step stopped from outside (its time limit, a lost process) while TUR's entry was
            # being written or tried: put the store from before back before anything else starts.
            if name != "native0b" and (self.state.get("tur_entry") or {}).get("stage") in ("writing", "written",
                                                                                         "starting"):
                record["tur_entry_restored"] = self.restore_pc_vars(
                    f"phase native0b did not finish (stage {self.state['tur_entry']['stage']}); put back before {name}")
                scenario = self.results["scenarios"].get("native0b")
                if isinstance(scenario, dict):
                    scenario["restored_by_a_later_phase"] = record["tur_entry_restored"]
            if name != "resume-matrix" and (self.state.get("matrix") or {}).get("stage") == "running":
                record["boot_order_restored"] = self.matrix_restore(f"phase resume-matrix did not finish; before {name}")
                self.state["left_not_shut_down"] = "phase resume-matrix was stopped in the middle of an attempt"
                self.state["last_end"] = {"start": "a start of resume-matrix", "end": "the phase was stopped", "forced_off": True}
            reason = self.skip_reason(name)
            if reason:
                record["status"], record["reason"] = "not run", reason
                self.results["scenarios"][name] = {"not_run": reason}
                self.log(f"=== phase {name}: NOT RUN: {reason}")
            else:
                out: dict = {}
                self.results["scenarios"][name] = out
                self.save()
                self.log(f"=== phase {name} ({self.minutes_left():.0f} minutes for it, "
                         f"{self.budget_minutes_left():.0f} of the budget)")
                try:
                    method = getattr(self, "phase_" + name.replace("-", "_"), None)
                    if name.startswith("trip-"):
                        self.phase_trip(out, int(name.split("-", 1)[1]))
                    elif method is not None:
                        method(out)
                    else:
                        getattr(self, f"scenario_{name}")(out)
                    undone = missing(self.parts.records) if self.parts else []
                    record["status"] = self.phase_outcome or (f"not done: {', '.join(undone)}" if undone else "ran")
                    if self.phase_failures:
                        # Measured, not a harness error, but the step fails so that it shows (restart_guest).
                        crashed = True
                        record["status"] = "failed: " + "; ".join(self.phase_failures)
                        out["phase_failed"] = list(self.phase_failures)
                except BudgetExhausted as error:
                    out["stopped"] = f"the time ran out inside this phase: {error}"
                    record["status"] = "stopped by the time limit"
                    self.log(f"=== phase {name}: {out['stopped']}")
                except Exception as error:  # noqa: BLE001
                    crashed = True
                    out["harness_error"] = f"{type(error).__name__}: {error}"[:600]
                    out["harness_trace"] = traceback.format_exc().strip().splitlines()[-6:]
                    record["status"] = "harness error"
                    self.log(traceback.format_exc())
        except Exception as error:  # noqa: BLE001  (in the bookkeeping around the phase)
            crashed = True
            record["status"] = "harness error"
            record["harness_error"] = f"{type(error).__name__}: {error}"[:600]
            self.log(traceback.format_exc())
        finally:
            try:
                self.doing(f"phase {name}: cleanup")
                record["cleanup"] = {k: v for k, v in self.cleanup().items() if v}
            except Exception as error:  # noqa: BLE001
                crashed = True
                record["cleanup_error"] = str(error)[:300]
            record["minutes"] = round((time.time() - self.phase_started) / 60, 1)
            status = str(record.get("status") or "stopped")
            if self.parts is None:              # a phase of one part: itself
                record["parts"] = [{"name": name, "asked": True, "evidence": [], "seconds": round(record["minutes"] * 60),
                                    "result": DONE if status == "ran" else f"{NOT_DONE}: {record.get('reason') or status}"}]
            for item in record["parts"]:
                if item["result"] == f"{NOT_DONE}: not reached":
                    item["result"] += f" ({status})"
            record["windows_ok_after"] = self.windows_ok
            record["heartbeat"] = {"api": self.hb.last_api, "accepted": self.hb.api_accepted,
                                   "calls": self.hb.api_calls, "errors": self.hb.errors}
            self.results["meta"]["finished_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
            try:
                self.save()
            except Exception as error:  # noqa: BLE001
                crashed = True
                self.log(f"results not saved: {error}")
            self.hb.stop(final=f"phase {name}: {record.get('status', 'harness error')}, "
                               f"{record['minutes']} min, windows_ok {self.windows_ok}")
            # The check run's id, if it was created during the phase, and the last lines for the next phase
            # (already redacted; the state file is never uploaded).
            self.state["heartbeat_history"] = self.hb.carried()
            self.save_state()
            self.github_outputs(crashed)
        return 1 if crashed else 0

    def github_outputs(self, crashed: bool) -> None:
        """Step outputs for the workflow: later phase steps run only when the installation finished."""
        path = os.environ.get("GITHUB_OUTPUT")
        if not path:
            return
        try:
            with open(path, "a") as handle:
                handle.write(f"installed={'yes' if self.state.get('installed') else 'no'}\n")
                handle.write(f"windows_ok={'yes' if self.windows_ok else 'no'}\n")
                handle.write(f"harness_failed={'yes' if crashed else 'no'}\n")
        except OSError as error:
            self.log(f"step outputs not written: {error}")


def clock_argument(text: str) -> list[str]:
    """clock.parse for argparse, which keeps only an ArgumentTypeError's own words."""
    try:
        return clock.parse(text)
    except ValueError as error:
        raise argparse.ArgumentTypeError(str(error))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--phase", required=True, choices=PHASES + OPTIONAL_PHASES + sorted(ALWAYS_EXCLUDED))
    parser.add_argument("--work", required=True)
    parser.add_argument("--iso", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--budget-minutes", type=float, default=150)
    parser.add_argument("--install-minutes", type=float, default=INSTALL_DEFAULT_MINUTES,
                        help="the longest the unattended installation may take (also cut to the budget)")
    parser.add_argument("--job-started", type=float, default=0, help="when the CI job started (epoch seconds)")
    parser.add_argument("--job-minutes", type=float, default=0, help="the CI job's own limit in minutes")
    parser.add_argument("--matrix-attempts", type=int, choices=MATRIX_ATTEMPTS, default=16,
                        help="phase resume-matrix: hibernate-and-resume attempts, half of them per entry order")
    parser.add_argument("--matrix-first", choices=("tur", "windows"), default="tur",
                        help="phase resume-matrix: whose entry is first in the first attempt")
    parser.add_argument("--matrix-history", choices=(matrix.FAST, matrix.COLD), default=matrix.FAST,
                        help="phase resume-matrix: what the hibernated session has behind it: a Fast Startup shutdown and "
                             "the start from it, as in the states phases, or a cold start")
    parser.add_argument("--clock-conditions", type=clock_argument, default=[], metavar="A,B,...",
                        help="phase resume-matrix: the clock run of report 5.32 instead of the matrix, over these conditions "
                             f"({', '.join(clock.CONDITIONS)}); --matrix-attempts says how many attempts. Empty: the matrix")
    args = parser.parse_args(argv)
    # The token is for the heartbeat only: out of the environment before QEMU, swtpm or the launcher start.
    env = dict(os.environ)
    os.environ.pop("GITHUB_TOKEN", None)
    try:
        experiment = Experiment(args)
    except Exception:  # noqa: BLE001
        traceback.print_exc()
        return 1
    return experiment.run_phase(args.phase, env)


if __name__ == "__main__":
    sys.exit(main())
