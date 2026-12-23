<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Simulated home routers (hypothesis N3)

Whole TUR Network daemons, each behind a router that translates addresses, with
one relay. It runs on one GitHub Actions runner, in network namespaces.

> Two nodes behind different port-preserving routers reach a direct path; a node
> behind a router that randomises ports falls back to our relay and still works;
> an established direct connection survives the relay being stopped; a node that
> restarts is reconnected without human action. Kill criteria: no direct path in
> the port-preserving case in 3 of 3 runs means the transport choice is
> reopened; any contact with a server not started by the test voids the result;
> evidence from one runner is never described as independent machines.

## Result of run 51225103517

Commit `893f36f`, 2026-12-23, Linux 7.0.0-1020-azure, with the delay of 20 ms.
P0 to P7 ran and every assertion in them held. **P8 failed, so the run is red**,
because of one packet that the test's own network sent (below).

| | Measured |
|---|---|
| Port-preserving routers (P3) | A direct path 3 times of 3. The kill criterion is not met. Each time, 20 messages each way went from router to router, with 0 bytes to or from the relay. |
| Relay killed (P4) | 20 messages each way in 40.9 s arrived on the same connection, which stayed direct. All four nodes were back at the relay 14.7 s after it was started again. |
| Router that randomises ports (P5) | Relayed, as predicted. The messages arrived exactly once. |
| Node killed and started again (P6) | Connected after 0.5 s; the 3 messages arrived once and in order. |
| Another address outside (P7) | Messages arrived again after 15.7 s, through the relay; direct again after 19.7 s. |

**Why P8 failed.** The capture had one packet from 203.0.113.100, an address of
the harness, to 224.0.0.22. It is an IGMP report in which the kernel says that
the bridge of the test listens to the group 224.0.0.106. No router passes on
what is sent to 224.0.0.0/24, and no daemon sent it. The check knew only whole
pairs of test addresses, so it was right to fail. The other three checks for
silence held: no other interface, no other route, and no packet for elsewhere
at any router. Since then such packets are a class of their own (see
`traffic`), and the reports are switched off.

**What the results of that run say badly**, found by reading its capture and
logs again:

- `seconds_to_direct` is 1.0 every time because the daemon looks at the path
  once a second. In the capture, packets got through both routers 0.12 s after
  the nodes were connected, which is about 0.07 s *before* both had logged that
  they were paired. The last data through the relay followed about 0.1 s after
  pairing.
- P2 says `relayed` for its 6 messages. That was out of date: when the first of
  them was delivered, no data had gone through the relay for 0.18 s. The other
  two times, no message was sent before the path was direct.
- P4 says `mixed`, with 45 852 bytes to or from the relay while it was stopped.
  From one second after the kill until the new start, 93 packets came from its
  address: 30 TCP resets and 63 ICMP "port unreachable", which the kernel
  answers, without data of any program. To it went 30 attempts to connect
  over TCP, without data, and 66 UDP packets that ask for the own address. So
  no message went through the relay.

The harness measures all of this itself since then, and P5b was new after that
run. Run 51227722689 (commit `6309266`) had that harness and was green: every
phase of that time ran, and every assertion held.

**Since then the harness has changed again**: pairing has the step in which a
person compares the digits, and P2b and P9 are new. Run 51234890429 (commit
`f56ae4f`) had this harness and was green: every phase ran, P2b and P9
included, and every assertion held. P10 and P10b came after that. Their runs, and
what the other phases measured in the second of them, are
[below](#the-first-run-51263296689).

## Run it

By hand: workflow `exp-network`, scope `nat`. The results are in the artifact
`exp-network-nat`. `run.py` says at its top how it is called. The input `names`
is on; without it P10 and P10b are left out.

| File | |
|---|---|
| `run.py` | builds the network, runs the phases, writes the results |
| `rehearsal.py` | a part of `run.py --self-test`: P10 with invented programs and an invented clock, once without a fault and once with each of eight faults. It tests the harness and is no evidence about TUR. |
| `relay.rs` | the relay, `tur-test-relay`, built only with the feature `nat-test` |

The daemon is built without any feature, so it is the program people get. The
harness uses only its commands (`invite`, `join`, `confirm`, `site`, …). The
relay has a certificate of its own, which the daemon is given with `--relay-ca`;
the check of certificates is never off.

## The network

```
                   "internet", bridge br0, 203.0.113.0/24
   ┌──────────┬──────────┬────────┴─┬──────────┬──────────┐
 relay       r1         r2         r3         r4     .100 and .101:
  .10        .1         .2         .3         .4     the harness itself
              │          │          │          │
             n1         n2         n3         n4
      192.168.1.10   .2.10      .3.10      .4.10
```

The four witnesses of P10, w1 to w4, are on the bridge like the relay, without a
router: 203.0.113.11 to .14, UDP port 4433. Their namespaces are there from P0
on, and nothing runs in them before P10.

Every box is a network namespace. None is connected to the runner's own
network: only the nodes have a default route, and it ends at their router. IPv6
is off.

| Router | Rule (nftables) | What it does |
|---|---|---|
| r1, r2, r4 | `masquerade` | Keeps the source port if it is free, and uses the same one for every destination. |
| r3 | `masquerade random` | Takes a new random port for each destination ("symmetric"). |

All four let in only what answers something that went out to exactly that address
and port. Everything else is dropped, also when it is addressed to the router
itself. That second part matters: the first packet of a hole punch arrives
before the hole exists. If the router accepted it, connection tracking would
remember it and give the node behind it another port. P0 measures all of this
before any daemon starts.

A packet that leaves a router, the relay or a witness is delayed by 20 ms (`tc netem`), if
the kernel of the runner can do it. `environment.delay` in the results says
whether it did.

## Phases

| | What happens | What is asserted |
|---|---|---|
| P0 | the network is built | the routers behave as in the table; nobody has another way out |
| P1 | relay and four daemons start | each has the relay, and learned its outside address from it |
| P2 | n1 and n2 pair | 3 messages each way, sent at once, arrive exactly once |
| P2b | n4 uses a ticket of n1, and n1 rejects it | both are told; nobody trusts the other; the same ticket does not work again; no connection stays |
| P3 | direct path, three times | within 30 s both sides report it; 20 messages each way go from router to router in the capture |
| P4 | the relay is killed | 20 messages each way over more than 30 s arrive, on the same connection; from the relay's address come only refusals of the kernel, and no data goes to it over TCP |
| P5 | n1 and n3 pair | messages arrive exactly once; both sides report the path the capture shows |
| P5b | n1 and n4 pair as nodes of one person | n4 gets no peer and no address record but n1's; it refuses to send n2 a message; no packet goes between their routers |
| P9 | n1 publishes a site of about 2 MiB; n2 fetches it over the direct path and n3 through the relay | the gateway of each serves every file with the right bytes, and nothing under another name; in the capture the site went from router to router for n2 and through the relay for n3; no stream was given up |
| P10 | a name is registered and changes hands; four witnesses, three followers | see [below](#p10-a-name-changes-hands) |
| P10b | n1, n2 and n3 are started without names again, and n2 and n3 revoke each other | n1 is connected with both again; n2 and n3 are strangers; no packet goes to or from a witness for 5 s |
| P6 | n2 is killed and started again | the 3 messages sent meanwhile arrive exactly once, in order |
| P7 | r2 gets another address | nothing; it is measured whether and when messages arrive again |
| P8 | silence | every packet has two ends in the test, or comes from one and cannot leave the link; no router saw a packet for elsewhere; no message of the whole run is lost or repeated |

**Every pairing** does what two people do: the driver reads the six digits on
both computers, compares them, checks that nobody is trusted yet, and then
confirms on the one that invited.

P9 runs before P6, because n1 and n2 have a direct path then. The browser is
`http.client` of Python inside the namespace of the node. It sends the name of
the site in `Host`, so no name is looked up. If n3 had a direct path, the
capture is expected to show that, as in P5.

For the second and third time in P3, n1 and n2 start with new keys and new state
directories. The routers are not reset. In P5 a relayed path is the prediction,
not an assertion: a direct one would be a finding.

P5b follows the rule in the core: a node passes the address records of its peers
on to the other nodes of the same person, and those keep only records of nodes
they trust themselves. So n4 does not become a peer of n2. That n1 did send the
record cannot be seen, because the connection is encrypted and n4 drops it
without a line in its log. An own node that trusts the third node too is not
tested.

## P10: a name changes hands

**Run twice: first broken off by [a mistake in the harness](#the-first-run-51263296689),
then green ([results](#the-second-run-51265837835)).** What follows was written down
before the first run, and stands as it was.

> **Hypothesis.** A name changes hands between separate processes behind
> routers with one witness down, and a follower that is cut off refuses rather
> than serves what is stale.
>
> **Kill criteria.** Any follower reports an owner that was never final. The
> gateway serves a name while its follower is beyond the limit for staleness.
> The secret key of an owner is found outside the harness's directory for keys.
> Any packet of the ledger goes to an address the test did not set up.

Alice's daemon is n1, Bob's is n2, and n3, behind the router that randomises
ports, belongs to somebody who only reads. All three are started again as
followers of a ledger that is made in the run. The witnesses w1 to w4 are four
more daemons with keys and directories of their own. Each is made ready once with
`names witness-init`, before its first start and not before a later one: without
that a new witness is silent for 66 epochs.

| Genesis | | Why |
|---|---|---|
| witnesses | 4, so 3 have to agree | the smallest number that bears one failure |
| suffix | `ai` | the name in the brief; a real ledger should not offer it |
| epoch | 1000 ms | a proposal and its votes need 40 ms on the wire, and daemons look at the clock every 250 ms |
| age of an announcement | 3 s to 1 h | at least one epoch is required; the options count in seconds and hours |
| all others | as `tur-names genesis new` sets them | none of them runs out in this test |

| Step | What happens | What is asserted |
|---|---|---|
| 0 | each witness is made ready with `names witness-init`; witnesses and followers start | each has its role |
| 1 | | a quorum confirms what each follower has |
| 2 | Alice announces and registers `mycompany.ai` through n1 | final; n2 and n3 name the same owner |
| 3 | it shows a site of hers, which n3 fetches | the gateway of n3 answers under the name: 404 before the fetch, then the exact bytes and the four `TUR-` headers |
| 4 | **w4 is killed.** Alice offers the name to Bob | n2 lists the offer with both keys; all three still say Alice |
| 5 | Bob accepts through n2 | all three say Bob, epoch 2 |
| 9 | w3 is stopped too, and Bob appoints an administrator | undecided for 12 s, and no follower reports it; final once w3 is back; then w4 comes back, is not silent, and has the same height |
| 6 | Alice hands in what she signed before the transfer, and something signed now | `TUR-NAMES-OP-003` and `TUR-NAMES-OWNER-003`; the record is unchanged |
| 7 | Bob's own site | n3 serves the kept site in epoch 2, and Bob's after a fetch from n2 |
| 8 | | the same history at n1, n2 and n3, with the six steps in order |
| 10 | r3 drops everything between n3 and the witnesses | `names resolve` answers as of a time that stands still; more than 15 s after that time the gateway says 503; without the block it serves again |
| 11 | capture, logs and disks are looked at | the kill criteria, and who spoke with whom |

Step 9 comes before step 6 so that w4 is down for no longer than the story
needs. Step 11 is done also if the story breaks off, but not if the phase runs
into its limit of 480 s; then no kill criterion is judged.

- `measurements.steps` says for each step whether it `ran` to its end and
  whether all it asserted `held`. If one did not run, the phase is not green.
- `measurements.kill_criteria_met` has the four answers. `true` is a finding
  about TUR. `not known` means that no witness could be asked any more.
- Every owner that a follower told is compared with the final history at the
  height it told. Every answer 200 under the name is compared with the time in
  `TUR-Names-Verified-As-Of`, by a clock that is read before the question.
- `bytes_of_each_witness` and `bytes_between` count whole packets. The classes in
  `traffic` are `node-witness`, `witness-witness` and `witness-relay`; the last
  must not appear.
- The refusals in step 6 are decided by n1 itself, from the final blocks it has.
  No witness is asked, so the step does not show that a witness refuses too.
- A daemon uses one UDP port for everything, and all of it is encrypted. So the
  capture cannot tell whether two *paired* followers speak about the ledger. It
  can for n2 and n3, which had no packets for each other before they were paired
  in step 7. For the others there is only the log: every connection for the
  ledger was dialled by the follower and leads to a witness.

The people's keys are made in the run, in the directory `owners` of the work
directory, which is deleted at the end. If one is found in the results it is
removed, and the run counts as a harness error.

**P10 does not show, even if it is green:** that the witnesses are independent
(one person started them all, on one computer); real routers or real distances;
clocks that disagree, since all share one; a witness that lies; more than four
witnesses; or a ledger that is older than some minutes.

### The first run: 51263296689

Commit `05d20af`, 2026-12-23, Linux 7.0.0-1018-aws, with the delay of 20 ms.
**P10 broke off in step 0 because of a mistake in the harness. Nothing was
learned about the hypothesis**, neither for it nor against it. All other phases,
P10b included, ran, and every assertion in them held.

- **Why it stopped.** Step 0 asks each daemon for its role and looked for the
  answers of n1, n2 and n3. P3 replaces n1 and n2 twice, and the new ones are
  called n1-3 and n2-3. All seven daemons had the right role.
- **What the run said wrongly.** Its summary calls the result "against the
  hypothesis". Three checks of step 11 had failed because there was nothing to
  look at: no owner had been told, no page served and no key made. The four
  `false` in `kill_criteria_met` meant as little for the first three.
- **What can be seen of the ledger** in the two seconds it ran: the four
  witnesses were connected with each other and with the three followers. No
  witness was silent. All seven had the standing `current`, at height 0, because
  a ledger without operations makes no blocks. Each witness exchanged about
  78 kB with the followers and sent about 100 kB to the others. No packet of the
  ledger had another address at its end, and P8 held with the witnesses there.

Changed since then, and in the second run:

- A place (n1) and the name of the daemon that is there (n1-3) are two things.
  Step 8 had the same mistake and would have ended the next run.
- What the harness has to bring about itself is not an assertion about TUR any
  more. If it fails (roles, a witness that was to be killed, the block in r3),
  the phase is a `harness error`.
- A check of step 11 that has nothing to look at is **not judged**: `held` is
  `null`. A kill criterion is `true` only if something was found, `false` only if
  something was looked at, and otherwise `not judged`, which also replaces the
  `not known` above. If the story comes to its end and something is not judged,
  that is a `harness error` too.
- The invented daemons of `rehearsal.py` have the names that real ones have after
  P3. With them the self-test finds both mistakes in the harness of that run.

### The second run: 51265837835

Commit `07674d5`, 2026-12-23, Linux 7.0.0-1020-azure, with the delay of 20 ms.
**Green: every phase ran and every assertion held.** In P10 all twelve steps came to
their end, 69 assertions held, and it took 68.7 s. The hypothesis held in this one
run, and none of the four kill criteria was met.

| Kill criterion | What was looked at | Met |
|---|---|---|
| A follower reports an owner that was never final | 14 different answers of the followers about the owner, each compared with the final history at the height it named | no |
| The gateway serves a name beyond the limit | 53 answers 200 under the name, all at n3. The oldest confirmation behind one was 14.98 s old, and the limit was 15 s | no |
| A secret key of an owner outside its directory | State directories, operations and logs. The search found the keys where they belong | no |
| A packet of the ledger to somebody else | Every packet to or from a witness | no |

| | Measured, in seconds |
|---|---|
| A quorum confirms, from the start of a follower (step 1) | at most 0.67, 0.48 and 0.28 for n1, n2 and n3 |
| Announcement final; registration final at n1; known at all three (step 2) | 2.33; 6.34; 7.34. At least 3 of them are the age that an announcement must have |
| Alice's site as the target: final; known at all three (step 3) | 2.53; 3.54 |
| The offer, **with w4 killed**: final at n1; listed at n2 (step 4) | 4.32; 5.28 |
| The acceptance, with w4 down: final at n2; known at all three (step 5) | 8.86; 8.89 |
| With w3 stopped as well, the operation stayed undecided for (step 9) | 12.45, asked 25 times, and no follower reported it |
| From the start of w3: that operation final; known at all three | 4.10; 4.12 |
| From the start of w4: the same final height as the others; all followers confirmed | 0.27; 0.31 |
| Bob's site as the target: final; known at all three (step 7) | 3.51; 3.53 |
| From the cut until the gateway of n3 answers 503 (step 10) | 14.29. The limit counts from the last confirmation, which was before the cut |
| From the end of the cut until n3 serves the name again | 0.86 |

- **The refusals** of step 6 had the codes that were expected. n1 made them itself, so
  nothing here shows that a witness would refuse as well.
- **w4 after `SIGKILL`** had its record of votes and was not silent. No witness had
  evidence against another. That is no proof that none voted twice: it says that
  nobody noticed.
- **Bytes of whole packets**, from the followers, to them, and to the other witnesses:
  w1 136 kB, 673 kB, 1085 kB; w2 134, 672, 1087; w3 214, 694, 1053; w4 173, 434, 710.
- **The rest of the run:** a direct path 3 times of 3 (P3); the relay killed for 41.1 s
  without effect (P4); the site in 0.74 s directly and 1.37 s through the relay (P9);
  n1 connected with both others 0.9 s after the names were switched off (P10b); n2
  back 0.5 s after it was killed (P6); messages after 15.7 s and a direct path after
  25.9 s with another address outside (P7); 24 266 packets captured, none dropped, none
  to a stranger (P8).

It is **one** run of a story in which nobody lies. The administrator in it is Bob's, so
it does not show that one of Alice's loses their rights.

## Reading the results

`run/summary.md` is the table; `run/results.json` has everything. It is written
again after every step, so it is there even if the run is cut off.

| `outcome` of a phase | Meaning |
|---|---|
| `assertions held` | It ran, and what was expected was measured. |
| `assertion failed` | It ran, and something else was measured. **This is a result**, see `assertions`. |
| `harness error` | The experiment itself broke. It says nothing about the daemon. |
| `not run` | `status` says why. |

The run is red in each of the last three cases. The verdict and the exit code
say which it is: 1, an assertion failed, a result against the hypothesis; 2, the
harness broke, no result; 3, a phase did not run. If the harness broke and an
assertion failed as well, it is 2, and the verdict names both. A phase that
stopped at a failed assertion has the `status` `broke off`.

- `measurements` has the numbers. In P3, `outcomes` has one entry for each time,
  and `kill_criterion_met` is true if none was direct.
- `seconds_after_pairing` counts from when both daemons had logged `paired`; a
  negative number is before that. `packets_get_through_both_routers` and
  `last_data_with_relay` come from the capture. `logged_as_direct` comes from
  the daemons, which look once a second.
- `first_messages` has 3 messages of 8000 bytes each way, sent at once after
  pairing, and how many of them can have gone through the relay at most.
- `payload_…` counts what programs sent, without headers: UDP between routers,
  and TCP with the relay, because messages go through it over TCP only.
- `relay_contact` in P4 has what came from the relay's address and what went to
  it: while it was killed, while it was stopped, and after it was started again.
- `way_by_capture` is `direct` or `relayed` if the bytes on the bridge can only
  be explained that way, and `mixed` otherwise.
- `n2` and `n3` in P9 have the seconds from the command to the end of the fetch,
  and the bytes that programs sent each way meanwhile.
- `traffic` has the packets and bytes for each pair of addresses. `class` is
  `node-relay`, `router-router`, those of P10, `harness` (the probes, and ARP),
  `link-local, cannot be routed` (from a test address to 224.0.0.0/24 or a
  broadcast address), or `stranger`, which must not appear.
- tcpdump drops what it has not read when it is told to end, so the capture says
  nothing about the last second (`last_packet_seconds_before_the_end`).
- `run/P*/` has the rules and the connection table of each router after the
  phase. `run/*.log` are the logs, and `run/internet.pcap` the first 96 bytes of
  each packet.

Tickets are secrets, so none is in the log or the artifact. If one is found
there it is removed, and the run counts as a harness error.

## What this does not show

- **Independent machines.** It is one kernel, one clock and one processor.
- **Real home routers.** This is the address translation of Linux. Many routers
  are built on it, but with other settings and time limits, and others are not.
- Two routers in a row, as with providers that share one address among
  customers (CGNAT).
- Loss, congestion, reordering, or a network that blocks UDP.
- IPv6, a router with UPnP, and two nodes behind the same router.
- That it stays that way: the whole run takes minutes.
