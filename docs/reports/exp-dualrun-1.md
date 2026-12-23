<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# exp-dualrun-1 — the person's own Windows, started inside TUR from its real partitions (experiment)

> **Update (23 December 2026, after the second matrix): 51268409935 on
> `bdb15ca`** (section 5.31), on an Intel Xeon 6975P-C. Five of 13 power-ons
> from a saved session failed with TUR's stand-in entry first, three of 14
> with Windows': **undetermined** by the rules fixed before it. But **TUR's
> entry first is not needed for a stall.** In five of the eight stalls
> Windows' clock interrupt no longer arrived; in four of these the interrupt
> controller's table was visibly wrong. Who wrote it wrong is not known. No
> stop error this time, in too few resumes to conclude anything.
>
> **Update (23 December 2026, the first matrix): the resume matrix, 51242775389 on
> `f164c57`** (section 5.29), on an AMD EPYC 9V74: sixteen
> hibernate-and-resume attempts, the entry order alternating. One of six counted
> resumes failed with TUR's stand-in entry first, none of seven with Windows':
> **undetermined** by the rules fixed before it. The two stalls of the run were
> not in the firmware but in Windows' kernel. New: six of twelve resumed
> Windows crashed (stop error 0x3B) at the shutdown that followed.
>
> **Update (23 December 2026, later): the repeat of the separating run,
> 51222898415 on `4842a4c`** (section 5.26), on a third kind of host (Intel
> Xeon Platinum 8573C). With TUR's stand-in entry first **the resume from
> hibernation worked this time**, as did the Fast Startup shutdown. With
> Windows' entry first the Fast Startup shutdown worked, but the test agent
> did not answer in the start after it, so **the hibernation and its resume
> were not tried**. Resumes so far: one of three with TUR's entry first, two
> of two with Windows'. **Whether the entry matters is still undetermined.** A
> guest at its lock screen did not obey the power button.
>
> **Update (23 December 2026): the separating run, 48697718409 on `0d6aac3`,
> answered half its question** (section 5.24). On an Intel host with TUR's
> stand-in entry first, Windows' Fast Startup shutdown and the start after
> it worked, and the resume from hibernation stalled. The check-list then
> wrongly refused a cleanly shut down Windows, so the comparison pass with
> Windows' entry first did not run: **entry and host are still not
> separated.** The false refusal is fixed in code, not yet re-run; the
> repeat run and its predictions are in section 5.25.
>
> **Update (11 December 2026, later): a fourth complete run**, 48674813843
> on `da2f50e`, arm A of 5.19 (section 5.21): with the guest's firmware
> store a mirror of the PC's and Windows started in the guest through
> `BootNext`, **TUR's stand-in entry stayed first through five round trips
> and every later start**, and Windows wrote no firmware variable. New open
> point: in `states`, with every native start going through TUR's stand-in
> entry, Windows' Fast Startup shutdown never finished and the resumed
> Windows stalled; this run was also on a different host (AMD instead of
> Intel), so the cause is not separated (section 5.22 proposes how).
>
> **Update (11 December 2026): a third complete run**, 48649937193 on
> `e3cb988` (section 5.18): five more round trips without repair, the
> check-list's refusals reproduced, and TUR's own firmware entry measured
> for the first time. **Windows displaced it**: after two round trips
> TUR's entry, written first in the stand-in PC's `BootOrder`, was third,
> behind two "Windows Boot Manager" entries Windows wrote, and the PC
> started Windows' entry; a native start with the entry and no guest
> session before it changed nothing. A remedy is proposed, not built
> (section 5.19). The shutdown after a resume was refused because Windows
> was locked (exit 1271). The paragraph below is from 10 December.
>
> **Status (10 December 2026, fourth engineer): the experiment stage has
> run to the end twice.** Run 48592965021 on `db063ef` made one round trip
> (section 5.12). Run 48619184277 on `2f0b3aa` made **the five registered
> round trips** (trips 3 to 5 with the stand-in PC's identity carried, trip
> 5 without a TPM) and the `states` scenario (section 5.16): Microsoft's
> Windows 11 Enterprise evaluation, installed unattended in a virtual
> machine standing in for a PC, started directly from the same disk as
> TUR's guest five times and by itself after each, with no repair in either
> direction, the same boot-start drivers, and only the three files Windows
> writes on every start changed on the EFI system partition. A Fast Startup
> shutdown and a hibernation of the real Windows were both refused by the
> check-list. **Against that: after a resume from hibernation Windows did
> not shut down when asked and was powered off (section 5.16, cause not
> known); Windows rewrote the stand-in PC's firmware boot entries after
> the first two guest sessions and left a duplicate entry; the evaluation
> was never activated; there was no BitLocker; both configurations are
> QEMU/KVM virtual machines on a CI runner.** H1 and H8 are supported for
> this case, H2 partly (its refusal and isolation halves supported for
> this case, kills not run), H3, H4, H6 and H10 partly; H5, H7's criterion
> and H9 are not measured; nothing is killed (section 1). Starting an
> installed Windows from its own disk in a virtual machine is not new
> (section "Prior art"). Pull request 131. The
> hypotheses were committed first (`01d0df6`), before any run. Earlier: the
> synthetic tests pass, 31 of 31 (section 5.0); the licence terms were read
> (section 2.1) and the owner, as licensee, decided on 16 November 2026 to
> run the evaluation on GitHub without Remote Desktop. Two earlier
> experiment runs ended without a result (43782185137: the TPM under
> AppArmor; 48440550631: the runner was lost after about 67 minutes and
> nothing was kept); the harness was rebuilt in between (section 5.11).

```text
TUR DEVELOPMENT REPORT

Task ID:          exp-dualrun-1 (time-boxed research spike `dualrun`)
Subsystem:        Windows applications (the last route: the person's own
                  Windows as a guest); storage safety; no TUR service changed
Build ID:         not applicable: this task builds no image
Source revision:  exp/dualrun (pull request 131); the experiment runs of
                  sections 5.12 and 5.16 are on db063ef and 2f0b3aa

SUMMARY
- What changed: an experiment, not a feature. A prototype launcher
  (tests/experiments/dualrun/tur-dualrun) that inspects a disk holding
  Windows without mounting it, refuses in plain words when starting it would
  be unsafe, gives the guest Windows' partitions and nothing else through a
  device-mapper view, runs sessions on a copy-on-write layer that can be
  thrown away, kept or undone, and writes the guest's firmware boot entry.
  A CI experiment that installs Microsoft's evaluation of Windows 11
  unattended in a virtual machine standing in for a PC, starts the same disk
  as TUR's guest and back, and injects faults.
- Why: the owner asked for the person's existing Windows to run inside TUR
  without a restart, as the route that makes every Windows program work, and
  then (14 November 2026) made it the centre of TUR's direction.

FILES
- Added: tests/experiments/dualrun/** (README with the registered
  hypotheses, tur-dualrun, dualrunlib/, guest/, ci/),
  .github/workflows/exp-dualrun.yml, docs/reports/exp-dualrun-1.md,
  docs/reports/exp-dualrun-breakthrough-draft.md (a draft for the owner)
- Modified: none
- Removed: none

BUILD
- Command: none. Python and shell only; syntax-checked, never run on a
  development machine.
- Result: not applicable
- Warnings: none

TESTS
- Unit tests: the synthetic job, no Microsoft software: **31 of 31 pass**
  (run 43769505329 on `39de56d`; 30 of 30 in 43764669843 and 43757600470
  before the dropped-write case); section 5.0
- Integration tests: stage `experiment`, run 48592965021 on `db063ef`
  (10 December 2026, dispatched by hand, all eight phases, 37 minutes,
  green): one native→guest→native round trip, a final native start with
  Windows' own checks, four protected sessions; section 5.12. Run
  48619184277 on `2f0b3aa` (10 December 2026, dispatched by hand, all nine
  phases, 64.5 minutes, green): five round trips, the `states` scenario,
  a final native start; section 5.16. Run 48649937193 on `e3cb988`
  (10 December 2026, hand-started, all ten phases, green): TUR's firmware
  entry and its control, five round trips, `states`, a final native
  start; section 5.18. Earlier runs 43782185137, 48440550631 and
  48646976259 ended without a result (section 5)
- Boot tests: NOT RUN (nothing here changes TUR's boot)
- Hardware tests: NOT RUN (no hardware runner; every "native" start is a
  virtual machine; the owner's PC procedure is section 10)
- Performance tests: NOT RUN (start times in sections 5.12 and 5.16 are
  from nested virtualisation and are not a performance measurement)

DIAGNOSTICS
- Log paths: CI artifacts exp-dualrun-synthetic, exp-dualrun-terms;
  for run 48592965021 exp-dualrun-0-checks to exp-dualrun-8-controller
  (one per phase) and exp-dualrun-experiment (results.json, results.md,
  host-monitor.jsonl, preflight.json, medium-check.json, facts/,
  sessions/<start>/); for run 48619184277 exp-dualrun-0-checks to
  exp-dualrun-9-final and exp-dualrun-experiment (the same files, plus
  facts/<start>-end-record.json and boot-state/NN-<start>.json)
- Diagnostic bundle path: not applicable
- Relevant error IDs: TUR-DUALRUN-001 to -072 (experiment-local, section 3.4)

RECOVERY
- Rollback procedure: delete the branch; nothing outside
  tests/experiments/dualrun, the workflow and this report is touched
- Recovery tested: NOT RUN (the experiment's own fault injection is
  section 5.3)

KNOWN LIMITATIONS
- Section 13.

NEXT SAFE ACTION
- Section 5.17: harness changes the second run's anomalies call for
  (keep Windows' answer to every shutdown request and try the power
  button before a power cut; read "how the start before ended" correctly
  after a resume; an end-of-scenario verdict that counts a forced
  power-off; device identifiers, not only counts; a TUR entry in the
  stand-in PC's firmware variables; early screen samples), unit-tested
  with stand-ins, then one hand-started run with predictions registered
  first. The five trips and `states` of section 5.15 are done (5.16).
  The harness changes are implemented (commit `e6366f2`, with the control
  phase `native0b`) and the predictions are registered (5.17); that run
  is 48649937193 (5.18). Next: the lead decides on section 5.19 (a guest
  variable store that mirrors the PC's, started through BootNext; the
  harness's forced retry after a "locked" refusal), then implementation,
  unit tests, registered predictions and one hand-started run.
  (23 December 2026: done, sections 5.20 to 5.24. Next: the repeat of the
  separating run, section 5.25.)
  (23 December 2026, later: done, section 5.26; it did not separate the
  causes. Next: close the harness gaps listed there, then one run with many
  resumes in alternating order; proposed, not implemented.)
```

## The answer

**The third run (48649937193, section 5.18), in virtual machines:** five
more round trips with no repair either way, the check-list's two refusals
reproduced, and one thing measured for the first time that matters for
TUR's own start. TUR's firmware entry, written first in the stand-in PC's
`BootOrder`, survived a native start untouched; but after the first two
round trips Windows had written two entries of its own ahead of it, and
from then on the stand-in PC started Windows' entry, not TUR's. The run
points at the guest's separate variable store as the cause (inferred, not
shown); section 5.19 proposes a guest store that mirrors the PC's, and it
is not built. The shutdown after a resume from hibernation did not
complete because Windows was locked and refused it (exit 1271); the power
button was not obeyed either, which is not explained.

**Six times, in virtual machines: yes; and one thing went wrong that has
nothing to do with the guest.** In run 48619184277 (section 5.16) the
same kind of Windows 11 installation made the five registered round
trips: started directly as TUR's guest (twice with the guest's own
machine identity, three times with the stand-in PC's identity carried,
once without a TPM), then by itself, five times each. All ten starts
reached TUR's agent, without repair as far as Windows' own start records
show; Windows' disk check was clean inside every guest session; no
sector was written outside Windows' partitions in any session; TUR's
partition was unchanged after every one; the 45 boot-start drivers were
the same in every native start; and a snapshot of the EFI system
partition and both firmware variable stores after **every** start showed
that the three boot files that changed in the first run (BCD, BCD.LOG,
BOOTSTAT.DAT) change on every start, native or guest, and nothing else
does. The check-list refused a real Fast Startup shutdown and a real
hibernation; a Fast Startup volume started anyway on a throw-away layer
made Windows start afresh and discard its saved session inside the layer,
and the next native start resumed the saved session untouched.

Against that, plainly: after a resume from hibernation (no guest session
had written to the disk since) Windows did not shut down when asked and
was powered off after 421 s; why is not known. Windows rewrote the
stand-in PC's firmware boot entries in the first two native starts after
guest sessions and left two identical "Windows Boot Manager" entries; on
a real PC that could move TUR's own entry, which this run did not have.
Carrying the PC's identity reached Windows as intended, but whether it
makes Windows see fewer changes is not established. The evaluation was
never activated, there was no BitLocker, and both "PCs" are virtual
machines on a CI runner (section 5.16, 5.17).

**The first time** (run 48592965021, section 5.12), a
Windows 11 installed unattended on the stand-in PC's configuration (an
emulated NVMe disk, its own firmware variables, SMBIOS identity and TPM)
started from the same disk as TUR's guest: directly, through TUR's
device-mapper view, with TUR's partition hidden as zeros, a different
machine identity, a different disk serial and its own TPM, and with no
Hyper-V enlightenments and no memory device. It reached TUR's test agent
in 41.4 s and shut down in 9.2 s. Windows then started by itself again
(34.1 s, and 33.5 s at the final start). Windows' own checks found
nothing wrong: the volume not dirty, its online scan and `chkdsk /scan`
without problems, the same 45 boot-start drivers as before the guest
session, both NTFS volumes clean with no hibernation data, the guest's
copy of the partition table unchanged, TUR's partition byte-identical.
Four more guest sessions on throw-away layers (two enlightenment sets,
the AHCI controller, Secure Boot enforced) started in 20.7 to 23.8 s and
were discarded without a write outside Windows' partitions.

What the two runs together do **not** show, plainly: the evaluation was
**never activated** (licence status 5 in every start), so nothing is known
about what the change of machine identity does to activation; no
BitLocker; no fault was injected into a guest; protected sessions were
only ever thrown away, never kept; and both configurations are QEMU/KVM
virtual machines on a CI runner, so **nothing here is a result about a
real PC** (AGENTS.md). The first run's open points are answered by the
second where it says so: the three changed boot files are attributed
(section 5.16), and the installation's restart instead of a shutdown
(section 5.13) did not recur, its cause still unknown.

Before that run, the launcher's own mechanics were measured on synthetic
volumes (no Microsoft software): **31 of 31 cases pass** (section 5.0):
every refusal fires, the view never exposes TUR's bytes, and layers are
thrown away, kept through an interrupted commit, and undone byte for byte.
Getting there found one launcher bug that would have sunk H1 for a harness
reason: the first design of the view failed every cache flush. What can be
said otherwise, from sources and from the design work:

- **The idea is buildable from parts Fedora ships**, with no kernel patch and
  no change to Windows: QEMU/KVM with an emulated NVMe or AHCI disk, an Intel
  network card, xHCI, a 16550 serial port and Hyper-V's bus, all of which
  Windows has drivers for out of the box. No virtio device is needed to
  start, and none may be boot-critical afterwards.
- **The dangerous parts have a design that does not depend on Windows
  behaving**: the guest never gets the disk, only a view in which TUR's own
  partitions have no mapping at all; the kernel itself refuses to mount a
  partition the guest holds; and a session on a layer never writes to the
  real partitions until the person keeps it.
- **Two findings change the plan of ADR-0015 for this route.** (1) The
  guest's emulated NVMe controller could not be saved and restored in QEMU as
  of the versions read (a patch series was at v10 in June 2026), so "resume
  from a saved state" may need AHCI or a newer QEMU; this is measured, not
  assumed. (2) An unmodified Windows has no virtio drivers, so the agent
  channel, memory return and shared folder of ADR-0015 (virtio-serial,
  virtio balloon, virtiofs) are not available at first start; the experiment
  uses a serial port, Hyper-V's dynamic-memory device and Windows' own file
  sharing instead.
- **Windows 10 cannot be tested in CI lawfully**: Microsoft no longer offers
  an evaluation of it. The owner's PC is the Windows 10 test.

## Prior art, and what is new here

Starting an installed Windows from its real disk or partition as a virtual
machine is **not new**. This is common knowledge, stated here without
sources gathered for this report: VMware Fusion and Parallels Desktop
offered to start the Windows of a Mac's Boot Camp partition as a virtual
machine; VirtualBox and VMware Workstation can give a virtual machine a
physical disk, and VirtualBox's raw disk access can be limited to chosen
partitions; handing a physical disk or partition to QEMU/KVM is a
well-known practice among Linux users who dual-boot. Those products and
practices also met the problems this report deals with: activation after
a change of machine identity, a Windows left hibernated or by Fast
Startup, and the danger of both systems using the volume at once.

What this experiment adds is narrower, and only partly measured:

1. **A check-list that refuses unsafe states before every start**, in
   plain words and without an override (section 3.1). Measured on
   synthetic volumes (31 of 31); on real Windows a fully shut down Windows
   passed every time (no false refusal in either run), and **a Fast
   Startup shutdown and a hibernation were each refused once**, by both
   of the check-list's signals (run 48619184277, section 5.16).
2. **A view that gives Windows only its own partitions** and hides TUR's
   as zeros, with the partition table a private copy and writes outside
   Windows' partitions counted (sections 3.2, 3.2.1). Measured on
   synthetic volumes, and in six direct and five protected sessions of a
   real Windows (sections 5.12, 5.16); the count of writes outside was
   kept in five of the direct sessions and all five protected ones: 0.
3. **A protected mode on a throw-away layer** over the real partitions
   opened read-only (section 6). Discard measured five times on real
   Windows, once after a session Windows itself treated as destructive (a
   fresh start of a Fast Startup volume, section 5.16); commit and undo
   measured only on synthetic volumes.
4. **Measured round trips with integrity checks on both sides**: Windows'
   own disk checks, boot-start drivers, every file of the EFI system
   partition and both firmware variable stores after every start, TUR's
   partition hashed (sections 5.12, 5.16). Six round trips so far.

None of these is claimed as a first. The claim is the combination,
checked by measurement, and so far only in virtual machines.

## The experience

The owner's words (14 November 2026): TUR merges with Windows; with a single
boot the person still has their Windows, now supercharged; C: stays C:; the
desktop looks like theirs; "TUR just gave Windows some superpowers"; people
can still boot only their Windows; one identity shared, with Windows as its
home when Windows is present. This section designs for that. Each part says
what is measured by this spike, what is design, and what is an honest limit.

### One boot

The person switches the computer on and arrives at their desktop. No menu,
no second sign-in, nothing that says "virtual machine".

| Step | What happens | Budget (target, not a result) | Measured here |
|---|---|---|---|
| 1 | Firmware starts TUR (the boot order of pull request 112: the person chose TUR as default) | firmware | no |
| 2 | TUR starts to its sign-in screen | TUR's boot budget (ADR-0014's tests) | no |
| 3 | The person signs in once, to TUR | — | no |
| 4 | While the desktop appears, `tur-guest` runs the check-list (under 2 s: a few dozen reads from the disk) and starts or resumes the Windows side in the background | 45 s cold, 10 s from a saved state | cold start in CI (nested, so slower); whether a saved state can be resumed at all |
| 5 | Windows applications appear in the launcher at once (from the list cached at the last session) and open when the guest is ready; one already open at the last close can be shown as "resuming" | — | no |

Why the Windows side should not block step 3: TUR's own desktop is usable
from second one, and most sessions begin in a browser. The guest is a
background service of the desktop, like the Android runtime.

**Near-instant start.** Three ways, in order of risk:

1. *Keep the guest's memory in a file* (QEMU's own save, encrypted with a key
   in the person's keyring, bound to the disk's state token of section 6.2):
   resume in seconds. The hard rule: **a saved state is valid only while no
   one else has touched the Windows partitions.** If Windows was started by
   itself in between, the saved state must be thrown away, never resumed
   (resuming old memory over a changed disk destroys the filesystem). The
   launcher's token detects that. H7 measures whether QEMU can save a guest
   with the controller in use.
2. *Windows' own hibernation inside the guest.* Rejected: a hibernation image
   made on virtual hardware would be found by the next native start. The
   guest's firmware therefore declares no S3 and no S4, which also makes
   Fast Startup impossible inside the guest without changing Windows'
   setting (section 3.5).
3. *Start at sign-in, never stop while TUR runs.* Costs memory; with memory
   return (section 5.5) an idle Windows can be squeezed.

**Sign-in, honestly.** One password for both sides is possible only in part.

| The person's Windows account | Inside TUR | What TUR does |
|---|---|---|
| Local account with a password, or Microsoft account with a password | Works | The person enters the Windows password once; TUR keeps it in the person's keyring (encrypted under the TUR sign-in, never in the clear, never in a profile or log) and presents it to Windows: as Remote Desktop credentials where the edition has it, or typed at Windows' sign-in screen through the virtual keyboard. Offer to make the TUR password the same; never require it |
| PIN, face or fingerprint (Windows Hello) | **Does not work in the guest.** Hello's keys live in the computer's security chip; the guest has a virtual one. Natively they keep working | Windows asks for the password instead. Said before set-up |
| Microsoft account with no password at all | **Cannot sign in inside TUR** until the person adds a password or a local sign-in in Windows | Detected at the first session; one page explains it and how to add a password |
| A saved state (way 1 above) | No sign-in at all: the session was never closed | The saved memory holds an unlocked session, so it is encrypted at rest and bound to the TUR sign-in |

NOT RUN: all of this table (CI uses a local account with a password and
automatic sign-in set by the test rig). Whether handing the real security
chip to the guest would let Hello work there is an open question with a
serious cost (TUR then shares its own chip with a less trusted system) and
is not recommended without a security review.

### Volumes keep their identity

**Inside Windows nothing changes.** The view (section 3.2) presents the same
disk identity, the same partition table and the same partitions at the same
offsets, so Windows' own records of which volume is C: and which is D: (they
key on the disk and partition GUIDs) still match. H8 measures it: every
letter and label in the guest equal to the native ones.

**TUR's own partitions never get a letter.** What decides that is the
partition type GUID, not the filesystem:

| Partition as TUR makes it | In Explorer | In Disk Management | Verdict |
|---|---|---|---|
| Type "Linux root (x86-64)" `4f68bce3-…`, ext4 (pull request 112 today) | Nothing (expected; H8 measures it natively and in the guest) | A partition with no letter and no filesystem name | Keep |
| Type "Linux filesystem" `0fc63daf-…` | The same | The same | Acceptable |
| Type "basic data" `ebd0a0a2-…` holding a Linux filesystem | **A letter, and "You need to format the disk"** | RAW | Never. The launcher also refuses to hand such a partition to the guest (it reads the content, not just the type) |
| A FAT, exFAT or NTFS volume made by TUR | A letter | A volume | Only as a deliberate shared volume with a plain label ("Shared with TUR"); never for TUR's system |

What pull requests 112 and 116 must change to honour this (they create the
partitions): (1) nothing about the type, it is already right; (2) set the GPT
"required partition" attribute (bit 0) on TUR's partition, so that Windows'
Disk Management does not offer to delete it (to be confirmed on real
Windows; uninstalling then uses `diskpart`'s `override`); (3) keep the
partition name "TUR" (Disk Management does not show GPT names, `diskpart`
and third-party tools do); (4) never create a second EFI system partition or
any FAT/NTFS volume for TUR's own use; (5) record the Windows volumes'
letters at install time only as a cache: the source of truth is Windows'
own `MountedDevices` record, read fresh (the `inwin` spike publishes the
format).

**On TUR's side the person sees the same names.** "C:" and "D:" with their
Windows labels, in the file manager and in file dialogs, never
`/run/tur/volumes/fs-01d9…`. The labels come from the volume itself (the
launcher's reader returns them without mounting); the letters from Windows'
record. A path pasted as `C:\Users\Ann\Documents\x.docx` is accepted where a
person would paste one (file dialogs, the launcher, P@x) and resolved
through the same mapping the Wine tier already uses for drive letters
(storage design, section 6). TUR's own system volumes are not listed in
everyday views at all.

### The desktop looks like theirs

Three ways were asked for. The recommendation is **(c): TUR's desktop
carrying their choices by default, their real Windows desktop one key away,
and the real desktop as the main face only on hardware that can give Windows
a graphics card.**

**(a) Their real Windows desktop is the face.** The guest's desktop full
screen; TUR's Linux, Android and re-hosted applications appear inside it as
ordinary Windows windows.

- *Is that possible on every edition?* The piece it needs on the Windows
  side is the Remote Desktop **client** showing remote application windows.
  That client (`mstsc.exe`) is in every edition, Home included; only the
  Remote Desktop *host* is missing from Home. Microsoft's own WSLg works
  this way on Windows 10 and 11: a Weston compositor with an RDP backend
  that Microsoft extended to remote single applications, built on FreeRDP's
  server library, shown by `mstsc.exe` started "in silent mode" (WSLg's
  README, read 14 November 2026). So TUR's side can serve its application
  windows to the guest the way WSLg serves Linux applications. **Costs:**
  the application-remoting shell is in Microsoft's fork of Weston (MIT), not
  in upstream Weston, so TUR would carry it or use xrdp's implementation;
  every TUR window is then encoded, sent and drawn by Windows; and TUR's
  applications lose their place on KWin (no KWin effects, P@x's overlay
  would have to be a remote window too). NOT RUN.
- *The weakness, plainly:* **everything the person sees is then drawn inside
  a virtual machine.** Without a graphics card of its own, Windows draws
  with the processor (the "Basic Display Adapter"), which is slower than
  their Windows was, for everything, all day.

Display paths that exist for a Windows guest today:

| Path | Needs in Windows | Quality | Status |
|---|---|---|---|
| Standard VGA, shown by QEMU | nothing | Unaccelerated, one screen, fixed modes; fine for forms, poor for video | What this experiment uses |
| Remote Desktop (whole desktop or RemoteApp) | Pro, Enterprise or Education | Windows' own remote display driver; good for office work; 3D on the processor | ADR-0015's default; H5(a) |
| QXL or virtio-gpu 2D | a driver from virtio-win | 2D only; no 3D driver for Windows guests (ADR-0015: unmerged since 2023) | Changes Windows |
| A graphics card handed to the guest | the card's normal driver | Native speed | See below |

Handing a graphics card over: with **two cards** (a desktop with an
integrated and a discrete one, or two discrete) TUR draws with one and
Windows gets the other; the picture comes back through a second cable or
through shared memory (Looking Glass, which needs a guest program and
optionally a host kernel module; ADR-0015 keeps it an expert option). With
**one card**, giving it to Windows means TUR has nothing to draw with while
Windows runs: that is no longer one desktop. **Laptops** with an integrated
card driving the panel and a discrete one without outputs can hand the
discrete card over in principle, but the picture must then come back through
shared memory, the card's firmware often refuses to start in a guest, and
battery life suffers. Splitting one card between host and guest exists only
as vendor features (Intel's SR-IOV on recent integrated cards, NVIDIA's
licensed vGPU) whose state on Fedora 45 was not verified. So (a) at native
speed is a desktop-with-two-cards feature today, not the default.

**(b) TUR's desktop carries their desktop over.** At install and at every
start, TUR reads from the Windows installation the wallpaper, the desktop
icons and their positions, taskbar and Start pins, the user folders as the
very same files, default applications and file associations, accent colour
and light or dark, and arranges TUR's desktop the same way. Windows
applications appear as seamless windows (H5); Windows itself starts only
when one is needed. Faster and lighter. Where it would feel wrong: it is
TUR's shell wearing their choices, so everything that is Windows' *own*
interface is not there (the Start menu's layout and search, Settings,
Explorer's ribbon and context menus, the notification centre, Windows key
shortcuts that open Windows panels). A person who goes looking for "This PC"
or right-clicks the Start button meets TUR. **TUR may reuse the person's own
files and settings; it must not copy Microsoft's interface artwork (icons,
sounds, the Start logo, default wallpapers that ship with Windows are
Microsoft's works even though they sit on the person's disk: show them from
the person's volume in place, do not copy them into TUR or ship look-alikes)
and must not imitate Windows' trade dress.** What can be read, and in which
formats, is the `inwin` spike's subject; its findings are to be used here,
not duplicated.

**(c) The combination, recommended.** (b) by default; their real Windows
desktop, whole, one key away (a full-screen view of the guest's own shell,
for everything (b) cannot wear); and on a computer with a second graphics
card, an option to make the real desktop the main face. This keeps the
default light and honest, and keeps the real thing within reach.

### It must feel like a gain, never a loss

| What could make their Windows feel worse | Prevented, mitigated, or an honest limit |
|---|---|
| Slower graphics inside TUR | **Limit**, shown before installing: "Windows inside TUR draws without the graphics card. Office work, yes; video editing, 3D and games, use Restart into Windows." Mitigated with a second card |
| Less memory | **Mitigated**: memory is given to the guest on demand and taken back when idle (H4, Hyper-V's dynamic memory, no driver added); refused with a plain message when there is not enough (TUR-DUALRUN-040). Below 8 GB of memory the set-up says the Windows side will be tight |
| Games and anti-cheat | **Limit**: many anti-cheat systems refuse a virtual machine. Games route to Proton or to Restart into Windows (as ADR-0015 already says) |
| Activation prompts | **Mitigated** by carrying the computer's identity (H3). If Windows still treats the guest as another computer, that is shown before set-up, with what Microsoft's terms say (section 11). Nothing is done to silence activation |
| BitLocker recovery prompt at every start | **Limit, said before set-up**: a BitLocker volume asks for its 48-digit key inside TUR each time; TUR can keep the key in the keyring if the person enters it, and types it. Never bypassed. Many Windows 11 PCs have device encryption on without the owner knowing: the installer must detect it (the launcher's reader does) and say so |
| Windows Hello stops working in the guest | **Limit**: password inside TUR, Hello natively (above) |
| A peripheral that needs its Windows driver | **Mitigated**: the device is handed to the guest (USB) and Windows' own driver runs there; devices on other buses stay with Restart into Windows |
| Windows "found new hardware" every time | **Measured** (H1, H3): device re-detection per start, first and later. The two hardware sets are both remembered after the first round trip, if H1 holds |
| Windows starting slower by itself afterwards | **Must not happen**: H10 measures it; nothing boot-critical is added |
| Fast Startup must be off, or TUR refuses | **Mitigated**: the refusal says exactly what to do (Restart, not Shut down). The set-up asks to turn Fast Startup off in Windows, the one setting TUR asks the person to change |
| Fear of losing data | **Prevented by default** if the owner accepts the proposal that the first sessions are protected ones (section 6), and by the backup advice of section 10 |

### Windows must always remain startable by itself

Design rules, with what is measured:

1. **Windows' boot files and firmware entry are never written by TUR.** The
   guest has its own firmware variables; the launcher adds a boot entry
   there, never in the computer's firmware. H10 compares every file on the
   EFI system partition and the stand-in PC's firmware entries before the
   first and after the last guest session.
2. **Nothing boot-critical is added to Windows.** No driver is installed at
   all in this experiment. If drivers are added later (virtio for speed),
   they must be optional and demand-start, and Windows must still start on
   the plain controller both natively and in the guest. H10 compares the
   list of boot-start drivers.
3. **TUR's software inside Windows is idle when Windows runs by itself.** The
   test agent exits at once when it finds no host port. The product agent
   must do the same on a positive sign from the host (a handshake), never on
   the mere presence of a port. It listens on no network port.
4. **The person may make Windows the default and rarely start TUR**
   (`tur-dualboot default windows`, pull request 112). Then nothing of TUR
   runs at all. The finding of pull request 112 stands: a later shim update
   overwrites Windows' fallback loader on the shared partition again;
   `tur-dualboot` should put it back after such an update, and the guest
   does not depend on that file (section 4.3).
5. **Removing TUR leaves Windows exactly as it was.** An uninstall path from
   both sides, to be built with the installer, not here: from TUR, "Remove
   TUR" sets Windows first in the boot order, deletes TUR's firmware entry
   and its files on the EFI system partition (by the checksums recorded at
   install), puts Windows' fallback loader back, and after the restart a
   small Windows program (or three documented `diskpart` lines) deletes
   TUR's partition and extends C:. From Windows, the same program does all
   of it. Layers, undo records and saved states live on TUR's partition and
   go with it; **an open layer must be kept or thrown away first**, which
   the uninstaller checks. NOT RUN.

### One identity, shared, with Windows as its home

The person is one person on both sides. Because a natively started Windows
cannot read TUR's filesystem, the shared identity lives on the Windows side
whenever Windows is present, and TUR reads it fresh at every start.

| Kind of thing | Source of truth | Direction | Conflict |
|---|---|---|---|
| Files: Desktop, Documents, Downloads, Pictures, Music, Videos | The Windows volume (the person's profile folders, wherever Windows' own record says they are, including a redirected or OneDrive folder) | Both ways, the very same files: TUR's user folders *are* those folders | None: one copy |
| Name and picture | Windows' account | Windows → TUR, at each start | Windows wins |
| Wallpaper, accent colour, light or dark | Windows' settings | Windows → TUR at each start; TUR → Windows only by asking the agent to set them while the guest runs | Last change wins; a change made in TUR while the guest is down is applied at its next start |
| Desktop icons, pins, shortcuts | Windows' records (formats: `inwin`) | Windows → TUR; TUR's own pins (Linux, Android applications) are kept beside them in TUR and are not written into Windows | Windows' set wins for Windows items |
| Installed Windows applications | Windows (the agent's list, cached) | Windows → TUR | — |
| Default applications | Each side has its own; a file type whose Windows default is a Windows program opens in the guest | — | The person's last explicit choice in TUR |
| Passwords and keys | Each side its own store. The Windows sign-in secret only is kept in TUR's keyring | Never synchronised | — |
| P@x's memory, policy store and audit trail | **TUR's side only** | Never written to the Windows volume, never writable from the guest | — |

When Windows is started by itself the person sees nothing of P@x's history:
that is by design, and the set-up says so. Without a Windows installation
TUR's identity has the same shape (the same folders, on TUR's own volume),
so adding or removing Windows later moves the folders' backing store and
nothing else.

**The hard part: the files live on a volume two systems must never mount at
once.** The mechanism proposed:

- **One stable path on TUR's side**, whichever way it is served:
  `~/Documents` and the others are mount points owned by a small TUR service
  (a FUSE filesystem, or an autofs point).
- **While the Windows side is down**, the service serves them from the
  volume itself, mounted by the kernel's `ntfs3` driver, read/write only
  when the launcher's reader says the volume is clean and not hibernated
  (the same check-list; storage design section 8 proposed exactly this
  check and had no detector until now).
- **While the Windows side is up**, TUR must not mount the volume (the view
  holds it, and the kernel refuses). The service then serves the same paths
  **through the guest**: Windows' own file sharing (present in every
  edition, Home included) over the private virtual link, or TUR's agent
  where sharing is unavailable.
- **The switch**: the guest starts only after the service has flushed and
  released the volume; files open on TUR's side at that moment are the
  problem. Proposed rule: the service keeps a handle table and re-opens each
  handle by path on the other backing once it is up (reads and whole-file
  saves survive; a program holding a byte-range lock or a memory map across
  the switch gets an error). Starting the guest waits, with a visible
  reason, for programs that hold such things.

What breaks or changes, to be stated in the product: file locking differs
between the two backings; through the guest every access is a network round
trip (large trees, many small files and file watching are slower, and
`inotify` becomes polling or the share's change notification); names differ
only in case collide (`ntfs3` with `windows_names` on one side, Windows'
rules on the other); Linux permissions and symbolic links are not
representable either way (the folders behave like the storage design's NTFS
row); paths longer than 260 characters and names Windows reserves are
refused; and with BitLocker the first backing does not exist at all: the
files are reachable only while the Windows side runs, unless the person
unlocks the volume on TUR's side with the recovery key (possible with
cryptsetup's BitLocker support; its write safety was not reviewed).

H9 tests the cheapest telling case: a file written by TUR while the guest is
down is seen by the guest; one written through the guest is on the volume
afterwards; the volume is clean both times, by the launcher's reader and by
Windows' own check. The switching service is design only.

**How Linux, Android and re-hosted applications sit beside the Windows
windows.** On the recommended desktop (c) they are all KWin windows: Linux
applications natively; Android applications through the Android runtime
(spike `exp/android`, ADR-0006); applications re-hosted from their Windows
or macOS packages onto a Linux runtime (spike `exp/rehost`) as native
windows that never needed Windows at all; Windows applications that Wine
runs as Wine windows (spikes `exp/wincli`, `exp/windiff`); and only the rest
as guest windows from this route. One launcher, one task switcher, and the
application's properties always name the route (specification §3.4).

## 1. What was registered, and what ran

The registration is `tests/experiments/dualrun/README.md` at commit
`01d0df6`, before any measurement. Hypotheses H5 to H10 were added to it in
the same first commit after the owner's additions of 14 November arrived
during the first hours; nothing had run.

| | Hypothesis | Kill criterion | Result |
|---|---|---|---|
| H1 | A natively installed Windows starts unmodified as a guest from the same disk and natively again, repeatedly | Repair needed in either direction | **Supported for this case** (runs 48592965021, 48619184277, 48649937193 and 48674813843, sections 5.12, 5.16, 5.18 and 5.21; the fourth adds five round trips, 32 trip starts in all reaching the agent): eleven native→guest→native round trips on NVMe in the first three runs, ten of them the registered plan run twice (two identities, with and without a TPM, two ways of closing the guest); all 22 trip starts reached TUR's agent; no repair either way by Windows' own start records, and in the third run none in screen samples taken every 5 s from the start; no executable boot file changed (snapshot after every start); the same 45 boot-start drivers in every native start; Windows' checks clean. H1x: started on AHCI (on a layer) without repair, once. Virtual machines only, one Windows build, never activated |
| H2 | Reliable refusals; the guest gets only Windows' partitions; a kill leaves Windows no worse than a power cut | A state that must be refused is accepted; a byte outside the given partitions changes; damage Windows cannot repair itself | **Partly: the refusal and isolation halves supported for this case, kills not measured.** Synthetic part passed (31 of 31, section 5.0). Real Windows (5.16, 5.18): a Fast Startup shutdown and a hibernation each refused by both signals (010, 011), in two runs; no false refusal of a fully shut down Windows in any run; seventeen guest sessions got partitions 1 to 5 and never TUR's, TUR's partition hashed unchanged after each, 0 sectors written outside Windows' partitions in the sixteen sessions counted. Kills of a running guest: **not measured** (an unplanned power cut of a native start, 5.16, was recovered by Windows itself). **Added 23 December 2026: one false refusal** of a cleanly shut down Windows in the fifth run (013, after a failed resume and a cleaning start; 5.24), fixed in code, not yet re-run. **Later the same day:** the sixth run refused four of four saved sessions and made no false refusal, but the state that had misled the reader did not occur in it (5.26) |
| H3 | Identity can be carried; with it Windows reports fewer changes | none (decides only the explanation) | **Partly.** Carrying works as far as Windows reports it (trips 3 to 5: the stand-in PC's model, UUID, serials and disk serial, 5.16). "Fewer changes" **not established**: each carried start added one known device against two at trip 1's first guest start; the third run named them (5.18): the one per start is a new instance of Hyper-V's dynamic-memory device, added by a generic start as well, and trip 1's two are the generic identity's computer device and a software component bound to it, added once. Carrying the identity spares only that pair. Activation **not testable**: never activated |
| H4 | Memory return, USB hand-over and clean shutdown with built-in drivers | None of them possible without added drivers | **Partly**: a clean shutdown from outside with built-in drivers, the ACPI power button, was obeyed in four guest sessions (12.0 and 7.0 s in 5.16, 7.5 and 11.5 s in 5.18, Windows recording a clean power-off). On a locked native Windows after a resume from hibernation neither Windows' plain shutdown (exit 1271) nor the power button worked (5.18); a guest at a lock screen not measured. **Added 23 December 2026:** a guest at its lock screen did not obey the power button in 120 s, once; Windows' forced shutdown ended it in 9.0 s (5.26). Memory return (the memory device was present, nothing was reclaimed) and USB hand-over **not measured** |
| H5 | Each Windows application as its own host window: (a) RemoteApp, (b) TUR's own helper | (a) no separate windows; (b) hidden content cannot be obtained without Remote Desktop | **Not measured** in the guest; (a) excluded for good by the owner's licence decision; (b) see section 7.2 (`inwin`, not a guest) |
| H6 | Protected sessions: discard leaves every byte; commit is seen natively; interrupted commit completes; undo; repair from outside | A discarded session changes a byte, or a kept one needs repair | Synthetic part passed (section 5.0). Real Windows: **(1) partly**: six sessions discarded, the disk's state token unchanged, no write outside Windows' partitions; two of them a change Windows itself treats as destructive (a fresh start of a Fast Startup volume), after which the next native start resumed the saved session untouched and Windows' own log held no trace of the guest's start (5.16, 5.18); the whole disk was not hashed. (2) to (5) **not measured** |
| H7 | The guest's start fits a budget; a saved guest can be resumed | No controller Windows starts from can be saved | **Not measured** against its criterion: cold starts in CI recorded (first guest start without enlightenments 41.4 s, 65.7 s and 60.7 s in the three runs; with enlightenments 20.3 to 24.3 s; nested virtualisation); saved state not run |
| H8 | Letters and labels unchanged in the guest; TUR's partition has no letter | Any differs | **Supported for this case**: C: "Windows" and D: "Data" in all 45 starts with facts in the three runs, native and guest, generic and carried identity, NVMe and AHCI; TUR's partition listed without a letter. "Not offered for formatting" not measured |
| H9 | The same files both ways, the volume clean both times | A write missing, or the volume dirty or damaged | **Not measured** |
| H10 | After guest sessions Windows by itself is unchanged: speed, boot drivers, boot files, firmware entry | A boot-critical change | **Partly; not killed** (5.16): not slower by Windows' own boot records; the same 45 boot-start drivers in every native start; boot files settled for this case: BCD, BCD.LOG and BOOTSTAT.DAT change on every start, native or guest, nothing else; but Windows **rewrote the stand-in PC's firmware boot entries** in the first two native starts after guest sessions and left two identical "Windows Boot Manager" entries. **Measured with a TUR entry in the third run (5.18): the firmware-entry clause failed.** TUR's entry, first before the trips, was third after trip 2 and the PC started Windows' entry from then on; a native start with the entry and no guest session before it changed nothing. The kill as worded is not met (Windows' own native start does not depend on the change), but for TUR's own start it is boot-critical. **The remedy of 5.19 (arm A) held in the fourth run (5.21)**: TUR's entry first after every start, no firmware variable written; with a stand-in entry pointing at Windows' own file, and with a new open point (Fast Startup shutdown and resume failed with TUR's entry first, on a new host; 5.22) |

## 2. A real Windows in CI, lawfully

Written before use, in the registration; repeated here with what was found
on 14 November 2026.

| Question | Finding | Source |
|---|---|---|
| Does Microsoft publish an evaluation of Windows 11? | Yes: Windows 11 Enterprise, version 26H2, 90 days; also Enterprise LTSC 2024. "Register, then download and install the full-featured software for a 90-day evaluation." No product key. "Designed for IT professionals" | [S1], [S2] |
| Can CI fetch it from Microsoft's own server by a stable link? | Yes. The download page lists `go.microsoft.com/fwlink` links per language; the English x64 one redirects (302) to `software-static.download.prss.microsoft.com/dbazure/26300.9457.260913-1737.26h2_ge_release_svc_refresh_CLIENTENTERPRISEEVAL_OEMRET_x64FRE_en-us.iso`. The registration form is on another page and is not enforced by the link | [S1]; a HEAD request, 14 November |
| Size | 8,225,329,152 bytes (7.66 GiB), range requests accepted, last modified 17 September 2026 | the same request |
| Its terms for automated testing | **Read (section 2.1); not plainly permitted, so the experiment was not dispatched until the owner, as licensee, decided on 16 November 2026 to run it without Remote Desktop.** The page does not publish the evaluation's licence terms; they are inside the medium. Stage `terms` (run 43549695840) took them out of it | [S1], [S3], run 43549695840 |
| Windows 10 | **No evaluation is offered any more.** The Windows 10 Enterprise evaluation page answers 301 to a 2024 blog post about the end of Windows 10 support. No other lawful automated source was found; old direct links, if any still answer, would be media Microsoft has withdrawn from evaluation and were not tried | [S4] |
| GitHub's Windows runners | Allowed by ADR-0015's amendment for the guest-side helper. They cannot stand in here: the experiment needs one installed disk started under two machine configurations | ADR-0015 |

How the medium is handled is in the registration (never committed, cached or
uploaded; `ci/artifact-guard.py` removes from the artifact directory any
file with the signature or extension of an executable, hive, event log,
image, archive or RTF document, and anything over 8 MiB, and lists what it
removed). The run is dispatched by hand with `terms_read=yes`; the answer
file's `AcceptEula` accepts the evaluation's terms on behalf of whoever
dispatches. The task allowed this use in CI; what it could not settle is
what the terms themselves say, because they could not be read in advance.
If stage `terms` shows terms that do not plainly allow evaluation and
testing, or that are unclear about an automated run, the judgement is the
owner's (section 14, decision 1), H1 to H10's Windows parts stay NOT RUN in
CI, and the owner's PC procedure (section 10) is the experiment.

No product key is entered, no activation or evaluation timer is reset or
extended, Setup's hardware checks are met (a software TPM 2.0, firmware with
Secure Boot support) and not bypassed, and the guest has no route to the
Internet.

### 2.1 What the terms say, and why the experiment was not dispatched

Stage `terms`, run **43549695840** (14 November 2026, workflow_dispatch on
`exp/dualrun`), downloaded
`26300.9457.260913-1737.26h2_ge_release_svc_refresh_CLIENTENTERPRISEEVAL_OEMRET_x64FRE_en-us.iso`
(8,225,329,152 bytes, SHA-256 `bc3f2408…c10e38`) from Microsoft's link. Its
install archive holds one image, "Windows 11 Enterprise Evaluation"
(edition `EnterpriseEval`, build 26300). The licence text is
`Windows/System32/en-US/Licenses/Eval/EnterpriseEval/license.rtf` (SHA-256
`6b5d4b32…ede21c8e`, 39,406 characters; the three other copies are
identical): **Microsoft's general Windows licence terms, "Last updated
April 2024"**, whose section 14.d(ii) covers evaluation software. There are
no separate evaluation terms. Section numbers below follow the text's own
cross-references ("Section 2(d)(iii)", "Section 14.d(ii)").

The rule set before reading (task and section 14, decision 1): dispatch only
if the terms **plainly** permit evaluation and testing, in a non-production
environment, in a virtual machine, by the account holder, and nothing in
them forbids automated testing or publishing measurements of TUR's own
software. Against that rule:

| Needed | What the terms say | Plain? |
|---|---|---|
| Evaluation and testing, not production | 14.d(ii): "For evaluation (or test or demonstration) use, you may not sell the software, use it in a live operating environment, or use it after the evaluation period." | **Yes**: a CI runner that dies after the job is not a live operating environment, and the job is inside 90 days |
| The grant itself | 2(a): "we grant you the right to install and run one instance of the software on your device (the licensed device), for use by one person at a time, so long as you comply with the terms and restrictions contained in this agreement." | **Not plainly for CI**: a GitHub-hosted runner is not the account holder's device, and no person uses it |
| In a virtual machine | 2(b): "“device” means a local hardware system (whether physical or virtual) with an internal storage device capable of running the software." 2(d)(iv): "This license allows you to install only one instance of the software for use on one device, whether that device is physical or virtual." | **Yes**, for one instance on one virtual device |
| …on a hosted CI server that no person uses | 2(b): "“device” does not include any hardware system (whether physical or virtual) on which the software is installed or accessed solely for remote use over a network." 2(c)(v), among the things the licence gives no right to: "install the software on a server for remote access or use over a network; or install the software on a device for use only by remote users" | **No.** The guest would run on a GitHub-hosted runner (a server in Microsoft's cloud) that no one ever sits at; the harness reaches it over QEMU's private network (agent, Windows' file sharing for H9, Remote Desktop for H5(a)). Whether that is "use over a network" / "only by remote users" is a reading, not a plain permission |
| Remote Desktop into it (H5(a), scenario `remoteapp`) | 2(d)(v): "No more than once every 90 days, you may designate a single user who physically uses the licensed device as the licensed user. The licensed user may access the licensed device from another device using remote access technologies…" | **No**: there is no user who physically uses the runner |
| Running without activation | 5: "You are authorized to use this software only if you are properly licensed and the software has been properly activated with a genuine product key or by other authorized method." … "You may not bypass or circumvent activation." | **Unclear.** The registered design keeps the guest off the Internet, so the evaluation never activates; whether use in its initial unactivated period counts as "properly activated … by other authorized method" is not said. H3 (carrying the PC's identity and comparing licence status) circumvents nothing, but sits next to this sentence |
| One installation started under two machine configurations | 2(d)(iv) above; 4(b), stand-alone software: "you may transfer the software to another device that belongs to you. … Every time you transfer the software to a new device, you must remove the software from the prior device. You may not transfer the software to share licenses between devices." | **Unclear**: H1's "pc" and "guest" profiles are two virtual machines; whether they are one device is the owner's lawyer's question 1 (section 11) in miniature |
| By the account holder | The evaluation page says "Register, then download"; the link CI used does not enforce registration, and none was made | **Unclear**: no one has registered for this evaluation |
| Nothing against automated testing or publishing measurements | No paragraph of the 39,406 characters mentions benchmarks; "automat…" occurs only for automatic updates and automatic activation (both excerpts cover the whole text: neither reached its length limit). The restrictions in full, 2(c): "(i) use or virtualize features of the software separately; (ii) publish, copy (other than the permitted backup copy), rent, lease, or lend the software; (iii) transfer the software (except as permitted by this agreement); (iv) work around any technical restrictions or limitations in the software; (v) [above]; (vi) reverse engineer, decompile, or disassemble the software … (vii) [Internet-based features]" | **Yes**: publishing *the software* is restricted, publishing measurements of TUR's own software is not mentioned. TUR's readers of NTFS and of the boot configuration read on-disk data and decompile nothing (2(c)(vi)); Setup's checks are met, not worked around (2(c)(iv)) |

2(c) opens: "this license does not give you any right to, and you may not
(and you may not permit any other person or entity to):". Of its items,
2(c)(i) "use or virtualize features of the software separately" (the
seamless desktop shows whole application windows of a whole running
Windows, which is not obviously this, but it is not plainly something else
either).

**Judgement: the terms plainly allow evaluation and testing of Windows in a
virtual machine, and they do not plainly allow it on a hosted CI server
that nobody uses, reached only over a network, unactivated. The experiment
stage was therefore not dispatched** (decision 1, section 14). Nothing was
installed. A second `terms` run with a fuller excerpt (sections 2, 4 and 5
whole, `ci/terms.py` at `af43322`), run **43753952778** (15 November 2026,
the same medium: SHA-256 `bc3f2408…c10e38`, the same licence text
`6b5d4b32…ede21c8e`), gave the grant (2(a)), every restriction (2(c)) and
the transfer clause (4) quoted above from the medium itself; it changed no
answer in the table. Its artifact `exp-dualrun-terms` holds the excerpt
for the owner's lawyer.

What would make it plain, in the order this report would choose:

1. **The owner's own PC as a self-hosted runner** (or his trial of section
   10): a device he physically uses, his own licence, his own Windows 10.
   This removes every "No" above and is the experiment that matters anyway.
2. **The owner, as licensee, decides** that the hosted-runner reading is
   acceptable (or his lawyer says so), and dispatches `stage=experiment,
   terms_read=yes` himself; the report then names him as the one who
   accepted the terms. The harness is ready; this report does not take that
   decision for him.
3. Microsoft's own route for Windows in hosted CI: GitHub's Windows runners
   (Windows Server, licensed by GitHub). They cannot start one installed
   disk under two machine configurations (H1), but they can measure H5(b)'s
   kill criterion: `inwin` measured it there (section 7.2: covered windows
   captured, second run).

**The owner's decision, 16 November 2026** (relayed by the lead): **"I
accept, run on GitHub."** He was shown paragraphs 2(a), 2(b), 2(c)(v),
2(d)(v), 4(b), 5 and 14.d(ii) as quoted above, and as the licensee he
accepts the reading that GitHub's hosted runners may be used for
evaluation and testing of the Windows 11 Enterprise evaluation, **without
the Remote Desktop part**: scenario `remoteapp` is left out (the workflow
input `exclude` defaults to `remoteapp`, and `ci/experiment.py` records it
as "excluded: no Remote Desktop (the owner's licence decision of 16
November 2026)"). Everything else of the registration holds: no product
key, no activation, timer or Setup check touched, no route to the
Internet, and nothing of Microsoft's leaves the runner (`ci/artifact-guard.py`).
This is the owner's decision as licensee, not a legal opinion: **the
question stays on the lawyer's list** (section 11, question 5). The
experiment stage was dispatched after this decision; the run is named in
section 5.

## 3. The safety design

### 3.1 The check-list

Run before every start, by `tur-dualrun check` (`dualrunlib/checklist.py`).
Everything is read from the disk opened read-only, with reads that bypass
the page cache: the guest writes through device-mapper with direct I/O,
which does not invalidate what a buffered reader cached earlier, and a
safety check must not decide on stale blocks. Nothing is mounted.

| # | What is read | From | Refusal |
|---|---|---|---|
| 1 | The partition table: both checksums, the backup at the end of the disk, no overlap | LBA 1 and the entries | 003 |
| 2 | Exactly one EFI system partition, holding `EFI/Microsoft/Boot/bootmgfw.efi` | a FAT reader | 002 |
| 3 | A Windows system volume: NTFS with a `Windows` directory, or a BitLocker volume | boot sectors, the NTFS root directory | 001 |
| 4 | **Hibernation in the volume**: the first bytes of `\hiberfil.sys` (`hibr`/`HIBR` = a valid image: hibernation, or the kernel image Fast Startup leaves; `wake`, all zeros, no file = none; a zeroed signature before a header that is not zero = an image Windows discarded, also none (added 23 December 2026, 5.24); anything else = unknown) | the root directory index, the file's record and its first cluster | 010; unknown: 013 |
| 5 | **Hibernation in the boot configuration**: the boot manager's "attempt resume" element (`26000005`) in the BCD store, which is on the unencrypted EFI system partition and so readable even with BitLocker | a registry-hive reader | 011 |
| 6 | BitLocker: the `-FVE-FS-` signature | boot sector | 030 unless the person says they hold the key; then 5 alone decides hibernation, and unknown is 013 |
| 7 | The journal: the restart pages of `$LogFile` (clean = the "volume is clean" flag or no client in use, ntfs-3g's rule) and the volume's dirty flag | file records 2 and 3 | **Not a refusal** (see below); a note |
| 8 | Every partition to be given: not mounted, not swap, no holder, and the kernel's own answer to an exclusive open | `/proc/self/mountinfo`, `/proc/swaps`, sysfs, `open(O_EXCL)` | 020 |
| 9 | A Linux filesystem inside a partition typed as Windows data (older Linux installers did this) | ext, Btrfs, XFS, LUKS, swap signatures | not given to the guest; a note |
| 10 | Free memory: the guest's share plus what TUR keeps | `/proc/meminfo` | 040 |
| 11 | Hardware virtualisation | `/dev/kvm` | 041 |
| 12 | No session and no unfinished layer on this disk | the view's name, the state directory | 050, 070 |

Two deliberate choices:

- **A volume that was not shut down properly is not refused.** After a power
  cut, a native start replays the journal; so does a start inside TUR. If
  TUR refused, a crash of TUR itself would force the person to restart into
  Windows to repair what the guest could repair. Only hibernation is refused,
  because only there does starting destroy something (the saved session) or
  wake a memory image on hardware it was not made on. The same reader gives
  the storage service what it lacked (storage design, section 8): for
  *mounting* on TUR's side, unclean and dirty remain read-only.
- **There is no force switch.** One experiment-only switch exists, valid in
  protected mode only, to measure what Windows does when a Fast Startup
  volume is started anyway on a layer that is then thrown away.

### 3.2 What the guest is given, exactly

The guest never gets the disk. It gets one device-mapper device
(`dualrunlib/session.py`) with the disk's size and layout, built from the
partition table:

| Range of the disk | Mapped to | Why |
|---|---|---|
| First sectors up to the first partition (protective MBR, partition table) and the backup table at the end | A private copy in a file ("the shadow"), byte-identical at the start | Windows sees the same disk GUID, partition GUIDs and offsets as natively. Nothing the guest writes to the table reaches the real one; a change is detected at the end and reported |
| The EFI system partition, the Microsoft reserved partition, every Windows data partition whose content is NTFS, BitLocker, FAT, exFAT or ReFS, Windows recovery partitions | `linear` onto the real partition | These are Windows' |
| Every other partition (TUR's root, other systems) and every unallocated range | A `zero` target: reads give zeros, writes are dropped **and counted, reported, recorded and shown to the person (3.2.1)**; `error` where `zero` is missing | **No mapping to those blocks exists.** A fault in Windows, or an escape from QEMU as the user, cannot reach them. Zeros, not errors, on read, so that a probing read does not fill Windows' event log with disk errors. **Changed after the first synthetic run:** the design had `flakey … error_writes` (writes fail rather than vanish), but dm-flakey also receives the view's cache flushes and fails them, so every flush of the whole view failed (run 43753949520: `qemu-img commit` ended in EIO; run 43764669843: a flush of a view-shaped device with a flakey part fails, EIO). A guest flushes its disk constantly; with that table every Windows flush would have failed. `flakey` stays an option, not the default |

The partition table is shown unchanged, TUR's entries included, so that the
guest's view of the disk is the native one. If Windows changes the table
inside a session (its updates sometimes resize the recovery partition), the
change lands in the shadow, is reported at the end, and is **not** applied
by this prototype. Whether to apply a change that touches only Windows'
entries and ranges, with the person's confirmation, is decision 6.

### 3.2.1 Writes outside Windows' partitions: dropped, never silent

The lead accepted dropping such writes (decision 2 of the first hand-back)
on one condition, which is now the design: **a dropped write is never
silent.**

- **Counted.** When the view is made, before its device node is handed to
  the person's account, every hidden range gets a device-mapper statistics
  region (`dmsetup message VIEW 0 @stats_create START+LENGTH /AREAS
  tur-dualrun`, at most 64 areas per range, so a 300 GiB partition is
  watched in areas of about 4.7 GiB). Device-mapper counts every write and
  discard that reaches the view, by sector, whatever the target does with
  it. If the regions cannot be made, **the view is not handed out**: the
  session is refused rather than run uncounted.
- **Reported at detach.** Before the view is removed its regions are read
  (`@stats_print`): for each area that saw a write, its sector range, the
  number of writes and the sectors written, and which range it is (TUR's
  partition, another system's, or space outside every partition). The
  detach result carries them as `dropped_writes`; `tur-dualrun recover`
  (after a killed launcher) does the same.
- **Protected sessions.** There the guest's writes land in the layer, never
  on the (read-only) view, so the layer's own map (`qemu-img map`) is
  compared with the same ranges at *discard* and before *commit*; this gives
  exact byte ranges. A commit copies such data into the view, where it is
  dropped and counted again.
- **In TUR's history.** Every session with a dropped write (or a count that
  could not be read) appends one record to the history (below), and
- **a plain notice** after the session, `TUR-DUALRUN-090` in section 3.4:
  what happened, that nothing was changed, and what Windows tried.

**The record for the self-healing history.** The self-healing service
(ADR-0027, `docs/architecture/self-healing.md` section 6) keeps faults and
events in `/var/log/tur/heal/state.json` and lists them through `tur-diag
heal`. This experiment may not edit `services/`, and the service has no
entry point for another program's findings yet, so the prototype appends
the same fields to `STATE_DIR/history.jsonl` and the format is given here
for that component to adopt:

```text
One JSON object per line, appended and fsync'd, never rewritten:

  code         "TUR-DUALRUN-090" (product: TUR-GUEST-WINDOWS-…, assigned by
               the self-healing catalogue)
  kind         "detected"           an event kind the service already has,
                                    and one that is a notice (is_notice)
  at_utc       "2026-11-16T09:12:44Z"
  subjects     ["windows-guest:tur-dualrun-0123456789ab"]   the view's name
  when         "detach" | "discard" | "commit"
  evidence     ["partition 4 (not Windows'), sectors 2049000-2058559:
                 3 write(s), 24 sectors (12288 bytes)", …]   one line per area;
               or "not counted: …" when a count could not be read
  counted_by   "device-mapper statistics" | "the layer's own map"
  writes       total writes (null for a layer: it records data, not writes)
  sectors      total 512-byte sectors

Mapping to the service: one FaultRecord per session (code, state "seen",
first_seen_utc = last_seen_utc = at_utc, subjects, evidence; no remedy:
nothing needs repairing, the writes never landed) and one Event of kind
"detected", which becomes the person's notice through tur-diag heal
notices and tur-heal-notify. A report is offered only if it recurs
(the likely cause is a disk tool inside Windows, which TUR's developers
want to know about). No file content and no file names are recorded:
sector ranges and counts only.
```

### 3.3 Locking

Device-mapper opens each mapped partition exclusively. While the view exists
the kernel refuses to mount those partitions (and any other exclusive open);
creating the view fails if one is mounted. The check of row 8 is therefore a
courtesy that produces a readable refusal; the kernel is the lock. The
view's name is derived from the disk's GUID, so a second session on the same
Windows cannot be created. TUR's storage service must treat "held by the
view" as a reason of its own (`TUR-STORAGE-…`: "in use by Windows inside
TUR"), and `tur-dualboot restart-windows` must refuse while a view, an open
layer or a saved state exists.

The shared EFI system partition (pull request 112) is given to the guest
whole and writable, as natively: Windows keeps its boot configuration there.
TUR's boot loader lives on it too. That is the same exposure as dual boot,
not a new one; but bootupd must not update the partition while the guest
runs (it will fail on the kernel's lock; it should wait).

### 3.4 What the person is told

Each refusal has a code, a title, a reason and an action, in the form of the
storage design. The texts are in `dualrunlib/checklist.py`; a test asserts
that none contains the word "force". The two that matter most:

```text
TUR-DUALRUN-010
Windows is asleep on its disk, not shut down.

Reason:
Windows was hibernated, or was shut down with Fast Startup, which saves part
of its memory to the disk. Starting it inside TUR now would throw that away
or wake it on a computer it does not recognise, and could damage files.

Action:
Start Windows by itself, then choose Restart (not Shut down), and come back
to TUR. To stop this happening again, turn off Fast Startup in Windows'
power options.

Technical detail:
partition 3 (Windows): hiberfil.sys begins with 'HIBR' (… bytes); journal
clean: False
```

```text
TUR-DUALRUN-030
This Windows is locked with BitLocker.

Reason:
The key that unlocks it is sealed inside this computer's security chip and
is released only when Windows starts by itself. Started inside TUR, Windows
will ask for its 48-digit recovery key every time. TUR does not have that
key and does not try to get around the lock.

Action:
Find the recovery key first (for a Microsoft account:
account.microsoft.com/devices/recoverykey), then start again and say that
you have it. Or use Restart into Windows.
```

The notice after a session in which Windows wrote outside its partitions
(section 3.2.1; not a refusal, nothing stops the next session):

```text
TUR-DUALRUN-090
Windows tried to write outside its own partitions.

Reason:
While it ran inside TUR, Windows tried to write to parts of the disk that
are not its own: TUR's own partition, another system's, or space outside
every partition. TUR did not let those writes through. Nothing outside
Windows' partitions was changed, and Windows' own files are as it left
them.

Action:
Nothing needs to be done now. If this keeps happening, a program in
Windows that works with disks directly (a partition tool, a backup or
encryption program) is the likely cause: tell TUR with the details below,
and do not use that program while Windows runs inside TUR.

Technical detail:
partition 4 (not Windows'), sectors 2049000-2058559: 3 write(s), 24
sectors (12288 bytes)
```

The others: 001 no Windows found; 002 Windows' start-up files not found;
003 partition table unusable; 011 set to wake from hibernation at next
start; 013 could not tell whether Windows was shut down completely; 020 a
Windows partition is in use by TUR (names the mount point); 040 not enough
free memory; 041 no hardware virtualisation; 050 already running or not
closed properly; 070 a protected session is waiting to be kept or thrown
away; 072 Windows has changed since this was saved.

A note for the product: "Restart, not Shut down" is exact. With Fast Startup
on (Windows' default), *Shut down* leaves the hibernated kernel; *Restart*
never does. So "I restarted from Windows into TUR" always passes, and "I shut
Windows down yesterday" does not. The set-up should ask the person to turn
Fast Startup off, the one Windows setting TUR asks for.

### 3.5 A crash or power cut while the guest runs

- **The guest's firmware offers no sleep states** (`ICH9-LPC.disable_s3`,
  `disable_s4`): Windows inside TUR cannot hibernate and cannot use Fast
  Startup, whatever its setting says, so a guest session can never leave a
  hibernation image made on virtual hardware for the next native start to
  find. Windows' setting itself is not changed. Whether a session without
  S4 makes Windows drop its hibernation file or setting was measured once
  (run 48592965021, section 5.12): in the guest `powercfg /a` listed
  hibernation as not supported by the firmware; Windows' Fast Startup
  setting stayed on (`HiberbootEnabled` 1) and `hiberfil.sys` stayed on
  the volume (header all zeros); in the next native start hibernation and
  Fast Startup were offered again.
- **Direct session**: QEMU opens the view with `cache=none`; a completed
  write is on the disk. Killing QEMU is a power cut for Windows: an unclean
  journal, replayed at the next start, natively or inside TUR. The fault
  injection of section 5.3 kills at four moments and checks with Windows'
  own tools.
- **Protected session**: nothing reaches the disk until commit. A crash
  leaves the disk exactly as before the session and a layer that holds a
  crash-consistent state, which can be thrown away or (not built) offered
  for recovery.
- **The launcher dies, QEMU lives**: `tur-dualrun recover` finds the guest by
  its record, asks it to shut down through QEMU's control socket, waits,
  and removes the view. With libvirt this case does not exist (the guest
  does not depend on the manager's process); the prototype shows the
  minimum.

## 4. The launcher

### 4.1 QEMU directly, or libvirt?

The prototype drives QEMU directly (`dualrunlib/qemu.py`) so that every
device and every byte of state is visible to the experiment. **TUR should
use libvirt's session instance, as ADR-0015 already decides**, for the same
reasons (SELinux confinement of QEMU as the user, the TPM and firmware
handling, a guest that survives its manager), with one addition this route
needs: **a small root helper** behind polkit that does only three things:
run the check-list, create the view and hand its device node to the user,
and remove it. QEMU itself never runs as root and never opens the disk.
Everything else (layers are files, the firmware variables are a file) is
the user's. The domain definition is generated per session from the view's
record; the items that differ from ADR-0015's profile are in section 4.2.

### 4.2 The machine an unmodified Windows starts on

| Item | For this route | ADR-0015's profile (a guest installed for the purpose) |
|---|---|---|
| Disk | The view, on emulated **NVMe or AHCI, matching the controller class Windows was installed on** (H1x measures the mismatch). Raw, `cache=none`, discard passed through | A qcow2 image on virtio |
| Network | Intel e1000e (driver built in) on a private user-mode link | virtio on passt |
| Agent channel | A 16550 serial port (driver built in), or TCP on the private link | virtio-serial |
| Memory return | Hyper-V's dynamic-memory device (`hv-balloon`, in QEMU since 8.2) on Hyper-V's bus; Windows' driver for it is built in | virtio balloon |
| Shared folder | Windows' own file sharing, or Remote Desktop's redirected folder | virtiofs |
| Display | Standard VGA, or Remote Desktop where the edition has it | Remote Desktop |
| TPM | A virtual TPM kept per guest (Windows 11 expects one; BitLocker and Hello keys of the real chip are not in it) | The same |
| Firmware | OVMF with its own variables per guest, **a boot entry written by TUR** (4.3), no S3, no S4 | OVMF |
| Identity | The computer's own SMBIOS strings, disk serial and network address, read by the helper (4.4) | Generated once |

Virtio devices can be added later, after the person approves installing
drivers in their Windows, as optional devices; never as the boot disk.

### 4.3 The guest's firmware entry

A guest with fresh firmware variables has no "Windows Boot Manager" entry,
so OVMF falls back to `EFI/BOOT/BOOTX64.EFI`. On a disk shared with TUR that
file can be TUR's shim (bootupd writes it; pull request 112 puts Windows'
copy back; a later shim update overwrites it again), and the guest would
then start TUR's boot loader inside the guest. So the launcher writes the
entry itself, before the guest starts (`dualrunlib/ovmfvars.py`): the EFI
system partition by its partition GUID and
`\EFI\Microsoft\Boot\bootmgfw.efi`, first in `BootOrder`, appended to the
variable store in edk2's own format. No boot index is passed to QEMU, so
OVMF leaves the order alone (the finding of `tests/iso/isovm.py`). The
experiment starts the guest once with Secure Boot enforced and Microsoft's
keys enrolled (on a layer): Windows 11 26H2's boot manager may be signed
with Microsoft's 2023 certificate, which older key sets lack. **Ran once**
(run 48592965021, section 5.12): with Ubuntu's `OVMF_VARS_4M.ms.fd` as the
template, Windows reached the agent in 22.3 s and reported Secure Boot on
(`Confirm-SecureBootUEFI` True).

**Measured in the same run: Windows writes a firmware entry of its own in
the guest.** The guest's variables started with only TUR's entry
(`Boot00D0`, "Windows Boot Manager (TUR guest)"). After the direct guest
session they also held `Boot0002` "Windows Boot Manager", with the same
path, first in `BootOrder` ahead of TUR's (the firmware's own automatic
entries look different: `Boot0001` "UEFI QEMU NVMe Ctrl TURGUEST0001 1",
a device path without a file). It does no harm here (both
point at `bootmgfw.efi` on the same partition), but TUR's entry does not
stay first, and the design should not rely on its position. On the stand-in
PC's own variables, Windows Boot Manager moved from `Boot0003` to
`Boot0001` between the end of native-0 and the end of the final native
start, a change made by a native start, since the guest never had that
file (section 5.12, H10).

**Measured start by start in run 48619184277 (section 5.16).** Windows
added its entry ahead of TUR's in the guest's variables in guest-1, and a
second, identical one, again first, in guest-2. In the stand-in PC's own
variables it renumbered its entry in native-1 and added a second,
identical one, first in `BootOrder`, in native-2: the first two native
starts after guest sessions. Later starts changed nothing. Both stores
end with two "Windows Boot Manager" entries of the same value. The
design consequence is stronger than "do not rely on the position": on a
real PC, the computer's own `BootOrder` is where TUR's entry lives, and
this run saw Windows put a new entry of its own first there twice after
guest sessions. Whether that displaces a TUR entry is the first thing
the next run should measure (5.17).

### 4.4 Identity

`tur-dualrun identity` reads the computer's SMBIOS strings (system, board,
chassis, firmware) from `/sys/class/dmi/id`; the launcher passes them with
`-smbios`, and the disk's serial number and the network address likewise.
The embedded Windows key table (ACPI `MSDM`) can be passed with
`-acpitable`; the prototype has the mechanism (`acpi_tables`) and no command
that uses it, because whether to do so is a licence question for the owner's
lawyer (section 11), and CI has no such table and fabricates none.

## 5. Measurements

The tables 5.1 to 5.10 are the forms a full run fills; `ci/summary.py`
writes them into the run's summary and `results.md`. **The three runs that
completed (48592965021, 48619184277 and 48649937193) filled only parts of
them (5.1, 5.2, 5.7 and 5.10, in part); what they measured is in 5.12,
5.16 and 5.18, and everything not named there is still NOT RUN.** Both
configurations are QEMU/KVM virtual machines on a runner (nested
virtualisation): times are comparable with each other, not with a PC.

| Table | Scenario (`ci/experiment.py`) | What it records |
|---|---|---|
| 5.1 Round trips | `roundtrips` | Five native→guest→native trips: seconds from QEMU's start to the agent's first line in each; how the guest was closed (Windows' own shutdown, or the ACPI power button from the host) and how long that took; per start what Windows reports: model, UUID, licence status and remaining grace, devices present and known, devices with problems, device-installation events, licensing events; whether TUR's stand-in partition is byte-identical; whether the guest wrote to its copy of the partition table. Trips 1 and 2 without the PC's identity, 3 to 5 with it, 5 without a TPM |
| 5.2 Shutdown states | `states` | After a full shutdown, a Fast Startup shutdown and a hibernation of real Windows 11: the first bytes of `hiberfil.sys`, the journal's restart pages, the dirty flag, the boot configuration's resume element, and what the check-list said. Then: what Windows does when a Fast Startup volume is started as a guest anyway (protected, thrown away); the boot type Windows records at each following start |
| 5.3 Faults | `faults` | QEMU killed during start, idle, heavy writing (file data, small files, registry) and during shutdown; the launcher killed while the guest runs, then `recover`. After each: the volume's state by the launcher's reader, the check-list's answer, Windows' own scan in the following start, and at the end a native start with `chkdsk /scan` |
| 5.4 Layers | `layers` | A destructive session thrown away (the disk's allocated extents hashed before and after; the documents' hashes natively); a kept session committed (seconds, bytes) and seen natively; the restore point refused after that native start; a commit killed part-way and run again; an immediate undo and the native view after it; the boot configuration destroyed and restored from TUR's copy |
| 5.5 Integration | `integration` | QEMU's resident memory idle, after ballooning 6 GiB to 3 GiB, and after giving it back; what Windows reports; a USB storage device handed to the running guest (seconds until Windows shows it, and after removal); seconds from the power button to power-off |
| 5.6 Seamless | `seamless`, `remoteapp` | Section 7 |
| 5.7 Other controller, Secure Boot | `controller` | Installed on NVMe, started on AHCI (on a layer); started with Secure Boot enforced |
| 5.8 Saved state | `savedstate` | QEMU's save to a file with NVMe and with AHCI: refused or completed, seconds, bytes; resume and seconds until the agent answers |
| 5.9 Files | `files` | H9's two writes, the driver used on TUR's side, the volume's state after each, Windows' scan |
| 5.10 Windows alone at the end | `final` | Start time against the first native start; boot-start drivers against the baseline; every file on the EFI system partition against the manifest taken before the first guest session; the stand-in PC's firmware entries; Windows' own boot-time records; `chkdsk /scan` |

The synthetic job (`ci/synthetic.py`, 30 cases, no Microsoft software, no
virtual machine) covers on volumes made by `mkfs.ntfs`: every hibernation
variant and its refusal, the dirty flag, clean, unclean and torn journal
pages, an unreadable root directory, a BitLocker signature, a mounted
partition, a missing boot manager, a Linux filesystem under a Windows type,
too little memory, the refusal texts; the view (size, table, mapping, zeros
for TUR's partition, a refused write, the kernel's lock, the shadow); a
protected session thrown away with the whole disk hashed; a commit killed
and run again, undo, and undo refused after the disk changed; the firmware
entry; the copy of the boot files. A volume made by `mkfs.ntfs` is not one
left by Windows: the same reader is run against real Windows in 5.2 and 5.3
(5.2 ran once, run 48619184277, section 5.16: a full shutdown, a Fast
Startup shutdown and a hibernation of a real Windows; 5.3 NOT RUN).

### Runs of the experiment stage (real Windows 11 evaluation, `remoteapp` excluded)

| Run | Commit | How far it got | What broke / what it showed |
|---|---|---|---|
| 43782185137 | `f0aa549` | Seconds into the installation (10 s in this table's first entry; 13 s in the message of commit `1f606f3`; the log was not read again); every scenario "the installation did not finish" | **Harness:** QEMU could not connect to the software TPM: `swtpm` never created its socket. Ubuntu confines `swtpm` with an AppArmor profile that allows only libvirt's and the user's own directories, and the TPM state and socket were under `/mnt/dualrun`. The job ended green because a failed installation is recorded as a finding, not a job failure. The medium was downloaded (89 s), its SHA-256 matched `bc3f2408…c10e38`, and the artifact guard removed nothing (the artifact held only TUR's JSON, logs and the QEMU command) |
| 43786779446 | `448915e` | Queued on 16 November; gave no result (the message of `1f606f3`, 10 December, still calls 43782185137 "the only real run"; Actions were disabled for the owner's account from 16 November to 9 December) | Fix it carried: `host-setup.sh` unloads the `swtpm` profile on the runner; `winvm.py` keeps `swtpm`'s output and, if its socket does not appear, stops with that output and the kernel's AppArmor lines |
| 48440550631 | probably `5423d04`, the branch head then (not read again) | 10 December, 00:31Z: the hosted runner was lost about 67 minutes into the single long Experiment step | **Nothing kept**: no artifact, no log. Why the runner was lost is **not known** |
| **48592965021** | **`db063ef`** | **All eight phases, green, 37 minutes** (16:27:33Z to 17:04:11Z) | After the rebuild of 5.11. Windows installed, one round trip, the final native start with Windows' checks, four protected sessions: section 5.12 |
| **48619184277** | **`2f0b3aa`** | **All nine phases, green, 64.5 minutes** (job 18:41:36Z to 19:46:06Z) | The harness of 5.15. Windows installed, the five registered round trips, `states`, the final native start; boot state after every start: section 5.16. The full shutdown after a resume from hibernation did not complete and was forced off after 421 s (5.16, cause not known); a different host (Intel, not AMD) |
| 48646976259 | the branch head before `e3cb988` (`e2e0089`, report only, on the harness of `e6366f2`; not read from the run) | Stopped in the checks before the download, after about 2 minutes (10 December) | **Harness:** the check of TUR's entry, written into a blank copy of the firmware's template, refused the harness's own correct write: the blank template has no `BootOrder`, so writing one counted as an unexpected new variable ("added ['BootOrder']"); the unit tests' stand-in store had one. Fixed in `e3cb988` (a new `BootOrder` is allowed, its content is checked separately; one unit test with a store without variables). Nothing downloaded, nothing started |
| **48649937193** | **`e3cb988`** | **All ten phases, green; hand-started 21:18Z, results written until 22:27:31Z** (about 69 minutes; the API's step times were not read for this write-up) | The harness of 5.17, with TUR's firmware entry and its control `native0b`. Five round trips, `states` with the cleaning start, the final native start: section 5.18. **Windows displaced TUR's entry from first to third in the stand-in PC's `BootOrder`** in the first two native starts after guest sessions; the shutdown after a resume from hibernation was refused because the session was locked (exit 1271) and the power button was not obeyed; same host type as 48619184277 |
| 48674064784 | `da2f50e` | Stage `lint` only: success, 1 min 45 s (the lead's record; its log was not read for this write-up) | The checks of the arm A harness before the hand-started experiment |
| **48674813843** | **`da2f50e`** | **All eleven phases, green; hand-started 23:41Z, harness 23:52:22Z to 01:12:03Z** (79.7 minutes of harness, about 91 for the job) | **Arm A of 5.19** (5.20): the guest's store a mirror of the PC's, started through `BootNext`; `native0c`. Section 5.21. **TUR's entry stayed first through all 22 starts**; no guest restarted itself. **New:** in `states`, with every native start going through TUR's stand-in entry, the Fast Startup shutdown never finished and the resumed Windows stalled; **a different host** (AMD EPYC 7763, Azure kernel), so the entry and the host are confounded |
| **48697718409** | **`0d6aac3`** | **Five of the eight selected phases did their work; the job was green** (harness 02:32:43Z to 03:12:27Z on 11 December) | The separating run of 5.23, on the Intel host. Section 5.24. With TUR's entry first the Fast Startup shutdown and its resume worked, the resume from hibernation stalled. **Harness:** a false refusal (013) after the cleaning start, so `swap` was refused and `states-b` and `locked-guest` did not run. Entry and host still not separated |
| **51222898415** | **`4842a4c`** | **All eight phases completed, green; `states-b` did only half of its work** (harness 01:59:34Z to 02:53:52Z on 23 December) | The repeat of 5.25, on a third host type (Intel Xeon Platinum 8573C). Section 5.26. TUR's entry first: Fast Startup shutdown and resume from hibernation both worked. Windows' entry first: the Fast Startup shutdown worked, then **the test agent was silent in a living Windows**, so no hibernation and no resume. A locked guest did not obey the power button. Entry and host still not separated |

**Hardening for the first real run (9 December 2026).** First ran in
48440550631, which lost its runner; then partly replaced by the rebuild of
section 5.11 (one step per phase instead of one Experiment step). As
written on 9 December, so that one dispatch by hand cannot waste hours:

- **By hand only.** The `pull_request` trigger is gone; `lint` runs only as
  `stage=lint`. A second dispatch waits for the first (`cancel-in-progress:
  false`), never cancels a running installation.
- **No Remote Desktop, whatever the input.** `remoteapp` is appended to the
  exclusions in the workflow and again in `ci/experiment.py`; before, an
  emptied `exclude` input would have run it (`${EXCLUDE-remoteapp}` does not
  fall back for an empty variable).
- **Three time bounds.** Inputs `budget_minutes` (default 150, replacing the
  fixed 315) and `install_minutes` (default 75, replacing up to 120); the
  Experiment step stops at budget + 15 minutes and the job at budget + 30
  (looked up per allowed budget: expressions have no arithmetic). The
  harness also stops 25 minutes before the job's limit, whatever the steps
  before it took, and every single wait inside a scenario (agent, script,
  shutdown, save) is cut to what is left of the budget; when it runs out
  inside a scenario, the scenario is recorded as stopped by the budget.
- **A watchdog while waiting for the agent** (`ci/watchdog.py`, unit tests
  `ci/test_watchdog.py`). Every minute: disk image allocation, QEMU's CPU
  seconds, a hash of the screen's pixels and its text, into the start's
  `timeline.jsonl` (in the artifact). A start is stopped as dead when the
  screen shows a known dead end in consecutive samples (firmware with
  nothing to start, a Setup error, Setup asking a question, a stop error,
  Windows' recovery, a desktop without the agent for 8 minutes), when for 12
  minutes the disk has not grown by 64 MiB and QEMU used under a quarter of
  one processor, or when for 12 minutes the screen has been pixel-identical
  and the disk has not grown. The 12 minutes are an estimate of Setup's
  quietest phase, not a measurement. A missed "press any key to boot from
  CD" is retried once (reset, keys again); the key loop is 60 s (was 45 s).
- **Cheap checks before the 8.2 GB download** (`ci/preflight.py`): KVM
  opens and creates a VM, OVMF present, at least 10 GiB of memory, the
  tools, free space (44.7 GiB for `roundtrips,controller`: medium 7.7 +
  installed Windows 30 (estimate) + layers 4 + margin 3; 57.7 GiB for every
  scenario), and swtpm started by `winvm.Machine._start_tpm` itself, with
  the same flags, state directory and socket under `/mnt`, its control
  channel asked for its capabilities. On failure: swtpm's output,
  `aa-status` and the kernel's AppArmor lines, and the job stops before the
  download. The AppArmor profile is still unloaded in `ci/host-setup.sh`.
- **The licence text is the accepted one.** After `terms.py`, `ci/medium.py`
  compares every licence text in the medium with
  `ci/accepted-medium.json` and stops the job if it differs; a different ISO
  is only recorded (Microsoft refreshes the build). Only the abbreviated
  hashes quoted in section 2.1 are in the repository; the comparison uses
  their 14 to 16 digits until the full values are filled in.
- **Evidence survives a stop.** `results.md` is rewritten with every save of
  `results.json` and once more in an `always()` step; the cleanup step
  (`always()`) kills any QEMU and swtpm left by a stopped step, then deletes
  the medium, the disk image and the layers, and writes an error annotation
  if any is still there. The only upload is `$WORK/out` (never the medium or a disk).

### 5.0 Synthetic results (measured)

GitHub-hosted Ubuntu 24.04 runner, job `lint` of workflow `exp-dualrun`,
device-mapper targets `error, flakey, linear, multipath, striped, zero`,
test volumes built with ntfs-3g.

| Run | Commit | Cases passed | What it found |
|---|---|---|---|
| 43554037179 | `65a6280` | 9 of 30 | A harness bug: ntfs-3g mounts a volume whose `hiberfil.sys` begins `hibr` **read-only and exits 0**, so the test could not remove its stand-in file and the 21 later cases ran on a "hibernated" volume. (The check-list refused all of them with 010, correctly.) Fixed in `9a29ba2`: mount with `remove_hiberfile`, verify read-write |
| 43753949520 | `af43322` | 29 of 30 | A launcher bug: with the hidden ranges as `flakey … error_writes`, the kept session's `qemu-img commit` into the view ended in `Block job failed: Input/output error`. Changed in `4aea64d`: hidden ranges are a `zero` target; the test now flushes the whole view |
| 43757600470 | `4aea64d` | **30 of 30** | Hidden ranges as `zero`. Its probe of flakey's flush was not shaped like the view (see below) |
| **43764669843** | `81fea51` | **30 of 30** | The flush probe, shaped like the view (a linear part on a loop device, write cache `write back`, and a `flakey … error_writes` part): **a flush fails, EIO**. With `zero`, a flush of the whole view succeeds |
| **43769505329** | `39de56d` | **31 of 31** | Added: **writes outside Windows' partitions are counted and reported** (section 3.2.1). Four 4 KiB writes through a direct view came back exactly: 4 writes, 32 sectors, in 2 areas (partition 4, sectors 1697792–1707391: 3 writes, 24 sectors; unallocated space, sectors 2721792–2744799: 1 write, 8 sectors); notice TUR-DUALRUN-090 shown; one history record; TUR's partition unchanged. A protected session's 64 KiB in TUR's partition was reported from the layer at discard (128 sectors), a second record. An idle session reported none |

Run 43757600470, case by case (seconds are the case's own):

| Case | Result |
|---|---|
| Clean volume | may start; partitions 1, 2, 3, 5 given, TUR's 4 hidden; label `Windows`; the EFI system partition's other system `fedora` seen |
| `hiberfil.sys` `hibr` + data; `HIBR` + data; `hibr`, 4 bytes, resident | hibernated: **refused, 010** (each) |
| `wake`; all zeros; length 0 | used / empty: may start |
| Unknown content | unknown: **refused, 013** |
| Protected session of a hibernated volume | refused in both modes; the experiment switch works in protected mode only |
| Volume marked dirty | may start, with a note (Windows runs its own check) |
| Journal: unclean, clean, torn restart page | read correctly each way; unclean is a note, not a refusal |
| Root directory unreadable | **refused, 013** |
| BitLocker signature | **refused, 030 and 013**; with the key, 013 (no readable boot configuration on the synthetic disk) |
| Windows partition mounted by TUR | **refused, 020**, naming the mount point; no view created |
| No Windows boot manager | **refused, 002** |
| Linux filesystem in a partition typed as Windows data | not given to the guest, with a note |
| Not enough free memory | **refused, 040** |
| Refusal texts | 13 texts, each with a reason and an action, none suggesting to force |
| Attach (direct) | one 2 GiB device; GPT identical; Windows' partitions identical through the view; **TUR's partition reads as zeros** |
| Write into TUR's partition through the view | accepted and **dropped**; TUR's partition byte-identical (300 MiB hashed). Since then also counted and reported (next row of the run table) |
| The kernel's lock | mounting the EFI system partition refused while the view holds it (holder `dm-0`); a second attach refused |
| Writes land where they should | a marker written through the view is on the real partition; **a flush of the whole view succeeds** |
| The partition table is a private copy | a write to it did not reach the disk; reported at detach (sectors 40–47) |
| After detach | token unchanged over an idle session; the volume mounts and reads |
| Protected session, thrown away | the read-only view refuses writes (EPERM); the layer held 96 MiB; **the whole 2 GiB disk byte-identical after discard** (3.6 s) |
| Protected session, kept; commit killed and run again | killed after 1.02 s with 32 of 96 MiB on the disk; a new protected session refused while the commit is unfinished; the second run completed; **undo restored the whole disk byte-identically**; a second kept session, then a change to the disk: **undo refused, 072**; after the change was reverted, undo restored the disk (12.5 s) |
| Guest firmware variables | `Boot00D0: HD(1,GPT,…)/\EFI\Microsoft\Boot\bootmgfw.efi`, first in `BootOrder` |
| Copy of the person's boot files | every file under `EFI` with its checksum |
| This machine's identity strings | 16 SMBIOS fields readable (values not recorded) |
| Everything left as found | TUR's partition unchanged; no view left |

What this proves, and what it does not: the launcher's refusals fire on every
synthetic state the check-list knows; the view gives exactly the given
partitions and never TUR's bytes; layers can be thrown away, kept through an
interrupted commit, and undone, byte for byte, on a 2 GiB disk. It says
nothing yet about volumes left by a real Windows (Fast Startup, real
hibernation, real journals) or about a Windows guest using the view: those
are H1, H2's real part and H6's real part. Run 48592965021 (5.12) has since
shown a real Windows guest using the view once, and the reader on a fully
shut down real Windows; run 48619184277 (5.16) five more direct sessions,
and the reader and the refusals on a real Fast Startup shutdown and a
real hibernation, once each.

**The flush finding, stated exactly.** With `flakey … error_writes` in the
hidden ranges a complete `qemu-img commit` into the view failed with EIO
(one run); with `zero` the same case passes and a flush of the whole view
succeeds. The explanation (dm-flakey is sent the view's cache flushes and,
being "down" with `error_writes`, fails them as writes) is the likely one
but not yet confirmed: run 43757600470's probe was a device made only of
`zero` and `flakey`, which has no write cache, so the kernel sent it no
flush and it "succeeded" without meaning anything. **Run 43764669843
confirmed it** with a probe shaped like the view (a linear part on a loop
device, which has a write cache, plus a flakey part): `fsync` on it fails
with EIO. A Windows guest flushes its disk all the time (every journal
commit); with the first design every one of those flushes would have
failed. `zero` receives no flushes and drops writes: the guarantee that TUR's
blocks have no mapping is unchanged, only the guest's error on a stray write
is lost.

### 5.11 The rebuild after the lost runner (commits `5aa160b`, `db063ef`)

Run 48440550631 lost its hosted runner about 67 minutes into its single
Experiment step and kept nothing. Its cause is still not known. The
harness was rebuilt so that a second loss would leave evidence, and so
that the harness itself could not be one of the causes
(`git diff --stat 5423d04..db063ef`: 13 files, 2,854 lines added, 228
removed, about half of it unit tests):

- **Eight phases, one workflow step each, each with its own artifact
  upload** (`exp-dualrun-1-install` to `exp-dualrun-8-controller`, after
  `exp-dualrun-0-checks`): install, native0, guest-plain, native1, final,
  guest-hv-basic, guest-hv-full, controller. A later phase needs only the
  installed disk and a small state file kept outside the artifact.
- **A heartbeat outside the runner**: every two minutes one line to a
  GitHub check run, so that the last state survives a lost runner; and
  **a host monitor** every 30 s (memory, swap, load, pressure stall
  information, steal, free space, QEMU's processor share and memory, new
  kernel lines) in `host-monitor.jsonl`.
- **Headroom**: the stand-in PC was made smaller, 3 processors and 6144 MB
  instead of 4 and 8192 on a host of 4 processors and 16 GiB; the guest
  2 and 4096 MB. QEMU's out-of-memory score raised to 500, so that the
  kernel would take QEMU and not the runner's own agent, and QEMU started
  under `nice -n 10` (whether that took is in 5.13).
- **Targeted cleanup**: `pkill`, `dmsetup remove_all` and `losetup -D`
  replaced by a cleanup that touches only the QEMU and swtpm processes,
  views and loop devices this experiment made under its work directory.
- **The riskiest configurations last**: Hyper-V enlightenments, the memory
  device, AHCI and Secure Boot run after the round trip and the final
  native start, each on a layer.

Several things changed at once, so **no single change can be credited
with this run reaching its end**, and this run does not say why the
earlier one lost its runner. What can be said: in 48440550631 the
Experiment step ran 67 minutes without finishing; in 48592965021 the
whole installation took 12 minutes of virtual-machine time (721.6 s from
QEMU's start to the agent, `results.json`).

### 5.12 Run 48592965021: the first completed run (10 December 2026)

Dispatched by hand by the owner's account (`giorgiogiudice`, as
`results.json` records), stage `experiment`, all eight phases, budget 240
minutes, installation limit 90 minutes, commit `db063ef`. The job ran
16:27:33Z to 17:04:11Z (36 min 38 s) and was green. Every number below is
from the final artifact `exp-dualrun-experiment` (`results.json`,
`results.md`, `facts/<start>.json`, `sessions/<start>/`,
`host-monitor.jsonl`, `preflight.json`, `medium-check.json`) unless
another file is named. The artifact holds only TUR's own output; the
artifact guard removed nothing (`artifact-guard.json`).

**The set-up.**

| Item | Value |
|---|---|
| Host | GitHub-hosted runner, AMD EPYC 9V45, 4 processors, 15,983 MiB, kernel 7.0.0-1020-azure, QEMU 8.2.2 (Ubuntu), OVMF `OVMF_CODE_4M.secboot.fd` |
| Medium | The accepted one: SHA-256 `bc3f2408…c10e38` compared in full, downloaded in 101 s; the four licence texts inside it equal to the accepted one (`medium-check.json`) |
| Windows | "Microsoft Windows 11 Enterprise Evaluation 10.0.26300", image 1 of 1, installed unattended; one local account, signed in automatically by the test rig |
| Stand-in PC ("native") | 3 processors, 6144 MB; emulated NVMe disk (a raw file), serial `PCNVME0001`; SMBIOS "Example Computers" "Deskbox 5", UUID `11111111-2222-3333-4444-555555555555`; its own firmware variables (from the blank template, so no Secure Boot keys: Windows reported Secure Boot off) and its own software TPM; e1000e on a restricted user network |
| TUR's guest | 2 processors, 4096 MB; the disk through TUR's device-mapper view (direct) or through a qcow2 layer over the read-only view (protected); NVMe serial `TURGUEST0001` (AHCI in one session); QEMU's standard SMBIOS ("Standard PC (Q35 + ICH9, 2009)") with UUID `AAAAAAAA-…-EEEEEEEEEEEE` only; another network address; its own TPM; firmware variables written by TUR (`Boot00D0`); no S3, no S4 |
| The disk after the installation | 1 EFI system partition 260 MiB, 2 Microsoft reserved 16 MiB, 3 C: 67.5 GiB, 4 recovery 892 MiB, 5 D: 2.0 GiB, then **6 TUR, 1 GiB, type Linux root (x86-64), ext4**, added by the harness after the installation as TUR's installer would, with 8 MiB of known data, hashed (SHA-256 `a606f042…cdf8d0d4`); 16.1 GiB of the 100 GiB image allocated |

**The phases** (minutes from `results.json`; step times from the API's
step list):

| Phase | Step (UTC) | Minutes | What ran |
|---|---|---|---|
| (before) | 16:27:35–16:30:49 | 3.2 | checkout, packages, checks before the download (KVM, firmware, memory, disk, swtpm, QEMU started four times on empty disks), the download, the licence text compared |
| install | 16:30:50–16:51:20 | 20.5 | unattended installation; facts; 20 documents written; Windows' shutdown (forced off, 5.13); TUR's partition added and hashed |
| native0 | 16:51:22–16:54:12 | 2.8 | the EFI system partition's manifest; the first native start after the installation; the baseline of boot-start drivers; the stand-in PC's firmware entries |
| guest-plain | 16:54:13–16:56:23 | 2.2 | **the central measurement**: the same disk as TUR's guest, direct, no enlightenments, no memory device; Windows' own disk check inside; detach; the launcher's reader and check-list afterwards |
| native1 | 16:56:25–16:57:49 | 1.4 | Windows by itself again |
| final | 16:57:51–17:00:23 | 2.5 | Windows by itself; its disk check, `chkdsk /scan`, its boot records; the manifest compared; drivers compared; firmware entries |
| guest-hv-basic | 17:00:25–17:01:27 | 1.0 | protected session, 7 enlightenments; discarded |
| guest-hv-full | 17:01:29–17:02:34 | 1.1 | protected session, 12 enlightenments and Hyper-V's memory device; discarded |
| controller | 17:02:37–17:04:04 | 1.5 | protected sessions on AHCI and with Secure Boot enforced; discarded |

**Every start.** "Agent" is seconds from QEMU's start to the first line of
TUR's test agent; "end" is seconds from the request to power-off.
"Windows' boot record" is Windows' own boot duration (event 100 of
`Diagnostics-Performance`), read in the final start.

| Start | Configuration, mode | Agent (s) | End (s) | Windows' boot record (s) | Devices present / known | Devices with a problem | TUR's partition unchanged |
|---|---|---|---|---|---|---|---|
| install | stand-in PC | 721.6 | 421.1, **forced off** | none for this start | 60 / 60 | `ACPI\QEMU0002` | (added after) |
| native-0 | stand-in PC | 43.9 | ≤ 60 (5.13) | 54.8 | 57 / 61 | `ACPI\QEMU0002` | not checked here (the stand-in PC sees the whole disk; covered by the hash at the final start) |
| guest-plain | guest, **direct**, no enlightenments | 41.4 | 9.2 | 46.5 | 56 / 63 | `ACPI\QEMU0002` | **yes** (hashed) |
| native-1 | stand-in PC | 34.1 | 13.6 | none (shut down before Windows writes it) | 57 / 64 | `ACPI\QEMU0002` | not checked here (as native-0) |
| native-final | stand-in PC | 33.5 | 9.6 | 36.2 | 57 / 64 | `ACPI\QEMU0002` | **yes** (hashed after this start: covers every start before it) |
| guest-hv-basic | guest, protected, 7 flags | 21.3 | 8.1 | (on a layer) | 56 / 64 | `ACPI\QEMU0002` | yes (hashed) |
| guest-hv-full | guest, protected, 12 flags + memory device | 20.7 | 7.6 | (on a layer) | 64 / 72 | `ACPI\QEMU0002` | yes (hashed) |
| on-ahci | guest, protected, AHCI, 12 flags | 23.8 | 5.1 | (on a layer) | 55 / 72 | `ACPI\QEMU0002` | yes (hashed) |
| secure-boot-enforced | guest, protected, Microsoft's keys, 12 flags | 22.3 | 4.1 | (on a layer) | 56 / 64 | `ACPI\QEMU0002` | yes (hashed) |

In every start: licence status 5 with reason `0xC004F009` and 0 minutes
of grace, two rearms left, no key in the firmware; Windows' boot type 0x0
(a full start, not a resume from Fast Startup); the same machine GUID; the
same two device-installation events (`UserPnp` 20003, twice); C: "Windows"
and D: "Data", NTFS, the EFI system partition and the recovery partition
without a letter; from native-0 on, partition 6 listed by Windows as type
"Unknown", without a letter, in native and guest starts alike.

**What each phase showed.**

- **install.** Setup ran unattended on the stand-in PC's configuration:
  "Installing Windows 11" at 124 s, the first restart (the "Press any key
  to boot from CD or DVD" prompt left unanswered, as intended) at about
  365 s, "Installing 33 %" to "54 %" from 425 s, "Just a moment" at 606 s
  (`sessions/install/timeline.jsonl`); Windows' start in which the agent
  ran began at 16:40:19.5Z and the agent answered at 721.6 s. Windows
  offered hibernation and Fast Startup, and Fast Startup was on
  (`HiberbootEnabled` 1) in every start. The installation's own shutdown
  did not end in a power-off (5.13).
- **native0.** The manifest of the EFI system partition was taken before
  this start: 146 files. The start reached the agent in 43.9 s. Its
  System log since that start holds one `Kernel-Power` 41 and one
  `EventLog` 6008: Windows recorded the forced power-off at the end of the
  installation as an unexpected shutdown, and started normally after it.
  Baseline: 45 boot-start drivers, `stornvme` and `storahci` among them.
- **guest-plain.** The check-list let the direct session start (no
  refusal, no note), so it was not routed through a layer
  (`via_layer` false). The launcher gave partitions 1 to 5 and hid 6 as a
  `zero` target. Windows reported the guest's identity (model "Standard PC
  (Q35 + ICH9, 2009)", manufacturer QEMU, UUID `AAAAAAAA-…`, no serial,
  firmware "Ubuntu distribution of EDK II", disk serial `TURGUEST0001`)
  and its TPM present and ready. Agent after 41.4 s. Windows' own check
  inside the guest: `fsutil dirty query C:` "NOT Dirty",
  `Repair-Volume -Scan` "NoErrorsFound", no unexpected-shutdown event
  since that start (the query covers only the current start), one warning
  of the storage kind (`Wininit` 15), which appears in every start, native
  ones included. Shut down from inside by TUR's agent in 9.2 s. Detach
  exit 0; the guest did not change its copy of the partition table; TUR's
  partition hash unchanged. Afterwards, by TUR's reader: both NTFS
  volumes not dirty, journals clean, `hiberfil.sys` present on C: with
  its header all zeros ("empty"), none on D:, the boot configuration's
  resume element not set; the check-list again: may start, no refusal,
  no note. In the guest, `powercfg /a` listed hibernation as not
  supported by the firmware (no S4), and Windows' own setting was left as
  it was.
- **native1.** Agent after 34.1 s, shut down in 13.6 s, nothing forced.
- **final.** Agent after 33.5 s. Windows' disk check as above, again
  clean; `chkdsk C: /scan` exit 0, "Windows has scanned the file system
  and found no problems"; the 20 documents written at the end of the
  installation still there; the 45 boot-start drivers identical to the
  baseline; the EFI system partition compared (below); TUR's partition
  unchanged. Windows' own boot records: 54.8 s for native-0, 46.5 s for
  the guest start, 36.2 s for this one.
- **guest-hv-basic, guest-hv-full.** Both enlightenment sets started (7
  flags; 12 flags, with VMBus and Hyper-V's memory device added). With the memory
  device Windows knew 8 more devices (72) and listed no device with a
  problem except `ACPI\QEMU0002`. Discard exit 0 each; device-mapper's
  counters on the view and the layer's own map both showed **0 sectors
  written outside Windows' partitions**; the disk's state token (6.2) was
  the same before and after each session.
- **controller.** On emulated AHCI instead of NVMe (H1x), with the full
  set, Windows reached the agent in 23.8 s and saw the disk as "QEMU
  HARDDISK" on SATA; it knew 8 more devices (72). With Microsoft's keys
  enrolled and Secure Boot enforced, 22.3 s, Secure Boot reported on. Both
  discarded as above: exit 0, nothing written outside Windows' partitions,
  token unchanged.

**The EFI system partition, and what the comparison can show.** The
"before" manifest (146 files, each with its SHA-256) was taken at the
start of phase native0, before native-0. The "after" manifest was taken
at the end of phase final, after native-final had shut down. Between the
two lie **four** starts that could write to the partition: native-0, the
direct guest session, native-1 and native-final (the protected sessions
came later and wrote only to layers). The result: 146 files after, none
added, none removed, three changed: `EFI/Microsoft/Boot/BCD`, `BCD.LOG`
and `BOOTSTAT.DAT`. Windows' boot manager and its other files, the
fallback loader (still Windows' own) and the code-integrity policies are
unchanged.

What this can show: the guest session added and removed nothing on the
partition and changed no executable file there. What it **cannot** show:
which of the four starts changed the three files. There is no control
(no manifest after a native start alone), so "the guest changed only what
Windows changes on any start" is an **inference, not a measurement**. Two
things in the artifact make it plausible without proving it: (1) Windows
writes boot state during native starts: the stand-in PC's firmware
variables, which no guest ever opened, show Windows Boot Manager as
`Boot0003` after native-0 and as `Boot0001` (same path, still first)
after native-final, so native-1 or native-final rewrote that entry; (2)
inside the guest, Windows added a "Windows Boot Manager" entry of its own
to the guest's variables (section 4.3). Windows' BCD store also keeps a
copy of the firmware's boot entries, so the renumbering is one possible
reason for the BCD change; the artifact does not show it. The boot
configuration's hive sequence numbers were read once (30 and 30, after the
guest session), with nothing before to compare. `BOOTSTAT.DAT` is commonly
understood to be the boot manager's status file, written at every start;
that is also not shown here. The control is cheap and is in 5.15.

**The host** (79 samples, 16:28:53Z to 17:04:04Z, `host-monitor.jsonl`):
least memory available 8.57 GiB (during the installation, with the 6 GiB
stand-in PC running), no swap used, highest one-minute load 6.82, processor
pressure (some, avg10) at most 13.9 %, memory pressure at most 0.28 %,
steal 0 %, QEMU's resident memory at most 6,239 MiB, at least 60.6 GiB free
on the work disk, no kernel line naming a cause (out-of-memory kill, hung
task, lockup, I/O error). The heartbeat: 21 calls to GitHub during the
phases, all accepted, no error (`phases.*.heartbeat` in `results.json`).

**Each hypothesis against its registered criterion** (README, `01d0df6`),
from this run only.

| | Registered measurement | What this run gives | Kill met? | Reading |
|---|---|---|---|---|
| H1 | ≥ 5 native→guest→native trips, each start's time, Windows' disk check after the last, boot-start drivers and boot files compared | **1 trip** (native-0 → guest-plain → native-1, then native-final); times above; disk check and `chkdsk` clean after the last; drivers identical; boot files: 3 changed, not attributable. H1x: started on AHCI without repair, on a layer | No: no repair, no recovery environment, in either direction | **Partly supported.** The direction "installed natively, started as a guest, natively again" held once; "repeatedly" is not measured |
| H2 | Each refusal on synthetic volumes and on volumes left by real Windows (hybrid shutdown, hibernation, kill); TUR's partition byte-identical after every session; kills at four moments, then Windows' check | Synthetic: 31 of 31 (section 5.0). Real Windows: six check-list answers "may start" on a fully shut down Windows (no false refusal); TUR's partition unchanged after all five guest sessions; 0 sectors outside Windows' partitions in the four protected sessions (the direct session's count was not kept, 5.13); no real hibernated or Fast Startup volume, no kill | No | **Partly.** The isolation half holds in what ran; the refusal half (a real hibernated or Fast Startup volume must be refused) and the kill half are **not measured** |
| H3 | What Windows reports with the identity carried and without | Only "without" ran: the guest's own model, UUID and disk serial reported; 2 more devices known after the first guest start, 1 more after the next native start; licence status 5 everywhere because the evaluation was **never activated** | (no kill) | **Not measured.** Nothing about activation on an activated Windows |
| H4 | Memory reclaimed with `hv-balloon`, a USB disk handed over, clean shutdown from outside, start-up time | The memory device was present and Windows started with it; nothing was reclaimed; no USB; every shutdown was asked inside Windows by TUR's agent (`shutdown /s /t 0`), not by the power button from outside | — | **Not measured** |
| H5 | (a) RemoteApp windows; (b) hidden window content without Remote Desktop | Neither scenario ran; (a) is excluded for good (owner's licence decision, 16 November 2026) | — | **Not measured** here (section 7.2 has `inwin`'s answer to (b) on GitHub's Windows runners, not in a guest) |
| H6 | (1) destructive session discarded, every byte as before, native start as before; (2) commit seen natively; (3) interrupted commit; (4) undo; (5) boot configuration restored | (1) in part: four ordinary sessions discarded, exit 0, state token unchanged, nothing written outside Windows' partitions, TUR's partition unchanged; no destructive change, the whole disk not hashed, and no native start after them (they ran last). (2) to (5) not run | No, in what ran | **(1) partly; (2) to (5) not measured** |
| H7 | Cold start times in CI; whether a saved guest resumes | Cold starts: 41.4 s (first guest start, no enlightenments), 20.7 to 23.8 s (later guest starts). Which part of the difference is the enlightenments and which is the first start in a new configuration cannot be separated. Saved state not run | Not measured | **Not measured** against the criterion; the times are nested virtualisation, not the owner's class of PC |
| H8 | Windows' volume and partition lists in both configurations | Identical letters and labels in all nine starts (native, guest on NVMe, guest on AHCI); TUR's partition listed, type "Unknown", no letter | No | **Supported for this case.** "Not offered for formatting" was not checked |
| H9 | A file written by TUR seen by the guest; a file written through the guest on the volume; clean both times | Not run | — | **Not measured** |
| H10 | After guest sessions: not slower, same boot-start drivers, same boot files, same firmware entry | Agent 33.5 s at the final start against 43.9 s at native-0; Windows' own boot record 36.2 s against 54.8 s; 45 boot-start drivers identical; Windows Boot Manager entry present, first, same path, renumbered by a native start; boot files: 3 changed, not attributable | No sign of a boot-critical change a native start depends on: two native starts after the guest session, without repair | **Partly.** Speed, drivers and the firmware entry as registered; the boot files are not settled until a control is run |

### 5.13 Anomalies

- **The installation's shutdown became a restart.** After the facts and
  the 20 documents, the harness asked Windows to shut down
  (`shutdown /s /t 0` through the agent, which answered). QEMU did not
  exit within 420 s; the harness took a screenshot
  (`sessions/install/screen-011-did-not-stop.png`: the desktop, clock
  4:51 PM, the evaluation's watermark "Windows License is expired") and
  powered the machine off after 421 s. The artifact shows that Windows
  **started again** in that time rather than hanging on the way down:
  Windows' own boot records hold a start at 16:44:39Z (boot 93.3 s,
  written at 16:46:26Z) that belongs to no session (`final.windows_boot_records`;
  the shutdown was asked between the host monitor's samples at 16:43:54Z
  and 16:44:24Z); the serial log shows a third start of `Boot0003`
  "Windows Boot Manager" during the installation session
  (`sessions/install/serial.log`; the other two fit Setup's own restarts, at about 365 s and at 16:40:19Z); the disk
  image grew by 0.75 GiB and QEMU used 2.4 to 2.9 processors for about a
  minute and a half, then 0.4 to 0.8 (an idle desktop) until it was
  powered off (`host-monitor.jsonl`); a PowerShell window open in the
  last screenshot before the agent answered (`screen-010-watch.png`) is
  not on the later one, as after a fresh sign-in.
  **Why Windows restarted instead of powering off is not known**: the
  harness asked nothing after the shutdown command, and Windows' record
  of the restart's reason was not collected in the next start. The
  forced power-off was then recorded by native-0 as an unexpected
  shutdown (`Kernel-Power` 41, `EventLog` 6008), and native-0 started and
  shut down normally. It happened before any guest session and on the
  stand-in PC's configuration, so it says nothing about the guest; it
  does mean that the first native start after the installation followed a
  power cut.
- **native-0's "60 s" shutdown is the harness's wait, not a duration.** The
  agent did not answer the shutdown request within its 60 s
  (`end_error` "no answer within 60 s"); by then QEMU had already exited,
  so nothing was forced. Its real shutdown time is not known beyond "at
  most 60 s".
- **QEMU's lower priority is not confirmed.** Every QEMU command line
  begins `nice -n 10` (`sessions/*/qemu-command.txt`), and the
  out-of-memory score read back 500 in all nine starts and the four
  preflight starts, but the priority read back 0 every time
  (`qemu_priority.nice`). `ci/winvm.py` reads both right after
  `subprocess.Popen` returns, which happens as soon as `nice` itself has
  been executed: `nice` then still has to lower its priority and execute
  QEMU. The more likely reading is therefore that the value was read
  before `nice` set it, not that it failed (raising one's own nice value
  needs no privilege). The out-of-memory score was written to the same
  process and survives the execution of QEMU. Not fixed in this commit;
  5.15.
- **`ACPI\QEMU0002` has a problem in every start** (`CM_PROB_FAILED_INSTALL`),
  the installation included. It is QEMU's firmware-configuration device,
  present in both configurations; no driver for it is expected. It is not
  something the guest session caused.
- **On AHCI, `stornvme` was not among the boot-start drivers** (44 instead
  of 45; `controller.on-ahci.boot_drivers`). The session was on a layer
  that was thrown away, and the final native start, before it, had all
  45. Why Windows reported it so is not shown. It matters for a direct
  session on another controller (not run): whether such a session would
  leave the next native NVMe start without its boot driver is exactly
  H1x's kill question.
- **The direct session's count of writes outside Windows' partitions was
  not kept.** `detach` returns it (section 3.2.1), but `ci/experiment.py`
  keeps only the exit code, the partition-table result and the token from
  it. TUR's partition is unchanged by construction in a direct session
  (its range is a `zero` target); whether Windows tried to write there is
  what the count would have said. For the four protected sessions it is
  recorded: 0.
- **Device counts grew by one at native-1** (61 known at native-0, 63
  after the guest start, 64 at native-1 and native-final). The run
  records counts only, not which devices, so what was added is not known.

### 5.14 What this run did not measure

- **More than one round trip** (the registration asks for at least five).
- **The carried identity** (the PC's own UUID, serial and disk serial
  kept) and **a start without a TPM**: H3 and the registered trips 3 to 5.
- **Activation on an activated Windows.** The evaluation was never
  activated (no network, by design); licence status 5 everywhere says
  nothing about what a change of machine identity does to a real,
  activated Windows.
- **A Windows hibernated or shut down with Fast Startup.** The check-list
  is designed to refuse it; the synthetic tests cover the refusal (31 of
  31; the lead reports lint run 48591997206 on `db063ef` with the same
  result, not read for this report), but no real Windows was put in that
  state. Fast Startup was on in this Windows; every shutdown in the run
  was a full `shutdown /s`.
- **BitLocker or device encryption.**
- **Scenarios** `states`, `faults`, `layers` (commit and undo), `files`,
  `integration`, `seamless`, `savedstate`. `remoteapp` is excluded for
  good by the owner's licence decision of 16 November 2026.
- **Real hardware.** Both configurations are QEMU/KVM virtual machines on
  a CI runner under nested virtualisation; "native" means the stand-in
  PC's configuration. A virtual-machine result is never a bare-metal
  result (AGENTS.md). Real PCs differ exactly where this is hard: storage
  controllers and their drivers (RAID/VMD modes), graphics cards,
  firmware quirks, vendor recovery partitions, and device encryption,
  which is on by default on many Windows 11 computers.

### 5.15 The next run

> **This run happened**: 48619184277 on `2f0b3aa`, 10 December 2026. Its
> results, and each prediction below against its outcome, are in 5.16.
> The text of this section is left as it was written before the run.

A whole run now costs about 37 minutes, of which the installation is
about 20 and one round trip about 6 (native0, guest-plain and native1
together took 6.4 minutes). The cheapest run that adds the most:

1. **Three small harness changes first** (unit-tested, no run needed for
   them): read QEMU's priority after it has started (and record the
   process name with it); keep the direct session's `dropped_writes` from
   `detach`; take the EFI system partition's manifest and read both
   firmware variable stores **after every start**, so that each change is
   attributed to one start (this is the control for the three boot files);
   and collect, in the next start, Windows' own record of why the
   previous start ended (shutdown or restart, and who asked), so that the
   installation's restart can be explained.
2. **Then one hand-started run**: install, native0, **five round trips as
   registered** (trips 1 and 2 with the generic identity, 3 to 5 with the
   PC's identity carried, trip 5 without a TPM) and the **`states`**
   scenario (Fast Startup, then hibernation, of the real Windows, against
   the check-list, and what Windows does with a Fast Startup volume
   started on a layer). By the times above that is roughly 20 + 5 × 6 +
   the states scenario, inside the present budget.
3. Afterwards, one at a time: `faults` (H2's kills), `layers` (H6's
   commit, interrupted commit and undo, with a native start after), `files`
   (H9), `integration` (H4), `savedstate` (H7).

**What was implemented for that run** (commit `a6c98fb` and the one after it; unit
tests with stand-ins only, nothing run against Windows yet):

- **QEMU's priority** is now read 3 s after QEMU started, together with the
  process name read at the same moment (`qemu_priority.nice`,
  `.process_name`, `.nice_ok`; the value at `Popen` is kept as
  `nice_at_popen`). The out-of-memory record is unchanged.
- **The direct session's `dropped_writes`** (the launcher's count at
  `detach`) is kept in the session's record and shown in the results
  table, beside a protected session's count from its layer.
- **Boot state after every start.** After each start, native or guest,
  direct or protected and thrown away, once QEMU has exited and no view is
  attached, the harness takes the EFI system partition's manifest and reads
  both firmware variable stores (boot entries, and each variable's name with
  a short hash of its value; the stores themselves are never copied). Each
  snapshot is compared with the one before it, so every change belongs to
  exactly one start. The manifests are separate small files
  (`boot-state/NN-<start>.json`); `results.json` and `results.md` hold only
  the differences. For a protected session the comparison is a check of
  discard, and its own copy of the guest's variables is compared too.
- **Windows' own record of how the previous start ended**, in every start:
  User32 1074 and 1076, EventLog 6005, 6006, 6008, 6009, Kernel-General 12
  and 13, Kernel-Power 41, 42, 107, 109, the stop-error record 1001,
  Kernel-Boot 20 and 27, and anything from the evaluation's licence monitor;
  the full list per start in `facts/<start>-end-record.json`, a one-line
  reading in the table. Before the installation's shutdown the harness
  records what Windows has pending (servicing, Windows Update, file renames,
  Setup's state, commands left to run once). Nothing in the answer file or
  `setup.cmd` asks for a restart, so **no cause of the restart in 5.13 was
  found in the harness**; it was not changed. If Windows starts again instead
  of going down, the agent's new hello is noticed, the record is read in that
  start, and Windows is asked once more, instead of idling to the limit.
- **Shutdown times** are now from the request to the moment QEMU was seen to
  exit; the agent no longer waits for an answer from a machine that has gone
  (native-0's "60 s" in 5.13). If the ACPI power button is not obeyed within
  120 s, Windows is asked to shut down itself before any power cut, and a
  clean shutdown may run two minutes into the phase's margin.
- **Boot records (H10)**: native-0, the last trip's native start and
  native-final are kept running until QEMU has run 180 s, then Windows' boot
  record is read; final lists every start's record, or why it has none.
- **The heartbeat's last 40 lines** are carried from phase to phase in the
  state file (redacted again on the way in), so the check run shows the trail
  after a lost runner.
- **Phases**: install, native0, trip-1 to trip-5, states, final (the default
  selection), then guest-hv-basic, guest-hv-full and controller, which remain
  selectable but are not in the default. Each trip is its own step with its
  own guard and upload: a direct guest session (trips 1 and 2 generic
  identity, 3 to 5 the PC's identity carried, trip 5 without a TPM; odd trips
  closed by Windows' own shutdown, even trips by the power button, as section
  5.1 plans), then a native start. The enlightenments are not registered:
  trip 1 has none (as guest-plain, so the runs compare), trips 2 to 5 the full
  set with Hyper-V's memory device (as guest-hv-full). A trip whose native
  start does not reach the agent meets H1's kill and stops the later trips and
  `states`; `final` still runs. Step limits are ceilings, set well above the
  measured times because a trip that runs out of time stops the trips after
  it: install 65 (install_minutes now defaults to 45), native0 10, each trip
  15, states 30, final 10: 190, inside the default budget, now 240 (the job
  stops at 270); final's 10 minutes are kept back from every phase before it.
  By the first run's times the whole run should take 60 to 75 minutes.

**Registered prediction, written before the run** (nothing below has been
measured; the run that tests it is the next hand-started one):

- **Trip 1** (generic identity, guest TPM, no enlightenments, shutdown)
  behaves as guest-plain did: the check-list lets the direct session start,
  the guest reaches the agent in about 40 s, Windows' disk check is clean,
  0 sectors are written outside Windows' partitions, TUR's partition is
  unchanged, the check-list again says "may start", and native-1 reaches the
  agent without repair. The guest's firmware variables gain Windows' own boot
  entry after guest-1 only; the PC's variables change after every native start.
- **The boot-state control**: `BCD`, `BCD.LOG` and `BOOTSTAT.DAT` change after
  native starts as well as after guest starts (written by Windows on any
  start); no executable file and no other file of the EFI system partition
  changes after any start, and none is added or removed.
- **Trip 2** (full set and memory device, power button): the guest is faster
  than trip 1's (about 20 to 25 s), Windows knows about 8 more devices from
  then on, and the power button is obeyed (no fallback, no power cut).
- **Trips 3 and 4** (the PC's identity carried): Windows in the guest reports
  the PC's model, UUID and serials and the disk serial `PCNVME0001`, and
  re-detects fewer devices than in trip 1's first guest start.
- **Trip 5** (no TPM): Windows 11 starts without a TPM (it checks for one at
  installation, not at every start) and reports none; native-5 sees its TPM
  again. Nothing uses the TPM here (no BitLocker), so nothing asks for a
  recovery key.
- **After the five trips**: final's disk check and `chkdsk` are clean, the 45
  boot-start drivers are identical to native-0's, and the boot records of
  native-5 and native-final are not slower than native-0's.
- **states**: a Fast Startup shutdown and a hibernation are both refused by
  the check-list (TUR-DUALRUN-010); the Fast Startup volume started anyway as
  the guest either stops at the resume loader's menu or starts afresh,
  discarding the saved session (not predicted which); Windows by itself then
  starts from Fast Startup (boot type 1), hibernates, resumes with TUR's agent
  answering, and the scenario ends with Windows fully shut down.
- **The installation's restart** may or may not recur; if it does, the start
  after it names the process that asked for the restart (a User32 1074) or
  records a stop error. Which, is not predicted.

**What would kill H1** (registered: "Windows needs repair or reinstallation of
boot files, or a recovery environment, to start in either direction"): any of
the ten starts of the five trips not reaching TUR's agent, or reaching it only
after Windows' automatic repair or recovery screens; an executable boot file
changed by a start; a boot-start driver missing in a native start after a guest
session. **H3 has no kill criterion of its own**; the negative result would be
that the carried identity gives no fewer device re-detections and
hardware-change events than the generic one. **Activation cannot be tested
here**: the evaluation is never activated (no network, by design), so the
licence status is expected to stay 5 everywhere and says nothing about what a
changed identity does to an activated Windows. A Fast Startup or hibernated
volume that the check-list accepts would meet **H2's** kill.

### 5.16 Run 48619184277: five round trips and `states` (10 December 2026)

Dispatched by hand by the owner's account (`giorgiogiudice`, as
`results.json` records) at 18:41 UTC, stage `experiment`, the default
selection (install, native0, trip-1 to trip-5, states, final), budget 240
minutes, installation limit 45 minutes, commit `2f0b3aa` (the harness of
5.15). The job ran 18:41:36Z to 19:46:06Z (64.5 minutes; the estimate in
5.15 was 60 to 75) and was green; all nine phases ran. Every number below
is from the final artifact `exp-dualrun-experiment` (`results.json`,
`results.md`, `facts/<start>.json`, `facts/<start>-end-record.json`,
`boot-state/NN-<start>.json`, `sessions/<start>/`, `host-monitor.jsonl`,
`preflight.json`, `medium-check.json`) unless another source is named;
step times are from the API's step list as the collector logged it. The
artifact guard removed nothing. Where a statement is an inference, it
says so. As in 5.12: both configurations are QEMU/KVM virtual machines on
a CI runner under nested virtualisation; "native" is the stand-in PC's
configuration; nothing here is a result about a real PC; the evaluation
was never activated; there was no BitLocker.

**What differed from run 48592965021.**

| Item | 48592965021 (5.12) | 48619184277 |
|---|---|---|
| Host | AMD EPYC 9V45, 4 processors, 15,983 MiB, kernel 7.0.0-1020-azure | **Intel Xeon 6975P-C**, 4 processors, 15,701 MiB, kernel 7.0.0-1018-aws; QEMU 8.2.2 and OVMF as before |
| Medium | the accepted ISO, SHA-256 compared in full, 101 s | the same ISO, compared in full, 121 s; the four licence texts equal to the accepted one |
| Phases | install, native0, one trip, final, four protected sessions | install, native0, **trip-1 to trip-5**, **states**, final |
| Guest identity | generic only | generic in trips 1 and 2 and in `states`; **carried** in trips 3 to 5: SMBIOS types 0 to 3 (vendor, model "Deskbox 5", the PC's UUID, product, board and chassis serials), the disk serial `PCNVME0001` and the PC's network address. Not carried: processors (2, not 3), memory (4096 MB, not 6144), the TPM (the guest's own, or none in trip 5), and the guest has the enlightenments and Hyper-V's devices the PC does not |
| Enlightenments | none in the direct session | none in trip 1; the full set of 12 and Hyper-V's memory device in trips 2 to 5 |
| Boot state | manifest before native-0 and after final only | the EFI system partition's manifest and both firmware variable stores **after every start** |

Start times are therefore not comparable start for start between the two
runs: the processor family and the cloud changed.

**The phases** (step times from the API; minutes from `results.json`):

| Phase | Step (UTC) | Minutes | What ran |
|---|---|---|---|
| (before) | 18:41:40–18:45:39 | 4.0 | checkout, packages, checks before the download (KVM, firmware, memory, disk, swtpm, QEMU started on empty disks), the download (121 s), the licence text compared |
| install | 18:45:41–19:05:44 | 20.0 | unattended installation (agent after 892.1 s); facts; what Windows had pending; Windows' own shutdown (208.8 s, not forced); TUR's partition added and hashed |
| native0 | 19:05:46–19:09:04 | 3.3 | the reference snapshot (boot partition, the PC's variables); the first native start, kept running 180 s for Windows' boot record; the baseline of boot-start drivers |
| trip-1 | 19:09:07–19:14:20 | 5.2 | guest-1: generic identity, the guest's TPM, no enlightenments, shut down from inside; native-1 |
| trip-2 | 19:14:22–19:17:59 | 3.6 | guest-2: generic, the full set and the memory device, the ACPI power button; native-2 |
| trip-3 | 19:18:02–19:21:30 | 3.5 | guest-3: carried, the guest's TPM, the full set, shut down from inside; native-3 |
| trip-4 | 19:21:33–19:24:43 | 3.2 | guest-4: carried, the guest's TPM, the full set, the power button; native-4 |
| trip-5 | 19:24:46–19:29:22 | 4.6 | guest-5: carried, **no TPM**, the full set, shut down from inside; native-5, kept running 180 s |
| states | 19:29:25–19:42:13 | 12.8 | five starts (below), one forced off |
| final | 19:42:16–19:45:57 | 3.7 | native-final, kept running 180 s; Windows' disk check, `chkdsk /scan`, boot records; comparisons |

**Every start.** "Agent" is seconds from QEMU's start to the agent's first
line; "end" from the request to QEMU's exit. "Before" is how the start
before ended by Windows' own record, as the harness reads it
(`previous_end`): "shutdown.exe" means User32 1074 from `shutdown.exe` on
behalf of the test user with "Shutdown Type: shutdown" (the agent's
`shutdown /s /t 0`); "winlogon, power off" means 1074 from `winlogon.exe`
on behalf of SYSTEM with "Shutdown Type: power off" (the ACPI power
button). The results table prints the first as "asked: other" (anomaly 6).
"Boot partition" is what changed on the EFI system partition after the
start, compared with the snapshot after the start before.

| Start | Configuration, mode | Agent (s) | Ended by, end (s) | Devices present / known | Boot-start drivers | Before | Boot partition |
|---|---|---|---|---|---|---|---|
| install | stand-in PC, Setup | 892.1 | shutdown, 208.8 | 60 / 60 | 45 | Setup's own restart (`winlogon.exe`, "Operating System: Upgrade (Planned)") | (reference taken after) |
| native-0 | stand-in PC | 78.7 | shutdown, 13.6 | 59 / 61 | 45 (baseline) | clean, shutdown.exe (the installation's) | 3 files; PC variables changed |
| guest-1 | guest, direct, generic, guest TPM, none | 65.7 | shutdown, 12.8 | 56 / 63 | 45 | clean, shutdown.exe | 3 files |
| native-1 | stand-in PC | 47.2 | shutdown, 14.2 | 57 / 64 | 45, as baseline | clean, shutdown.exe | 3 files; PC variables changed |
| guest-2 | guest, direct, generic, guest TPM, 12 + memory device | 24.3 | power button, 12.0 | 64 / 72 | 46 (`vmbus` added) | clean, shutdown.exe | 3 files; guest variables changed |
| native-2 | stand-in PC | 48.8 | shutdown, 15.2 | 57 / 72 | 45, as baseline | clean, winlogon, power off | 3 files; PC variables changed |
| guest-3 | guest, direct, carried, guest TPM, 12 + memory device | 23.4 | shutdown, 8.1 | 64 / 73 | 45 | clean, shutdown.exe | 3 files; guest variables changed (firmware's own entry) |
| native-3 | stand-in PC | 47.3 | shutdown, 12.2 | 57 / 73 | 45, as baseline | clean, shutdown.exe | 3 files |
| guest-4 | guest, direct, carried, guest TPM, 12 + memory device | 23.4 | power button, 7.0 | 64 / 74 | 45 | clean, shutdown.exe | 3 files |
| native-4 | stand-in PC | 43.6 | shutdown, 11.2 | 57 / 74 | 45, as baseline | clean, winlogon, power off | 3 files |
| guest-5 | guest, direct, carried, **no TPM**, 12 + memory device | 20.3 | shutdown, 7.1 | 63 / 75 | 45 | clean, shutdown.exe | 3 files |
| native-5 | stand-in PC | 42.7 | shutdown, 12.1 | 57 / 75 | 45, as baseline | clean, shutdown.exe | 3 files |
| state-prepare | stand-in PC | 41.8 | shutdown, 9.0 | (no facts taken) | – | – | 3 files |
| state-fast | stand-in PC | 43.1 | Fast Startup shutdown (`/hybrid`), 8.1 | 57 / 75 | 45 | clean, shutdown.exe | 3 files |
| state-fast-anyway | guest, **protected**, generic, guest TPM, 12 + memory device | 23.2 | shutdown, 8.1; thrown away | 64 / 76 | 46 (`vmbus` added) | unexpected: Kernel-Power 41, EventLog 6008 (inside the layer) | **nothing** |
| state-after-fast | stand-in PC, resumed from Fast Startup | 30.0 | hibernation (`/h`), 5.0 | 59 / 75 | 45 | misread (anomaly 3) | 3 files |
| state-resume | stand-in PC, resumed from hibernation | 48.1 | shutdown asked, **forced off after 421.0** | 59 / 75 | 45 | misread (anomaly 3) | 3 files |
| native-final | stand-in PC | 49.1 | shutdown, 11.1 | 57 / 75 | 45, as baseline | unexpected: Kernel-Power 41, EventLog 6008 (the power cut) | 3 files |

In every start with facts (17; `state-prepare` took none): licence status
5 with reason `0xC004F009`, 0 minutes of grace, two rearms left, no key
in the firmware; the same machine GUID; the same two device-installation
events (`UserPnp` 20003, twice); `ACPI\QEMU0002` the only device with a
problem (as in 5.13); Secure Boot off; C: "Windows" and D: "Data", NTFS,
and from native-0 on partition 6 listed as "Unknown" without a letter, in
native and guest starts alike; Windows' boot type 0x0, except 0x1 in
state-after-fast and 0x2 in state-resume. QEMU's priority, the doubt of
5.13, is settled: nice 10, read 3 s after the start from the process
named `qemu-system-x86`, and out-of-memory score 500, in all 18 starts and
in the preflight starts.

**The five round trips.**

| Trip | Guest: identity, TPM, enlightenments | Guest to agent (s) | Closed by, end (s) | Written outside Windows' partitions | TUR's partition | Windows' disk check in the guest | Check-list after | Native to agent (s) | Native boot-start drivers |
|---|---|---|---|---|---|---|---|---|---|
| 1 | generic, guest, none | **65.7** | Windows' shutdown, 12.8 | 0 sectors, 0 writes | unchanged | not dirty; scan: no errors | may start, no note | 47.2 | the 45 of native-0 |
| 2 | generic, guest, 12 + memory device | 24.3 | power button, 12.0 | 0 sectors, 0 writes | unchanged | the same | the same | 48.8 | the 45 |
| 3 | carried, guest, 12 + memory device | 23.4 | Windows' shutdown, 8.1 | 0 sectors, 0 writes | unchanged | the same | the same | 47.3 | the 45 |
| 4 | carried, guest, 12 + memory device | 23.4 | power button, 7.0 | 0 sectors, 0 writes | unchanged | the same | the same | 43.6 | the 45 |
| 5 | carried, **none**, 12 + memory device | 20.3 | Windows' shutdown, 7.1 | 0 sectors, 0 writes | unchanged | the same | the same | 42.7 | the 45 |

In each trip the check-list let the direct session start (no refusal, no
note, partitions 1 to 5 given, 6 hidden as a `zero` target); detach exited
0; the guest did not change its copy of the partition table; the disk's
state token changed (Windows writes to its own partitions in a direct
session, as expected); the count of writes outside Windows' partitions,
missing in run 48592965021, came from device-mapper's statistics on the
hidden ranges: 0 in all five. Afterwards, by TUR's reader: both NTFS
volumes not dirty, journals clean, `hiberfil.sys` on C: with its header
all zeros, none on D:, the resume element not set; the boot
configuration's hive sequence rose by two per start (28, 32, 36, 40, 44
after the five guest sessions). Each guest session ended as asked, nothing
forced, and the start after it recorded a clean end. With the power button
(trips 2 and 4) Windows' record in the following native start is
`winlogon.exe` initiating "power off" on behalf of SYSTEM and Kernel-Power
109 "Power Action Shutdown Off", which is the ACPI power-button path; after
trips 1, 3 and 5 it is `shutdown.exe` on behalf of the test user,
"Shutdown Type: shutdown". The records match the request in all ten.

**Repair screens: what is shown and what is only not contradicted.**
H1's kill includes reaching the agent "only after Windows' automatic repair
or recovery screens". The watchdog samples the screen once a minute while
waiting for the agent; 15 of the 17 starts after the installation answered
before the first sample, so their screens were never looked at. The two
that were sampled (native-0 at 63.9 s, guest-1 at 63.8 s) show the
desktop. What does speak against a repair in every start is Windows' own
log, merged from the 17 end records: exactly one Kernel-General 12 for
every full start (the two resumes have none, as expected), each preceded
by the previous start's EventLog 6006 and Kernel-General 13 except where
that start ended in Fast Startup, hibernation or the power cut;
Kernel-Boot 20 "the last boot's success status was true" each time; and no
start that belongs to no session. Automatic repair runs in the recovery
environment and restarts, and would have left an extra start. With start
times of 20 to 49 s, "no repair" is supported by Windows' records and not
contradicted by any screen; it was not watched on screen. 5.17 adds early
screen samples.

**Boot state after every start: the control for the three boot files.**
Eighteen snapshots (`boot-state/01-installation.json` to
`18-native-final.json`). The EFI system partition held 146 files in every
one, none added and none removed. After each of the 16 starts whose writes
reached the disk (11 native, 5 guest), exactly `EFI/Microsoft/Boot/BCD`,
`BCD.LOG` and `BOOTSTAT.DAT` had changed, and nothing else; after the
protected session nothing had changed. Over the whole run no other file
changed: not the boot manager, not the fallback loader, not the fonts, not
the code-integrity policies, so no executable file. **Run 48592965021's
three changed files are what Windows writes on any start; the guest
sessions added nothing of their own there** (settled for this case).
One more thing the snapshots show: the BCD store's object count, as TUR's
reader counts it, was 17 after guest-1, 18 after guest-2 to guest-5, and
17 again from state-prepare on, so an object was added between the ends
of guest-1 and guest-2 and removed between the ends of guest-5 and
state-prepare. Which object is not recorded (the reader keeps the count,
the boot manager's elements and the hive sequence).

**Firmware variables, start by start.** "WBM" is an entry named "Windows
Boot Manager" with the path `HD(1,GPT,…)/\EFI\Microsoft\Boot\bootmgfw.efi`.

| After | Stand-in PC's variables (`BootOrder`) | Guest's variables (`BootOrder`) | What changed |
|---|---|---|---|
| installation | 0001 DVD, 0003 WBM, 0002 disk, 0000 | (not yet written) | reference |
| native-0 | 0003 WBM, 0002, 0000 | – | the DVD entry removed (the medium is detached after the installation; the firmware dropping an entry for a device no longer present is the likely reading, not shown) |
| guest-1 | unchanged | TUR wrote 00D0 only; after: **0002 WBM**, 00D0, 0000, 0001 | Windows added its own entry ahead of TUR's; the firmware added 0000 and 0001. The harness did not compare this ("not compared": no snapshot of the guest's store before guest-1); the change is read from the entry TUR recorded writing and the snapshot after |
| native-1 | **0001 WBM**, 0002, 0000 | unchanged | Windows' entry deleted as 0003 and written as 0001 with the same value, first (as in run 48592965021) |
| guest-2 | unchanged | **0003 WBM**, 0002 WBM, 00D0, 0000, 0001 | a **second, identical** Windows entry, first |
| native-2 | **0003 WBM**, 0001 WBM, 0002, 0000 | unchanged | a **second, identical** Windows entry, first |
| guest-3 | unchanged | order unchanged; 0001 now "UEFI QEMU NVMe Ctrl PCNVME0001 1" | the firmware's own disk entry follows the carried disk serial; not Windows |
| native-3 to native-final, guest-4, guest-5 | unchanged | unchanged | nothing (the protected session's own copy: the firmware's disk entry back to `TURGUEST0001`, thrown away with it) |

The four Windows entries (two per store) have the same value (the same
hash of the variable). At the end the stand-in PC's firmware holds two
"Windows Boot Manager" entries with the same path, `Boot0003` first and
`Boot0001` second.

What is observed: Windows changed the PC's boot entries only in native-1
and native-2, the first two native starts after guest sessions, and the
guest's only in guest-1 and guest-2. The three native starts after
guest-3, guest-4 and guest-5, and the native starts of `states`, changed
nothing. What is inferred and not shown: that the guest sessions are what
made Windows write. A plausible mechanism, also not shown: Windows keeps
its own copy of the firmware's boot entries in the BCD store, which both
machines share on the EFI system partition, so after a start on one
variable store it may find the other not matching and write an entry; the
BCD's object count changed in the same window (17 to 18). The run did not
record the BCD's objects, so this cannot be checked from it. Here it
settled after two trips.

Why it matters for TUR: on a real PC, TUR's own boot entry lives in the
computer's variables, normally first in `BootOrder`. Here Windows put a new
entry of its own first in the PC's `BootOrder` both times it wrote there,
and put its entry ahead of TUR's `Boot00D0` twice in the guest's store. If
it does the same on a real PC, the next power-on after a round trip may
start Windows instead of TUR. **Not measured**: this run had no TUR entry
in the PC's variables. It is the first item of 5.17.

**Carried identity, devices, and H3's comparison.**

| Start | Identity Windows reported | Known devices (change) | Present |
|---|---|---|---|
| install | "Deskbox 5" | 60 | 60 |
| native-0 | "Deskbox 5" | 61 (+1) | 59 |
| guest-1 | generic | 63 (+2) | 56 |
| native-1 | "Deskbox 5" | 64 (+1) | 57 |
| guest-2 | generic, + enlightenments and memory device | 72 (+8) | 64 |
| native-2 | "Deskbox 5" | 72 (0) | 57 |
| guest-3 | **carried** | 73 (+1) | 64 |
| native-3 | "Deskbox 5" | 73 (0) | 57 |
| guest-4 | **carried** (the same configuration as guest-3) | 74 (+1) | 64 |
| native-4 | "Deskbox 5" | 74 (0) | 57 |
| guest-5 | **carried**, no TPM | 75 (+1) | 63 |
| native-5, state-fast | "Deskbox 5" | 75 (0) | 57 |
| state-fast-anyway | generic, protected | 76 (+1, thrown away) | 64 |
| state-after-fast, state-resume, native-final | "Deskbox 5" | 75 | 59, 59, 57 |

With the generic identity Windows reported model "Standard PC (Q35 + ICH9,
2009)", manufacturer QEMU, UUID `AAAAAAAA-…`, no serial, firmware "Ubuntu
distribution of EDK II", disk serial `TURGUEST0001`. With the identity
carried (trips 3 to 5) it reported exactly the stand-in PC's: "Example
Computers" "Deskbox 5", UUID `11111111-…`, product and firmware serial
`PC-SN-0001`, board `MB-SN-0001`, firmware "Example Firmware" F.10, disk
serial `PCNVME0001`. **Carrying the identity works as far as Windows
reports it.**

H3's registered expectation was fewer re-detections with the identity
carried than at trip 1's first guest start. The carried starts added one
known device each, trip 1's guest start two (and native-1 one more): fewer
in number, but the comparison does not hold up. (1) Trip 2 came between
them and added the eight devices of the enlightenments, and trip 1 was the
first guest start of any kind, so order and configuration are confounded.
(2) guest-4 had exactly guest-3's configuration and still added one known
device, and the later generic protected start (state-fast-anyway) also
added one: after trip 2, every guest start added one, whichever identity.
(3) The carried identity is partial (processors, memory, TPM and the
Hyper-V devices differ from the PC). (4) The counts cannot say which
devices. **Not supported and not refuted**; H3's "fewer changes" is not
established. The column "device-installation events" does not help: it
counts events of `UserPnp`, `Kernel-PnP` and `DeviceSetupManager` in the
System log since the start, and the only one ever present is `UserPnp`
20003, twice, in every start of both runs, the installation included.
Windows is commonly understood to record device installation mainly in
other logs (Kernel-PnP's own log, the setup log files), which the harness
does not read. The column measures nothing about re-detection.

guest-5 listed one device fewer than guest-3 and guest-4 (63 against 64),
consistent with the missing TPM (inference).

**Devices present on native, 57 or 59: an open point.** native-0,
state-after-fast and state-resume listed 59 devices present; every other
native start after the installation listed 57. The facts hold counts, not
the list, so the two devices cannot be named. Time from Windows' recorded
start to the facts: 125.9 s in native-0, 198.8 s in state-after-fast and
279.5 s in state-resume (these two measured from the start of the kernel
session that Fast Startup and hibernation carried forward, 19:30:23); 45.9
to 80.1 s in all the starts with 57. In run 48592965021, native-0's facts
were taken 89.6 s after its start: 57. So the three 59s are the three
starts with the longest time since the kernel session began, which is
**consistent with** two devices that appear between about 80 and 126 s
after a fresh start and survive Fast Startup and hibernation; it is not
established, and nothing here says what they are. The harness change is in
5.17 (device identifiers, and facts taken twice in one start).

**Trip 5, without a TPM.** Windows started in 20.3 s and reported no TPM
(present and ready false); native-5 reported its TPM present, ready and
owned. Both TPMs are the same software TPM, so Windows' report cannot tell
them apart; "the PC's TPM again" is from the configuration. Nothing used
the TPM (no BitLocker), so this says nothing about a Windows that seals a
key to it.

**Boot-start drivers.** Every native start listed the 45 of native-0, and
final found none added or removed against the list before any guest
session. Inside the guests the list was 45, except in guest-2 and
state-fast-anyway, which listed 46 with `vmbus` added; both had the generic
identity and the full set. guest-3 to guest-5, carried identity and the
same set, listed 45. In run 48592965021 guest-hv-full (generic, full set)
also listed 46. Why `vmbus` is listed as boot-start in some guest starts
and not others is not shown; no native start was affected.

**The `states` scenario.**

| Step | Start | What happened | The disk afterwards (TUR's reader) | Check-list |
|---|---|---|---|---|
| 1 | state-prepare (native) | agent 41.8 s; hibernation on with a full file (2,560,954,368 bytes), Fast Startup on (`HiberbootEnabled` 1); full shutdown, 9.0 s | C: not dirty, journal clean, `hiberfil.sys` header zeros; D: clean; resume element not set | may start, no note |
| 2 | state-fast (native) | agent 43.1 s; `shutdown /s /hybrid /t 0`, off in 8.1 s | C: `hiberfil.sys` begins `HIBR`, 6,402,387,968 bytes; journals of C: and D: not clean; resume element **set** | **refused, exit 3: TUR-DUALRUN-010 and -011**; note: D: not shut down properly |
| 3 | state-fast-anyway (guest, protected, the experiment-only switch) | attach exit 0 in protected mode; agent 23.2 s; Windows **started afresh** (boot type 0x0) and recorded Kernel-Power 41 and EventLog 6008 in its log; shut down in 8.1 s; layer thrown away: exit 0, the disk's state token identical before and after, 0 sectors outside Windows' partitions (device-mapper's counters and the layer's own map), the boot partition and both variable stores unchanged | as after step 2 | – |
| 4 | state-after-fast (native) | agent 30.0 s; boot type **0x1**; Windows' start time 19:30:23.5, the same as state-fast's: the kernel session saved at step 2 was resumed; `shutdown /h`, off in 5.0 s | C: `HIBR`, 6,402,387,968 bytes; journals not clean; resume element set | **refused, exit 3: 010 and 011** |
| 5 | state-resume (native) | resumed: boot type **0x2**, start time again 19:30:23.5, the agent (the process that ran before the hibernation, as designed) alive after 48.1 s; facts taken; full shutdown asked after 57.1 s; **not off after 421 s: powered off** (anomaly 1) | C: `hiberfil.sys` begins `WAKE` ("used"), 2,560,954,368 bytes; journals of C: and D: not clean; resume element not set | may start (exit 0); notes: C: and D: not shut down properly |

The scenario recorded `ends_clean: true` (anomaly 1).

What this shows, for this case: **the check-list refused a real Fast
Startup shutdown and a real hibernation**, each by both of its signals
independently (the `HIBR` header of the hibernation file, 010, and the boot
manager's resume element in the BCD store, 011), and accepted the fully
shut down Windows before them. It shows **why a direct start must refuse**:
started anyway, Windows did not stop at a menu but started afresh and
discarded the saved session, recording the loss as an unexpected shutdown.
Because that happened on a layer that was thrown away, the disk kept the
saved session: the next native start resumed it (boot type 0x1, the same
kernel start time), and the native Windows' event log has no trace of the
guest's start at 19:31:48 (its records go from the Fast Startup shutdown
at 19:31:33 straight to the boot type 0x1 at 19:32:57). That is also the
strongest evidence so far that a protected session is thrown away without
a trace after a change Windows itself treats as destructive (H6 (1)). The
hibernation file grew to the size of Windows' visible memory
(6,402,387,968 bytes) for both the Fast Startup shutdown and the
hibernation, and was back at the configured size after the resume.

**Final, after a power cut.** native-final reached the agent in 49.1 s,
after the harness's power cut of state-resume (anomaly 2). Windows' disk
check: C: not dirty, `Repair-Volume -Scan` no errors, and Kernel-Power 41
and EventLog 6008 in its own start; `chkdsk C: /scan` exit 0, "Windows has
scanned the file system and found no problems"; the 20 documents from the
installation present; the 45 boot-start drivers as before any guest
session; TUR's partition unchanged; the boot partition against the
reference: 146 files, the three that change on every start changed; the
PC's firmware entries as in the table above.

**Windows' own boot records (H10).**

| Start | Boot (s) | Main path (s) | After the main path (s) | Written, after Windows' start |
|---|---|---|---|---|
| native-0 | 103.6 | 30.0 | 73.7 | 109.8 s |
| guest-1 | 67.7 | 31.6 | 36.1 | 114.6 s |
| native-5 | 47.7 | 18.6 | 29.1 | 106.6 s |
| native-final (after a power cut) | 52.8 | 19.9 | 32.9 | 108.9 s |

Of the other starts, eleven were ended 57 to 102 s after QEMU started,
before Windows writes the record (107 to 115 s after its start in the four
that have one); only native-0, native-5 and native-final are kept running
for it, and guest-1 happened to run 180 s. The installation's start has
none although it ran about five minutes (not explained); the protected
session's went to its layer; state-prepare's was not read.

Not slower after the trips: holds, also by the main path alone. Guest against native by Windows' own measure: still
**not established**: one guest record, guest-1, without enlightenments and
the first start on that machine (main path 31.6 s against native-0's 30.0
s; the totals differ mainly by native-0's long phase after the main path,
on the first start after the installation). By the harness's clock guests
with the enlightenments reached the agent in 20.3 to 24.3 s and natives in
42.7 to 49.1 s; but the stand-in PC has no enlightenments, three processors
against two, and both are nested virtual machines, so this **says nothing
about a real PC**, where "native" is bare metal.

**The host** (134 samples, 18:43:25Z to 19:45:56Z, `host-monitor.jsonl`):
least memory available 8.27 GiB (19:26:16Z, native-5 starting), no swap
used, highest one-minute load 3.79, processor pressure (some, avg10) at
most 7.19 %, memory pressure at most 0.49 %, steal 0 %, QEMU's resident
memory at most 6,217.7 MiB, at least 63.9 GiB free, no kernel line naming a
cause and no new line about unhandled processor registers. The heartbeat:
33 calls to GitHub, all accepted. The runner of 48440550631 was lost; it
has not happened in the two complete runs since, and why it happened is
still not known.

**Each registered prediction of 5.15 against its outcome.**

| # | Prediction (5.15, as registered) | Outcome | The number that decides it |
|---|---|---|---|
| 1a | Trip 1: the check-list lets the direct session start | **held** | attach exit 0, no refusal, no note, not routed through a layer |
| 1b | the guest reaches the agent in about 40 s | **did not hold** | 65.7 s (run 48592965021: 41.4 s); anomaly 5 |
| 1c | Windows' disk check is clean | **held** | not dirty; scan "NoErrorsFound" |
| 1d | 0 sectors written outside Windows' partitions | **held** | 0 sectors, 0 writes (device-mapper statistics) |
| 1e | TUR's partition unchanged | **held** | hash unchanged |
| 1f | the check-list again says "may start" | **held** | exit 0, no refusal, no note |
| 1g | native-1 reaches the agent without repair | **held** (repair excluded by Windows' records, not watched on screen) | 47.2 s; one start, boot type 0x0, last boot successful |
| 1h | the guest's variables gain Windows' entry after guest-1 only | **did not hold** | Windows' entry added in guest-1 (read from TUR's recorded entry and the snapshot; the harness's own comparison was not made) and a second, identical one in guest-2 |
| 1i | the PC's variables change after every native start | **did not hold** | changed after native-0 (the DVD entry, likely the firmware), native-1 and native-2; unchanged after the other 8 native starts |
| 2a | `BCD`, `BCD.LOG`, `BOOTSTAT.DAT` change after native starts as well as after guest starts | **held** | changed after all 16 starts that reached the disk (11 native, 5 direct guest), not after the protected one |
| 2b | no executable or other file of the EFI system partition changes, none added or removed | **held** | 146 files in all 18 snapshots; only those three ever changed |
| 3a | Trip 2: the guest is faster than trip 1's, about 20 to 25 s | **held** | 24.3 s |
| 3b | Windows knows about 8 more devices from then on | **held** | 64 → 72 known, 72 in native-2 |
| 3c | the power button is obeyed, no fallback, no power cut | **held** | off in 12.0 s; no fallback; Windows recorded a clean power-off |
| 4a | Trips 3 and 4: Windows reports the PC's model, UUID, serials and disk serial `PCNVME0001` | **held** | "Deskbox 5", `11111111-…`, `PC-SN-0001`, `MB-SN-0001`, `PCNVME0001` |
| 4b | and re-detects fewer devices than in trip 1's first guest start | **partly**: fewer in number, not attributable to the identity | +1 known device each against +2; confounded (see above) |
| 5a | Trip 5: Windows 11 starts without a TPM and reports none | **held** | 20.3 s; TPM present false |
| 5b | native-5 sees its TPM again | **held** | present, ready, owned |
| 5c | nothing asks for a recovery key | **held** (trivially: nothing uses the TPM) | agent reached in 20.3 s and 42.7 s |
| 6a | After the five trips: final's disk check and `chkdsk` clean | **held**, after a power cut that was not planned | not dirty, no errors, `chkdsk` exit 0; 41 and 6008 present from the power cut |
| 6b | the 45 boot-start drivers identical to native-0's | **held** | none added, none removed |
| 6c | the boot records of native-5 and native-final not slower than native-0's | **held** | 47.7 s and 52.8 s against 103.6 s (main path 18.6 and 19.9 against 30.0) |
| 7a | states: a Fast Startup shutdown and a hibernation both refused (010) | **held** | exit 3 each, 010 and 011 |
| 7b | the Fast Startup volume started as the guest stops at the resume loader's menu or starts afresh | **held** (it allowed either) | started afresh: boot type 0x0, 23.2 s |
| 7c | Windows by itself then starts from Fast Startup (boot type 1) | **held** | boot type 0x1, 30.0 s, the same kernel start time |
| 7d | hibernates | **held** | off in 5.0 s; `HIBR`, resume element set |
| 7e | resumes with TUR's agent answering | **held** | boot type 0x2; agent alive after 48.1 s |
| 7f | the scenario ends with Windows fully shut down | **did not hold** | not off 421 s after the request; powered off |
| 8 | the installation's restart may or may not recur; if it does, the next start names who asked | **did not recur**; the second half does not apply | shutdown in 208.8 s; Windows' records: `shutdown.exe`, "Shutdown Type: shutdown", then the shutdown transition, and native-0 the next start |
| H1 kill | any of the ten starts not reaching the agent, or only after repair; an executable boot file changed; a boot-start driver missing natively after a guest session | **not met** | 10 of 10 reached the agent; only BCD, BCD.LOG, BOOTSTAT.DAT changed; 45 of 45 in every native start |
| H2 kill | a Fast Startup or hibernated volume accepted | **not met** | both refused |

Four registered statements did not hold (1b, 1h, 1i, 7f) and one held
only in part (4b); 6a held, but after a power cut nobody planned. None of
them meets a kill criterion.

**Each hypothesis, from this run** (verdicts across both runs are in
section 1).

| | What this run gives | Kill met? | Reading |
|---|---|---|---|
| H1 | Five registered round trips, two identities, with and without a TPM, closed both ways; 10 of 10 starts reached the agent; no repair by Windows' own records; only the three always-changing boot files changed; 45 drivers in every native start; disk check and `chkdsk` clean at the end | No | **Supported for this case** (with run 48592965021: six round trips). Not watched on screen; one Windows build; virtual machines |
| H2 | Refusals on real Windows: Fast Startup and hibernation refused by both signals; no false refusal (seven "may start" answers on a fully shut down or merely unclean Windows, plus the five attaches); isolation: 0 sectors outside in five direct sessions and the protected one, TUR's partition unchanged throughout. No guest kill | No | **Refusal and isolation halves supported for this case; the kill half not measured** |
| H3 | The carried identity reported by Windows; one device added per carried start, against two at trip 1; confounded; activation not testable | (no kill) | **Partly**: carrying works; "fewer changes" not established |
| H4 | The ACPI power button obeyed twice (12.0 s, 7.0 s) with built-in drivers; Windows recorded a clean power-off; the memory device present, nothing reclaimed; no USB | No | **Partly**: clean shutdown from outside measured; memory return and USB not |
| H6 | One protected session on a Fast Startup volume, destructive inside the layer, thrown away; token identical, nothing outside, and the saved session resumed natively afterwards with no trace of the guest's start | No | **(1) partly, stronger than before**; (2) to (5) not measured |
| H7 | Cold starts 20.3 to 24.3 s with the enlightenments, 65.7 s without (first guest start); no saved state | – | **Not measured** against its criterion |
| H8 | Same letters and labels in all 17 starts with facts, both identities; partition 6 "Unknown", no letter | No | **Supported for this case** |
| H10 | Not slower (Windows' records); same drivers; boot files attributed: only the three Windows writes on every start; the PC's firmware entries rewritten by native-1 and native-2, leaving a duplicate | No: nothing a native start depended on | **Partly; not killed**; the firmware-entry rewrite is a finding for the design (4.3) |
| H5, H9 | Not run | – | **Not measured** |

#### 5.16.1 Anomalies of this run

1. **After the resume from hibernation, the full shutdown did not
   complete.** The order of starts in `states` was state-prepare (native)
   → state-fast (native, Fast Startup shutdown) → state-fast-anyway
   (guest, protected, thrown away) → state-after-fast (native, from Fast
   Startup, then hibernation) → state-resume (native, resumed) → power
   cut → native-final. The one guest session in that sequence wrote only
   to a layer that was thrown away: the state token was identical, the
   boot partition and both variable stores unchanged, and the native
   Windows' log shows no trace of it. So no guest session wrote to the disk
   anywhere in the sequence; this is about the stand-in PC, Windows and the
   harness, not about TUR's guest. What the evidence shows: Windows
   resumed (boot type 0x2 at 19:34:18); the agent, asked whether it was
   alive, answered after 48.1 s (no new hello: by design the process that
   ran before the hibernation and had said hello in state-after-fast from
   session 2; its process id was not read again), and the facts were read;
   at 57.1 s the harness sent `shutdown /s /t 0` through the agent, which
   answered without an error, so the command
   ran and returned, but **what it printed was not kept**. Windows' log then
   holds nothing until native-final's start at 19:42:19: no User32 1074, no
   Kernel-Power 109, no EventLog 6006, no Kernel-General 13. Windows
   recorded neither a shutdown request nor a shutdown transition (a caveat:
   events not yet written at a power cut can be lost, though the boot type
   event of 19:34:18 had been written). For seven minutes QEMU used 0.67 to
   1.18 processors and the disk image did not grow; the screenshot at 421 s
   (`sessions/state-resume/screen-001-did-not-stop.png`) shows the lock
   screen, 7:42, no "shutting down". The harness did not try the power
   button before cutting the power: its fallback exists only the other way
   round (power button first, then Windows' shutdown). **The cause is not
   known.** Possibilities the evidence does not decide between: `shutdown`
   refused or failed in the resumed, locked session and said so in the text
   that was thrown away; something in the resumed session held the shutdown
   back before Windows logged it; the request came too soon after the
   resume. It is not the same as run 48592965021's installation anomaly
   (5.13): there Windows started again; here no start lies between the
   resume and the power cut. It did not happen in any of the other 13 full
   shutdowns this run asked for (the installation's included), and run
   48592965021 had no resume; one occurrence, on one build. The
   prediction "ends with Windows fully shut down" did not hold.

   **`ends_clean: true` is a misleading verdict.** `states_leave_clean`
   computes it only from the check-list's exit code and the state of the
   hibernation file after the last start; it does not look at whether that
   start was forced off. The check-list was right to accept the disk (an
   unclean journal is a note by design, 3.1), but "ends clean" reads as
   "Windows shut down", which it did not. Because the verdict was true, the
   scenario's own cleaning start did not run, and `final` followed a power
   cut. Proposed fix in 5.17.
2. **native-final followed the harness's power cut.** Its Kernel-Power 41
   (19:42:21) and EventLog 6008 (19:42:27) are in its own start (Windows'
   start 19:42:19.5, Kernel-Boot 20 "the last shutdown's success status was
   false"), right after the cut at the end of phase `states` (step ended
   19:42:13); no start lies between. They are the harness's power cut, not
   a guest session. Windows replayed its journals by itself; its checks
   were clean (above). Incidentally, one more unplanned case of Windows
   recovering from a power cut of a running native session; not a guest
   kill, which is H2's scenario and was not run. EventLog 6008 gives the
   previous shutdown's time as 7:30:31 PM, which is when the event log
   started in the kernel session that Fast Startup and hibernation carried
   forward, not the moment of the cut.
3. **The harness misreads "how the start before ended" after a resume.**
   `previous_end` splits Windows' log at Windows' start time
   (`LastBootUpTime`), which does not change across a Fast Startup or
   hibernation resume. For state-after-fast and state-resume it therefore
   reports "clean, asked: other", which is the full shutdown of
   state-prepare at 19:30:08, not the Fast Startup shutdown and the
   hibernation that actually preceded them. In native-final, the request it
   quotes ("`shutdown.exe` … has initiated the power off", "Shutdown Type:
   power off") is the Fast Startup shutdown of 19:31:33, not a request
   after the resume: there is none in the log. The facts' boot types (0x1,
   0x2) are right; they are read from the newest Kernel-Boot 27. Fix in
   5.17.
4. **Windows rewrote the stand-in PC's firmware boot entries** and left a
   duplicate (above). Observed, not explained.
5. **Trip 1's guest start took 65.7 s**, against 41.4 s in run 48592965021
   and "about 40 s" predicted. The one screen sample shows the desktop at
   63.8 s, QEMU having used 122.8 processor-seconds by then (both of the
   guest's processors almost fully busy); Windows' own record is 67.7 s
   (main path 31.6 s), against 46.5 s in the first run. The native starts
   were slower in this run too (42.7 to 49.1 s, against 33.5 to 43.9 s;
   native-0 78.7 s against 43.9 s), while the guest starts with the full set
   were not (20.3 to 24.3 s against 20.7 to 23.8 s). Two differences are
   known: the host (Intel and an AWS kernel instead of AMD and an Azure
   kernel), and the history (the first run's native-0 came after an extra
   restart inside the installation, 5.13; this run's was the first start
   after it). Neither is shown to be the reason. **Not explained.**
6. **"asked: other" in the results table** means a User32 1074 whose text
   contains neither "restart" nor "power off": the harness's classifier has
   no word for "Shutdown Type: shutdown", which is what the agent's
   `shutdown /s /t 0` produces. Every such row is a shutdown requested by
   the agent, as intended.
7. **The devices present, 57 or 59** (above): open.
8. **A start dated 2026-12-11T02:53:14Z in every end record**, 7 h 56 min
   after the run, with its 6005 at 02:54:27; it is already in the
   installation's own record, so it is a start during Setup, when Windows'
   clock was off; afterwards Windows' clock agrees with the host's. It
   sorts after every real event. Checked: it changes no verdict (it holds
   no 41, 6008 or 1074, and the boot type is taken from the earliest
   Kernel-Boot 27 after the start). The harness should drop events dated
   after the moment of reading.
9. **The installation's shutdown took 208.8 s, and was a shutdown.** Windows'
   records: 1074 from `shutdown.exe`, "Shutdown Type: shutdown", at
   19:02:10; the shutdown transition at 19:02:28; the event log stopped at
   19:02:44; "shutting down" at 19:04:27; the next start was native-0. QEMU
   used about three processors during it (heartbeat at 19:03:45). What
   Windows had pending before (`pending_before_shutdown`): no servicing,
   no Windows Update restart, no file renames, Setup's state complete,
   nothing to run once; the licence monitor running; Fast Startup on. The
   first run's restart did not recur, and its cause is still not known.
10. **`vmbus` listed as boot-start in two guest starts** (above): not
    explained, no native start affected.
11. **The BCD store gained and later lost one object** (above): which, not
    recorded.

#### 5.16.2 What this run did not measure

- **Activation** on an activated Windows: never activated (licence status
  5, grace 0 in every start); nothing about what a changed identity does.
- **BitLocker** or device encryption; a TPM that holds a key.
- **A TUR entry in the PC's firmware variables**, so whether Windows'
  rewrite of `BootOrder` displaces TUR's entry.
- **Which devices** Windows added or listed: only counts were kept.
- **Repair screens on screen**: 15 of 17 starts after the installation
  were never sampled.
- **Windows' boot record for a guest with the enlightenments**, so guest
  against native by Windows' own measure.
- **Why the full shutdown after the resume did not complete**: the
  command's answer was not kept and the power button was not tried.
- **Kills of a running guest, keeping a protected session, undo, files
  both ways, memory return, USB, a saved guest** (`faults`, `layers`,
  `files`, `integration`, `savedstate`); `seamless`; `remoteapp` is
  excluded for good.
- **A direct session on another controller** (H1x on AHCI was on a layer,
  in the first run).
- **Real hardware**, as in 5.14.

### 5.17 The next run

The second run took 64.5 minutes; a trip costs 3 to 5 minutes, `states`
about 13. In order of what adds the most:

1. **Harness changes first.** **Implemented in commit `e6366f2`** (branch
   `exp/dualrun`, 10 December 2026; unit-tested with stand-ins, not run;
   suites `watchdog` 21, `heartbeat` 12, `cleanup` 8, `phases` 51 tests,
   all passing; the synthetic job was not run, it needs root, loop devices
   and device-mapper). What each item became:
   - **A TUR entry in the stand-in PC's firmware variables, with a
     control: the new phase `native0b`** (described below).
   - **The guest's variable store snapshotted as TUR wrote it**, before the
     first guest start (`boot-state/NN-guest-vars-written.json`); the
     snapshot after guest-1 compares with it.
   - **The BCD's objects after every start**: the launcher's `esp-backup`
     now reads the store with TUR's own BCD reader and lists every object
     (identifier, type, description) and the display orders of the firmware
     boot manager and of Windows' boot manager; the list is in every
     `boot-state` file, the objects added, removed or changed and a changed
     display order in the results.
   - **Device identifiers**: every start's facts list every device Windows
     knows (instance identifier, class, name, present or not); results keep
     the known devices added and gone against the start before, and the
     present ones against the start before of the same kind (native or
     guest), at most 20 of each. native-0 and native-final take their facts
     twice: at the agent (native-0 waited 45 s before, until now) and once
     Windows has written its boot record, at about 180 s. The
     device-installation column is replaced by the known devices added and
     gone.
   - **Every end request's answer kept**: its time, what `shutdown` printed
     and its exit code. **The sign of going down**, looked for 120 s after a
     request through the agent: from outside, QEMU has exited, or the
     screen's text reads as going down ("shutting down", "restarting",
     "getting Windows ready", "don't turn off", ...); from inside, the agent
     no longer answers a 10-second liveness probe (Windows ends the
     session's processes early in a shutdown). No sign (QEMU runs, the agent
     answers, the screen does not say so): Windows' own record since the
     request is read through the agent (User32 1074, Kernel-Power 42 and
     109, EventLog 6006, Kernel-General 13, and whether `shutdown` or
     LogonUI run), then the ACPI power button, 60 s, a screenshot, and only
     then the power cut. **Changed from the list above:** with a sign, the
     wait first runs to the request's own limit (420 s, as before), then the
     power button: the installation's own shutdown took 208.8 s with Windows
     visibly going down (5.16.1, anomaly 9), and a power button in the
     middle of that would change the installation runs 1 and 2 measured.
     Worst case per end: about 4.5 minutes without a sign, about 8.5 with
     one (the second run's cut came after 7); every wait is cut to the
     phase's end.
   - **`previous_end` split at a resume too**: Windows' log is cut where a
     start begins (Kernel-General 12) and where a resume begins (Kernel-Boot
     27 with boot type 0x1 or 0x2, from the Kernel-Power 107 just before
     it); "Shutdown Type: shutdown" is "shut down"; events dated after the
     moment of reading (Windows' own clock, now read with every end record)
     are dropped. Tested against four end records of run 48619184277
     (`ci/fixtures/`): native-1 reads "clean, asked: shut down";
     state-after-fast "Fast Startup shutdown, asked: power off";
     state-resume "hibernation"; native-final "unexpected: EventLog/6008,
     Kernel-Power/41" with no request quoted. All seventeen end records of
     that run read as the table of 5.16 says.
   - **`ends_clean` split** into `windows_shut_down_itself` (no start of the
     scenario cut off) and `checklist_accepts_at_end`; if either is false, a
     cleaning start (a native start, its facts, a full shutdown) runs before
     `final`, recorded with why, and the two verdicts are taken again for
     it; `ends_clean` then describes how Windows was left for `final`.
     `final` records which start the disk saw last and whether it was cut
     off (`follows`, `follows_a_power_cut`).
   - **Early screen samples**: every 5 s for the first 90 s of every start,
     the screen's hash and text into `sessions/<start>/early-screens.jsonl`,
     no picture kept. **Changed from the list above, where it could not be
     done:** the samples are taken while the harness waits for the agent and
     during the pauses after it (20 to 30 s, the same as before), not while
     a script runs in Windows (facts, the disk check), because QEMU's
     control socket takes one command at a time and the harness keeps no
     background thread on it; once the agent has answered, a repair screen
     would need a new start, which the agent and Windows' own records would
     show. What counts as a repair or recovery screen is
     `watchdog.REPAIR_SCREENS`: recovery (automatic repair, "choose an
     option", "your PC/device needs to be repaired", "Windows failed to
     start", startup repair, ...), a stop error, the resume loader's menu,
     Windows' disk check at start ("scanning and repairing drive"), and an
     update being undone. H1's kill counts the first three, as before; a
     disk repair or an undone update is recorded, not a kill by itself. The
     cost: the first runs read the screen once a minute (QEMU's screenshot
     and tesseract); now tesseract runs at the lowest priority on one thread
     (its default uses several), every sample records what it cost, and the
     time to the agent is taken when the agent's line arrived, not when the
     loop looked.
   - **For H10**: guest-2 and native-2 run until Windows has written its
     boot record, as native-0, native-5 and native-final.

   **Phase `native0b`, the control.** Order of phases: `install`,
   `native0` (as before, no TUR entry, so the baseline compares with runs 1
   and 2), **`native0b`**, `trip-1` to `trip-5`, `states`, `final`. In
   `native0b`, before any guest session: the EFI system partition's
   identity from the launcher's survey; a copy of the PC's variable store
   under the work directory (never uploaded, removed with it); an entry
   written by the launcher's own writer (the one that writes the guest's
   entry, 4.3), described **"Fedora"**, the name shim's fallback gives TUR's
   entry today (ADR-0013, ADR-0018), first in `BootOrder`, pointing at
   `\EFI\Microsoft\Boot\bootmgfw.efi` so that every start still reaches
   Windows; the change checked in memory, written to a new file that
   replaces the store, and read back with the harness's own reader (the
   entry with the value written, first, the rest of `BootOrder` and every
   other variable as before). Then a snapshot (only the PC's variables may
   differ), one native start (20 s, facts, a full shutdown) and the
   snapshot after it. From then on every boot-state snapshot says whether
   the entry still exists with the same value, its position in
   `BootOrder`, what is first, and any other entry with its description.
   **A caveat that bears on every reading:** TUR's real entry points at
   `\EFI\fedora\shimx64.efi`; this one points at Windows' own boot manager,
   which Windows may recognise as its own by the path.

   **The safety net, and what each failure does to the run.**
   - The entry cannot be written (the store is full or unreadable) or is
     not as intended in memory: the store is untouched, nothing is started,
     the trips run without the entry; recorded as "not written".
   - Written but not as intended when read back: the copy is put back and
     checked; as above.
   - Written, and native-0b does not reach the agent: the power button for
     90 s, then the power cut (as for any start without an agent); a
     snapshot; the copy is put back and checked byte for byte; one more
     native start (`native-0b-restored`). If it reaches the agent, the trips
     run without the entry; this is itself a result (Windows did not start
     by itself with a foreign first entry in this firmware). If it does not,
     Windows does not start by itself with its own variables either: the
     trips and `states` are not run (as after a failed native-0), `final`
     still runs. Neither case is an H1 kill: no guest session has run.
   - The phase's time runs out during the start: the copy is put back
     before the phase ends; trip-1's native start is then the first start
     with the store from before. The phase's step stopped from outside
     (its limit, a lost process): the next phase puts the copy back first
     and says so.
   - Before the download, `preflight.py` writes the entry into a blank copy
     of the runner's firmware template, reads it back (the check fails if it
     is not there, first, with nothing else changed) and starts the stand-in
     PC once with that store; what the firmware then does with an entry for
     a partition the empty disk does not have is recorded, not judged.

   Limits and budget: `native0b` 18 minutes (expected about 2.5; the
   safety net's worst case about 12.5). Default selection 65 + 10 + 18 +
   5 x 15 + 30 + 10 = **208** minutes of step limits, inside the default
   budget 240 (job 270); all thirteen phases 236.

2. **Then one hand-started run** of the default selection. Estimate: the
   second run's 64.5 minutes, plus `native0b` (about 3), guest-2 and
   native-2 kept running for their boot records (about 3), the second facts
   of native-0 and native-final (about 1), and a cleaning start if
   `state-resume` is cut off again (about 2): **70 to 80 minutes**.
3. **A cleaner H3 design, registered before it runs**, if the owner wants
   H3 decided: one more generic and one carried trip, both without
   enlightenments, after a generic trip that has already met the guest's
   hardware, so that the identity is the only difference; device
   identifiers decide.
4. **Afterwards, one at a time**: `faults` (H2's kills), `layers` (H6's
   commit, interrupted commit and undo, with a native start after), `files`
   (H9), `integration` (H4's memory return and USB), `savedstate` (H7), a
   BitLocker scenario (designed, not written), and the owner's own PC
   (section 10).

**Registered predictions for the third run** (written 10 December 2026,
before it, at commit `e6366f2`; none of this is measured; the run is the
default selection, budget 240, installation limit 45). Confidence is stated
for each; "not predicted" means the two runs give no basis.

| # | Prediction | Confidence and why |
|---|---|---|
| P1 | **The control (`native0b`):** the entry is written and read back as intended; native-0b reaches the agent (about 40 to 80 s); afterwards the entry still exists with the same value and is **still first** in the PC's `BootOrder`, and Windows' own entry is not rewritten or duplicated in that start | Low. Basis: in run 48619184277 the native starts with no guest session before them (native-3 to native-5, the native starts of `states`) changed nothing in the PC's variables, and the rewrites came only in the first two native starts after guest sessions. Against it: no run has had a foreign first entry, and this one points at Windows' own boot manager. **Not predicted:** whether Windows mirrors the entry in its BCD as a firmware object (an object described "Fedora" and a changed firmware display order after native-0b are both possible) |
| P2 | After native-1, Windows' own entry is first in the PC's `BootOrder`, ahead of TUR's; TUR's entry is not deleted and keeps its value | Low (as written for the second run's plan): Windows put its entry first twice after guest sessions, with no TUR entry present |
| P3 | A second, identical "Windows Boot Manager" entry appears in the PC's variables in trip 1 or 2 and not later; in the guest's store, Windows' entry appears ahead of TUR's in guest-1 (now compared by the harness itself) | Low for the PC's store; medium for the guest's (seen in both runs) |
| P4 | The BCD object added between guest-1 and guest-2 in the second run, and removed before `states`, is a firmware object for a "Windows Boot Manager" entry; the firmware display order changes in the same starts as the PC's `BootOrder` | Low: an inference from the timing in 5.16, not shown |
| P5 | The five trips reach the agent without repair, and the early samples show **no repair or recovery screen** (`REPAIR_SCREENS`) in any of the ten trip starts or in native-0b; the boot-partition control as in 5.16: only `BCD`, `BCD.LOG` and `BOOTSTAT.DAT` change, after every start that reaches the disk | Medium-high: ten of ten in the second run, Windows' own records without an extra start |
| P6 | The two devices behind 57 or 59 present are named: present in native-0's and native-final's second facts (about 180 s) and absent in the first | Medium: the three 59s were the three starts read longest after Windows' start |
| P7 | Each carried guest start adds one known device, now named; which, not predicted. H3's negative result of 5.16 stands | Medium for "one each"; H3 needs item 3 |
| P8 | The full shutdown after a resume from hibernation: **not predicted** whether it completes. If it does not, the kept answer says whether `shutdown` failed (exit code and text), the probe says whether the agent still answers and whether Windows recorded a request (1074) or a shutdown transition (109), and the power button is either obeyed or not | Not predicted (one occurrence in one run) |
| P9 | If `state-resume` is cut off again: `windows_shut_down_itself` false, the cleaning start runs, and `final` does not follow a power cut; if it is not, `ends_clean` true with both verdicts true | High: a property of the harness, tested with stand-ins |
| P10 | Windows' boot records exist for guest-2 (the full set of enlightenments) and native-2; guest-2's main path is shorter than native-2's | Medium for the records (written 107 to 115 s after the start in four of four starts kept running); low for the comparison, and on nested virtual machines it says nothing about a real PC |
| P11 | `previous_end` reads every start as Windows' records show it, with no "other" and no misread resume | High: tested on the second run's records |

**Kill statements carried over unchanged.** **H1:** any of the ten trip
starts does not reach the agent, or reaches it only after Windows'
automatic repair or recovery screens (now looked for every 5 s from the
start as well as once a minute: recovery, stop error, the resume loader's
menu); an executable boot file changed; a boot-start driver missing in a
native start after a guest session. **H2:** a Fast Startup or hibernated
volume accepted by the check-list. A failure of native-0b is not an H1
kill (no guest session has run before it); it is reported as a finding
about TUR's entry and the stand-in's firmware.

### 5.18 Run 48649937193: TUR's firmware entry, its control, and the displacement (10 December 2026)

Hand-started by the owner's account at 21:18 UTC, stage `experiment`, the
default selection (install, native0, **native0b**, trip-1 to trip-5,
states, final), budget 240 minutes, installation limit 45 minutes, commit
`e3cb988` (the harness of 5.17 plus the fix after run 48646976259, which
had stopped in the checks before the download; both are in the runs table
of section 5). All ten phases ran and the job was green. Every number below
is from the final artifact `exp-dualrun-experiment` (`results.json`,
`results.md`, `facts/<start>.json`, `facts/<start>-end-record.json`,
`facts/native-0-late.json`, `facts/native-final-late.json`,
`boot-state/NN-<start>.json`, `sessions/<start>/early-screens.jsonl`,
`host-monitor.jsonl`, `preflight.json`), read as untrusted data with
scripts kept outside it; the API's step times were not read for this
write-up, so the phases are given in the harness's own minutes. The
artifact guard removed nothing. Where a statement is an inference, it says
so. As before: both configurations are QEMU/KVM virtual machines on a CI
runner under nested virtualisation; "native" is the stand-in PC's
configuration; nothing here is a result about a real PC; the evaluation
was never activated; there was no BitLocker; Secure Boot was off.

**What differed from run 48619184277.**

| Item | 48619184277 (5.16) | 48649937193 |
|---|---|---|
| Host | Intel Xeon 6975P-C, 4 processors, 15,701 MiB, kernel 7.0.0-1018-aws | the same type and kernel; QEMU 8.2.2 and OVMF as before |
| Medium | the accepted ISO, compared in full, 121 s | the same ISO, compared in full, **300 s** to download (21:26:12Z) |
| Phases | install, native0, trip-1 to trip-5, states, final | the same plus **native0b** after native0 |
| TUR's entry in the stand-in PC's variables | none | **`Boot00D0` "Fedora", first in `BootOrder`**, pointing at `\EFI\Microsoft\Boot\bootmgfw.efi` (5.17), written before native-0b |
| What the harness kept | counts; the BCD store's object count | the BCD store's objects and both firmware display orders after every start; the guest's variable store as TUR wrote it; every device Windows knows, by identifier; every end request's answer; screen text every 5 s from 3 s after QEMU's start until the agent (`early-screens.jsonl`); facts twice in native-0 and native-final |
| `previous_end`, `ends_clean` | misread after a resume; one verdict | split at resumes; two verdicts and a cleaning start (5.17) |
| Kept running for Windows' boot record | native-0, native-5, native-final (guest-1 by chance) | the same plus guest-2 and native-2 (guest-1 again by chance) |

**The phases** (minutes and limits from `results.json`).

| Phase | Minutes (limit) | What ran |
|---|---|---|
| (before) | – | checks before the download from 21:21:07Z (KVM, firmware, memory, disk 87.7 GiB free, swtpm, QEMU on empty disks, TUR's entry in a blank store started once); the download, 300 s; the licence texts compared |
| install | 18.2 (65) | unattended installation, agent after 891.9 s; Windows' own shutdown, **103.3 s** (208.8 s in 5.16), not forced; TUR's partition added and hashed |
| native0 | 3.3 (10) | the reference snapshot; native-0, facts at the agent and again at 184.4 s; the 45 boot-start drivers as the baseline |
| native0b | 1.9 (18) | TUR's entry written and read back; native-0b; snapshot |
| trip-1 | 5.1 (15) | guest-1 (generic, guest TPM, no enlightenments, Windows' shutdown, kept running for its boot record); native-1 |
| trip-2 | 6.4 (15) | guest-2 (generic, guest TPM, 12 + memory device, power button), kept running; native-2, kept running |
| trip-3 | 3.4 (15) | guest-3 (carried, guest TPM, 12 + memory device, Windows' shutdown); native-3 |
| trip-4 | 3.4 (15) | guest-4 (carried, as guest-3, power button); native-4 |
| trip-5 | 4.8 (15) | guest-5 (carried, **no TPM**, 12 + memory device, Windows' shutdown); native-5, kept running |
| states | 10.9 (30) | six starts, one forced off, then the cleaning start |
| final | 3.5 (10) | native-final, facts twice; Windows' disk check, `chkdsk /scan`, boot records; comparisons |

The ten phases took 60.9 minutes; with checkout, checks and the download
the job took about 69 (5.17 estimated 70 to 80). The installation finished
in 18.2 minutes against 20.0 in 5.16, mainly through its shorter shutdown.

**Every start.** "Agent" is seconds from QEMU's start to the agent's first
line; "end" from the request to QEMU's exit. "Before" is `previous_end`,
how the start before ended by Windows' own record. "Loaded" is the
firmware's own line on the first screen sample (3.0 s after QEMU's start),
`BdsDxe: loading Boot#### "<description>"`, read by OCR: which entry the
firmware started.

| Start | Configuration, mode | Loaded | Agent (s) | Ended by, end (s) | Present / known | Boot-start drivers | Before |
|---|---|---|---|---|---|---|---|
| install | stand-in PC, Setup | – | 891.9 | shutdown, 103.3 | 60 / 60 | 45 | Setup's own restart (`winlogon.exe`, "Upgrade (Planned)") |
| native-0 | stand-in PC | 0003 "Windows Boot Manager" | 71.7 | shutdown, 12.7 | 57 / 61 (59 at 184 s) | 45 (baseline) | clean, asked: shut down |
| native-0b | stand-in PC, TUR's entry first | **00D0 "Fedora"** | 45.2 | shutdown, 12.2 | 57 / 61 | 45, as baseline | clean, asked: shut down |
| guest-1 | guest, direct, generic, guest TPM, none | 00D0 "Windows Boot Manager (TUR guest)" | **60.7** | shutdown, 12.4 | 56 / 63 | 45 | clean, asked: shut down |
| native-1 | stand-in PC | **00D0 "Fedora"** | 46.8 | shutdown, 12.2 | 57 / 64 | 45, as baseline | clean, asked: shut down |
| guest-2 | guest, direct, generic, guest TPM, 12 + memory device | 0002 "Windows Boot Manager" | 23.1 | power button, 7.5 | 64 / 72 | 46 (`vmbus` added) | clean, asked: shut down |
| native-2 | stand-in PC | **0001 "Windows Boot Manager"** | 45.2 | shutdown, 12.2 | 57 / 72 | 45, as baseline | clean, asked: power off |
| guest-3 | guest, direct, carried, guest TPM, 12 + memory device | 0003 "Windows Boot Manager" | 22.8 | shutdown, 12.1 | 64 / 73 | 45 | clean, asked: shut down |
| native-3 | stand-in PC | 0003 "Windows Boot Manager" | 44.2 | shutdown, 11.2 | 57 / 73 | 45, as baseline | clean, asked: shut down |
| guest-4 | guest, direct, carried, guest TPM, 12 + memory device | 0003 | 22.4 | power button, 11.5 | 64 / 74 | 45 | clean, asked: shut down |
| native-4 | stand-in PC | 0003 | 44.5 | shutdown, 12.2 | 57 / 74 | 45, as baseline | clean, asked: power off |
| guest-5 | guest, direct, carried, **no TPM**, 12 + memory device | 0003 | 21.5 | shutdown, 12.1 | 63 / 75 | 45 | clean, asked: shut down |
| native-5 | stand-in PC | 0003 | 47.2 | shutdown, 12.1 | 57 / 75 | 45, as baseline | clean, asked: shut down |
| state-prepare | stand-in PC | 0003 | 44.9 | shutdown, 7.0 | (no facts, as designed) | – | – |
| state-fast | stand-in PC | 0003 | 44.7 | Fast Startup shutdown, 12.1 | 57 / 75 | 45 | clean, asked: shut down |
| state-fast-anyway | guest, **protected**, generic, guest TPM, 12 + memory device | 0003 | 24.3 | shutdown, 12.1; thrown away | 64 / 76 | 46 (`vmbus` added) | unexpected: EventLog 6008, Kernel-Power 41 (inside the layer) |
| state-after-fast | stand-in PC, resumed from Fast Startup | 0003 | 33.8 | hibernation, 5.0 | 59 / 75 | 45 | Fast Startup shutdown, asked: power off |
| state-resume | stand-in PC, resumed from hibernation | 0003 | 40.7 | shutdown **refused (1271)**; power button not obeyed; **power cut at 181.7** | 59 / 75 | 45 | hibernation |
| state-clean | stand-in PC, the cleaning start | 0003 | 51.6 | shutdown, 12.2 | 57 / 75 | 45 | unexpected: EventLog 6008, Kernel-Power 41 (the power cut) |
| native-final | stand-in PC | 0003 | 43.3 | shutdown, 11.2 | 57 / 75 (59 at 194 s) | 45, as baseline | clean, asked: shut down |

In every start with facts (19; `state-prepare` takes none): licence status
5 with reason `0xC004F009`, 0 minutes of grace, two rearms left; the same
machine GUID; `ACPI\QEMU0002` the only device with a problem
(`CM_PROB_FAILED_INSTALL`); Secure Boot off; C: "Windows" and D: "Data",
NTFS, and from native-0 on partition 6 listed as "Unknown" without a
letter; boot type 0x0 except 0x1 in state-after-fast and 0x2 in
state-resume; QEMU at nice 10 and out-of-memory score 500. guest-5 reported
no TPM; every other start one.

**The five round trips.**

| Trip | Guest: identity, TPM, enlightenments | Guest to agent (s) | Closed by, end (s) | Written outside Windows' partitions | TUR's partition | Windows' disk check in the guest | Check-list after | Native to agent (s) | Native boot-start drivers |
|---|---|---|---|---|---|---|---|---|---|
| 1 | generic, guest, none | **60.7** | Windows' shutdown, 12.4 | 0 sectors, 0 writes | unchanged | not dirty; scan: no errors | may start, no note | 46.8 | the 45 of native-0 |
| 2 | generic, guest, 12 + memory device | 23.1 | power button, 7.5 | 0 sectors, 0 writes | unchanged | the same | the same | 45.2 | the 45 |
| 3 | carried, guest, 12 + memory device | 22.8 | Windows' shutdown, 12.1 | 0 sectors, 0 writes | unchanged | the same | the same | 44.2 | the 45 |
| 4 | carried, guest, 12 + memory device | 22.4 | power button, 11.5 | 0 sectors, 0 writes | unchanged | the same | the same | 44.5 | the 45 |
| 5 | carried, **none**, 12 + memory device | 21.5 | Windows' shutdown, 12.1 | 0 sectors, 0 writes | unchanged | the same | the same | 47.2 | the 45 |

In each trip the direct session started (the attach exited 0; the guest
would not have been started otherwise), detach exited 0, the guest did not
change its copy of the partition table, and the disk's state token changed
(Windows writes to its own partitions, as expected). Afterwards, by TUR's
reader: both NTFS volumes not dirty, journals clean, `hiberfil.sys` on C:
with a zeroed header, the resume element not set; the boot configuration's
hive sequence 35, 39, 43, 47, 51 after the five guest sessions (two per
start). Nothing was forced, and every following start recorded a clean end
of the kind asked for: `shutdown.exe` "shut down" after trips 1, 3 and 5,
`winlogon.exe` "power off" (the ACPI power button) after trips 2 and 4.
**Five of five again; with the runs before, eleven round trips, 22 trip
starts, all reaching the agent.** Trip 1's slow first guest start
reproduced: 60.7 s (65.7 s in 5.16, 41.4 s in 5.12), Windows' own record
63.5 s with a main path of 29.1 s. The screen sample at 18.6 s in guest-1
reads "Getting devices ready", which no other sample of the run shows:
**consistent with** Windows setting up devices on its first start on the
guest's hardware, which would explain part of the extra time (inference;
the 5-second samples cannot say how long that screen stayed).

**Early screens: what "no repair screen" is worth.** 218 samples in the
20 starts (6 in the installation, which was sampled only from 63 to 89 s;
7 to 17 in the others), every one of them from 3.0 s after QEMU's start
until shortly before or after the agent's line, about every 5.2 s. None
was unreadable, but "unreadable" only means that the screenshot and OCR
did not fail, not that the text is meaningful. Looked at in `guest-1`,
`native-1` and `state-resume`: text on a plain background reads correctly
(the firmware's line with the entry's number, description and path;
"Getting devices ready"; "Welcome" in native-5; the lock screen's clock),
while the desktop and its wallpaper come out as noise. A recovery or
automatic-repair screen is large text on a plain background, so it would
most likely be read (inference, not tested on such a screen). What the
samples cannot exclude is a screen shown for less than about 5 s, between
two samples. What does exclude a repair, independently, is Windows' own log
in the 19 end records: exactly one Kernel-General 12 for every full start
(none for the two resumes), each with Kernel-Boot 20 "the last boot's
success status was true", and no start that belongs to no session;
automatic repair restarts and would leave an extra start. **So: no repair
screen in any sample, and no repair by Windows' records**; in 5.16 only
two starts had their screens sampled at all.

**TUR's entry, Windows' entries and the BCD store, start by start.** "WBM"
is an entry described "Windows Boot Manager" with the path
`HD(1,GPT,…)/\EFI\Microsoft\Boot\bootmgfw.efi`; all of them have the same
value (the same hash), the one Windows Setup created. "Disk" and "UiApp"
are the firmware's own entries. The BCD column is the firmware boot
manager's display order in `EFI/Microsoft/Boot/BCD` after the start, given
as the entries its objects describe.

| After | Loaded at the start | Stand-in PC's `BootOrder` | Guest's `BootOrder` | BCD's firmware display order | Firmware variables written by the start |
|---|---|---|---|---|---|
| installation | – | 0001 DVD, 0003 WBM, 0002 disk, 0000 UiApp | – | DVD, WBM (`{9dea862c…}`, Windows' boot manager), disk, UiApp | reference |
| native-0 | 0003 WBM | 0003 WBM, 0002, 0000 | – | WBM, disk, UiApp (the DVD's object removed) | PC: the DVD entry removed (the medium is detached; likely the firmware) |
| TUR's entry written | – | **00D0 Fedora**, 0003 WBM, 0002, 0000 | – | unchanged | (TUR's write, read back as intended) |
| native-0b | 00D0 Fedora | unchanged: **TUR's entry first of 4, same value** | – | **Fedora** (new object `{5c2bdd83…}`), WBM, disk, UiApp | **none** |
| TUR wrote the guest's store | – | – | 00D0 "Windows Boot Manager (TUR guest)" only | – | (TUR's write) |
| guest-1 | 00D0 (TUR guest) | unchanged | **0002 WBM (new)**, 00D0, 0000 UiApp, 0001 disk "TURGUEST0001" | WBM, `{5c2bdd83…}` **now described "Windows Boot Manager (TUR guest)"**, UiApp, guest's disk (new object; the PC's disk object removed) | guest: Windows' entry 0002 added first; the firmware added 0000 and 0001 |
| native-1 | **00D0 Fedora** | **0001 WBM (new)**, 00D0, 0002, 0000: TUR's entry **second** of 4, same value | unchanged | WBM, `{5c2bdd83…}` "Fedora" again, PC's disk (new object `{102d699e…}`), UiApp | PC: **0003 deleted, 0001 written with the same value, first** |
| guest-2 | 0002 WBM | unchanged | **0003 WBM (new)**, 0002 WBM, 00D0, 0000, 0001 | WBM, `{102d699e…}` now "WBM", `{5c2bdd83…}` "(TUR guest)", UiApp, guest's disk (new object `{553dd13b…}`); 18 objects | guest: a **second, identical** Windows entry, first |
| native-2 | **0001 WBM** | **0003 WBM (new)**, 0001 WBM, 00D0, 0002, 0000: TUR's entry **third** of 5 | unchanged | WBM, `{553dd13b…}` "WBM", "Fedora", `{102d699e…}` "disk", UiApp | PC: a **second, identical** Windows entry, first |
| guest-3 | 0003 WBM | unchanged | order unchanged; 0001 now "…PCNVME0001 1", byte for byte the PC's disk entry | the guest's order again | guest: the firmware's disk entry follows the carried disk serial (not Windows) |
| native-3, guest-4, native-4, guest-5, native-5 | 0003 WBM | unchanged | unchanged | **alternates** with every start between the guest's order and the PC's | **none** |
| state-prepare to native-final | 0003 WBM | unchanged | unchanged | the PC's order, unchanged | none (the protected session's own copy: its disk entry back to "TURGUEST0001", thrown away) |

After every start from the installation on, BCD's firmware display order is
**the `BootOrder` of the variable store that start ran on, entry for
entry, with the descriptions of that store**, and its object count is 13
plus the number of entries in that order (16, 17 or 18). That holds in all
19 snapshots after a start that reached the disk (the installation's
included).

**What is shown.**
1. The control: with TUR's entry first and no guest session before it,
   native-0b started through TUR's entry and changed no firmware variable;
   Windows mirrored TUR's entry into its BCD store as a firmware object
   described "Fedora", first in the BCD's display order, as the PC's
   `BootOrder` has it. 5.17's P1 held.
2. The displacement: in native-1, the first native start after a guest
   session, the PC's variables changed: Windows' entry `Boot0003` deleted,
   an entry with the same value written as `Boot0001`, first; TUR's entry
   second, kept with its value. In native-2, a second identical Windows
   entry (`Boot0003`) written first; TUR's entry third of five. Nothing in
   the PC's variables changed afterwards (the nine native starts from
   native-3 to native-final). The guest's store changed in the same pattern one start
   earlier each time (guest-1, guest-2). The entry numbers, their order and
   the start in which each appeared are exactly those of run 48619184277,
   which had no TUR entry (5.16).
3. The consequence, on screen: the firmware's own line shows that native-1
   still started through TUR's entry (the change was written during it),
   and that **from native-2 on every start of the stand-in PC went through
   a Windows entry**: `Boot0001` at native-2, `Boot0003` afterwards. On a
   real PC whose TUR entry points at TUR's shim, TUR would not have started
   at power-on from the second round trip on (inference from the stand-in;
   here every entry reaches Windows).
4. From guest-2 on, the guest too was started through Windows' own entries
   (`Boot0002`, then `Boot0003`), not through the entry TUR wrote; the
   harness writes the guest's store once, before guest-1, and keeps it.

**What is inferred, and what the lead's reading gets wrong.** The BCD
store is on the EFI system partition that both machines use, so each start
finds the BCD as the start before left it: after a guest start, mirroring
the guest's store; after a native start, the PC's. That much is shown. The
reading "Windows applies the BCD's display order to whichever firmware it
starts on" is **contradicted** by trips 3 to 5: in each of those six starts
the BCD arrived with the other store's order (for example before native-3:
WBM 0003, WBM 0002, TUR's 00D0, UiApp 0000, disk 0001, against the PC's
0003, 0001, 00D0, 0002, 0000), and Windows rewrote the BCD to the order of
the store it had started on, not that store to the BCD's order. Also in
native-1 and native-2 the entries other than Windows' kept their previous
relative order in the PC's store (disk before UiApp), not the order the BCD
brought from the guest (UiApp before disk). The direction seen in every
start is firmware → BCD. What Windows wrote into the firmware, in all eight
writes of runs 48619184277 and 48649937193, was one new Windows entry, put
first, at the lowest unused number.

One rule fits all eight writes and all the starts that wrote nothing, in
both runs (an inference; the harness does not read which entry Windows'
BCD regards as its own, if it records one at all): **Windows writes a new
entry when the store it started on does not hold its own entry at the
number it last knew from the shared BCD**. guest-1: it last knew 0003 (the
PC's); the guest's store had no 0003, so 0002 (lowest free) was created.
native-1: it knew 0002 (the guest's); the PC's 0002 is the disk entry, so
0001 was created. guest-2: it knew 0001; the guest's 0001 is the disk
entry, so 0003 was created. native-2: it knew 0003; the PC's 0003 was free
(deleted in native-1), so 0003 was created. From then on both stores hold
Windows' entry at 0003, and Windows wrote nothing in the twelve starts that
followed (guest-3 to native-final, the protected session aside; guest-3's
one change was the firmware's own disk entry).
native-0b fits too: the PC's 0003 was Windows' entry. **Not explained** by
it: why Windows deleted the PC's `Boot0003` in native-1 (in both runs) but
deleted nothing in guest-2 or native-2. The rule is what 5.19's proposal
rests on; it must be read as a hypothesis, not as a mechanism shown.

So the lead's conclusion that **the guest sessions caused the
displacement, not merely a second native start**, is supported but not
shown: the writes came only in native starts that followed a guest session
whose store differed from the PC's, and the only native start with TUR's
entry and no guest session before it wrote nothing. **Confounds:**
(1) TUR's stand-in entry points at Windows' own `bootmgfw.efi`, so Windows
may treat it as one of its own; TUR's real entry points at
`\EFI\fedora\shimx64.efi`. (2) TUR's PC entry and the guest's entry have
the same number, 00D0, with different descriptions, so one BCD object
changed its description at every start. (3) One control start (native-0b),
directly after native-0. (4) One run with TUR's entry; the run without it
(5.16) shows the same writes, which says the entry did not cause them, not
what did. (5) Both "machines" run the same OVMF build; a real PC's firmware
may itself reorder entries. (6) One Windows build, never activated, Secure
Boot off.

**Devices, by identifier.**

- **The two devices behind 57 or 59 present (P6)** are software devices of
  the print spooler: `SWD\PRINTENUM\PRINTQUEUES` (Root Print Queue) and
  `SWD\PRINTENUM\{6CE5DA16-2576-4188-A5ED-DC4556B86C3D}` (Microsoft Print
  to PDF). Absent from native-0's first facts (114.4 s after QEMU's start)
  and present in its second (184.4 s); the same in native-final (69.2 s
  and 193.5 s); present in state-after-fast and state-resume, whose kernel
  session had begun at 22:14:04 with state-fast; gone again in state-clean.
  So the 57/59 of 5.16 is the time the facts were read, not hardware.
- **guest-1's two** known devices: the generic identity's computer device
  (`SWD\COMPUTER\MFG_QEMU&PROD_STANDARD_PC_(Q35_+_ICH9__2009)`) and a
  driver-enumerated software component bound to it
  (`SWD\DRIVERENUM\…VOCAEFFECTPACK&1&32822364&0`). **native-1's one**: a
  volume shadow copy, `STORAGE\VOLUMESNAPSHOT\HARDDISKVOLUMESNAPSHOT1`
  (known from native-1, created at some point after guest-1's facts; who
  made it was not recorded).
- **guest-2's eight**: Hyper-V's bus (`ACPI\VMBUS\0`), the Remote Desktop
  USB hub and camera bus, three UMBus enumerators, `VMBUS\POWERDEVICE`, and
  Hyper-V's dynamic-memory device: all from the enlightenments and the
  memory device, as 5.15 predicted.
- **The one added per carried start (P7)** is each time a new instance of
  Hyper-V's dynamic-memory device (`VMBUS\{525074DC-…}\{C5994F0A-…}` in
  guest-3, `{AE667C92-…}` in guest-4, `{5A6B932C-…}` in guest-5), the
  previous instance going absent; the generic protected start
  state-fast-anyway added one more of the same kind (`{A54FEC28-…}`). The
  instance identifier differs at every start (that QEMU's `hv-balloon` gets
  a new identifier per start is the likely reason, not checked). **It has
  nothing to do with the carried identity.** With the identity carried, the
  computer device and its software component were the stand-in PC's, which
  Windows already knew from the native starts, so nothing was added for
  them; with the generic identity they were added once, at guest-1, and
  were known afterwards (state-fast-anyway added none of them). H3's "fewer
  changes" therefore comes down to two devices added once on the first
  generic start.
- guest-5's one device fewer is the TPM (`ACPI\MSFT0101\1` absent), as 5.16
  inferred.
- native-0 added a volume device whose identifier ends in `#00000011A8500000`:
  0x11A8500000 is 75,838,259,200, the offset of TUR's partition 6. Windows
  enumerated TUR's partition as a volume (it got no letter, H8).

**The `states` scenario.**

| Step | Start | What happened | The disk afterwards (TUR's reader) | Check-list |
|---|---|---|---|---|
| 1 | state-prepare | hibernation on, full file (2,560,954,368 bytes), Fast Startup on; full shutdown, 7.0 s | clean; `hiberfil.sys` header zeros; resume element not set | may start, no note |
| 2 | state-fast | `shutdown /s /hybrid`, 12.1 s | `HIBR`, 6,402,387,968 bytes; journals of C: and D: not clean; resume element set | **refused, exit 3: 010 and 011** |
| 3 | state-fast-anyway (guest, protected, the experiment-only switch) | agent 24.3 s; Windows started afresh (boot type 0x0, Kernel-Power 41 and EventLog 6008 inside the layer); layer thrown away: exit 0, the base's state token identical before and after, 0 sectors outside Windows' partitions by the layer's map; boot partition and both stores unchanged | as after step 2 | – |
| 4 | state-after-fast | boot type **0x1**, the kernel session of 22:14:04 resumed; no trace of the guest's start at 22:15:39 in Windows' log; `shutdown /h`, 5.0 s | `HIBR`; journals not clean; resume element set | **refused, exit 3: 010 and 011** |
| 5 | state-resume | boot type **0x2**; the agent alive after 40.7 s; the lock screen from 13.8 s on; facts; full shutdown asked: **exit 1271**, then the power button, then the power cut (below) | `WAKE`, 2,560,954,368 bytes; journals not clean; resume element not set | may start; notes: C: and D: not shut down properly |
| 6 | state-clean (the cleaning start, "forced off: state-resume") | agent 51.6 s; Windows recorded the power cut (41, 6008); full shutdown, 12.2 s | clean; `WAKE` header (a used file); resume element not set | may start, no note |

`windows_shut_down_itself` false, `checklist_accepts_at_end` true; after
the cleaning start both true, and `final` follows `state-clean`'s clean
shutdown (`follows_a_power_cut`: false). The check-list's refusals and the
started-anyway case reproduce 5.16 exactly.

**The shutdown after the resume, explained for this run.** The agent ran
`shutdown /s /t 0` 51.6 s after QEMU's start; it exited **1271** and printed
"The machine is locked and cannot be shut down without the force option."
At 120.7 s the probe found QEMU running, the agent answering, the screen
not saying "shutting down", nothing in Windows' log since the request (no
1074, no 109), and, of the two processes it looks for, `LogonUI` running
and `shutdown` not. The ACPI power button at 121.3 s was not obeyed within
60 s; the power cut came at 181.7 s; the screenshot shows the lock screen
(10:22). So in this run Windows refused the request because the resumed
session was locked; it did not hang. **For run 48619184277 this is the
likely explanation, not a shown one**: the same sequence, the lock screen
on its screenshot and no 1074 in its log, but its answer was not kept.
**Why the power button was not obeyed is not known.** It had been obeyed
in all four guest sessions closed with it (trips 2 and 4 of runs
48619184277 and 48649937193), each an unlocked desktop after a fresh
start; it was never tried on a native start, on a
lock screen or after a resume before this, so those three differences are
confounded.

**Final.** native-final reached the agent in 43.3 s after the cleaning
start's clean shutdown. Windows' disk check: C: not dirty, scan no errors,
no unexpected shutdown recorded; `chkdsk C: /scan` exit 0, "Windows has
scanned the file system and found no problems"; the 20 documents present;
the 45 boot-start drivers as before any guest session (none added, none
removed); TUR's partition unchanged; the boot partition against the
reference: 146 files, only `BCD`, `BCD.LOG`, `BOOTSTAT.DAT` changed. The
EFI system partition held 146 files in all 22 snapshots, and after every
start that reached the disk exactly those three files had changed; after
the protected session nothing had.

**Windows' own boot records (H10, P10).**

| Start | Boot (ms) | Main path (ms) | After the main path (ms) |
|---|---|---|---|
| native-0 | 101,971 | 29,051 | 72,920 |
| guest-1 (no enlightenments) | 63,458 | 29,058 | 34,400 |
| guest-2 (the full set and the memory device) | **27,638** | **8,038** | 19,600 |
| native-2 | **50,225** | **23,525** | 26,700 |
| native-5 | 52,771 | 8,371 | 44,400 |
| native-final | 62,548 | 18,848 | 43,700 |

guest-2's record exists and its main path is shorter than native-2's (8.0
against 23.5 s), as P10 predicted. But native-5's main path was 8.4 s, as
short as guest-2's: the native main path ranged from 8.4 to 29.1 s in this
run, so one pair says little, and on nested virtual machines nothing about
a real PC. Not slower after the trips: native-5 and native-final 52.8 and
62.5 s against native-0's 102.0 s (main path 8.4 and 18.8 against 29.1).

**The host** (136 samples, 21:21:07Z to 22:27:31Z): least memory available
8.23 GiB (22:22:37Z, waiting for state-clean's agent), no swap, highest
one-minute load 5.32 (22:05:16Z, guest-4 just answered), processor pressure
at most 7.11 %, memory pressure at most 0.55 %, steal 0 %, QEMU's resident
memory at most 6,215.6 MiB, at least 63.9 GiB free, no kernel line naming a
cause, no new line about processor registers, the heartbeat accepted with
no error.

**The predictions of 5.17 against the outcome.**

| # | Prediction (5.17, confidence) | Outcome | Evidence |
|---|---|---|---|
| P1 | native0b: written and read back; native-0b reaches the agent (about 40 to 80 s); the entry still exists, same value, still first; Windows' entry not rewritten or duplicated (low) | **held**. Not predicted, and it happened: a BCD object "Fedora", first in BCD's display order | `scenarios.native0b` in `results.json`; `boot-state/03-tur-entry-written.json`, `04-native-0b.json`; 45.2 s |
| P2 | After native-1 Windows' entry first, ahead of TUR's; TUR's not deleted, same value (low) | **held** | `boot-state/07-native-1.json`: 0001 WBM, 00D0, 0002, 0000; 00D0's hash unchanged |
| P3 | A second identical WBM entry in the PC's store in trip 1 or 2 and not later; in the guest's store Windows' entry ahead of TUR's in guest-1, compared by the harness (low; medium) | **held** | `boot-state/09-native-2.json` (0003, same hash as 0001); `05-guest-vars-written.json` against `06-guest-1.json` |
| P4 | The object added between guest-1 and guest-2 in 5.16 is a firmware object for a WBM entry; the firmware display order changes in the same starts as the PC's `BootOrder` (low) | **partly; the second half did not hold.** The object added in guest-2 is a firmware object (type `101fffff`), added when a store gained its fifth entry, a second Windows entry; by identifier, the object added carries the guest's disk entry's description and an existing one took "Windows Boot Manager". The display order changed after native-0, native-0b and every start of the trips, the PC's `BootOrder` only in native-0, native-1 and native-2 | `boot-state/06` to `15`; `results.md`, boot-state table |
| P5 | The ten trip starts and native-0b reach the agent without repair, no repair screen in the early samples; only the three boot files change after every start that reaches the disk (medium-high) | **held**, with the limit of 5-second sampling (above) | `sessions/*/early-screens.jsonl`; `facts/*-end-record.json`; `boot-state/*.json` |
| P6 | The two devices behind 57/59 named: present in native-0's and native-final's second facts, absent in the first (medium) | **held**: the Root Print Queue and Microsoft Print to PDF | `facts/native-0.json`, `facts/native-0-late.json`, `facts/native-final.json`, `facts/native-final-late.json` |
| P7 | Each carried guest start adds one known device, named; H3's negative result stands (medium) | **held**: a new instance of Hyper-V's dynamic-memory device each time, unrelated to the identity | `facts/guest-3.json`, `guest-4.json`, `guest-5.json`, `state-fast-anyway.json` |
| P8 | Not a prediction: whether the shutdown after the resume completes; if not, the answer, the probe and the power button say what happened | (not predicted) it did not complete; the conditional instruments worked as written | `results.json`, session `state-resume` |
| P9 | If state-resume is cut off: `windows_shut_down_itself` false, the cleaning start runs, `final` does not follow a power cut (high) | **held** | `scenarios.states`; `scenarios.final.follows` |
| P10 | Boot records for guest-2 and native-2; guest-2's main path shorter (medium; low) | **held**: 8,038 against 23,525 ms; weak, see above | `scenarios.final.windows_boot_records` |
| P11 | `previous_end` as Windows' records show it, no "other", no misread resume (high) | **held**: all 19 verdicts checked against the raw end records | `facts/*-end-record.json` |
| H1 kill | any trip start not reaching the agent or only after repair or recovery screens; an executable boot file changed; a boot-start driver missing natively after a guest session | **not met** | 10 of 10; three files only; 45 of 45 |
| H2 kill | a Fast Startup or hibernated volume accepted | **not met** | both refused, 010 and 011 |

Of the ten predictions, nine held and one (P4) held only in part, its
second half not holding as worded; P8 was not a prediction. None meets a
kill criterion.

**Each hypothesis, from this run.** Most of what follows rests on virtual
machines standing in for both the PC and the guest.

| | What this run gives | Kill met? | Reading |
|---|---|---|---|
| H1 | Five more registered round trips (eleven over three runs), 10 of 10 trip starts reached the agent; no repair by Windows' records and none in screen samples every 5 s; only the three boot files changed; 45 drivers in every native start; checks clean at the end | No | **Supported for this case**; virtual machines, one build |
| H2 | Fast Startup and hibernation refused again by both signals; eight "may start" answers on fully shut down or merely unclean Windows, no false refusal; 0 sectors outside in the five direct sessions (device-mapper statistics) and the protected one (the layer's map); TUR's partition unchanged throughout | No | **Refusal and isolation halves supported for this case; kills not measured** |
| H3 | Carrying works as reported; the one device added per carried start is the memory device, also added by a generic start; the identity-bound pair was added once at the first generic start | (no kill) | **Partly**: "fewer changes" only in the sense of two devices added once; activation not testable |
| H4 | Power button obeyed in two guest sessions (7.5 s, 11.5 s); on a locked native Windows after a resume neither Windows' plain shutdown nor the power button worked | No (the failure was native, not a guest) | **Partly**, with a new open point: whether a guest at a lock screen can be shut down from outside |
| H6 | (1) once more: a destructive fresh start of a Fast Startup volume thrown away, the base's token identical, the saved session resumed natively with no trace | No | **(1) partly**, as in 5.16; (2) to (5) not measured |
| H8 | C: and D: with their labels in all 19 starts with facts; TUR's partition a volume without a letter | No | **Supported for this case** |
| H10 | Not slower; same drivers; boot files: only the three; **firmware entry: not the same as before the first session**: two Windows entries rewritten into the PC's store and TUR's entry moved from first to third | **Not as worded**: Windows' own native start does not depend on the change and started every time | **Partly; its firmware-entry clause failed.** For TUR's own start the change is boot-critical (on a real PC the next power-on starts Windows); whether that counts under H10's kill is for the lead |
| H5, H7, H9 | Not run (H7: cold starts only) | – | **Not measured** |

#### 5.18.1 Anomalies of this run

1. **Windows displaced TUR's entry in the PC's `BootOrder`** (above).
   Measured; the cause is inferred, not shown.
2. **The shutdown after the resume was refused (exit 1271, locked)** and
   **the power button was not obeyed** on the lock screen (above). The
   refusal is explained; the power button is not.
3. **Windows deleted the PC's `Boot0003` in native-1**, as in 5.16, while
   in guest-2 and native-2 it added entries without deleting any. Not
   explained.
4. **The guest's store is written once**, so from guest-2 on the guest was
   started through Windows' entries, not TUR's (above). Harmless here (all
   point at the same file); it matters for the design (5.19).
5. **The events dated 2026-12-11T05:33:57** in every end record (the start
   at 05:33:57, its Kernel-Boot 20 and 27, and its 6009 and 6005 at
   05:35:11) are dropped by `previous_end` as dated after the moment of
   reading: five of them in the records up to guest-5, four in native-5's
   and three from state-fast on, whose window of events no longer reaches
   the older ones.
   They belong to one start during Setup that sorts after every real event.
   That start lies, in Windows' own order, before Setup's restart at
   21:37:36. If its clock was exactly 8 hours ahead, it began at 21:33:57,
   between the installation's screen samples "77% complete" (Windows PE,
   21:33:21) and "Installing 0% … may restart" (the installed system's
   first start, 21:34:21). **Inference:** the installed system's first
   start read the RTC (QEMU gives UTC, `-rtc base=utc`) as local time in
   the default Pacific time zone (UTC−8) until the specialize pass set the
   time zone to UTC (`autounattend.xml.in`). 5.16's start dated 02:53:14
   fits the same offset during that run's installation (18:53:14). Not a
   clock fault of the host; it changes no verdict.
6. **The BCD store changes at every start of a round trip** because it
   mirrors the store the start ran on. This is one reason why `BCD` is
   among the three files that change on every start; it was not known in
   5.16.
7. **Trip 1's first guest start was slow again** (60.7 s), with "Getting
   devices ready" on screen at 18.6 s (above). Partly explained, by
   inference.
8. **`vmbus` was listed as boot-start in guest-2 and state-fast-anyway**,
   both generic with the full set, exactly as in 5.16; not explained; no
   native start affected.
9. **A volume shadow copy appeared** between guest-1's facts and native-1's.
   Who created it was not recorded.
10. **The download took 300 s** (121 s in 5.16). No effect on the run.

**What this run settles from 5.16.** Anomaly 7 there (57 or 59 devices):
two print queues, by time of reading. Anomaly 11 there (the BCD store
gained and lost one object): explained by the mirroring above, by
inference. In that run the guest's store had five entries and the PC's
four, so the count after a guest start was 18 and after a native start 17.
That run read the count only after guest starts and in `states`, which is
why the object seemed to be added in trip 2 and removed before `states`.
Anomaly 1 there (the shutdown after the resume): likely the same refusal
as here (above). Anomaly 8 there: see anomaly 5.

#### 5.18.2 What this run did not measure

- **A TUR entry that points at TUR's own loader**: the stand-in points at
  Windows' boot manager (confound 1 above).
- **A second control start**, and whether the displacement needs the guest
  session or would also follow some later native start: only native-0b.
- **What Windows' BCD records as its own firmware entry**, so the rule
  above stays an inference.
- **A guest at a lock screen**, closed from outside; the power button on an
  unlocked native start.
- **Screens shown for less than about 5 s** between samples.
- **Activation, BitLocker, Secure Boot enforced, another firmware**; real
  hardware, as before.
- **Kills of a running guest, keeping a protected session, undo, files
  both ways, memory return, USB, a saved guest** (`faults`, `layers`,
  `files`, `integration`, `savedstate`); `seamless`; `remoteapp` excluded
  for good.

### 5.19 Proposal for the next run: a guest store that mirrors the PC's, started through `BootNext` (not implemented)

Nothing in this section is built or run. It is written so that the
predictions can be committed before the run.

**The problem, as measured (5.18).** TUR's guest store was built from a
blank template with one entry of TUR's own. Windows, started in the guest,
found its own entry missing there and wrote one, first; started again on
the PC, it found the PC's store not matching what it last knew and wrote
there too, first; after two round trips TUR's entry was third in the PC's
`BootOrder` and the PC started Windows at power-on. In two runs this
happened in the same starts with the same numbers. It is a measured risk
for TUR's first priority (the system boots reliably); the remedy below is
a proposal, not a result.

**Hypothesis (H10-fw).** If the guest's variable store holds the PC's own
`Boot####` entries, byte for byte under the same numbers, and the PC's
`BootOrder`, and TUR starts Windows in the guest by setting `BootNext` to
Windows' own entry (which the firmware consumes at that start) instead of
by a `BootOrder` of its own, then Windows finds the same entries in the
same order in both places and writes no firmware variable in either; TUR's
entry stays first in the PC's `BootOrder`. Why it is expected (inference
from 5.18): Windows wrote only while the two stores disagreed about where
its entry was, and stopped once both held it at the same number; native-0b
shows that Windows accepted TUR's entry first in a store that held its own
entry.

**Design.**

- **Arm A (comparable with 5.18).** As run 48649937193 (install, native0,
  native0b, five trips, states, final), TUR's stand-in entry still
  `Boot00D0` "Fedora" pointing at `bootmgfw.efi`, plus:
  - **The guest's store rebuilt before every guest start**, not once: the
    blank template; every valid `Boot####` of the PC's store copied with
    its attributes and value; the PC's `BootOrder`; `BootNext` = Windows'
    entry. Windows' entry is the first in `BootOrder` whose path is
    `\EFI\Microsoft\Boot\bootmgfw.efi` on the EFI system partition and
    whose optional data carries Windows' own marker (ordinary PCs show
    `WINDOWS` and `BCDOBJECT={9dea862c-…}` there in `efibootmgr -v`; to be
    confirmed against the stand-in's raw entry before relying on it).
    With duplicates, as left by 5.18, the first in `BootOrder`.
  - **QEMU's `-no-reboot` for the guest**: once `BootNext` is consumed,
    the firmware follows `BootOrder`, whose first entry is TUR's. Here that
    is harmless, but on a real PC it is TUR's shim, which would start
    TUR's own loader inside the guest. With `-no-reboot` a restart inside
    the guest ends QEMU; TUR rebuilds the store, sets `BootNext` again and
    starts again, recorded as a restart. (Clearing the active flag of
    TUR's entry in the guest's copy was considered and not chosen for arm
    A: the two stores would then differ again.)
  - Recorded per guest start: the mirror's hash; the store after the
    session against the mirror (what Windows and the firmware wrote);
    whether `BootNext` is gone; the firmware's line on the first screen
    sample (which entry it loaded).
  - **A second control start, `native0c`**, after native0b and before
    trip 1 (one control start was confound 3).
- **Arm B (a separate run, only if arm A holds), to separate confound 1.**
  As arm A, with TUR's entry pointing at a loader path that is not Windows'
  boot manager path. What is honest here:
  - *Recommended:* `\EFI\Boot\bootx64.efi`, the fallback loader. It is
    already on the partition, so nothing is written to Windows' partition
    and the boot-partition control stays "only the three files". In these
    runs it is Windows' own copy (its hash equals `bootmgfw.efi`'s, and the
    check-list records "fallback loader is Windows' own": true), so every
    start still reaches Windows. Its path is the one TUR's shim takes over
    on real PCs. The harness checks before writing that it is Windows'
    copy, and records the arm as not run otherwise.
  - *Not recommended:* copying a file into `\EFI\tur\`. It would add a
    file to Windows' partition, which every run so far has avoided and
    measured as not happening. A copy of Windows' boot manager under
    another name would put a Microsoft binary where it is not expected,
    and whether it behaves as from its own directory is not known.
  - *Fallback:* a path that does not exist (`\EFI\tur\absent.efi`). The
    checks before the download in this run show that OVMF reports "Not
    Found" for an entry it cannot load (there, one naming a partition the
    empty disk does not have), falls through to the next and keeps the
    entry, first and unchanged (`preflight.json`, `pc-tur-entry`). But the PC would then
    start through Windows' entry, not TUR's, which changes a second thing.
  - What arm B cannot separate: confound 2 (the same number in both
    stores) is the remedy itself; a run of 5.18's design with the guest's
    own entry under another number would separate it for the explanation,
    and is listed as optional, not proposed.

**Predictions to register** (before the run; confidence stated).

| # | Prediction | Confidence and why |
|---|---|---|
| Q1 | Arm A: **TUR's entry stays first in the PC's `BootOrder`, with the same value, after every start through native-final**; no `Boot####` added, removed or changed in the PC's store by any start after native-0 | Low to medium: an inference from one rule fitted to two runs |
| Q2 | Arm A: **BCD's firmware display order unchanged across the guest sessions**: the same list of objects after every start from native-0b on. Descriptions of the firmware's own entries may change where the guest's firmware rewrites its disk entry; that is recorded, not counted against Q2 | Low: OVMF in the guest may add or remove entries of its own, which would change the order without Windows writing anything |
| Q3 | Arm A: after each guest session the guest's store differs from the mirror only by `BootNext` gone and by the firmware's changes to its own entries; Windows adds no entry there | Low to medium, as Q1 |
| Q4 | Every guest start loads Windows' entry (the firmware's line on the first sample names it) and `BootNext` is gone afterwards | High: standard UEFI behaviour, implemented by OVMF |
| Q5 | native0c changes no firmware variable | Medium: native-0b changed none |
| Q6 | H1's items as in 5.17 (ten trip starts reach the agent, no repair, only the three files, 45 drivers, 0 sectors outside) | Medium-high: 22 of 22 trip starts so far |
| Q7 | Arm B: as Q1 to Q3 | Not predicted |

**Kill statement.** The remedy, in this form, is dead if in arm A any
start after a guest session writes a firmware variable in the PC's store,
or TUR's entry is not first after any start, or a guest start loads an
entry other than Windows'. If arm A holds and arm B fails, the remedy
depends on TUR's entry pointing at Windows' own file, which TUR's real
entry never does, and it is not shown for the real case.

**What it needs (work items, not done).**

1. `dualrunlib/ovmfvars.py`: a copy of every valid global `Boot####` and
   `BootOrder` from one store into a fresh one, with attributes (today
   `current()` returns values without attributes; `variables()` has them);
   `set_boot_next(number)` (a 16-bit number; non-volatile, boot-service and
   runtime access, as the other boot variables); the rule that picks
   Windows' entry. `set_variable` already refuses a full store.
2. `tur-dualrun vars`: a mirror mode that takes the PC's store from a file
   (the harness) or from efivarfs (a real PC), and `--boot-next`.
3. On a real PC, TUR reads the PC's variables from efivarfs
   (`/sys/firmware/efi/efivars/Boot####-8be4df61-93ca-11d2-aa0d-00e098032b8c`
   and `BootOrder-…`: four bytes of attributes, then the value), as
   `efibootmgr` does. It **writes nothing to the PC's firmware**; the
   guest's store is TUR's own file. Reading may need root; the launcher's
   privileged part already runs as root (permissions on Fedora to be
   checked). Caveats for a real PC: vendor entries with hardware paths will
   not resolve in the guest (harmless unless started; `BootNext` avoids
   that); OVMF may add entries of its own for its virtual devices; whether
   it ever removes or reorders foreign entries is to be checked (the one
   observation above: it kept one it could not load). Windows' own entry
   (`HD(…)/File(…)`) resolves in the guest because the guest sees the same
   EFI system partition (GUID, start, size), as in every run. The entry
   the firmware started differs: natively TUR's (its loader chains
   Windows'), in the guest Windows'. Windows can see that difference; arm
   A shows whether it matters.
4. `ci/experiment.py`: rebuild the guest's store before every guest start
   (it is written once today, `self.guest_vars`), record the mirror and
   the store after, `BootNext` consumed, the loaded entry from the first
   screen sample; `native0c`; the arm as an input (`tur_entry_path`);
   predictions committed first. `dualrunlib/qemu.py`: `-no-reboot` for
   guests (absent today).
5. `ci/preflight.py`: write `BootNext` into a blank store and start once:
   is it gone afterwards?
6. Unit tests with stand-in stores: the mirror equals the source for
   `Boot####` and `BootOrder`, attributes kept; `BootNext` set; the
   duplicate case of 5.18 picks the first; a full store is refused.
7. The lead's pre-run review of the harness.

Cost: arm A about the length of run 48649937193 plus `native0c` (about 2
minutes): 70 to 75 minutes. Arm B another run of the same length.

**The shutdown after a resume: a harness change, and what TUR should do.**
*Harness:* when the agent's `shutdown /s /t 0` exits 1271 ("locked"),
record that answer, then ask again with the force option
(`shutdown /s /f /t 0`) and record that too; the power button and the cut
stay the last resort. The first answer stays the measurement of what an
ordinary request does. Unlocking first is not available to the agent
without the password, which the harness does not type. *TUR's real
tool:* when Windows in the guest is at its lock screen, programs may still
be open behind it with unsaved work. TUR does not force, does not press
the power button and never cuts the power on its own. It tells the person
in plain words that Windows is locked, and offers: open the guest's window
to sign in and close normally (the default), keep Windows running, or,
only as an explicit choice with a warning about unsaved work, force the
shutdown. A request coming from P@x follows the same path, since closing
with force can lose data. Why the power button was not obeyed on the lock
screen is still to be measured: one guest session closed with the power
button while locked, added to `states` or to the next trip plan.

### 5.20 The next run: what was implemented

Arm A of 5.19 only; arm B is not built. Commits on branch `exp/dualrun`:
`188dff8` (harness and tests) and `69606ee` (workflow), 11 December 2026,
then the lead's review: a restart inside a guest keeps the session's store
(below), a guest reset in the checks before the download is a finding, and
QEMU's control socket is connected as soon as it exists.
Unit-tested with stand-ins, **not run**: no QEMU, no Windows, no OVMF was
started for this. Suites: `watchdog` 24 (was 21), `heartbeat` 12, `cleanup`
8, `phases` 71 (was 52), all passing; the synthetic job was not run (it
needs root, loop devices and device-mapper). TUR's real tool still writes
nothing to a real PC's firmware: the mirror only reads the PC's variables
and writes a store file of TUR's own.

**What changed, by file.**
- `dualrunlib/ovmfvars.py`: `boot_variables` (every valid global
  `Boot####` and `BootOrder` with its attributes); `mirror` (a fresh store
  from the template with those, same numbers, values and attributes; a
  `Boot####` of the template that the source lacks is marked deleted;
  read back and compared); `set_boot_next` (16 bits, non-volatile with
  boot-service and runtime access; refuses a number with no `Boot####`) and
  `boot_next`; `windows_entry` (the rule below); `guest_mirror` (mirror,
  then `BootNext` = Windows' entry); `diff` (two stores: added, removed,
  changed, `BootNext` gone, the entries decoded when they differ);
  `parse_efivarfs` and `efivarfs_boot_variables` (four bytes of attributes,
  then the value; read only; not used by the run). `boot_entries` now adds,
  only when present, an entry's optional data (length, printable text,
  first bytes), a clear active flag, and `BootNext`.
- `tur-dualrun vars`: `--mirror-from STORE` or `--mirror-efivarfs [DIR]`,
  `--boot-next windows|HEX`, `--exclude HEX` (TUR's own entry). It refuses
  to write to the source file or under efivarfs or `/sys`.
- `dualrunlib/qemu.py`: `-no-reboot` for every guest start (never the
  stand-in PC, whose installation restarts several times; nothing else in
  the guest flow relied on a restart inside one QEMU process: the
  installation runs on the stand-in PC, and the existing "Windows started
  again instead of going down" path is the stand-in PC's). `qmp.py`,
  `ci/winvm.py`: QEMU's `SHUTDOWN` event is read after it exited
  (`exit_reason`, and the event's data verbatim in `exit_event`). The
  reason string is from QEMU 8.2.2's own source (`qapi/run-state.json`:
  `guest-reset`, "Guest reset request, and command line turns that into a
  shutdown"; `system/runstate.c` passes the reset's cause into the shutdown
  when `-no-reboot` is set). Only `guest-reset` starts a guest again; any
  other reason (`guest-panic`, `host-signal`, …) is recorded verbatim in the
  session (`qemu_exit_reason`, `qemu_exit_event`) and handled as before; a
  power cut sends no event. The control socket is now connected as soon as
  QEMU makes it, not 3 s after the start: a reset in the first seconds
  reached no client before, and read as "QEMU did not start"; now such an
  exit with `guest-reset` counts as a start that the guest reset at once.
- `ci/experiment.py`:
  - **The guest's store rebuilt before every guest start** as the mirror:
    the firmware's blank template (or a session's own, as Microsoft's keys
    for `controller`), the PC's entries and `BootOrder`, `BootNext` =
    Windows' entry, by the launcher's own `vars --mirror-from`. Recorded per
    guest start in `guest_store`: how it was built, the mirror's SHA-256,
    Windows' entry with the rule, `BootNext`, and after the session the
    store against the mirror (`after_session`: added, removed, changed,
    `boot_next_gone`, the entries decoded). The direct guest's store is also
    snapshotted as written before every direct guest start (one more
    `boot-state` file per trip), so that a rebuild is never counted as a
    change made by a start.
  - **The protected sessions** (`state-fast-anyway`, the new locked guest,
    `guest-hv-*`, `controller`) get the same mirror in their own throw-away
    file (`WORK/vm/vars-<start>.fd`, never uploaded, removed with `WORK`),
    compared with that mirror afterwards (before: a copy of the direct
    guest's store).
  - **The entry the firmware loaded**, for every start, native or guest:
    `firmware_loaded`, from the firmware's own line on the first early
    screen sample that names an entry (`watchdog.firmware_loaded`; a digit
    misread as a letter, as "BootO0D0" in guest-1 of run 48649937193, is
    read as the digit; a number that still is not four hexadecimal digits is
    "not read", never guessed).
  - **A guest that restarts itself**: under `-no-reboot` its QEMU ends with
    `SHUTDOWN` reason `guest-reset`. Recorded in `guest_restarted_itself`
    (when: before the agent, after it, or instead of obeying an end
    request; after how many seconds; QEMU's event verbatim; the entry the
    firmware had loaded; the store against the session's mirror at that
    moment; `BootNext` present or gone). **The store is kept**, as the
    session left it, with whatever the firmware wrote into it: a store lives
    for one session, restarts included (as it should in TUR's real tool).
    It is only re-armed: if `BootNext` is still there it is left as it is;
    if the firmware spent it, it is set again to Windows' entry by the same
    rule and exclusion on the store as it now is, or, if the rule finds none
    now, to the number chosen at the session's first start (recorded). The
    mirror kept for the comparison after the session stays the first
    start's. Then the same guest is started again and, if it had been asked
    to end, asked again (Windows' own record of why is read first, as for
    the installation). At
    most twice per session; a third restart is recorded, the guest is not
    started again, the trip's native start still runs, and the phase's step
    fails ("failed: … restarted itself 3 times").
  - **Phase `native0c`** after `native0b`: one more native start with TUR's
    entry first, the same checks (20 s, facts, a full shutdown, the
    snapshot, the firmware variables the start wrote, the entry it loaded)
    and the same safety net (store from before put back and verified by
    `native-0c-restored`). Not started if TUR's entry is not in place.
  - **Shutdown on a locked Windows**: wherever the agent is asked to end
    Windows (`shutdown`, the Fast Startup shutdown and hibernation), an
    answer of 1271 is kept as the measurement, the same request is sent
    once more with `/f`, and its answer and the seconds from it to QEMU's
    exit are kept (`locked_at_end`). The power button and the power cut stay
    the last resort, with their limits.
  - **`states`** keeps the answers of the shutdown after the resume
    (`shutdown_after_resume`) and ends with **one protected guest session at
    its lock screen** (`state-locked-guest`): only if the scenario left
    Windows shut down cleanly and 6 minutes of the phase are left; 20 s,
    Windows locked through the agent (`LockWorkStation`; `LogonUI` running is
    the sign), then only the ACPI power button and 120 s; if not obeyed,
    `shutdown` (1271 expected, then `/f`), the power cut last; the layer and
    its store thrown away. It fits: `states` took 10.9 of its 27 usable
    minutes in run 48649937193, this session about 2.5 to 4.5 more, and the
    forced shutdown should save the 181.7 s before that run's power cut and
    its cleaning start.
- `ci/preflight.py`: before the download, one entry (TUR's description,
  for a partition the empty disk does not have) in **no** `BootOrder` and
  `BootNext` naming it, written into a blank copy of the template (which has
  no `BootOrder`) and read back; the check fails only if that does not read
  back. Then the guest's machine, with `-no-reboot`, is started once: whether
  `BootNext` is gone, which entries the firmware tried in what order (the
  first one is the `BootNext` entry if the firmware honoured it), and
  whether QEMU ended by itself are recorded (`checks.qemu.boot_next`), never
  a failure. The other guest machines of the checks also run with
  `-no-reboot`. For every guest machine of the checks, an end with `SHUTDOWN`
  reason `guest-reset` is recorded as a finding (`finding`, with whether it
  had a TPM, and `qemu_exit_event`), not a failure; QEMU that cannot start
  or ends for any other reason still fails the checks. Each guest machine's
  record says how it differs from trip-1's guest start
  (`differs_from_trip_1`), and `fresh_store_resets` lists which reset.
- `ci/summary.py`: a column "Firmware loaded" for every start, and a table
  "The guest's store, per guest start" (one row per attempt: how built, the
  mirror's hash, `BootNext`, the entry loaded, `BootNext` gone, variables
  added, removed, changed). TUR's position in the PC's `BootOrder` after
  every start was there already. No table for Q1 to Q6 is generated: the
  lead judges them; the figures are in `results.json` (`boot_state[*]`:
  `pc_vars_changed`, `tur_entry`, the BCD's display orders; `sessions[*]`:
  `guest_store`, `firmware_loaded`, `guest_restarted_itself`) and
  `results.md`.
- Workflow: `native0c` is its own step with its guard and its artifact
  `exp-dualrun-4-native0c`; the later phases are renumbered (`trip-1` is 5,
  …, `controller` 14). Default selection: install, native0, native0b,
  native0c, trip-1 to trip-5, states, final.

**Windows' entry: what its optional data holds, and the rule used.** The
evidence of run 48649937193 does not contain it: the boot-state files keep
each variable's value only as a 16-digit hash, and the decoded entries only
the description and the device path. What can be said from it: the value of
Windows' entry (`287bcb34…`, the same for 0001, 0002 and 0003) is **not**
the bare `HD/File` option with the same description and partition that
TUR's writer produces (`535084f7…`), while TUR's "Fedora" and "(TUR guest)"
entries hash exactly as that writer's output (`b8c1b09b…`, `f880df6b…`). So
Windows' value carries something more, consistent with the `WINDOWS` and
`BCDOBJECT=` optional data seen on ordinary PCs; two guesses at that layout
did not reproduce the hash, so its content is **not known**. The firmware's
own line shows `HD(1,GPT,…,0x800,0x82000)/\EFI\Microsoft\Boot\bootmgfw.efi`
for it, so its partition node has a GPT signature. The rule therefore uses
no marker: **the first entry in `BootOrder` whose device path is exactly a
hard-drive node with a GPT signature for the EFI system partition (its
partition GUID from the launcher's session) followed by
`\EFI\Microsoft\Boot\bootmgfw.efi` (letter case ignored), excluding TUR's
own entry by its number**; with duplicates, the first in `BootOrder`. No
such entry: refused, with what was seen. From this run on, every snapshot
shows the optional data of every entry that has some.

**Deviations from 5.19, and why.**
1. No optional-data marker in the rule (above).
2. The template's own `Boot####`, if it has any, are deleted in the mirror,
   so that the guest's boot entries equal the PC's exactly (5.19 did not
   say).
3. If the mirror cannot be built (no Windows entry, the store full or
   unreadable), the guest is still started, with TUR's own entry as in runs
   1 to 3, and `built_as` says "NOT arm A", so that H1's trips keep their
   guest starts; such a start does not count for Q1 to Q4.
4. Only `SHUTDOWN` reason `guest-reset` counts as a restart; QEMU ending
   with another reason or none is recorded verbatim, not restarted. A
   restart keeps the session's store and only re-arms `BootNext` (5.19 said
   "rebuilds the store"; rebuilding could repeat a reset that the firmware
   does once per fresh store at every start, use up the two restarts and
   lose every trip). A restart after the agent's hello is started again and
   ended, but the facts are not read again.
5. `native0c`'s limit is 15, not native0b's 18 (the safety net is about 11
   minutes plus 3 of margin). The default selection's limits are 223 of
   240; all fourteen phases add up to 251, no longer inside 240, inside the
   option 315.
6. A `native0c` step stopped from outside does not make the next phase put
   the store back (native0b's does): the entry has started Windows once
   already; the trips then run with it.
7. The preflight's `BootNext` entry is in no `BootOrder`, so that the
   firmware's first line says whether `BootNext` was honoured; a firmware
   reset (`guest-reset`) of any guest machine of the checks is a finding,
   not a failure, since a restart keeps the store and is survivable.
8. The forced request after 1271 also applies to the Fast Startup shutdown
   (`shutdown /s /hybrid /f /t 0`) and hibernation (`shutdown /h /f`).
9. The guest at its lock screen is a protected session at the end of
   `states`, after the scenario's own verdicts, so that it changes neither
   them nor the disk.
10. Not built: the arm input (`tur_entry_path`, arm B), Q7, and any use of
    efivarfs by the run; the `faults` scenario's launcher-killed start (not
    in any selection) still uses the guest's store file as it finds it.

No error was found in 5.18 or 5.19; neither was changed.

**Risks in code that has never run on real Windows or OVMF, and how each
degrades.**
- **A reset the firmware does once per fresh store.** Runs 1 to 3 had no
  `-no-reboot`, so such a reset would have been invisible (guest-1's 60.7
  and 65.7 s against about 23 s for later guest starts leave room for one;
  not shown). The checks before the download can show it only if it
  happens before or without a boot loader, within about 11 s: every guest
  machine there starts on a fresh copy of the blank template, with and
  without a TPM, but none has anything to start (an empty disk). A reset
  tied to starting a loader, or done by Windows' boot manager or Windows,
  **cannot be seen before the download: trip-1's guest start is the first
  place**. With the store kept, it costs one restart per guest session
  (about 30 s), not the trip.
- **QEMU's `SHUTDOWN` event not read** (`qmp.py` `drain`, `winvm.py`
  `exit_event`): a restart would read as a guest with no agent: that guest
  start lost and H1's guest direction recorded as failed for it.
- **The rule finds no Windows entry** on the real store
  (`ovmfvars.windows_entry`): every guest start falls back to TUR's own
  entry, recorded "NOT arm A": H1's trips run, arm A is lost.
- **OVMF prints no "loading" line for a `BootNext` start**: the entry
  loaded reads "not read"; Q4 loses that figure, the rest stands.
- **`LockWorkStation` does not lock** (`states_locked_guest`): `locked` is
  false and the power-button figure is about an unlocked guest.

**Dispatch.** Stage `experiment`, `terms_read` yes, `media_url` as
default, `phases` empty (the default selection above), `budget_minutes`
240, `install_minutes` 45. Expected length: run 48649937193's 69 minutes,
plus `native0c` (about 2.5 with its upload) and the locked guest (about 3
to 4.5), less the power cut and cleaning start after the resume if the
forced shutdown works (about 4.5): **about 70 to 76 minutes**; guest
restarts, if any, add about 1 to 3 minutes each.

**Registered predictions for this run** (from 5.19, unchanged, committed
before the run; arm A only, so Q7 does not apply).

| # | Prediction | Confidence and why |
|---|---|---|
| Q1 | Arm A: **TUR's entry stays first in the PC's `BootOrder`, with the same value, after every start through native-final**; no `Boot####` added, removed or changed in the PC's store by any start after native-0 | Low to medium: an inference from one rule fitted to two runs |
| Q2 | Arm A: **BCD's firmware display order unchanged across the guest sessions**: the same list of objects after every start from native-0b on. Descriptions of the firmware's own entries may change where the guest's firmware rewrites its disk entry; that is recorded, not counted against Q2 | Low: OVMF in the guest may add or remove entries of its own, which would change the order without Windows writing anything |
| Q3 | Arm A: after each guest session the guest's store differs from the mirror only by `BootNext` gone and by the firmware's changes to its own entries; Windows adds no entry there | Low to medium, as Q1 |
| Q4 | Every guest start loads Windows' entry (the firmware's line on the first sample names it) and `BootNext` is gone afterwards | High: standard UEFI behaviour, implemented by OVMF |
| Q5 | native0c changes no firmware variable | Medium: native-0b changed none |
| Q6 | H1's items as in 5.17 (ten trip starts reach the agent, no repair, only the three files, 45 drivers, 0 sectors outside) | Medium-high: 22 of 22 trip starts so far |

**Kill statement** (from 5.19, unchanged). The remedy, in this form, is dead if in arm A any
start after a guest session writes a firmware variable in the PC's store,
or TUR's entry is not first after any start, or a guest start loads an
entry other than Windows'. If arm A holds and arm B fails, the remedy
depends on TUR's entry pointing at Windows' own file, which TUR's real
entry never does, and it is not shown for the real case.

### 5.21 Run 48674813843: arm A, the mirrored guest store (11 December 2026)

Hand-started by the owner's account at 23:41 UTC on 10 December, stage
`experiment`, the default selection of 5.20 (install, native0, native0b,
**native0c**, trip-1 to trip-5, states, final), budget 240, installation
limit 45, commit `da2f50e` (the harness of 5.20). Before it, stage `lint`
(run 48674064784) succeeded. All eleven phases ran and the job was green.
Every number is from the artifact `exp-dualrun-experiment` (`results.json`,
`results.md`, `facts/`, `boot-state/NN-*.json`,
`sessions/<start>/early-screens.jsonl`, `sessions/state-resume/timeline.jsonl`,
the screenshots, `host-monitor.jsonl`, `preflight.json`), read as untrusted
data with scripts kept outside it; the API's step times were not read.
Inference is marked. **Limits, as before:** both "machines" are QEMU/KVM
virtual machines with OVMF firmware on a CI runner (nested
virtualisation); Windows was never activated; no BitLocker; Secure Boot
off; **TUR's entry is a stand-in, "Fedora", pointing at Windows' own
`bootmgfw.efi`** (a real TUR entry points at TUR's loader); one run; prior
art exists (section "Prior art"). Whatever holds below holds in this
setting; it is not a solution shown for real PCs.

**What differed from run 48649937193.**

| Item | 48649937193 (5.18) | 48674813843 |
|---|---|---|
| Host | Intel Xeon 6975P-C, 4 processors, 15,701 MiB, kernel 7.0.0-1018-aws | **AMD EPYC 7763**, 4 processors, 15,983 MiB, kernel **7.0.0-1020-azure**; QEMU 8.2.2 and OVMF as before. QEMU runs with `-cpu host`, so **Windows itself ran on a different processor** |
| Medium | the accepted ISO, 300 s to download | the same ISO, compared in full, 511 s |
| The guest's store | written once from the blank template with one entry of TUR's | **rebuilt before every guest start as a mirror of the PC's store**, `BootNext` = Windows' entry (`0003`); guests started with `-no-reboot` |
| Phases | ten | eleven: **native0c** (a second control start) |
| Snapshots | 22 | 27 (one more per guest start: the store as TUR wrote it) |
| Recorded besides | – | the entry the firmware loaded, per start; QEMU's `SHUTDOWN` reason; each entry's optional data; `BootNext` |

The QEMU command line of the stand-in PC is the same, flag for flag, as in
run 48649937193 (compared for `state-fast`: only the paths of its sockets
and its name differ); `-no-reboot` and the mirror concern guest starts
only.

**The phases** (minutes and limits from `results.json`): install 20.6
(65), native0 3.4 (10), native0b 2.3 (18), native0c 2.2 (15), trip-1 5.4,
trip-2 6.5, trip-3 4.1, trip-4 4.2, trip-5 5.2 (15 each), states 21.9 (30),
final 3.6 (10); 79.4 minutes of phases. 5.20 estimated 70 to 76 minutes
for the job; it took about 91, through the slower host (below), the 8 and
5.6 minutes lost in `states`, and the longer download.

**Every start** ("Loaded": the entry named in the firmware's own line on
the first screen sample that names one).

| Start | Configuration | Loaded | Agent (s) | Ended by, end (s) | Present / known | Boot-start drivers | Before (`previous_end`) |
|---|---|---|---|---|---|---|---|
| install | stand-in PC, Setup | – | 1103.2 | shutdown, 27.4 | 60 / 60 | 45 | Setup's own restart |
| native-0 | stand-in PC | 0003 WBM | 91.8 | shutdown, 13.2 | 59 / 61 | 45 (baseline) | clean, asked: shut down |
| native-0b | TUR's entry first | **00D0 Fedora** | 56.9 | shutdown, 14.7 | 57 / 61 | 45 | clean, asked: shut down |
| native-0c | TUR's entry first | **00D0 Fedora** | 56.5 | shutdown, 12.2 | 57 / 61 | 45 | clean, asked: shut down |
| guest-1 | direct, generic, guest TPM, none | **0003 WBM** (8.3 s; at 3.0 s the firmware's logo) | 68.7 | shutdown, 12.3 | 56 / 63 | 45 | clean, asked: shut down |
| native-1 | stand-in PC | 00D0 Fedora | 54.6 | shutdown, 10.9 | 57 / 64 | 45 | clean, asked: shut down |
| guest-2 | direct, generic, guest TPM, 12 + memory device | 0003 WBM | 31.6 | power button, 8.0 | 64 / 72 | 46 (`vmbus`) | clean, asked: shut down |
| native-2 | stand-in PC | 00D0 Fedora | 53.1 | shutdown, 12.2 | 57 / 72 | 45 | clean, asked: power off |
| guest-3 | direct, carried, guest TPM, 12 + memory device | 0003 WBM | 31.4 | shutdown, 8.1 | 64 / 73 | 45 | clean, asked: shut down |
| native-3 | stand-in PC | 00D0 Fedora | 54.1 | shutdown, 13.7 | 57 / 73 | 45 | clean, asked: shut down |
| guest-4 | direct, carried, guest TPM, 12 + memory device | 0003 WBM | 32.4 | power button, 7.5 | 64 / 74 | 45 | clean, asked: shut down |
| native-4 | stand-in PC | 00D0 Fedora | 56.3 | shutdown, 12.7 | 57 / 74 | 45 | clean, asked: power off |
| guest-5 | direct, carried, **no TPM**, 12 + memory device | 0003 WBM | 29.5 | shutdown, 12.0 | 63 / 75 | 45 | clean, asked: shut down |
| native-5 | stand-in PC | 00D0 Fedora | 54.1 | shutdown, 12.2 | 57 / 75 | 45 | clean, asked: shut down |
| state-prepare | stand-in PC | 00D0 Fedora | 53.8 | shutdown, 6.8 | (no facts, as designed) | – | – |
| state-fast | stand-in PC | 00D0 Fedora | 53.2 | **Fast Startup shutdown never finished; power button not obeyed; power cut at 481.8** | 57 / 75 | 45 | clean, asked: shut down |
| state-fast-anyway | guest, protected, generic, mirror | 0003 WBM | 32.7 | shutdown, 8.1; thrown away | 64 / 76 | 46 (`vmbus`) | unexpected: 6008, 41 (inside the layer) |
| state-after-fast | stand-in PC | 00D0 Fedora | 56.7 | hibernation, 8.0 | 57 / 75 | 45 | unexpected: 6008, 41 (the cut of state-fast) |
| state-resume | stand-in PC, resume | 00D0 Fedora | **none** (no agent in 248.9 s) | power button not obeyed; **power cut at 90.5** | (no facts) | – | – |
| state-clean | stand-in PC, the cleaning start | 00D0 Fedora | 56.4 | shutdown, 12.2 | 57 / 75 | 45 | unexpected: 6008, 41 |
| native-final | stand-in PC | 00D0 Fedora | 54.6 | shutdown, 12.2 | 57 / 75 (59 at 197 s) | 45, as baseline | clean, asked: shut down |

In all 19 starts with facts: licence status 5, grace 0; the same machine
GUID; `ACPI\QEMU0002` the only device with a problem; C: "Windows", D:
"Data", partition 6 "Unknown" without a letter; boot type 0x0. All 19
`previous_end` verdicts (every start with an end record) were checked
against the raw end records: as Windows' records show, no "other". Every QEMU of a guest
start ended with `SHUTDOWN` reason `guest-shutdown`; **no guest restarted
itself**.

**The five round trips.** Guest to agent 68.7, 31.6, 31.4, 32.4, 29.5 s;
native 54.6, 53.1, 54.1, 56.3, 54.1 s. In each: the direct session
started, 0 sectors and 0 writes outside Windows' partitions
(device-mapper's statistics), the guest's copy of the partition table
unchanged, TUR's partition unchanged, Windows' disk check in the guest not
dirty and its scan without errors, the check-list "may start" without a
note, the 45 boot-start drivers in the native start. No repair: no screen
sample (270 in the run) matched a repair or recovery screen, and Windows'
records show one start per start. guest-1 read "Getting devices ready" at
19.1 s again. **With the runs before: sixteen round trips, 32 trip starts,
all reaching the agent.** Final: native-final followed the cleaning
start's clean shutdown; C: not dirty, scan no errors, `chkdsk /scan` exit
0, "found no problems"; 20 documents; drivers as before any guest session;
TUR's partition unchanged; 146 files on the EFI system partition in all
snapshots, after every start that reached the disk only `BCD`, `BCD.LOG`,
`BOOTSTAT.DAT` changed.

**TUR's entry and the stores.** In all 20 snapshots of the PC's store from
TUR's write on, TUR's entry `Boot00D0` was first of four with the value
written; the PC's store showed no change from any start after native-0
(`pc_vars_changed` empty for all 19 starts from native-0b to
native-final, guest starts included). Every native start from native-0b on was
started by the firmware through `Boot00D0` "Fedora"; every guest start
through `Boot0003`, Windows' own entry, the one `BootNext` named; `BootNext`
was gone after each. The guest's store was rebuilt from the same mirror
before all six guest starts (the same SHA-256, `af3f9550…`, since the PC's
store never changed).

| Guest start | What the session's store held afterwards, against its mirror | Who wrote it |
|---|---|---|
| guest-1, guest-2, state-fast-anyway (generic identity) | `BootNext` gone; `Boot0002` (the PC's disk entry, "…PCNVME0001 1") removed; `Boot0001` ("…TURGUEST0001 1", the guest's disk) added; `BootOrder` 00D0, 0003, 0000, 0001 (was 00D0, 0003, 0002, 0000); `ConIn`, `ConOut`, `ErrOut`, `Key0000`, `Key0001`, `Lang`, `PlatformLang`, `Timeout` added | **the firmware**: both disk entries carry the 16 bytes of optional data that begin `4eac0881 119f594d 850e…`, which is how edk2 marks a boot option it created itself (the GUID `8108ac4e-9f11-4d59-850e-e21a522c59b2`, from memory of edk2's source, not checked here); OVMF replaces its own option for a disk that is no longer there. The other eight are OVMF's own settings, which a store built from the blank template lacks |
| guest-3, guest-4, guest-5 (carried identity: the same disk serial) | `BootNext` gone; the same eight firmware settings added; **no boot variable changed** | the firmware |

Windows' entry (`0003`) and TUR's (`00D0`) were unchanged in every
session; **Windows added no entry**. Windows' entry carries 136 bytes of
optional data: `WINDOWS`, then binary fields (`01000000 88000000
78000000`), then `BCDOBJECT={9dea862c-5cdd-4e70-acc1-f32b344d4795}`, the
identifier of Windows' boot manager in the BCD store; TUR's stand-in
carries none. This confirms what 5.20 could only infer from hashes.

Because TUR's entry is first in the mirrored `BootOrder`, the guest's
firmware would have started TUR's entry after any restart inside the
guest once `BootNext` was spent; `-no-reboot` was there for that, and no
restart happened. **5.20's worry about a firmware reset on a fresh store
did not materialise**: in the checks before the download, the five guest
machines (with and without a TPM, both identities, AHCI) ran about 11 s
each on a fresh store without a reset, and the `BootNext` check showed the
firmware trying the `BootNext` entry first, then deleting `BootNext`
(`preflight.json`, `boot_next`); and in the run itself none of the six
guest starts ended with `guest-reset`. Trip 1's slow guest start (68.7 s;
60.7 and 65.7 s before) is therefore **not a hidden firmware reset**, at
least under `-no-reboot`.

**BCD's firmware display order** still mirrors the store each start ran on
(5.18). With the generic identity it changed: after guest-1 and guest-2 it
held a new object for the guest's disk entry, after UiApp, as the guest's
`BootOrder` has it; after native-1 and native-2 a new object again for the
PC's disk entry (four different object identifiers in four starts). From
guest-3 on (carried identity), the list of objects and its order stayed
the same through native-final, and Windows wrote nothing either way.

**Starts are slower: the host explains it.** Against run 48649937193:
installation to agent 1103.2 against 891.9 s (+24 %), native-0 91.8
against 71.7 (+28 %), native trip starts 54.4 against 45.6 on average
(+19 %), guest starts 2 to 5 31.2 against 22.5 (+39 %), guest-1 68.7
against 60.7 (+13 %). By Windows' own records the differences are smaller
(native-0 103.1 against 102.0 s, native-2 54.8 against 50.2, guest-2 34.3
against 27.6). The installation is the clean comparison: nothing of arm A
touches it (no mirror, no `-no-reboot`, no TUR entry), and it is as much
slower as the rest. The host changed from an Intel Xeon 6975P-C to an AMD
EPYC 7763, an older processor generation, and Windows runs on it directly
(`-cpu host`); run 48592965021, on an AMD EPYC 9V45, was faster than both
(natives 33.5 to 43.9 s). Steal was 0 in both runs and the median load
the same (2.0); processor pressure was higher (median 0.73 % against 0.27
%, at most 21.2 % against 7.1 %). Whether `-no-reboot` or the rebuilt store
add anything to the guests' larger difference is not separable here; the
starts that used TUR's entry in run 48649937193 (native-0b, native-1) were
as fast as those that used Windows' (45.2 and 46.8 s), so the entry in use
does not explain it.

**Windows' boot records** (ms; main path in brackets): native-0 103,133
(32,895); native-0b 58,175; native-0c 55,828; guest-1 71,498 (30,698);
guest-2 34,297 (11,797); native-2 54,775 (19,975); guest-3 34,316; guest-4
22,015; guest-5 31,679; native-5 55,118 (21,118); native-final 74,486
(21,486). Not slower after the trips; guests' main paths shorter than
natives' except native-4's 8,347.

**The new anomaly: `states` with TUR's stand-in entry first.**

What happened, step by step (QEMU's start times from the agent's hello and
the timeline):

1. **state-prepare** (through `00D0`): hibernation on, full file
   2,560,954,368 bytes, Fast Startup on; full shutdown in 6.8 s; clean.
2. **state-fast** (through `00D0`): agent at 53.2 s; Windows wrote its boot
   record at 00:49:33; `shutdown /s /hybrid /t 0` at 00:49:10 answered exit
   0, and Windows logged the request (User32 1074, `shutdown.exe`, "power
   off", 00:49:09.9). Then: the agent no longer answered at the probe 30 s
   later; the one screenshot of the hang, at the end, shows **the wallpaper without icons or taskbar** (the user's session
   ended, no "shutting down" text); **QEMU kept using about half a
   processor without a break** for the 7 minutes (0.52 to 1.15 processors
   in the host's samples; not idle); the ACPI power button at 421.3 s was
   not obeyed; the power was cut at 481.8 s. Windows' log, read in the
   next start, holds nothing after the 1074: no Kernel-Power 109 or 42, no
   6006 (events not yet written are lost at a power cut, so their absence
   is weak evidence). **On the disk afterwards: `hiberfil.sys` with a
   zeroed header and its old size, the resume element not set**, the
   journals of C: and D: not clean (restart pages version 2.0). Windows had
   not completed a Fast Startup image. The check-list therefore said "may
   start" with two notes (unclean volumes): correct by its rules, and
   **its Fast Startup refusal was not exercised in this run**.
3. **state-fast-anyway** (protected guest, the mirror): Windows started
   afresh, recorded 41 and 6008 inside the layer; thrown away, the base's
   token identical, 0 sectors outside. Not a Fast Startup volume this time.
4. **state-after-fast** (through `00D0`): an ordinary start (boot type
   0x0), Kernel-Boot 20 "the last shutdown's success status was false",
   41 and 6008. `shutdown /h` completed in 8.0 s (QEMU `guest-shutdown`):
   `HIBR`, 6,402,387,968 bytes, resume element set; **the check-list
   refused it, 010 and 011**.
5. **state-resume** (through `00D0`): QEMU started at about 01:00:52. The
   firmware's lines "loading/starting Boot00D0 Fedora" and its logo with
   a spinner; **from 14.0 s on the screen's hash never changed** until the
   power button. QEMU used 22.2 processor-seconds in the first 67 s, then
   about none (0.000 to 0.006 processors) for three minutes, with 3.1 GiB
   resident. **But Windows did resume:** its log, read in state-clean,
   holds Kernel-Power 42 (01:00:42, the hibernation), 107 and **Kernel-Boot
   27 "The boot type was 0x2" at 01:01:26**, 34 s after QEMU's start; the
   hibernation file now begins `WAKE` and the resume element is cleared,
   which is what the boot manager and Windows' resume loader leave after a
   resume. No agent answer in 248.9 s. The ACPI power button then **woke
   QEMU** (about one processor, resident memory 3.1 to 6.2 GiB within a
   minute), was not obeyed within 90 s, and the screenshot at the power cut
   (01:06:31) shows **Windows' lock screen with the clock at 1:02**.
6. **state-clean**, the cleaning start: normal (56.4 s), 41 and 6008 for
   the cut, full shutdown; native-final clean.

**What that means for the lead's reading.** (a) The Fast Startup shutdown
hung after the session ended and before a hibernation image was complete,
with QEMU busy, not idle. (b) "The resume never reached the agent" is
right; "the resume failed" would be wrong: Windows recorded the resume,
the boot manager started from `00D0` had handed over to it, and the
lock screen was there behind a display that was never repainted. The
stopped clock (1:02 at about 01:06) and the near-zero processor use until
the power button **are consistent with** a resumed Windows waiting for
interrupts (timer or device) that did not arrive until the power button's
interrupt; that is an inference, not shown. (c) The comparison "Windows'
entry first: both worked twice; TUR's stand-in first: both failed once" is
**confounded with the host**: both successes (runs 48619184277 and
48649937193) were on the Intel host, the failure on the AMD host, and
`states` had never run on an AMD host (run 48592965021 had none).

**The candidates, weighed** (judgement on one occurrence; not measured):

| Candidate | For | Against | Rank |
|---|---|---|---|
| **The host**: AMD EPYC 7763 under Azure's kernel, nested; Windows runs on that processor | Everything in `states` was the same as in run 48649937193 except the entry and the host (identical QEMU command line); both failures are in power-state transitions, which depend on the processor and its virtualisation; the resume's signature (Windows resumed, then near-idle with a stopped clock until an interrupt) looks like interrupt or timer delivery, not like a boot loader | No direct evidence; no other run on an AMD host had `states` | **First, medium** |
| **TUR's stand-in entry first** (Windows' boot manager started from an entry without Windows' optional data) | The exact correlation over three runs (two successes through `0003`, one failure through `00D0`) | The boot manager started through `00D0` **did** resume Windows (0x2 recorded); `shutdown /h` from a start through `00D0` completed; the ten full shutdowns of starts through `00D0` in this run (native-0b to native-final) completed; the hybrid shutdown hung inside the running Windows, after the boot manager's part, and no mechanism is known by which the entry used at start-up would act there | **Second, low to medium** |
| **Chance** (a flaky nested hibernation path) | One occurrence of each failure | Two different failures in one scenario make a common cause more likely than two independent flukes | Third, low |
| **Windows wrote a firmware variable at the hybrid shutdown and that hung in OVMF** | Would explain a hang during shutdown | No global variable in the PC's store changed in any start, `BootNext` never appeared; but the harness reads only the global variables, and a write that hung would never land, so this is not excluded | Fourth, low |
| `-no-reboot`, the rebuilt guest store | – | Neither touches a native start: the PC's command line and store were unchanged | Excluded |

**Correction (23 December 2026, after run 48697718409, section 5.24).** The
table above stays as it was written. Three things in it, and in step 5
before it, now read differently:

- **`WAKE` alone does not prove a resume.** Run 48697718409 left `WAKE` with
  the resume element still set, no boot type 0x2 and no sign of Windows
  running. That Windows resumed in *this* run rests on the logged 0x2, the
  cleared element and the lock screen, and still stands.
- **The ranking.** A resume also failed on an Intel host, with TUR's entry
  first, so an AMD host is not needed for a failed resume. For the resume,
  the host no longer ranks above the entry; the two are not ordered. For the
  Fast Startup shutdown the host stays first: with the same entry it hung
  on the AMD host and completed on the Intel one, once each. The two
  stalls also looked different (almost no processor use here, one processor
  at about 99 % there), so one cause for both is not to be assumed.
- **"Windows wrote no firmware variable"** was measured for global variables
  only. The firmware's own counter (`MTC`) has since been seen to change in
  every native start.

**Second correction (23 December 2026, after run 51222898415, section 5.26).**
"Two successes through `0003`, one failure through `00D0`" is no longer the
whole record: a resume through `00D0` has now worked on an Intel host. The two
causes are still not ordered for the resume. The Fast Startup shutdown has now
worked through `00D0` on two Intel models; its only failure is still this run's.

**Not available from the evidence:** `BOOTSTAT.DAT`'s content (only its
hash is kept), any non-global firmware variable, the processor state during
either hang, a screenshot during the hybrid hang other than the last one.

**Each prediction of 5.20 against the outcome.**

| # | Prediction (confidence) | Outcome | Evidence |
|---|---|---|---|
| Q1 | TUR's entry stays first, same value, after every start through native-final; no `Boot####` added, removed or changed in the PC's store after native-0 (low to medium) | **held** | `boot-state/04` to `27`: `tur_entry` first of 4, `same_value`; `pc_vars_changed` empty for every start |
| Q2 | BCD's firmware display order unchanged across the guest sessions: the same list of objects from native-0b on; descriptions of the firmware's own entries may change (low) | **did not hold as worded**: objects were added and removed and the order changed after guest-1, native-1, guest-2 and native-2, because the guest's firmware replaced the disk entry (generic identity); held from guest-3 on. Windows wrote nothing either way | `boot-state/07`, `08`, `10`, `11` against `05`; `13` to `27` |
| Q3 | The guest's store differs from the mirror only by `BootNext` gone and by the firmware's changes to its own entries; Windows adds no entry (low to medium) | **held in substance**: every difference is the firmware's (its own disk entries, marked as such, and eight settings that are not entries, which the wording did not name); Windows added nothing | `results.json`, `sessions[*].guest_store.after_session` |
| Q4 | Every guest start loads Windows' entry and `BootNext` is gone afterwards (high) | **held**: six of six through `0003`; `BootNext` gone six times (guest-1's line read at 8.3 s) | `sessions[*].firmware_loaded`, `guest_store` |
| Q5 | native0c changes no firmware variable (medium) | **held** | `boot-state/05-native-0c.json`; `scenarios.native0c` |
| Q6 | H1's items: ten trip starts reach the agent, no repair, only the three files, 45 drivers, 0 sectors outside (medium-high) | **held** | Round trips above; `facts/*-end-record.json`; `sessions/*/early-screens.jsonl` |

**The kill statement of 5.19, applied literally.** No start after a guest
session wrote a firmware variable in the PC's store; TUR's entry was first
after every start; every guest start loaded Windows' entry. **The remedy
is not dead: it held for five round trips, in this setting.** Its second
clause (arm B) is untested, so it is still **not shown for a TUR entry
that points at TUR's own loader**. And there is **a new open point** that
the kill statement did not foresee: with TUR's stand-in first, Windows'
Fast Startup shutdown and its resume from hibernation failed once,
confounded with a new host. Until that is separated, the remedy cannot be
recommended, because every native start under it goes through TUR's entry.

**Hypotheses, from this run** (virtual machines standing in for both
machines).

| | This run | Kill met? | Reading |
|---|---|---|---|
| H1 | Five more round trips, 10 of 10 trip starts, no repair, only the three files, 45 drivers, clean at the end | No | **Supported for this case** (16 round trips over four runs) |
| H2 | Hibernation refused (010, 011); the Fast Startup refusal **not exercised** (no image was written); no false refusal; 0 sectors outside in five direct sessions and one protected | No | Refusal half supported for hibernation, Fast Startup this time untested; isolation supported; kills not measured |
| H3 | As before: one dynamic-memory instance per guest start; the identity-bound pair once at guest-1 | – | Partly, unchanged |
| H4 | Power button obeyed in two guest sessions (8.0, 7.5 s); not obeyed twice on the stand-in PC, each time in a state that had already gone wrong; the locked guest not run | No | Partly |
| H6 | (1) one more protected session thrown away, token identical; this time not a Fast Startup volume | No | (1) partly, unchanged |
| H8 | Letters and labels in all 19 starts with facts | No | Supported for this case |
| H10 | Under arm A the firmware-entry clause held for five trips; not slower by Windows' records; same drivers; three files | No | **Partly**: the clause that failed in 5.18 held with the remedy; the `states` failures are an open point for "Windows alone is untouched" if they turn out to come from the entry |
| H5, H7, H9 | Not run | – | Not measured |

#### 5.21.1 Anomalies of this run

1. **The Fast Startup shutdown never finished**, and **the resumed Windows
   stalled** (above). Cause not known; host and entry confounded.
2. **The BCD store's objects churned with the generic identity**: a new
   object for a disk entry at each of four starts. Harmless here (Windows
   wrote nothing); it is why Q2 failed.
3. **guest-1's first sample showed the firmware's logo**, not its line,
   at 3.0 s; the line came at 8.3 s. The first guest start on a fresh
   mirror; later guest starts showed the line at 3.0 s. Not explained;
   the store was equally fresh for every guest start.
4. **Events dated 2026-12-11T08:02:06** in every end record, dropped as
   after the moment of reading: the same 8-hour clock offset during
   Setup's first start as in 5.18 (anomaly 5 there), by inference.
5. **The locked guest was not run**: 5.1 of the 6 minutes it needs were
   left of `states`. The forced shutdown after exit 1271 could not show
   either: no start in this run reached a locked agent.

#### 5.21.2 What this run did not measure

- **Arm B** (TUR's entry pointing at a loader path that is not Windows'
  own): not built.
- **A guest at its lock screen** closed from outside; **the forced
  shutdown after 1271**.
- **The Fast Startup refusal** on a real Fast Startup image (none was
  written).
- **`states` with TUR's stand-in first on the Intel host, or with
  Windows' entry first on the AMD host**: the one comparison that would
  separate the two causes.
- **What the processors did during either hang** (QEMU's per-processor
  state was not kept).
- Activation, BitLocker, Secure Boot enforced, another firmware, real
  hardware; `faults`, `layers`, `files`, `integration`, `savedstate`,
  `seamless`.

### 5.22 Proposal for the next run: separate the `states` anomaly; arm B only after that (not implemented)

**Question.** Does Windows' Fast Startup shutdown and resume fail because
the stand-in PC starts through TUR's stand-in entry, or because of the
host (or by chance)? The host cannot be chosen: GitHub's hosted runners
were Intel in two runs and AMD in two. So the comparison has to be made
**inside one run, on whatever host it gets**, with the host recorded.

**Design (the cheapest run that separates them).** Selection `install,
native0, native0b, states-a, states-b, final`, no trips:

- `native0b` writes TUR's stand-in first, as now.
- `states-a`: the scenario `states` as now, **TUR's entry first** (every
  native start through `00D0`).
- Between them, the stand-in PC's `BootOrder` changed to **Windows' entry
  first, TUR's second** (by the launcher's own writer, read back, with
  `native0b`'s safety net), and one ordinary native start.
- `states-b`: the same scenario, **Windows' entry first** (every native
  start through `0003`).
- The order a, b is kept fixed so that a failure in `states-a` cannot be
  caused by an earlier failure in `states-b`; each scenario ends with its
  cleaning start, so `states-b` starts from a clean shutdown.
- Added recording, all cheap: a screenshot every 30 s during any end wait
  and any wait for the agent that runs past 60 s; QEMU's processor time
  per thread (each virtual processor) in the host's samples; after a
  stall, one key press and a screenshot 10 s later before the power
  button; `BOOTSTAT.DAT` kept whole (64 KiB) in the boot-state snapshots
  of `states`; the locked guest moved into its own phase so that it runs
  whatever `states` leaves.

**Reading the result.**

| `states-a` (TUR first) | `states-b` (Windows first) | Reading |
|---|---|---|
| fails | works | the entry (on this host); then a third arm: TUR's stand-in carrying a copy of Windows' optional data, to see whether the optional data is what matters |
| fails | fails | the host (or something common to both), not the entry |
| works | works | neither shown; on an AMD host, chance becomes likely; on an Intel host, the AMD question stays open |
| works | fails | not expected; order or chance |

**Registered predictions to commit before it** (one host, unknown in
advance): R1, `states-b` completes (Fast Startup image written and
refused, resume to the agent), medium, two of two on Intel; R2,
`states-a`: **not predicted**; R3, no firmware variable written in any
start, high; R4, the check-list refuses the Fast Startup image and the
hibernation in whichever scenario writes them, high.

**Length.** Installation and checks about 30 minutes on the slower host,
`native0` and `native0b` 6, each `states` 11 when it works and about 25
when it hangs as here, the swap 3, `final` 4: **about 65 to 95 minutes.**

**Arm B, only if this is understood.** If the entry is cleared, arm B as
in 5.19 (TUR's entry pointing at `\EFI\Boot\bootx64.efi`, Windows' copy
of the fallback loader, nothing added to Windows' partition), with arm A's
trips and the registered Q1 to Q6. If the entry is the cause, arm B is
premature: the question becomes whether a real TUR loader, which hands
over to Windows' boot manager itself, shows the same failure, and that
needs a loader that is not Windows' file. If the host is the cause, arm B
can run, with `states` kept out of its conclusions and the host recorded.

**What a real TUR should take from this now.** On a real PC TUR's entry is
first and its loader hands over to Windows' boot manager, so Windows'
Fast Startup and hibernation would always follow a start through TUR's
entry (by a loader, not by the firmware directly, as here). If 5.22 shows
that the entry matters, that may be a risk for TUR's design as a whole,
not only for the guest route, and it would need its own measurement with a
real loader. Nothing here changes the check-list's refusal of a Fast
Startup or hibernated volume.

### 5.23 The separating run: what was implemented, predictions

Built from 5.22 on branch `exp/dualrun` (11 December 2026), unit-tested
with stand-ins, **not run**: no QEMU, no OVMF, no Windows was started for
it. Suites: `watchdog` 24, `heartbeat` 12, `cleanup` 8, `phases` 76, all
passing (`phases` was 71; ci/lint.sh runs all four, so the lint stage
drives the new phases end to end with stand-ins; `synthetic.py` has no
phase in it). Arm A's default selection is unchanged.

**What changed, by file.**
- `ci/experiment.py`: four phases, selectable by name and not in the
  default selection: **`states-a`** (the scenario `states`, unchanged code,
  every start's name ending `-a`, with TUR's stand-in entry first as
  `native0b` left it), **`swap`**, **`states-b`** (the same code, names
  ending `-b`, after the swap) and **`locked-guest`** (the guest at its
  lock screen of 5.20, as its own phase, as 5.22 proposed). `swap`: refused,
  and recorded, unless TUR's entry is in place and Windows is shut down
  cleanly (the check-list's "may start", the hibernation file not a saved
  session, and `states-a`'s own verdict); if not clean, a cleaning start
  (`native-swap-clean`, the same as `states`' own) runs first and the disk
  is looked at again; still not clean: no swap, and `states-b` is not run.
  Otherwise Windows' entry (the rule of 5.20) first, TUR's second, the rest
  as before, written by `write_boot_order` (the new order must hold exactly
  the old entries; checked in memory, replaced atomically, read back,
  every other variable as before; put back if not), a snapshot, and one
  native start (`native-swap`: 20 s, facts, a full shutdown, the snapshot)
  with `native0b`'s safety net (if it does not reach the agent: the power
  button, the cut, the store from before the swap put back and checked,
  `native-swap-restored`; `states-b` is then not run, since it would repeat
  `states-a`). `states-b` runs only after a swap that reached the agent.
- Instruments, in the phases `states-a`, `swap`, `states-b`,
  `locked-guest` only: a screenshot every 30 s while an end request, a
  hibernation or a resume is waited for, and while any wait for the agent
  runs past 60 s (`sessions/<start>/wait-screens.jsonl`: time, pixel hash,
  text, QEMU's processor seconds; the picture kept only when it differs
  from the last one kept); before the power button for a start that seems
  stalled, **one key press, 10 s, a screenshot, and whether the agent then
  answers** (`stall_pokes`); `BOOTSTAT.DAT` per snapshot (below). In every
  phase: every firmware variable of both stores by name and vendor GUID in
  each snapshot (`pc_vars_names`, and `*_all_changed` when a variable that
  is not a global one changed), so that a vendor's or Windows' own variable
  would show.
- In `states-a` and `states-b` only: an end request and the resume are
  given up after **180 s** with the evidence taken (in `states` 420 and
  240 s, unchanged): the hang is now a known outcome, and both passes must
  fit.
- `ci/heartbeat.py`: per sample, QEMU's processor seconds in total and per
  virtual-processor thread (`qemu_vcpu_s`, `qemu_vcpu_share` since the last
  sample, `qemu_other_threads_s`); the host in one line (processor, kernel,
  `hypervisor`, `svm`/`vmx` and the timer flags) at the head of every
  heartbeat and in the first monitor sample of each phase.
- `dualrunlib/qemu.py`: `-name <name>,debug-threads=on` for every QEMU, so
  that its threads carry names ("CPU 0/KVM", ...); nothing the guest sees
  changes. `tur-dualrun esp-backup --keep PATH` copies that one file even
  with `--manifest-only`.
- `ci/summary.py`: a section "The host" near the top of `results.md`
  (processor, vendor, processors, memory, kernel, virtualisation flags,
  steal: most and mean of the monitor's samples), a table "`states`, per
  pass" (the entry first in the PC's `BootOrder`; how the Fast Startup
  shutdown ended; what was left on disk; both refusals; the resume to the
  agent; 1271; forced off; ends clean), and the largest single-vCPU share.
- `ci/preflight.py`: disk space for the two passes. Workflow: four steps,
  each with its guard and artifact (`exp-dualrun-11-states-a`,
  `-12-swap`, `-13-states-b`, `-14-locked-guest`), `final` and the three
  after it renumbered 15 to 18.

**Deviations from 5.22, and why.**
1. **`BOOTSTAT.DAT` is not kept, in any form**: the artifact guard deletes
   every `.dat` file, and nothing of Windows' disk is uploaded in any
   encoding. Per snapshot the harness writes a JSON file of its own with
   the file's size, its SHA-256, where its non-zero runs are and how long
   (offsets and lengths, no content) and the byte ranges changed since the
   previous snapshot. (The first implementation kept the non-zero runs as
   hexadecimal; the lead removed that before the run.)
2. **The key press can change how a start ends**: if the agent answers
   after it, the start is ended as asked (`shutdown`, then 1271 and `/f` if
   locked) instead of by the power button. That is how the forced shutdown
   after 1271 can be measured at all (5.21 had no resume reaching the
   agent). The judgement below uses what happened **before** the key
   press.
3. Waits of 180 s in `states-a`/`states-b` (5.22 kept 420/240).
4. `locked-guest` is in the selection (5.22 named it; the lead's list did
   not); it costs about 4 to 5 minutes and fits.
5. `debug-threads=on` on every QEMU start, not only the passes'.
6. A `swap` step stopped from outside does not put the order back; `states-b`
   then does not run, and `final` runs on whatever order is in the store.

**Dispatch.** Stage `experiment`, `terms_read` yes, `media_url` as default,
`phases` **`install,native0,native0b,states-a,swap,states-b,locked-guest,final`**,
`budget_minutes` 240, `install_minutes` 45. Step limits: 65 + 10 + 18 + 30
+ 15 + 30 + 12 + 10 = **190** of the budget 240; with the steps before the
phases (15 + 6 + 20 + 10) 241 of the job's 270. Expected length, from the
times of run 48674813843 (the slower host): checks and download about 12
minutes, installation 21, `native0` 3.4, `native0b` 2.3, each pass about
10 to 12 when nothing hangs, `swap` 2.5, `locked-guest` 4 to 5, `final`
3.6, guards and uploads about 3: **about 72 minutes if nothing hangs**;
each pass about 10 more if both of its waits hang (a hung Fast Startup
shutdown now ends at about 255 s, a stalled resume at about 280 s, then the
cleaning start), so **about 92 if everything hangs**, and about 100 with
`swap`'s safety net too.

**Registered predictions for this run** (written 11 December 2026, before
it; one host, not known in advance and recorded in `results.md`). "Fails"
below means, per component: **the Fast Startup shutdown** does not end by
itself within 180 s of the request, or **the resume** does not reach the
agent within 180 s of QEMU's start, **before any key press**. "Completes"
means both end by themselves within those times.

| # | Prediction | Confidence and why |
|---|---|---|
| S1 (5.22 R1) | `states-b` completes: a Fast Startup image is written and refused, the hibernation is written and refused, the resume reaches the agent | Medium: two of two on the Intel host with Windows' entry first; never run on an AMD host |
| S2 (5.22 R2) | `states-a` | **Not predicted** |
| S3 (5.22 R3) | No start writes a firmware variable of the stand-in PC's store, of any vendor GUID, in either pass (the harness's own two writes, TUR's entry and the swap, aside) | High: none in the 19 starts from native-0b to native-final of run 48674813843 (its two `states` failures included), and none after native-2 in run 48649937193; the harness read only global variables then |
| S4 (5.22 R4) | The check-list refuses every Fast Startup image and every hibernation that either pass writes (010 and 011) | High: every one so far |
| S5 | `native-swap` reaches the agent through `0003` (the firmware's line) and writes no firmware variable | High: native-0 and the starts through Windows' entry in 5.18 |
| S6 | The guest at its lock screen: whether it obeys the power button | Not predicted (never measured) |
| S7 | If a resume reaches the agent on a locked Windows, `shutdown /s /t 0` answers 1271 and `/s /f /t 0` ends it within 60 s | Medium: 1271 seen once (5.18); `/f` never tried |

**What each result will be taken to mean** (decided before the run, per
component and for both together; one pass per cell, **n = 1**):

| `states-a` (TUR first) | `states-b` (Windows first) | On an AMD host | On an Intel host |
|---|---|---|---|
| fails | completes | **"the entry order matters" on this host**, as one observation; repeat before any design change, then the third arm of 5.22 (TUR's stand-in with Windows' optional data) | the same reading; and the AMD host is then not needed to explain run 48674813843 |
| fails | fails | **"the host (or something common to both passes)"**, not the entry | something common to both passes, on a host where `states` had worked twice: a harness change would be suspect first (the 180 s waits, the instruments) |
| completes | completes | the failure of 5.21 **not reproduced**: chance, or an unrecorded difference of that run; the entry not implicated | nothing new; the AMD question stays open |
| completes | fails | not expected: an effect of order (b runs second, after a swap) or chance; nothing is concluded about the entry | the same |

If the two components disagree within a pass (for example the Fast Startup
shutdown fails and the resume completes), each component is read by the
table separately, and the pass as a whole is reported as mixed: then
nothing is concluded about the cause beyond that component. **One run on
one host cannot establish the other host's behaviour**: an AMD result says
nothing about Intel and the reverse, and a single failure or success per
cell can be chance. "The entry order matters" will be claimed only in the
first row; "the host" only in the second row on an AMD host; every other
cell is reported as not separating. What a key press, if one was needed,
changed is reported beside it and is not part of the judgement.

**Risks in code that has never run.**
- `-name …,debug-threads=on` (`dualrunlib/qemu.py`): if this QEMU did not
  name its threads, the per-vCPU times are missing; the total stays.
  Every QEMU start of the run depends on QEMU accepting the option
  (documented since QEMU 2.0); the checks before the download start QEMU
  with it and would fail there, before the download, if it did not.
- The key press (`stall_poke`): if a key wakes a stalled Windows that the
  power button would also have woken, the stall's end differs from 5.21;
  the record says which. A key sent to a Windows in the middle of a Fast
  Startup shutdown is harmless by design, but untested.
- `BOOTSTAT.DAT` through `esp-backup --keep`: if the file is named
  differently on the partition the JSON is simply missing.
- The swap's start through Windows' entry is the ordinary case of 5.18;
  the safety net is tested with stand-ins only.

### 5.24 Run 48697718409: the separating run, half of it (11 December 2026)

Dispatched by hand, stage `experiment`, the selection of 5.23, commit
`0d6aac3`; harness 02:32:43Z to 03:12:27Z, job from about 02:23Z. Read on
23 December 2026 from the artifact `exp-dualrun-experiment`, as untrusted
data, with scripts kept outside it. Inference is marked. The limits of 5.21
apply unchanged: two QEMU/KVM configurations on a CI runner, a stand-in
entry that points at Windows' own `bootmgfw.efi`, one installation.

**In short.** On an Intel host, with TUR's stand-in entry first, the Fast
Startup shutdown and the start after it worked, and the resume from
hibernation stalled. Then the check-list wrongly refused a cleanly shut
down Windows, so the order was not swapped, `states-b` did not run, and
**the run does not separate the entry from the host**. The job was green
all the same.

**The host.** Intel Xeon 6975P-C, 4 processors, 15,701 MiB, kernel
7.0.0-1018-aws, QEMU 8.2.2; steal 0.0 % in 84 samples; at least 8.25 GiB of
memory available; no kernel line naming a cause. The same processor model
as run 48649937193, where `states` had worked with Windows' entry first.

**The phases** (minutes): install 16.8, native0 3.3, native0b 1.9, states-a
12.2, swap 1.7 (refused), states-b not run, locked-guest 0.0 (not run),
final 3.6.

**`states-a`, step by step.** Every native start went through `00D0`; times
are UTC, from the agent's first answer or the timeline.

| Start | QEMU started | Agent (s) | Ended by, end (s) | What was found |
|---|---|---|---|---|
| state-prepare-a | 02:54:50 | 45.9 | shutdown, 12.0 | accepted by the check-list |
| state-fast-a | 02:55:52 | 45.2 | **Fast Startup shutdown, 12.3** | a saved session on the disk; refused, 010 and 011 |
| state-fast-anyway-a (protected guest, through `0003`) | 02:57:23 | 27.0 | shutdown, 12.2; thrown away | 0 sectors outside Windows' partitions |
| state-after-fast-a | 02:58:44 | 34.1 | hibernation, 5.0 | **boot type 0x1: the Fast Startup session was resumed, through `00D0`**; after the hibernation refused, 010 and 011 |
| **state-resume-a** | 03:00:13 | **none in 194.0** | power button not obeyed; **power cut at about 305** | below |
| state-clean-a (cleaning start) | 03:05:20 | 54.4 | shutdown, 13.9 | boot type 0x0; 41 and 6008 for the cut; **refused, 013: wrong, below** |

**The stalled resume.** The firmware's lines, its logo and a spinner; from
8.6 s to the power cut the screen's hash never changed. In the first 8 s
all three virtual processors worked (5.58, 5.37 and 3.22 processor-seconds
at 03:00:21). After that processor 0 used nothing more, processor 2 almost
nothing (3.33 s in the end), and **processor 1 ran at 0.994 to 0.999 of a
host processor until at least 03:04:52**. The disk image did not grow; that
does not show whether anything was read or rewritten in place. One key
press at 204.5 s changed nothing in 10 s, nor did the power button in 90 s.
On the EFI system partition only `BOOTSTAT.DAT` had changed. The
hibernation file then began `WAKE` at its full size, 6,402,387,968 bytes,
**with the resume element still set** (refused, 011). Windows' log, read in
the next start, holds no boot type 0x2.

So the image had been taken up, and nothing shows that Windows itself ran
again. Where processor 1 was is not known: the harness kept no registers.

**Against run 48674813843** (5.21), TUR's entry first in both:

| | 48674813843, AMD EPYC 7763 | 48697718409, Intel Xeon 6975P-C |
|---|---|---|
| Fast Startup shutdown | never finished; cut at 481.9 s; no saved session | **12.3 s; saved session, refused** |
| Start after it | ordinary (0x0) | **resumed (0x1)** |
| `shutdown /h` | 8.0 s, refused | 5.0 s, refused |
| Resume to the agent | none in 248.9 s | none in 194.0 s |
| Screen unchanged from | 14.0 s | 8.6 s |
| QEMU's processor use while stalled | **almost none** | **one virtual processor at about 99 %** |
| Power button | not obeyed, but woke QEMU; the lock screen appeared | no effect |
| Boot type 0x2 in Windows' log | **yes** | **no** |
| `hiberfil.sys` afterwards | `WAKE`, resume element cleared | `WAKE`, resume element **set** |

Both resumes failed, but they do not look like the same failure: one
Windows had recorded its resume and was idle, the other had recorded nothing
and one processor was busy. Whether they share a cause is open.

**The false refusal, and its root cause.** After the cleaning start
`hiberfil.sys` (2,560,954,368 bytes) still held the old header with only
its signature zeroed, and the resume element was off. The reader knew
`HIBR`, `WAKE` and a header that is all zeros; it called this "unknown" and
the check-list refused with 013. Windows had shut down cleanly twice in a
row: the harness's second cleaning start (native-swap-clean, 52.3 s,
shutdown in 15.4 s) left the same 64 bytes. `swap` therefore refused,
`states-b` was not run, and `locked-guest` did not start its guest. **This
is the first false refusal of a cleanly shut down Windows in five runs.** It
erred on the safe side, but a person would have been told that a healthy
Windows cannot be started, and shutting it down again would not have helped.

**The reporting gap.** `results.json` said "ran" for `swap` and for
`locked-guest`, the table beside it said "accepted" (GitHub had accepted a
progress report), the per-pass table answered "no" to a question that was
never put (1271 after a resume), and the job was green. Three of eight
selected phases had measured nothing.

**Disk check.** native-final (46.0 s, shutdown 12.1 s): `chkdsk` on C:
exit 0, no problems; the scan found no errors; the volume not dirty; the
boot-start drivers as before; TUR's partition unchanged; 146 files on the
EFI system partition, only `BCD`, `BCD.LOG` and `BOOTSTAT.DAT` changed.
Windows survived the power cut in the middle of its resume.

**Firmware variables.** The harness now lists every vendor's variables. In
the PC's store **one changed in every native start**: `MTC`, vendor GUID
`eb704011-1402-11d3-8e77-00a0c969723b`, believed to be edk2's own monotonic
counter (not checked against its source). After TUR's entry was written no
global variable changed, and the entry stayed first. Earlier runs recorded
only global variables, so they can say nothing about `MTC`.

**The predictions of 5.23.**

| # | Verdict | Evidence |
|---|---|---|
| S1 | **Not tested** | `states-b` did not run |
| S2 | Not predicted. Outcome **mixed**: the Fast Startup shutdown completes, the resume fails | above |
| S3 | **Did not hold as worded**: the firmware's own counter variable changed; no boot variable changed | `pc_vars_all_changed`, `pc_vars_changed` |
| S4 | **Held for the two images of `states-a`** (010 and 011 each); for `states-b` not tested | the check-list's records |
| S5 | **Not tested** | the swap was refused; native-swap did not run |
| S6 | **Not tested** | the guest was not started |
| S7 | **Not tested** | no resume reached the agent |

No row of 5.23's table of meanings applies: each needs both passes.

**What cannot be concluded.**

- **Entry or host: still not separated.** One pass per cell, and the cell
  "Windows' entry first" is empty in this run.
- On this processor model a resume from hibernation now stands at **one
  failure with TUR's entry first against two successes with Windows' entry
  first** (48619184277 and 48649937193). That is 1 against 2 and proves
  nothing yet: if one of three resumes fails at random, it is the one with
  TUR's entry one time in three.
- What this run does show is narrower: **an AMD host is not needed for a
  resume to fail**, and TUR's entry first does not by itself prevent a Fast
  Startup shutdown or a Fast Startup resume.
- There is no known way for the entry to matter. **What `00D0` starts is
  Windows' own boot manager**, `\EFI\Microsoft\Boot\bootmgfw.efi`, the same
  file as `0003`; nothing of TUR's runs before it, neither shim nor GRUB.
  The two differ in the optional data (Windows' entry has 136 bytes naming
  its boot manager object, the stand-in none) and in the number the firmware
  puts in `BootCurrent`. That the memory map is the same either way is an
  inference, not measured. A real TUR entry would start TUR's own loader,
  which nothing here has tested.

**Correction (23 December 2026, after run 51222898415, section 5.26).** The
text above stays as it was written. A resume with TUR's entry first has since
worked, on another Intel model. So over all runs the resume stands at one
success in three with TUR's entry first and two in two with Windows'. The
count on the Xeon 6975P-C is unchanged. The register capture of item 5 below
runs, but its disassembly does not: this QEMU answers that it has none.

**What changed in the harness because of it** (23 December 2026; unit tests
with stand-ins only, no QEMU started).

1. **A zeroed signature before a header that is not zero is a state of its
   own, "invalidated"**, and not a refusal, provided the resume element is
   not set; if it is set, 011 refuses as before (`dualrunlib/ntfs.py`). A
   header with any other signature is still unknown and refused.
2. **A phase that did no work says so** ("refused: ...", "not run: ..."),
   and the tables say "not tested" where the precondition never occurred.
3. **The workflow's last step turns the run red** when a selected phase is
   missing or did not do its work (`ci/outcome.py`), after every upload. By
   this rule this run would have been red.
4. **Variables that are not boot variables have a column of their own** in
   `results.md`, with the firmware's counter named as such.
5. **A native start that does not reach the agent has its virtual
   processors' registers recorded** before any key or button: twice, 5 s
   apart, with at most twelve instructions at each program counter
   (`ci/stallcpu.py`). No memory contents: the vector registers, which can
   hold some, are dropped before anything is written.

### 5.25 The repeat of the separating run: predictions

Written on 23 December 2026, before the run. The harness is that of 5.24;
nothing of it has run against QEMU or Windows yet.

**Dispatch.** As in 5.23: stage `experiment`, `terms_read` yes, `phases`
**`install,native0,native0b,states-a,swap,states-b,locked-guest,final`**,
`budget_minutes` 240, `install_minutes` 45. The step limits are unchanged
(190 of the budget's 240 minutes); the new last step has 2 minutes of its
own. A stalled start costs about 10 s more, at most about 55. Expected
length, from run 48697718409's times: about 70 minutes with one stalled
resume in each pass, more on a slower host.

**Registered predictions.** "Fails" and "completes" as in 5.23, per
component, before any key press.

| # | Prediction | Confidence and why |
|---|---|---|
| T1 | `states-b` (Windows' entry first): the Fast Startup shutdown and the resume both complete | Medium: two of two on this Intel model; never run on an AMD host |
| T2 | `states-a` (TUR's entry first): the resume | **Not predicted.** It failed in both runs so far, in two different ways |
| T3 | `states-a`: the Fast Startup shutdown | On an Intel host it completes, medium (one of one); on an AMD host not predicted (it hung once) |
| T4 | No start changes a global firmware variable of the PC's store after TUR's entry is written, the harness's swap aside. `MTC` changes in every native start | High for both: every start of the last run |
| T5 | The check-list refuses every saved session (010 and 011) and **accepts Windows after each cleaning start**, so that `swap` and `states-b` run | High for the refusals; medium-high for the acceptance: the new state rests on one installation |
| T6 | `native-swap` reaches the agent through `0003` | High, as S5 |
| T7 | The guest at its lock screen: whether it obeys the power button | Not predicted (never measured) |
| T8 | If a resumed Windows is locked, `shutdown /s /t 0` answers 1271 and `/s /f /t 0` ends it within 60 s | Medium, as S7 |

**Outcomes, added on 23 December 2026 after run 51222898415** (evidence in
5.26; the predictions above and the rest of this section are as registered):

| # | Outcome |
|---|---|
| T1 | Fast Startup shutdown **held**; resume **not tested** |
| T2 | Not predicted; the resume **completed** |
| T3 | **Held** (Intel host) |
| T4 | **Held**, both halves |
| T5 | **Held**; the new state of the hibernation file did not occur |
| T6 | **Held** |
| T7 | Not predicted; the button was **not obeyed** in 120 s |
| T8 | **Held** |

**What each outcome of the resume would mean** (one pass per cell; the Fast
Startup shutdown is read by the same table, separately):

| `states-a` | `states-b` | Reading |
|---|---|---|
| fails | completes | **The entry is the leading suspect.** On this Intel model it would stand at two failures of two with TUR's entry against three successes of three with Windows' own; if the entry made no difference, that split would come up one time in ten. Repeat once, then the third arm: TUR's stand-in with a copy of Windows' optional data |
| fails | fails | **The entry is not needed for the failure.** Something common to both passes: the nested host, QEMU, or the harness; on this Intel model, where it had worked twice, the harness's changes since then come first |
| completes | completes | The failure is intermittent. Neither cause is shown, and only repeated resumes in one run would give a rate |
| completes | fails | Against the entry as the cause; order or chance |

On an AMD host the first row would stand at two failures of two against one
success of one, a split that comes up one time in three: weaker. The other
rows read alike.

**What the register capture is expected to show if a resume stalls again.**
These are inferences about how each cause would look, registered so that the
reading is not fitted afterwards. A code address does not name a module:
Windows places its kernel at a random address, and the harness keeps no
memory to look it up in.

| If the cause is | Expected in the two samples |
|---|---|
| **A lost interrupt or timer** (the reading of 5.21) | Every processor halted (`HLT=1`) at the same address in both samples, in the upper half of the address space; QEMU's processor time hardly moves. The capture itself may wake such a guest: then the agent answers before any key was sent |
| **One processor waiting for another that never answers** | One processor not halted, its address within the same few instructions in both samples, which are a short loop with a `pause` or a comparison and a jump back; the others halted. This is what run 48697718409's processor times suggest |
| **A stall before Windows' kernel runs** (the boot manager or the resume loader) | The busy processor's address in the lower half, near the firmware's or the loader's, at privilege level 0 |
| **Slow progress, not a stall** | The busy processor's address in unrelated places in the two samples; then the 180 s limit, not Windows, is at fault |
| **The entry** | **No signature of its own.** The entry can only be judged by comparing the passes: if both stall at the same kind of place, that speaks against it |

**Kill statement.** "TUR's entry first makes Windows' resume fail" is dead
as the explanation if the resume in `states-b` fails in the same way, or if
the resume in `states-a` completes and the one in `states-b` fails. If
`states-a` fails and `states-b` completes, arm A's remedy (TUR's entry kept
first) is not recommended until a third arm has shown what in the entry
matters. If both complete, nothing is killed and nothing is cleared. If
`swap` or `states-b` does not run, the run has not answered its question,
whatever else it shows, and is reported as such.

**Risks in code that has never run.** QMP's `cpu-index` argument and the
form of QEMU 8.2's register listing (the halted flag included) are from memory; if either differs the
files say so or are short, and the phase goes on. Reading registers
interrupts the guest briefly and could end a stall by itself. A start that
hangs while shutting down, as in 5.21, is not captured, only one that never
reached the agent. The new hibernation-file state has a synthetic test that
was not run (it needs root and a loop device).

### 5.26 The repeat separating run as it happened: run 51222898415 (23 December 2026)

Dispatched by hand, stage `experiment`, the selection of 5.25, commit
`4842a4c`; harness 01:59:34Z to 02:53:52Z, job from about 01:54Z. Read the
same day from the artifact `exp-dualrun-experiment` (248 files), as untrusted
data, with scripts kept outside it. Inference is marked. The limits of 5.21
apply unchanged: two QEMU/KVM configurations on a CI runner, a stand-in entry
that points at Windows' own `bootmgfw.efi`, one installation, never activated.
Line numbers are those of the artifact's files.

**In short.** With TUR's stand-in entry first, everything worked, **the resume
from hibernation included**. The order was then swapped. With Windows' entry
first the Fast Startup shutdown worked and Windows came back from it, but the
harness's test agent never answered in that start. The harness only
hibernates a Windows whose agent answers, so **no hibernation was asked for
and no resume was tried with Windows' entry first**. The run therefore does
not separate the entry from the host or from chance. It does show that TUR's
entry first is not enough to make a resume fail.

**The host is a third kind.** Intel Xeon Platinum 8573C, 4 processors, 15,982
MiB, kernel 7.0.0-1020-azure, QEMU 8.2.2 (`results.md`, "The host"). Not the
Xeon 6975P-C of the two successes and of the failure in 5.24, and not an AMD
host. Steal 0.0 %; at least 8.47 GiB of memory available; no kernel line
naming a cause.

**The phases**

| Phase | Minutes | What it did | Is "ran" earned? |
|---|---|---|---|
| install | 19.8 | Setup; agent at 1064.1 s; shutdown in 19.3 s | Yes |
| native0 | 3.4 | One native start through `0003`, 86.5 s to the agent | Yes |
| native0b | 2.4 | TUR's entry written first; one start through `00D0`, 51.4 s | Yes |
| states-a | 8.0 | All five starts, every step | Yes |
| swap | 2.4 | Windows' entry first, TUR's second, read back; native-swap through `0003` | Yes |
| states-b | 10.9 | Fast Startup half done; **hibernation and resume not done** | **Only in part** |
| locked-guest | 3.7 | The guest locked, the power button sent, waited 120 s | Yes |
| final | 3.5 | Native start, Windows' disk check, `chkdsk` | Yes |

Nothing was refused that should have been accepted, no phase reached its
limit, the watchdog gave no verdict, and no power was cut. The last workflow
step passed because `ci/outcome.py` reads one status per phase, and
`states-b` said "ran". **That is a milder form of the fault of 5.24**: a phase
that did half of its work was counted as whole.

**`states-a` (TUR's entry first) and `states-b` (Windows' entry first), step by
step.** Times are UTC. Every native start of a pass went through the entry named
in its heading; the protected guest always starts through `0003`.

| Start | QEMU started | Agent (s) | Ended by, end (s) | What was found |
|---|---|---|---|---|
| **`00D0` first** | | | | |
| state-prepare-a | 02:25:13 | 51.4 | shutdown, 7.4 | accepted |
| state-fast-a | 02:26:16 | 51.8 | **Fast Startup shutdown, 13.8** | `HIBR`; refused, 010 and 011 |
| state-fast-anyway-a (guest) | 02:28:00 | 39.4 | shutdown, 8.3; thrown away | boot type 0x0; 0 sectors outside Windows' partitions |
| state-after-fast-a | 02:29:52 | 38.8 | hibernation, 7.0 | boot type **0x1**; then `HIBR`, refused, 010 and 011 |
| **state-resume-a** | 02:31:47 | **41.7** | locked: 1271, then `/f`; 33.0 | boot type **0x2: resumed**; accepted afterwards |
| **`0003` first** | | | | |
| native-swap | 02:33:17 | 50.9 | shutdown, 10.4 | boot type 0x0 |
| state-prepare-b | 02:35:39 | 51.4 | shutdown, 7.4 | accepted |
| state-fast-b | 02:36:43 | 50.9 | **Fast Startup shutdown, 9.7** | `HIBR`; refused, 010 and 011 |
| state-fast-anyway-b (guest) | 02:38:20 | 38.5 | shutdown, 8.3; thrown away | boot type 0x0; 0 sectors outside |
| **state-after-fast-b** | 02:40:11 | **none in 248.9** | **power button, obeyed in 12.6** | boot type **0x1**; below |
| state-clean-b (cleaning start) | 02:45:13 | 39.8 | shutdown, 10.3 | boot type **0x1**; accepted afterwards |

**state-after-fast-b was not a stalled Windows.** What the evidence shows:

- Windows' own log, read in the next start, has "The boot type was 0x1" at
  02:40:17.7 (`facts/state-clean-b-end-record.json`): it took up its Fast
  Startup session.
- The desktop was there with its taskbar, and **the taskbar's clock went on**:
  2:41, 2:42 and 2:44 in the pictures taken at 66.0, 142.5 and about 274 s.
- A window titled `powershell.exe` was read on the screen at 30.4 s
  (`early-screens.jsonl`, line 6), as at 30.8 and 31.0 s in the two other
  starts of this run that followed a Fast Startup shutdown. In those two the
  agent answered about 8 s later. That this window is the agent starting is an
  inference.
- The harness received no line from the agent on the serial port in 248.9 s,
  and none after a key press.
- The power button was obeyed: 12.6 s from the button to the end of QEMU.

**Why the agent was silent is not known.** It ends without a trace if it
cannot open the serial port (`guest/agent.ps1`), so that the port was not
available, that the agent stopped, or that the port carried nothing after the
resume are all possible and none is shown. In the five other starts after a
Fast Startup shutdown in all runs (four in the scenario, and state-clean-b) it
answered. What was seen is a gap in the harness's only channel, not a failure
of Windows.

**One line of `results.md` misleads.** For `states-b` it says "Hibernation
refused: yes". No hibernation was asked for. The refused session is the one
Windows wrote when the **power button** was pressed: with Fast Startup on,
the button on the stand-in PC made a Fast Startup shutdown (Kernel-Power 42 at
02:45:04.5, `HIBR` on the disk, boot type 0x1 in the next start). The refusal
itself was right.

**The register samples** (`sessions/state-after-fast-b/stall-cpu-1.txt` and
`-2.txt`, at 248.9 and 253.9 s; the first real use of `ci/stallcpu.py`).

| Processor | Sample 1 | Sample 2 | Moved? |
|---|---|---|---|
| 0 | `fffff80788168cae`, running | `fffff807884a950f`, halted | yes |
| 1 | `fffff807884a950f`, halted | `fffff807884a950f`, halted | no |
| 2 | `fffff807884a950f`, halted | `fffff807882af3f8`, running | yes |

- All six are at privilege level 0, in 64-bit mode, with interrupts enabled,
  not in system management mode, in the upper half of the address space.
- The three processors share **one halt address**; a processor halted there in
  one sample runs elsewhere in the other. In sample 1 processor 2 had an
  interrupt in service (vector 209). The local timer is masked on all three;
  no request was pending.
- QEMU used 2.38 processor-seconds between the samples, about half of one
  processor, and each virtual processor about 0.16 for minutes before.
- **No instruction was read**: this QEMU answers `x /12i` with "Asm output not
  supported on this arch".

Reading (inference): the shared halt address is Windows' idle loop, and the
processors leave it to do short work. That is an idle, living Windows, as the
clock says. The addresses are not the firmware's or a boot loader's: those run
in the lower half, by 5.25's own table. **None of the causes in that table
fits**, because the start was not stalled. The samples say nothing about the
stalled resumes of 5.21 and 5.24: no resume stalled in this run.

**Every attempt so far.** All runs that ran `states`; dates are of the run, in
UTC. "Reached the agent" is the harness's criterion.

Resume from hibernation (`shutdown /h`, then a native start):

| Date | Run | Host processor | First entry | Result |
|---|---|---|---|---|
| 10 Dec | 48619184277 | Intel Xeon 6975P-C | Windows' (no TUR entry existed) | **resumed**, 48.1 s; 0x2 |
| 10 Dec | 48649937193 | Intel Xeon 6975P-C | Windows' (TUR's third) | **resumed**, 40.7 s; 0x2 |
| 11 Dec | 48674813843 | AMD EPYC 7763 | TUR's | **failed**: 0x2 recorded, then idle; cut |
| 11 Dec | 48697718409 | Intel Xeon 6975P-C | TUR's | **failed**: frozen at the logo, one processor busy; cut |
| 23 Dec | 51222898415 | Intel Xeon Platinum 8573C | TUR's | **resumed**, 41.7 s; 0x2 |
| 23 Dec | 51222898415 | Intel Xeon Platinum 8573C | Windows' | **not tried** |

Fast Startup shutdown (`shutdown /s /hybrid`), and the native start after it:

| Date | Run | Host processor | First entry | Shutdown | Start after it |
|---|---|---|---|---|---|
| 10 Dec | 48619184277 | Intel Xeon 6975P-C | Windows' | 8.1 s | 0x1, agent 30.0 s |
| 10 Dec | 48649937193 | Intel Xeon 6975P-C | Windows' | 12.1 s | 0x1, agent 33.8 s |
| 11 Dec | 48674813843 | AMD EPYC 7763 | TUR's | **hung**, cut at 481.9 s | no saved session to resume |
| 11 Dec | 48697718409 | Intel Xeon 6975P-C | TUR's | 12.3 s | 0x1, agent 34.1 s |
| 23 Dec | 51222898415 | Intel Xeon Platinum 8573C | TUR's | 13.8 s | 0x1, agent 38.8 s |
| 23 Dec | 51222898415 | Intel Xeon Platinum 8573C | Windows' | 9.7 s | 0x1, **no agent** |

(The power button's Fast Startup shutdown in state-after-fast-b, and the 0x1
start state-clean-b after it, both through `0003`, are one more success that
was not planned.)

Per cell, successes of attempts:

| Host processor | Resume, TUR's first | Resume, Windows' first | Fast Startup shutdown, TUR's first | Fast Startup shutdown, Windows' first |
|---|---|---|---|---|
| Intel Xeon 6975P-C | 0 of 1 | 2 of 2 | 1 of 1 | 2 of 2 |
| Intel Xeon Platinum 8573C | 1 of 1 | **none** | 1 of 1 | 1 of 1 |
| AMD EPYC 7763 | 0 of 1 | none | 0 of 1 | none |
| All | **1 of 3** | **2 of 2** | 2 of 3 | 3 of 3 |

**Does the failure depend on which entry is first? Still undetermined.**

- *Not shown that it does.* The two failed resumes both had TUR's entry first.
  If the entry made no difference, two failures among five attempts would
  both fall on the three with TUR's entry three times in ten. And one resume
  with TUR's entry first has now worked.
- *Not shown that it does not.* No resume has ever failed with Windows' entry
  first; two attempts cannot exclude a failure that comes, say, every third
  time.
- *What is excluded:* that TUR's entry first **always** makes the resume fail.
  If the entry matters, it matters together with something else (the host, or
  chance).
- *The host is not separated either.* The one processor model with resumes
  under both orders has one attempt with TUR's entry and two with Windows'.
- *For the Fast Startup shutdown*, both orders worked on this host, and the only
  failure in six stays the AMD host's.

**Each prediction of 5.25.**

| # | Outcome | Evidence |
|---|---|---|
| T1 | **Fast Startup shutdown: held** (9.7 s). **Resume: not tested** | `results.json`, `scenarios.states-b` (line 8248): no `native_resume` |
| T2 | Not predicted. **It completed**: agent at 41.7 s, boot type 0x2, before any key press | `results.json` line 7700; `facts/state-resume-a-end-record.json` |
| T3 | **Held** (Intel host): 13.8 s | `results.md` line 99 |
| T4 | **Held, both halves.** After TUR's entry was written only the harness's swap changed a global variable; `MTC` changed in all 12 native starts after the installation and in none of the 3 guest starts | `boot-state/02` to `18`, compared here file by file |
| T5 | **Held.** All four saved sessions refused with 010 and 011 (two in each pass, the fourth being the power button's); Windows accepted after the one cleaning start; `swap` and `states-b` ran. **The new state "invalidated" did not occur**: the file read "used" or "empty" each time | `results.json` lines 7442, 7699, 8433, 8696, 8850 |
| T6 | **Held**: through `0003`, 50.9 s | `results.md` line 86 |
| T7 | Not predicted. **Not obeyed** in 120 s | `results.json` line 8920 |
| T8 | **Held**: 1271, then `/f`, off 32.5 s after it | `results.json` line 7829 |

**The statements S1 to S7 of 5.23**, still open after 5.24:

| # | Verdict now |
|---|---|
| S1 | **Partly**: Fast Startup image written and refused, held; hibernation, its refusal and the resume **not tested** |
| S2 | Not predicted; outcome: **both components complete** |
| S3 | **Did not hold as worded**, as in 5.24: `MTC` changes in every native start. No boot variable changed |
| S4 | **Held** for every image written: both of `states-a`, and the two Fast Startup images of `states-b`. A hibernation in `states-b`: not tested |
| S5 | **Held for the entry and the agent** (`0003`, 50.9 s). "No firmware variable": **not as worded**, `MTC` changed |
| S6 | Not predicted; outcome: **not obeyed** |
| S7 | **Held**, once |

**Which row of 5.25's table applies.** For the Fast Startup shutdown, the third
(both complete): the failure of 5.21 was not reproduced, neither cause is
shown. For the resume, **none**: each row needs both passes. The kill statement
is not met. Its last sentence names `swap` or `states-b` not running; here
`states-b` ran without its resume, and in substance the same holds: **on the
resume, the run has not answered its question.**

**The locked guest** (S6 and T7, measured for the first time, once). A
protected guest, locked through the agent; the power button at 02:48:03; the
lock screen stayed, its clock going from 2:48 to 2:49; nothing in 120 s. Then
`shutdown /s /t 0` answered 1271 and `/s /f /t 0` ended it in 9.0 s. Layer
thrown away, 0 sectors outside Windows' partitions, TUR's partition unchanged.
With the locked native Windows of 5.18, the button has now failed at a lock
screen on both configurations, once each. It was obeyed in all seven sessions
where a running Windows was not locked (two guests each in 5.16, 5.18 and 5.21,
and state-after-fast-b here). That the lock is the reason is an inference.

**`final`.** native-final, after the clean shutdown of state-clean-b: agent at
53.8 s, boot type 0x0. C: not dirty, the scan found no errors, `chkdsk` exit 0,
"found no problems", 0 KB in bad sectors; the 45 boot-start drivers as before
any guest session; 20 documents; TUR's partition unchanged; 146 files on the
EFI system partition in every snapshot, only `BCD`, `BCD.LOG` and
`BOOTSTAT.DAT` changed. Windows' record of the start: 56.1 s, against 53.4 s
for native-0b.

**The order of the firmware's entries in every snapshot of the PC's store:**
after native-0 `0003, 0002, 0000`; from TUR's write to state-resume-a (snapshots
03 to 09) `00D0, 0003, 0002, 0000`; from the swap to native-final (10 to 18)
`0003, 00D0, 0002, 0000`. No start changed it.

**Unexpected, and what it is worth.**

1. **The agent's silence in state-after-fast-b.** It cost the run its answer.
   Cause unknown (above).
2. **The power button leaves a saved session on the stand-in PC** when Fast
   Startup is on. Windows' ordinary behaviour, but it means a PC switched off by
   its button can be one the check-list must refuse.
3. **A shutdown asked for in a resumed session leaves no request in Windows'
   log**: two of two (after state-resume-a, forced; after state-clean-b, not
   forced) have no User32 1074, so the next start reads "clean, no request
   recorded". The shutdowns were clean. Why is not known.
4. The first guest start showed its firmware line at 8.2 s, the later two at
   3.0 s, as in 5.21 (anomaly 3 there). In 5.24 the first did not. Harmless.
5. Events dated 10:08 to 10:10 in every end record: the 8-hour clock offset of
   Setup's first start, as before.
6. The firmware's "failed to start ... DVD-ROM ... Time out", twice during the
   installation: probably the medium waiting for a key (inference); the runs of
   5.21 and 5.24 have the same two lines. Harmless.
7. No repair or recovery screen in 189 samples; no QMP error; no kernel alarm
   in 120 monitor samples; no heartbeat error; the guard removed nothing.

**Faults and gaps of the harness, to close before another run** (none is fixed
here).

1. **The scenario gives up its main question when the agent is silent once.**
   It should do the cleaning start and then try the hibernation again.
2. **"Ran" is one word for a phase of several parts.** `states-*` should record
   each part (Fast Startup shutdown, start after it, hibernation, resume) as
   done or not done, and the last step should turn the run red when a part
   is missing.
3. **"Hibernation refused" must depend on a hibernation having been asked
   for**; the same for `after_hibernation` in `results.json`.
4. **"No agent" is not "Windows stalled".** The harness has one channel. It
   should also look at the clock on the screen, and the agent should write to a
   file on the test disk why it stopped, and try the port again.
5. **The disassembly does not work on this QEMU.** Keeping the instruction
   bytes instead would keep a few bytes of Windows' memory, which the present
   rule forbids; that is a decision for the lead.
6. **The samples are not taken at one moment.** The machine runs while it is
   asked, so in sample 1 processor 0 is at one address in the register list and
   at another a moment later.
7. **The register capture has not met the case it was made for.**
8. **The "invalidated" state of the hibernation file still rests on run
   48697718409 alone**; this run never produced it.
9. **One attempt per cell cannot answer the question**, and the host cannot be
   chosen.

**Proposal for the next run (not implemented).** Another run of the same shape
would fill one empty cell with one attempt, on a host nobody can choose. What
would settle it is **many resumes in one run, the order alternating**: after
gaps 1 to 4 are closed, `install, native0, native0b`, then sixteen
hibernations, each with its resume, TUR's entry first and Windows' entry first
in turn (eight each), the order written only while Windows is shut down
cleanly, then `final`.

- Eight attempts per order on one host. If four or more fail and all of them
  have TUR's entry first, chance alone would do that at most four times in a
  hundred. If TUR's order really fails two times in three and Windows' never,
  such a run would show it about nine times in ten.
- If resumes fail under both orders, the entry is not needed for the failure.
- If none fails in sixteen, the failure is rarer than about one in six on that
  host (95 %), and that host can say nothing about the entry.
- Length, from this run's times: about 2.5 minutes for a resume that works, with the
  start and the hibernation before it, and about 5 more for one that stalls: so
  about 40 to 80 minutes for the sixteen, and about 30 for the rest. It fits the budget of 240.

Until then arm A's remedy is not recommended, as before. Nothing here was
measured on a real PC.

### 5.27 The resume matrix: plan and predictions, written before the run

Written on 23 December 2026, before any run of it. **Nothing in this section
is a result**, and none of its code has run on a runner; its bookkeeping is
tested with stand-ins only.

**The question.** Does a resume from hibernation fail more often when TUR's
stand-in entry is first in the firmware's boot order than when Windows' own
entry is first? So far (5.26) one of three resumes worked with TUR's entry
first and two of two with Windows' first, on three host processors.

**The history of the hibernated session** (`matrix_history`; added the same day,
also before any run). The first plan hibernated a cold session with Fast Startup
off. In the `states` scenario the session that is hibernated has more behind
it, and a matrix that cannot reproduce that would teach little if every resume
worked. So the default, `fast-startup`, repeats the scenario's own sequence
in every attempt, through the same code; `cold` stays as the other choice. What
the two failures had behind them is **not the same**:

| Failed resume | Fast Startup shutdown before it | The session that was hibernated |
|---|---|---|
| 48697718409 (Intel Xeon 6975P-C) | worked | had resumed from Fast Startup (0x1): the history `fast-startup` |
| 48674813843 (AMD EPYC 7763) | hung, power cut at 481.8 s | a cold start after that cut: neither history exactly |

All three resumes that worked had the history `fast-startup`.

**The design** (`--phase resume-matrix`, `ci/matrix.py`). One installed
Windows, one runner, sixteen hibernate-and-resume attempts, eight per order,
the order **alternating every attempt** (the first by input, TUR's by
default). Before them, one start turns hibernation on with a full-size file
and Fast Startup on (`cold`: off); TUR's entry is written as in native0b if it
is not there. Each attempt, every step recorded by name in `matrix.json`:

| Step | What happens | Checked |
|---|---|---|
| `order` | The order is written into the stand-in PC's variable store with the swap's code. If the disk is not clean, or power was cut, a cleaning start runs first | Read back |
| `start` | A cold native start, the agent, 15 s | Windows' boot time, clock and boot types |
| `fast-startup-shutdown` | `shutdown /s /hybrid` | Ended by the command; TUR's reader finds a saved session on the disk |
| `start-from-fast-startup` | A native start, the agent, 15 s | Boot type 0x1 logged after that shutdown |
| `hibernate` | `shutdown /h` | Ended by the command, not by the power button; the hibernation file's signature and the boot configuration's resume element |
| `power-on` | Given up after 180 s; the outcome below | Boot type, boot time, or the evidence of a stall |

Then a full shutdown, and a cleaning start unless that leaves a clean disk. The
history `cold` has no third and fourth step.

**Why alternating.** Both orders then share the host, the installation, the
age of the session and any drift in time; eight of one order followed by
eight of the other would confuse the order with all of these.

**The outcomes**

| Outcome | What counts |
|---|---|
| resumed | The agent answers, and Windows logged boot type 0x2 after the hibernation. If no boot type is logged yet: Windows' boot time is the one from before the hibernation (within 30 s) |
| fresh start | The agent answers, and Windows logged 0x0, or its boot time is new: the image was not used |
| stalled | No agent in 180 s, **and** the screen unchanged for at least 90 s, **and** either no processor moved between the two register samples or the screen still shows the firmware or a boot or recovery screen |
| Fast Startup shutdown failed | `shutdown /s /hybrid` did not end Windows within the deadline, or left no saved session. **Not counted** |
| Fast Startup resume failed | The start after it stalled, or Windows logged 0x0: it did not take up its Fast Startup session. **Not counted**, and no hibernation is asked for |
| not done | Everything else, with its reason: the agent silent in a running Windows, no verified image, the order not written, the firmware's own line naming the other entry, time run out |

**What the 2×2 table counts:** only attempts in which a verified hibernation was
powered on, that is resumed, fresh start and stalled; the last two are **not
resumed**. An attempt that failed at Fast Startup never asked the question, so
it is shown per order beside the table and is not in it, and no test is made of
it. The same goes for attempts that are not done. A silent agent at the
power-on is not tried again, because a second start would not be the same
attempt; at the starts before it there is one recovery and one more try (at
the start from Fast Startup with a new Fast Startup shutdown, because the
recovery used up the saved session).

**The rules, fixed now.** Fisher's exact test on order by resumed or not, one-sided
for "TUR's entry first fails more"; the limit is p ≤ 0.05.

| Result | Reading |
|---|---|
| One-sided p ≤ 0.05 | The order matters **on this host**. Reached for example by no failure with Windows' entry first and four or more of eight with TUR's (p = 0.038), five (0.013); by six against one (0.020). The smallest possible p is 0.00008 (eight against none). Three against none (0.100), five against one (0.059) and six against two (0.066) do not reach it |
| The same limit in the other direction | Windows' entry first fails more: the opposite of the suspicion |
| No failure in any attempt | With 16 of 16 the failure rate of this sequence on this host is below 17 % at 95 % confidence (12 of 12: below 22 %). The order alone does not explain the earlier failures |
| Anything else | **Undetermined**, with the counts. A failure with Windows' entry first would still show that TUR's entry is not needed for one |

**When the phase counts as "ran".** Setup done, the order at entry restored
and read back, and at least three quarters of the attempts **counted in the
table** for **each** order: 6 of 8 (3 of 4 and 2 of 2 in the smaller
matrices). Attempts that failed at Fast Startup do not help to reach it. Fewer is
"not done" and the run is red, whatever the reason; a recorded reason to stop
(time, or three attempts in a row that measured nothing) is named but excuses
nothing. With 6 per order, four failures against none still reach the limit
(p = 0.030) and three do not (0.091). The matrices of 4 and 8 test the
harness: with 2 per order the smallest possible p is 0.167, with 4 per order
only four against none reaches the limit (0.014).

**What it can and cannot see.** If resumes with TUR's entry first failed two
times in three and never with Windows' first, this design would find it with
a chance of about 91 %; at one in two about 64 %; at one in three about 26 %.
"Undetermined" would therefore not mean "no effect".

**Predictions.** None on the order: that is the question. (M1) Every
`shutdown /h` leaves a verified image. (M2) Every start goes through the entry
that was put first. (M3) If a resume fails, the cleaning start after it leaves
a disk that the check-list accepts. (M4) On an Intel host most resumes with
Windows' entry first work. (M5) On an Intel host every Fast Startup shutdown
and every start from it works, as in all runs so far; on an AMD host the
shutdown may hang (it did in the one try).

**What stays confounded**

- **The history is the scenario's, not to the second.** `states` also starts a
  protected guest on a throw-away layer between the Fast Startup shutdown and
  the start from it, and reads Windows' full facts (about 30 s) in both
  starts; the matrix does neither, for time. "No failure" would leave those
  two. It would also leave the AMD run's history, a session after a power cut,
  which neither choice repeats.
- Every attempt after the first starts from a Windows that has been through the
  attempts before it; `states` ran once or twice per installation.
- One host processor model per run. **A result on one model says nothing
  about another**; the failures were on an AMD EPYC 7763 and an Intel Xeon
  6975P-C.
- One Windows build, one installation, a stand-in entry that points at
  Windows' own boot manager, virtual machines only.
- The attempt's number: alternating balances it only nearly, since the order
  that starts is always one attempt ahead.
- **A failed resume may influence the next attempt**, which has the other
  order, although a cleaning start lies between. The test treats attempts as
  independent; the rows show whether failures come in runs.
- If "not done" falls mostly on one order, the measured attempts are a
  selection. The counts are shown for that reason.

**Time**, from the starts of 5.26, with about 5 s between two starts:

| History `fast-startup` | Good case (s) | The resume stalls (s) |
|---|---|---|
| Start 52, settle and questions 18, Fast Startup shutdown 14, disk 5 | 89 | 89 |
| Start from it 39, settle and questions 21, hibernation 7, disk 5 | 72 | 72 |
| Power-on 42, record 6, shutdown 33, disk 5; or 180 of waiting, registers, screens and a key 40, power button 90, disk and cut 15 | 86 | 325 |
| Cleaning start | – | 65 |
| **One attempt** | **247 (4.1 min)** | **551 (9.2 min)** |

| Case | Attempts that fit | Minutes, with 3 for the setup |
|---|---|---|
| Every resume works | **16** | 69 |
| Up to six stall | 16 | up to 100 |
| Seven stall, or every second one (one order always) | 15 (8 and 7) | up to 105 |
| Every one stalls | 11 (6 and 5) | 104 |

Sixteen fit in the good case, so sixteen stays the default. In the last case
one order has five, the phase is "not done" and the run red, although the rows
would say plainly that resumes fail under both orders. With 8 and 7 counted
and eight failures against none, p = 0.00016. No attempt's waits run past 16
minutes (`cold`: 14), none starts with less than 9 minutes left, attempts end
106 minutes after the phase's start and the phase itself by 110; the step's limit
is 120. `cold` takes about 3 minutes per good attempt and 8 per stalled one:
16 in about 50 minutes, about 12 if all stall. Selection
`install,native0,resume-matrix,final`: 65 + 10 + 120 + 10 = 205 of the budget's
240 minutes.

**The four gaps of 5.26, closed in the harness at the same time**

1. *A silent agent* no longer shortens a scenario. The start is ended, one
   recovery runs (a native start with the boot order as it is, the usual
   wait for the agent, a full shutdown), and the part is tried once more. A
   second silence is "not done: agent silent twice" and the next part follows.
2. *Parts.* Each phase records its named parts as done, failed (Windows did not
   do it, the harness working) or not done (not asked or not observed);
   `ci/outcome.py` makes the run red for any asked part that is not done.
3. *"Hibernation refused"* is reported only where a hibernation was asked for;
   a session saved by the power button has its own column.
4. *"No agent"* is a stall only with the evidence in the table above. The
   agent now logs why it ends and tries its serial port again for about two
   minutes; its log is read in the recovery start.

### 5.28 A run that ended before Windows was downloaded (run 51240412225)

The first run of the resume matrix (23 December 2026, commit `f5b0ffb`, host Intel Xeon 6975P-C) measured
nothing. The checks before the download passed. The download of the evaluation medium from Microsoft then
stopped at 45 % (3.6 of 7.8 GB after 46 seconds): the server closed the transfer and `curl` ended with exit
code 18. `curl`'s own retries do not cover that case, so the step failed, no phase started, and the run
was red after three minutes, as it should be. No attempt of the matrix was made, and nothing in §5.27 is
touched by it.

The remedy is in `ci/fetch-windows.sh`: a transfer that stops is resumed from the bytes already on disk,
at most five times, and the hash check against the accepted medium still decides whether the file is used.
This was a weakness of every earlier run too; none had met it.

### 5.29 The resume matrix as it happened (run 51242775389, 23 December 2026)

Commit `f164c57`, selection and inputs of 5.27 (sixteen attempts, TUR's entry
first in the first, history `fast-startup`). Job 04:00 to 05:57 UTC, the matrix
88.0 minutes of it. Host: AMD EPYC 9V74, 4 processors, kernel
7.0.0-1020-azure, QEMU 8.2.2; a fifth host type for this experiment and the
second AMD one on which a hibernation was tried. No steal, at least 8.5 GiB of memory
available, no alarming kernel line. Read from the artifact
`exp-dualrun-experiment` as untrusted data. Inference is marked. The run was green.

**In short.** By the rules fixed before the run: **undetermined**. One of six
counted resumes failed with TUR's entry first, none of seven with Windows'
(one-sided p = 0.46). Reading the attempts one by one shows three things that
the table does not:

- **The two stalls were not in the firmware.** The screen showed the firmware's
  picture, but all virtual processors were halted inside Windows' kernel.
- **The two attempts "not done" were resumes.** Windows logged 0x2 and ran; what
  failed was the test agent's serial line.
- **Six of the twelve resumed Windows crashed** at the shutdown that followed
  (stop error 0x3B). The harness wrote "resumed" and nothing else.

**The table.** `matrix.md`, `matrix.json` and the session files agree on every
order, outcome, boot type and time; no attempt was miscounted by the rules.
The last two columns are not in it; they come from Windows' own log, read in a
later start.

| # | First entry | Start from Fast Startup | Outcome by the rules | Windows logged 0x2 | The shutdown after it |
|---|---|---|---|---|---|
| 1 | TUR's | 0x1 | resumed | yes | 29.1 s |
| 2 | Windows' | 0x1 | resumed | yes | **stop error 0x3B**, restarted; 86.4 s |
| 3 | TUR's | 0x1 | resumed | yes | 29.4 s |
| 4 | Windows' | 0x1 | resumed | yes | **stop error 0x3B**, restarted; 83.7 s |
| 5 | TUR's | 0x1 | resumed | yes | 29.4 s |
| 6 | Windows' | 0x1 | resumed | yes | **stop error 0x3B**, restarted; 100.5 s |
| 7 | TUR's | 0x1 | resumed | yes | **stop error 0x3B**, restarted; 84.5 s |
| 8 | Windows' | 0x1 | not done | **yes** | not asked (no agent); power cut |
| 9 | TUR's | 0x1 | **stalled** | no | power cut |
| 10 | Windows' | 0x1 | resumed | yes | **stop error 0x3B**, restarted; 82.5 s |
| 11 | TUR's | 0x1 | not done | **yes** | not asked (no agent); power cut |
| 12 | Windows' | 0x1 | resumed | yes | **stop error 0x3B**, restarted; 79.5 s |
| 13 | TUR's | 0x1 | resumed | yes | 13.0 s |
| 14 | Windows' | 0x1 | resumed | yes | 13.5 s |
| 15 | TUR's | **stalled** | Fast Startup resume failed | – | power cut |
| 16 | Windows' | 0x1 | resumed | yes | 30.4 s |

"Seconds to the agent" in `matrix.md` (40.7 to 42.3) **does not measure the resume**:
the harness first asks a resumed agent 40 s after QEMU's start. The same holds
for the 40.7 and 41.7 s of earlier runs. In attempts 8 and 11 Windows logged its
0x2 about 7 s after QEMU's start.

**The reading by 5.27's rules**

| | Resumed | Not resumed | Fast Startup failed | Not done |
|---|---|---|---|---|
| TUR's entry first | 5 | 1 | 1 | 1 |
| Windows' entry first | 7 | 0 | 0 | 1 |

6 and 7 counted attempts are enough (six of each). One-sided p = 0.4615:
**undetermined**. The rules stand as written, so 8 and 11 stay out. Counting them
as resumes, as Windows' log would have it, gives 1 of 7 against 0 of 8,
p = 0.467: the same.

**Attempts 9 and 15: where they stopped**

The screen of both is the firmware's: `BdsDxe: loading Boot00D0 "Fedora"`,
`BdsDxe: starting Boot00D0 "Fedora"`, both naming
`\EFI\Microsoft\Boot\bootmgfw.efi`, the TianoCore logo, and below it one
frame of a round spinner. It did not change from 8.8 s (attempt 9) and 8.3 s
(15) until the power cut. The firmware had chosen TUR's stand-in entry, as
asked. The evidence against "stalled in the firmware":

| | Attempt 9 (resume from hibernation) | Attempt 15 (start from Fast Startup) |
|---|---|---|
| All three virtual processors, both samples | `fffff802beca950f`, halted | `fffff802840a950f`, halted |
| Their state | 64-bit, privilege level 0, interrupts enabled, not in system management mode, page tables at `1ae000` | the same |
| QEMU's processor use | 21.3 s by 8.8 s (good resumes: 20.1 to 22.6 s by then), then 0.002 of one processor | 12.7 s by 62 s, then 0.003 |
| Hibernation file afterwards | `WAKE`, resume element **still set** | not recorded by the harness |
| Boot type in Windows' log | **none** for this power-on | **none** |
| A key press; the power button for 90 s | no effect, no processor use | the same |

- **"Stalled in the firmware, before any boot manager ran" is refuted.** The
  addresses are in the upper half, where Windows' kernel lives, not the firmware.
  In attempts 8 and 11, where Windows was running, halted processors sit
  at an address with the same page tables and the same last 21 bits (`0a950f`),
  as they did in the living Windows of 5.26. That is one place in one module,
  loaded at another base each time; that it is the kernel's idle loop is an
  inference. `WAKE` also shows that the image had been taken up.
- **What is supported:** the saved kernel was back in memory and its processors
  idle, and **the screen still showed the last picture drawn before Windows took
  over the display**. The harness's label `boot_screen: firmware` describes the
  picture only.
- **Not known:** what Windows was waiting for. It had not got as far as
  clearing the resume element or writing its log (or could not write). A
  device or an interrupt that did not come back would look like this; so
  would other things. No log of the firmware or of QEMU says anything:
  `qemu.log` and `serial.log` are empty in all four starts, and the firmware's
  debug output is not captured.

**Attempts 8 and 11: why the agent was silent**

- **Windows resumed.** Its log has 0x2 at 05:00:22.7 (8) and 05:22:58.7 (11).
  The resume element was cleared. The screen was the lock screen, and its clock
  went on, to 5:05 and 5:28 at the power cuts, which is the right time.
- **The agent was alive and could not send.** `C:\dualrun\agent.log`, read in the
  cleaning starts, has for the same process that ran before the hibernation "an
  answer was not sent: … The write timed out", at 05:02:24.9 and 05:25:02.6. The
  agent's write limit is 120 s, so both writes began about 2 and 4 s after the
  logged resume. It was the late answer to `shutdown /h`.
- **So the guest's serial port took no data after these two resumes**, while in
  the twelve others it did. Whether Windows' driver, QEMU's device or its
  socket stopped is not known. The agent reopens its port after failed
  reads, not after a failed write: a gap in the harness.
- The power button was not obeyed in 90 s in either. That matches the locked
  Windows of 5.18 and 5.26 and is no sign of a stall.

One silence each way (8 with Windows' entry first, 11 with TUR's). The silence of
5.26 had another history (a newly started agent after Fast Startup) and no log;
whether it had the same cause is open.

**The stop errors, which nobody was looking for**

In attempts 2, 4, 6, 7, 10 and 12 the resumed Windows accepted `shutdown /s /f`
(exit 0) and then restarted. The next start's log has Kernel-Power 41, EventLog
6008 and WER 1001 each time: **bugcheck `0x0000003b`, first parameter
`0xc0000096`**, in Microsoft's names SYSTEM_SERVICE_EXCEPTION by a privileged
instruction. The faulting address ends in the same 21 bits (`0c7f61`) all six
times: one place in one module, which is not identified. The harness saw the
restart, asked again, and that shutdown worked.

- **Six of the twelve** resumed Windows that were asked to shut down crashed. No
  other start of this run did, and no end record of an earlier run holds such an
  event.
- By order: **one of five** with TUR's entry first, **five of seven** with Windows'
  first. This was not a question set before the run; looked at afterwards, one-sided p
  = 0.12, and nothing follows from it. If anything it points the other way from
  the suspicion.
- That it comes from the resume is likely (it followed nothing else) and not
  shown. One earlier resumed Windows was shut down with `/f`, on an Intel host
  (5.26), without a crash. Host, chance and history are not separated.
- The dumps stayed on the runner and are gone, as the rules demand.
- **The matrix's word "resumed" therefore means "came back and answered", not
  "was healthy".** The run was green over six stop errors: a gap in reporting.

**Against every earlier stall**

| | 48674813843 (5.21) | 48697718409 (5.24) | Attempt 9 | Attempt 15 |
|---|---|---|---|---|
| Host | AMD EPYC 7763 | Intel Xeon 6975P-C | AMD EPYC 9V74 | the same |
| Power-on from | hibernation, of a cold session | hibernation, after Fast Startup | the same | Fast Startup |
| First entry | TUR's | TUR's | TUR's | TUR's |
| Picture | firmware's lines, logo, spinner frame | the same | the same | the same |
| Unchanged from | 14.0 s | 8.6 s | 8.8 s | 8.3 s |
| Processor use then | almost none | **one at about 99 %** | almost none | almost none |
| Windows logged the resume | **yes, 0x2** | no | no | no |
| Resume element afterwards | cleared | set | set | not recorded |
| Power button | **woke it**; lock screen appeared | no effect | no effect | no effect |
| Registers | not kept | not kept | idle in Windows' kernel | the same |

The picture is the same in all four, and it says little: it is what is left when
Windows never draws. Behind it are at least two states, idle and busy. Attempts 9
and 15 match each other; neither matches an earlier one in every row. (The silent
start of 5.26 was not a stall.)

**Every power-on from a saved session, all runs**

"Answered": the harness's criterion. "Silent": Windows ran and logged its resume,
the agent did not answer.

*Resume from hibernation*

| Run (harness) | Host | First entry | History | Result, and where it stopped |
|---|---|---|---|---|
| 48619184277 (`2f0b3aa`) | Intel Xeon 6975P-C | Windows' | Fast Startup | answered, 0x2 |
| 48649937193 (`e3cb988`) | Intel Xeon 6975P-C | Windows' | Fast Startup | answered, 0x2 |
| 48674813843 (`da2f50e`) | AMD EPYC 7763 | TUR's | cold, after a power cut | **stalled**: 0x2 logged, idle, screen not redrawn |
| 48697718409 (`0d6aac3`) | Intel Xeon 6975P-C | TUR's | Fast Startup | **stalled**: nothing logged, one processor busy |
| 51222898415 (`4842a4c`) | Intel Xeon Platinum 8573C | TUR's | Fast Startup | answered, 0x2 |
| 51242775389 (`f164c57`) | AMD EPYC 9V74 | TUR's | Fast Startup | 7 tried: 5 answered, 1 **stalled** (nothing logged, idle in the kernel), 1 silent |
| 51242775389 (`f164c57`) | AMD EPYC 9V74 | Windows' | Fast Startup | 8 tried: 7 answered, 1 silent |

*Start from Fast Startup*

| Run | Host | First entry | Result |
|---|---|---|---|
| 48619184277, 48649937193 | Intel Xeon 6975P-C | Windows' | 2 answered |
| 48674813843 | AMD EPYC 7763 | TUR's | not tried: the Fast Startup shutdown hung, no session was saved |
| 48697718409 | Intel Xeon 6975P-C | TUR's | 1 answered |
| 51222898415 | Intel Xeon Platinum 8573C | TUR's | 1 answered |
| 51222898415 | Intel Xeon Platinum 8573C | Windows' | 2 tried: 1 answered (the cleaning start), 1 silent |
| 51242775389 | AMD EPYC 9V74 | TUR's | 8 tried: 7 answered, 1 **stalled** (nothing logged, idle in the kernel) |
| 51242775389 | AMD EPYC 9V74 | Windows' | 8 answered |

*Totals* (answered / stalled / silent, of tried)

| | TUR's entry first | Windows' entry first |
|---|---|---|
| Hibernation, Intel | 1 / 1 / 0 of 2 | 2 / 0 / 0 of 2 |
| Hibernation, AMD | 5 / 2 / 1 of 8 | 7 / 0 / 1 of 8 |
| **Hibernation, all** | **6 / 3 / 1 of 10** | **9 / 0 / 1 of 10** |
| Fast Startup, Intel | 2 / 0 / 0 of 2 | 3 / 0 / 1 of 4 |
| Fast Startup, AMD | 7 / 1 / 0 of 8 | 8 / 0 / 0 of 8 |
| **Fast Startup, all** | **9 / 1 / 0 of 10** | **11 / 0 / 1 of 12** |

**What may be pooled.** Within the matrix, the attempts of one order: one host, one
installation, one harness. Across runs the totals are a **list, not a sample**:

- the harness changed between runs (waits of 240 or 180 s; "no agent" was called
  a stall until 5.27; registers since 5.26);
- hosts, histories and installations differ, and before the matrix almost every host
  had one order only;
- the first two failures are why this matrix exists, so they cannot also
  answer its question.

Every stall so far had TUR's entry first: four of 20 power-ons against none of
22. Fisher's test on that would give one-sided p = 0.043. **It is not a
result**, for the reasons above, and no such pooling was planned. Without the
runs that raised the suspicion (up to 48674813843) it is three of 19 against
none of 18, p = 0.12. In the matrix alone, both kinds of power-on together, it
is two of 15 against none of 16, p = 0.23; that too was not planned.

**What this run rules out, and what it does not**

- *Ruled out:* that on this host TUR's entry first always, or mostly, prevents a
  resume (six of seven came back by Windows' own log).
- *Ruled out:* that attempts 9 and 15 hung in the firmware. If the entry matters,
  it does so through something the running Windows meets after the
  boot manager.
- *Ruled out as a general cause:* Intel hosts, or hibernation as opposed to Fast
  Startup. Both kinds of saved session have now stalled, on both vendors'
  hosts taken together.
- *Not ruled out:* that the order matters, by a little or by a lot. None of seven
  counted failures with Windows' entry first still allows a true rate up to 35 %
  (95 % confidence).
- *Not ruled out:* that chance placed all four stalls on one side.
- *Not known:* any way in which the entry could act.

**The predictions of 5.27**

| # | Verdict |
|---|---|
| M1 every `shutdown /h` leaves a verified image | **Held**, 15 of 15 |
| M2 every start goes through the entry put first | **Held**, in every start of the matrix, by the firmware's own line |
| M3 a cleaning start after a failure leaves an accepted disk | **Held**, four of four (8, 9, 11, and 15 before 16) |
| M4, and M5 for Intel hosts | **Not tested**: an AMD host |
| M5 for AMD hosts: the Fast Startup shutdown may hang | **It did not**, 16 of 16, so the hang of 5.21 is not a rule for AMD. One start from Fast Startup stalled (15), which M5 did not foresee |

**The state of the question.** *Does a resume from hibernation fail more often with
TUR's entry first?* **Not known.** The direction has been the same each time and the
numbers are too small.

*What it would take*, at the rate seen here and if Windows' entry never fails
(80 % power, one-sided 0.05, Fisher's test):

| If TUR's rate is | Needed per order | As runs of sixteen |
|---|---|---|
| 1 in 6 (counted hibernation resumes) | 39 counted (five failures against none) | about 6, because 13 of 16 attempts counted; about 12 runner hours |
| 2 in 15 (every power-on from a saved session, two per attempt) | 50 power-ons, 25 attempts | 4; about 8 runner hours |
| 1 in 6, and Windows' own 3 in 100 | 64 counted | about 10 |

With eight counted per order, the design of 5.27 had a chance of about 3 % to
show a true rate of one in six. It could only have shown a much larger one, such
as the two in three of the runs before it.

**Would another design decide it faster?** (Proposals; nothing is implemented.)

1. **Count every power-on from a saved session**, hibernation and Fast Startup, as
   planned beforehand. It doubles the yield of the same minutes. It assumes one
   cause for both; attempts 9 and 15 look alike, which is a reason and no proof.
2. **Repair the measurement first.** The agent reopens its port after a failed
   write; an attempt without an answer is classed by Windows' own log in the next
   start; a stop error gets its own outcome and turns the run red. Without this,
   every eighth attempt is lost.
3. **Look at the stall rather than count it.** Since the processors are in
   Windows' kernel, the useful questions at a stall are about interrupts and
   devices: QEMU's interrupt controller, disk controller and display state, taken
   twice, beside the same from a good resume. No guest memory is needed. One stall
   explained is worth more than thirty counted; at two in sixteen a run
   should show one.
4. **The firmware's debug log on every attempt** would decide little now: the stall
   lies after the firmware has handed over. It could still show whether the
   two entries leave different memory maps, which needs one start of each and
   no stall. It would need a debug build of the firmware.
5. **Hold the order (TUR's first) and vary one thing**, above all the
   entry's optional data, which Windows' entry has and the stand-in lacks
   (5.22's third arm). It tests a mechanism, but needs as many attempts as the
   order does. Only worth it after 3.

**Proposed next:** 2 and 3 in the harness, then one more run of the same sixteen
attempts with 1 as its rule, written down before it. It cannot decide the order by
itself. It can explain a stall if one comes, and settle whether the stop error
is specific to this host if it lands on another. Cost: about 120 runner minutes.
More repetitions only after that.

### 5.30 The second matrix: plan, written before the run

Written on 23 December 2026, after 5.29 and before any run of it. **Nothing in
this section is a result.** Its code has run with stand-ins only. The rules
that read Windows' log were also tried on the records of run 51242775389: they
find a resume in attempts 8 and 11, none in 9 and 15, and six separate stop
errors. That is a test of the code; it is not new evidence, and no count of
5.29 changes.

**The questions**

1. Does a power-on from a saved session (Fast Startup or hibernation) fail more
   often with TUR's stand-in entry first than with Windows' first?
2. Does a stop error follow a resume from hibernation more often with **Windows'**
   entry first? In run 51242775389 it was five of seven against one of five
   (p = 0.12), a comparison nobody had planned. Here it is planned.

The two are separate, each with its own limit of 0.05. If neither effect
exists, the chance that at least one of them still reaches its limit is just
under 10 %. Nothing else in the run is tested. The numbers of run 51242775389
are **not** added to the new ones.

**The design** is 5.27's: sixteen attempts, the orders alternating, the history
`fast-startup`, the same waits. This time **Windows' entry is first in attempt 1**,
so that in the two runs together each order has had both the odd and the even
places. Changed:

| Change | Why |
|---|---|
| The agent closes and reopens its serial port after a write that failed, after 1, 2, 4, 8, 16, then every 30 s, and sends the line again. The write limit is 20 s for a short line instead of 120. All of it is logged | Attempts 8 and 11: the port took nothing for 120 s |
| A **second serial port**, only in this phase and the final start after it. A second process of the same script listens there and opens its port afresh when the clock has jumped. The harness asks it when the first port has been silent for 75 s | A second way in, independent of the first process |
| An attempt with a silent agent is judged by Windows' log | The rule below |
| A stop error is recorded per attempt and makes the run red | Six went by unseen in a green run |
| At a stall, and once in every good resume, the state of the machine is read from QEMU | To see what a stalled Windows waits for |

*What there was to choose from for the second channel.* Windows brings the driver
for a standard serial port, and nothing has to be added. QEMU's guest agent is
not in the image and would need software from elsewhere. The network card is
cut off on purpose. If the fault lies in Windows' serial driver as a whole,
both ports may fail together; then the log still decides.

**What counts for question 1**

One entry per power-on, at most two per attempt: the first start from Fast
Startup and the resume from hibernation.

| Outcome | What makes it so | Counted as |
|---|---|---|
| resumed | The agent answers, on either port, and the **first** boot type Windows logged after the session was saved is 0x1 (Fast Startup) or 0x2 (hibernation) | resumed |
| resumed, agent silent | The rule below | resumed |
| fresh start | That first boot type is 0x0, whether the agent answers or the rule below finds it | not resumed |
| stalled | 5.27's definition, unchanged | not resumed |
| anything else | – | not counted |

A second start from Fast Startup, made after a recovery, only leads on to the
hibernation and is never counted. The first boot type decides, not the last,
because a Windows that resumed, crashed and restarted logs 0x0 after its 0x2.

**The rule for a silent agent.** Such a power-on counts only if **all** of this
holds:

1. It was not judged stalled, from what was seen before any key or button.
2. The next start (the cleaning or recovery start) could read Windows' System log.
3. After the moment the session was saved, by Windows' clock, that log has **at
   least two** boot types. Every start logs one, the reading start too, so a
   single one is the reading start's own and says nothing.
4. The first of them is the one this kind of resume logs (0x2 or 0x1), and no
   "operating system started" (Kernel-General 12) stands before it, so
   Windows' boot time had not changed. If it is 0x0, the power-on is a fresh
   start, and counts against its order.

If any of these is missing, it is not counted. The agent's own log is kept and
says why it was silent; it does not decide. A stalled power-on stays stalled even if
Windows had logged a resume, as in 48674813843.

**The test for question 1.** Fisher's exact test, one-sided for "TUR's entry first
fails more", limit 0.05, on up to 16 power-ons per order.

| Windows' entry first: failures of 16 | TUR's entry first: failures of 16 needed |
|---|---|
| 0 | 5 (p = 0.022); four give 0.051 |
| 1 | 6 (0.042) |
| 2 | 8 (0.027) |
| 3 | 9 |
| 4 | 10 |

A start from Fast Startup that fails has no hibernation after it, so that
order then has fewer than 16. Four failures against none therefore suffice if at
least one of them was at Fast Startup (4 of 15 against 0 of 16: 0.043). For the
same reason an attempt can hold only one failure, so no failure is counted twice.

At least **12 of 16 counted per order** are needed; with fewer, the phase is "not
done" and the run red. (This replaces 5.27's six of eight.) The hibernations alone
are shown beside it, as 5.27 counted them, and nothing is concluded from
them.

| Result | What it means |
|---|---|
| One-sided p ≤ 0.05 | On this host the order matters for power-ons from a saved session |
| The same in the other direction | Windows' entry first fails more: against the suspicion |
| No failure in 32 | On this host such a power-on fails less often than 9 % (95 % confidence). The stalls of 5.29 then belong to something this host does not have, or to chance |
| Anything else | Undetermined. A stall with Windows' entry first would show that TUR's entry is not needed for one, and would be the first |

**The test for question 2.** Counted are the attempts whose resume from hibernation
was "resumed" with an agent that answered. A stop error counts if it struck the
Windows that this resume had brought back. The test is Fisher's, one-sided for
"Windows' entry first more often", limit 0.05, at least six per order.

| TUR's entry first: stop errors of 8 | Windows' entry first: stop errors of 8 needed |
|---|---|
| 0 | 4 (p = 0.038) |
| 1 | 6 (0.020); five give 0.059 |
| 2 | 7 (0.020) |

| Result | What it means |
|---|---|
| p ≤ 0.05 | On this host the crash is more frequent with Windows' entry first |
| The same in the other direction | The opposite of what 5.29's numbers looked like |
| No stop error at all | On this host the rate is below 17 % (16 resumes, 95 % confidence). On another processor than the EPYC 9V74 that would point to the host, and not prove it |
| Anything else | The crash occurs here; whether the order matters is undetermined |

**What is read about a stop error.** Three records of Windows' event log:
WER-SystemErrorReporting 1001 (code, four parameters, report identifier),
Kernel-Power 41 (the same as numbers; 0 after a mere power cut) and Windows
Error Reporting 1001 of the kind BlueScreen (its fault bucket and signature).
**No dump file is opened**, not even its header: as far as is known here it has the same
code and parameters and no module name. A module's name and offset are kept only if the
fault bucket has them. That may need Microsoft's server, which the machine cannot
reach, so **"module: not logged" is the likely answer**. Also kept: whether the harness saw Windows
restart by itself. They are read in the start that restarted itself, in every
cleaning start and at the beginning of every attempt. A stop error at any other
place is listed and makes the run red too, but is not part of question 2.

**What is read from QEMU.** At a stall twice, five seconds apart, in
`stall-cpu-N.txt` and `stall-machine-N.txt`; in every good resume once, before
the shutdown, in `good-cpu.txt` and `good-machine.txt`:

- registers and local interrupt controllers of every processor, as before; the
  dozen instructions only at a stall, as before;
- the interrupt controllers and counts (`info pic`, `info irq`), and KVM's
  counters per processor (halts, wake-ups, interrupts injected);
- the disk (`info block`, `info blockstats`), the PCI devices with their
  windows (`info pci`), the device tree (`info qtree`, at most 500 lines);
- the size and hash of the picture on the display.

None of these commands prints the guest's memory. Each answer also passes a list
of allowed line forms, and what does not fit is dropped and counted. **What is
missing:** the stand-in PC's disk is NVMe, and QEMU's monitor shows nothing of
such a controller's queues. The counters say whether requests still complete; they
do not show a stuck one.

**What this run will not show**

- The cause of a stall. At best it shows what the processors, the interrupts and
  the disk were doing.
- A rate as low as last time's, by counting. The chance to reach the limit in question
  1, if Windows' entry never fails:

| True failure rate with TUR's entry first | 2 in 15 | 1 in 4 | 1 in 3 | 2 in 5 |
|---|---|---|---|---|
| Chance (16 per order) | 5 % | 37 % | 66 % | 83 % |

  For question 2, with the rates seen last time (5 in 7 and 1 in 5), it is 45 %.
  "Undetermined" is the likely answer to both, and would not mean "no effect".
- Anything about another processor model than the one the run gets, about a
  real PC, or about a TUR entry that does not point at Windows' own file.
- Whether the changes of this section play a part: a second serial port, a
  second small process in Windows, and the reading of a good resume just before the
  shutdown in which Windows crashed last time. All three are the same for both orders,
  so they do not favour one; but a different rate of crashes than last time could
  come from them as well as from the host.

**Predictions.** None on the two questions. (N1) No attempt is lost to a silent
agent: the second port answers, or the log decides. (N2) If a start stalls, its
processors are again halted at one place in Windows' kernel, or one of them is busy. (N3)
No module name is logged for a stop error. (N4) If the host is an AMD EPYC
9V74 again, stop errors come again, with the code 0x3B. For another host there
is no prediction.

**Time**, from run 51242775389's attempts, with these additions: 1 to 2 s for
each reading of the stop errors (up to 20 s more after a restart) and 1 to 2 s for
the state of a good resume (at most 15).

| One attempt | Seconds |
|---|---|
| Everything works | 234 |
| Windows crashes at the shutdown | 306 |
| The resume stalls, with the cleaning start | 542 |
| The start from Fast Startup stalls, with the cleaning start | 475 |
| The agent silent: the second port answers, or not | about 275, or 570 |

| Case | Attempts that fit | Minutes, with 2 for the setup |
|---|---|---|
| Everything works | 16 | 64 |
| As last time (six good, six crashes, two stalls, two silent) | 16 | 82 |
| Every one crashes | 16 | 84 |
| Every second one stalls, the others work | 16, just | 106 |
| Every second one stalls, the others crash | 14 (7 and 7) | 101 |
| Every one stalls | 11 (6 and 5) | 101 |

The limits stay: no attempt starts with less than 9 minutes left, attempts end 106
minutes after the phase's start, the phase by 110, the step at 120. In the last
row one order has too few and the run is red. The whole job took 117 minutes last
time and should take 95 to 125.

**The inputs:** `stage=experiment`, `terms_read=yes`,
`phases=install,native0,resume-matrix,final`, `budget_minutes=240`,
`install_minutes=45`, `matrix_attempts=16`, `matrix_first=windows`,
`matrix_history=fast-startup`. A red run is to be expected if the
crash comes back. It is then red for that reason, which the last step names, and the evidence is
complete.

### 5.31 The second matrix as it happened (run 51268409935, 23 December 2026)

Commit `bdb15ca`, the inputs of 5.30 (sixteen attempts, Windows' entry first in the
first). Job 06:44 to 08:58 UTC, 134 minutes (forecast 95 to 125), the matrix 100.1 of them.
Host: Intel Xeon 6975P-C, 4 processors, kernel 7.0.0-1018-aws, QEMU 8.2.2. No steal, at least
8.2 GiB of memory available, no alarming kernel line. Read from the artifact
`exp-dualrun-experiment` as untrusted data. The run was green. Inference is marked;
**unplanned** marks what 5.30 did not ask.

**In short.** By the rules fixed before the run, both questions are open: whether the order
matters is **undetermined** (5 of 13 power-ons failed with TUR's entry first, 3 of 14 with
Windows', p = 0.29), and for the stop error **too few resumed**. Two things are
known that were not:

- **TUR's entry first is not needed for a stall.** Three stalled with Windows' entry
  first (attempts 1, 5 and 15), the first ever seen there.
- **In five of the eight stalls Windows' clock interrupt had stopped arriving, and in four of
  these the interrupt controller's table was visibly wrong** (unplanned). That is a
  place to look for the cause, and it has no visible link to the boot entry.

**What is counted.** An attempt has two power-ons from a saved session: the start from Fast
Startup, and the resume from hibernation if the first one worked. An order has eight attempts,
so 16 power-ons at most, one fewer for each start from Fast Startup that failed.

| | Attempts | From Fast Startup: resumed, stalled | From hibernation: resumed, stalled | Power-ons counted | Failed |
|---|---|---|---|---|---|
| TUR's entry first | 8 | 5, 3 | 3, 2 | 8 + 5 = **13** | **5** |
| Windows' entry first | 8 | 6, 2 | 5, 1 | 8 + 6 = **14** | **3** |

That is the counting 5.30 prescribes. It was made again from the session files and from Windows' log
as later starts read it, and agrees in every attempt. No power-on was left out, none was a
fresh start, and every start went through the entry put first, by the firmware's own line.

| # | First entry | Start from Fast Startup | Resume from hibernation | Kind of stall | The shutdown after the resume |
|---|---|---|---|---|---|
| 1 | Windows' | **stalled** | – | B | – |
| 2 | TUR's | 0x1 | **stalled** | A | – |
| 3 | Windows' | 0x1 | 0x2 | – | 32.6 s |
| 4 | TUR's | 0x1 | 0x2 | – | 32.9 s |
| 5 | Windows' | **stalled** | – | B | – |
| 6 | TUR's | **stalled** | – | B | – |
| 7 | Windows' | 0x1 | 0x2 | – | 31.4 s |
| 8 | TUR's | 0x1 | 0x2 | – | **91.9 s** |
| 9 | Windows' | 0x1 | 0x2 | – | 32.0 s |
| 10 | TUR's | **stalled** | – | A | – |
| 11 | Windows' | 0x1 | 0x2 | – | **106.5 s** |
| 12 | TUR's | 0x1 | **stalled** | A | – |
| 13 | Windows' | 0x1 | 0x2 | – | **237.4 s**, after the power button |
| 14 | TUR's | **stalled** | – | A | – |
| 15 | Windows' | 0x1 | **stalled** | A | – |
| 16 | TUR's | 0x1 | 0x2 | – | 32.9 s |

**The reading by 5.30's rules**

*Question 1.* 13 and 14 counted; 12 of each are needed. One-sided p = 0.2928, the other
side 0.918: **undetermined**. 5.30 said beforehand that a stall with Windows' entry first "would
show that TUR's entry is not needed for one". There are three. This does not show that the
order has no influence. The hibernations alone (2 of 5 against 1 of 6) are shown and not
judged, as planned.

*Question 2.* No stop error in 5 resumed Windows with Windows' entry first and none in 3 with TUR's.
Six per order are needed: **nothing is concluded**. The line "below 17 %" of 5.30 was for 16 resumes
and does not apply; none in eight still allows a rate of 31 % (95 %
confidence). Every reading of the stop errors succeeded.

**The five failures at Fast Startup, and the three at hibernation**

The first matrix had one of the first kind (attempt 15 there) and one of the second. All eight
have in common:

- **Windows' kernel was in the machine, not the firmware.** All three processors were in the
  upper half of the address space, at privilege level 0, with the page tables at `1ae000`. The halted
  ones stood at an address ending in `0a950f` (the last 21 bits), as in 5.29.
  `boot_screen: firmware` describes the picture only: the firmware's last lines and one
  frame of the spinner, unchanged from about 8.5 s on.
- **It had stopped early.** The disk's last request was finished 4.2 to 5.3 s after the start.
  The saved image had been taken up (`WAKE`), but the resume element was still set; in all
  eight good resumes it was cleared.
- **Windows logged nothing for the power-on**: no boot type, no resume. The
  only boot type after the saved session is the next start's own.
- The second serial port was asked four times in each and never answered. A
  key and the power button for 90 s did nothing.

So Windows was loaded and its kernel had been entered, but it was not running in any useful sense.
What differs is what the processors did (the letters are the table's):

| | A: attempts 2, 10, 12, 14, 15 | B: attempts 1, 5, 6 | The eight good resumes, at 41 s |
|---|---|---|---|
| Processors | all three halted, both samples | two halted; one busy, interrupt 209 in service | mixed, working |
| QEMU's processor use | almost none | 1.0 processor | 1.6 to 2.0 processors |
| Interrupts counted on line 0 since the start | 14 to 316, **not one more in 5 s** | about 330,000, **1,700 more each second** | about 43,000 |
| Interrupts of the serial lines | none, or about 200 at the most | none | about 1,400 on the first |

**Line 0 is the clock.** It is the platform timer's line; it reaches the interrupt
controller (the I/O APIC) at pin 2, and Windows gives it vector 209. The local timers of the
processors are masked in every sample, good ones too. So this Windows on this
stand-in PC takes its clock from that one line. (That it is the HPET is an inference: an
unusual number of device-memory accesses, and a register holding that device's
frequency.)

- **Group A: the clock had stopped.** All processors were asleep and nothing was coming to wake them.
  The first row of the table in 5.25, "a lost interrupt or timer", describes this, and was
  written before any such sample existed.
- **Group B: the clock ran and nothing else did.** One processor did nothing but serve it. The
  controller's table looks right. In attempts 1 and 5 the harness wrote
  `processors_moved: false`, because a processor in a short loop counts as not moved; attempt
  6 is no different, only its samples fell on two places. The stall of 48697718409, on the
  same processor model with one processor at 99 %, looks like this group; its registers were not kept.

**The controller's table in group A** (unplanned). Good resumes always have the same
values: pin 2 (clock) vector 209, sent to one processor (1, 2 or 4); pin 3
(second serial port) vector 128; pin 4 (first serial port) vector 112.

| Attempt | Pin 2, the clock: upper and lower half | What is wrong with it |
|---|---|---|
| good | `0x01000000` / `0x000008d1` (or 02, 04) | – |
| 2 | `0x01000000` / `0x00000970` | It holds **pin 4's** value; pin 4 itself is still masked |
| 12 | `0x04000000` / `0x00000980` | It holds **pin 3's** value; pin 3 itself is still masked |
| 14 | `0x00000980` / `0x000008d1` | Pin 3's lower half stands in pin 2's **upper** half: sent to no processor; pin 3 is still masked |
| 15 | `0x000008d1` / `0x000008d1` | Its own lower half stands in its upper half, and in pin 3's too: both sent to no processor |
| 10 | `0x04000000` / `0x000008d1` | Nothing visible; the clock had stopped all the same |

In four of five, a value meant for one register stands in another. Such a controller is
written in two steps, first the register's number, then the value. Two writers at the same moment,
each changing the number under the other, would leave exactly this. **That is an
inference**: who wrote is not recorded. It could be Windows on two processors, or an
error in KVM or QEMU. It explains neither attempt 10 nor group B.

*The first matrix, looked at again.* Its two stalls (9 and 15) also had every processor
halted. In both, vector **0** was waiting at one processor, which 5.29 did not mention. No
device uses vector 0 in any good sample here, and a table entry whose lower half was
overwritten could produce it. The table itself was not recorded then. That fits the same fault on
an AMD host with one serial port; it does not prove it.

**The new instruments**

| Instrument | What it did |
|---|---|
| The agent reopens its port after a failed write | Used once in the logs that were kept: in attempt 7, about 5 s after the resume, the second port's process failed to write, reopened and sent the line 0.1 s later. The first port, whose silence made the two "x" of 5.29, never failed in those logs. **So there was no "x", but this run does not show that the repair removed them**: the case did not come up |
| The second serial port | Never needed: the first answered in every Windows that ran |
| Windows' log as the judge of a silent agent | **Never used.** All eight silent agents were in stalled starts, which the rule leaves alone |
| The reading of stop errors | Read each time; found none |
| The state from QEMU | Both samples at all eight stalls and one in all eight good resumes, without an error. It gave this run's main finding |

The second port may also have **played a part**. In attempts 12, 14 and 15 its line is involved in the
damage, and it did not exist in the first matrix. Attempt 2 involves only the first
port and the clock, so it is not the only way. The rate of stalls here must not be read as the rate of a PC without it.

**Not healthy either** (unplanned). Three of the eight resumed Windows needed 92, 107 and
237 s to shut down, the others 31 to 33 s. All that time about three processors were busy under "Shutting
down". Attempt 13 ended only after the power button. Windows logged a clean stop
for it and, at the next start, also an unexpected shutdown (EventLog 6008). `matrix.md` says "resumed" and no more.

**No stop error here, six of twelve in the first matrix**

That is a **difference between two runs, not a finding about processors**. Between them changed:
the processor (AMD EPYC 9V74, Intel Xeon 6975P-C), the cloud and its host kernel (Azure, AWS), which entry
came first in attempt 1, the installation (the same medium, installed anew), the second
serial port and its process, the reading of the machine's state just before the shutdown in
which Windows had crashed, and chance. The same holds for the stalls: 2 of 31 power-ons there, 8 of 27 here. On this processor
model, earlier runs had one stall in six power-ons.

**The predictions of 5.30**

| # | Verdict |
|---|---|
| N1 no attempt lost to a silent agent | **Held**, but untested: no running Windows was silent |
| N2 a stall shows processors halted at one place in the kernel, or one busy | **Held**: five and three |
| N3 no module name for a stop error | Not tested: no stop error |
| N4 stop errors again on an EPYC 9V74 | Not tested: another host |

**What the two matrices together show, and what they do not**

As a description only, without a test, since the runs differ as listed and 5.30 ruled out adding them:

| Failed of tried | First matrix | Second matrix | Together |
|---|---|---|---|
| TUR's entry first | 2 of 15 | 5 of 13 | 7 of 28 |
| Windows' entry first | 0 of 16 | 3 of 14 | 3 of 30 |

(The first matrix is counted by 5.30's rule: its two silent attempts were resumes by Windows' log.)

- **Shown:** a power-on from a saved session can stall with either entry first, so TUR's entry
  is not necessary for it (attempts 1, 5 and 15 here). With either entry most
  power-ons work. All ten stalls had Windows' kernel in memory.
- **Not shown:** that the order has no influence. The direction was the same in both matrices and neither
  could decide it.
- **Not shown:** why the table is wrong, what stops group B, what causes the stop error, or
  that any of this happens on a real PC. As far as is known here, a current PC gives Windows a
  processor-local clock, which does not pass through this controller. If so, the stalls may be a property of this stand-in
  machine.

**The next step**

5.29 advised explaining one stall rather than counting more. This run confirms that and makes it
concrete: **change the clock, not the entry.** (A proposal; nothing is implemented.)

1. *First, one short run* (`install,native0` with two extra starts; an estimated 30 to 40 minutes, no
   matrix). Offer the stand-in PC a clock that does not pass through the I/O APIC: a time-stamp counter
   declared constant (`invtsc`), which is nearer to a real PC, or else Hyper-V's timer, which
   TUR's guest sessions have already used. One look at the interrupt counts shows whether line 0
   then stays quiet. If it does not with either, step 2 is not worth running.
2. *Then one matrix of sixteen* that alternates the **clock**, with one entry order throughout and rules written
   before it. If about three in ten power-ons fail with the old clock and none with the new, sixteen
   of each find it with a chance of about 55 %. Only the new clock's column matters
   for TUR: if it has no stall, the question about the entry can be asked again on a machine without
   this fault. The table should then also be read once at about 15 s when the picture does not change.
3. More runs that alternate the entry are **not** advised before that. They would mostly count this fault.

### 5.32 The clock run: plan, written before the run

Written on 23 December 2026, after 5.31 and before any run of it. **Nothing in
this section is a result.** Its code has run with stand-ins only.

**The question.** Does another clock for the stand-in PC, or the absence of its second serial port,
avoid the stalls at the start from **Fast Startup**? That was the most frequent
failure of 5.31: 5 of 16. The hibernation is left out, so that more attempts fit.

**The hypotheses.** Both come from 5.31's look at eight stalls.

- (H-clock) The stalls need a clock whose interrupt passes through the I/O APIC (line 0, pin 2).
  In group A that line had stopped, in four of the five with a damaged entry in the controller's
  table. In group B it was the only thing still running.
- (H-port) The stalls need the second serial port. Its line was part of the damage in three stalls,
  and the first matrix, without it, had 1 stall in 16 starts from Fast Startup. It had another
  processor, cloud and host kernel too, so this is a hint and no more.

**The conditions**

| Condition | The clock | Serial ports |
|---|---|---|
| `today` | As in 5.31: nothing said about time, so Windows uses QEMU's HPET | 2 |
| `today-one-port` | The same | 1 |
| `hyperv` | The Hyper-V clock and its timers | 2 |
| `hyperv-one-port` | The same | 1 |

Each change is thus seen with and without the other, and every attempt serves both questions: 6 with
the change against 6 without. Everything else is the same: Windows, disk, the firmware's boot order (Windows' own
entry only; TUR's is not written), the processors, the memory.

*Why the Hyper-V clock.* QEMU's documentation says that some Windows versions fall back
"extensively" on the HPET, or on the real-time clock, when `hv-stimer` is missing (S13). Microsoft
describes these timers as belonging to each virtual processor, delivered as a message or an interrupt by the
hypervisor (S14); nothing in that path is the I/O APIC. Given are only `hv-stimer` and what the documentation says it requires
(`hv-vpindex`, `hv-synic`, `hv-time`), not the larger sets of TUR's guest sessions, so that a
difference belongs to the clock.

*Why not `invtsc`, which 5.31 put first.* It is nearer to a real PC. But Microsoft documents the
constant time-stamp counter as what Windows **reads the time from** (S15). No public statement was found that Windows then also takes its regular
**interrupt** from somewhere else. So it is only looked at: one cold start
before the attempts, with the interrupt counts read twice. It costs about 70 s, is not an attempt, and says
nothing about stalls. It can also be given as a condition (`invtsc`, `invtsc-one-port`) in a later run.

*Why not simply remove the HPET.* By the same documentation Windows then uses the real-time clock,
whose interrupt passes through the I/O APIC as well.

**One attempt.** A cold start; 15 s; the Fast Startup shutdown; the start from it; a full shutdown.
All of it, and the cleaning start after a stall, on the machine of the attempt's condition. A silent agent at the cold start ends the attempt: nothing is tried
twice. The order within each block of four changes so that
each condition takes each place at most once and never follows the same one twice inside the blocks.

**How many.** Twelve attempts, **three per condition**. That is what fits:

| Case | Seconds per attempt | Minutes for twelve, with 2.5 before them |
|---|---|---|
| All work | 136 | 30 |
| Two stall | 317 for each stall | 36 |
| Four stall (the rate of 5.31, no change helps) | | 42 |

(From the times of 5.31. A stall costs less than the 460 s there: the start is given up after 120 s
instead of 180, since good ones took 31 to 34 s, and the power button, which no stalled start
ever obeyed, gets 10 s instead of 90.) Sixteen attempts would take 39 to 54 minutes. The phase ends itself after 60.

**What counts**

| Outcome | What makes it so | Counted |
|---|---|---|
| stalled | The definition of 5.27, unchanged | as a stall |
| resumed | The agent answers and Windows' first boot type since is 0x1; or the agent is silent and the log says so (5.30's rule) | as no stall |
| fresh start | The same with 0x0 | as no stall, and shown apart |
| the Fast Startup shutdown failed, or anything else | – | not counted |

A condition's part is done with three counted of three; else the run is red. A condition that measures nothing twice in
a row is given up, so that it does not use the others' time.

**The first thing to read** is not a stall but the clock's line: its interrupts per second, over 15 s in every
cold start and 5 s in every return. The good resumes of 5.31 had about 1,000 a second. **Quiet** means less than 10 in every
reading.

**The rule for reading it.** Each change separately, 6 against 6, in this order:

| Result with the change | Without it | Reading |
|---|---|---|
| One stall or more | anything | The change **does not avoid** them. One is enough, however few attempts there were |
| None | fewer than 6 counted on a side | Nothing is concluded |
| None | none | This host did not show the fault. Nothing about the change |
| None in 6 | 1 to 3 of 6 | **Not refuted**, and not shown: chance alone gives 0.50, 0.23 and 0.09 |
| None in 6 | 4 or more of 6 | Avoids it on this host (Fisher, one-sided, p = 0.030 or less) |

The two comparisons use the same twelve attempts and are each made at 0.05. The numbers of 5.29 and 5.31 are not added.

**What makes the long alternating run (5.31, step 2) not worth doing**

1. The clock's line is **not quiet** with the Hyper-V clock: the setting then does not do what
   it was chosen for, whatever the stalls did.
2. **One stall** with the Hyper-V clock: it is then not the remedy. A long run could still find
   it rarer, but that would not give the entry-order question a machine without the fault.
3. (The other way) Four or more of six stall without it and none with it: the long run is then not
   needed. The entry order can be asked again on the new clock at once.

It is worth doing if the line is quiet, no start stalls with the new clock, and one to three stall
without it. If nothing stalls at all it stays undecided, and a repetition makes sense only on another
host. If no start stalls without the second port and some do with it, any longer run should first drop
that port, which 5.31 never needed.

**What so short a run can decide, and what not**

- *Whether the clock's line is quiet:* **yes**, with the first start. It does not depend on luck.
- *That a change does not help:* **mostly**. If a change makes no difference and the rate is that of 5.31,
  the chance to see at least one stall in its six starts is 89 %. If the true rate is lower, less: 51 % at one in nine, 32 % at the first matrix's one in
  sixteen.
- *That a change helps:* **hardly**. If the change removes every stall and the starts without it fail at 5.31's
  rate, the table's last row is reached with a chance of 8 % (22 % with sixteen attempts). If the other
  change removes them too, only three of the six can stall at all, and it cannot be reached. "Not refuted" is
  the best likely answer.
- *Which host it runs on* cannot be chosen. On one like the first matrix's, no stall in twelve has
  a chance of 46 %; at 5.31's rate, 1 %.
- *Anything about a real PC*, about the hibernation, about the entry order, or the cause of the damaged table: **no**.

A change that passes is thus a candidate, not a repair.

**Where it can go wrong.** No public statement was found on whether Windows offers Fast Startup when
it sees a Hyper-V clock on a machine that is not Hyper-V, and TUR's guest sessions do not show it: they run without
sleep states. If it does not, the attempts with `hyperv` say "Fast Startup shutdown failed", both conditions are given up after two each, and the
port is judged on `today` alone, with three against three: too few. The run would then have shown that this clock is
no way out. Without the second port, a silent agent can be judged only by Windows' log.

**Predictions.** (C1) With `today` the line fires about 1,000 times a second. (C2) With `hyperv` it is quiet.
(C3) With `invtsc` it is not quiet; this is a guess. (C4) At least one start with `today`'s clock stalls, if the host is
the Intel model of 5.31. None on whether a change helps.

**The inputs:** `stage=experiment`, `terms_read=yes`, `phases=install,native0,resume-matrix,final`,
`budget_minutes=240`, `install_minutes=45`, `matrix_attempts=12`,
`clock_conditions=today,hyperv-one-port,today-one-port,hyperv`. The files are `clock.json` and `clock.md`. Without
`clock_conditions` the workflow does what it did. The phase takes 30 to 42 minutes, the whole job 75 to 90: Windows has to be downloaded and
installed first, which took 31 minutes from the first check to the end of `native0` last time.

**Names corrected in the matrix's own files.** Seven things in the output of 5.31's run had a wrong or misleading
name. `matrix.py` run again on the evidence of both matrices gives the same counts, p-values and
readings; only names and columns differ.

| Before | Now |
|---|---|
| Fast Startup failures "not counted" | "counted in question 1's table, not in the table of the hibernations alone" |
| A column "of which the agent silent", which counted stalls | Two columns: stalled; resumed with a silent agent |
| `~` only for a stall at the hibernation | For every power-on without an answer. The line of 5.31's run now marks attempts 1, 5, 6, 10 and 14 too |
| `processors_moved: false` also for a processor busy in a short loop | Beside it, `processors` says for each: halted, running in a short loop, moved. The judgement "stalled" is unchanged |
| The agent's log cut to 3,000 characters, read only in cleaning starts | Whole (60 lines), in every attempt's first start and every resume that answered |
| "To agent" about 41 s for every resume, because the first question came at 40 s | First asked at 20 s, then about every 5; the column says "had answered by". These times are **not comparable** with those of 5.27 to 5.31 |
| No sign of a shutdown that took 237 s or needed the power button | Columns for the Fast Startup shutdown, the last shutdown and the power button |

## 6. Protected, layered, controlled by P@x

### 6.1 Protected: what TUR can do for a Windows that runs on top of it

| Superpower | Mechanism | Built here | Measured |
|---|---|---|---|
| "Try this installer; undo it if it goes wrong" | A protected session: the view read-only, writes to a qcow2 layer on TUR's side; discard deletes the layer | Yes | Discard after four ordinary sessions of a real Windows (5.12); a destructive session NOT RUN (5.4) |
| Ransomware-style damage contained | The same: nothing reaches the partitions until the person keeps the session. What is contained is the *disk*; files reached through a shared folder are not | Yes | NOT RUN (5.4) |
| A restore point before a Windows update, and a rollback of Windows itself | At commit, the blocks about to be overwritten are saved first (an undo record); `undo` writes them back | Yes | NOT RUN (5.4) |
| Windows will not start: explain and fix from outside | TUR keeps a copy and checksums of the person's own boot files (their files, on their computer: not redistribution); it can compare, restore one, rewrite the guest's firmware entry, read the boot configuration, and start Windows' own recovery environment inside the guest on a layer, keeping the repair only if Windows then starts | Copy, compare and restore: yes. The recovery environment on a layer: no | NOT RUN (5.4, the boot configuration case) |
| The disk checked from outside | The launcher's reader says clean, unclean, dirty or hibernated without starting anything. *Repair* of NTFS stays Windows' job (in the guest, on a layer if wanted); TUR ships no NTFS repair tool it trusts | Reader: yes | NOT RUN |

### 6.2 The hard constraint, exactly

**Whatever is not committed to the real partitions does not exist for a
native start of Windows.** So:

1. **One layer at most, and it never outlives the session's decision.** A
   protected session ends in *Keep* (commit) or *Throw away*. A new session
   is refused while a layer waits (070). There are no stacked or long-lived
   layers over a disk that also starts natively: a second, older layer would
   be invalid the moment the first is committed.
2. **A layer is bound to the disk's state.** At attach the launcher computes
   a token: a hash of the partition table, the first 8 KiB of every Windows
   partition, each NTFS journal's restart areas (they change at every mount
   by Windows) and the boot configuration. Commit is refused if the token no
   longer matches (072): Windows was started by itself, or the disk was
   changed, after the layer was opened. TUR's own writes to the volume do
   not always change the journal, so the storage service must invalidate the
   token itself whenever it mounts a Windows volume read/write.
3. **Restart into Windows with an open layer.** Proposed: `tur-dualboot
   restart-windows` refuses and offers Keep or Throw away. If the person
   starts Windows from the firmware's own menu instead, Windows starts from
   the disk as it was before the session; the layer is then stale and can
   only be thrown away, and TUR says so at its next start: "Windows was
   started by itself while changes were waiting; those changes cannot be
   applied any more." This is the honest cost of protection, and the reason
   protected sessions should end with an explicit choice, not linger.
4. **Commit is the one dangerous moment.** It copies the layer into the
   partitions; half-way through, the disk is in a state that never existed.
   The design makes it restartable (the undo record is complete and on disk
   before the first block is copied; copying the whole layer again gives the
   same result; a marker forbids any other use of the disk until it is
   finished), and the experiment kills it part-way and runs it again. What
   it cannot do is stop the person starting Windows from the firmware's menu
   during that window. Mitigations: commit at shutdown of the session while
   the person is told to wait (seconds to a minute for a typical session;
   measured in 5.4), keep the window short, and at the next start of TUR
   finish the commit before anything else. If Windows was started natively
   on a half-committed disk, TUR must not finish the commit (072) and must
   say plainly that Windows' own disk check is now the repair. Decision 3
   asks whether that residual risk is acceptable for "kept" sessions, or
   whether kept sessions should always be direct ones.
5. **A restore point is valid only until Windows next runs outside that
   chain.** Undo puts back old blocks; if Windows changed other blocks since
   (a native start, or a later session), the mix would be damage. The token
   enforces this: the experiment checks that undo is refused after a native
   start.

The alternative for restore points without the commit window, not built: an
undo journal *while running* (device-mapper's snapshot of an origin: writes
go straight to the disk, old blocks are copied aside first; rollback merges
them back). Every write then costs a copy, and merging has the same
interruption window, but only when the person asks for a rollback.

### 6.3 Layered: one vocabulary

Proposed for this route and for the `layers` spike (layered Wine prefixes),
so that the person meets one idea:

| Word | Here | In a Wine prefix (to be aligned with `layers`) |
|---|---|---|
| **Base** | Their Windows as it is on its partitions: the only thing a native start sees | The prefix template |
| **TUR's additions** | What TUR put *inside* the base with the person's approval: the agent, optional drivers. They are ordinary installed software in the base, listed by TUR, removable, and inert when Windows runs by itself. They are not a separate block layer, because nothing that must survive a native start can live outside the base | The runtime's own files |
| **Session layer** | The writes of one protected session, until Keep or Throw away | An application's or a session's changes |
| **Restore point** | The undo record of one commit; valid until the base next changes outside it | A snapshot of the prefix |
| **Keep / Throw away / Undo** | commit / discard / undo | The same words |

The difference to state in both places: a Wine prefix has one owner (TUR),
so its layers can be long-lived and stacked; a dual-run Windows has a second
owner (Windows itself, natively), so its layers cannot.

### 6.4 Controlled by P@x, safely

The policy engine and P@x live on the host, underneath Windows. A small TUR
agent inside the guest gives P@x the windows and controls (the helper of the
`winsee` spike; on real Windows it can use UI Automation in full, which the
`inwin` spike is measuring) and gives the seamless desktop its window list
(H5). The rule stands: **nothing P@x does bypasses the policy engine**, and
the agent holds no authority of its own: it answers only the host, over a
private channel, and every request passes the policy engine on the host
before it is sent. Nothing inside Windows is a trusted confirmation path
(ADR-0015).

What P@x could then do for the person's Windows from outside that no
assistant inside Windows can:

- **Explain and fix a Windows that will not start**: it reads the disk's
  state and the boot files' checksums without Windows running, compares them
  with the copy, and proposes one named repair.
- **Undo a bad change by rolling back a layer**, including a change that
  broke Windows' own recovery tools.
- **Operate applications under limits enforced below Windows**: a session it
  drives can be a protected one, with no network, with only a granted
  folder, and thrown away at the end, whatever the application or Windows
  does.
- **See what a session changed** before it is kept (the layer is a list of
  changed blocks; mapping them to files needs a reader of the layered
  volume, not built).

Action classes (ADR-0012's model; the numbers are a proposal for the policy
table, to be fixed there):

| Action on the guest | Class | Confirmation |
|---|---|---|
| Read the window list, read the disk's state, read the layer's size | 0 (observe) | none |
| Start an application the person has used; focus, move, minimise a window | 1 (reversible, in the session) | by grant |
| Type into or click in a Windows application; close a window with unsaved work; hand a USB device to the guest | 2 (acts for the person) | per grant or per action |
| Start a session; throw a layer away | 2 | per action: throwing away loses the session's work |
| Keep a layer (commit); undo; restore a boot file; shut Windows down while applications are open | 3 (changes the disk or Windows' boot) | a confirmation P@x cannot operate |
| Anything that sets a refusal aside | not available | — |

## 7. One seamless desktop (H5)

**All NOT RUN.** What the experiment does, and what is already known.

### 7.1 Where the edition allows it: RemoteApp through FreeRDP

Scenario `remoteapp` switches Remote Desktop and RemoteApp on with Windows'
documented settings (in a protected session that is thrown away, so the
evaluation Windows is left untouched), then starts two applications with
FreeRDP on a host desktop (Xvfb with openbox, **not KWin**) and records: one
host window per application window, their titles and whether each has an
icon; seconds to the first window; whether a resize from the host reaches
the guest's window and after how long (coarse: the agent's answer over a
serial line is in the number); clipboard both ways; a folder redirected by
the client both ways; and Windows' own file sharing reached from the host.
**Not measured here:** move and resize latency properly, multi-monitor,
HiDPI, drag and drop, audio, taskbar grouping, and all of it on KWin
(ADR-0015's acceptance tests). Windows 11 **Pro** is not available as an
evaluation; the result is for Enterprise.

Two things this route needs from the person's Windows that a purpose-built
guest did not: Remote Desktop must be switched on **in their Windows** (it
then also listens when Windows runs by itself: the firewall rule must be
limited to the private virtual link), and their account needs a password
Remote Desktop accepts (a PIN does not work; an account without a password
cannot connect). Both need the person's approval, once.

### 7.2 Where it does not (Home): TUR's own helper, nothing asked of Windows' licensing

Windows' Remote Desktop service is not patched, wrapped or replaced.
Scenario `seamless` runs TUR's helper in the guest (in this spike:
PowerShell and a small C# class compiled by Windows' own compiler; in the
product: the C helper of `winsee`) and shows, in pictures:

1. `1-guest-screen.png`: the guest's one screen with two overlapping
   application windows.
2. `2-cut-from-screen-*.png`: each window cut out of that screen by its
   rectangle: **what VirtualBox's seamless mode had to work with.** The
   lower window's picture contains the upper one; the hidden part is marked
   and its share recorded.
3. `3-own-content-*.png`: each window's own content, asked from Windows
   (`PrintWindow` with full-content rendering), hidden parts included, with
   the time each capture takes.
4. `4-host-desktop-two-windows.png`: two host windows showing them.
5. A click on the host's picture of the lower window routed to the guest
   through the virtual tablet: the window comes to the front; a menu opened
   and whether it is a top-level window of its own; one window closed and
   one minimised from outside; what a capture of a minimised window gives.

What is already clear without the run, to be confirmed or corrected by it:

| Problem | Why | Way out |
|---|---|---|
| Hidden content | The guest's one screen holds only what is visible | Per-window capture inside the guest: `PrintWindow` (polling, tens of milliseconds per window, some windows refuse), or the Windows Graphics Capture API (frames pushed per window, on the graphics card when there is one), or DWM thumbnails. H5(b)'s kill criterion is whether any of these gives the hidden part |
| Latency and animation | Capture, copy across the boundary, draw | Shared memory between guest and host instead of a serial line or a socket (an `ivshmem` device needs a driver in Windows; a virtual display's dma-buf does not exist without a virtio or passed-through card). **This is the open engineering question of the route**: without added drivers, frames travel over the network link |
| Menus, tooltips, drop-downs | They are separate top-level windows, often without a title, owned by another | Show each as a host popup positioned relative to its owner; the helper reports the owner |
| The guest's taskbar, desktop icons and wallpaper | They are windows too | Not shown; the helper hides the taskbar or reports its rectangle to be skipped |
| Stacking and focus | Two window managers | The host is the authority; the helper applies the host's order in the guest, and reports a guest-side change (a dialog raising itself) |
| Input | Pointer and keys must arrive at the right window | Absolute pointer through the virtual tablet after bringing the target to the front; the cost is a round trip before each first click |
| Secure desktop (UAC prompts, sign-in) | No capture API sees it | Shown from the guest's whole screen in a host window of its own, and said to be Windows' own prompt |

**What the sibling spike measured on real Windows** (`inwin`, pull request
132, GitHub's Windows runners; its report sections 5, 7.2 and 7.4; not
dualrun measurements, and not inside a guest):

| Question for this route | `inwin`'s answer | Consequence here |
|---|---|---|
| Does the agent see real applications' controls? | 151 of 151 listed controls, by UI Automation or the window tree (Edge 7/7, Chrome 7/7 page controls; Settings only through UI Automation); actions arrived in every kind of application (21/23, 23/25, 18/22 by runner), checked by an independent route | P@x's route into the person's Windows (the in-guest bridge) holds on real Windows, not only under Wine |
| What does the top-level window list cost? | 0.6–0.9 ms (2–3 ms with icons); window changes arrive as WinEvents in 0.3–9 ms; 100 of 100 changes brought an event | The seamless desktop can be **event-driven**, not polled |
| The channel | Messages on the 16550 serial port, pixels on the private link; a window read is 2–15 KB, an event about 60 bytes, a drag about 80 events/s (coalesce); Firefox and Chromium build their page tree on first request (read again after about 2 s) | Matches section 4.2's devices (serial port, e1000e link); no added driver |
| Carrying the desktop over | Everything about the person's desktop is readable from the disk except Start pins (the agent reads those with `Export-StartLayout`); icon positions decode to grid cells; a manifest is proposed (a drive letter only if its volume exists; default apps shown, never written back) | "The desktop looks like theirs" can be built from the disk while Windows is down |
| **The content of a covered window** (H5(b)'s kill criterion) | Void in its first run (43552339780); **second run: it works without Remote Desktop.** `PrintWindow` with `PW_RENDERFULLCONTENT` returned the full content of a covered window, identical to the window in front, for classic Win32, Settings (XAML), Edge (Chromium) and Explorer, on all three runners (0 % different on Server 2022; elsewhere the window's own picture still equal); 16–63 ms per 760×560 capture, by polling. A minimised window gives only its caption: restore it off screen or behind to capture. Not measured: the Windows Graphics Capture API, games or video, the Home edition | **H5(b)'s kill criterion is not met on real Windows** (on GitHub's runners, not yet inside a guest). The agent supplies each window's own pixels; the host need not cut windows out of the guest's one screen (the VirtualBox limit). Scenario `seamless` checks the same inside the guest |
| Elevated windows | The agent, at the person's normal level, cannot operate an elevated window: UI Automation sees 2 elements, typing, keys and closing are refused. It needs Windows' "UI access" right, which needs a signed agent | An elevated installer or settings dialog inside the person's Windows can be shown but not driven by P@x. **Owner decision: a code-signing identity for TUR's guest agent** (section 14) |

### 7.3 Around both routes

Windows applications in TUR's launcher (the Start menu's entries and icons,
read by the helper while the guest runs and cached; `inwin`'s formats when
it is down); "open with" (the file reaches the guest by its Windows path on
the same volume, no copy); notifications (the helper forwards Windows'
toasts to the host's notification service, class 0); and what P@x needs
(the same helper feeds it, section 6.4). All design; NOT RUN.

## 8. Where this sits in TUR

### 8.1 In the router

The last route for Windows applications and devices, after the catalogue's
answer, a re-hosted native runtime, Wine, and before "Restart into Windows":

| Situation | Route |
|---|---|
| The catalogue says Wine works, or the application re-hosts | As today |
| Wine is inadequate, and **the person has Windows installed on this computer** | Their own Windows, inside TUR (this route). The application is already installed there, with its licence and settings |
| The same, and the check-list refuses (hibernated, BitLocker without the key, no memory) | The refusal, with Restart into Windows as the other way |
| A device that needs its Windows driver | Handed to their Windows inside TUR (USB); other buses: Restart into Windows |
| No Windows on this computer | The purpose-built guest of ADR-0015, which needs the person's own licence and media |
| Games with anti-cheat, 3D, video editing | Proton, or Restart into Windows; never this route by default |

### 8.2 Relation to the planned guest for people without Windows

One manager (`tur-guest`), two kinds of guest. They share the display path,
the helper, the lifecycle and P@x's tools. They differ in the disk (the view
over real partitions and the root helper, against a qcow2 image), in the
devices (built-in drivers only, against virtio from the start), in identity
(the computer's own, against generated), and in what may be stored outside
Windows (nothing that must survive a native start, against anything). The
purpose-built guest can have long-lived snapshots; this one cannot (6.2).

### 8.3 What needs the person's approval

Once, at set-up: using their Windows inside TUR at all (after a page that
states the limits of "The experience"); turning Fast Startup off in Windows;
TUR keeping a copy of their boot files and, if they choose, their Windows
sign-in secret and BitLocker recovery key in the keyring; installing TUR's
helper in their Windows; later and separately, switching Remote Desktop on,
and installing optional drivers. Each session: nothing, unless the
check-list refuses. Each Keep, Undo and repair: a confirmation P@x cannot
operate.

## 9. Proposed decision text (for an ADR; the lead assigns the number)

> **Dual run: the person's installed Windows as a guest of TUR.** Where a
> computer has Windows installed beside TUR, `tur-guest` can start that
> installation as a KVM guest from its own partitions. (1) The guest is
> given a device-mapper view that maps Windows' partitions and nothing
> else; the partition table is a private copy; every other range has no
> mapping. The view is made by a root helper that does nothing else; QEMU
> runs as the user under libvirt's session instance. (2) Before every start
> a check-list reads the disk without mounting it and refuses, in plain
> words and with no override, when Windows is hibernated or was left by
> Fast Startup, when that cannot be established, when a Windows partition
> is in use, when the volume is locked by BitLocker and the person does not
> hold its recovery key, and when memory is short. (3) The guest uses only
> devices Windows has drivers for; nothing boot-critical is ever added to
> the person's Windows; its firmware offers no sleep states; TUR writes the
> guest's firmware boot entry and never the computer's. (4) A session is
> direct, or protected: on a layer that ends in Keep or Throw away. At most
> one layer exists; it and every restore point are bound to the disk's
> state and are refused once Windows has run outside them. (5) Windows'
> licensing and edition limits are not circumvented: no activation
> mechanism is touched, Remote Desktop is used only where the edition has
> it and is never patched, BitLocker is never bypassed. (6) Not released to
> users before the legal review of section 11 and before H1 and H2 have
> passed on real hardware.

Status to propose: **not yet**. The text is ready; the evidence (H1, H2) is
not: six round trips and one Fast Startup and one hibernation refusal, all
in virtual machines (sections 5.12, 5.16); H2's kills not run; nothing on
real hardware. Point (3) "TUR writes the guest's firmware boot entry and
never the computer's" holds for TUR, but Windows itself rewrote the
computer's entries after guest sessions (5.16); the decision needs a
sentence on how TUR keeps its own entry once that is measured (5.17).

## 10. Trial on the owner's own PC

**Do not start before the CI experiment has passed H1 and H2.** Then the
steps are ordered so that the first three cannot write to the disk.

Before anything: (a) a full image backup of the Windows disk to an external
drive with a tool the owner trusts, and a check that it can be restored;
(b) in Windows, create a recovery drive; (c) note whether "Device
encryption" or BitLocker is on (Settings, Privacy and security) and, if so,
save the recovery key; (d) in Windows, turn Fast Startup off (Control Panel,
Power options, "Choose what the power buttons do") and choose **Restart**.

TUR's image does not yet contain QEMU, OVMF or swtpm (ADR-0015 lists them as
to be added; this spike may not edit `image/`). Until it does, QEMU runs
from a Fedora 45 toolbox (`toolbox create`; inside: `dnf install
qemu-system-x86-core edk2-ovmf swtpm`); the root steps run on the host,
which has Python and `dmsetup`.

| Step | Command (from a checkout of this branch, in `tests/experiments/dualrun`) | Writes to the disk? | Stop if |
|---|---|---|---|
| 1 | `sudo ./tur-dualrun inspect /dev/nvme0n1 > inspect.json` (the device that holds Windows; check with `lsblk`) | No | It fails; send the file |
| 2 | `sudo ./tur-dualrun check /dev/nvme0n1 --mode protected` | No | Any refusal: do what it says. TUR's partition must be under `hide`, Windows' under `give` |
| 3 | A protected session: `sudo ./tur-dualrun attach /dev/nvme0n1 --state /var/lib/tur-dualrun --mode protected --overlay $HOME/dualrun/layer.qcow2 --owner $(id -u)`; then as the user `./tur-dualrun vars --session /var/lib/tur-dualrun/<name>/session.json --out $HOME/dualrun/vars.fd` and `./tur-dualrun identity > identity.json`; write `config.json` (the keys of `dualrunlib/qemu.py`: the firmware code file, `vars.fd`, 6 GiB, the layer as a qcow2 disk on NVMe or AHCI as the PC has, `display: gtk`, `no_sleep_states: true`, the identity) and `./tur-dualrun run --config config.json --run $HOME/dualrun/run` from the toolbox. Windows 10 appears in a window. Shut it down from its Start menu. Then `sudo ./tur-dualrun discard /dev/nvme0n1 --state /var/lib/tur-dualrun` | **No**: the view is read-only | Windows does not start: note what the screen says; discard; nothing was changed |
| 4 | Restart into Windows itself. It must start as always | — | It does not: this would contradict step 3's guarantee; restore the backup and report |
| 5 | Only with the backup of (a): a direct session (`--mode direct`, the disk in `config.json` is the view's device, format raw). Shut Windows down inside. `sudo ./tur-dualrun detach …` | **Yes** | The detach reports a partition-table change |
| 6 | Restart into Windows itself; run `chkdsk C: /scan`; look at Settings, Activation | — | Any error |

What to send back: `inspect.json` (it contains volume labels and partition
GUIDs, no file names or contents), what Windows showed about activation and
devices in steps 3 and 5, and the times. This would be the first Windows 10
result and the first on real firmware, a real TPM and, if present, real
BitLocker and an OEM key. The wrapper that turns step 3 into one command is
not written; the lead may prefer to wait for it.

## 11. Licence questions for the owner's lawyer

Nothing was built whose purpose is to defeat licensing. The questions:

1. **One instance, physical and virtual.** Microsoft's terms for Windows 11
   allow one instance per licence on one device, "whether that device is
   physical or virtual", and say that using the software on more than one
   virtual device needs a licence for each (ADR-0015's sources). Here the
   same installed instance runs alternately on the physical computer and in
   a virtual machine *on that same computer*, never both at once. Is that
   one device or two?
2. **OEM licences.** An OEM licence is tied to the computer it came with.
   Does running that installation in a virtual machine on that computer keep
   within it? Does carrying the computer's own SMBIOS identity, and its own
   embedded key table (`MSDM`), into that virtual machine change the answer?
   The launcher does not pass the key table until this is answered.
3. **Remote use.** The clauses ADR-0015 already flags (a device "accessed
   solely for remote use", remote access by the licensed user) for the
   Remote Desktop display path, here on the person's own installation.
4. **Windows 10** out of support: any term that restricts use in a virtual
   machine after the end of support.
5. **The evaluation in CI** (section 2): does "evaluation" cover an
   automated compatibility experiment run by a project on GitHub's hosted
   runners (2(a), 2(b), 2(c)(v), 5 and 14.d(ii) in section 2.1), and who
   accepts the terms when a workflow does? The owner, as licensee, accepted
   that reading on 16 November 2026 without Remote Desktop (2(d)(v)); the
   question stays open for the lawyer.
6. **The person's own boot files kept by TUR** on their own computer for
   repair: confirmed as not redistribution?

## 12. Effort

One session of design and writing; a second session read the licence terms (two `terms` runs) and took the synthetic job from 9 to 30 of 30 in three iterations (two fixes, one probe). On 9 and 10 December the harness was bounded, then rebuilt into phases after a lost runner (section 5.11), and the first complete run was written up (section 5.12); the second run's harness changes (5.15) and write-up (5.16, 5.17) followed the same day. Before that rebuild, about 6,100
lines: the launcher and its library (about 2,400), the synthetic tests
(about 640), the experiment with its guest scripts, the seamless-desktop
part and the summary (about 2,400), the workflow and CI helpers (about
500), the guest side (about 250), and the registration.

## 13. Limits, and what was not run

- **Two runs against Windows** (48592965021 and 48619184277, sections
  5.12 and 5.16): six round trips, one Windows build (the evaluation of
  Windows 11 Enterprise 26H2), an evaluation never activated (licence
  status 5 in every start), one Fast Startup shutdown and one hibernation,
  no fault injected into a guest. Every other claim about Windows'
  behaviour in this report is from a source or a design expectation, and
  is marked. Sections 5.14 and 5.16.2 list what the runs did not measure.
  The harness's scenarios `faults`, `layers`, `files`, `integration`,
  `seamless` and `savedstate` have still never run.
- **A resume from hibernation with TUR's stand-in entry first has failed in
  both runs that tried it** (sections 5.21 and 5.24), and worked in both
  runs with Windows' entry first; the cause is not known, and entry and host
  are not separated (added 23 December 2026).
  **Correction (later on 23 December 2026):** it has since worked once, in a
  third run (5.26): one success in three. The cause is still not known.
  **After the resume matrix (5.29):** over all runs, three stalls in ten resumes
  with TUR's entry first and none in ten with Windows'; still undetermined.
- **A Windows resumed from hibernation crashed at its next shutdown** in six of
  twelve cases on one AMD host (5.29, stop error 0x3B, with either entry first).
  The cause is not known.
- **The full shutdown after a resume from hibernation did not complete**
  once (section 5.16, anomaly 1) and the cause is not known; the harness
  neither kept the command's answer nor tried the power button. Until it
  is explained, a resumed Windows cannot be assumed to shut down when TUR
  asks.
- **Windows rewrites the computer's firmware boot entries** after guest
  sessions (section 5.16): renumbered once and duplicated once, its new
  entry put first in `BootOrder`. Whether that displaces TUR's own entry
  on a real PC is not measured; the stand-in PC had none.
- **Counts, not identities**: the runs kept how many devices Windows
  listed, not which; the 57/59 question and H3's comparison stay open.
- **"No repair" rests on Windows' own start records**, not on the screen:
  most starts answered before the first screen sample.
- **Not real hardware.** Both configurations of both runs are virtual
  machines on CI runners (two different host types, 5.16); "native" is
  the stand-in PC's configuration, with Secure Boot off (blank firmware
  variables) and a software TPM. Real firmware, a real
  TPM, real BitLocker sealing, OEM activation, a real graphics card, real
  storage controllers and their modes, real USB devices: NOT RUN until the
  owner's PC.
- **The three boot files are attributed** (section 5.16): BCD, BCD.LOG
  and BOOTSTAT.DAT change on every start, native or guest, and nothing
  else on the EFI system partition changed in 18 snapshots. That is one
  Windows build in virtual machines; a real PC's firmware and vendor files
  on the same partition were not part of it.
- **Windows 10: NOT RUN** and not runnable in CI lawfully. **Windows 11 Home
  and Pro: NOT RUN** (the evaluation is Enterprise); edition differences
  (Remote Desktop host, BitLocker management) are from Microsoft's
  documentation as cited in ADR-0015.
- **BitLocker: NOT RUN** beyond detecting its signature on a synthetic
  volume. A BitLocker scenario on virtual TPMs (enable it in the stand-in
  PC, start as guest, enter the recovery key, go back) is designed and not
  written.
- **Online activation: NOT RUN** (the guest has no Internet). The evaluation
  reports its own time-limited licence; how a retail or OEM digital licence
  reacts is not something an evaluation can show.
- **KWin and Wayland: NOT RUN.** The host desktop in H5 is Xvfb with
  openbox.
- **The partition-table shadow** reports a change and does not apply it.
  A Windows update that resizes its recovery partition inside a session
  would leave the real table behind the filesystem; this needs decision 6
  before unattended use.
- **Other disks.** A Windows with volumes on a second disk gets only the
  system disk in this prototype.
- **4K-native disks, dynamic disks, Storage Spaces, Intel RST/VMD modes**:
  not handled; the last is the likeliest real-world failure of H1 (Windows
  installed with the firmware in RAID/VMD mode has another boot driver) and
  the launcher does not yet detect it.
- **The token** does not see writes TUR itself makes through `ntfs3` without
  touching the journal; the storage service must invalidate it (6.2).
- **QEMU 8.2 on Ubuntu 24.04** is what CI runs, not Fedora 45's 11.1.

## 14. Decisions for the owner

1. **Microsoft's evaluation of Windows 11 Enterprise in CI: decided by the
   owner on 16 November 2026, "I accept, run on GitHub", without the Remote
   Desktop part** (section 2.1, which lists the paragraphs he was shown).
   It remains on the lawyer's list (section 11, question 5). What was put to
   him: The terms were read (section 2.1). They plainly allow
   evaluation and test use in a virtual machine, outside a live operating
   environment, for 90 days, and say nothing against benchmarks or
   automation. They do not plainly allow installing it on a hosted CI
   server that no person uses and that is reached only over a network
   (2(b), 2(c)(v)), Remote Desktop without a licensed user who physically
   uses the device (2(d)(v)), or running it unactivated (5). So the
   experiment was **not** dispatched. Choose one: (a) a self-hosted runner
   on the owner's own PC, or the section 10 trial (recommended: it is also
   the real test); (b) the owner, as licensee and after his lawyer if he
   wishes, accepts the hosted-runner reading and dispatches `exp-dualrun`
   with `stage=experiment, terms_read=yes` himself, optionally without the
   `remoteapp` scenario (`scenarios=` all but `remoteapp`) to stay clear of
   2(d)(v); (c) keep H1 to H10's Windows parts NOT RUN.
1a. **Writes outside Windows' partitions** are dropped (the `zero` target)
   instead of failed: **accepted by the lead** on the condition that they
   are never silent, now the design of section 3.2.1 (counted, reported at
   detach, recorded in TUR's history, a notice to the person). The
   self-healing service needs an entry point for another program's
   findings to take the record of 3.2.1 (its format is given there).
2. **Is the default session protected or direct?** Proposal: protected for
   the first sessions and for anything P@x drives; direct once the person
   has seen it work; always the person's choice.
3. **May a protected session be kept** (committed), given the window during
   which a native start would find a half-written disk (6.2, point 4)? The
   alternative: protected sessions are only ever thrown away, and work to be
   kept is done in direct sessions.
4. **Which desktop is the face**: (c) as recommended (TUR's desktop carrying
   their choices, the real Windows desktop one key away, the real desktop as
   the face only with a second graphics card)?
5. **Sign-in**: may TUR keep the Windows sign-in secret (and, if the person
   enters it, the BitLocker recovery key) in the person's keyring?
6. **A partition-table change made by Windows inside a session**: apply it
   to the real table after confirmation when it touches only Windows' own
   entries, or always refuse and send the person to a native start?
7. **The legal review** of section 11, before anything reaches a user.
7a. **A code-signing identity for TUR's guest agent** (from `inwin`): without
   Windows' "UI access" right, which needs a signed agent, P@x can show but
   not operate elevated windows in the person's Windows (section 7.2).
8. **The image**: QEMU, OVMF, swtpm and (for H5) FreeRDP's X11 client are
   needed in TUR's image for the owner's trial without a toolbox (ADR-0015
   already lists them); this spike could not edit `image/`.

## Sources

Read on 14 November 2026 unless noted.

| | |
|---|---|
| S1 | Microsoft Evaluation Center, Windows 11 Enterprise download: https://www.microsoft.com/en-us/evalcenter/download-windows-11-enterprise |
| S2 | Microsoft Evaluation Center, Windows 11 Enterprise: https://www.microsoft.com/en-us/evalcenter/evaluate-windows-11-enterprise |
| S3 | Microsoft licence terms index: https://www.microsoft.com/en-us/useterms |
| S4 | https://www.microsoft.com/en-us/evalcenter/download-windows-10-enterprise (301 to https://blogs.windows.com/windowsexperience/2024/10/31/how-to-prepare-for-windows-10-end-of-support-by-moving-to-windows-11-today/) |
| S5 | WSLg, README (architecture: Weston's RDP backend extended to remote applications, FreeRDP, `mstsc.exe`): https://github.com/microsoft/wslg |
| S6 | QEMU, "hw/nvme: add basic live migration support", v10, June 2026 (the emulated NVMe controller was not migratable before it; whether it is merged in QEMU 11.1 was not established): https://patchew.org/QEMU/20260611180842.6390-1-alexander@mihalicyn.com/ |
| S7 | QEMU, Hyper-V Dynamic Memory Protocol driver (`hv-balloon`), cover letter and source: https://patchwork.kernel.org/project/qemu-devel/cover/cover.1672878904.git.maciej.szmigiero@oracle.com |
| S8 | virt-firmware (`virt-fw-vars`), considered for the firmware entry and not used (the launcher writes edk2's variable format itself, as `tests/iso/efivars.py` reads it): https://gitlab.com/kraxel/virt-firmware |
| S9 | In this repository: ADR-0015 and `docs/architecture/windows-guest.md`; ADR-0007; `docs/architecture/storage.md` section 8 (what `ntfs3` does and does not check; ntfs-3g's hibernation and journal rules); pull request 112 (ADR-0029 as proposed there, `engine.sh`: TUR's partition is type `4f68bce3-…`, name "TUR"); `tests/iso/isovm.py` (OVMF and boot order) |
| S11 | Linux kernel, dm-flakey: `error_writes`: "All write I/O is failed with an error signalled. Read I/O is handled correctly." (designed for the ranges the guest must not have; replaced by `zero` because it fails cache flushes too, section 3.2): https://docs.kernel.org/admin-guide/device-mapper/dm-flakey.html |
| S12 | Microsoft, `shutdown`: `/hybrid` "Shuts down the device and prepares it for fast startup. This option must be used with the /s option"; `/h` hibernation (how the experiment produces each state): https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/shutdown |
| S10 | Microsoft, BCD WMI provider, `BcdBootMgrElementTypes`: `BcdBootMgrBoolean_AttemptResume` = 0x26000005, "Indicates that a resume operation should be attempted during a system restart"; `BcdBootMgrObject_ResumeObject` = 0x23000006: https://learn.microsoft.com/en-us/previous-versions/windows/desktop/bcd/bcdbootmgrelementtypes . That Windows sets the element when it hibernates or uses Fast Startup is the expectation the experiment measures on a real store |
| S13 | QEMU 8.2, Hyper-V enlightenments (`hv-stimer`: what it requires, and HPET or RTC without it; read 23 December 2026): https://qemu.googlesource.com/qemu/+/refs/tags/v8.2.0/docs/system/i386/hyperv.rst |
| S14 | Microsoft, Hypervisor Top Level Functional Specification, Timers (read 23 December 2026): https://learn.microsoft.com/en-us/virtualization/hyper-v-on-windows/tlfs/timers |
| S15 | Microsoft, Acquiring high-resolution time stamps (read 23 December 2026): https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps |
