<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# What is left to do

The single list of everything TUR still has to finish, as of 9 December 2026.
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
| Your own Windows started inside TUR, protected, on one desktop | #131 (experiment) | 31 of 31 safety cases **proven**; real Windows never started yet (TPM fix built) |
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
| Your own Windows inside TUR (F7/F8) | #131, #132 | in progress; see Alpha 1 |
| A Windows terminal judged by real Windows (F2) | #125 | measured on 9 December (run 48331062472): TUR's own shell passes 73.4 % (cmd 82.4 %, tools 60.0 %, PowerShell 75.4 %): **partly supported** (80 % needed); the kill clause does not fire. The bridge from Windows commands to Linux programs works (output and exit codes; 26 of 27 commands recovered). Open: 28 more passes to 80 % (Wine's own tools, PowerShell paths), `2>nul` on a TUR command, PowerShell for Windows under Wine does not start |
| A compatibility layer that repairs itself (F3) | #124 | first comparison on 9 December (run 48320467667): Windows and Wine 11.23 agree on 2,689 of 3,427 checks; the 738 differences are 50 causes: 11 new, 12 known, 20 irrelevant, 5 artifacts of the harness, 2 undecided. Kill criterion not met (11 of 45; the strictest reading would meet it). Open: the fix loop is unmeasured (no fix written yet); 284 console checks need the check program renamed; Wine master not run |
| Layered Windows (one shared base, a layer per app) | #133 | both kill criteria did not fire: the registry rebase on 14 November, and on 9 December (run 48337217039) layers without privilege on Fedora 45's kernel 7.3.8, sandbox unchanged, case-folded drive C: included; a layer costs 1 to 3 ms and 320 bytes against 12 to 15 s and 1,653 MB. Open: SELinux enforcing, the image's own kernel, rebase and groups on that kernel; six decisions for the owner in the report's section 10 |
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
