<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# ADR-0031: TUR names — a ledger without a token, for names only, kept by a fixed group of witnesses

- **Status:** Proposed
- **Date:** 2026-12-23
- **Specification sections:** none describes names between computers; §12.1
  (host security), §29.3 (error code registry); `AGENTS.md` (standalone
  programs, an ADR for anything that affects an interface or security)
- **Related:** [ADR-0005](0005-languages-and-workspace.md),
  [ADR-0030](0030-tur-network.md) (its position P9, "no blockchain", gets one
  exception here); design [tur-names.md](../architecture/tur-names.md);
  evidence [tur-names-evaluation.md](../reports/tur-names-evaluation.md);
  threats [tur-network-threat-model.md](../architecture/tur-network-threat-model.md),
  section 4.2; hypothesis N7 in [frontier.md](../frontier.md)

## Context

The owner's third brief asks that a name such as `mycompany.ai` can belong to a
person, point at a TUR site, and be handed to somebody else: offered, accepted,
cancelled before it is final, recorded for good, with every old permission void
afterwards. It asks that this works "between independently operated TUR nodes
without requiring a centralized TUR administrator", without a token and without
forced payment.

TUR Network has no such names. A site is found by its identifier, which is a key,
and a person can give it a local name that nobody else sees.

What is known:

- **Names that everybody shares need one agreed order of events.** Two
  strangers can want one name, and an acceptance can race a cancellation or a
  deadline. Everything else about names needs signatures and counters only
  (evaluation, section 2.3).
- **No name system is at the same time readable for people, open to all, free, and
  proof against squatting.** In the closest precedent for free names, 28 of
  196,023 pointed at a real site (evaluation, section 6).
- **Name systems on public chains are in retreat, and ledgers kept by a group end
  when nobody pays for the group** (evaluation, sections 1.0 and 1.11).
- **A name that looks like one of the DNS is a different name,** and only software
  that knows the ledger can tell.
- **An implementation exists and passes its tests in CI.** The ledger,
  `services/tur-names/`: 233 tests with simulated witnesses (run 51267422379,
  commit `545dcf1`). The daemon that carries it,
  `services/tur-networkd/`: 12 tests with whole daemons on loopback, in one process
  (run 51255306781, commit `05d20af`). Between separate processes behind simulated
  routers a name changed hands with one witness killed (run 51265837835, commit
  `07674d5`). One machine each time.

What is not known:

- Whether it works between computers, over a real network or between independent
  operators. None of that has been tried.
- Whether the implementation is right beyond what its tests ask. Nobody from outside
  has read it.
- Who would be witnesses, and how their group would change.
- The legal position of witnesses, of the project, and of a permanent public
  record of people's keys. Eighteen questions for a lawyer are open (evaluation,
  section 5.9).

Constraints: no token (ADR-0030, the brief). Crate licences are held against an
allow-list. CI is the only compiler. No machines exist for independent operation.

## Options considered

1. **No global names** — local names and petnames only, as the GNU Name System
   argues: each person names what they know, and passes a name on as an
   introduction. *Advantages:* no ledger, no witnesses, no squatting, no dispute
   with the DNS, nothing public. It exists already for sites. *Costs:* a name
   printed on paper means nothing to a stranger, and there is nothing to
   transfer. It does not do what the brief asks.
2. **An existing public chain**, such as ENS on Ethereum. *Advantages:* it runs,
   it is attacked every day and has survived, it has commit–reveal, expiry and
   tools, and nobody in this project chooses who runs it. *Costs:* every
   registration and transfer is paid in that chain's token, which the brief
   rules out as a requirement; a node has to follow a large chain or trust a
   server that does; the rules are somebody else's, and transfers there need no
   acceptance.
3. **A transparency log with witnesses that countersign** — one operator puts
   operations into order, and others sign only that the log grows and never
   changes. *Advantages:* far less code; a changed history is as hard to make as
   with option 5; public witnesses are beginning to exist. *Costs:* the one
   operator can stall or refuse anybody, and is the central administrator the
   brief excludes.
4. **Consistent broadcast without consensus** — witnesses sign each owner's
   numbered operations, and no order between owners exists. *Advantages:* no
   leader, faster, simpler in part. *Costs:* it cannot decide who of two
   strangers was first, nor accept against cancel. Those cases need consensus
   beside it, so there are two mechanisms. The one large system that had both
   switched the fast one off in 2026. It needs the same two thirds of the same
   witnesses, so it saves no trust.
5. **A ledger of our own, agreed by a fixed group with a Byzantine
   fault-tolerant protocol.** Two ways to build it:
   - **5a. Streamlet, written here.** *Advantages:* the smallest set of rules,
     published, with a machine-checked safety proof by others; no new dependency;
     testable without a network, like the core of TUR Network. *Costs:* nobody
     runs it in production; no maintained Rust implementation was found, so every
     fault is ours to find; two rules are added that the proof does not cover;
     fixed epochs make it slow with a faulty leader, which names can bear.
   - **5b. A maintained library** — `commonware-consensus` (Simplex) or Malachite
     (Tendermint). *Advantages:* other people find faults too; better behaviour
     with faulty leaders. *Costs:* beta or alpha by their own words, no audit
     found, a large dependency with views on networking and storage; licences
     and trees not checked against this project's rules.

   Both share the cost that matters most: **somebody chooses the witnesses, and
   more than a third of them can stop the ledger or refuse a person without
   leaving evidence.**

## Decision

If TUR gets names that everybody shares, they are kept on a ledger of its own: for
names only, without a token, agreed by a fixed group of witnesses with
Streamlet (option 5a), and verified in full by every node that uses it. It is
optional, separate from the core of TUR Network, and an experiment until
hypothesis N7 has held. Option 1 stays in place beside it, and is what remains if
this record is refused.

In detail:

1. **Names only.** Nothing else in TUR may be put on it: no content, no messages,
   no accounting, no identity of people. A further use needs its own record.
2. **No token, no fee, no payment, and no settlement called "atomic".** A
   marketplace is a separate decision.
3. **The agreement is replaceable.** The rules for names do not depend on
   Streamlet. If 5a disappoints, 5b is next.
4. **Every node verifies everything** and trusts no witness's word. A saved copy
   is enough to carry the register on without the witnesses.
5. **A transfer needs both signatures,** happens in one operation, voids every
   older permission, and cannot be undone. No key of the project or of the
   witnesses can move a name.
6. **Content is separate.** A name points at a site. Keys, files and private data
   never move with it.
7. **Registration is in two steps** (announce, then reveal).
8. **No real ledger before:** N7 has held; the owner has chosen a suffix, and not
   one of the internet; expiry and the guard for stolen keys are in the format or
   refused (*both are in it now*); a way to change the witnesses exists; there are at least seven
   independent ones; and a lawyer has answered the questions. Until then every
   ledger is a test and is called one.
9. **What may be claimed.** Not "decentralised", "censorship-resistant",
   "permanent" or "unstoppable" without the qualification that belongs to it. The
   technique is not new.

The questions in [tur-names.md](../architecture/tur-names.md), section 11, stay
with the owner.

## Consequences

Easier:

- A name can be printed, said aloud and sold, and means the same to everybody on
  the same ledger.
- A transfer is clear at every moment, and everybody can check it later.
- The rules can be tested with faults and liars in milliseconds, without a
  network.

Harder, and what must now be true elsewhere:

- **TUR has a component that depends on a group of operators.** For the rest of
  TUR Network nobody has to run anything for anybody. Names live as long as their
  witnesses care.
- **The project owns a consensus implementation.** A fault there can lose names.
  It needs review by somebody from outside before anybody relies on it.
- **ADR-0030's "no blockchain" needs this exception** wherever it is quoted.
- **A stolen single key means a lost name,** unless the owner chose several keys, or
  a guard and recovery keys that somebody watches. Neither is the default. Documents
  and programs have to say so.
- **Protection needs somebody who watches, and nothing tells them.** Offers,
  recoveries and guarded changes are on the ledger. No program looks for them and no
  notice reaches a person.
- **Names expire.** An owner who forgets to renew loses the name, and old links then
  lead to whoever registers it next.
- **Names are taken early by whoever is quick,** unless the owner chooses a policy.
- **Personal data becomes public and stays so.** That may be reason enough to stop.
- **Being a witness serves strangers.** The daemon has this role now, off by
  default, with a protocol of its own and limits for guests. The limits do not stop
  somebody with many keys (threat model, 4.2).
- **A browser keeps what a site stored under a name,** and shows it to the site of
  the next owner. Not solved.
- **A witness that lost its disk is silent before it votes again,** so that it cannot
  vote twice. The cost: with four witnesses, one that is gone for good and one that
  lost its disk **stop the ledger until the set of witnesses changes, which is not
  built**. That is one more reason for at least six, and for decision 8's "a way to
  change the witnesses".
- **An operator makes a statement nobody can check:** `names witness-init` says that a
  node has never voted. Who may run it, and when, is a rule between people
  ([tur-names.md](../architecture/tur-names.md), question 10).
- The format is not frozen. A change means a new ledger, and today's are thrown away.
- Two new families of error codes: `TUR-NAMES-*` in the ledger, and
  `TUR-NETWORK-NAMES-*` in the daemon.

## Verification

Shown on 23 December 2026, **on single CI machines only**, by the workflow
`exp-network`:

- **S**, run 51267422379, commit `545dcf1`: the ledger with simulated witnesses. 233
  tests passed, green as committed.
- **D**, run 51255306781, commit `05d20af`: whole daemons over QUIC on loopback in one
  process. Green as committed, 129 tests, 12 of them about names.
- **R**, run 51265837835, commit `07674d5`: separate processes in network namespaces,
  followers behind simulated routers. Green. The run before it, 51263296689, broke off
  through a mistake in the harness and showed nothing about names.

| To be shown | By | State |
|---|---|---|
| The brief's demonstration | S: `tests/demonstration.rs`, 15 tests, each step with two names, and again with a silent and with a contradicting witness. D: `the_demonstration_of_the_brief`, and once more with one witness that is never there. R: with a witness killed | Passed. Independent operation is not part of it |
| No contradiction between honest nodes, no name with two owners | S: `tests/consensus.rs`, 128 schedules from fixed seeds in which names are registered, traded and recovered, 108 of them with one dishonest witness of four | No counter-example. Not a proof |
| No second vote after a crash | S: a crash after every action; 48 schedules with crashes while voting; 12 with a lost disk. D: a deleted directory. R: one `SIGKILL` | None in S. In D and R nobody had evidence of one |
| Every rule and every refusal | S: 174 unit tests; `tests/names.rs`, 17 tests | Passed |
| The command lines | S: `tests/cli.rs`, 11 tests. D: with a saved state and a fixed version. R: every operation signed by `tur-names` and handed in with `tur-networkd` | Passed |
| Daemons as witnesses under trouble | D: one or two missing; restarts; a follower that is cut off; a stranger; a flood. R: two missing; a follower cut off by its router | Passed. No daemon lied |
| Recovery, the guard, sub-names, other keys, expiry | S only | Passed. Not tried with daemons |
| Clocks that disagree, a lying process, real networks | roadmap, step 13 | Not started |
| Independent operation | several operators | Not possible with what the project has |

The kill criterion is that of N7: any counter-example in the safety test, or any
step that needs trust in a single witness's word. **Neither was found**
([outcome](../frontier.md#what-came-out-of-n7-23-december-2026)). That says that the
technique held as far as it was tried. It is no answer to the questions of the owner.

To check before or while implementing:

- That the rules in the code are those of the paper. The evaluation could not open
  the paper itself and used a textbook chapter by one of its authors.
- That the silence rule and the reading of time do not weaken the published proof, and
  that 66 epochs and a quorum of the others are enough after a lost disk.
- That all witnesses judge every signature alike. *One rule in the code, tested on one
  kind of machine.*
- The state of the libraries in option 5b, whenever the choice is looked at again.
- RFC 9476 and ICANN's position on names outside the DNS, before a suffix is
  chosen.
