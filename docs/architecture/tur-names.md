<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR names: names that belong to people and can change hands

> **Status, 23 December 2026: built and tested on single CI machines, used by
> nobody.** The ledger's rules and agreement, `services/tur-names/`, pass 233 tests
> with **simulated** witnesses (run 51253287492, commit `fef50d1`; red for formatting
> only). The daemon `tur-networkd` carries the ledger, and 12 tests with whole daemons
> over QUIC on loopback, in one process, pass (run 51255306781, commit `05d20af`). The
> owner's demonstration also ran once between **separate processes behind simulated
> routers**, with one witness killed (run 51265837835, commit `07674d5`). All of that is
> **one machine at a time**. Nothing has run between two computers, over a real
> network or between independent operators. No ledger exists outside the tests, and
> nothing is in the OS image. The decision is proposed in
> [ADR-0031](../adr/0031-tur-names.md) and not accepted.

- Evidence, sources and what others went through:
  [naming evaluation](../reports/tur-names-evaluation.md) (cited as "evaluation")
- Threats: [threat model](tur-network-threat-model.md), section 4.2
- Hypothesis N7 and its kill criterion: [frontier.md](../frontier.md)
- The layer that carries it: [tur-network.md](tur-network.md)
- References of the code: [tur-names](../../services/tur-names/README.md),
  [daemon, section "Names"](../../services/tur-networkd/README.md#names)

Labels in this document:

| Label | Meaning |
|---|---|
| **routers** | Built, and it ran between separate daemon processes in network namespaces of one machine, followers behind simulated routers: phase P10 of [`tests/nat`](../../services/tur-networkd/tests/nat/README.md#p10-a-name-changes-hands), run 51265837835, commit `07674d5`. One run. Unless it says otherwise, the *daemons* tests cover it too |
| **daemons** | Built, and tested with whole daemons in one process on loopback: `services/tur-networkd/tests/names.rs`, run 51255306781, commit `05d20af` |
| **simulated** | Built, and tested only in the component `tur-names`: with simulated witnesses (`tests/`) or on the rules alone (`src/**/tests.rs`). Run 51253287492, commit `fef50d1` |
| **designed** | Decided on paper only |
| **not done** | Neither |
| **open** | Nobody has decided |

## Four problems to know before anything else

1. **`mycompany.ai` is a name of the internet.** The owner's brief uses it. `.ai`
   belongs to Anguilla and is run for real. If a ledger here offered `.ai`, the same
   text could belong to one person here and to another on the internet, and every
   program that does not know the ledger would go to the one on the internet. No rule
   of a ledger can repair that. Only the choice of the suffix can: names below
   `.alt` are reserved for uses outside the DNS (RFC 9476) and never collide. The
   demonstration uses `mycompany.ai` because the brief names it. The simulated one
   runs a second time with `mycompany.tur.alt`. **No real ledger should offer a suffix of the
   internet.** `tur` alone is not safe either: it is the three-letter country code of
   Türkiye.
2. **Names that cost nothing are taken by scripts.** The evaluation found no
   counter-example. The daily limit for each key stops nobody who makes more keys.
   Names expire after a year unless they are renewed, and a script can renew. There is
   no policy against it in the design, because every policy that works is a decision
   about who gets names, and that is the owner's.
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
| A | A ledger where nothing happens does not grow | simulated |
| B | Operations are passed on between witnesses, and wait until they are final or can never be valid | simulated |
| C | Identifiers cover what is signed, not the signature; one rule for checking a signature | simulated |
| D | Answers to an offer are bound to the offer, not to the version of the record. Later the same for recoveries, guarded changes and the dismissal of an administrator | acceptance: routers; the rest: simulated |
| E | Everything below a name is frozen while it is offered; administrators create delegated sub-names only; counters never start again | simulated |
| F | No label with `--` at the third and fourth character | simulated |
| G | An operation is judged at the time of its own block; followers do not use blocks ahead of their clock | simulated |
| H | A registration is announced as a hash first, and the follower keeps the registration back until nobody can be faster | routers; the attack: simulated |
| I | Owner keys carry a checksum; fingerprints can be read aloud as words | daemons (shown on the recipient's node) |
| J | The statements about trust are corrected | text |
| K | Names expire unless renewed, for free, with a period of grace | simulated |
| L | An owner can change keys without a transfer | simulated |
| M | A name can be pinned to one version of a site | daemons: the name goes on showing its version while the site goes on |
| N | The state carries a running hash of each name's history | simulated |
| O | Witnesses sign how far they are; every answer says how fresh it is | routers |
| P | Recovery keys can veto and are not overruled by the owner's key alone, if the owner chose that | simulated |

K and P were added in a second round the same day. After the amendments, tests and
reading led to more rules: an announcement or the start of a recovery cannot be sent
twice; the end of an offer voids what was refused meanwhile; and whoever gets a name by
new keys or a recovery has to sign for it.

The formats changed with each round and are not frozen. That is one more reason why no
real ledger should begin today.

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
votes and finality. Built in `chain.rs` and `witness.rs`. Two rules are added,
about when to stay silent (A) and how time is read (G); the published safety proof
does not cover them.

**What the tests show.** `tests/consensus.rs` looks for a contradiction in three ways:

- **128 schedules with trade**, each from a fixed seed. Six times, four stormy epochs are
  followed by five calm ones. In a storm messages are late, overtake each other and get
  lost, a node is cut off, and nodes crash, also between two of the actions of one event or
  at the moment they vote, and begin again from their disk. In 108 of the 128 one witness
  of four is dishonest, in one of six ways. Meanwhile six people, all through one follower,
  announce, register, change targets, offer, change keys, and set up, start and finish
  recoveries, on three names. Two people may want the same name. Every offer is accepted
  and cancelled at the same moment.
- **48 schedules in which witnesses crash while they vote**, with one that always makes
  two blocks.
- **12 in which a witness loses its disk just after a vote and says so**, and 12 in which
  it does not say so. In the last twelve it does vote twice, which shows why it has to,
  and that the simulation notices.

Checked during the 128: no two honest nodes have different final blocks at a height, or
different states or owners after the same one; no honest witness votes for two blocks in one
epoch; nobody finds two final histories. At the end the final blocks are executed again,
by the same rules but without the chain of any node: every operation in them is valid; a
name has one owner in each ownership epoch, its epoch never falls, it does not vanish and
is registered at most once; every offer ended in exactly one way; and whatever the follower
said about an owner, whenever it said it, was so at the height it named.

**None was violated.** That is a search that found nothing, and not a proof. The schedules
have no administrators, names below names, guard, renewal, expiry or fixed versions.
An earlier search, 300 schedules with announcements only, found nothing either (run
51245346235). With daemons no witness ever lied.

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
epochs more. The first statement was tested in the simulation, for 15 operations in a
calm network. It was measured with daemons once, behind simulated routers and with epochs
of **one** second: 2.5 to 3.5 seconds for a change with four witnesses, 4.3 and 8.9 seconds
with one of them killed, and 6.3 seconds for a registration with an announcement that has
to be three seconds old. With the usual values, two and sixty seconds, nothing was measured.

**A witness after a crash.** It keeps the last epoch it voted in, and how high the
longest notarized chain was that it knew. Until it knows a chain that high again, it
neither proposes nor votes. The daemon also never votes in the epoch in which it starts. A
witness whose blocks are damaged does not start. *Simulated*: crashes after every single
action. *Daemons*: orderly stops. *Routers*: one `SIGKILL`, after which it went on.

**A witness without a record of its votes** may be new, or may have lost its disk. Nobody
can tell which, so it is taken for lost and is **silent** (*daemons*): it answers and passes
on, and neither votes nor proposes until

1. 66 epochs are over, about two minutes. By then nobody takes a vote any more for an
   epoch in which it may have voted before; and
2. a quorum of the **other** witnesses has said after that how far they are, and it knows a
   chain as long as each of theirs.

On a new ledger that would only be waiting. So whoever runs a witness can say, once and
before the first start, "this node has never voted on this ledger" (`tur-networkd names
witness-init`). Nothing checks whether it is true.

**What it costs.** With four witnesses a quorum of the others is all three. So **one that is
gone for good and one that lost its disk stop the ledger**, until the set of witnesses can
change, which is not built. With up to five witnesses all others have to be heard, with six
or seven one may be missing. **What it does not cover:** an *older* copy of the directory,
which looks like a good one; a clock more than 64 epochs behind after the loss; a ledger
with one witness; and somebody who runs the command and is wrong.

**A witness that lies.** Two blocks or two votes for one epoch are proof against it. The
daemon of a witness that sees them keeps both statements with their signatures, one file for
each witness and epoch, at most 64 (tested without a liar, by unit tests). Followers keep
none, no program checks such a file, and nobody is told. There is no punishment, because
there is nothing to take away.

**Two final histories.** If a third or more of the witnesses sign both sides, that is
possible. With four witnesses, **two** are enough. A node that sees both histories
stops. A node that sees one does not notice.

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
this very moment. The time is that of the witnesses' clocks. The gateway compares it
with the clock of its own computer, and refuses to show a name after ten minutes without
a confirmation, unless the person chose another limit.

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

**The text** (`name.rs`). At least two labels joined by dots, at most 253
characters. A label has 1 to 63 characters of `a` to `z`, `0` to `9` and `-`, does
not begin or end with `-`, and has no `--` at the third and fourth character. No
other letters: many look alike, and what to do about that is not decided. `rn` still
looks like `m`, and there is no warning.

**Who may register what.** Anybody may register a name of one label directly below an
open suffix. Everything below a registered name belongs to the rules of that name. The
first valid registration in the order of the ledger wins.

**Identifier.** The hash of the ledger's identifier and the name. It never changes, no
matter who owns the name.

**An owner** (`owner.rs`) is one to eight keys and the number of them that
have to sign. An owner key is neither a node's key nor a site's: people, computers and
sites change hands separately. Its text is the letter `o` and 64 characters, with a
checksum, so a mistyped key is not a key. Its fingerprint can be shown as eight
characters or four words. These are short. They help to notice a mistake, not to stop
somebody who searches for a key with the same words.

**The record** of a name holds: its identifier, the owner, the **ownership epoch**, the
**version**, the target, administrators, recovery keys, a pending transfer, a pending
recovery, a change that waits for the guard, the name above, the end of its lifetime, and
its history.

- The **version** rises with every change.
- The **ownership epoch** rises with every new owner or new set of keys. Nothing signed
  for an old epoch is valid, whoever signed it and whenever it is sent.

**Operations** (`op.rs`, `state.rs`). Each is made for one ledger, one name, one epoch
and one version, and ends at a stated time. So it counts once and nowhere else. Those
marked with * state no version and are bound to what they answer instead. Otherwise a
thief or a hostile administrator could void them by changing something first.

| Operation | Signed by | Effect |
|---|---|---|
| `register-commit` | any key | Announces a hash. Counted against the key's daily limit |
| `register` | the new owner | Registers the name behind an announcement |
| `renew` | the owner | Keeps the name for one lifetime more, for nothing |
| `set-target` | the owner; an administrator with `target`; the manager of a delegated name | Says which site the name shows, and if one version only |
| `set-admin`, `remove-admin` * | the owner | Up to sixteen administrators, each with named rights and an end date |
| `set-recovery` | the owner | Chooses recovery keys, their delay, the guard and who can cancel, or nobody |
| `rotate-owner` | the owner **and** the new keys | Other keys for the same owner. Administrators, managers and recovery stay |
| `transfer-start`, `transfer-cancel` * | the owner | Offers the name to somebody; withdraws the offer |
| `transfer-accept` *, `transfer-decline` * | the recipient | Takes the name; declines it |
| `recovery-start` * | the recovery keys **and** the new owner | Section 8 |
| `recovery-finish` * | the recovery keys | Section 8 |
| `recovery-cancel` * | the owner; **and** the recovery keys if the owner chose that | Section 8 |
| `guard-finish` * | the owner | Lets a change that waited take effect. Section 8 |
| `guard-veto` * | the recovery keys, or the owner | Stops a change that waits. Section 8 |
| `subname-create` | the owner; for a new delegated name also an administrator with `subnames` | Section 7 |
| `subname-remove`, `subname-release` | the owner | Section 7 |

Whoever becomes the owner of a name that exists has signed for it, with one exception:
the owner of a new independent name below another.

**Announce, then register** (H). Every witness sees an operation before it is final.
Without protection it could take the name first, and nobody could prove it. So:

1. `register-commit` puts a hash of the ledger, the name, the owner and a random number
   on the ledger. It shows that somebody wants something, not what.
2. The person waits until it is final.
3. `register` shows the name and the random number. It is valid only if that hash has
   been there for at least the shortest time of the genesis document (a minute by
   default) and at most the longest (a day).

Whoever learns the name in step 3 has no announcement that is old enough. If the person
does not wait for step 2, the protection is gone. A simulated test takes a name from such
a person (`whoever_shows_the_name_too_early_can_lose_it_to_a_witness`). **So the
follower waits for them:** both operations can be handed in at once, and it keeps the
second to itself until the first is final and old enough. The daemon keeps it on its disk
over a restart. Any other client has to do the same, and the ledger cannot check it.

**Expiry** (K, *simulated*). A name has a lifetime, a year unless the genesis document says
otherwise. In the last third of it the owner can renew it, for free. In the period of
grace after it, 30 days, the name shows nothing, and only a renewal or a recovery is
possible. Then anybody can announce and register it. Its counters and its history go on,
so nothing signed for the old owner is valid. It does not stop squatting. It gives back
names whose keys are lost. The history still grows for ever. **Nothing renews by itself
and nobody is reminded.** Old links to a name that expired lead to whoever registers it
next.

## 6. Changing hands

One pending offer for each name, and two signatures: the owner's and the recipient's.
Offer, acceptance and their effects are tested with *daemons*; cancelling, declining,
running out, and the race between "cancel" and "accept" are *simulated*.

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
everything below happens together. If the owner chose a guard (section 8), an offer waits
for that time first and can be vetoed.

**Until the recipient accepts, the owner is the owner.** While a name is offered, nobody
can change it or a delegated name below it. Only the answer, the cancellation, a recovery
and the dismissal of an administrator are taken. So what the recipient inspects once the offer is on the ledger is what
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

The owner can exclude the first two when making the offer. "Keep", unpinned, is what the
command line does if nothing is said, with a warning in capitals. For a pin, `site status`
prints the version and the identifier of its record.

**A pinned version is kept** (*daemons*) by every node that follows the ledger and has the
site, although newer ones replace it otherwise. The limits: the version must still be there
when the name begins to show it; at most 64 versions are kept, and anybody can use up those
places by letting names show old versions of a site; its record must be among the last 256
of the site, without a gap; and who fetches the site later gets only the newest, so the
gateway there says 404.

**If "cancel" and "accept" are sent at the same moment,** the order on the ledger
decides. The other is invalid everywhere.

**The wrong recipient.** An offer to a key that nobody has runs out. An offer to the
key of an attacker is accepted at once. Only the person who compares the key prevents
that. The command line prints it whole, with fingerprint and words, and so does the
recipient's node for every offer. A request that the recipient signs and sends first would
be better, and is not designed.

**There is no undo.** The brief asks for that. A transfer to the wrong person is
corrected only if that person gives the name back.

## 7. Names below names

*Simulated*; no test with daemons has a name below another. Two kinds, one label below:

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
cannot be got rid of. The software lists both kinds before somebody accepts: `tur-networkd
names offers` and `names show`, at most a number of each and the count of all, and
`tur-names op show --state` for a saved state.

## 8. Recovery, and what it protects against

*Simulated*; no test with daemons recovers a name. An owner can choose **recovery keys**
and a delay, a week or more by default. The recovery keys start a recovery to a new owner,
who signs as well. Everybody can see it on the ledger. After the delay the recovery keys
finish it. Two settings decide who wins a dispute:

- **Who can cancel.** By default the owner alone. If the owner chose "cannot cancel", only
  the owner and the recovery keys together.
- **The guard.** By default none. With one, offering the name, taking other keys and
  changing the recovery wait for the time the owner chose, and the recovery keys can veto
  them meanwhile.

**Who can do what.** The table is that of the
[component's README](../../services/tur-names/README.md#who-can-do-what). "Watches" means:
sees the change on the ledger in time and answers it.

| Settings | Somebody has the owner key alone | Somebody has the recovery keys alone | Both |
|---|---|---|---|
| no recovery | **takes the name at once** | does not apply | does not apply |
| owner can cancel, no guard (default) | **takes the name at once**: removes the recovery and transfers | the owner wins if the owner watches: cancels, and takes other recovery keys with `set-recovery` even if they start again in every block | takes the name |
| owner cannot cancel, no guard | **takes the name at once**. If a recovery was started before, **the recovery keys win** and cannot be delayed | **take the name after the delay**; the owner cannot stop it | takes the name |
| owner can cancel, guard | nobody wins while the recovery keys watch: they veto, and the thief cancels every recovery. If they do not watch, the thief takes the name | the owner keeps the name if the owner watches and cancels every recovery; they can block transfers and new recovery keys for ever | takes the name |
| owner cannot cancel, guard | **the recovery keys win** if they watch: they veto and recover the name, and the thief cannot delay either | **take the name after the delay**; the owner cannot stop it | takes the name |

So the choice is whom to trust more. With "cannot cancel" the recovery keys are the real
owners. No rule can tell an owner from a thief who has the same key.

**What stays weak:**

- **Without a choice there is no protection.** A name has no recovery until its owner sets
  one, and the default settings of a recovery do not stop a thief. They help against a
  *lost* key only.
- The guard does not cover everything. A thief can still change the site, the
  administrators and the names below, and let the name expire.
- If the recovery keys are lost while a recovery is pending that the owner cannot cancel,
  the name can never be transferred again.
- **It rests on somebody watching, and nothing tells them.** The follower can answer which
  names of a key are being recovered, which guarded changes concern a key, and what can be
  renewed. The daemon offers none of the three as a command. `names show NAME` shows a
  pending recovery, one name at a time. No program watches, and no message, mail or window
  reaches a person.

**Several keys help as well,** without recovery: if one of three is stolen or lost and two
have to sign, the others change the keys with `rotate-owner`.

## 9. How it is carried and used

Built in `services/tur-networkd/` (`src/names.rs`, `src/names/`, `src/control_names.rs`,
`src/cli_names.rs`, `src/gateway.rs`). The labels say what was tested.

- **In the daemon** (*routers*). Off unless it is started with `--names-ledger`. Ledger
  traffic has a protocol name of its own, `tur/ledger/1`, on the daemon's endpoint, and a
  task of its own. A follower reaches a witness without being paired with it, and the list
  of trusted nodes is neither asked nor changed. A follower lets nobody connect. Witnesses
  know each other by the keys in the genesis document.
- **Finding witnesses.** Nothing looks for them. A person enters their addresses.
- **Being a witness** (*routers*) needs `--names-witness` and a key in the genesis
  document. It serves strangers, so there are limits: 64 guests, 64 KiB a message, and a
  number of messages and operations a minute. They were tested with one stranger who
  floods, not with 64. The first start is a decision of a person (section 3). What they do not prevent is in the
  [threat model](tur-network-threat-model.md), 4.2.
- **In the gateway** (*routers*, with an HTTP client and no browser).
  `http://<name>.localhost:<port>/` shows the site of the name. The name is looked up in
  the node's own verified copy, never at a witness. If enough witnesses have not
  confirmed that copy within the limit, the answer is 503 and not the old site. If the
  site is not on this computer, it is 404 with the identifier to fetch. Nothing is fetched
  because of a request. Four header lines tell the name, the site, the ownership epoch and
  the time of the last confirmation.
- **A name is one origin for the browser,** whoever owns it. After a transfer, cookies and
  storage of the old site are readable by the new one. That is **not solved**.
- **No key of an owner comes to the daemon** (*routers*: none was found outside its own
  directory). Operations are signed with `tur-names` on any computer and handed in. `names
  state export FILE` writes what the daemon has verified, for `tur-names op … --state FILE`,
  which then needs no epoch, version or identifier typed (*daemons*). It refuses if the
  witnesses have not confirmed it lately, unless told otherwise.
- **A person's own local names** stay. They need no ledger. They have no address in the
  gateway.
- **For P@x** (*designed*): explaining a record or a warning, reading only. It never signs.

## 10. The owner's brief, item by item

The words are those of the table of labels at the top, with the run and the commit for
each. "Routers" and "daemons" always mean one CI machine, with witnesses that are honest,
stopped or killed, and never lie. Where a test is named, it is in
`services/tur-networkd/tests/names.rs` for "daemons" and in `services/tur-names/` for
"simulated"; "routers" is the phase P10.

In short:

| Part | State |
|---|---|
| **A** Transfers | Built and tested, also between separate processes behind simulated routers. Cancelling, declining and running out: simulated only. Who a recipient is as a person: not done |
| **B** What moves | Ownership and the reference to the site: built and tested, also behind simulated routers. For everything else an agreed hash can be recorded, and nothing acts on it |
| **C** State transition | Built and tested, also behind simulated routers |
| **D** Sub-names | Built, tested only on simulated witnesses |
| **E** Marketplace | Designed only. Atomic settlement: not done, for a reason |
| **F** Recovery | Recovery keys, several keys, delay, guard and veto: built, tested only on simulated witnesses. Hardware keys, trusted identities, notices to a person: not done |
| **G** Security | Rule by rule below |
| **H** Demonstration | Shown between separate processes in separate network namespaces behind simulated routers, with a witness killed. One machine, one clock, one operator. Independent operation: not shown |

### A. Domain transfers

| Item | State | Test, where or why |
|---|---|---|
| 1 Recipient identification | routers | By the recipient's owner key. Several keys as recipient: simulated |
| 2 Recipient verification | routers, in part | The offer with both keys is listed on the recipient's node; fingerprint and words: daemons. A mistyped key is refused: `a_mistyped_key_is_no_key`, simulated. **That the key belongs to the right person is not verified by anything.** A signed receive request is not designed |
| 3 Transfer initiation | routers | Also `the_demonstration_of_the_brief` |
| 4 Explicit acceptance | routers | Also the same test; that nobody else can accept: `steps_2_and_3_bob_sees_the_offer_and_only_he_can_accept`, simulated |
| 5 Transfer configuration | simulated | `an_excluded_target_is_not_kept`; deadline: `an_offer_that_runs_out_of_time_changes_nothing`. The hash of an agreement is recorded and nothing more |
| 6 Cryptographic authorisation | routers | Ed25519, signed by the program `tur-names`. Two of three keys: `an_owner_with_three_keys_needs_two_of_them`, simulated |
| 7 "Blockchain recording" | routers | The name ledger: blocks, votes, finality. A chain of blocks kept by a fixed group, without a token |
| 8 Ownership verification | routers | Each follower replays and checks everything itself |
| 9 Permission revocation | daemons, in part | An operation of the old owner's and one of the old administrator's are refused. Behind routers the owner's only: Alice had no administrator there. That managers and recovery keys go too: `a_transfer_ends_every_appointment`, simulated |
| 10 Transfer history | routers | Three followers have the same six steps |
| Cancellation before it is final | simulated | `of_a_cancellation_and_an_acceptance_exactly_one_counts`, every offer in the 128 schedules, `an_offer_is_cancelled_by_one_side_and_declined_by_the_other` |
| Recipient and name clearly visible before confirmation | built; the text by tests of the command line | `a_transfer_shows_the_recipient_in_every_form`. **There is no graphical page,** and the program asks for no confirmation: `op show` and `names submit` are two commands |

### B. What moves with a name

| Component | State | Policy |
|---|---|---|
| Ownership of the name | routers | By transfer |
| Reference to the site | routers for "keep" without a pin and for a change afterwards; daemons for a pin that the owner sets; simulated for pinning, setting and clearing on acceptance | Keep, keep pinned, set, clear |
| Source files, application packages, backend services, storage arrangements | not done | Not on the ledger. They have their own keys and owners. The two people can put the **hash** of an agreement into the offer. Nothing carries it out |
| Sub-names | simulated | Delegated ones go along, independent ones do not |
| Administrative permissions | daemons for an administrator; simulated for the rest | Never move |
| Private databases and user data | by construction | See below |

**"Private information must never be transferred merely because the domain changes
owners."** What ensures it: a name points at the *identifier* of a site. The key of the
site, the files, whatever the publisher keeps privately and what others store for them are
not part of a record, and no operation can carry or name them. A transfer copies nothing
from the old owner's computer.

**What that does not cover:**

- **What a browser stored for the name.** Cookies and storage belong to
  `<name>.localhost`. After a transfer the new owner's site can read what the old one left
  in the same browser. Not solved, and no test.
- **A target that was kept without a pin.** The seller still publishes under the buyer's
  name. That is no leak from the seller. But what visitors type into that site is the
  seller's.
- What the seller put on the site was public before, and stays public.
- What was on the ledger, such as keys and earlier targets, is public for ever.

### C. State transition

| Item | State |
|---|---|
| Stable identifier; previous and new owner; time; transaction identifier; ownership version; previous permissions; new controller; configuration | All in the history entry of the acceptance. The history over all followers: routers. The fields of the acceptance: simulated, `step_9_everybody_reads_the_same_history` |
| The epoch rises; old signatures have no effect | routers: signatures from before are refused for the epoch, new ones of the old owner for the key. The follower refuses them itself. That witnesses do too: simulated |
| The public content stays unless somebody decides otherwise | routers: the old site is served under the name after the transfer |
| The recipient can inspect, keep, replace, remove | Inspect, keep, replace: routers. Remove: simulated. **With the warning of section 6 about the seller's key** |

### D. Sub-names

Built, tested only on simulated witnesses.

| Item | Test |
|---|---|
| Independent ownership; transfer of a sub-name by itself; it survives a transfer of the name above | `an_independent_name_outlives_the_owner_above_and_is_transferred_by_itself` |
| Transfer of the name above; delegated management | `a_delegated_name_goes_along_with_a_transfer_and_loses_its_manager` |
| No owner above can take an independent name back | `a_released_name_belongs_to_its_owner_for_good` |
| Rights of an administrator for sub-names | `an_administrator_for_names_below_can_do_that_and_nothing_else` |
| Recovery of a sub-name | An independent one is recovered like any other name; no test does it on a sub-name. For a delegated one the owner above names another manager |
| What a buyer gets and does not get | `a_name_is_listed_with_what_a_transfer_includes_and_what_not` |

### E. Marketplace and payments

**Designed only, and in part not possible as asked.**

| Item | State | Why |
|---|---|---|
| Listings, offers | designed | Signed statements outside the ledger. They must never be executable without a new signature of the owner |
| Direct sale | the transfer: routers; the sale: designed | An ordinary transfer, and a payment outside. One of the two goes first and trusts the other |
| Escrow | designed | A person or company both trust. "Smart-contract" escrow would need a contract language and an asset on the ledger |
| **Atomic settlement** | not done | "Atomic" means that name and payment change hands together or not at all. That needs **both on one ledger**, so a payment asset here, which is a token. Between two ledgers it is only possible with somebody trusted or with assumptions about time: a swap with a hash lock gives one side a free option, and turns a stalled ledger into a loss (evaluation, 7.4). Such a swap is an option on paper. It is not called atomic |
| Verification, history of a transfer | routers | As for every transfer. Prices and payments are not recorded |
| No forced payment, no token | by construction | There is no payment at all |

### F. Recovery

| Item | State |
|---|---|
| Recovery keys | simulated: `a_name_whose_key_is_lost_is_recovered_after_the_delay`, and recoveries in the 128 schedules |
| Several keys for one owner | simulated: `an_owner_with_three_keys_needs_two_of_them` |
| Time delay | simulated: the same as the first row, and `everybody_sees_a_recovery_and_the_owner_stops_it` |
| Guard and veto, against a stolen key | simulated: `recovery_keys_that_watch_stop_a_thief` and unit tests of each row of section 8. Off unless the owner chose it |
| Hardware keys | not done. A passkey signs a structure of its own and is bound to a DNS domain, so it needs another kind of key and signature. The byte for the scheme in an owner key leaves room |
| Trusted identities | not done. A recovery key is a key. A person can give it to somebody they trust; the ledger knows no people, and nothing links a key to one |
| Notifications | **not done as notices.** A recovery and a guarded change are on the ledger, and `names show NAME` prints them to whoever asks. The library can list them for a key; the daemon has no command for it. Nothing is pushed to anybody |
| Auditable | simulated: every step is in the history |
| No central intervention | By construction: no rule accepts a key of the witnesses or the project for a name. The witnesses together could change the rules by running other software; whoever replays the blocks would refuse them |

### G. Security

| Threat | State |
|---|---|
| Incorrect recipient | Nothing happens without acceptance: routers. Checksum: simulated. An attacker's key does accept |
| Unauthorised transfer | simulated: too few keys, an administrator, a stranger |
| Compromised key | simulated: stopped with several keys, or with a guard and recovery keys that watch. **With one key and no guard it is the end** (section 8) |
| Replay, reuse of signatures | After a transfer: routers. On another ledger, and twice: simulated, `an_operation_counts_once_and_on_one_ledger` |
| Conflicting requests | simulated: `a_name_is_offered_to_one_person_at_a_time`; two people for one name, and an acceptance against a cancellation, in the 128 schedules |
| Malicious administrators | simulated: named rights, an end date, nothing that cannot be undone |
| Attacks on sub-names | simulated: `while_a_name_is_offered_nothing_below_it_changes` |
| Atomic; never ambiguous | routers: every owner that a follower ever named was the final one at the height it named. Witnesses were not asked for the owner there; the simulated tests ask both, also with crashes and a dishonest witness |
| Not reversible | By construction: no operation undoes a transfer. Only the new owner can offer the name again, or lose it by the recovery the new owner chose |

### H. The demonstration

It ran in three forms: with **simulated** witnesses (`tests/demonstration.rs`, `mycompany.ai`
and `mycompany.tur.alt`), with **daemons** in one process (`tests/names.rs`, `mycompany.ai`,
with four witnesses and with one never started), and with **separate processes behind
simulated routers** (P10, `mycompany.ai`, one witness killed before the offer and back after
the acceptance).

| Step | Simulated | Daemons | Routers |
|---|---|---|---|
| 1 Alice owns the name | yes | yes: announced and revealed | yes |
| 2 Alice starts a transfer | yes | yes | yes, with w4 killed |
| 3 Bob receives and accepts | yes | yes: the recipient's node shows the offer | yes, with w4 down |
| 4 The ledger validates and records it | yes | yes | yes |
| 5 Bob is the owner | every witness and follower says so | the three followers say so | the three followers say so |
| 6 Old credentials are dead | yes | yes: Alice's and her administrator's | Alice's. She had no administrator |
| 7 The site stays available | the pointer only | the bytes, through the gateway | the bytes, through the gateway |
| 8 Bob publishes a new version | the pointer only | **a site of Bob's own**, under the same name. Not a next version of Alice's site: that key stays with Alice | the same |
| 9 Everybody reads the same history | yes | yes, three followers | yes, three followers |

Every simulated step also ran with a witness that says nothing, and with one that makes two
blocks and votes for everything, which the other three then can prove. It did not run with
one that withholds blocks or serves forgeries. In P10 both programs were used as a person
would use them, except that a script typed.

**"The transfer mechanism must work between independently operated TUR nodes without
requiring a centralized TUR administrator."** It is met only in this sense: seven separate
processes, each with a key, a state directory and a network of its own, agree over QUIC
through address translation, without any node that has special rights, and while one of four
witnesses is dead. **They all ran on one CI machine with one clock, started by one script.**
Nobody operated them independently. And one act is central: whoever writes the genesis
document chooses the witnesses. To show what the sentence asks for takes several operators
and a real network.

## 11. Open questions for the owner

What the code has answered since the questions were written: names expire, with free
renewal and a period of grace (was question 3). A guard against a stolen key exists, off
unless an owner chooses it (was question 6). Both are in the format, so a ledger without
them would be a decision too. The rest is open.

1. **Which suffix?** (a) Below `.alt`, such as `tur.alt`: never collides, looks less good,
   and browsers open it only through the gateway. (b) `tur`: a country's code, and not
   reserved for us. (c) `.ai` and the like for everybody, as in the brief. (d) Real names of
   the DNS, only for whoever proves again and again that they control them there.
   *Recommendation: (a), with (d) as a later addition. Never (c) on a real ledger.*

2. **What stops somebody from taking ten thousand names?** (a) Nothing, and say so. (b) A
   number of names a day that each witness lets in by its own rule, such as an invitation or
   a proof. (c) Proof of a DNS name. (d) A fee, question 3.
   *Recommendation: (b), written down as what it is: witnesses are then registrars.* No
   choice is free, open and proof against squatting. In the code: five announcements a day
   for each key, which stops nobody who makes more keys.

3. **Is there a fee for registering?** (a) No. (b) In ordinary money, taken by each witness
   outside the ledger for what it lets in. (c) On the ledger, which means a token.
   *Recommendation: (a) for every test, and (b) only if (b) of question 2 is not enough.
   Never (c).* A fee makes the witnesses sellers, with the duties of sellers.

4. **Who are the witnesses?** (a) Four computers of the owner: a test, and no more
   independent than one. (b) At least seven people or organisations in different places, at
   different hosting companies. (c) Not now.
   *Recommendation: (a) for the test, and no real ledger without (b).* With seven, three can
   stop it and two can fail.

5. **How does the set of witnesses change?** (a) Never: a new ledger each time, which is all
   the code can do. (b) By a vote of the witnesses, on the ledger. (c) By whoever wrote the
   first document.
   *Recommendation: (b), designed and simulated before a real ledger.* It makes old keys
   dangerous, which needs an answer first (evaluation, 4.5).

6. **Should the guard be suggested?** It is built and off. (a) Leave it so. (b) The program
   asks at the registration, with the table of section 8. (c) On by default.
   *Recommendation: (b).* (c) needs recovery keys that somebody has to hold and watch.

7. **Is a name kept in step with its site by default after a transfer?** Today it is, and the
   seller controls it. (a) Keep, with a warning, as now. (b) Pin by default. (c) Force a
   choice.
   *Recommendation: (c).* What pinning needs is printed now. It is one more question at
   the most important moment.

8. **The legal questions.** Eighteen are in the evaluation, 5.9: among others, who is liable,
   whether the keys of people may stay public for ever, and what a court can order. (a) Before
   any ledger that others can use. (b) Later.
   *Recommendation: (a).* Tests between the owner's own computers need nothing.

9. **Does it go on, and how far?** N7 held as far as one machine can show it, now also behind
   simulated routers. (a) Stop here, keep the code as an experiment, and use local names. (b)
   Continue as an experiment only: the change of witnesses in the simulation, then several
   computers of the owner. (c) Prepare a ledger for others.
   *Recommendation: (a) until questions 1, 2 and 4 have answers, then (b).* What CI can show
   cheaply has been shown. The technique works as far as it was tried. Whether anybody needs it is not
   shown, and the evaluation's evidence from other projects is against it.

10. **Who may run `witness-init`, and how is a lost witness replaced?** The command says "this
    node has never voted here", and nothing can check it. If it is false, that witness can
    vote twice, which one dishonest witness of four may do without harm and two may not. (a)
    Each operator decides. (b) Only when a ledger begins, on a day all operators agree on, and
    never after the first block. Whoever loses a disk later accepts the silence. (c) Do
    without the command: a new ledger waits two minutes.
    *Recommendation: (c) for a real ledger, since it costs two minutes once, and (b) for
    tests.* A witness that is gone **for good** cannot be replaced at all today. With four
    witnesses, one more lost disk then stops the ledger. So: at least six, better seven
    (question 4), and no real ledger before the set can change (question 5).

## 12. What is not known

- **Whether it works between computers.** No two have ever tried. The daemons shared a
  machine and a clock. Behind simulated routers it ran once.
- Whether the two added rules (A and G) keep the safety of the published protocol. Reasons
  are in the evaluation, 3.5. 128 schedules with trade and 300 older ones found no
  counter-example. That is no proof, and nobody from outside has looked. The same holds for
  the third rule, the silence of a witness that lost its disk: its reasons are in
  `src/witness.rs`, written by whoever wrote the code.
- How *daemons* behave with a witness that lies: none did. The proofs that they keep have
  been written by unit tests only.
- How administrators, names below names, the guard and expiry behave in the worst schedules:
  they are not in them.
- Whether a witness that is killed never votes twice. In the simulation it does not. The one
  that was really killed gave the others nothing to notice, which is not the same.
- How long anything takes with the usual epoch of two seconds.
- How it behaves with clocks that disagree, with more than four witnesses, with full
  queues, or after weeks.
- How large a ledger becomes. Every follower keeps and replays all of it, nothing is
  pruned, and a witness keeps it twice.
- Whether the commands of the next section work as they stand there.
- Whether anybody wants such names.

## 13. How to try it

> **From the code, not run by hand.** Nobody has typed this sequence. If a line does not
> work, the line is wrong. Everything is on one computer. It shows how the programs are used
> and nothing about independence.

**What did run, and where.** The router experiment (run 51265837835) used these commands, by
a script, as separate processes, with `--json`, as root with `--allow-root`, with addresses
in network namespaces in place of `--allow-loopback`, and with the suffix `ai`:

- `tur-names`: `genesis new`, `key new`, `op register-commit`, `op register`,
  `op transfer-start`, `op transfer-accept`, `op set-target`, `op set-admin`, always with
  `--genesis`, `--epoch` and `--record-version`, **not** `--state`;
- `tur-networkd`: `run` with the `--names-…` options and `--gateway`, `names witness-init`,
  `names status`, `show`, `resolve`, `history`, `offers`, `submit`, `wait`, `site create`,
  `site publish`, `site fetch`.

The tests with daemons (run 51255306781) ran `names state export`, `names submit`, `names
show`, `names witness-init`, `site status` and `site list` as a program, and the command line
of `tur-names` with `--state` and `--pin`, called from the test. **Run by neither:**
`genesis show`, `op show`, `transfer-cancel` and `transfer-decline` against a daemon, and the
sequence below as a whole.

Both programs exist as source only. Capital letters stand for values that an earlier
command printed.

**1. Six nodes:** four witnesses, and Alice's and Bob's.

```sh
for n in w1 w2 w3 w4 a b; do
  tur-network --state-dir /tmp/tur-$n identity init      # prints the node identifier
  tur-network --state-dir /tmp/tur-$n settings set enabled true
  tur-network --state-dir /tmp/tur-$n settings set listen true
  mkdir -m 700 /tmp/run-$n
done
```

**2. The genesis document.** It can never be changed. Everybody uses the same file.

```sh
tur-names genesis new --witness NODE1 --witness NODE2 --witness NODE3 --witness NODE4 \
    --suffix tur.alt --note "a test" --out genesis.json
tur-names genesis show genesis.json
```

Usual values: epochs of two seconds, an announcement at least 60 seconds old, a lifetime of
365 days and 30 days of grace, recovery after at least 168 hours. Options: `--epoch-ms`,
`--max-ops`, `--registrations-per-day`, `--min-recovery-hours`, `--min-commit-seconds`,
`--max-commit-hours`, `--lifetime-days`, `--grace-days`.

**3. Say that the four witnesses are new.** Once, before their first start, while no daemon
runs.

```sh
for n in w1 w2 w3 w4; do
  tur-networkd names witness-init --names-ledger genesis.json --state-dir /tmp/tur-$n
done
```

**It is a statement: "this node has never voted on this ledger."** Never run it for a witness
that ran before, whatever was lost. Without it everything works too, about two minutes
later: a new witness is silent for 66 epochs and until it has heard the three others (section
3).

**4. Start the witnesses.** The first is shown. The others are the same with their own
number, port and contacts.

```sh
tur-networkd run --state-dir /tmp/tur-w1 --control /tmp/run-w1/s --label W1 \
    --allow-loopback --bind 127.0.0.1:4431 \
    --names-ledger genesis.json --names-witness \
    --names-contact NODE2@127.0.0.1:4432 \
    --names-contact NODE3@127.0.0.1:4433 \
    --names-contact NODE4@127.0.0.1:4434 &
tur-networkd --control /tmp/run-w1/s names status       # "The witness here votes."
```

**5. Two followers, each with a gateway.** Alice's is shown. Bob's is the same with
`tur-b`, `run-b` and port 8089.

```sh
tur-networkd run --state-dir /tmp/tur-a --control /tmp/run-a/s --label A \
    --allow-loopback --bind 127.0.0.1:0 --gateway 127.0.0.1:8088 \
    --names-ledger genesis.json \
    --names-contact NODE1@127.0.0.1:4431 --names-contact NODE2@127.0.0.1:4432 \
    --names-contact NODE3@127.0.0.1:4433 --names-contact NODE4@127.0.0.1:4434 &
```

`--names-max-stale SECONDS` changes how old a confirmation may be before the gateway
answers 503. It is 600.

**6. Alice registers the name.** Both operations can be handed in at once. Her node keeps
the second to itself until the first is final and a minute old.

```sh
tur-networkd --control /tmp/run-a/s site create home      # prints the identifier, SITE
tur-networkd --control /tmp/run-a/s site publish ./pages --site home --wait
tur-names key new alice.json                              # prints Alice's owner key
tur-names op register-commit --name mycompany.tur.alt --key alice.json \
    --genesis genesis.json --salt-file salt.txt --out announce.json
tur-names op register --name mycompany.tur.alt --key alice.json \
    --genesis genesis.json --salt-file salt.txt --target SITE --out register.json
tur-networkd --control /tmp/run-a/s names submit announce.json
tur-networkd --control /tmp/run-a/s names submit register.json
tur-networkd --control /tmp/run-a/s names wait OPERATION --timeout 180
tur-networkd --control /tmp/run-a/s names show mycompany.tur.alt
```

`salt.txt` and `register.json` are secret until the name is registered. A browser on that
computer, if it knows names below `localhost`, then opens
**`http://mycompany.tur.alt.localhost:8088/`**.

**7. Alice offers it to Bob.** From here on the daemon writes what it has verified to a
file, and `tur-names` takes the epoch, the version and the identifiers from it. **Export
again before every operation:** each is made for one version of the record.

```sh
tur-names key new bob.json                                # Bob does this; prints BOBS-KEY
tur-networkd --control /tmp/run-a/s names state export state-a.json
tur-names op transfer-start --name mycompany.tur.alt --key alice.json \
    --state state-a.json --to BOBS-KEY --out offer.json
tur-names op show offer.json --state state-a.json         # read it before handing it in
tur-networkd --control /tmp/run-a/s names submit offer.json
```

The export is refused while the witnesses do not confirm what the node has. `--even-if-stale`
does it all the same.

**8. Bob reads and accepts it.** `names offers` shows the key in every form, what the name
shows, and the names below.

```sh
tur-networkd --control /tmp/run-b/s names offers BOBS-KEY
tur-networkd --control /tmp/run-b/s names state export state-b.json
tur-names op transfer-accept --name mycompany.tur.alt --key bob.json \
    --state state-b.json --out accept.json
tur-networkd --control /tmp/run-b/s names submit accept.json
tur-networkd --control /tmp/run-b/s names history mycompany.tur.alt
```

Without a further option the name keeps showing **Alice's site, which Alice can still
change**. `--target SITE` shows another one from the first moment, `--clear-target` none, and
`--pin NUMBER:RECORD` one version only. To refuse: `op transfer-decline`. To withdraw the
offer, Alice: `op transfer-cancel`. Both take the same options.

**9. Bob shows another site, here one version of it.** `site status` prints `pin:
NUMBER:RECORD`. Without `--pin` the name follows the site.

```sh
tur-networkd --control /tmp/run-b/s site create home      # prints BOBS-SITE
tur-networkd --control /tmp/run-b/s site publish ./pages-b --site home --wait
tur-networkd --control /tmp/run-b/s site status home
tur-networkd --control /tmp/run-b/s names state export state-b.json
tur-names op set-target --name mycompany.tur.alt --key bob.json --state state-b.json \
    --target BOBS-SITE --pin NUMBER:RECORD --out target.json
tur-networkd --control /tmp/run-b/s names submit target.json
```

Wait until that is recorded before the next version is published. Otherwise the old one may
be gone before the name asks for it.

A gateway serves only sites that are on its own computer. To see Bob's site on Alice's node,
the two have to be paired ("Two daemons by hand" in the
[daemon's README](../../services/tur-networkd/README.md)), Bob's node has to allow it with
`peer set NODE-OF-A --abilities connect,message,blob-fetch`, and Alice runs
`site fetch BOBS-SITE --wait`. The names themselves need no pairing.

**Without `--state`**, give `--genesis genesis.json --epoch EPOCH --record-version VERSION`,
and `--transfer OFFER` for an answer. `names show` and `names offers` print all three.
