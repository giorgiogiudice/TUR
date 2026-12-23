<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# ADR-0030: TUR Network — a layer between a person's own nodes and the peers they trust, optional and off by default

- **Status:** Proposed
- **Date:** 2026-12-23
- **Specification sections:** none describes a layer between computers;
  §12.1 (host security), §16 (service interfaces), §29.3 (error code
  registry); `AGENTS.md` (standalone programs, nothing sent silently, an
  ADR for anything that affects an interface or security)
- **Related:** [ADR-0005](0005-languages-and-workspace.md),
  [ADR-0008](0008-assistant-tool-protocol.md),
  [ADR-0012](0012-assistant-policy-model.md),
  [ADR-0021](0021-local-ai.md), [ADR-0027](0027-self-healing.md); design
  [tur-network.md](../architecture/tur-network.md); assessment
  [tur-network-assessment.md](../reports/tur-network-assessment.md);
  evidence
  [tur-network-technology-evaluation.md](../reports/tur-network-technology-evaluation.md);
  threats [tur-network-threat-model.md](../architecture/tur-network-threat-model.md);
  plan [tur-network-roadmap.md](../architecture/tur-network-roadmap.md);
  hypotheses N1 to N6 in [frontier.md](../frontier.md); names, a proposal
  that builds on this one: [ADR-0031](0031-tur-names.md)

A computer that takes part is a **node**. Another node is a **peer**. The
word "device" is not used here: in TUR it means hardware inside one
computer.

## Context

The owner asks for TUR to grow beyond one computer: TUR OS on each computer,
TUR Network between computers, TUR Compute on top, with storage, identity,
an SDK and AI as further pillars. The direction is that computers owned by
people find each other, talk directly, keep each other's data, publish sites
and share work, so that central infrastructure becomes optional for more
uses. The brief sets rules of its own: evolve the project, do not rewrite
it; reuse proven technology; no claim without a test; "never confuse a
visionary objective with an implemented capability".

What is known:

- **The project has nothing of this on `main`.** No node identity, no
  pairing, no content store, no sync, no WebAssembly runtime. It also has no
  resident service, no service user, no firewall zone of its own, no trusted
  confirmation screen and no asynchronous Rust on a person's computer
  ([assessment](../reports/tur-network-assessment.md), sections 2 and 4).
- **No technique needed is new.** Identity by key, encrypted transport,
  connections through home routers, content named by its hash, document
  sync and sandboxed WebAssembly all exist and can be reused (evaluation,
  section 0).
- **Open membership is unsolved.** No open network has stopped false
  identities without a central party or a cost of entry (evaluation,
  section 9). Closed membership avoids the problem.
- **The forms of this idea that ordinary people adopted without a company
  in the middle are closed and small:** file synchronisation between paired
  computers, and phone-to-desktop pairing (evaluation, section 8).
- **Direct connections do not always work.** The one peer-reviewed
  measurement found 70 % of attempts succeeding
  (https://arxiv.org/abs/2604.12484); vendors report about 90 %. A relay is
  needed for the rest, and somebody has to run it.
- **A core and a daemon exist** on branch `feat/tur-networkd`, at commit
  `f56ae4f`. The core, `services/tur-network/`: 214 tests passed in CI, 43 of
  them with whole nodes on a simulated network (run 51228353618). The daemon,
  `services/tur-networkd/`: 90 tests passed, 17 of them with whole daemons on
  loopback (run 51234066928).
- **On one runner it works over a real transport** (N2), **through simulated
  home routers** (N3), **and a site outlives its publisher** (N4). In the
  scenarios with faults that were tried, the number of copies shown was never
  too high (N5). The outcomes, and how each experiment differed from what was
  written, are in [frontier.md](../frontier.md).

What is not known:

- Whether the same holds between real computers and in real homes (N6). Not
  one byte has travelled between two computers.
- How it behaves against somebody who attacks it. Nothing is fuzzed and
  nobody from outside has read the code.
- The legal position of a person or of the project when a node relays or
  stores for others. Eight questions for a lawyer are in the evaluation's
  appendix. None is answered.
- How the waiting messages, the mailbox and the stored content are to be
  encrypted on disk. Of the four weaknesses the threat model found in the
  first core, this is the one that is left.

Constraints: CI is the only compiler, and its use is tightly limited. The
project has no machines of its own beyond CI runners. Crate licences are
held against an allow-list. Boot, install, update and recovery may not
depend on optional layers.

## Options considered

### A. Whom the network connects first

1. **Trust circles first** — a person's own nodes, then peers admitted by
   pairing, public participation only by a later record. Sybil and eclipse
   attacks, abuse and most legal exposure do not arise, because nobody takes
   part whom a person did not admit. It matches what people have adopted.
   Cost: it is not a global network, and anything that needs strangers
   (open discovery, public hosting, a marketplace) waits.
2. **Open network first** — public discovery and service to strangers from
   the start, as the brief's widest reading suggests. It reaches furthest.
   Cost: it needs answers the field does not have (false identities, abuse,
   who is liable), it needs servers somebody runs, and every later feature
   inherits those problems.
3. **Wait** — build nothing until the open questions are settled. No risk,
   no evidence either.

### B. How the protocol is built

1. **A core of our own without input or output, and a shell around a
   transport library** — the core holds identity, pairing, trust, admission
   and messages as a deterministic state machine; the shell owns sockets and
   time. The protocol is testable without a network, the transport can be
   replaced, and the core's dependencies stay those the project already
   reviewed. Cost: we write and maintain the protocol logic ourselves, and
   the seam between core and shell must be right.
2. **A complete peer-to-peer framework for everything** — less code of our
   own. Cost: the framework's model becomes the project's model, its whole
   dependency tree enters every part, and the logic can only be tested with
   its runtime and a network.
3. **Everything of our own, including the transport** — full control. Cost:
   hole punching, relays and connection migration are years of other
   people's work.

### C. The transport inside the shell

Evidence: evaluation, sections 2 and 3.

1. **iroh 1.7.0** — connect by key, hole punching, relay fallback and
   reconnection across network changes behind one stable interface; uses the
   TLS and cryptography crates the project already reviewed; its tree passes
   the licence allow-list by the evaluation's count; a relay and a DNS
   server of our own can be run in tests. Costs: one company, one
   implementation, its own fork of a QUIC library that follows drafts not
   yet settled; no third-party audit; ten advisories from October to
   December 2026, mostly denial of service against relays; about 228
   crates with minimal features (counted before use; Cargo reports 242 in
   the daemon's whole tree).
2. **rust-libp2p** — several independent implementations and
   interoperability with existing networks. Costs: with its usual features
   it brings a C cryptography library that the project does not use; a
   larger and more modular surface to configure and secure; its
   documentation for the evaluated version did not build.
3. **quinn alone, with our own relay** — the smallest tree (41 crates by
   the evaluation's count) and the easiest to audit. Cost: no hole
   punching; every connection outside a local network goes through a relay.

### D. Where the daemon runs

1. **A per-user daemon** — a user unit, started only when the person
   switches participation on; the key in a file of the person; control over
   a Unix socket of the person. It needs nothing the project lacks. Costs:
   it stops when the person logs out; any program of the same person can
   read the key; each account is its own node.
2. **A system service** — one node for the computer, running before login,
   with a dedicated user, a sealed key, a firewall zone and a polkit action.
   It is what an always-on host needs. Cost: the project has no precedent
   for any of the four, so this would be four new mechanisms in one step.
3. **A part of an existing program** (the assistant's service, for
   example) — no new process. Cost: it ties an optional network layer to an
   optional AI layer, and puts an asynchronous runtime into the component
   whose lockfile many others share.

### E. How content is named in storage version 1

Evidence: evaluation, sections 0.3 and 4.

1. **SHA-256 over fixed chunks, listed in a manifest, with a byte in every
   identifier that names the algorithm** — no new dependency; a simple
   format; every chunk is checked against its own hash, whoever sends it.
   Costs: the smallest checkable piece is a whole chunk; for an audit the
   host has to read whole chunks, though it answers with a hash over them;
   the list grows with the file.
2. **BLAKE3 with a verified-streaming tree now** — the evaluation's
   recommendation: small ranges are checkable from the root alone, and
   audits are cheap. Costs: two new crates and their trees, one of them
   before version 1.0, to review before any storage exists.
3. **A complete content-store library** — least code. Cost: the store's
   format and its coupling to one transport become the project's.

### F. Accounting and money

Evidence: evaluation, part 2 E and F.

1. **No token, no blockchain, no credit with value** — accounting inside a
   private pool is displayed and nothing more. Admission by a person keeps
   cheats out. Cost: nothing rewards a stranger, so nothing can be asked of
   one.
2. **A credit that is enforced but not traded** — fairer inside a pool.
   Cost: a credit that can pass from one holder to another becomes a
   regulated thing, and one that cannot is bookkeeping people work around.
3. **A token** — an incentive for strangers. Cost: speculation and reward
   farming before users; a regulated asset; and it is the brief itself that
   says a token "is not a prerequisite".

## Decision

TUR Network is added as an optional layer that connects a person's own
nodes first and the peers they pair with second. It is built as a core
without input or output and a per-user daemon around a replaceable
transport. It is off until the person turns it on, and it depends on no
server of the project.

In detail. Each item says what exists at commit `f56ae4f` of
`feat/tur-networkd`.

1. **Optional and off by default.** A TUR computer is complete without it.
   Nothing listens, announces itself or contacts another machine until the
   person switches participation on. No relay, bootstrap, DNS or discovery
   server is built in: every server a node talks to is in its own settings.
   Boot, install, update and recovery never depend on it, as for the AI
   layer. *Exists.* While switched off the daemon opens no network
   socket. In the router experiment every packet was captured, and the
   daemons spoke to nothing outside their settings.
2. **Trust circles first.** Stage 1: a person's own nodes. Stage 2: peers
   admitted by explicit pairing. Stage 3, public participation, is not
   decided here and needs its own record. "Global network" is the
   direction, not what stages 1 and 2 deliver. *Exists:* both roles and one
   pairing mechanism for them, between daemons on one runner.
3. **Two programs.** `tur-network` is the core: no sockets, threads, clock
   or randomness of its own; one entry point, events in and actions out.
   `tur-networkd` is the shell: it owns sockets, files and time. *Exists:*
   both.
4. **The transport is iroh 1.7.0, behind the shell,** with minimal
   features, with nothing taken from its maker's servers, and with our own
   relay when one is wanted. Five things would reopen the choice
   (evaluation, section 3.2): a hard need for other implementations; the
   vendor changing licence or stopping; the scope shrinking to local
   networks and relays; our own tests showing it fails where it matters; a
   class of security fault beyond denial of service, or still no audit when
   this ships. Then: rust-libp2p if existing networks must connect, quinn
   alone if the scope shrinks. *Exists.* The fourth of the five, our own tests
   showing that it fails where it matters, did not happen on simulated
   routers. Real ones are open.
5. **Identity.** A node key is an Ed25519 key pair made on the node. It
   never leaves the node, and the same key authenticates the transport, so
   the transport's peer identity is the node identifier. A site has a
   separate key, so that a site can move. A person's identity as a signed
   list of their nodes, with a recovery key, is planned. No e-mail address,
   telephone number or account exists anywhere. Recovery, as planned:
   another own node; then a revocable paper key that is a member of the
   list, not its root; total loss is final, and the documents say so.
   *Exists:* the node key, the site keys and their files. The rest is
   design.
6. **Signed statements** travel in one container. The payload is carried as
   a string and signed as exactly that string, with a prefix that separates
   these signatures from any other use of the key, and with the kind of
   statement. No canonical form of JSON exists in the protocol. *Exists.*
7. **Pairing is by a ticket passed outside the network,** as text or a QR
   code: the inviter's node identifier, a 128-bit secret used once, an
   expiry, addresses. Both sides prove that they know the secret, bound to
   both node identifiers. Three wrong proofs void an invitation. Six digits
   let the two people compare. *Exists.* On the inviting side nobody is trusted until the
   person has confirmed the digits; an invitation can be made without that
   for set-ups nobody attends. Two known faults: the digits have no
   commitment, so a holder of the ticket between the two people can try keys
   until they match; and a stranger who can reach the node can void an open
   invitation.
8. **Admission is default-deny.** An unknown node may use the pairing
   protocol only, and only while an invitation is open. A trusted node gets
   the protocols its abilities allow. A revoked node gets nothing and is
   remembered. *Exists* for the abilities `connect`, `message`,
   `blob-fetch` and `blob-store`. The names `sync` and `compute-run` are
   reserved and nothing implements them.
9. **Discovery is kept apart by what is being found.** Addresses: signed
   address records between trusted nodes; a person's own nodes tell each
   other where that person's peers are, and nobody else learns who those
   peers are; discovery on the local network and a rendezvous or relay of
   one's own are options; a public table only ever as a hint whose answers
   are verified. Content and services: asked of trusted peers. People: not
   solved at this stage; local names only. Compute capacity: with TUR
   Compute. *Exists:* the address records and their exchange, asking trusted
   nodes for a site, and a relay from the settings. The rest is design.
10. **Process and privilege.** Stage 1 is a per-user daemon: a user unit
    that exists only when switched on, the key in a file of mode 0600,
    control over a Unix socket. Nothing of TUR Network runs as root. A node
    for the whole computer (a service user, a sealed key, a firewall zone,
    polkit) is a later record. *Exists:* the daemon, the key file and the
    socket. No unit starts it.
11. **Interfaces.** Wire protocols are versioned by name (`tur/pair/1`),
    and their description is the reference, so that other operating systems
    can implement them. The control socket, with one JSON object on each
    line, is the first developer interface. The SDK of the brief is a
    library over that socket, later. D-Bus `org.tur.Network1` comes when
    the desktop needs it. No page, address or text of this pillar is called
    "Devices". *Exists:* seven wire protocols and the control
    socket.
12. **Where it lives, and what its evidence may be called.** A component
    under `services/`, tested by the hand-started workflow `exp-network`
    until this record is accepted, and not in the image before that.
    Evidence from simulated networks on one CI runner is labelled as that,
    never as independent machines or real networks.
13. **What may be claimed.** No technique here is new. The goal worth
    stating, once it works on real machines, is an open, tokenless,
    account-free layer for "my nodes and my people", integrated in a
    general-purpose Linux desktop, with a platform interface that works
    across the internet. It is a goal. "New internet" is not claimed.
    Nothing goes on the breakthroughs page without the owner's decision.

**Positions this record starts from, each to be settled by its own
record.** They are written down so that the follow-up records have a
starting point. Accepting this record does not accept them.

| | Position | Follow-up record |
|---|---|---|
| P1 | Content version 1: SHA-256, fixed 256 KiB chunks, manifests, an algorithm byte in every identifier, files up to 1 GiB. BLAKE3 with verified streaming is the planned second algorithm (option E.1 over E.2) | Storage and sites |
| P2 | A site is a publisher key and a chain of signed, numbered records. Equivocation is refused and reported. A site can be moved as a package. Local names only. A loopback gateway for browsers, static sites first | Storage and sites |
| P3 | Hosting is off until a person switches it on and sets a quota. The host pulls. A copy counts only after a recent audit, and hosts in one failure domain count once | Storage and sites |
| P4 | Deletion is described as what it is: the local copy, a signed request to hosts, or destroying a key | Storage and sites |
| P5 | Stored content is encrypted before it leaves the node: a random key for each file, the ciphertext addressed, keys wrapped with HPKE. This brings new cryptographic dependencies. *Replaced by [ADR-0032](0032-tur-network-private-data.md), whose stage 1 is accepted and is an experiment* | Encryption |
| P6 | Shared data: an existing CRDT engine behind a narrow interface, with a thin sync of our own. Eventual consistency only | Sync |
| P7 | Compute: WebAssembly core modules in a short-lived child process inside an operating-system sandbox; manual approval first; results checked by replication, described as detecting faults and lone cheats, never as proof | Compute |
| P8 | AI: a whole request sent to a trusted peer through a loopback proxy into the existing provider layer. P@x explains and diagnoses; it never pairs, shares or spends | Compute, or one of its own |
| P9 | No token, no blockchain, no credit with value (option F.1). One exception is proposed, for names only and without a token: [ADR-0031](0031-tur-names.md). Accounting in a private pool is displayed only. A marketplace with strangers and mining are not planned; mining is the owner's decision | Public participation |

Further records this one makes necessary: **a node for the whole
computer** (service user, sealed key, firewall zone, polkit); **a person's
identity and recovery**; and **public participation**, which must answer
the fifteen conditions of the threat model's section 7 before stage 3.

## Consequences

Easier:

- The protocol is tested in milliseconds, with faults that a real network
  seldom produces, and with the same result on every run.
- A transport that disappoints is replaced without touching the protocol.
- Nothing in the existing project changes. No existing component, lockfile
  or image file is touched until a later step asks for it.
- The hardest problems of open networks do not have to be solved to give a
  person something useful.

Harder, and what must now be true elsewhere:

- **The seam between core and shell carries everything.** The core
  believes the shell about who is at the other end. A shell that reports a
  wrong identity makes every check worthless.
- **The project gets its first resident process, and its first
  asynchronous runtime on a person's computer.** Both stay inside
  `tur-networkd`, which has its own workspace. No other component may
  depend on it.
- **A key in a file is a new precedent.** The assistant's key is in the
  password store and never in a file. Both give the same protection against
  other programs of the same person, which is none.
- **P@x has no route to a per-user daemon today.** Its request adapter
  accepts sockets under `/run/tur/` only. Read-only tools for the network
  need a change there or a different route
  ([tur-network.md](../architecture/tur-network.md), question 9).
- **The pairing and every loosening act are done by the person,** in the
  command line or the Settings page, because the trusted confirmation
  screen does not exist. No tool of the assistant may do them.
- **Of four weaknesses of the first core, three are repaired** (trust before
  the comparison of the digits, revocation that stayed on one node, no limits
  for trusted peers). **Waiting messages are still unencrypted on disk,** and
  so are the mailbox and the content that is kept, but for sealed sites
  ([ADR-0032](0032-tur-network-private-data.md)).
- **Passing revocations between own nodes makes a stolen own node more
  dangerous:** it can revoke the others first. Nodes report it prominently.
  Only a key that ranks above the nodes would prevent it, and that belongs to
  the record on a person's identity.
- **An audit shows that a host answered, not that a copy exists.** The code
  taught this: a host can fetch the bytes from another when it is asked. The
  programs therefore say "asked" and "answered", never "verified copies".
- **A stolen or lost site key is final.** Nothing replaces it.
- **The gateway draws no line between the users of one computer.** Whoever can
  open a local port can read the sites. It is off by default.
- **The daemon does one thing at a time.** One task owns the node, which keeps
  the order of events simple and makes long work delay everything else.
- **Two nodes that move at once and share no relay lose each other** until a new
  ticket or discovery on the local network, which is not written.
- **The transport's advisories must be watched by hand.** They are
  published where the common tool does not look.
- **Somebody must run a relay** for nodes that cannot connect directly.
  This record says it is not the project by default. Until a person or a
  group runs one, such nodes do not connect.
- **Evidence from real, independently operated machines cannot be produced
  with what the project has.** The brief's own criterion for its phase 1
  asks for it. The roadmap says what is needed from the owner.
- **The licence review needs two entries when compute work starts,**
  neither a decision: the exception the build check already relies on for
  the WebAssembly runtime, and the rule that only the runtime's minimal
  feature set is used, because its default features bring in a crate under
  a licence the check refuses.
- The words "exactly once", "revoked" and "answered" need their exact meaning wherever
  they are used ([tur-network.md](../architecture/tur-network.md),
  section 7).

## Verification

Shown on 23 December 2026, **on single CI runners only**, by the workflow
`exp-network`:

- The core on a simulated network, in one process: run 51228353618, commit
  `7007a04`. Clippy clean, 214 tests passed. The run ended red because the
  formatting was not yet committed; commit `ede4121` is that patch. **A run of
  the core's own checks that is green as committed does not exist yet.**
- The daemon, over real QUIC on loopback, whole daemons in one test process:
  run 51234066928, commit `f56ae4f`. Green as committed; 90 tests passed.
- The daemon as separate processes behind simulated routers with a relay of
  our own: runs 51225103517, 51227722689 and 51234890429. The first failed one
  check because of a packet of the harness itself; in the other two every
  assertion held.

| Decision | Shown by | State |
|---|---|---|
| 1, off by default | `the_settings_start_switched_off`, `a_node_that_is_switched_off_does_nothing`; every packet of the router experiment captured | Passed |
| 2, 7, pairing and roles | `pairing_gives_each_side_the_right_entry_and_the_same_code`, `a_stranger_who_guesses_is_stopped_and_disturbs_nobody`, `the_person_can_trust_a_revoked_node_again`; daemon: `a_person_decides_who_is_trusted`; a rejected pairing across routers | Passed |
| 3, the core alone | The core's whole test suite runs without a socket or a clock | Passed |
| 4, a real transport | N2, daemons on loopback | Held, in one process. As written it asked for three |
| 4, routers and a relay | N3, three runs; two more with the ledger of ADR-0031 beside it, 51263296689 and 51265837835 | Held: direct in 15 of 15 tries, relayed where predicted. The fourth run is red for a mistake of the harness in the phase about names |
| 5, the key | Unit tests of `src/identity.rs` with the vector of RFC 8032; `the_identity_is_created_once`, `a_key_that_others_can_read_is_refused` | Passed |
| 6, signed statements | Unit tests of `src/envelope.rs` and `src/record.rs` | Passed |
| 8, admission | `nodes_that_never_paired_open_nothing_to_each_other`, `a_revoked_node_is_out_at_once_and_is_not_told_why`; `a_revocation_reaches_the_persons_other_computer` | Passed |
| 9, addresses | `my_nodes_tell_each_other_where_my_peers_are`; `two_nodes_meet_at_the_relay_of_their_settings` | Passed |
| 10, 11, daemon and socket | The daemon's 90 tests, and again among the 129 of run 51255306781, commit `05d20af`, after the ledger of [ADR-0031](0031-tur-names.md) was added to it | Passed. No unit, no D-Bus |
| Messages | `messages_arrive_exactly_once_in_both_directions`, `messages_wait_for_a_node_that_is_cut_off`, `a_restart_loses_nothing_that_waits`, `a_restart_repeats_nothing_whose_acknowledgement_was_lost`; `kill -9` in the router experiment | Passed |
| P1 to P3 | N4 and N5 | Held on one runner. N5 with faults on the simulated network only |
| Real homes | N6 | Planned; no machines |

The hypotheses and their kill criteria are in
[frontier.md](../frontier.md), written before measuring. N1 was entered
after its run, so its criterion is a description.

To check against the current state of other projects before or while
implementing:

- Each crate, version and licence of the daemon's tree, by Cargo in CI.
  *Done:* 242 packages in run 51234066928, 243 in run 51255306781 with the ledger
  of names, all under accepted licences. To
  repeat at every update.
- The transport's advisories and whether an audit has appeared, at each
  step that updates it.
- That the transport, with the features chosen, contacts no server the
  test did not start. *Done* by capture in N3's second and third run. N2 did
  not record contacts.
- That the node identifier and the transport's identity are the same 32
  bytes in practice. *Done:* the daemon dials and accepts by node identifier,
  and every test with daemons depends on it.

Not verifiable with what the project has: independent operation, real
routers, real clocks, battery, sleep, metered connections. These stay "not
run" until machines exist.
