<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Draft for docs/breakthroughs.md: the person's own Windows, started inside TUR

A proposal for the owner, not part of the site. **The owner decides whether
it goes on the page at all.** Nothing below is published until then.

What the result is: in six CI runs (48592965021, 48619184277,
48649937193, 48674813843, 48697718409 and 51222898415, 10, 11 and 23
December 2026), a Windows 11 installed on one virtual machine configuration
(standing in for a PC) was started from the same disk as TUR's guest, through TUR's view of the disk
with TUR's own partition hidden, and then started by itself again: sixteen
round trips in all, in the first four runs, fifteen of them the plan
registered before measuring (run three times), with no repair in either direction and with Windows'
own checks clean. The check-list refused a real Fast Startup shutdown and
a real hibernation. The third run found a risk: Windows moved TUR's own
boot entry from first to third in the virtual PC's firmware. The fourth
tested a remedy, which held for five round trips, and found a new open
point. The fifth and the sixth, meant to explain that point, made no round
trip, and it is still not explained.

What it is not: **a virtual-machine result** (both "PC" and guest are
QEMU/KVM virtual machines on a CI runner; nothing was run on a real
computer); a Windows that was **never activated** (licence status 5, no
grace, in every start), so it says nothing about activation; a Windows
**without BitLocker**, so it says nothing about a key sealed to a TPM; and
**not new as an idea**: starting an installed Windows from its real disk
in a virtual machine has been done for years (VMware Fusion and Parallels
with Boot Camp partitions, VirtualBox's raw disks, physical disks given to
QEMU/KVM). What TUR adds is narrower: the safety checks around it,
measured. No claim is made that those are new either.

Placement, if the owner wants it: a dated section like "Re-hosting", after
it and before "5. A system that heals itself", with no row in the table at
the top (it is not one of the five bets; it serves "Every application, one
desktop"). Every number is from runs 48592965021, 48619184277,
48649937193, 48674813843, 48697718409 and 51222898415 and
[the report](exp-dualrun-1.md), sections "Prior art", 5.12 to 5.26.

---

## Your own Windows, started inside TUR (December 2026)

Many people who try Linux keep Windows on the same computer for the few
programs that need it, and restart to reach them. TUR is testing whether it
can start **that same Windows installation** inside TUR, from its own
partitions, with its programs, files and settings, and leave it able to
start by itself afterwards.

**This is not a new idea.** VMware Fusion and Parallels started the
Windows of a Mac's Boot Camp partition as a virtual machine; VirtualBox can
give a virtual machine a physical disk or chosen partitions of it; Linux
users hand physical disks to QEMU/KVM. What TUR adds is the safety around
it: a check-list that refuses to start Windows when that could damage it
(for example when Windows is hibernated or was shut down with Fast
Startup), a view of the disk that gives Windows only its own partitions and
hides TUR's, a protected mode in which everything Windows writes goes to a
layer that can be thrown away, and checks on both sides of every round
trip.

What was shown ([report](reports/exp-dualrun-1.md)), in virtual machines
on a CI server:

- **Windows started as TUR's guest from the same disk, and by itself
  again, sixteen times.** Microsoft's Windows 11 Enterprise evaluation was
  installed unattended on a virtual "PC" (its own firmware, identity, TPM
  and NVMe disk). The same disk then started directly as TUR's guest: with
  another machine identity, and with the PC's identity carried over; with
  its own TPM, and without one; shut down from inside and with the power
  button. After every guest session Windows started by itself again, as
  fast as before or faster. All 32 starts of the round trips reached
  TUR's test agent.
- **Nothing was damaged that Windows' own checks could see.** Windows'
  disk check was clean in every guest session and at the end, and
  `chkdsk` found no problems; the same boot drivers in every start of the
  "PC"; drive letters and labels the same on both sides; TUR's partition
  byte for byte unchanged after every session; Windows wrote nothing
  outside its own partitions in any session where that was counted. In the
  third to sixth runs the screen was also read about every five seconds
  from the beginning of every start: no sample showed a repair or recovery
  screen.
- **The boot partition, checked after every start**: Windows changes the
  same three boot files on every start, guest or not, and nothing else.
- **The check-list said no when it must.** After a real Fast Startup
  shutdown and after a real hibernation it refused, by two independent
  signs (the hibernation in five runs, the Fast Startup shutdown in the
  four runs where Windows completed one). In the fifth run it also said no
  once when it should not have: Windows had shut down cleanly after a failed
  resume, and the check did not know the mark Windows leaves then. That is
  corrected; the sixth run made no wrong refusal, but Windows did not leave
  that mark in it, so the correction itself is still untested against
  Windows. Started anyway on a throw-away layer,
  Windows discarded its saved session, which is exactly what the refusal
  prevents; because the layer was thrown away, Windows then resumed its
  saved session by itself as if nothing had happened.

**A risk the experiment found, a remedy that held once, and a new open
point.** On a computer with TUR and Windows, TUR's boot entry is normally
first in the firmware's boot order, so the computer starts TUR. The third
run wrote such an entry into the virtual PC's firmware. A start of Windows
by itself left it alone. But after the first two round trips Windows had
written two entries of its own ahead of it, and from then on the virtual
PC started Windows, not the entry that stood for TUR. The likely reason,
inferred and not shown: the guest had a firmware store of its own that
did not match the PC's, and Windows wrote its own entry into whichever
store lacked it where it expected it.

The fourth run tested a remedy: the guest gets a copy of the PC's own boot
entries before every start, and Windows is started in it through a
one-time boot choice (`BootNext`) that does not change the boot order. In
that run TUR's entry **stayed first through five round trips and every
later start, and Windows wrote nothing into the PC's firmware.** That is a
measured result in virtual machines, once, with an entry that stands in
for TUR's but points at Windows' own boot manager; it is not yet shown for
a real TUR entry or a real PC.

The same run found something new and unexplained: with every start of the
virtual PC going through that stand-in entry, Windows' Fast Startup
shutdown never finished, and Windows resumed from hibernation but then
stalled. In the two earlier runs, where the PC started through Windows'
own entry, both worked. But the fourth run also ran on a different kind
of server processor, so the entry and the server could not be told apart.

The fifth run was designed to separate them and did so only in part. On the
earlier kind of processor, with the stand-in entry first, the Fast Startup
shutdown and the start after it worked, but the resume from hibernation
stalled again. The other half, the same steps with Windows' own entry first,
did not run, because of the wrong refusal described above.

The sixth run repeated it, on a third kind of processor. With the stand-in
entry first, everything worked, the resume from hibernation included. With
Windows' own entry first the Fast Startup shutdown worked, but then the
project's own test program inside Windows did not answer, though Windows
itself was running, and so the hibernation was not tried. Resuming from
hibernation has now worked in one of three attempts with the stand-in entry
first and in both attempts with Windows' own; that is too few to name a cause,
or to say that the entry has anything to do with it. Until that is known the
remedy is not recommended.

A seventh measuring run (51242775389, 23 December 2026) made sixteen such
attempts on one AMD machine, the two orders alternating. One of six counted
resumes failed with the stand-in entry first and none of seven with Windows'
own: still too few to say. It also found that a resumed Windows
is not always healthy: six of the twelve that came back crashed when
they were next asked to shut down, with either entry first. Why is not known.

An eighth run (51268409935, the same day) repeated the sixteen on an Intel
machine and counted every start from a saved session. Five of 13 failed with the
stand-in entry first and three of 14 with Windows' own: still undecided, but
**the stand-in entry is not needed for such a failure.** In five of the eight
failures Windows no longer received its clock interrupt. Why is not known, nor
whether it can happen outside this virtual machine. No Windows crashed
this time, among only eight that resumed.

**Limits, plainly.**

- Virtual machines only. Real computers differ exactly where this is hard:
  storage controllers and their modes, graphics, firmware quirks, vendor
  recovery partitions, and device encryption, which many Windows 11
  computers have switched on. The owner's own PC is the first real test.
- The evaluation copy of Windows was never activated, so this says nothing
  about what a change of machine identity does to activation on a real,
  activated Windows. No BitLocker was involved; Secure Boot was off.
- Without the remedy, starting Windows inside TUR changed which system the
  virtual PC started by default; with it, it did not, once, in virtual
  machines.
- The Fast Startup failure of the fourth run and the failed resumes of the
  fourth, fifth, seventh and eighth are not explained (see above).
- After a resume from hibernation in the third run, Windows was locked and
  refused to shut down when asked, and it did not obey the power button
  either; it had to be powered off. No guest session had touched the disk
  since. In the sixth run a guest at its lock screen did not obey the power
  button either; a forced shutdown from inside worked both times it was
  tried there, but in the seventh run a resumed Windows crashed and
  restarted after it in six of twelve cases. Why the button is not obeyed is not known.
- Carrying the PC's identity into the guest reached Windows as intended;
  it spared Windows only a pair of devices it would otherwise add once.
- Faults injected into a running guest, keeping a protected session, and
  files written on both sides: not yet run.
- Not in TUR's image, and not offered to anyone, before the legal review
  and before it has passed on real hardware.

**Next.** Find the cause of the failed resumes and of the crashes after
resuming, then test the remedy with an entry that
does not point at Windows' own file, then injected faults, keeping and undoing protected sessions, and
the owner's own PC.
