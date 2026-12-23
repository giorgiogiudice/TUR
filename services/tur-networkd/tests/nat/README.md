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

## Run it

By hand: workflow `exp-network`, scope `nat`. The results are in the artifact
`exp-network-nat`. `run.py` says at its top how it is called.

| File | |
|---|---|
| `run.py` | builds the network, runs the phases, writes the results |
| `relay.rs` | the relay, `tur-test-relay`, built only with the feature `nat-test` |

The daemon is built without any feature, so it is the program people get. The
harness uses only its commands (`invite`, `join`, `send`, `status`, …). The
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

A packet that leaves a router or the relay is delayed by 20 ms (`tc netem`), if
the kernel of the runner can do it. `environment.delay` in the results says
whether it did.

## Phases

| | What happens | What is asserted |
|---|---|---|
| P0 | the network is built | the routers behave as in the table; nobody has another way out |
| P1 | relay and four daemons start | each has the relay, and learned its outside address from it |
| P2 | n1 and n2 pair | 3 messages each way arrive exactly once |
| P3 | direct path, three times | within 30 s both sides report it; 20 messages each way go from router to router in the capture |
| P4 | the relay is killed | 20 messages each way over more than 30 s arrive, on the same connection |
| P5 | n1 and n3 pair | messages arrive exactly once; both sides report the path the capture shows |
| P6 | n2 is killed and started again | the 3 messages sent meanwhile arrive exactly once, in order |
| P7 | r2 gets another address | nothing; it is measured whether and when messages arrive again |
| P8 | silence | the capture has only addresses of the test; no router saw a packet for elsewhere; no message of the whole run is lost or repeated |

For the second and third time in P3, n1 and n2 start with new keys and new state
directories. The routers are not reset. In P5 a relayed path is the prediction,
not an assertion: a direct one would be a finding.

n4 only starts and finds its address. That own nodes tell each other about a
third one is not tested here.

## Reading the results

`run/summary.md` is the table; `run/results.json` has everything. It is written
again after every step, so it is there even if the run is cut off.

| `outcome` of a phase | Meaning |
|---|---|
| `assertions held` | It ran, and what was expected was measured. |
| `assertion failed` | It ran, and something else was measured. **This is a result**, see `assertions`. |
| `harness error` | The experiment itself broke. It says nothing about the daemon. |
| `not run` | `status` says why. |

- `measurements` has the numbers. In P3, `outcomes` has one entry for each time,
  and `kill_criterion_met` is true if none was direct.
- `seconds_to_direct` comes from the logs of the two daemons, which look at the
  path once a second.
- `way_by_capture` is `direct` or `relayed` if the bytes on the bridge can only
  be explained that way, and `mixed` otherwise.
- `traffic` has the packets and bytes for each pair of addresses. `class` is
  `node-relay`, `router-router`, `harness` (the probes, and ARP), or `stranger`,
  which must not appear.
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
