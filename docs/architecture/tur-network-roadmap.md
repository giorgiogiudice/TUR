<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network: roadmap

**Status, 23 December 2026:** steps 0, 1 and 4 are done at the levels CI can
reach; step 3 is done except for a unit that starts the daemon; step 2 is done for
three of its four weaknesses; of step 5 the gateway exists. Of step 13, names, the
technical part exists and ran behind simulated routers; its decisions are open. Of
step 6, sealed sites (stage 1 of four) are in the code as an experiment for test data.
Everything ran on single CI runners. Nothing has run between two real computers. Code:
`f56ae4f` of `feat/tur-networkd`, `05d20af` for names, `4f5d763` for sealed
sites. Everything after that is a plan, in the order of section 7.
No dates are given, and none should be read into the order.

- Design: [tur-network.md](tur-network.md)
- Proposed decision: [ADR-0030](../adr/0030-tur-network.md)
- What exists in the project: [assessment](../reports/tur-network-assessment.md)
- Evidence for the choices: [technology evaluation](../reports/tur-network-technology-evaluation.md)
- What can go wrong: [threat model](tur-network-threat-model.md)
- Hypotheses N1 to N7, their kill criteria and what came out: [frontier.md](../frontier.md)
- Names, a separate proposal: [tur-names.md](tur-names.md)
- Private data: [tur-network-private-data.md](tur-network-private-data.md) and
  [ADR-0032](../adr/0032-tur-network-private-data.md)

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
| E2 | Several daemons on the loopback interface of one CI runner. So far they shared one test process | That the protocol survives a real transport and real encryption |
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
    S0["Step 0<br/>Assessment, evaluation,<br/>threat model, decision record<br/>done"]
    S1["Step 1<br/>Protocol core<br/>implemented, simulated network"]
    S2["Step 2<br/>Repair the four weaknesses<br/>three of four done"]
    S3["Step 3<br/>Real transport, daemon,<br/>control socket<br/>done on one runner, no unit"]
    S4["Step 4<br/>Content, sites, hosting, audits<br/>done on one runner"]
    S5["Step 5<br/>In the system: unit,<br/>Settings page, tools for P@x<br/>the gateway is done"]
    S6["Step 6<br/>A person's identity, recovery,<br/>encrypted storage<br/>stage 1 of 4, an experiment"]
    S7["Step 7<br/>Sync of shared data"]
    S8["Step 8<br/>Compute"]
    S9["Step 9<br/>AI: whole requests to a trusted peer"]
    S10["Step 10<br/>SDK and a complete application"]
    S11["Step 11<br/>Public participation<br/>not planned in ADR-0030"]
    S12["Step 12<br/>Discovery on the local network"]
    S13["Step 13<br/>Names over the daemon<br/>done on one runner, an experiment"]

    ADR{{"ADR-0030 accepted"}}
    ADRN{{"ADR-0031 accepted,<br/>suffix and witnesses decided<br/>needed before a real ledger"}}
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
    S3 --> S12
    S12 --> S5
    S4 --> S13
    ADRN --> S13
    S6 --> S11
    S8 --> S11
    MACH -. "needed for evidence E4 and E5" .-> S3
    MACH -.-> S4
    MACH -.-> S11
```

Three things outside the steps decide the pace: the decision records, the
operating-system sandbox, and machines. **Machines are now the first of them:** what
CI can show about steps 1 to 4 it has shown.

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
| **Tasks** | Done: the modules of [tur-network.md](tur-network.md), section 4; the offline command line; the simulator. Open: one run of the core's own checks that is green as committed. The last one (51228353618) wanted formatting only, and that patch is committed |
| **Risks** | A simulation shows that rules fit together and nothing more. The crash that repeats a message is known and no test exercises it |
| **Testing** | E1: 113 tests in the first run; 214 now, with everything of steps 2 and 4: 158 unit, 10 command line, 43 with whole nodes, 3 schema |
| **Success** | Hypothesis N1: three nodes pair by ticket, exchange messages exactly once, and carry on after one leaves and returns. Recorded as "supported on a simulated network only" |
| **Kill or pivot** | N1: "A message lost or delivered twice, or a node that nobody admitted being served". It was entered after the run, so it describes; it did not predict |
| **Complexity** | medium: one component, no new dependency, but a protocol of our own |
| **State** | **Done at E1** (runs 51214114849 at `2b914c3`, 51228353618 at `7007a04`) |

### Step 2. Repair the four weaknesses

| | |
|---|---|
| **Objective** | Close what the threat model found in the committed core before it is used between computers |
| **Depends on** | Step 1 |
| **Tasks** | W1: pairing gives nothing until the inviter's person has compared six digits and confirmed, for every role: **done**. A commitment, so that the digits cannot be matched by trying keys: open. W2: signed revocations go to the person's own nodes, wait for those that are away, and are honoured only from an own node: **done**. W3: budgets for trusted peers: **done**, for each peer; there is no budget for all together. W4: waiting messages encrypted on disk, once a key can be kept where other programs cannot read it: **open**. A test that crashes a node between handing over a message and recording it: open |
| **Risks** | W1 changes the pairing protocol, so `tur/pair/1` may become `tur/pair/2`. Nothing is released, so no node depends on the old one. W2 without a person's signed list of nodes trusts any own node to revoke, which is the right rule only while own nodes are few |
| **Testing** | E1: seven tests of pairing, five of revocation, four of budgets. E2: `a_person_decides_who_is_trusted`, `a_revocation_reaches_the_persons_other_computer`. E3: a confirmed and a rejected pairing |
| **Success** | The four rows of the threat model's section 4 that describe W1 to W4 can be rewritten without the fault |
| **Kill or pivot** | If confirmation before trust cannot be done without a second trip between the people, keep the present form for `peer` pairings and require it for `own-node` only |
| **Complexity** | W1 medium: a protocol change with a new state. W2 small: the format exists. W3 small: the limiter exists. W4 medium: it waits for key storage |
| **State** | **Three of four done** (runs 51228353618, 51234066928, 51234890429). A message `waiting` was added to `tur/pair/1`; nothing is released, so the number stayed. What the code taught: a stolen own node can revoke the others first, and only step 6 can prevent that |

### Step 3. A real transport, the daemon and the control socket

| | |
|---|---|
| **Objective** | The same behaviour as step 1 over real, encrypted, authenticated connections; a first interface for programs |
| **Depends on** | Steps 1 and 2 (W1 and W2 before any use between real computers) |
| **Tasks** | Done: `tur-networkd` around the core with iroh 1.7.0, minimal features, nothing from its maker's servers; the control socket with JSON lines and a command line for it; a relay of our own for tests; limits on connections and streams; the crates and licences of the tree as Cargo reports them (242 packages, all accepted by the project's list). Open: a user unit that exists only when switched on (moved to step 5); a watch on the transport's advisories; settings that can change while the daemon runs; downloads that go on after a restart |
| **Risks** | The first asynchronous runtime and 242 packages on a person's computer. The transport's maker is one company without an audit. The seam between core and shell: a wrong identity reported once makes every check worthless. The daemon runs with all the person's rights and does one thing at a time. If both nodes of a pair move at once and share no relay, they do not find each other |
| **Testing** | E2 (N2): seven scenarios with whole daemons in one process, and one with a relay. E3 (N3): five runs with four routers and a relay of our own. No E4 or E5 without machines |
| **Success** | N2: three daemons do what N1 does "over real QUIC connections, each side authenticated by its node key, with no relay and no discovery service". N3: a direct path through port-keeping routers, relay fallback through randomising ones, a direct connection that survives the relay stopping, reconnection after a restart without anybody doing anything |
| **Kill or pivot** | N2: "It needs any server outside the three processes". N3: "No direct path in the port-preserving case in 3 of 3 runs: the choice of transport is reopened. Any contact with a server the test did not start makes the result void". Also the five conditions of the evaluation's section 3.2. The pivot is quinn alone with our own relay, for local networks and relayed connections |
| **Complexity** | large: the project's first daemon, first asynchronous code on a person's computer, first network test with more than one process |
| **State** | **Done at E2 and E3.** N2 held in a narrower form than written; N3 held; neither kill criterion was met ([outcomes](../frontier.md#what-came-out-23-december-2026)). The transport stays |

### Step 4. Content, sites, hosting and audits

| | |
|---|---|
| **Objective** | A site published on one node is held by others and can be fetched and checked from its identifier alone |
| **Depends on** | Step 1 for the formats; step 3 to move real bytes |
| **Tasks** | Done: everything listed here before, that is, chunks and manifests with SHA-256 and an algorithm byte; site keys and the chain of numbered, signed records; a store with pinning and collection; fetching from several holders with every chunk checked; hosting off until switched on, with quotas; audits, and the number of hosts that answered by failure domain; the portable package; withdrawal. Open: fuzzing the parsers |
| **Risks** | A host can read every open site it holds. Sealed sites (step 6) are not reviewed: private data belongs on own nodes only. An audit cannot show that hosts are independent or that content will be there tomorrow. Parsers for content from other nodes are new attack surface and are not fuzzed. A stolen site key is final. That there is no newer version rests on a host's word |
| **Testing** | E1: fifteen scenarios with whole nodes, faults included (N5). E2: nine with daemons, among them one publisher, three hosts and one reader with the publisher stopped (N4). E3: one site fetched directly and through a relay, once |
| **Success** | N4: fetched and verified "from its identifier alone, by a node that never met the publisher, after the publisher has left". N5: the number of copies shown "is never higher than the number of hosts that passed an audit within the freshness window, with hosts in one failure domain counted once" |
| **Kill or pivot** | N4: "Any step has to trust a host's word instead of a signature or a hash". N5: "One counter-example". Pivot for the hash: files above 1 GiB, or audits so frequent that a whole chunk for each answer is noticed, bring the second algorithm forward (evaluation, section 0.3) |
| **Complexity** | large: four new formats, a store, and the first quota in the pillar |
| **State** | **Done at E1 and E2, in part at E3.** N4 and N5 held on one runner. No counter-example is not a proof |

### Step 5. In the system

| | |
|---|---|
| **Objective** | A person can switch it on, pair, and open a site in a browser, on an installed TUR |
| **Depends on** | ADR-0030 accepted; steps 3 and 4 (done on one runner); the desktop programs being in the image at all, which they are not today |
| **Tasks** | Done: the loopback gateway at `http://<site id>.localhost:<port>/` with exact `Host` checking, static sites only. Open: a user unit, not enabled; the components in the image (`image/programs.tsv`, the container ignore file, the `COPY`); a Settings page, never called "Devices", with a permanent address (question 11); who may read the gateway (question 10); a real browser in a test; `org.tur.Network1` when the page needs it; read-only tools for P@x, and its route to a per-user daemon (question 9); a check in the image tests that a fresh system contacts nothing |
| **Risks** | The gateway is a web server on a person's computer: DNS rebinding and one site reading another are the classic faults, hence one origin for each site. A page that makes pairing look casual teaches people to admit anybody. The first network-facing TUR program in the image |
| **Testing** | Unit and scenario tests for the gateway (a wrong `Host` header is refused). The image's own boot test, with a check that the unit is not running and no socket is open. Reference pictures for the page, as for the other Settings pages |
| **Success** | On a booted image: participation off, nothing listening. Switched on by the person: pairing with a second instance and opening a site through the gateway |
| **Kill or pivot** | A fresh image makes any contact, or listens on anything, with participation off: the component leaves the image until that is fixed. No trusted way to confirm exists and the page is the only guard: pairing stays in the command line as well |
| **Complexity** | large: touches the image, the desktop and P@x for the first time, each under its own rules |
| **State** | **The gateway is done at E2 and E3**, with an HTTP client and no browser. The rest is not started and blocked on the decision record |

### Step 6. A person's identity, recovery, and encrypted storage

| | |
|---|---|
| **Objective** | A peer can hold my data without being able to read it, and I can lose a node without losing my identity |
| **Depends on** | Steps 2 and 4. [ADR-0032](../adr/0032-tur-network-private-data.md), accepted for stage 1; stages 2 to 4 need the owner's answers to its other seven questions |
| **Tasks** | In the four stages of the [design](tur-network-private-data.md), section 16. **1, in the code:** sealed sites, hosts without keys, read keys given by the publisher's node, a new epoch when a reader is removed, a printed key. **2:** a person's key on paper and a signed list of nodes. **3:** keys wrapped to readers and stored with the site; recovery after every node is lost. **4:** a lock for the key files. Groups are in none of them |
| **Left of stage 1** | A cryptographer's reading. The test switches out of ordinary builds. A reader that waits for its key file. Wiping of the texts around a key. Fuzz targets, the benchmark. The router experiment with a sealed site. Real machines |
| **Risks** | The way chunks are encrypted is the project's own and unreviewed. Stage 3 adds a cryptographic crate. Mistakes here are silent and permanent. A storage node still sees sizes, counts, timing and who asks. Encrypted content means a host does not know what it holds, which raises the legal questions of the evaluation's appendix. Losing every node and the paper key is final |
| **Testing** | E1 with test vectors from the standards. E2: a host that is given only ciphertext; a removed member who cannot read what is written after removal; recovery from the paper key |
| **Success** | Addendum milestone 3 at E2 or E3: only authorised identities decrypt; integrity, access restriction, key rotation and recovery each shown by a test |
| **Kill or pivot** | No implementation of the key-wrapping standard passes the licence check and a review: store private data on own nodes only and stop at transport encryption. Group keys prove too complex to get right: support a person's own nodes and named individuals, no groups |
| **Complexity** | large for a person's identity and file encryption. research for group keys with removal that people can understand |
| **State** | **Stage 1 done in the code, as an experiment for test data**, at E1 (run 51369887810, 302 tests, red for formatting only) and E2 (run 51368267157, 144 tests, green). One process on one runner each time. Not at E3. Stages 2 to 4: designed, not started, not accepted |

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

### Step 12. Discovery on the local network

| | |
|---|---|
| **Objective** | Two paired computers in one house find each other after both have moved, with no server and no new ticket |
| **Depends on** | Step 3 |
| **Tasks** | Announcements on the local network (mDNS) behind the setting `lan_discovery`, which exists and has no effect today. An announcement is a hint; the key has to match. What it tells strangers on the same network is written on the switch. For nodes that are not in one place: a rendezvous of one's own beside the relay, later |
| **Risks** | Whoever is on the network learns that a node is there, and its permanent identifier. Another crate in the daemon |
| **Testing** | E3: two nodes in one simulated house that both get new addresses. A forged announcement changes nothing. With the setting off, not one packet |
| **Success** | The case that is known not to work today, both nodes moved and no common relay, works inside one network |
| **Kill or pivot** | To be entered before measuring. If announcements cannot be made without telling every network the permanent identifier: only on networks the person has named |
| **Complexity** | small to medium: a crate exists, the question is what it reveals |
| **State** | Not started |

### Step 13. Names over the daemon

| | |
|---|---|
| **Objective** | A name that means the same for everybody who follows one ledger opens a site, and can be handed to somebody else |
| **Depends on** | Step 4. For a ledger that is not a test: ADR-0031 accepted; the owner's decisions on the suffix, on squatting and on the witnesses ([tur-names.md](tur-names.md), section 11); a lawyer's view |
| **Tasks** | Done: the core of the ledger; a protocol of its own in the daemon, so that a follower reaches a witness without being a paired peer; being a witness as a role that is off by default; the gateway resolving a name through the node's own verified copy. Open: the list below |
| **Risks** | The first part of the pillar that serves strangers. Everything in the name section of the [threat model](tur-network-threat-model.md), 4.2. A name that looks like a real one of the DNS |
| **Testing** | E1: the owner's demonstration and adversarial schedules. E2: four witness daemons and three followers, honest or absent. E3: the phase P10 behind routers, with a witness killed |
| **Success** | N7, then the same at E2 and E3. "Independently operated" is E5 and needs four operators |
| **Kill or pivot** | N7: "Any counter-example in the safety test, or any step that needs trust in a single witness's word". Pivot, if no policy against squatting or no witnesses can be found: local names, and claims in the DNS that are checked again and again |
| **Complexity** | large for the ledger. research for who the witnesses are and how they change |
| **State** | **Done at E1** (run 51267422379, commit `545dcf1`, 233 tests), **at E2** (run 51255306781, commit `05d20af`, 12 tests with whole daemons in one process) **and at E3** (run 51265837835, commit `07674d5`, one run). Recovery, sub-names and lying witnesses at E1 only. N7 held in its narrow form; the kill criterion was not met ([outcome](../frontier.md#what-came-out-of-n7-23-december-2026)). It stays an experiment: no ledger, no witnesses, no decision |

**Done since this list was first written:** the names phase of the router experiment, whose
hypothesis and kill criteria were written before its first run and none of which was met;
the proof of double votes on the disk; the identifier that a pin needs, printed; the saved
state for `tur-names`; a witness that starts without a record says so and is silent.

**What comes next for names, in this order.** Items 1, 2, 4, 5 and 6 need nobody but CI. Item
3 needs the machines of section 5. None is started. The criteria are proposals, to be
entered in [frontier.md](../frontier.md) before measuring.

| # | Step | Done when | Kill or pivot |
|---|---|---|---|
| 1 | **Changing the witnesses**, on paper and in the simulation. It moved up: with four witnesses, one gone for good and one lost disk now stop a ledger, and nothing but this helps | A witness is replaced and one is added under the trading schedules, also while another one is silent | Kill: a schedule in which old keys make a second history that a new follower accepts. Then the set stays fixed, and a ledger ends with its witnesses |
| 2 | **What the names phase left out** (E3): clocks that differ, epochs of the usual two seconds, a witness *process* that lies, a recovery and a sub-name, and the whole phase more than once | Each has run, and the times are written down | Kill: two honest nodes with different final blocks, or two votes of one honest witness for one epoch. Pivot: if the ledger stops with clocks half an epoch apart, longer epochs before anything else |
| 3 | **Independent machines** (E4, then E5): four computers on at least three networks, first of the owner, then of four people | It runs for a week, and everybody can say what stopped it and when | Pivot: if a witness at an ordinary home cannot be reached by most followers, witnesses need servers, and it is said so. If four people cannot be found for a test, there is no ledger |
| 4 | **Limits for an address** and for announcements, at a witness | One computer with a thousand keys keeps neither the guest places nor the queue | Pivot: if a limit for an address shuts out households and mobile networks that share one, admission by each witness's own rule (question 2 of the design) |
| 5 | **Pruning**: a follower that starts from a state several witnesses signed, and forgets old blocks | Disk and time to start are bounded, measured with a year of operations | Pivot: if a new follower then has to trust the witnesses for the past, both kinds remain and the difference is shown. Kill: if it has to trust *one* |
| 6 | **Using the evidence**: a command that checks a proof, and a way to hand it to others | Somebody who follows no ledger can check it with the genesis document alone | None. It is small, and item 1 needs it if a witness is to be removed for cause |

Smaller things: a command that lists the recoveries, guarded changes and renewals of a key,
and then a notice to the person; an answer for browser storage after a transfer; which
witnesses a silent one still has to hear. **Before a ledger that others use**, items 1 to 6
and the decisions above are all needed.

---

## 4. How this maps to the brief

### 4.1 The brief's phases

| Phase | The brief asks for | Step | What is covered, and what is not |
|---|---|---|---|
| 0 | Assessment, target architecture, dependency map, technology comparison, threat model, roadmap, decisions; no rewrite | 0 | Covered by the six documents. Nothing in the existing project was changed |
| 1 | Node identities, secure connections, discovery, node management, diagnostics, recovery, a minimal developer interface; three to ten computers; different networks | 1, 2, 3 | Identity, pairing, admission, messages, recovery, encrypted connections, a control socket: done at E1 to E3. Discovery beyond exchanged addresses: step 12. Diagnostics: codes and events, no page. **The success criterion asks for three independently operated computers: E5, which the project cannot produce** |
| 2 | Content addressing, chunking, verification, encrypted transfers, replication, retrieval, availability monitoring, sync | 4, and 6 for encryption at rest | Done at E1 and E2: chunking, verification, encrypted transfer, copies, retrieval, audits. Encryption at rest: sealed sites, an experiment at E1 and E2. Sync: step 7 |
| 3 | A sync framework, offline operation, conflict resolution, an application on three computers | 7 | Designed |
| 4 | Sandboxed deterministic WebAssembly on the processor; manifests, limits, scheduling, verification, permission | 8 | Designed. "Worker registration" and "scheduling" are among trusted peers, not a public pool |
| 5 | SDK, application permissions, interfaces, documentation, examples | 10 | Designed. The control socket of step 3 exists and is the first part |
| 6 | Local intelligence in node management; policy-driven scheduling; distributed inference experiments | 9, and P@x's tools in step 5 | Designed. P@x explains and diagnoses; it does not decide. Inference is a whole request to one peer |
| 7 | Infrastructure for large scale | 11 | Not planned in ADR-0030 |

### 4.2 The third brief: names

The owner's third brief ("TUR domains") is mapped item by item in
[tur-names.md](tur-names.md), section 10, with the test and the run for each. It is
step 13. In short: transfers and the demonstration ran between separate processes behind
simulated routers on one machine; recovery and sub-names on simulated witnesses only; the marketplace is a design.

### 4.3 The addendum's milestones

| Milestone | The addendum asks for | Step | What is covered, and what is not |
|---|---|---|---|
| 1 | A static site published from a person's computer, fetched by another, with an authenticated identity and address | 4, and the gateway of step 5 | Done at E2, and E3 for the transfer. The other user is a paired peer, not anybody. No browser was used in a test |
| 2 | The site on three independent machines; publisher disconnected; still reachable | 4 | Done at E1 and E2 with three hosts and the publisher gone (N4). "Independent machines" is E5 |
| 3 | Encrypted personal files held by others; only authorised identities decrypt; rotation and recovery | 6 | In part, at E1 and E2, with test data: hosts without keys, access, rotation. Recovery only from another node or a printed key. Recovery after every node is lost: designed |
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

1. **A decision on ADR-0030**, and on question 3 of the design: when the daemon
   is used between real computers.
2. **Three computers on three different networks** for step 3: for
   example a home connection, a second home or office connection, and a
   mobile connection, because mobile networks often share one address
   among many subscribers. This gives E4 for stage 1.
3. **One machine with a public address** to run a relay of our own, and
   the decision who operates it.
4. **One computer operated by another person**, for the first E5 result
   and for stage 2. Before that: an outside review, and a view on the
   legal questions for hosting another person's data.
5. **A computer with a GPU** on the network, for step 9.
6. **A way to record hand-run evidence.** A report under `docs/reports/`
   for each such run, with the commit, the exact commands, the networks as
   described by their owner, and the label "hand-run, operated by one
   person" or "operated by N people". Never mixed with CI results.

Until item 2 exists, the honest summary of the whole pillar is: it works on one
machine, over real connections and through simulated routers.

---

## 6. The smallest useful result

**Named: "my computers".** One person's own nodes are paired. They stay
connected over a local network or through a relay that person runs. A site
or a folder published on one of them is held by the others, and can be
opened in a browser on any of them while the publishing computer is off.

It needs steps 1 to 4 and, from step 5, the loopback gateway alone: no
Settings page, no D-Bus, no P@x tools. Everything is done in the command
line. **All of its parts exist since 23 December 2026, and each was tested on one
runner. What is missing is three real computers.**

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
- **It can be shown at E4 with three computers of the owner**, which is the most
  the project can reach soon. At E2 and E3 its parts have been shown.

What it is not: a way to publish to the public. Nobody who is not paired
can fetch anything.

---

## 7. Order of work, and what stops it

**Done on 23 December 2026:** the core (N1), three of the four repairs, the daemon
at E2 and E3 (N2, N3), sites and copies (N4, N5), the gateway, and the ledger of names
at E1 to E3 (N7). No kill criterion was met. Sealed sites, stage 1 of step 6, ran at E1 and
E2 on the same day; they had no hypothesis on the frontier page. The order from here:

1. **A green run of the core as committed** (step 1). Small, and it closes a gap in
   the evidence.
2. **The owner's decision on ADR-0030.** Everything below depends on it.
3. **"My computers" on real machines** (E4): three computers of the owner on three
   networks, a relay they run, and a report for each hand-run test. First because it
   can still refute the choice of transport, which everything else stands on. If two
   ordinary home networks do not connect directly or through that relay, the
   transport is reopened, as for N3.
4. **The cryptographer's reading of sealed sites, what else is left of stage 1, and a
   person's identity** (step 6). Before the reading nobody should keep private data with
   another person. The commitment in the pairing digits goes with it, while nothing is
   released.
5. **Discovery on the local network** (step 12). Step 3 of this list will show how
   often it is missed.
6. **Packaging** (step 5): the unit, the image, the page, a real browser in a test.
7. **Names** (step 13). What CI can show cheaply is shown, up to simulated routers. The
   change of the witnesses comes next and can be done on paper and in the simulation.
   Everything after that waits for the owner's answers and for ADR-0031. Nothing above
   waits for names.
8. Only then sync, compute, AI and the SDK, in the order of the dependency map.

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
