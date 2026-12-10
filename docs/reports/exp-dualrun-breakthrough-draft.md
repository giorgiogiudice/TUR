<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Draft for docs/breakthroughs.md: the person's own Windows, started inside TUR

A proposal for the owner, not part of the site. **The owner decides whether
it goes on the page at all.** Nothing below is published until then.

What the result is: in two CI runs (48592965021 and 48619184277, 10
December 2026), a Windows 11 installed on one virtual machine configuration
(standing in for a PC) was started from the same disk as TUR's guest,
through TUR's view of the disk with TUR's own partition hidden, and then
started by itself again: six round trips in all, five of them the plan
registered before measuring, with no repair in either direction and with
Windows' own checks clean. The check-list refused a real Fast Startup
shutdown and a real hibernation.

What it is not: **a virtual-machine result** (both "PC" and guest are
QEMU/KVM virtual machines on a CI runner; nothing was run on a real
computer); a Windows that was **never activated** (licence status 5, no
grace, in every start), so it says nothing about activation; a Windows
**without BitLocker**, so it says nothing about a key sealed to a TPM; and
**not new as an idea**: starting an installed Windows from its real disk
in a virtual machine has been done for years (VMware Fusion and Parallels
with Boot Camp partitions, VirtualBox's raw disks, physical disks given to
QEMU/KVM). What is new is narrower: the safety checks around it, measured.

Placement, if the owner wants it: a dated section like "Re-hosting", after
it and before "5. A system that heals itself", with no row in the table at
the top (it is not one of the five bets; it serves "Every application, one
desktop"). Every number is from runs 48592965021 and 48619184277 and
[the report](exp-dualrun-1.md), sections "Prior art", 5.12 to 5.17.

---

## Your own Windows, started inside TUR (10 December 2026)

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
  again, six times.** Microsoft's Windows 11 Enterprise evaluation was
  installed unattended on a virtual "PC" (its own firmware, identity, TPM
  and NVMe disk). The same disk then started directly as TUR's guest: with
  another machine identity, and with the PC's identity carried over; with
  its own TPM, and once with none; shut down from inside and with the power
  button. After every guest session Windows started by itself again, as
  fast as before or faster.
- **Nothing was damaged that Windows' own checks could see.** Windows'
  disk check was clean in every guest session and at the end, and
  `chkdsk` found no problems; the same boot drivers in every start of the
  "PC"; drive letters and labels the same on both sides; TUR's partition
  byte for byte unchanged after every session; Windows wrote nothing
  outside its own partitions in any session where that was counted.
- **The boot partition, checked after every start**: Windows changes the
  same three boot files on every start, guest or not, and nothing else.
- **The check-list said no when it must.** After a real Fast Startup
  shutdown and after a real hibernation it refused, by two independent
  signs. Started anyway on a throw-away layer, Windows discarded its saved
  session, which is exactly what the refusal prevents; because the layer
  was thrown away, Windows then resumed its saved session by itself as if
  nothing had happened.

**Limits, plainly.**

- Virtual machines only. Real computers differ exactly where this is hard:
  storage controllers and their modes, graphics, firmware quirks, vendor
  recovery partitions, and device encryption, which many Windows 11
  computers have switched on. The owner's own PC is the first real test.
- The evaluation copy of Windows was never activated, so this says nothing
  about what a change of machine identity does to activation on a real,
  activated Windows. No BitLocker was involved.
- After a resume from hibernation, Windows did not shut down when asked
  and had to be powered off; no guest session had touched the disk since.
  Why is not known yet.
- Windows rewrote the virtual PC's firmware boot entries after the first
  two guest sessions and left a duplicate entry. It did no harm here, but
  on a real PC it could move TUR's own boot entry; that is not yet
  measured.
- Carrying the PC's identity into the guest reached Windows as intended;
  whether it makes Windows notice fewer changes is not established.
- Faults injected into a running guest, keeping a protected session, and
  files written on both sides: not yet run.
- Not in TUR's image, and not offered to anyone, before the legal review
  and before it has passed on real hardware.

**Next.** Measure whether Windows displaces TUR's own boot entry, find out
why the shutdown after a resume did not complete, then injected faults,
keeping and undoing protected sessions, and the owner's own PC.
