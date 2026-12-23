<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network: roadmap

**Status, 23 December 2026:** a plan. Step 0 is written. Step 1 is
implemented and tested on a simulated network (run 51214114849, commit
`2b914c3`; code at `57fd819` of `feat/tur-network`). Everything after it is
being written or not started. No dates are given, and none should be read
into the order.

- Design: [tur-network.md](tur-network.md)
- Proposed decision: [ADR-0030](../adr/0030-tur-network.md)
- What exists in the project: [assessment](../reports/tur-network-assessment.md)
- Evidence for the choices: [technology evaluation](../reports/tur-network-technology-evaluation.md)
- What can go wrong: [threat model](tur-network-threat-model.md)
- Hypotheses N1 to N6 and their kill criteria: [frontier.md](../frontier.md)

This is deliverable D of the owner's brief. It also holds the component
dependency map that the brief's phase 0 asks for (section 2).

---

## 1. How to read this

**Complexity** is one of four words, with one line of reason. It is not a
duration.

| Word | Meaning |
|---|---|
| small | Known work in code that exists, inside one component |
| medium | Known work that needs a new part or touches a second component |
| large | Several new parts, or the first of its kind in the project |
| research | Nobody knows whether it can be done as wished. It is an experiment with a kill criterion, not a deliverable |

**Evidence** has five levels. A result is always reported with its level,
and a lower level is never described as a higher one.

| Level | What ran | What it can show |
|---|---|---|
| E1 | Whole nodes in one process, on a simulated network, on one CI runner | That the rules of the protocol fit together |
| E2 | Several processes on the loopback interface of one CI runner | That the protocol survives a real transport and real encryption |
| E3 | Processes in network namespaces with simulated routers, on one CI runner | That the transport gets through the kinds of router that were simulated |
| E4 | The owner's computers on different real networks | That it works on those networks, operated by one person |
| E5 | Computers operated by different people | Independent operation. The brief's success criteria ask for this level |

The project can produce E1 to E3. It cannot produce E4 or E5 today
(section 5).

**Kill and pivot criteria.** For the registered experiments N2 to N5 the
criterion in [frontier.md](../frontier.md) is the one that counts, and it
is quoted here. For other steps this document proposes a criterion; it
becomes binding when it is entered on the frontier page before the first
measurement.

**How CI is used.** Every step is compiled and tested only in CI. The
workflow `exp-network` is started by hand, by the lead, one run at a time.
Before each hand-started run the harness is reviewed, and each phase of a
run uploads its evidence when it ends, so that a runner that dies loses
nothing already measured.

---

## 2. Dependency map

```mermaid
flowchart TB
    S0["Step 0<br/>Assessment, evaluation,<br/>threat model, decision record"]
    S1["Step 1<br/>Protocol core<br/>implemented, simulated network"]
    S2["Step 2<br/>Repair the four weaknesses"]
    S3["Step 3<br/>Real transport, daemon,<br/>control socket"]
    S4["Step 4<br/>Content, sites, hosting, audits"]
    S5["Step 5<br/>In the system: unit, gateway,<br/>Settings page, tools for P@x"]
    S6["Step 6<br/>A person's identity, recovery,<br/>encrypted storage"]
    S7["Step 7<br/>Sync of shared data"]
    S8["Step 8<br/>Compute"]
    S9["Step 9<br/>AI: whole requests to a trusted peer"]
    S10["Step 10<br/>SDK and a complete application"]
    S11["Step 11<br/>Public participation<br/>not planned in ADR-0030"]

    ADR{{"ADR-0030 accepted"}}
    OSB["An operating-system sandbox:<br/>seccomp, Landlock, cgroup limits<br/>does not exist in the project"]
    MACH["Real machines on real networks<br/>the project has none"]

    S0 --> S1 --> S2 --> S3 --> S4
    S0 --> ADR
    ADR --> S5
    S3 --> S5
    S4 --> S5
    S4 --> S6
    S2 --> S6
    S3 --> S7
    S6 --> S7
    S4 --> S8
    OSB --> S8
    S3 --> S9
    S5 --> S9
    S5 --> S10
    S6 --> S10
    S7 --> S10
    S8 --> S10
    S6 --> S11
    S8 --> S11
    MACH -. "needed for evidence E4 and E5" .-> S3
    MACH -.-> S4
    MACH -.-> S11
```

Three things outside the steps decide the pace: the decision record, the
operating-system sandbox, and machines.

---

## 3. The steps

### Step 0. Assessment and decisions

| | |
|---|---|
| **Objective** | Know what exists, choose the foundation, and write down what is and is not promised |
| **Depends on** | Nothing |
| **Tasks** | The [assessment](../reports/tur-network-assessment.md); the [technology evaluation](../reports/tur-network-technology-evaluation.md); the [threat model](tur-network-threat-model.md); the design ([tur-network.md](tur-network.md)); [ADR-0030](../adr/0030-tur-network.md); this roadmap; hypotheses on the frontier page |
| **Risks** | The documents describe more than the code does. Each therefore names a commit and a CI run, and marks the rest as design |
| **Testing** | None. These are documents |
| **Success** | The owner can accept, change or refuse ADR-0030 from what is written |
| **Kill or pivot** | The owner refuses the foundation. Then steps 2 onward stop, and the core stays an experiment |
| **Complexity** | medium: much reading, no new mechanism |
| **State** | Written. ADR-0030 is Proposed |

### Step 1. The protocol core

| | |
|---|---|
| **Objective** | Identity, pairing, trust, admission, messages and reconnection as a deterministic state machine with no sockets |
| **Depends on** | Nothing in the project beyond `tur-core` |
| **Tasks** | Done at `57fd819`: the modules of [tur-network.md](tur-network.md), section 4; the offline command line; the simulator. Open: a CI run of the tree as committed, because the first run ended red by design before the lockfile and formatting were committed |
| **Risks** | A simulation shows that rules fit together and nothing more. The crash that repeats a message is known and no test exercises it |
| **Testing** | E1: 93 unit tests, 6 of the command line, 11 with whole nodes, 3 against the schema |
| **Success** | Hypothesis N1: three nodes pair by ticket, exchange messages exactly once, and carry on after one leaves and returns. Recorded as "supported on a simulated network only" |
| **Kill or pivot** | N1: "A message lost or delivered twice, or a node that nobody admitted being served". It was entered after the run, so it describes; it did not predict |
| **Complexity** | medium: one component, no new dependency, but a protocol of our own |
| **State** | Implemented and tested at E1 (run 51214114849, commit `2b914c3`) |

### Step 2. Repair the four weaknesses

| | |
|---|---|
| **Objective** | Close what the threat model found in the committed core before it is used between computers |
| **Depends on** | Step 1; the owner's answer to questions 4 and 10 of the design |
| **Tasks** | W1: an own-node pairing gives nothing until the person has confirmed the six digits on the inviting node; later, a commitment so that the digits cannot be matched by trying keys. W2: send the existing signed revocation to the person's own nodes, and honour one received from an own node. W3: a rate limit for trusted peers, for each peer and in total. W4: waiting messages encrypted on disk, once a key can be kept where other programs cannot read it. Also: a test that crashes a node between handing over a message and recording it |
| **Risks** | W1 changes the pairing protocol, so `tur/pair/1` may become `tur/pair/2`. Nothing is released, so no node depends on the old one. W2 without a person's signed list of nodes trusts any own node to revoke, which is the right rule only while own nodes are few |
| **Testing** | E1: new tests on the simulated network for each: a stolen ticket for an own node receives no address record before confirmation; a revocation on one node closes the peer on the others; a flooding trusted peer is slowed and others are not |
| **Success** | The four rows of the threat model's section 4 that describe W1 to W4 can be rewritten without the fault |
| **Kill or pivot** | If confirmation before trust cannot be done without a second trip between the people, keep the present form for `peer` pairings and require it for `own-node` only |
| **Complexity** | W1 medium: a protocol change with a new state. W2 small: the format exists. W3 small: the limiter exists. W4 medium: it waits for key storage |
| **State** | Not started |

### Step 3. A real transport, the daemon and the control socket

| | |
|---|---|
| **Objective** | The same behaviour as step 1 over real, encrypted, authenticated connections; a first interface for programs |
| **Depends on** | Steps 1 and 2 (W1 and W2 before any use between real computers) |
| **Tasks** | `tur-networkd` around the core with iroh 1.7.0, minimal features, nothing from its maker's servers. The control socket with JSON lines. A user unit that exists only when switched on. A relay of our own for tests. Every crate and licence of the tree stated in the pull request, as Cargo reports them in CI. A watch on the transport's advisories, by hand. Limits on connections and streams in the shell, which the core's contract leaves to it |
| **Risks** | The first asynchronous runtime and about 228 crates on a person's computer. The transport's maker is one company without an audit. A feature that contacts the maker's servers by default would break ADR-0030, decision 1. The seam between core and shell: a wrong identity reported once makes every check worthless. The daemon runs with all the person's rights |
| **Testing** | E2 (N2): three daemons on loopback, every contact recorded. E3 (N3): network namespaces with routers that keep port numbers and routers that randomise them, a relay of our own, three runs. No E4 or E5 without machines |
| **Success** | N2: three daemons do what N1 does "over real QUIC connections, each side authenticated by its node key, with no relay and no discovery service". N3: a direct path through port-keeping routers, relay fallback through randomising ones, a direct connection that survives the relay stopping, reconnection after a restart without anybody doing anything |
| **Kill or pivot** | N2: "It needs any server outside the three processes". N3: "No direct path in the port-preserving case in 3 of 3 runs: the choice of transport is reopened. Any contact with a server the test did not start makes the result void". Also the five conditions of the evaluation's section 3.2. The pivot is quinn alone with our own relay, for local networks and relayed connections |
| **Complexity** | large: the project's first daemon, first asynchronous code on a person's computer, first network test with more than one process |
| **State** | Being written. Nothing committed at `57fd819` |

### Step 4. Content, sites, hosting and audits

| | |
|---|---|
| **Objective** | A site published on one node is held by others and can be fetched and checked from its identifier alone |
| **Depends on** | Step 1 for the formats; step 3 to move real bytes |
| **Tasks** | Chunks and manifests with SHA-256 and an algorithm byte. Site keys and the chain of numbered, signed records. A store on disk with pinning and collection. Fetching from several holders with every chunk checked. Hosting off until switched on, with a quota in code. Audits, and the count of copies by failure domain. The portable site package. The abilities `blob-fetch` and `blob-store` put to use |
| **Risks** | Until step 6 a host can read what it holds: private data belongs on own nodes only. An audit cannot show that hosts are independent or that content will be there tomorrow. Parsers for content from other nodes are new attack surface and need fuzzing. Equivocation is noticed only by a node that sees both records |
| **Testing** | E1 for formats, chains and the counting rule under injected faults (N5). E2 and E3 for one publisher, three hosts and one reader with the publisher stopped (N4) |
| **Success** | N4: fetched and verified "from its identifier alone, by a node that never met the publisher, after the publisher has left". N5: the number of copies shown "is never higher than the number of hosts that passed an audit within the freshness window, with hosts in one failure domain counted once" |
| **Kill or pivot** | N4: "Any step has to trust a host's word instead of a signature or a hash". N5: "One counter-example". Pivot for the hash: files above 1 GiB, or audits so frequent that a whole chunk for each answer is noticed, bring the second algorithm forward (evaluation, section 0.3) |
| **Complexity** | large: four new formats, a store, and the first quota in the pillar |
| **State** | Being written. Nothing committed at `57fd819` |

### Step 5. In the system

| | |
|---|---|
| **Objective** | A person can switch it on, pair, and open a site in a browser, on an installed TUR |
| **Depends on** | ADR-0030 accepted; steps 3 and 4; the desktop programs being in the image at all, which they are not today |
| **Tasks** | The component in the image (`image/programs.tsv`, the container ignore file, the `COPY`). The user unit, not enabled. The loopback gateway at `http://<site id>.localhost:<port>/` with strict `Host` checking, static sites only. A Settings page, never called "Devices", with a permanent address (question 11). `org.tur.Network1` when the page needs it. Read-only tools for P@x, and its route to a per-user daemon (question 9). A check in the image tests that a fresh system contacts nothing |
| **Risks** | The gateway is a web server on a person's computer: DNS rebinding and one site reading another are the classic faults, hence one origin for each site. A page that makes pairing look casual teaches people to admit anybody. The first network-facing TUR program in the image |
| **Testing** | Unit and scenario tests for the gateway (a wrong `Host` header is refused). The image's own boot test, with a check that the unit is not running and no socket is open. Reference pictures for the page, as for the other Settings pages |
| **Success** | On a booted image: participation off, nothing listening. Switched on by the person: pairing with a second instance and opening a site through the gateway |
| **Kill or pivot** | A fresh image makes any contact, or listens on anything, with participation off: the component leaves the image until that is fixed. No trusted way to confirm exists and the page is the only guard: pairing stays in the command line as well |
| **Complexity** | large: touches the image, the desktop and P@x for the first time, each under its own rules |
| **State** | Not started. Blocked on the decision record |

### Step 6. A person's identity, recovery, and encrypted storage

| | |
|---|---|
| **Objective** | A peer can hold my data without being able to read it, and I can lose a node without losing my identity |
| **Depends on** | Steps 2 and 4; a decision record for encryption with its new dependencies; a decision record for a person's identity |
| **Tasks** | A signed list of a person's nodes: add, revoke, a recovery key that is a member and not the root. Revocation carried by that list. A paper key. A random key for each file; chunked authenticated encryption; keys wrapped with HPKE to nodes and people; signed wraps. Groups by epoch keys. Key rotation. Recovery tested by destroying a node's state |
| **Risks** | New cryptographic crates in a second generation beside the reviewed ones. Mistakes here are silent and permanent. A storage node still sees sizes, counts, timing and who asks. Encrypted content means a host does not know what it holds, which raises the legal questions of the evaluation's appendix. Losing every node and the paper key is final |
| **Testing** | E1 with test vectors from the standards. E2: a host that is given only ciphertext; a removed member who cannot read what is written after removal; recovery from the paper key |
| **Success** | Addendum milestone 3 at E2 or E3: only authorised identities decrypt; integrity, access restriction, key rotation and recovery each shown by a test |
| **Kill or pivot** | No implementation of the key-wrapping standard passes the licence check and a review: store private data on own nodes only and stop at transport encryption. Group keys prove too complex to get right: support a person's own nodes and named individuals, no groups |
| **Complexity** | large for a person's identity and file encryption. research for group keys with removal that people can understand |
| **State** | Designed. Not started |

### Step 7. Sync of shared data

| | |
|---|---|
| **Objective** | An application's data is the same on a person's nodes after they have exchanged changes, with offline work and conflicts handled |
| **Depends on** | Step 3; step 6 before anything private is synchronised with another person |
| **Tasks** | An existing CRDT engine behind a narrow interface of the project. A thin sync protocol over the node's streams. The ability `sync`. A small application that works across three nodes with no backend |
| **Risks** | The engine keeps history, so data grows and deletion is not erasure. Eventual consistency surprises people who expect "saved". The engine's format becomes data people keep |
| **Testing** | E1 with partitions and reordering on the simulator. E2 with three daemons, one offline while the others change the same data |
| **Success** | The brief's phase 3: a demonstration application across three nodes without a central backend, offline work, conflicts resolved, at E2 or E3 |
| **Kill or pivot** | To be entered on the frontier page before measuring: a limit on how fast stored history may grow for the demonstration application. Beyond it: synchronise files by version and leave documents alone |
| **Complexity** | large: a new dependency with its own data model, and the first application on the network |
| **State** | Designed. Not started |

### Step 8. Compute

| | |
|---|---|
| **Objective** | One node gives a sandboxed task to a trusted peer and gets a result it can check |
| **Depends on** | Step 4 (a task and its input are content); an operating-system sandbox with seccomp, Landlock and cgroup limits, which the project has not built anywhere; a decision record for compute |
| **Tasks** | The sandbox first, as a part other components can use. A WebAssembly runtime with its minimal feature set, core modules only, no system interface, three host functions. A fuel budget and a wall-clock limit. Task manifests. Manual approval by the worker's person, before any policy mode. Replication with commit and reveal; known-answer tasks. The ability `compute-run`. The licence review's two entries (the exception the check relies on; minimal features only) |
| **Risks** | The runtime had three escapes from its sandbox in default settings in 2026, so the second sandbox is not optional. Two workers who agree to lie are not caught. Results differ between machines unless the task is strictly deterministic. A person's computer running somebody else's code is the most serious thing this pillar does |
| **Testing** | Unit tests of the sandbox by trying to leave it. E2: a task run by two workers; a worker that returns a wrong result; a task that exceeds its budget. An interpreter as a second engine in CI, to notice a fault in one runtime |
| **Success** | The brief's phase 4 and addendum milestone 4 at E2 or E3: a task submitted, run in isolation, a result that replication confirms. At E5 only with another person's machine |
| **Kill or pivot** | The sandbox cannot be built on the image's kernel as wished: no compute. The runtime's minimal feature set does not pass the licence check in CI: the interpreter only, at its speed. To be entered before measuring: the overhead beyond which replication makes the work pointless |
| **Complexity** | large: the project's first system-call filter and resource limits, and a new runtime. The verification beyond "detects lone cheats" is research |
| **State** | Designed. Not started |

### Step 9. AI: a whole request to a trusted peer

| | |
|---|---|
| **Objective** | A person whose computer cannot run a model uses one on a trusted peer's computer, with that peer's consent |
| **Depends on** | Steps 3 and 5; local AI as it exists |
| **Tasks** | A proxy of the daemon on loopback, reached by the existing provider layer as one more OpenAI-compatible address. An ability for it. Limits set by the serving person. A plain statement to the asking person that the peer sees the whole prompt |
| **Risks** | The prompt is readable by the peer; this is for people who trust each other with that. A model running for others uses power and wears hardware; limits and a visible indicator are needed. No GPU exists on CI runners |
| **Testing** | E2 with a stand-in for the engine, as the local AI tests already use. A real model only on a real machine |
| **Success** | Addendum milestone 5 in its reduced form: a whole request from one node answered by a model on another, inside a group of people who paired. "The network schedules execution" among strangers is not part of it |
| **Kill or pivot** | To be entered before measuring: the delay added by the route beyond which people would not use it |
| **Complexity** | medium: the provider layer and local AI exist; the proxy and the consent are new |
| **State** | Designed. Not started |

Addendum milestones 6 and 7 (a distributed training experiment, a federated
experiment) are **research**. They belong on the frontier page, each with a
kill criterion set first, and are not steps of this roadmap. The
evaluation's part 2 D says what to expect.

### Step 10. The SDK and a complete application

| | |
|---|---|
| **Objective** | A developer builds an application on identity, network, storage, sync and compute through one documented interface |
| **Depends on** | Steps 5 to 8. The control socket of step 3 is the interface underneath |
| **Tasks** | A blocking Rust library over the control socket. Permissions for applications, which the project has no general model for. Documentation and examples. One complete application that keeps working when nodes leave |
| **Risks** | An interface frozen too early. Permissions designed for one pillar that the rest of TUR then has to live with |
| **Testing** | The application itself, at E2 and E3, with nodes stopped during use |
| **Success** | The brief's phase 5 and addendum milestone 9, with "distributed backend execution" in the reduced form step 8 allows |
| **Kill or pivot** | Nobody outside the project can build the example from the documentation alone: the interface is not ready to freeze |
| **Complexity** | medium for the library. large for application permissions, which is a decision for all of TUR |
| **State** | Designed. Not started |

### Step 11. Public participation

| | |
|---|---|
| **Objective** | Serving, or being served by, nodes that nobody admitted |
| **Depends on** | Everything above; the fifteen conditions of the threat model's section 7; answers from a lawyer; a decision record of its own |
| **Tasks** | Not planned. The brief's phase 7 lists what to investigate: bootstrap diversity, resilience, protocol versioning, governance, discovery at scale, abuse prevention, monitoring, incentives, interoperability. Measurable targets for scale are to be set in that record, as the brief asks, and tested |
| **Risks** | False identities; abuse; liability; the need for servers somebody runs. Every tokenless scheme for trading storage or compute among strangers that the evaluation found was withdrawn, while tokenless systems that do not trade still run |
| **Testing** | Cannot be tested with a handful of machines. The brief says so itself |
| **Success** | To be defined in its own record |
| **Kill or pivot** | From the threat model: if no position on false identities is found that works without a central party or a cost of entry, "stage 3 should not happen" |
| **Complexity** | research |
| **State** | Not planned in ADR-0030. Addendum milestone 8, the marketplace, is part of this question |

---

## 4. How this maps to the brief

### 4.1 The brief's phases

| Phase | The brief asks for | Step | What is covered, and what is not |
|---|---|---|---|
| 0 | Assessment, target architecture, dependency map, technology comparison, threat model, roadmap, decisions; no rewrite | 0 | Covered by the six documents. Nothing in the existing project was changed |
| 1 | Node identities, secure connections, discovery, node management, diagnostics, recovery, a minimal developer interface; three to ten computers; different networks | 1, 2, 3 | Identity, pairing, admission, messages and recovery: implemented at E1. Secure connections, discovery beyond exchanged addresses, the interface: being written. **The success criterion asks for three independently operated computers: E5, which the project cannot produce** |
| 2 | Content addressing, chunking, verification, encrypted transfers, replication, retrieval, availability monitoring, sync | 4, and 6 for encryption at rest | Being written. Encrypted transfer comes with the transport of step 3. Sync is step 7 |
| 3 | A sync framework, offline operation, conflict resolution, an application on three computers | 7 | Designed |
| 4 | Sandboxed deterministic WebAssembly on the processor; manifests, limits, scheduling, verification, permission | 8 | Designed. "Worker registration" and "scheduling" are among trusted peers, not a public pool |
| 5 | SDK, application permissions, interfaces, documentation, examples | 10 | Designed. The control socket of step 3 is the first part |
| 6 | Local intelligence in node management; policy-driven scheduling; distributed inference experiments | 9, and P@x's tools in step 5 | Designed. P@x explains and diagnoses; it does not decide. Inference is a whole request to one peer |
| 7 | Infrastructure for large scale | 11 | Not planned in ADR-0030 |

### 4.2 The addendum's milestones

| Milestone | The addendum asks for | Step | What is covered, and what is not |
|---|---|---|---|
| 1 | A static site published from a person's computer, fetched by another, with an authenticated identity and address | 4, and the gateway of step 5 | Being written. The other user is a paired peer, not anybody |
| 2 | The site on three independent machines; publisher disconnected; still reachable | 4 | Being written; N4 at E2 and E3. "Independent machines" is E5 |
| 3 | Encrypted personal files held by others; only authorised identities decrypt; rotation and recovery | 6 | Designed |
| 4 | A sandboxed task run by another machine with a verifiable result | 8 | Designed. "Verifiable" means confirmed by replication, not proved |
| 5 | A participant's GPU answers another's approved inference task | 9 | Designed, in the reduced form of a whole request inside a trusted group. No CI runner has a GPU |
| 6 | A small distributed training experiment compared with central training | none | An experiment for the frontier page. Not a product step |
| 7 | A federated experiment with datasets kept local | none | The same |
| 8 | A marketplace with accounting, quotas, compensation and disputes | 11 | Not planned at open scale. Inside a private pool: accounting displayed, nothing enforced or traded |
| 9 | A complete application that keeps working when nodes leave | 10 | Designed; after milestones 1 to 4 |

---

## 5. What cannot be shown without real, independently operated machines

The project compiles and tests on hosted CI runners. It has no hardware
runner, and its own rule is: "Tests that need real hardware are recorded as
**not run** until a hardware runner exists" (`AGENTS.md`).

What stays "not run" whatever CI does:

| Claim | Why CI cannot show it | Level needed |
|---|---|---|
| Two nodes behind real home routers reach each other directly, and how often | Simulated routers behave as they were written to | E4; N6 needs many networks |
| Relay fallback across the internet | One runner has one network | E4 |
| "Three independently operated computers" (the brief's phase 1) | One runner is one operator | E5 |
| "Three independent machines" hold a site (milestone 2); failure domains that are really independent | Processes on one machine share its fate | E5 |
| "Another independently operated computer" runs a task (phase 4) | The same | E5 |
| A model on a peer's GPU (milestone 5) | Runners have no GPU | E4 |
| Behaviour on battery, during sleep, on a metered connection, with a wrong clock | Runners have none of these | E4 |
| Days of running; nodes that come and go as people's computers do | Runs are short | E4 |
| That a fresh installed TUR contacts nothing on real hardware | The image test runs in a virtual machine | E4 |

What is needed from the owner, in the order it becomes useful:

1. **A decision on ADR-0030**, and on questions 4 and 10 of the design,
   before any daemon is used between real computers.
2. **Three computers on three different networks** for step 3: for
   example a home connection, a second home or office connection, and a
   mobile connection, because mobile networks often share one address
   among many subscribers. This gives E4 for stage 1.
3. **One machine with a public address** to run a relay of our own, and
   the decision who operates it.
4. **One computer operated by another person**, for the first E5 result
   and for stage 2. Before that: the repairs of step 2, and a view on the
   legal questions for hosting another person's data.
5. **A computer with a GPU** on the network, for step 9.
6. **A way to record hand-run evidence.** A report under `docs/reports/`
   for each such run, with the commit, the exact commands, the networks as
   described by their owner, and the label "hand-run, operated by one
   person" or "operated by N people". Never mixed with CI results.

Until item 2 exists, the honest summary of the whole pillar is: it works on
simulated networks.

---

## 6. The smallest useful result

**Named: "my computers".** One person's own nodes are paired. They stay
connected over a local network or through a relay that person runs. A site
or a folder published on one of them is held by the others, and can be
opened in a browser on any of them while the publishing computer is off.

It needs steps 1 to 4 and, from step 5, the loopback gateway alone: no
Settings page, no D-Bus, no P@x tools. Everything is done in the command
line.

Why this and not less:

- Messages between a person's nodes (step 3 alone) prove the transport and
  give the person nothing they would use.
- Without the gateway, a site can be fetched and verified but not looked
  at. That is a demonstration, not a use.

Why this and not more:

- **It needs no stranger and no other person.** Stage 1 only. So it needs
  no answer on false identities, abuse or liability.
- **It needs no encryption at rest.** Every host is the person's own, so a
  host that can read the content is the person. Step 6 can follow.
- **It needs no server of the project.** A local network, or one relay the
  person runs.
- **It exercises every layer below it:** identity, pairing, admission,
  transport, address exchange, content, sites, hosting, audits. A fault in
  any of them shows.
- **It is the addendum's milestones 1 and 2 and the brief's phases 1 and
  2**, in the form "one person's machines". What it does not meet is the
  word "independent" in their success criteria.
- **It can be shown at E3 in CI and at E4 with three computers of the
  owner**, which is the most the project can reach soon.

What it is not: a way to publish to the public. Nobody who is not paired
can fetch anything.

---

## 7. Order of work, and what stops it

1. A CI run of the core as committed (step 1).
2. The owner's decision on ADR-0030 and on questions 4 and 10.
3. Step 2 for W1 and W2, and step 3 at E2 (N2). Stop and reconsider the
   transport if N2's criterion is met.
4. Step 3 at E3 (N3). Reopen the transport if N3's criterion is met.
5. Step 4 at E1, E2 and E3 (N5, N4).
6. The gateway. Then "my computers" at E3, and at E4 when the machines
   exist.
7. Only then: step 5 in full, step 6, and the rest in the order of the
   dependency map.

Across all steps, three things end the work or change its course whatever
the step:

- A component of TUR Network is found to contact a server that the person
  did not configure. That breaks ADR-0030, decision 1, and nothing ships
  until it is understood.
- A fault class beyond denial of service appears in the transport, or it is
  still without an audit when step 5 is reached (evaluation, section 3.2,
  condition 5).
- A lawyer's answer makes hosting or relaying for another person a duty the
  project or a person cannot carry. Then the pillar stays at stage 1.
