<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# What is left to do

The single list of everything TUR still has to finish, as of 23 December 2026.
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
- On 11 December 2026 (UTC): 32 runs, about 97 minutes added together. Five
  were started by hand, one at a time: drvsynth 48690823437 (5 minutes) and
  48694464028 (3 minutes); `heal` 48695019958 on #117 (10 minutes, **failed**
  while building its image, see #117 below); dualrun 48697103682 (2 minutes)
  and the dualrun experiment 48697718409 (49 minutes). The other 27 were
  short: 15 pull-request checks (one red, the formatting of #117's first
  round), 11 `gate` runs on main and the daily `base-mirror`.
- From 12 to 22 December 2026: nothing but the scheduled `base-mirror` run
  (it checks our copies of the pinned base images): 13 runs of about one
  minute, all green, one a day and two on the 16th and the 21st.
- On 23 December 2026, from 00:27 to 06:39 UTC, when this list was made: 49
  runs, about 335 minutes added together. The last of them was a short check
  of the Windows experiment's scripts (51267907792, green, 3 minutes), still
  running when the list was made. After it came one more start by hand, the
  second run of sixteen attempts of the Windows experiment (51268409935,
  06:42 to 08:59 UTC, 137 minutes, green), and nothing else ran beside it.
  With it the day stands at 33 starts by hand and about 475 minutes. The
  table below is the list of 06:39.

  | What | Runs | Minutes | Result |
  |---|---|---|---|
  | Windows experiment (`exp-dualrun`), by hand | 6 | 185 | two long runs (59 and 117 minutes) and two short ones green; one red after 3 minutes (Microsoft's server broke off the download); one short one running (green afterwards) |
  | OS image (`image`), by hand | 1 | 49 | green |
  | TUR Network (`exp-network`), 21 by hand and one by a push | 22 | 56 | 8 green, 14 red |
  | Driver synthesis (`exp-drvsynth`), by hand | 4 | 36 | 2 green, 2 red |
  | Pull-request checks of #131, and `gate` on main | 16 | 10 | green |

- **How close 23 December came to GitHub's warning.** 32 runs were started by
  hand in a little over six hours, one every twelve minutes on average. The
  busiest 60 minutes had **8 starts by hand** (reached several times between
  01:38 and 04:44); the busiest clock hour, 03:00 to 04:00, had 16 runs of
  every kind. Never more than three runs were going at once (our limit is
  about five).
  - The image build and the long Windows runs never overlapped. But short
    runs went on beside them: `exp-network` checks, and three `exp-drvsynth`
    runs of 4 to 5 minutes. Our own rule says experiments run one at a time;
    read strictly, it was not kept.
  - Half of the starts (16 of 32) were `exp-network` compile checks of 1 to 3
    minutes; five longer ones, 4 to 7 minutes, were the simulated routers. CI
    is the project's only compiler, so each correction costs a run. Of the 14 red
    ones, seven were red only for the layout of the code or the list of
    dependencies, two for one line of style, one did not compile, two for a
    wrong expectation in a test, and two for faults of the test equipment.
  - In computing time this is little. In its rhythm, many short runs one
    after another for hours, it resembles what the warning describes. Whether
    it is acceptable is a decision for the owner (below).
  - No restriction or warning from GitHub, on any of these days.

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
| Self-healing: a notice for every action, history, hand-off to the companion | #117 | **proven** before main moved; now merged with main, pull-request checks green (11 December, second round). Its test in a virtual machine **has still not run on this state**: `heal` 48695019958 (11 December) failed after 10 minutes while building the image, because a Fedora update broke the build of the local AI engine. The repair is #156 (next row); `heal` can give a result only when #156 is on main or on this branch. Without #139 in the image, heal can show only the fallback to a desktop notification |
| Image build repaired: the tools that build the local AI engine are pinned to versions that fit together | #156 | **proven** by a hand-started image run (51213478128, 23 December, 48.5 minutes, green): the image builds again (22.5 minutes), its smoke tests, the second build that checks reproducibility and the list of contents (SBOM) pass. Not booted in that run. Not merged: the owner's decision. Until it is, other image builds from main probably fail in the same place (inferred, not run) |
| P@x policy store and the two levels of confirmation | #113 | **proven** before main moved; rebased, not proven |
| Android runtime (tur-android, Waydroid, off until switched on) | #137 | first boot run: switch-on failed on an SELinux label — fix built, not proven |
| Re-hosting route (tur-rehost: Windows and Mac apps on their native runtimes) | #146 | built, never run |
| macOS route in Darling, installed by default and updated with the image | #147 | built, never run; first publish blocked until Darling's licences are read |
| Problem reports end to end ("report this", the person sends, one-command receiver, fixes come back) | #144 | built, never run |
| WinSCP launch fix in the Windows tests | #135 | built, never run |
| Your own Windows started inside TUR, protected, on one desktop | #131 (experiment) | 31 of 31 safety cases **proven**. In virtual machines only: a real Windows 11 (evaluation) started from its own partitions as TUR's guest and by itself again, sixteen round trips over four runs, none forced, nothing written outside Windows' partitions. **Two problems are open since then**: a Windows that comes back from a saved session (hibernation, Fast Startup) sometimes stalls, with Windows' own entry first as well as with TUR's; in one run of two, six of twelve that came back crashed at their next shutdown, in the other none. Causes not known; in most stalls of the last run Windows had stopped receiving its clock signal, which may be a fault of the virtual test machine. Real hardware, activation, BitLocker and injected faults not run. Details [below](#your-own-windows-inside-tur-131-where-it-stands) |
| Identity carried over from Windows (wallpaper, icons, pins, folders, C: stays C:) | #132 (experiment) and #131 | reading **proven** on real Windows; carrying over not built |
| Signed updates published and received | main | release path **proven** in rehearsal; first real publication never happened (main never green at the right moment) |
| One commit, everything green; the installer built from it; known-limits page; trial procedure | — | not started |

**What proving them will cost** (a survey of the fourteen Alpha 1 pull
requests above, from #112 to #135, on 10 December 2026): about 16
hand-started heavy runs (about 22 allowing one re-run for each of the six
never compiled), 18 to 30 runner-hours, to take every item from built to
proven. Only #139, #117 and #144 could progress without a CI script being
fixed beforehand (since then #117 turned out to need #156). Nearly every
other heavy workflow lacks step time limits, writes its results only at the
end and uploads once. Seven branches conflict with main in one hunk each (the
`on:` block of `boot.yml` or `image.yml`). Six workflows exist only on their
branches. They probably need not wait for main: `exp-network`, which is not
on main either, could be started by hand after one push to its branch had
started it (23 December). Two pushes would by themselves exceed the run
limit: #145 (about 15 runs) and #147 (about 6).

## Asked for, not started

Features the owner asked for on 9 December 2026. Not part of Alpha 1 unless
he says so.

| Feature | Where it is designed | State |
|---|---|---|
| Ubuntu and Debian packages: opening a `.deb` installs it into a small copy of that system (a container), and the application appears on the desktop like any other | [desktop-experience.md](architecture/desktop-experience.md), section 8.7 | designed; no code. The catalogue recognises `.deb`; the installer has only the Flatpak and Windows routes. Toolbx is in the image but was never tried on TUR (report TUR-008: it may not accept TUR's system name) |
| The full Ubuntu ecosystem as one of TUR's ecosystems, beside Linux, Windows, macOS and Android | not designed | not started. First step: a design note that fixes the scope. The lead's reading, to be confirmed by the owner: `apt` repositories and PPAs, Snap and the Snap Store, software and install scripts that expect Ubuntu, kept up to date and removable without a trace, and offered in the application centre |

## TUR Network: nodes, sites and names (asked for on 23 December)

A new pillar, from the owner's three briefs of 23 December 2026: computers
that trust each other connect directly, keep copies of each other's sites,
and can use names that belong to people. It is optional and switched off
until a person wants it. Not part of Alpha 1.

A **node** is a computer that takes part. Everything below ran on single
GitHub machines: simulated networks, or several programs on one computer.
**Nothing has run between two real computers or over a real network.** All
code is on the branch `feat/tur-networkd`; nothing is merged, no pull request
is open, and nothing is in the OS image.

| Item | Where | State |
|---|---|---|
| The core: a key as identity, pairing by a ticket and six digits that two people compare, who may do what, messages, revoking a lost computer | `services/tur-network` | built; 214 tests passed on a simulated network (run 51228353618), which was red for code layout only; since corrected, but the core's own checks have not been run again. Limit: messages and content that wait on the disk are not encrypted |
| The daemon (the program that runs in the background) and its encrypted connections | `services/tur-networkd` | **proven on one machine**: run 51255306781, green, 129 tests with real encrypted connections between daemons in one process. Limit: if two paired computers both change address at the same moment and share no relay, they lose each other |
| Sites and hosting: a site stays reachable after its publisher is gone | the same two | **proven on one machine** (runs 51234066928 and 51255306781): one publisher, three hosts, one reader. The publisher was stopped for good, and the reader fetched and checked the site from a host. Limit: a check shows that a host *answered*, not that it keeps a copy of its own or will have it tomorrow; a host can read what it holds |
| The gateway: a site opened in the browser of the same computer | `services/tur-networkd` | **proven on one machine** (the same runs) with a test program in place of a browser. Limit: no real browser has opened a site; every user of the computer can read the sites |
| Simulated home routers: do two nodes behind different routers reach each other? | `services/tur-networkd/tests/nat` | **held in simulation**, five runs (51225103517, 51227722689, 51234890429, 51263296689, 51265837835): a direct path in 15 of 15 tries; through our own relay where the router makes a direct path impossible; a direct connection survived the relay being stopped. The first and fourth runs are red for faults of the test equipment. Limit: simulated routers on one computer, not real ones, no mobile networks, no IPv6 |
| Names, the ledger: a shared register in which a name is registered, handed over with both signatures, and recovered | `services/tur-names` | **proven in simulation**: run 51267422379, green, 233 tests, among them 128 disturbed trading sequences, 108 of them with one dishonest witness of four; no contradiction found. Limit: that is a search, not a proof, and nobody outside the project has read the code |
| Names carried by the daemon: the demonstration of the third brief, Alice hands `mycompany.ai` to Bob | `services/tur-networkd` | **proven on one machine**: run 51255306781, 12 of its 129 tests. Bob owns the name, Alice's old permissions are refused, the site stays reachable, Bob shows his own, everybody sees the same history. Limit: all in one process; recovery and sub-names were not tried with daemons |
| Names behind the simulated routers | `services/tur-networkd/tests/nat`, phase P10 | **held in one run** (51265837835, green, 69 checks): seven separate programs, one witness killed; the name still changed hands. With two witnesses away nothing became final and nobody claimed it did. A reader that was cut off refused to show an old answer. The run before it (51263296689) broke off through a fault of the test equipment. Limit: one run, one computer, one clock, no lying witness among the programs |
| Documents and decision records | `docs/architecture/tur-network*.md`, `tur-names.md`, [frontier page](frontier.md) on that branch, ADR-0030 (the network), ADR-0031 (names) | written; both records are **Proposed**, not accepted |
| Encryption of stored content, and a person's identity above their computers | roadmap, step 6; design in `docs/architecture/tur-network-private-data.md` and ADR-0032 (Proposed) on the branch | **designed, not built**: content is encrypted on the publisher's computer, hosts keep and check it without any key; a person's key on paper (34 words) says which computers are theirs. The way the pieces are encrypted has no published analysis that we found, and the design asks for a cryptographer to read it before it holds real data. Until then only a person's own computers should hold private data |
| Finding computers on the local network, or anywhere without an exchanged ticket or address | step 12 | **not built**; a setting for it exists and has no effect |
| Compute: running tasks for each other | step 8 | **not built**; needs a sandbox that TUR does not have yet |
| Real machines on real networks | roadmap, section 5 | **not run**; needs computers from the owner |
| Changing the group of witnesses | step 13 | **not built**. With four witnesses, one gone for good and one that lost its disk stop the ledger |
| Selling names (marketplace) | `tur-names.md`, section 10 | **not built**, a design only; name and money changing hands in one step is not possible without a token |
| Hardware keys for names | the same | **not built** |
| In the OS image: started by the system, a Settings page, tools for P@x | step 5 | **not built**; waits for ADR-0030 |

**What the briefs asked for that is not done.** Besides the rows above:
data that stays the same on several computers (sync), AI on a trusted
person's computer, a kit for developers and a complete application on top,
websites with programs behind them, clients for other systems than Linux,
and serving strangers: today only paired computers can fetch a site. The
success criteria ask for *independently operated* computers, for the network
and for names; one project on one machine cannot show that. Sharing among
strangers, a marketplace for storage or computing, and mining are not planned
in ADR-0030; the last is the owner's decision.

**Whom one has to trust for names.** The register is kept by a fixed group,
the **witnesses**. Whoever writes a ledger's first document chooses them; in
the tests they are four programs of our own. None of them can move a name:
that takes the owner's signature, or the recovery keys the owner chose. But
**more than a third of them, two of four, can stop the ledger or refuse one
person for as long as they like, and leave no evidence**, and together they
could finalise two different histories. A **follower** (any computer that uses
names) trusts no single witness: it checks every signature and every rule
itself, keeps its own copy, and says when two thirds of the witnesses last
confirmed it; if that is too long ago, the gateway shows nothing. So "without
an administrator" is true in that no single party can take a name away. It is
not true that nobody chooses.

**How it was built.** The code was written without a compiler, because the
project compiles only in CI. That took 22 runs and 56 minutes on 23 December,
8 green and 14 red (see "CI budget"). The expected results and the conditions
for giving up were written down before the runs, except for the very first
one. TUR's programs met none of those conditions. In the first router run one
packet of the test equipment itself broke the letter of one.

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
| Your own Windows inside TUR (F7/F8) | #131, #132 | starting the same Windows as a guest and by itself again: **supported in virtual machines** (sixteen round trips, 10 and 11 December). Coming back from a saved session: **open**, sometimes stalls or crashes, cause not known. See [below](#your-own-windows-inside-tur-131-where-it-stands). Not new as an idea (VMware Fusion and Parallels with Boot Camp, VirtualBox raw disks, physical disks under QEMU/KVM). #132: see Alpha 1 |
| A Windows terminal judged by real Windows (F2) | #125 | measured again on 10 December (run 48457494579): main corpus 348 of 414 = 84.1 % (cmd 87.2, tools 75.5, PowerShell 87.2 %; 83.1 % in run 48379107269 and 73.4 % in run 48331062472, both 9 December); but on 60 commands written blind by another session of the same model (held-out set 2) 39 of 60 = 65.0 % (95 % interval 52.4 to 75.8 %), tools 56.2 %: there none of the three "supported" clauses holds. **Partly supported** (on set 2 only "not killed"); the corpus figure overstates what holds for unseen commands: TUR's layer adds 123 passes on the corpus, 5 on set 2. `2>nul` on a TUR command now works (bridge 20 of 20). Open: the PowerShell module breaks two lines plain PowerShell passes (a failure's status is not passed back); Wine's `cmd.exe` and tools (12 of set 2's 21 not passed); PowerShell for Windows under Wine still does not start; any further claim about generalisation needs a third, sealed held-out set written by someone other than the sessions that wrote the fixes. The report's own draft says this does not belong on the breakthroughs page |
| A compatibility layer that repairs itself (F3) | #124 | the fix loop ran four times, 9 and 10 December: Windows Server 2025 reports 3,734 checks, 503 differ under Wine 11.23 and Wine master, 65 causes, 18 new (30 %; kill criterion not met). A queue of six small Wine fixes (LGPL, kept in TUR's queue: Wine does not accept AI-written code), each with a conformance test and predictions written before the run. Run 48585448430: 15 checks that differed on master match Windows (7 causes), 0 check-level regressions, 19 of 19 predictions; five fixes passed every step, 0005 failed its Windows step on the runner's short temporary-folder name. Run 48603116245, with a long-form temporary folder: that step passes (kernel32 `file` on Windows 21 failures, none in added lines; predicted 21 or fewer), so six of six; again 15 checks, 0 regressions, 19 of 19; the cached Wine tree reused (34 s against 178 s). "Fixes a useful share at low cost" **not shown**: 5 of 18 new causes fixed plus half of a sixth, all small file-system and process behaviours chosen because they were tractable; locks and priority classes untouched; none reaches a user; one step of one random walk gets worse (the same one since run 48452232023); the agent's time not measured. Eight bug-report drafts for a person to file, six confirmed by a test |
| Layered Windows (one shared base, a layer per app) | #133 | both kill criteria did not fire: the registry rebase on 14 November, and on 9 December layers without privilege on Fedora 45's kernel 7.3.8, sandbox unchanged, case-folded drive C: included, with SELinux disabled (run 48337217039) and enforcing under Fedora's targeted policy (run 48362883308: the same results, every phase within about a second, no denial except two made on purpose); a layer costs 1 to 3 ms and 320 bytes against 12 to 15 s and 1,653 MB. Open: the image's own kernel (7.3.3), rebase, groups and the ten applications on 7.3, the sandbox without network, an application confined by an SELinux policy of its own (TUR has none); six decisions for the owner in the report's section 10 |
| An AI-built Mac compatibility layer on Darling (F9) | merged plan (#143) | planned; nothing run; odds ~35% for a simple AppKit form app |
| Driver synthesis, harder round (stage C) | plan merged (#122); bench, second device and results on branch `exp/drvsynth-bench`, not merged | **run on 23 December, on one more emulated device: two of three blind drivers passed all 16 hidden features, the third 15.** Not a clean test, because the scorer had to be corrected after the first scores were known. See [below](#driver-synthesis-stage-c-where-it-stands) |
| Android by translation (ATL) | merged (#120) | measured: 13 of 60; kept as an optional route |
| A universal bus between ecosystems; speed against Windows | frontier "next in line" | not started |
| TUR Network: trusted computers without a company in the middle, and names that change hands without an administrator (N1 to N7) | branch `feat/tur-networkd`; see [the section above](#tur-network-nodes-sites-and-names-asked-for-on-23-december) | N1 to N5 and N7 **held in their simulated forms** (N2 to N4 and N7 also with real programs on one machine), some in a narrower form than written; N6, real home networks, **not measured**. Not new as ideas: Syncthing and KDE Connect pair a person's devices, the connections are the existing iroh library, the witnesses' agreement is the published Streamlet protocol (2020), and Namecoin and ENS are earlier registers of names. The bet is the combination inside an operating system |

### Your own Windows inside TUR (#131): where it stands

All of it on virtual machines on GitHub's computers, with Microsoft's
Windows 11 evaluation. Sections are those of the report
`docs/reports/exp-dualrun-1.md` on the branch `exp/dualrun`.

**What holds** (sections 5.12 to 5.21; runs 48592965021, 48619184277,
48649937193 and 48674813843). Sixteen round trips, 32 starts, none forced: the
same Windows started as TUR's guest and then by itself. Nothing was written
outside Windows' partitions, TUR's partition was unchanged, only the three
boot files that Windows changes at every start changed, and Windows' own disk
check was clean at the end of each run. The check-list refused every Windows
that was hibernated or shut down with Fast Startup, as it must. Of the ten
registered hypotheses, H1 and H8 are supported for this case, the others
partly or not measured, and none is refuted.

**The boot order.** In run 48649937193 Windows, after being used as a guest,
pushed a stand-in for TUR's boot entry from first to third place; on a real PC
the computer would then start Windows instead of TUR. A remedy (the guest gets
a copy of the PC's boot entries before every start) kept TUR's entry first
through all five trips of run 48674813843. One run, and the stand-in points at
Windows' own boot program, not at TUR's. **The report does not recommend the
remedy until the next point is settled.**

**Open: coming back from a saved session.** In that same run a Fast Startup
shutdown hung and a return from hibernation stalled. The question since then:
does it matter that TUR's entry is first, or is it the host computer, or
chance? Four runs have measured it:

| Run | What happened |
|---|---|
| 48697718409, 11 December (5.24) | TUR's entry first: Fast Startup worked, the return from hibernation stalled. Then the check-list refused a Windows that had shut down cleanly, its first wrong refusal, so the comparison with Windows' entry first did not run. The fault is corrected; that case has not occurred again to test it |
| 51222898415, 23 December, 59 minutes (5.26) | TUR's entry first: everything worked, the return from hibernation too. Windows' entry first: Fast Startup worked, then our test program inside a running Windows stayed silent, so hibernation was not tried |
| 51242775389, 23 December, 117 minutes (5.29) | Sixteen attempts on one AMD computer, the two orders in turn. Of those that count, 5 of 6 came back with TUR's entry first and 7 of 7 with Windows' first: **undetermined** by the rules written before the run (p = 0.46). Both stalls of the run had TUR's entry first; the processors had stopped inside Windows' own kernel, not in the PC's firmware |
| 51268409935, 23 December, 137 minutes (5.30 the plan, 5.31 the result) | Sixteen attempts on one Intel computer, Windows' entry first in the odd attempts, with better measurement; every return from a saved session counted (Fast Startup and hibernation). Failed: 5 of 13 with TUR's entry first, 3 of 14 with Windows' first: **undetermined** again (p = 0.29). No crash at shutdown in any of the 8 that came back from hibernation; too few for the rule written before the run, so nothing is concluded |

- **TUR's entry first is not needed for a stall.** Until the fourth run every
  stall had TUR's entry first; in the fourth, three attempts (1, 5 and 15)
  stalled with Windows' own entry first. Whether TUR's entry makes a stall
  *more frequent* is still undecided.
- **Where the eight stalls of the fourth run were**: all in Windows' own
  kernel, none in the PC's firmware; Windows logged nothing for them. In five
  of them the clock interrupt had stopped, and in four of those the virtual
  machine's interrupt table held a value in the wrong place. Who wrote it is
  not known. A second serial port that we added for this run to measure better
  is involved in three of them, so **this run's stall rate must not be read as
  that of a normal PC**, and the fault may be the virtual test machine's and
  not Windows' or TUR's. This was not a planned question; nothing is claimed
  from it.
- **The crash at shutdown** (stop error 0x3B): six of the twelve Windows that
  came back in the third run, one of five with TUR's entry first and five of
  seven with Windows' first; none of eight in the fourth run. The two runs
  differ in the computer (AMD, then Intel), the cloud behind it, the order of
  the entries and the measuring equipment, so this is a difference between two
  runs and says nothing about any one of these. Cause not known.
- The fourth run's own summary table has misleading labels (seven, listed in
  5.31; its numbers are right). They are not corrected yet.
- A Windows at its lock screen, as a guest or by itself, did not obey the
  power button. A forced shutdown from inside worked for the guest.

**Next step the report proposes** (5.31), changed by the fourth run: vary the
virtual machine's clock, not the order of the entries. First one short run of
30 to 40 minutes to see whether another clock setting avoids the damaged
interrupt line; only if it does, one run of sixteen that alternates the clock.
More runs that alternate the entries would mostly count this fault. Not
started: it is in the owner's list below.

**Not measured**: real hardware, a TUR entry that points at TUR's own loader,
activation (the evaluation was never activated), BitLocker, faults injected
into a guest, keeping a protected session, files written on both sides.

### Driver synthesis, stage C: where it stands

The question: can an AI that sees only recordings of a USB device write a
working Linux driver? Sections are those of `docs/reports/exp-drvsynth-1.md`
on the branch `exp/drvsynth-bench`.

- **The first device again** (11 December, run 48694464028): three more blind
  sessions, 18 of 18 each, so four of four sessions on that easy device.
  The recordings themselves work again with the pinned Wine (run 48690823437,
  ten of ten sessions).
- **A second device, "d2"** (23 December, section 10): graded as
  harder, with less exact notes beside the recordings, its details kept
  encrypted. Three blind sessions of the same model (Claude Fable 5.2) wrote
  one driver each, committed before any was scored.

| Driver | First scoring, run 51221503755 (**not valid**) | Second scoring, run 51230776031 (valid) |
|---|---|---|
| blind-r1 | 16 of 16 | **16 of 16** |
| blind-r2 | 15 of 16 (the scorer's error) | **15 of 16** (a real fault: a wrong storage size on the largest unit) |
| blind-r3 | 16 of 16 | **16 of 16** |

- **What weakens it.** The first scoring declared itself not valid: the scorer
  mishandled some of its own random values. It was corrected openly, but after
  the scores were known, and one check was added because of the fault already
  found in blind-r2. The solvers' isolation was checked afterwards, not
  enforced, and had a flaw: they were shown the path of the project's folder
  and the lead's list of notes. The review found that none of them read
  anything there. Whether the device can be recognised was not tested. The
  scores were read from encrypted evidence, so an outsider cannot check them
  today.
- **What it does not show**: other models, real hardware, encrypted protocols,
  or a success rate. The device is emulated and was made by this project.

## Decisions and actions waiting for the owner

- [x] GitHub Actions: restored on 9 December 2026 (see "CI budget").
- [ ] Problem-report receiver: a small server (Nanode, about $5/month), a subdomain, a private repo, a fine-grained token — only after CI is green and a privacy review (#144, #75).
- [ ] Make the update package `ghcr.io/giorgiogiudice/tur` public after the first publication; later the Darling package too.
- [ ] A code-signing identity for TUR's Windows helper (needed to operate elevated windows inside Windows).
- [ ] A Windows-only USB device for the real driver test (optional).
- [ ] Lawyer's list: licence (noncommercial), branding/credit line, Windows evaluation on hosted runners, running the person's Windows as a guest, re-hosting proprietary apps and Electron's codecs, Darling's APSL code, microG, reverse engineering for driver synthesis, GPL-derived test devices for driver synthesis committed encrypted before their source is published, problem-report privacy statement. For names (TUR Network), before any ledger that other people can use: the eighteen questions of the naming evaluation (`tur-names-evaluation.md`, section 5.9, on `feat/tur-networkd`), among them who is liable, what a court can order, and names under a real internet suffix; and data protection: owner keys and the history of transfers may be personal data, and they stay public for good. For the network: whether running a public relay makes the project a service provider.
- [ ] `DEEPSEEK_KEY` secret (optional) to test P@x with DeepSeek.
- [ ] Breakthroughs page: whether each draft entry goes on it (`docs/reports/exp-*-breakthrough-draft.md` on each experiment's branch): your own Windows (#131), the Wine fix loop (#124), layered Windows (#133), driver synthesis stage C and TUR Network (both below); the Windows terminal draft (#125) itself says it does not belong there (65 % on unseen commands).
- [ ] Wine: whether a person files the eight bug-report drafts of #124 (`exp-windiff-bug-drafts.md`; six confirmed by a test; no patch attached, since Wine does not accept AI-written code).
- [ ] #131, your own Windows: how much more CI time the stalls after a saved session are worth. Four runs have measured them, two of sixteen attempts each (about four runner hours together); whether TUR's entry first makes a stall more frequent is still undetermined, but the last run showed that it is not needed for one. Deciding the order by counting alone would take several more runs of about two hours each. *The report's recommendation (5.31): do not count further. One short run of 30 to 40 minutes that changes the virtual machine's clock, because in most stalls Windows had stopped receiving its clock signal; a further long run only if that changes something.* The later steps wait for this: a TUR entry that points at TUR's own loader, injected faults, keeping a protected session, and the trial on the owner's PC.
- [ ] #139, the companion: whether to merge it (proven on its pull request; not on a booted TUR image). Merging the cheaply proven pull requests before the next boot run lets one later boot run on main cover several items.
- [ ] Driver synthesis: how strictly the AI is isolated in any further blind trial. Checked afterwards only, as until now; or enforced, with a separate user or container that sees nothing but the trial's folder (on the development server that costs memory on a small production machine and needs model credentials there; on GitHub's machines it needs a model API key as a repository secret). *Recommendation: enforced, because the flaw of stage C could then not happen again.*
- [ ] Driver synthesis: whether d2's sealed material and the evidence of its two scorings are published, now that the trials have ended. For: anyone could check the scores and the correction of the scorer. Against: d2 is then used up as a secret test for good, and it cannot be undone. *If the test "does the AI recognise the device?" is still wanted, it should run first.*
- [ ] Driver synthesis: whether stage C goes on the breakthroughs page. *If it does, the report asks that the correction of the scorer and the flaw in the isolation stand beside the score.*
- [ ] Driver synthesis, stage C (for the lawyer's list): whether a GPL-derived test device may be committed encrypted to the public repository before its source is published at the end of the trials. Until this is decided, only the BSD-derived device is built.
- [ ] Whether the pull request for `exp/drvsynth-bench` should be opened and merged now: it carries stage C (the bench, the three drivers and the report) and the Wine pin that the `windows-drivers` workflow needs (see "Windows USB drivers" above).
- [ ] #133, layered Windows (report section 10): layers by default or behind an option; the new base updated or fresh; the conflict policy; who puts applications in one group; a base in the image; case folding.
- [ ] #125: whether to take the Windows terminal further; if so, a third held-out set, sealed before any fix made from set 2 and written by someone who has seen no implementation or result (report section 18.10).
- [ ] #156, the repaired image build: whether to merge it. It is proven by a full image run (51213478128), and the self-healing test (#117) waits for it.
- [ ] CI: whether the rhythm of 23 December is acceptable: 32 starts by hand in six hours, at most 8 in 60 minutes, half of them compile checks of 1 to 3 minutes (see "CI budget"). If not, the choices are a limit per hour or per day, larger batches of changes for each run, or allowing the code formatter alone on the development machine (seven of the 14 red `exp-network` runs were red only for layout or the dependency list).
- [ ] TUR Network: whether a pull request is opened for `feat/tur-networkd`. It contains the other TUR Network branches, about 79,000 added lines in 124 files, so it is a large one to review.
- [ ] TUR Network: whether ADR-0030 (the foundation: a person's own computers first, then people they pair with; off by default; no server of the project) is accepted. *Recommendation: accept.* Packaging it in the system waits for this.
- [ ] TUR Network: whether ADR-0031 (a ledger for names only, without a token) is accepted, and how far names go. *Recommendation: stop here and keep the code as an experiment until the suffix, the policy against hoarding and the witnesses are decided; then continue as an experiment only.*
- [ ] TUR Network: whether ADR-0032 (private data: sites that other computers hold but cannot read, and a person's key above their computers) is accepted, and its five questions that come before any code: how the keys of the pieces are made, how much sizes are hidden, whether the first stage may be used before the paper key exists, whether sealed sites may be held for other people, and an outside review. *Recommendation: accept as the plan, build the first stage as an experiment with test data only, and have a cryptographer read sections 5 and 6 before real data. A stolen computer keeps the keys it had, and a removed reader keeps what they fetched; no design changes that.*
- [ ] TUR Network: the name of the pillar and its page in Settings; the page's address is permanent. *Recommendation: title "TUR Network", address `tur.nodes`, which keeps `tur.network` free for ordinary network settings; never "Devices".*
- [ ] TUR Network: who runs relays (they pass on traffic between computers that cannot connect directly). *Recommendation: each person or group runs their own; nobody by default; not the project before a lawyer has answered.*
- [ ] Names: who the witnesses are. *Recommendation: four computers of the owner for a test, which is no more independent than one; no real ledger without at least seven independent people or organisations, and not before the group can be changed.*
- [ ] Names: which suffix. The brief's `.ai` is a real internet suffix (Anguilla's), so `mycompany.ai` could belong to one person here and to another on the internet; `tur` alone is Türkiye's country code. *Recommendation: a suffix under `.alt`, such as `tur.alt`, which is reserved for such uses and cannot collide.*
- [ ] Names: what stops one person from taking ten thousand names, and whether registering costs money. No rule is free, open to all and proof against hoarding. *Recommendation: each witness admits a limited number a day by its own rule, such as an invitation; no fee in tests; ordinary money only if that is not enough; never a token.*
- [ ] TUR Network: computers for evidence on real networks. *Recommendation: three computers of the owner on three different networks (for example home, a second place, mobile), one of them reachable from the internet as a relay; later one computer run by another person, without which nothing can be called independent.*
- [ ] TUR Network: whether it goes on the breakthroughs page. *The lead's position: not before it works between real computers.*
- [ ] TUR Network: the third addendum, `new_internet_addendum3.md`, is empty (0 bytes). Was something meant to be in it?

## Smaller follow-ups

Tracked as GitHub issues: #12, #14, #16, #19, #21, #24, #28, #30, #32, #33,
#38, #40, #41, #43, #46, #48, #51, #57, #59, #62, #64, #66, #67, #72, #74, #75,
#76, #77, #91, #92, #95, #97, #98, #99, #103, #106, #130, and the vision issue
#2.

## Done log

From 11 to 23 December 2026 nothing was merged to main except #155, the
previous version of this page.

Recent, newest first: #143 Mac layer plan · #142 re-hosting on the README ·
#123 re-hosting experiment · #140, #138 breakthroughs on the README · #126
P@x on Windows apps · #122 driver synthesis · #120 Android experiment · #121
WinSCP · #111 mirror every pinned image · #110 P@x grants and lists · #115
release never waits on a runner · #108 self-healing · #107 local AI and app
installs in the image · #105/#118 release key · #104 breakthroughs page ·
#102 P@x window · #96 KMDF drivers · #78 signed updates.
