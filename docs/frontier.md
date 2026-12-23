<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# The frontier: hypotheses under test

[Goals and breakthroughs](breakthroughs.md) records what TUR has shown. This
page records what TUR is **trying next**: ideas that may fail. Each one is
written as a hypothesis with an experiment and a kill criterion, decided before
anything is measured. Results, including negative ones, go into a report under
[`reports/`](reports/) and this page is updated.

Nothing on this page is a promise. A hypothesis is listed as *open* until its
experiment has run.

## The stance: one kernel, every ecosystem, the assistant in the middle

**Why not a new shared kernel.** A kernel that natively speaks Windows,
Android and Linux at once sounds like the direct route. It was tried (the
Linux Unified Kernel project) and abandoned, and for a reason that still
holds: what an application needs from "its" kernel is mostly reachable from
ordinary programs, and the few parts that are not have been going into Linux
itself, one at a time, reviewed and maintained by the kernel's own community:

| What a foreign application needs from the kernel | Where it lives in Linux today |
|---|---|
| Windows' synchronisation objects, at full speed | the `ntsync` driver |
| Windows programs that make system calls directly | syscall user dispatch |
| Windows' case-insensitive file names | case folding in ext4 and other filesystems |
| Windows' "wait for any of these" | `futex_waitv` |
| Android's inter-process calls | the binder driver and binderfs |
| Windows device drivers | none, deliberately: TUR runs them as ordinary programs ([breakthrough 1](breakthroughs.md#1-windows-drivers-without-a-windows-kernel)) |

So the shared kernel already exists, in the only form that can be kept safe
and current: it is Linux, with the necessary organs from the other systems
transplanted. TUR's job is to use every one of them, measure that it does, and
build what no kernel can provide: the layer where the ecosystems meet.

**The assistant in the middle.** The second idea behind this page is that the
AI is not only a helper for the person. It is also the adapter between
ecosystems and the engine that closes compatibility gaps: it operates
applications of every kind through one policy, it writes the missing pieces of
the compatibility layers and proves them against the real systems, and it
turns one computer's failure into everyone's fix.

## Hypotheses

| # | Hypothesis | Experiment | Kill criterion | Status |
|---|---|---|---|---|
| F1 | **Re-hosting.** Many "Windows-only" and "Mac-only" applications are a portable payload (Electron, .NET, Java, Godot, Ren'Py, LÖVE) in a thin shell. TUR can take the payload out of the person's own installer and run it on the native Linux build of the same runtime: no Wine, no virtual machine, native speed, visible to P@x. This would be TUR's first real route for Mac applications. | Take only the Windows and macOS packages of open-source applications that also publish a Linux build; re-host; compare with the official Linux build. | Fewer than 30% of the Electron sample reach a working window | **Supported**: 20 of 24 Electron apps from the Windows package and 20 of 24 from the macOS package (83%; kill threshold 30%); NW.js 3/3, LÖVE 2/2, Java 5/6, .NET 3/5, Godot 3/5 ([report](reports/exp-rehost-1.md)) |
| F2 | **A Windows terminal.** A person can follow a Windows command-line tutorial on TUR: cmd, the classic tools and PowerShell behave as on Windows, or TUR says plainly what the equivalent is. | At least 150 everyday commands, judged against a real Windows machine. | None: the result is a scorecard and the best design | Open (`exp-wincli`) |
| F3 | **A compatibility layer that repairs itself.** An automated loop generates small test programs, runs them on real Windows and on Wine, finds the differences, writes the fix and verifies it on both. The Wine project does not accept code written by an AI model, so the fixes live in TUR's own patch queue and Wine receives the findings as bug reports. | At least 300 checks in areas real applications hit; at least five verified fixes. | Nearly everything found is already known to Wine or irrelevant to real applications | Open (`exp-windiff`) |
| F4 | **P@x sees Windows applications.** A small program of TUR's inside the Windows environment reads an application's controls (UI Automation, then MSAA, then the plain window structure) and gives P@x the same tools, under the same policy, as for Linux applications. Where there is no structure at all, a small local vision model finds the control in a picture of the window. | Real Windows applications from TUR's tests; share of controls found and operated. Vision scored on pictures whose true answers are known. | Under half the controls reachable; vision under 60% on plain dialogs | **Supported**: 172 of 172 controls, 37 of 37 actions, 46 of 46 policy checks; vision up to 97% on plain dialogs, painted-label attack refused 12 of 12 ([report](reports/exp-winsee-1.md)) |
| F5 | **Android by translation first.** As with Windows, an Android application can run as an ordinary program with a native window, with no Android system underneath, and a full Android container is the fallback. Also: how much of Android needs no ARM translation at all? | 30 open-source applications under the Android Translation Layer; a census of native code across F-Droid; an Android container started in continuous integration. | Under 10% of the sample reach a usable first screen | Open (`exp-android`) |
| F6 | **Driver synthesis.** Given only a recording of the conversation between a device and its Windows driver, an AI can write a working native Linux driver. TUR would learn a device once, from its Windows driver, and every TUR computer would then support it natively. | An invented device with a protocol that exists nowhere else; an engineer who sees only the recording writes the Linux driver; a hidden test suite scores it with values never recorded. | The blind driver fails the handshake or more than half the features | **Supported, first trial: 18 of 18** on an invented device ([report](reports/exp-drvsynth-1.md)); a harder round is proposed |
| F9 | **Real Macs as the oracle for Mac-only applications.** Applications written only for the Mac (Objective-C or Swift, AppKit or SwiftUI) are out of re-hosting's reach. An AI-driven differential loop, with GitHub's macOS runners (Apple hardware) as the black-box oracle, extends Darling's AppKit far enough that a ladder of open-source Mac-only applications shows usable windows on Linux. Darling, unlike Wine, accepts AI-assisted contributions when a person answers for them. | About 430 probe observations of public Foundation, AppKit and SwiftUI behaviour, built once on macOS and run on macOS and under Darling; a ten-rung ladder from TUR's own hello-world window to small SwiftUI applications, built from source; at each cycle Darling with and without TUR's patch queue at the same commit. | After 12 fix cycles or 6 weeks, rung 2 (TUR's Objective-C form) shows no usable window with TUR's queue; or under 25% of the targeted differences are closed and verified; budget 400 macOS runner minutes | Planned (`exp-macfw`, [plan](reports/exp-macfw-0.md)); nothing run |
| N1 | **Trust without a server: the protocol.** Three nodes pair by a ticket passed from person to person, exchange messages exactly once, and carry on after one of them leaves and returns. | The protocol core of TUR Network with whole nodes on a simulated network: no socket, no real clock, no randomness. | A message lost or delivered twice, or a node that nobody admitted being served | **Supported on a simulated network only**: all 11 whole-node tests passed in CI (run 51214114849, commit 2b914c3). Recorded here after that run; what it does not show is [below](#tur-network-computers-that-already-trust-each-other) |
| N2 | **The same over a real transport.** Three daemons on one machine do what N1 does over real QUIC connections, each side authenticated by its node key, with no relay and no discovery service. | Three processes on the loopback interface of one CI runner; every contact they make is recorded. | It needs any server outside the three processes | Open (`exp-network`); not yet measured |
| N3 | **Home routers.** Two nodes behind different routers that keep port numbers reach each other directly. A node behind a router that randomises them falls back to our own relay and still works. A direct connection that is up survives the relay being stopped. A node that restarts is reconnected without anybody doing anything. | Network namespaces on one CI runner, with address-translating routers of both kinds and a relay of our own; three runs. | No direct path in the port-preserving case in 3 of 3 runs: the choice of transport is reopened. Any contact with a server the test did not start makes the result void | Open (`exp-network`); not yet measured |
| N4 | **A site outlives its publisher.** A site published on one node and held by three hosts is fetched and verified from its identifier alone, by a node that never met the publisher, after the publisher has left. | One publisher, three hosts, one reader; the publisher is stopped before the reader starts. | Any step has to trust a host's word instead of a signature or a hash | Open (`exp-network`); not yet measured |
| N5 | **Verified, not requested.** The number of copies shown to a person is never higher than the number of hosts that passed an audit within the freshness window, with hosts in one failure domain counted once. | Injected faults: a host that deletes, a host that returns wrong bytes, two hosts that share a failure-domain label. | One counter-example | Open (`exp-network`); not yet measured |
| N6 | **Real homes.** How often do two nodes in real home networks reach each other directly? | Nodes in many real home and mobile networks; the share of pairs with a direct path, and of what is relayed. | To be written, with the number of networks, before the first measurement | Planned; the project has no machines for it yet |

## Next in line

Ideas waiting for a slot, each to be written up the same way before it starts:

- **Layered Windows.** One shared, read-only Windows base and a thin layer per
  application, so installing a Windows application takes seconds and costs only
  its own bytes, while applications that belong together (an office suite and
  its add-ins) can see each other.
- **Your existing Windows, inside TUR.** On a computer that already has
  Windows, start that same installation in a window from TUR, with its
  applications and licences, instead of restarting into it: the fallback that
  makes "everything runs" true, with the data-protection rules that requires.
- **One bus for every ecosystem.** Links, files, sharing, notifications and
  scriptable functions of Linux, Windows and Android applications in one
  registry, so any application can hand work to any other, and P@x can call an
  application's own functions instead of pressing its buttons.
- **Speed, measured against Windows.** The same programs timed on a real
  Windows machine and on TUR, published, with the kernel features above
  switched on and off.

## Rules for experiments

- Hypothesis and kill criterion first; then the measurement.
- Experiments live in `tests/experiments/<name>/` with their own workflow, and
  never in the image until a decision record accepts them.
- TUR's standing rules are not suspended: no foreign driver in the kernel, no
  Microsoft, Apple or Google binaries shipped, nothing that helps bypass a
  licence, nothing collected silently, and the assistant acts only through the
  policy engine.
- Real Windows is observed only from outside, through its documented
  behaviour, never through its source code.
- Upstream projects' rules are checked before anything is offered to them.
  Wine does not accept AI-written code; TUR offers it findings, not patches.
- Negative results are published.

## TUR Network: computers that already trust each other

Computers that already trust each other should be able to find and serve each
other without a company in the middle: one person's own machines, then those of
family, friends or a small organisation. Nothing in this is a new technique;
keys as identities, encrypted connections through home routers, content named by
its hash and signed sites all exist. The bet is the integration: that an
operating system can offer them together, without an account and without a token,
switched off until the person wants it. The design is in
[tur-network.md](architecture/tur-network.md), what can go wrong in the
[threat model](architecture/tur-network-threat-model.md), and the evidence it
starts from in the
[technology evaluation](reports/tur-network-technology-evaluation.md).

The hypotheses are N1 to N6 in the table above. The kill criteria of N2 to N5
were written on 23 December 2026, before anything in them was measured. N1 had
already run when it was entered here, so its criterion is a description, not a
prediction.

**What a simulation shows.** That the rules of the protocol fit together: who is
admitted, what is repeated, what is remembered after a restart, in an order of
events that is the same in every run. **What it does not show.** That the
messages survive a real network, that anything is encrypted (the simulation has
no transport), how fast it is, or that two routers let two nodes meet. One gap is
known: a node hands a message to the application before it records having done so,
so a crash at that moment repeats the message. The simulation restarts nodes
only between steps and does not exercise it.

**What one runner shows.** N2 to N5 run on one CI machine. Processes and network
namespaces on one machine are never described as independent machines, and
simulated routers are never described as home networks.

**Why N6 cannot be answered from the literature.** The published figures
disagree: 70 % of attempts in the peer-reviewed measurement of libp2p
(<https://arxiv.org/abs/2604.12484>), about 90 % according to vendors
(<https://tailscale.com/blog/nat-traversal-improvements-pt-1>,
<https://docs.iroh.computer/concepts/holepunching>). They measure different
things in different ways, and none of them measures TUR.
