<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR names: names that belong to people and can change hands

> **Status, 23 December 2026: written, nothing shown.** The core of the ledger,
> `services/tur-names/`, is committed at `bd8b2b5` on the branch `feat/tur-names`.
> It was written without a compiler. Its first CI run, 51238729662, had been
> started and had given no result when this document was written, so nothing here
> says that the code compiles or that one of its 184 tests passes. No network
> carries it: there is no daemon for it and no gateway support. There is no
> ledger, no witness and no name. The decision is proposed in
> [ADR-0031](../adr/0031-tur-names.md) and not accepted.

- Evidence, sources and what others went through:
  [naming evaluation](../reports/tur-names-evaluation.md) (cited as "evaluation")
- Threats: [threat model](tur-network-threat-model.md), section 4.2
- Hypothesis N7 and its kill criterion: [frontier.md](../frontier.md)
- The layer it would be carried by: [tur-network.md](tur-network.md)

Labels in this document: **written** means in committed code of which no test
result is known; **designed** means decided on paper only; **open** means nobody has
decided.

## Four problems to know before anything else

1. **`mycompany.ai` is a name of the internet.** The owner's brief uses it. `.ai`
   belongs to Anguilla and is run for real. If a ledger here offered `.ai`, the same
   text could belong to one person here and to another on the internet, and every
   program that does not know the ledger would go to the one on the internet. No rule
   of a ledger can repair that. Only the choice of the suffix can: names below
   `.alt` are reserved for uses outside the DNS (RFC 9476) and never collide. The
   demonstration uses `mycompany.ai` because the brief names it, and runs a second
   time with `mycompany.tur.alt`. **No real ledger should offer a suffix of the
   internet.** `tur` alone is not safe either: it is the three-letter country code of
   Türkiye.
2. **Names that cost nothing are taken by scripts.** The evaluation found no
   counter-example. The daily limit for each key stops nobody who makes more keys.
   There is no policy against it in the design, because every policy that works is a
   decision about who gets names, and that is the owner's.
3. **Somebody chooses the witnesses.** Whoever writes the first document of a ledger
   does, and in this version they never change. Two of four can stop the ledger, or
   keep out one person's operations, without leaving evidence.
4. **Everything is public for good:** names, owner keys, and who gave what to whom.
   European guidance of July 2026 treats the keys of people as personal data. Nobody
   has asked a lawyer yet.

## 1. What it is, and what it is not

A **name** such as `mycompany.tur.alt` means the same for everybody who follows the
same **ledger**. It has an owner, which is one or more keys, and it can point at a
TUR site. A **witness** is a computer that puts signed **operations** into one
order, together with the others. Everybody else is a **follower**: it fetches the
ledger, checks all of it, and believes no witness's word.

| It is | It is not |
|---|---|
| A register of who owns a name | A register of who a person or a company is |
| Common to all who follow one ledger | Part of the DNS, or reachable from a normal browser |
| Free of a token, a fee and mining | Free of trust. A group of witnesses is trusted not to stop it |
| A pointer to a site | The site. Its content, its key, its data and its storage never move with a name |
| An addition | Needed. TUR Network works with site identifiers and local names, and goes on doing so |

**The amendments.** The first version of the design was evaluated the same day, and
changed. The changes are cited by letter:

| | Amendment | State |
|---|---|---|
| A | A ledger where nothing happens does not grow | written |
| B | Operations are passed on between witnesses, and wait until they are final or can never be valid | written |
| C | Identifiers cover what is signed, not the signature; one rule for checking a signature | written |
| D | Answers to an offer are bound to the offer, not to the version of the record | written |
| E | Everything below a name is frozen while it is offered; administrators create delegated sub-names only; counters never start again | written |
| F | No label with `--` at the third and fourth character | written |
| G | An operation is judged at the time of its own block; followers do not use blocks ahead of their clock | written |
| H | A registration is announced as a hash first | written |
| I | Owner keys carry a checksum; fingerprints can be read aloud as words | written |
| J | The statements about trust are corrected | written |
| K | Names expire unless renewed, for free, with a period of grace | **designed** |
| L | An owner can change keys without a transfer | written |
| M | A name can be pinned to one version of a site | written |
| N | The state carries a running hash of each name's history | written |
| O | Witnesses sign how far they are; every answer says how fresh it is | written |
| P | Recovery keys can veto and are not overruled by the owner's key alone, if the owner chose that | **designed** |

K and P change the formats. A ledger that began today could not simply go on when
they come. That is one more reason why no real ledger should begin today.

## 2. Why a ledger here, and nowhere else in TUR

ADR-0030 says "no blockchain", and that stands for everything but names. The test is
the same everywhere: **can two parties that do not trust each other both act on the
same thing at the same moment, so that only one of them can be right?**

| Case | Needs one agreed order? |
|---|---|
| Two strangers register the same name | **Yes** |
| The owner cancels while the recipient accepts | **Yes** |
| The recipient accepts just before or after the deadline | **Yes** |
| A recovery, and the owner who stops it | **Yes** |
| The owner changes the target | No, one party numbers its own changes |
| A site's versions, messages, copies, pairing, trust | No. That is why the rest of TUR Network has no ledger |

"Allow cancellation before finalization" in the brief is what makes the second case
necessary. A design without open registration and without cancelling would need no
agreement at all (ADR-0031, options).

What the agreement buys is **not** protection against forged ownership. Signatures
give that. It buys the absence of a single party that can stall or refuse, and it
does so only while at most one of four witnesses is dishonest.

## 3. How the witnesses agree

The protocol is **Streamlet** (Chan and Shi, 2020), with the published rules for
votes and finality. *Written* in `chain.rs` and `witness.rs`. Two rules are added,
about when to stay silent (A) and how time is read (G); the published safety proof
does not cover them.

**The ledger's document.** A *genesis document* lists the witnesses by their node
keys, the length of an epoch, the open suffixes and a few limits. The ledger's
identifier is the hash of its exact bytes. Nothing in it ever changes.

**Votes needed.** With *n* witnesses, `q` is two thirds of *n*, rounded up. A
ledger works with fewer than a third dishonest or absent. With **four**, three have to
agree and one may fail or lie.

1. **Epochs.** Time is cut into epochs, two seconds by default. Each has one leader,
   computed from the ledger's identifier and the number of the epoch, so everybody
   knows who it is.
2. **Propose.** The leader makes at most one block, on top of the longest *notarized*
   chain it knows. It makes none if no operation waits and none in the chain still has
   to become final.
3. **Vote.** A witness votes for the first block it sees from the leader of the current
   epoch, if everything in it is valid and it continues one of the longest notarized
   chains the witness knows. It votes **at most once in an epoch, for ever**, and
   writes that to disk before the vote leaves. The leader's block is its own vote.
4. **Notarized.** A block with votes of `q` different witnesses.
5. **Final.** When three blocks that follow each other are notarized and their epochs
   have no gap, such as 7, 8 and 9, everything **up to the second of them** is final.
   A final block is never undone.

```mermaid
sequenceDiagram
    participant A as Owner's node
    participant L as Leader of the epoch
    participant W as The other witnesses
    participant F as Any follower
    A->>L: signed operation
    L->>W: the operation, passed on
    Note over L,W: epoch 7
    L->>W: block with the operation, signed
    W->>W: check everything, store the vote, then vote
    W->>L: votes. Three of four, so it is notarized
    Note over L,W: epochs 8 and 9, other leaders, a block each
    Note over L,W: 7, 8 and 9 are notarized. Up to 8 is final
    F->>W: what is new?
    W-->>F: blocks with their votes
    F->>F: check signatures, votes, the three epochs, every operation, the state hash
```

By the rules, an operation that reaches the witnesses in epoch *e* is final before epoch
*e* + 4 begins, if messages are timely and nobody fails. With a witness down it takes a few
epochs more. **Nothing of this is measured.**

**A witness after a crash.** It keeps the last epoch it voted in, and how high the
longest notarized chain was that it knew. Until it knows a chain that high again, it
neither proposes nor votes.

**A witness that lies.** Two blocks or two votes for one epoch are kept as evidence and
reported. There is no punishment, because there is nothing to take away.

**Two final histories.** If a third or more of the witnesses sign both sides, that is
possible. With four witnesses, **two** are enough. A node that sees both histories
stops and has the proof. A node that sees one does not notice.

**Time.** The time of the ledger is the number of a block's epoch times the length of an
epoch. Every deadline is judged by the block that holds the operation. One dishonest
witness of four cannot move it. The clocks of the honest ones must agree within about an
epoch, and their operators have to use authenticated time.

**Fresh or old.** Votes prove that a block is *final*, not that it is the *latest*. So
witnesses also sign how far they are, and a follower says with every answer:

| Standing | Meaning |
|---|---|
| current | Two thirds of the witnesses said lately that they have nothing newer |
| behind | More witnesses than can be dishonest say there is more |
| unconfirmed | Neither. The answer may be old |

With each comes "verified as of": the last time two thirds confirmed it. Somebody
who is cut off sees that this time stands still. "Current" is still no proof about
this very moment.

## 4. Whom one has to trust

| Who | Can | Cannot |
|---|---|---|
| **The author of the genesis document** | Choose the witnesses, the suffixes and the limits, once. Give different people different documents | Change a name, or anything after the start |
| **One witness of four** | See every operation before it is final. Leave it out in the epochs it leads | Take a name it saw announced; stop the ledger; change an owner; show a follower a false one |
| **Two of four** (more than a third) | **Stop everything. Refuse one person, one name or one operation for as long as they like, without leaving evidence.** Make two histories final, which leaves proof if somebody sees both | Move a name without its owner's signature; change what a follower has already verified |
| **Three of four** | All of that, and decide alone what comes next and in which order | The same as above |
| **Whoever hands out the software or the genesis document** | Replace the whole register for those who trust them | Do it unseen, if people compare the ledger's identifier |
| **The owner of the site** a name points at | Change what visitors see, unless the target is pinned | Change the name |

"No administrator" is true in one sense: after the start no single party can change an
owner, and no single party can stop the ledger or refuse somebody. It is **not** true
that nobody chooses. "Independent" is a claim about people that no program can check:
four witnesses at one hosting company are one witness on the day it fails or gets a
court order.

**Membership that is open to all, without a token, is not solved** here or anywhere
the evaluation looked. One person can pose as a thousand, and the known remedies are money,
machines, or somebody who checks people.

**When the witnesses give up,** the register does not vanish: every follower has all of
it, verified. Whoever goes on from there writes a new genesis document, and everybody has
to agree on which one. The best-known ledger of this kind for identities ended in 2025
for want of money and attention, with its software in working order (evaluation, 1.11).

## 5. Names and owners

**The text** (*written*, `name.rs`). At least two labels joined by dots, at most 253
characters. A label has 1 to 63 characters of `a` to `z`, `0` to `9` and `-`, does
not begin or end with `-`, and has no `--` at the third and fourth character. No
other letters: many look alike, and what to do about that is not decided. `rn` still
looks like `m`, and there is no warning.

**Who may register what.** Anybody may register a name of one label directly below an
open suffix. Everything below a registered name belongs to the rules of that name. The
first valid registration in the order of the ledger wins.

**Identifier.** The hash of the ledger's identifier and the name. It never changes, no
matter who owns the name.

**An owner** (*written*, `owner.rs`) is one to eight keys and the number of them that
have to sign. An owner key is neither a node's key nor a site's: people, computers and
sites change hands separately. Its text is the letter `o` and 64 characters, with a
checksum, so a mistyped key is not a key. Its fingerprint can be shown as eight
characters or four words. These are short. They help to notice a mistake, not to stop
somebody who searches for a key with the same words.

**The record** of a name holds: its identifier, the owner, the **ownership epoch**, the
**version**, the target, administrators, recovery keys, a pending transfer, a pending
recovery, the name above, and its history.

- The **version** rises with every change.
- The **ownership epoch** rises with every new owner or new set of keys. Nothing signed
  for an old epoch is valid, whoever signed it and whenever it is sent.

**Operations** (*written*, `op.rs`, `state.rs`). Each is made for one ledger, one name,
one epoch and one version, and ends at a stated time. So it counts once and nowhere
else.

| Operation | Signed by | Effect |
|---|---|---|
| `register-commit` | any key | Announces a hash. Counted against the key's daily limit |
| `register` | the new owner | Registers the name behind an announcement |
| `set-target` | the owner; an administrator with `target`; the manager of a delegated name | Says which site the name shows, and if one version only |
| `set-admin`, `remove-admin` | the owner | Up to sixteen administrators, each with named rights and an end date |
| `set-recovery` | the owner | Chooses recovery keys and their delay, or nobody |
| `rotate-owner` | the owner | Other keys for the same owner. Administrators, managers and recovery stay |
| `transfer-start`, `transfer-cancel` | the owner | Offers the name to somebody; withdraws the offer |
| `transfer-accept`, `transfer-decline` | the recipient | Takes the name; declines it |
| `recovery-start`, `recovery-finish` | the recovery keys | Section 8 |
| `recovery-cancel` | the owner | Section 8 |
| `subname-create` | the owner; for a new delegated name also an administrator with `subnames` | Section 7 |
| `subname-remove`, `subname-release` | the owner | Section 7 |

**Announce, then register** (H). Every witness sees an operation before it is final.
Without protection it could take the name first, and nobody could prove it. So:

1. `register-commit` puts a hash of the ledger, the name, the owner and a random number
   on the ledger. It shows that somebody wants something, not what.
2. The person waits until it is final.
3. `register` shows the name and the random number. It is valid only if that hash has
   been there for at least the shortest time of the genesis document (a minute by
   default) and at most the longest (a day).

Whoever learns the name in step 3 has no announcement that is old enough. If the person
does not wait for step 2, the protection is gone.

**Expiry** (K, *designed*). A name would lapse unless its owner renews it, for free, once
in a period such as a year. In a period of grace after that it stops working and only the
last owner can renew it. Then it is free again. It does not stop squatting. It gives back
names whose keys are lost, and it lets the ledger's size settle. **Today names are for
ever, and so is the loss of a key without recovery.**

## 6. Changing hands

*Written.* One pending offer for each name, and two signatures: the owner's and the
recipient's.

```mermaid
stateDiagram-v2
    [*] --> Owned : register, epoch 1
    Owned --> Owned : rotate-owner by the owner, epoch raised
    Owned --> Offered : transfer-start by the owner
    Offered --> Owned : transfer-cancel by the owner
    Offered --> Owned : transfer-decline by the recipient
    Offered --> Owned : the offer runs out
    Offered --> NewOwner : transfer-accept by the recipient
    Owned --> Recovering : recovery-start by the recovery keys
    Offered --> OfferedRecovering : recovery-start by the recovery keys
    OfferedRecovering --> Offered : recovery-cancel by the owner
    OfferedRecovering --> Recovering : cancelled, declined or run out
    OfferedRecovering --> NewOwner : recovery-finish after the delay
    Recovering --> Owned : recovery-cancel by the owner
    Recovering --> NewOwner : recovery-finish after the delay
    NewOwner --> Owned : at once, epoch raised by one
```

"NewOwner" is not a state in which a name can stay. It is the one moment in which
everything below happens together.

**Until the recipient accepts, the owner is the owner.** While a name is offered, nobody
can change it or a delegated name below it. Only the answer, the cancellation and a
recovery are taken. So what the recipient inspects once the offer is on the ledger is what
they get. An acceptance is refused while a recovery is pending.

**The acceptance does all of this in one operation:** the owner is the recipient; the
epoch rises; administrators, recovery keys, and the managers of delegated names below are
gone; the target is what the recipient chose; the history has an entry with both owners,
the time, the height of the block, both operations, everything that was removed, and the
old and the new target.

**What the recipient decides about the site:**

| Choice | Effect |
|---|---|
| keep | The same site in its newest version. **The seller still has the key of that site and decides what visitors see** |
| keep, pinned | The same site, in one version that cannot change |
| set | A site of the recipient's |
| clear | No site |

The owner can exclude the first two when making the offer.

**If "cancel" and "accept" are sent at the same moment,** the order on the ledger
decides. The other is invalid everywhere.

**The wrong recipient.** An offer to a key that nobody has runs out. An offer to the
key of an attacker is accepted at once. Only the person who compares the key prevents
that. The command line prints it whole, with fingerprint and words. A request that the
recipient signs and sends first would be better, and is not designed.

**There is no undo.** The brief asks for that. A transfer to the wrong person is
corrected only if that person gives the name back.

## 7. Names below names

*Written.* Two kinds, one label below:

| | Delegated | Independent |
|---|---|---|
| Belongs to | The owner of the name above | An owner of its own |
| Who changes the target | That owner, or a manager they appointed | Its owner and administrators |
| Can be removed by the name above | Yes | **Never** |
| When the name above changes hands | Goes along. The manager is removed | Not touched |
| Has its own transfers and recovery | No | Yes |
| Created by | The owner, or an administrator with `subnames` | The owner only |

`subname-release` makes a delegated name independent, for good. A name that was
removed and is created again goes on with its old counters and its history, so nothing
that was signed for the old one is valid again.

**For a buyer:** every independent name that ever was created below a name stays, and
cannot be got rid of. The software should list them before somebody accepts. It does not
yet.

## 8. Recovery, and what it protects against

*Written:* an owner can choose recovery keys and a delay (a week or more by default). The
recovery keys start a recovery to a new owner. Everybody sees it on the ledger. The owner
can cancel it. After the delay the recovery keys finish it.

| What happened | Does it help today? |
|---|---|
| The key is **lost** | **Yes**, if recovery keys were chosen before. Otherwise the name is lost |
| The key is **stolen** | **No.** The thief can cancel the recovery, remove the recovery keys when none is pending, and give the name away. All of that takes seconds and is final |
| One of three keys is stolen or lost, and two have to sign | **Yes**, without recovery: the others change the keys with `rotate-owner` |
| The recovery keys turn against the owner | They get the name if the owner does not look for the length of the delay. They can also block sales by starting again and again, until the owner removes them |

**So several keys protect against theft, and recovery against loss.** Nobody is told of
a recovery but those who look at the ledger. A program that watches is not written.

**What amendment P would add** (*designed*). For owners who switch it on: giving the name
away, changing the recovery keys and changing the owner's keys take effect only after a
delay, in which the recovery keys can object. And a recovery could not be cancelled by the
owner's key alone. Then a thief with one key can annoy and not steal. The price: sales wait
or need the recovery keys to sign as well, and recovery keys that all turn against the
owner win. No rule can tell an owner from a thief who has the same key.

## 9. How it would be carried and used

**Designed. None of it exists.**

- **In the daemon.** Ledger traffic gets a protocol name of its own on the endpoint of
  `tur-networkd`. A follower can then reach a witness without being paired with it, and
  the list of trusted nodes is not touched. Witnesses know each other by the keys in the
  genesis document.
- **Being a witness** is a role a person switches on, off by default. It is the first
  thing in TUR Network that serves strangers, so it needs limits for each connection and
  for all together, before anything else.
- **In the gateway.** A name is looked up in the node's own verified copy, never at a
  witness. An answer that is not "current" is shown as such. A name and a site each need
  an origin of their own in the browser, which is not worked out. The host names of the
  gateway end in `.localhost` today, and a name of the ledger would have to fit below
  that.
- **A person's own local names** stay, and come first. They need no ledger.
- **For P@x:** explaining a record or a warning, reading only. It never signs.

Today a name points at a site in the offline command line only, `tur-names`. It makes
keys, genesis documents and operations, and reads a saved state.

## 10. The owner's brief, item by item

"Built" would mean compiled and tested. **Nothing is built in that sense.**

### A. Domain transfers

| Item | State | Where or why |
|---|---|---|
| 1 Recipient identification | written | The recipient's owner key, or several |
| 2 Recipient verification | written in part | Checksum, fingerprint, words. Whether the key belongs to the right *person* no ledger knows. A signed receive request is not designed |
| 3 Transfer initiation | written | `transfer-start` |
| 4 Explicit acceptance | written | `transfer-accept`, signed by the recipient |
| 5 Transfer configuration | written | Deadline, whether the target may be kept, the hash of an agreement |
| 6 Cryptographic authorisation | written | Ed25519; one to eight keys with a threshold |
| 7 "Blockchain recording" | written | The name ledger: blocks, votes, finality. It is a chain of blocks kept by a fixed group, without a token |
| 8 Ownership verification | written | A follower replays and checks everything |
| 9 Permission revocation | written | The epoch rises; administrators, managers and recovery keys go |
| 10 Transfer history | written | In the record, bound by a running hash |
| Cancellation before it is final | written | `transfer-cancel` |
| Recipient and name clearly visible before confirmation | written, command line only | `op show` prints the whole key. There is no graphical page |

### B. What moves with a name

| Component | State | Policy |
|---|---|---|
| Ownership of the name | written | By transfer |
| Reference to the site | written | Keep, keep pinned, set, clear |
| Source files, application packages, backend services, storage arrangements | not done | Not on the ledger. They have their own keys and owners. The two people can agree, and put the **hash** of the agreement into the offer (written). Nothing carries it out |
| Sub-names | written | Delegated ones go along, independent ones do not |
| Administrative permissions | written | Never move |
| Private databases and user data | by design | **Never move.** The ledger holds nothing of the kind |

### C. State transition

| Item | State |
|---|---|
| Stable identifier; previous and new owner; time; transaction identifier; ownership version; previous permissions; new controller; configuration | written, all in the history entry of the acceptance |
| The epoch rises; old signatures have no effect | written |
| The site stays unless somebody decides otherwise; the recipient can inspect, keep, replace, remove | written. **With the warning of section 6 about the seller's key** |

### D. Sub-names

| Item | State |
|---|---|
| Transfer of a sub-name; of the name above; independent ownership; delegated management | written |
| Recovery of a sub-name | written: an independent one has its own; for a delegated one the owner above replaces the manager |
| Independent names survive a transfer of the name above | written |

### E. Marketplace and payments

**Designed only, and in part not possible as asked.**

| Item | State | Why |
|---|---|---|
| Listings, offers | designed | Signed statements outside the ledger. They must never be executable without a new signature of the owner |
| Direct sale | works with what is written | An ordinary transfer, and a payment outside. One of the two goes first and trusts the other |
| Escrow | designed | A person or company both trust. "Smart-contract" escrow would need a contract language and an asset on the ledger |
| **Atomic settlement** | not done | "Atomic" means that name and payment change hands together or not at all. That needs **both on one ledger**, so a payment asset here, which is a token. Between two ledgers it is only possible with somebody trusted or with assumptions about time: a swap with a hash lock gives one side a free option, and turns a stalled ledger into a loss (evaluation, 7.4). Such a swap is an option on paper. It is not called atomic |
| Verification, history | written | As for every transfer |
| No forced payment, no token | written | There is no payment at all |

### F. Recovery

| Item | State |
|---|---|
| Recovery keys; several keys; trusted recovery identities; time delay | written. Trusted people are recovery keys that they hold |
| Hardware keys | designed. A passkey signs a structure of its own and is bound to a DNS domain, so it needs another kind of key and signature. The byte for the scheme in an owner key leaves room |
| Notifications | written in part: visible on the ledger. Nothing tells the person |
| Auditable; no central intervention | written. No key of the witnesses or the project can move a name |

### G. Security

| Threat | State |
|---|---|
| Incorrect recipient | written: nothing without acceptance; checksum. An attacker's key accepts |
| Unauthorised transfer | written: the owner's threshold |
| Compromised key | **written for several keys only.** One stolen key is the end (section 8) |
| Replay, reuse of signatures | written: ledger, name, epoch, version, end |
| Conflicting requests | written: one offer at a time, and one order |
| Malicious administrators | written: named rights, an end date, nothing that cannot be undone |
| Attacks on sub-names | written; the list for a buyer is missing |
| Atomic; never ambiguous; not reversible | written |

### H. The demonstration

*Written* as `tests/demonstration.rs`, with `mycompany.ai` and with `mycompany.tur.alt`,
on a simulated network with four witnesses, and Alice, Bob and Carol as followers. **No result
is known.**

| Step | Test |
|---|---|
| 1 Alice owns the name | `step_1_alice_owns_the_name` |
| 2, 3 She offers it, Bob receives and accepts | `steps_2_and_3_bob_sees_the_offer_and_only_he_can_accept` |
| 4, 5 The ledger records it, Bob is the owner | `steps_4_and_5_every_node_says_that_bob_is_the_owner` |
| 6 Old credentials are dead | `step_6_what_alice_and_her_administrator_sign_has_no_effect` |
| 7, 8 The site stays, and Bob publishes a new one | `steps_7_and_8_the_site_stays_until_bob_changes_it` |
| 9 Everybody reads the same history | `step_9_everybody_reads_the_same_history` |

Seven more tests cover a witness that is down, a leader with two blocks, cancel against
accept, an offer that runs out, two recipients, a follower that was away, and three of four
witnesses down. In step 8 Bob points the name at a site of his own. A site's key is never
handed over.

**"Between independently operated TUR nodes"** is not shown by this and cannot be: it
needs four operators and a network.

## 11. Open questions for the owner

1. **Which suffix?** (a) Below `.alt`, such as `tur.alt`: never collides, looks less good,
   and browsers do not open it. (b) `tur`: a country's code, and not reserved for us.
   (c) `.ai` and the like for everybody, as in the brief. (d) Real names of the DNS, only for
   whoever proves again and again that they control them there.
   *Recommendation: (a), with (d) as a later addition. Never (c) on a real ledger.*

2. **What stops somebody from taking ten thousand names?** (a) Nothing, and say so. (b) A
   fee in ordinary money, taken by each witness for the names it lets in. (c) Each witness
   lets in a number of names a day by its own rule: an invitation, a proof, a fee.
   (d) Proof of a DNS name.
   *Recommendation: (c), written down as what it is: witnesses are then registrars.* No choice
   is free, open and proof against squatting.

3. **Do names expire?** (a) Yes, with free renewal and a period of grace (K). (b) No.
   *Recommendation: (a), before any ledger that is not a test.* It cannot be added to names
   that were given for ever.

4. **Who are the witnesses?** (a) Four computers of the owner: a test, and no more
   independent than one. (b) At least seven people or organisations in different places, at
   different hosting companies. (c) Not now.
   *Recommendation: (a) for the test, and no real ledger without (b).* With seven, three can
   stop it and two can fail.

5. **How does the set of witnesses change?** (a) Never: a new ledger each time. (b) By a vote
   of the witnesses, on the ledger. (c) By whoever wrote the first document.
   *Recommendation: (b), designed and simulated before a real ledger.* It makes old keys
   dangerous, which needs an answer first (evaluation, 4.5).

6. **Protection against a stolen key (P).** (a) Build it, off unless the owner of a name
   switches it on. (b) Build it, on by default. (c) Leave it at several keys.
   *Recommendation: (a), before the format is fixed.*

7. **Is a name kept in step with its site by default after a transfer?** Today it is, and the
   seller controls it. (a) Keep, with a warning. (b) Pin by default. (c) Force a choice.
   *Recommendation: (c).* It is one more question at the most important moment.

8. **The legal questions.** Eighteen are in the evaluation, 5.9: among others, who is liable,
   whether the keys of people may stay public for ever, and what a court can order. (a) Before
   any ledger that others can use. (b) Later.
   *Recommendation: (a).* For the simulated test nothing is needed.

9. **Is it wanted at all, now?** (a) Finish the simulated test (N7), then decide. (b) Stop, and
   use local names only. (c) Go on to a network at once.
   *Recommendation: (a).* The code is written, a test costs little, and the questions above are
   not technical.

## 12. What is not known

- Whether the code compiles, and whether it does what is written here.
- Whether the two added rules (A and G) keep the safety of the published protocol. Reasons are
  in the evaluation, 3.5. The three hundred schedules in `tests/consensus.rs` are meant to look
  for a counter-example. No result is known.
- How it behaves over a real network, with real clocks, and with more than four witnesses.
- How large a ledger becomes. Every follower keeps and replays all of it.
- Whether anybody wants such names. The evaluation's evidence from other projects is
  discouraging.
