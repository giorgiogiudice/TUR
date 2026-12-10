<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# What is left to do

The single list of everything TUR still has to finish, as of 10 December 2026.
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
  kept, cause not known); the two dualrun runs after it completed. No
  restriction or warning from GitHub.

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
| P@x companion on the bottom bar (the flame; never takes focus; steps aside over full screen) | #139 | 61 of 62 tests and KWin checks **proven**; 3 fixes built, not proven |
| P@x voice: push-to-talk, spoken answers, live conversation (local free tier first; OpenAI Realtime, Gemini Live) | #145 | built, never run |
| Self-healing: a notice for every action, history, hand-off to the companion | #117 | **proven** before main moved; rebased, rust not proven |
| P@x policy store and the two levels of confirmation | #113 | **proven** before main moved; rebased, not proven |
| Android runtime (tur-android, Waydroid, off until switched on) | #137 | first boot run: switch-on failed on an SELinux label — fix built, not proven |
| Re-hosting route (tur-rehost: Windows and Mac apps on their native runtimes) | #146 | built, never run |
| macOS route in Darling, installed by default and updated with the image | #147 | built, never run; first publish blocked until Darling's licences are read |
| Problem reports end to end ("report this", the person sends, one-command receiver, fixes come back) | #144 | built, never run |
| WinSCP launch fix in the Windows tests | #135 | built, never run |
| Your own Windows started inside TUR, protected, on one desktop | #131 (experiment) | 31 of 31 safety cases **proven**; a real Windows 11 (evaluation) started from its own partitions as TUR's guest and natively again, in virtual machines only: the five registered round trips in run 48619184277 (one more in run 48592965021), Windows' checks clean, a real Fast Startup shutdown and a real hibernation refused by the check-list; open: Windows did not shut down after a resume from hibernation (cause not known), and it left a duplicate entry in the stand-in PC's firmware; real hardware, activation, BitLocker and injected faults not run |
| Identity carried over from Windows (wallpaper, icons, pins, folders, C: stays C:) | #132 (experiment) and #131 | reading **proven** on real Windows; carrying over not built |
| Signed updates published and received | main | release path **proven** in rehearsal; first real publication never happened (main never green at the right moment) |
| One commit, everything green; the installer built from it; known-limits page; trial procedure | — | not started |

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
2. Driver synthesis: a Linux driver written blind from recordings passed 18 of 18.
3. P@x reads and operates Windows applications: 172 of 172 controls, 37 of 37 actions; vision fallback up to 97%.
4. Re-hosting: 20 of 24 Electron apps from Windows packages and 20 of 24 from macOS packages.

Still open (hypotheses on [frontier.md](frontier.md)):

| Idea | Where | State |
|---|---|---|
| Your own Windows inside TUR (F7/F8) | #131, #132 | two complete runs on 10 December, all QEMU/KVM on a CI runner (report sections 5.12 to 5.17). Run 48592965021 (37 minutes): Windows 11 Enterprise Evaluation installed on a virtual machine standing in for a PC, the same disk started once as TUR's guest and natively again; four protected sessions started and were discarded. Run 48619184277 (65 minutes, nine phases): **the five registered round trips**, ten starts, none forced, no refusal (guest 65.7, 24.3, 23.4, 23.4, 20.3 s to the agent; native 42.7 to 48.8 s); generic identity and the PC's identity carried, one trip without a TPM, shutdown from inside and by the power button; 0 sectors written outside Windows' partitions in every direct session, TUR's partition unchanged, the 45 boot-start drivers of every native start identical, `chkdsk` clean at the end. The control for the first run's open point: BCD, BCD.LOG and BOOTSTAT.DAT change after every start, native too, and no other file of the boot partition changed in 18 snapshots. A real Fast Startup shutdown and a real hibernation were both refused by the check-list; started anyway on a throw-away layer, Windows discarded its saved session, and after the layer was dropped Windows by itself resumed it. Verdicts: H1 and H8 **supported for this case**; H2 partly (refusal and isolation; kills of a running guest not measured); H3, H4, H6, H10 partly; nothing killed. Four of the registered predictions did not hold (trip 1's start time, two about firmware variables, "states ends fully shut down"). Open: after the resume from hibernation Windows did not shut down when asked and was powered off after 421 s (no guest session had written to the disk; cause not known; Windows started and checked clean afterwards); Windows rewrote the stand-in PC's firmware boot entries after the first two guest sessions and left a duplicate, which on a real PC could move TUR's own entry (not measured); 57 or 59 devices present on native starts, not explained; "no repair screens" rests on Windows' own log, the screen was sampled in 2 of 17 starts; two harness faults found (the record of how the previous start ended is wrong after a resume; `ends_clean` ignores a forced power-off). Not measured: real hardware, activation (never activated, licence status 5 throughout), BitLocker, injected faults, keeping a protected session, files written on both sides. The earlier run 48440550631 lost its runner (cause not known; did not recur in two runs). Not new as an idea (VMware Fusion and Parallels with Boot Camp, VirtualBox raw disks, physical disks under QEMU/KVM). #132: see Alpha 1 |
| A Windows terminal judged by real Windows (F2) | #125 | measured again on 10 December (run 48457494579): main corpus 348 of 414 = 84.1 % (cmd 87.2, tools 75.5, PowerShell 87.2 %; 83.1 % in run 48379107269 and 73.4 % in run 48331062472, both 9 December); but on 60 commands written blind by another session of the same model (held-out set 2) 39 of 60 = 65.0 % (95 % interval 52.4 to 75.8 %), tools 56.2 %: there none of the three "supported" clauses holds. **Partly supported** (on set 2 only "not killed"); the corpus figure overstates what holds for unseen commands: TUR's layer adds 123 passes on the corpus, 5 on set 2. `2>nul` on a TUR command now works (bridge 20 of 20). Open: the PowerShell module breaks two lines plain PowerShell passes (a failure's status is not passed back); Wine's `cmd.exe` and tools (12 of set 2's 21 not passed); PowerShell for Windows under Wine still does not start; any further claim about generalisation needs a third, sealed held-out set written by someone other than the sessions that wrote the fixes. The report's own draft says this does not belong on the breakthroughs page |
| A compatibility layer that repairs itself (F3) | #124 | the fix loop ran four times, 9 and 10 December: Windows Server 2025 reports 3,734 checks, 503 differ under Wine 11.23 and Wine master, 65 causes, 18 new (30 %; kill criterion not met). A queue of six small Wine fixes (LGPL, kept in TUR's queue: Wine does not accept AI-written code), each with a conformance test and predictions written before the run. Run 48585448430: 15 checks that differed on master match Windows (7 causes), 0 check-level regressions, 19 of 19 predictions; five fixes passed every step, 0005 failed its Windows step on the runner's short temporary-folder name. Run 48603116245, with a long-form temporary folder: that step passes (kernel32 `file` on Windows 21 failures, none in added lines; predicted 21 or fewer), so six of six; again 15 checks, 0 regressions, 19 of 19; the cached Wine tree reused (34 s against 178 s). "Fixes a useful share at low cost" **not shown**: 5 of 18 new causes fixed plus half of a sixth, all small file-system and process behaviours chosen because they were tractable; locks and priority classes untouched; none reaches a user; one step of one random walk gets worse (the same one since run 48452232023); the agent's time not measured. Eight bug-report drafts for a person to file, six confirmed by a test |
| Layered Windows (one shared base, a layer per app) | #133 | both kill criteria did not fire: the registry rebase on 14 November, and on 9 December layers without privilege on Fedora 45's kernel 7.3.8, sandbox unchanged, case-folded drive C: included, with SELinux disabled (run 48337217039) and enforcing under Fedora's targeted policy (run 48362883308: the same results, every phase within about a second, no denial except two made on purpose); a layer costs 1 to 3 ms and 320 bytes against 12 to 15 s and 1,653 MB. Open: the image's own kernel (7.3.3), rebase, groups and the ten applications on 7.3, the sandbox without network, an application confined by an SELinux policy of its own (TUR has none); six decisions for the owner in the report's section 10 |
| An AI-built Mac compatibility layer on Darling (F9) | merged plan (#143) | planned; nothing run; odds ~35% for a simple AppKit form app |
| Driver synthesis, harder round (stage C) | merged (#122) | proposed |
| Android by translation (ATL) | merged (#120) | measured: 13 of 60; kept as an optional route |
| A universal bus between ecosystems; speed against Windows | frontier "next in line" | not started |

## Decisions and actions waiting for the owner

- [x] GitHub Actions: restored on 9 December 2026 (see "CI budget").
- [ ] Problem-report receiver: a small server (Nanode, about $5/month), a subdomain, a private repo, a fine-grained token — only after CI is green and a privacy review (#144, #75).
- [ ] Make the update package `ghcr.io/giorgiogiudice/tur` public after the first publication; later the Darling package too.
- [ ] A code-signing identity for TUR's Windows helper (needed to operate elevated windows inside Windows).
- [ ] A Windows-only USB device for the real driver test (optional).
- [ ] Lawyer's list: licence (noncommercial), branding/credit line, Windows evaluation on hosted runners, running the person's Windows as a guest, re-hosting proprietary apps and Electron's codecs, Darling's APSL code, microG, reverse engineering for driver synthesis, problem-report privacy statement.
- [ ] `DEEPSEEK_KEY` secret (optional) to test P@x with DeepSeek.
- [ ] Breakthroughs page: whether each draft entry goes on it (`docs/reports/exp-*-breakthrough-draft.md` on each experiment's branch): your own Windows (#131), the Wine fix loop (#124), layered Windows (#133); the Windows terminal draft (#125) itself says it does not belong there (65 % on unseen commands).
- [ ] Wine: whether a person files the eight bug-report drafts of #124 (`exp-windiff-bug-drafts.md`; six confirmed by a test; no patch attached, since Wine does not accept AI-written code).
- [ ] #131: the run with the five round trips and the states was done on 10 December (run 48619184277). Whether to spend a further hand-started run (about 65 minutes) after the harness changes of report section 5.17: a TUR-named boot entry in the stand-in PC's firmware, to measure whether Windows displaces it; why the shutdown after a resume did not complete; device identifiers instead of counts; the screen sampled in every start. After that, injected faults and kept protected sessions, one run each.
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
