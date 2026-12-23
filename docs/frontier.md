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
| N1 | **Trust without a server: the protocol.** Three nodes pair by a ticket passed from person to person, exchange messages exactly once, and carry on after one of them leaves and returns. | The protocol core of TUR Network with whole nodes on a simulated network: no socket, no real clock, no randomness. | A message lost or delivered twice, or a node that nobody admitted being served | **Supported on a simulated network only**: all 11 whole-node tests passed in CI (run 51214114849, commit 2b914c3). Recorded here after that run; what it does not show is [below](#tur-network-computers-that-already-trust-each-other). The same rules, extended, passed again with 24 whole-node tests (run 51228353618, commit 7007a04) |
| N2 | **The same over a real transport.** Three daemons on one machine do what N1 does over real QUIC connections, each side authenticated by its node key, with no relay and no discovery service. | Three processes on the loopback interface of one CI runner; every contact they make is recorded. | It needs any server outside the three processes | **Held, in one process**: 7 of 7 scenarios with whole daemons over real QUIC on loopback, no relay, no discovery (runs 51220317564, 51224145037, 51232858259, 51234066928). The experiment as written asked for three processes and a record of every contact; that part was **not measured** without a relay. [Outcome](#what-came-out-23-december-2026) |
| N3 | **Home routers.** Two nodes behind different routers that keep port numbers reach each other directly. A node behind a router that randomises them falls back to our own relay and still works. A direct connection that is up survives the relay being stopped. A node that restarts is reconnected without anybody doing anything. | Network namespaces on one CI runner, with address-translating routers of both kinds and a relay of our own; three runs. | No direct path in the port-preserving case in 3 of 3 runs: the choice of transport is reopened. Any contact with a server the test did not start makes the result void | **Held on simulated routers**, three runs: a direct path in 9 of 9 tries, the relayed case as predicted, the relay killed without effect, reconnection 0.5 s after a kill. The first run failed one check because of a packet of the test harness itself. Runs 51225103517, 51227722689, 51234890429. Two later runs, made for N7, repeated it: 6 more direct paths of 6. [Outcome](#what-came-out-23-december-2026) |
| N4 | **A site outlives its publisher.** A site published on one node and held by three hosts is fetched and verified from its identifier alone, by a node that never met the publisher, after the publisher has left. | One publisher, three hosts, one reader; the publisher is stopped before the reader starts. | Any step has to trust a host's word instead of a signature or a hash | **Held on one runner**: on the simulated network (run 51222103905, again 51228353618) and with five daemons on loopback in one process (runs 51232858259, 51234066928). In the daemons' test the reader was running before the publisher stopped; its fetch began after. [Outcome](#what-came-out-23-december-2026) |
| N5 | **Verified, not requested.** The number of copies shown to a person is never higher than the number of hosts that passed an audit within the freshness window, with hosts in one failure domain counted once. | Injected faults: a host that deletes, a host that returns wrong bytes, two hosts that share a failure-domain label. | One counter-example | **No counter-example found** in the scenarios with injected faults, on the simulated network only (run 51228353618). The number is now called "answered", because an audit does not verify a copy. [Outcome](#what-came-out-23-december-2026) |
| N6 | **Real homes.** How often do two nodes in real home networks reach each other directly? | Nodes in many real home and mobile networks; the share of pairs with a direct path, and of what is relayed. | To be written, with the number of networks, before the first measurement | Planned; the project has no machines for it yet |
| N7 | **A name can change hands without an administrator.** On a ledger kept by four witnesses, of which one is faulty, a name is registered and transferred in two phases; the credentials of the old owner and of their administrators stop working; the content stays reachable; the new owner publishes a new version; and every follower reads the same history. Under any order of messages, no two honest witnesses ever hold conflicting blocks as final, and no follower ever reports an owner that was never final. | The owner's demonstration (section H of the third brief) with four witnesses, one of them faulty, and followers that are not witnesses. Then adversarial schedules from fixed seeds: messages late, lost and out of order, partitions, crashes and restarts, and one witness that contradicts itself, votes for everything, withholds or serves forgeries. All on a simulated network. | Any counter-example in the safety test, or any step that needs trust in a single witness's word | **Held, on single CI machines** (`exp-network`). Hypothesis, experiment and kill criterion were written on 23 December 2026, before any run. Simulated, as the experiment asks: no counter-example in 128 schedules in which names are registered, traded and recovered, and the demonstration passed, also with a silent and with a contradicting witness (run 51267422379, commit 545dcf1). Beyond the experiment: with whole daemons in one process (run 51255306781, commit 05d20af), and once between separate processes behind simulated routers with a witness killed (run 51265837835, commit 07674d5). No counter-example is not a proof, and nothing ran between two computers. [Outcome](#what-came-out-of-n7-23-december-2026) |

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

The hypotheses are N1 to N7 in the table above. The kill criteria of N2 to N5
were written on 23 December 2026, before anything in them was measured. N1 had
already run when it was entered here, so its criterion is a description, not a
prediction. N7, about names, was entered later the same day, before any run.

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

### What came out, 23 December 2026

Every number below is in the artifact of the run that is named. All runs were on
single hosted CI machines. None is evidence about real networks or independent
computers.

**N2, the same over a real transport: held, with a narrower experiment than was
written.** Three whole daemons connected over real QUIC on 127.0.0.1, each side
authenticated by its node key, with no relay and no discovery service. All seven
scenarios passed in the first run (51220317564, commit 4f05180) and in the three
runs of the daemon after it. The kill criterion, a need for a server outside the
three, was not met.

- *What differs from the experiment as written.* The daemons were tasks of one
  test program, not three processes, and their contacts were not recorded. Separate
  processes and a capture of every packet exist in N3's runs, but those have a
  relay. That the daemon uses no server by itself rests on those captures, and on a
  unit test that reads the transport's settings.
- *What it does not show.* Anything between two computers. And one case is known
  not to work: if both nodes of a pair get a new address at the same time and have
  no relay in common, they do not find each other.

**N3, home routers: held, on simulated ones.** Separate daemon processes in
network namespaces, with the kernel's own address translation, a relay of our own
and 20 ms of delay added at each hop. How each router treats port numbers was
measured first, not assumed.

| Part of the hypothesis | Outcome |
|---|---|
| Behind different routers that keep port numbers, two nodes reach each other directly | 9 of 9 tries, 3 in each run. The kill criterion, none in 3 of 3 runs, was not met. Packets passed both routers about 0.1 s after connecting (measured in 6 tries). In 5 of those 6 no message data used the relay later than 0.13 s after pairing; in one the last came 1.3 s after pairing |
| Behind a router that randomises port numbers, the relay carries everything, and it works | 20 messages each way, each once, in all three runs; nothing directly between the two routers |
| A direct connection survives the relay being stopped | The relay was killed for 40.9, 41.0 and 40.7 s. 20 messages each way arrived on the same connection, still direct |
| A node that restarts is reconnected without anybody doing anything | Killed with `kill -9`; connected again 0.5 s after it was started, in all three runs. The messages that waited came once and in order |

Measured besides, without a prediction: when a router's outside address changed,
messages passed again after 15.7, 15.6 and 16.2 s, and directly after 19.7, 19.7
and 23.8 s. Only in the last run: a rejected pairing left nobody trusted; a site
of 2,097,199 bytes was fetched in 0.74 s directly and in 1.36 s through the relay.

*Two runs later the same day*, 51263296689 and 51265837835, made for names (N7), ran
these phases again and every assertion in them held: a direct path in 6 of 6 tries, the
relay killed for 40.7 and 41.1 s without effect, the randomising router relayed. A killed
node was connected again after 4.3 s in one and 0.5 s in the other. In two of the six
tries the last data over the relay came 1.2 and 1.4 s after pairing.

- *The failure in the first run.* The rule "any contact with a server the test
  did not start makes the result void" was checked by capturing every packet. In
  run 51225103517 that check failed on **one packet of 5,220**: a multicast
  membership report (IGMP, 54 bytes) which the runner's kernel sent from an address
  the harness had given itself. No daemon sent it, it was addressed to no server,
  and it could not leave the machine. The harness had classified it wrongly and was
  corrected; the packet type was also switched off. The next two runs (5,955 and
  8,868 packets) had none. By the letter of the criterion the first run is not
  clean, so the claim about silence rests on the second and third.
- *What it does not show.* Real home routers; the address translation of providers
  and mobile networks; two routers in a row; two nodes behind one router; IPv6;
  packet loss; networks that block UDP; independent machines; another kernel's
  behaviour. That is N6, and N6 is not measured.

**N4, a site outlives its publisher: held, on one runner.** On the simulated
network the reader is created after the links to the publisher are cut, and is
paired with two of the three hosts. With real daemons, five of them in one process:
the publisher is shut down for good, and a reader that is paired with one host and
never with the publisher then fetches the site by its identifier. Its gateway
serves the exact bytes. When that host stops too, the reader still serves its own
copy. No step took a host's word for what the content is: a signature leads to the
record, and hashes to every byte.

- *What differs from the experiment as written.* With the daemons, the reader was
  started, and paired with its host, before the publisher stopped; only the fetch
  began afterwards.
- *What it does not show.* That a reader gets the **newest** version. A host can
  hold back a newer record, and nothing in the protocol proves it did not. Also not
  shown: that three hosts are three machines, or that anything survives longer than
  a test.

**N5, verified, not requested: no counter-example.** Injected: a host that returns
wrong bytes and wrong answers, a host whose disk lost every blob, one that lost only
the manifest, one that lost half of the chunks, two hosts with one failure-domain
label. In each, the number shown stayed at or below the number of hosts that had
passed an audit in the window. All on the simulated network; with daemons, only the
honest case and the shared label ran.

- *The word was wrong and was changed.* The hypothesis says "verified". What an
  audit shows is that a host could read up to 8 random blobs, at most 4 MiB, at that
  moment. The programs say **answered**.
- *What it does not show.* That two hosts keep separate copies: one could fetch the
  bytes from the other when it is asked. That a copy will exist tomorrow. That small
  losses are found quickly: a host that lost 1 % of a large site passes about 92 % of
  the audits, by arithmetic. "No counter-example" is about the scenarios that were
  written, not a proof.

**N6** is not measured. It needs machines the project does not have.

### Names: the hypothesis N7

A name such as `mycompany.example` that means the same for everybody, that its
owner can hand to somebody else, and that no administrator can take away, needs one
agreed order of events: who asked first, and whether "accept" or "cancel" came
first. The design is a small ledger kept by a fixed group of witnesses, in
[tur-names.md](architecture/tur-names.md); the decision is proposed in
[ADR-0031](adr/0031-tur-names.md); what happened to others who tried is in the
[naming evaluation](reports/tur-names-evaluation.md). The consensus rules are
published ones (Streamlet, 2020). No technique in it is new.

The next two paragraphs were written before any run and stand as they were. One
statement in them is out of date: a transport carries the ledger now, on one machine.

**What a successful run would show.** That the rules of the ledger and of the names
fit together, with one faulty witness of four, in the schedules that were tried.
**What it would not show.** That four independent operators exist or would behave;
that the ledger works over a real network, since no transport carries it; that a
larger number of schedules would not find a fault. Nor does it touch the problems
that are not technical: more than a third of the witnesses, here two, can keep any
operation out and leave no evidence; names that cost nothing are taken by scripts;
and a name that looks like a real one of the DNS is a different name.

#### What came out of N7, 23 December 2026

*This part is from the first runs. What was missing in it and came later the same day is
in the last column of the second table and in the part after it.*

**Held, in a narrower form than the hypothesis is written. Neither kill criterion was
met.** Runs: 51245346235 at commit `12aedd4` for everything simulated, and 51249210086 at
`a0d2296` for whole daemons. Three runs before were red, two of them for a wrong
expectation or preparation in a test, one for a line of style in a test. In none did the
safety test fail. The seeds are fixed, so the four runs of it are one search, repeated on
code that changed, and not four.

**The kill criteria.**

| Criterion | What ran | Met? |
|---|---|---|
| Any counter-example in the safety test | 300 schedules: 75 seeds in each of four groups; late, lost and overtaking messages, partitions, crashes in the middle of an action, restarts. In five of six one witness of four proposed two blocks, voted for all, withheld, served nothing or served forgeries. After each: do all honest nodes, the follower included, have the same final blocks and the same state where both have one? | **No.** None was found |
| Any step that needs trust in a single witness's word | Forged blocks and a lying witness against a follower; and reading the code for where a witness's word is used. A follower uses it as a hint to ask and for nothing else. How fresh an answer is needs signed statements of two thirds | **No.** None was found. The reading was done by the project itself |

What *is* trusted: whoever wrote the ledger's first document, and that at most one of four
witnesses is dishonest.

**The experiment as it was written, and what was carried out.**

| Written | Carried out in the first runs? | Later the same day |
|---|---|---|
| The demonstration with four witnesses and followers that are not witnesses, simulated | **Yes**, each step, for two names, with four honest witnesses | The same again (run 51267422379) |
| "One of them faulty" | **In part.** Registration, transfer and a new target ran with one witness down all the time, and with one that makes two blocks. Dead credentials and the shared history were not checked in those runs. The demonstration never ran with a witness that votes for everything, withholds or serves forgeries | **Carried out** for two kinds (run 51267422379): every step, for both names, with a witness that says nothing, and with one that makes two blocks and votes for everything. The other three then have the proof of both. **Still not:** the demonstration with one that withholds or serves forgeries. Those two are in the schedules |
| Adversarial schedules with those faults | **Yes. But the operations in them are announcements only,** not registrations or transfers. So "no follower ever reports an owner that was never final" was tested through equal states, never with owners that change in such a schedule | **Carried out** (run 51267422379): 128 schedules in which six people register, trade and recover three names. Whatever the follower said about an owner was so at the height it named |
| "The content stays reachable" | In the simulation there is no content, only the pointer to a site. With daemons the bytes were served | Also behind simulated routers (run 51265837835) |
| "The new owner publishes a new version" | Bob publishes **a separate site** and points the name at it. The old site's key is not handed over | Unchanged, and meant so |

**Beyond the experiment.** The same story with whole daemons over QUIC, with four
witnesses, and with one of them never started, and there with dead credentials and one
history of three followers. Also: two of four witnesses away, restarts, a follower that is
cut off, a stranger, a flood. All of it in one process on one machine. No daemon lied.

**What it does not show.** Everything the paragraph above lists, except that a transport
exists. Nor recovery, sub-names or changed keys with daemons, usual epochs of two
seconds, or clocks that disagree.

**What would make it stronger, next:** transfers and recoveries inside the schedules, other
seeds in every run, and the router experiment
([roadmap](architecture/tur-network-roadmap.md), step 13). *The first and the third were
done the same day:*

**N7, later on 23 December 2026. It held again, and neither kill criterion was met.**

*Simulated*, run 51267422379 at commit `545dcf1`, and before that run 51253287492 at `fef50d1`, the
same but for formatting, with the same seeds. The 300
schedules were replaced by 128 with trade; in 108 of them one witness of four is dishonest.
In them two people want the same name, every offer is accepted and cancelled at the same
moment, keys change and names are recovered, while messages get lost and nodes crash. At the
end the final blocks are executed again: one owner in each ownership epoch, each offer ended
in exactly one way, no honest witness voted twice. New besides: 48 schedules in which
witnesses crash while they vote, and 24 in which one loses its disk just then. In half of
those nobody says so, and then it **does** vote twice. That is why a witness without a record
of its votes is now silent for 66 epochs. The schedules contain no administrators, names
below names, guard, renewals or expiry, and the seeds are still fixed.

*Between processes*, run 51265837835 at commit `07674d5`: four witnesses and three followers
as seven processes in network namespaces of one machine, the followers behind simulated
routers. For this there was a hypothesis with four kill criteria of its own, written before
its first run in the [experiment's README](../services/tur-networkd/tests/nat/README.md#p10-a-name-changes-hands);
the results are there. **None of the four was met.** With one witness killed the name still
changed hands; with two away nothing became final and nobody said otherwise; the follower
that was cut off refused after its limit. The run before it, 51263296689, broke off through
a mistake in the harness and says nothing about the hypothesis.

*What it still does not show:* independent operators or computers, real routers or
distances, clocks that disagree, a lying witness that is a real process, more than four
witnesses, epochs of the usual two seconds, and recovery or sub-names with daemons. The green
run of the experiment is one run.
