<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# What is left to do

The single list of everything TUR still has to finish, as of 11 December 2026.
It is kept up to date as work lands: when an item is done, it moves to the
"Done" log at the end with the pull request that did it.

How to read it: **built** means the code is written; **proven** means it ran
and passed in CI or on hardware. Most items below are built but not yet
proven, because CI was stopped from 16 November to 9 December 2026 (see
"CI budget").

## CI budget

GitHub restored Actions on 9 December 2026, after an analyst review of the
restriction of 16 November. GitHub's warning: "avoid bulk automated
near-continuous executions"; the restriction may be reinstated.

- The limits are in [AGENTS.md](../AGENTS.md), "Never overload GitHub": at
  most two agents pushing, about five runs queued or running, no pushes to
  retrigger CI.
- A pull request starts only cheap checks. Image builds, boot and VM tests,
  Windows suites, experiments and model downloads are started by hand, by
  the lead.
- Every item below that is "built, not proven" or "never run" still needs
  its run. They will be run one at a time.
- Used on 9 December 2026, the first day back: about 2.5 runner-hours in
  about 45 runs, most of them the short `gate` and `base-mirror` runs.
- On 10 December 2026: eight hand-started experiment runs, one at a time
  (wincli 1, windiff 4, dualrun 3), and three short dualrun lint runs. One
  lost its hosted runner (dualrun 48440550631, about 67 minutes, nothing
  kept, cause not known); the two dualrun runs after it completed. Later
  that day (UTC): dualrun 48646976259 (2 minutes; stopped in its checks
  before the download on a harness fault, fixed), dualrun experiment
  48649937193 (66 minutes), dualrun lint 48674064784, dualrun experiment
  48674813843 (started 23:41, 91 minutes), drvsynth 48669737812 (22
  minutes, capture failed), and the two rounds of pull-request checks of
  #139 (runs 48664602631 and 48670185625). No restriction or warning from
  GitHub.
- On 11 December 2026 so far (UTC): drvsynth 48690823437 (5 minutes) and
  48694464028 (3 minutes); `heal` on #117 (started 02:02, result not in);
  the pull-request checks of #117, two rounds of five workflows each. One
  hand-started heavy run at a time throughout, on both days; no restriction
  or warning from GitHub.

## Alpha 1: the build the owner installs (issue #134)

The owner will test only when it is done, on a **cloned disk** of his Windows
10 PC (Lenovo IdeaPad L340-17IRH: i5-9300H, 8 GB, GTX 1650). After he installs
it, the lead troubleshoots on that machine.

| Item | Pull request | State |
|---|---|---|
| Install TUR beside Windows on the same disk (free space), default system choice, Restart into Windows, uninstall, no drive letters for TUR's partitions | #112 | built; install job **proven** on a test disk; power-cut job found one window (fallback loader) — fix built, not proven |
| Offer shrinking Windows from the installer (refuses BitLocker, Fast Startup, dirty, too full) | #116 | built, never run |
| Desktop programs in the image (app centre, Settings, P@x window, P@x indicator) | #128 | image builds **proven**; boot pictures fix built, not proven |
| Windows applications on the installed system (Fedora's Wine, launcher entries) | #136 | image **proven** (+0.45 GB compressed); apps on the booted image not yet seen |
| P@x operates Windows applications (the bridge, tur-runtime, tur-pax-a11y; Qwen3-VL 4B as P@x's vision model) | #141 | built, never run |
| P@x companion on the bottom bar (the flame; never takes focus; steps aside over full screen) | #139 | **proven on its pull request**, not merged. Round 1 (run 48664602631): build, lint, unit tests, 377 of 377 pictures and the overlay's KWin tests in five arrangements passed; the companion's KWin tests 7 passed and 2 failed in each of four arrangements. Cause, from the trace: after a press the strip (anchored to the bottom edge) grows upward, KWin sends no pointer motion to a surface that grows under a still pointer, and Qt gave the next press at the old coordinates, inside the bubble instead of on the character; a person pressing twice without moving the mouse would hit it. Fixed in the product (`StripPointer`: a press, release or double click is shifted by the change of the strip's height since the pointer last moved), the failing test unchanged, a new unit test, the drag test's anchor check corrected. Round 2 (run 48670185625): everything green; the companion's KWin tests 9 of 9 in all four arrangements, the trace shows the press being moved in each; screenshots green with eight new reference pictures (low fuel, spending-limit bubble, suggestion bubble, quiet menu; dark and light); `gate` success. Not shown: the companion on a booted TUR image; real hardware |
| P@x voice: push-to-talk, spoken answers, live conversation (local free tier first; OpenAI Realtime, Gemini Live) | #145 | built, never run |
| Self-healing: a notice for every action, history, hand-off to the companion | #117 | **proven** before main moved; now merged with main (no conflicts); `heal.yml` uploads its evidence after each phase, has a host monitor and step limits; a pipefail fix in `reports.yml`. Pull-request checks: round 1 red in rust only for a one-line rustfmt patch (the Rust added in the rebase compiled and passed clippy and tests), applied; round 2 all green (`gate`: base-mirror, pax, reports, rust). VM test, hand-started 11 December 02:02 UTC: **heal: running, result not in**. Without #139 in the image, heal can show only the fallback to a desktop notification |
| P@x policy store and the two levels of confirmation | #113 | **proven** before main moved; rebased, not proven |
| Android runtime (tur-android, Waydroid, off until switched on) | #137 | first boot run: switch-on failed on an SELinux label — fix built, not proven |
| Re-hosting route (tur-rehost: Windows and Mac apps on their native runtimes) | #146 | built, never run |
| macOS route in Darling, installed by default and updated with the image | #147 | built, never run; first publish blocked until Darling's licences are read |
| Problem reports end to end ("report this", the person sends, one-command receiver, fixes come back) | #144 | built, never run |
| WinSCP launch fix in the Windows tests | #135 | built, never run |
| Your own Windows started inside TUR, protected, on one desktop | #131 (experiment) | 31 of 31 safety cases **proven**; a real Windows 11 (evaluation) started from its own partitions as TUR's guest and natively again, in virtual machines only: sixteen round trips over four runs (the registered five in each of runs 48619184277, 48649937193 and 48674813843; one in run 48592965021), none forced, 0 sectors written outside Windows' partitions, Windows' checks clean, a real Fast Startup shutdown and a real hibernation refused by the check-list. Run 48649937193: after guest sessions Windows wrote its own entry in front of a stand-in TUR boot entry in the stand-in PC's firmware (TUR's entry third of five; the PC then started Windows). Run 48674813843: a remedy (the guest's firmware store rebuilt from the PC's before every guest start, Windows started there through BootNext) kept TUR's entry at the head through every start; one run, and the stand-in entry points at Windows' own boot manager. Open: in that run's saved-state phase, on a different host, Windows' Fast Startup shutdown hung and its resume from hibernation stalled (cause not known; host and entry order confounded); the run that separates them is built, not run. Real hardware, activation, BitLocker and injected faults not run |
| Identity carried over from Windows (wallpaper, icons, pins, folders, C: stays C:) | #132 (experiment) and #131 | reading **proven** on real Windows; carrying over not built |
| Signed updates published and received | main | release path **proven** in rehearsal; first real publication never happened (main never green at the right moment) |
| One commit, everything green; the installer built from it; known-limits page; trial procedure | — | not started |

**What proving them will cost** (a survey of the fourteen Alpha 1 pull
requests above, from #112 to #135, on 10 December 2026): about 16
hand-started heavy runs (about 22 allowing one re-run for each of the six
never compiled), 18 to 30 runner-hours, to take every item from built to
proven. Only #139, #117 and #144 could progress without a CI script being
fixed beforehand. Nearly every other heavy workflow lacks step time limits,
writes its results only at the end and uploads once. Seven branches
conflict with main in one hunk each (the `on:` block of `boot.yml` or
`image.yml`). Six workflows exist only on their branches and may not be
startable by hand until they are on main (inferred, not checked). Two
pushes would by themselves exceed the run limit: #145 (about 15 runs) and
#147 (about 6).

## Asked for, not started

Features the owner asked for on 9 December 2026. Not part of Alpha 1 unless
he says so.

| Feature | Where it is designed | State |
|---|---|---|
| Ubuntu and Debian packages: opening a `.deb` installs it into a small copy of that system (a container), and the application appears on the desktop like any other | [desktop-experience.md](architecture/desktop-experience.md), section 8.7 | designed; no code. The catalogue recognises `.deb`; the installer has only the Flatpak and Windows routes. Toolbx is in the image but was never tried on TUR (report TUR-008: it may not accept TUR's system name) |
| The full Ubuntu ecosystem as one of TUR's ecosystems, beside Linux, Windows, macOS and Android | not designed | not started. First step: a design note that fixes the scope. The lead's reading, to be confirmed by the owner: `apt` repositories and PPAs, Snap and the Snap Store, software and install scripts that expect Ubuntu, kept up to date and removable without a trace, and offered in the application centre |

## Breakthroughs

Confirmed (details in [breakthroughs.md](breakthroughs.md)):

1. Windows USB drivers, including KMDF, run as sandboxed programs, never in the kernel.
   - **Its test needs the Wine pin.** The `windows-drivers` workflow on
     main is very likely broken today (inferred from the scripts, not run):
     its KMDF jobs put TUR's patched modules (the KMDF overlay), built from
     Wine 11.20's source, over Fedora 45's current Wine package, which has
     moved to 11.23; that mismatch made the driver host fault before any
     device could bind in drvsynth run 48669737812. Nothing in the
     repository pinned Wine's version. The fix is on `exp/drvsynth-bench`,
     not merged: Wine pinned to 11.20-1.fc45 (26 RPMs from Fedora's build
     system, Koji, with SHA-256 in a lock file, taken from the files as
     downloaded on 10 December, since Koji publishes none; cached)
     and a guard that stops before any session when the installed Wine and
     the overlay's version differ. Until it is merged and `windows-drivers`
     is run once, item 1 has no working test on main. Porting the patch
     queue to a newer Wine is separate, later work (not started).
2. Driver synthesis: a Linux driver written blind from recordings passed 18 of 18.
3. P@x reads and operates Windows applications: 172 of 172 controls, 37 of 37 actions; vision fallback up to 97%.
4. Re-hosting: 20 of 24 Electron apps from Windows packages and 20 of 24 from macOS packages.

Still open (hypotheses on [frontier.md](frontier.md)):

| Idea | Where | State |
|---|---|---|
| Your own Windows inside TUR (F7/F8) | #131, #132 | four complete runs on 10 and 11 December, all QEMU/KVM on CI runners (report sections 5.12 to 5.23): Windows 11 Enterprise Evaluation installed on a virtual machine standing in for a PC, the same disk then started as TUR's guest and natively again. **Sixteen round trips, 32 trip starts, all reaching the agent**, none forced, no refusal; 0 sectors written outside Windows' partitions in every direct session, TUR's partition unchanged, the same 45 boot-start drivers in every native start, only BCD, BCD.LOG and BOOTSTAT.DAT changed on the boot partition, `chkdsk` clean at the end of each run. Run 48592965021 (37 minutes): one round trip, four protected sessions started and discarded. Run 48619184277 (65 minutes, 5.16): the five registered round trips (generic identity and the PC's identity carried, one trip without a TPM, shutdown from inside and by the power button); a real Fast Startup shutdown and a real hibernation both refused by the check-list; started anyway on a throw-away layer, Windows discarded its saved session, and after the layer was dropped Windows by itself resumed it; four of its registered predictions did not hold. Run 48649937193 (commit e3cb988, 5.18): five of five again. A stand-in boot entry for TUR ("Fedora", pointing at Windows' own boot manager) was written at the head of the stand-in PC's firmware boot order and stayed there through a native control start. After the guest session of trip 1, the next native start (Windows itself) wrote a new "Windows Boot Manager" entry in front of it; after trip 2 TUR's entry was third of five, and from trip 2's native start on the stand-in PC started through Windows' entry (the firmware's own line on the screen shows which entry it loaded). Reading supported by two runs, not shown: Windows writes a new entry, in front, when the firmware it starts on lacks its entry at the number it last knew; TUR's guest store was a blank store with one entry. On a real PC this would mean the computer starts Windows instead of TUR after Windows was used as a guest: a measured risk in this setting. The same run explained the shutdown after a resume from hibernation: Windows answered exit 1271, "the machine is locked and cannot be shut down without the force option" (run 48619184277's identical symptom is only likely the same; its answer was not kept); the two devices behind 57 or 59 present are print queues, a matter of when the facts are read; of its ten registered predictions nine held and one held in part. Run 48674813843 (commit da2f50e, 5.21), the remedy, registered beforehand (5.19, 5.20): the guest's firmware store rebuilt before every guest start as a copy of the PC's boot entries and boot order, Windows started in the guest through BootNext, the guest run with -no-reboot, nothing written by TUR to the PC's firmware. TUR's entry stayed at the head of the four entries, with the same value, after every start through the final one; no start after the baseline changed any variable of the PC's store; every native start loaded TUR's entry and every guest start Windows' entry, BootNext consumed; Windows added no entry in the guest's store; five of five trips; no guest restarted itself. Five of six registered predictions held; the one about BCD's firmware display order did not hold as worded (it changed in trips 1 and 2, with the generic identity, and held from trip 3). The kill statement was not met. Limits: one run; the stand-in entry points at Windows' own boot manager (a real TUR entry points at TUR's loader; that arm has not been run); OVMF, not a PC's firmware. Verdicts: H1 and H8 **supported for this case**; H10 partly (its firmware-entry clause failed in run 48649937193 and held with the remedy); H2, H3, H4, H6 partly; nothing killed. **Open:** in run 48674813843's saved-state phase, on an AMD EPYC host (both earlier successful saved-state phases ran on Intel hosts, by then starting through Windows' own entry), the Fast Startup shutdown hung before Windows finished its image (power cut after 482 s) and, after a hibernation, Windows resumed (boot type 0x2 logged) and then stalled with a frozen screen until the power button. Host and "TUR's entry at the head" are confounded; cause not known. That run's starts were 19 to 39 % slower, the installation (which nothing of the remedy touches) 24 %. The locked-guest measurement (a guest at its lock screen, closed from outside) did not run (5.1 of 6 minutes left). **Next, built and registered, not run** (5.22, 5.23; commit 0d6aac3; unit suites 24, 12, 8 and 76 pass): one run that does the saved-state phase twice on the same runner, with TUR's entry at the head and then with Windows' entry at the head, screenshots every 30 s and QEMU's processor time per vCPU, to separate entry order from host; about 72 minutes if nothing hangs, about 92 if both passes hang, about 100 if the swap's safety net is needed too. Not measured: real hardware, activation (never activated, licence status 5 throughout), BitLocker, injected faults, keeping a protected session, files written on both sides. The earlier run 48440550631 lost its runner (cause not known; did not recur in the four complete runs since). Not new as an idea (VMware Fusion and Parallels with Boot Camp, VirtualBox raw disks, physical disks under QEMU/KVM). #132: see Alpha 1 |
| A Windows terminal judged by real Windows (F2) | #125 | measured again on 10 December (run 48457494579): main corpus 348 of 414 = 84.1 % (cmd 87.2, tools 75.5, PowerShell 87.2 %; 83.1 % in run 48379107269 and 73.4 % in run 48331062472, both 9 December); but on 60 commands written blind by another session of the same model (held-out set 2) 39 of 60 = 65.0 % (95 % interval 52.4 to 75.8 %), tools 56.2 %: there none of the three "supported" clauses holds. **Partly supported** (on set 2 only "not killed"); the corpus figure overstates what holds for unseen commands: TUR's layer adds 123 passes on the corpus, 5 on set 2. `2>nul` on a TUR command now works (bridge 20 of 20). Open: the PowerShell module breaks two lines plain PowerShell passes (a failure's status is not passed back); Wine's `cmd.exe` and tools (12 of set 2's 21 not passed); PowerShell for Windows under Wine still does not start; any further claim about generalisation needs a third, sealed held-out set written by someone other than the sessions that wrote the fixes. The report's own draft says this does not belong on the breakthroughs page |
| A compatibility layer that repairs itself (F3) | #124 | the fix loop ran four times, 9 and 10 December: Windows Server 2025 reports 3,734 checks, 503 differ under Wine 11.23 and Wine master, 65 causes, 18 new (30 %; kill criterion not met). A queue of six small Wine fixes (LGPL, kept in TUR's queue: Wine does not accept AI-written code), each with a conformance test and predictions written before the run. Run 48585448430: 15 checks that differed on master match Windows (7 causes), 0 check-level regressions, 19 of 19 predictions; five fixes passed every step, 0005 failed its Windows step on the runner's short temporary-folder name. Run 48603116245, with a long-form temporary folder: that step passes (kernel32 `file` on Windows 21 failures, none in added lines; predicted 21 or fewer), so six of six; again 15 checks, 0 regressions, 19 of 19; the cached Wine tree reused (34 s against 178 s). "Fixes a useful share at low cost" **not shown**: 5 of 18 new causes fixed plus half of a sixth, all small file-system and process behaviours chosen because they were tractable; locks and priority classes untouched; none reaches a user; one step of one random walk gets worse (the same one since run 48452232023); the agent's time not measured. Eight bug-report drafts for a person to file, six confirmed by a test |
| Layered Windows (one shared base, a layer per app) | #133 | both kill criteria did not fire: the registry rebase on 14 November, and on 9 December layers without privilege on Fedora 45's kernel 7.3.8, sandbox unchanged, case-folded drive C: included, with SELinux disabled (run 48337217039) and enforcing under Fedora's targeted policy (run 48362883308: the same results, every phase within about a second, no denial except two made on purpose); a layer costs 1 to 3 ms and 320 bytes against 12 to 15 s and 1,653 MB. Open: the image's own kernel (7.3.3), rebase, groups and the ten applications on 7.3, the sandbox without network, an application confined by an SELinux policy of its own (TUR has none); six decisions for the owner in the report's section 10 |
| An AI-built Mac compatibility layer on Darling (F9) | merged plan (#143) | planned; nothing run; odds ~35% for a simple AppKit form app |
| Driver synthesis, harder round (stage C) | merged (#122); bench and repeats on branch `exp/drvsynth-bench`, not merged | in preparation. A plan for a harder round exists and is deliberately not published until its trials end: several devices graded by difficulty, protocols derived from real open firmware with constants and layout changed by a seeded draw, repeated blind runs, pass rates rather than best runs, a device with a per-unit key as a leak detector. The bench now handles several devices: per-device manifests; sealed material committed only encrypted (gpg), its hash committed beforehand; public CI output for a sealed device limited to counts; a hand-off lint; batch scoring; a transcript audit script for solver sessions; the capture stops when the opening session reaches no device. A hole in the old bench closed (the reference driver had been copied where the candidate's user could run it); known remaining limit: drivers under test can read other processes' command lines on the runner. Run 48669737812: scoring reproduced stage B exactly on the rebuilt bench (reference 18 of 18, replay driver 0, almost-right driver 10, the stage B candidate 18), but the capture failed on the Wine version (see "Windows USB drivers" above). With the Wine pin, run 48690823437 (5 minutes): all ten sessions captured, 290 checks passed, 0 failed, scoring as before. Repeatability of stage B: three more blind sessions of Claude Fable 5.2, the stage B model (14.5, 19.8 and 14.9 minutes), each with only the stage B hand-off bundle, drivers committed unchanged before scoring; run 48694464028: **18 of 18 for each of the three**, so four of four blind sessions on this device pass every feature (reference 18, replay 0, almost-right 10 in the same run). Limits: the same device as stage B, whose protocol a model of the same family invented and whose sealed material is public; separation was audited (every tool call read; no call outside the trial directory, no network), not enforced; one session reported that titles of the operator's saved notes, one naming this project, were in its context. It measures repeatability on an easy device, nothing about harder ones |
| Android by translation (ATL) | merged (#120) | measured: 13 of 60; kept as an optional route |
| A universal bus between ecosystems; speed against Windows | frontier "next in line" | not started |

## Decisions and actions waiting for the owner

- [x] GitHub Actions: restored on 9 December 2026 (see "CI budget").
- [ ] Problem-report receiver: a small server (Nanode, about $5/month), a subdomain, a private repo, a fine-grained token — only after CI is green and a privacy review (#144, #75).
- [ ] Make the update package `ghcr.io/giorgiogiudice/tur` public after the first publication; later the Darling package too.
- [ ] A code-signing identity for TUR's Windows helper (needed to operate elevated windows inside Windows).
- [ ] A Windows-only USB device for the real driver test (optional).
- [ ] Lawyer's list: licence (noncommercial), branding/credit line, Windows evaluation on hosted runners, running the person's Windows as a guest, re-hosting proprietary apps and Electron's codecs, Darling's APSL code, microG, reverse engineering for driver synthesis, GPL-derived test devices for driver synthesis committed encrypted before their source is published, problem-report privacy statement.
- [ ] `DEEPSEEK_KEY` secret (optional) to test P@x with DeepSeek.
- [ ] Breakthroughs page: whether each draft entry goes on it (`docs/reports/exp-*-breakthrough-draft.md` on each experiment's branch): your own Windows (#131), the Wine fix loop (#124), layered Windows (#133); the Windows terminal draft (#125) itself says it does not belong there (65 % on unseen commands).
- [ ] Wine: whether a person files the eight bug-report drafts of #124 (`exp-windiff-bug-drafts.md`; six confirmed by a test; no patch attached, since Wine does not accept AI-written code).
- [ ] #131: the further run asked about here was made, twice (10 and 11 December): run 48649937193 measured Windows displacing a stand-in TUR entry in the stand-in PC's firmware, and run 48674813843 showed a remedy that kept TUR's entry at the head (one run, virtual machines, the stand-in entry pointing at Windows' own boot manager). Whether to spend the separating run of report section 5.23 (built, not run; about 72 to 100 minutes) to tell whether TUR's entry order or the host caused the saved-state failures. Only after that, the arm with a TUR entry that points at a loader other than Windows' own (report section 5.22); then injected faults and kept protected sessions, one run each.
- [ ] #139, the companion: whether to merge it (proven on its pull request; not on a booted TUR image). Merging the cheaply proven pull requests before the next boot run lets one later boot run on main cover several items.
- [ ] Driver synthesis, stage C: how strictly the blind solvers are isolated for the new devices: audited only, as now; enforced on the development server with a separate user, which costs memory on a small production machine and needs model credentials there; or enforced on GitHub runners, which needs a model API key as a repository secret.
- [ ] Driver synthesis, stage C (for the lawyer's list): whether a GPL-derived test device may be committed encrypted to the public repository before its source is published at the end of the trials. Until this is decided, only the BSD-derived device is built.
- [ ] Whether the pull request for `exp/drvsynth-bench` should be opened and merged now: it carries the Wine pin that the `windows-drivers` workflow needs (see "Windows USB drivers" above).
- [ ] #133, layered Windows (report section 10): layers by default or behind an option; the new base updated or fresh; the conflict policy; who puts applications in one group; a base in the image; case folding.
- [ ] #125: whether to take the Windows terminal further; if so, a third held-out set, sealed before any fix made from set 2 and written by someone who has seen no implementation or result (report section 18.10).

## Smaller follow-ups

Tracked as GitHub issues: #12, #14, #16, #19, #21, #24, #28, #30, #32, #33,
#38, #40, #41, #43, #46, #48, #51, #57, #59, #62, #64, #66, #67, #72, #74, #75,
#76, #77, #91, #92, #95, #97, #98, #99, #103, #106, #130, and the vision issue
#2.

## Done log

Recent, newest first: #143 Mac layer plan · #142 re-hosting on the README ·
#123 re-hosting experiment · #140, #138 breakthroughs on the README · #126
P@x on Windows apps · #122 driver synthesis · #120 Android experiment · #121
WinSCP · #111 mirror every pinned image · #110 P@x grants and lists · #115
release never waits on a runner · #108 self-healing · #107 local AI and app
installs in the image · #105/#118 release key · #104 breakthroughs page ·
#102 P@x window · #96 KMDF drivers · #78 signed updates.
