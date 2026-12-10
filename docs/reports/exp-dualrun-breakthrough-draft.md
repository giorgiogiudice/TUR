<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Draft for docs/breakthroughs.md: the person's own Windows, started inside TUR

A proposal for the owner, not part of the site. **The owner decides whether
it goes on the page at all.**

What the result is: in one CI run (48592965021, 10 December 2026), a
Windows 11 installed on one virtual machine configuration (standing in for
a PC) was started from the same disk as TUR's guest, through TUR's view of
the disk with TUR's own partition hidden, and then started by itself
again, with no repair and with Windows' own checks clean.

What it is not: **a virtual-machine result** (both "PC" and guest are
QEMU/KVM virtual machines on a CI runner; nothing was run on a real
computer); **one round trip**, not the five registered; a Windows that was
**never activated**, so it says nothing about activation; a Windows that
was always fully shut down, never hibernated or left by Fast Startup; and
**not new as an idea**: starting an installed Windows from its real disk
in a virtual machine has been done for years (VMware Fusion and Parallels
with Boot Camp, VirtualBox's raw disks, physical disks given to QEMU/KVM).

Placement, if the owner wants it: a dated section like "Re-hosting", after
it and before "5. A system that heals itself", with no row in the table at
the top (it is not one of the five bets; it serves "Every application, one
desktop"). Every number is from run 48592965021 and
[the report](exp-dualrun-1.md), sections "Prior art" and 5.11 to 5.15.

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
  again.** Microsoft's Windows 11 Enterprise evaluation was installed
  unattended on a virtual "PC" (its own firmware, identity, TPM and NVMe
  disk). The same disk then started as TUR's guest, with another machine
  identity, another disk serial and its own TPM, in 41 seconds, and shut
  down cleanly. Windows then started by itself twice more, as fast as or
  faster than before.
- **Nothing was damaged that Windows' own checks could see.** Windows'
  disk check and `chkdsk` found no problems; the same boot drivers as
  before; both volumes clean; drive letters and labels the same on both
  sides; TUR's partition byte for byte unchanged; Windows did not touch the
  partition table.
- **Protected sessions were thrown away cleanly**, four times (two sets of
  Hyper-V features, a different disk controller, Secure Boot enforced with
  Microsoft's keys): each started in about 21 to 24 seconds, and in none of
  them did Windows write anything outside its own partitions.

**Limits, plainly.**

- Virtual machines only. Real computers differ exactly where this is hard:
  storage controllers and their modes, graphics, firmware quirks, vendor
  recovery partitions, and device encryption, which many Windows 11
  computers have switched on. The owner's own PC is the first real test.
- One round trip. The plan registered before measuring asks for at least
  five.
- The evaluation copy of Windows was never activated, so this says nothing
  about what a change of machine identity does to activation on a real,
  activated Windows.
- No Windows was hibernated or shut down with Fast Startup, which is the
  case the check-list exists to refuse. That refusal is tested only on
  test volumes so far.
- Three of Windows' boot files changed between the first and the last
  check. Windows is expected to change such files whenever it starts, but
  the run cannot yet say which start changed them, the guest's or one of
  the ordinary ones.
- At the end of the installation, before any of this, Windows restarted
  when asked to shut down and had to be powered off. Why is not known.
- Not in TUR's image, and not offered to anyone, before the legal review
  and before it has passed on real hardware.

**Next.** A run with five round trips, with the computer's identity carried
over, and with Windows put into Fast Startup and hibernation to see the
check-list refuse it; then injected faults, keeping and undoing protected
sessions, and the owner's own PC.
