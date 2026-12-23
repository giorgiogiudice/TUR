<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# tur-names

The core of the **TUR Naming System**: a small replicated ledger that says who
owns which name, and the rules for names. A name such as `mycompany.tur.alt`
points to a TUR site, and it can be sold, given away, delegated and recovered
without asking anybody who runs the system.

This component is a library, `tur_names`, and a command-line program,
`tur-names`. Neither contacts another computer. The library has no sockets, no
threads and no clock: time and messages are passed in, and what to do comes
out. `src/state.rs` (the rules for names) and `src/witness.rs` (the agreement)
are the places to begin. The daemon [`tur-networkd`](../tur-networkd) carries
the ledger over QUIC, so far on single machines only.

Status: an experiment, not in the image. No ledger exists outside the tests.
**Proven by** `exp-network` run 51253287492 at commit fef50d1: Clippy clean, lockfile
as committed, 233 tests passed: 174 unit, 11 of the command line, 16 of the agreement,
15 of the demonstration, 17 of names. The run is red for formatting only; commit
545dcf1 is that patch, and the tests have not run again on it. All witnesses there are
simulated, in one process. The last run that is green as committed is 51245346235 at
12aedd4, with 222 tests, before a witness with a new store was silent. Whole daemons
carry the ledger in runs 51255306781 (in one process, on loopback) and 51265837835
(separate processes behind simulated routers, with this program signing); see
[the daemon's README](../tur-networkd/README.md#names).
The three runs before those were red: 51238729662 (bd8b2b5) and 51242381003 (35a3fe6)
for one test each that expected or prepared the wrong thing, 51244674312 (8c07e40)
for one line that Clippy refused in a test. Nothing has run between two
computers, and nobody from outside has read the code.

> **Names that look like names of the internet.** Suffixes such as `.ai` and
> `.com` belong to the internet. If a ledger here offers `.ai`, then
> `mycompany.ai` can belong to one person here and to another on the internet.
> People would be misled, and the ledger has no way to settle the dispute.
> The tests use `mycompany.ai` for one reason only: the owner's brief names it.
> **No real ledger should list such a suffix as open.** `.alt` is reserved for
> names outside the DNS (RFC 9476), so a suffix that ends with `.alt`, such as
> `tur.alt`, never collides. `tur-names genesis new` warns about every other
> one, and the demonstration also runs with `mycompany.tur.alt`.

## What it is, and what it is not

- A fixed group of computers, the **witnesses**, puts signed **operations**
  into one order. Everybody else is a **follower**: it fetches the ledger,
  checks every signature, every vote and every operation, and believes no
  witness's word.
- There is no token, no fee and no mining.
- It is not "run by nobody". Whoever writes the genesis document chooses the
  witnesses, and they never change.
- A name is not a site. The name's owner and the site's publisher have
  different keys, and transferring a name moves no content.

## What is implemented

- The ledger: blocks, votes, finality, evidence of witnesses that sign two
  things, and a stop with proof if two final histories exist.
- Witness and follower, both without transport, and what they have to store.
- Names: registration in two steps, targets with an optional fixed version,
  administrators, transfer in two steps, new keys for the same owner, names
  below names, owners with several keys, a lifetime with free renewal, and
  recovery after a delay, with a guard and a veto for the recovery keys.
- Offline commands: keys, genesis documents, signing and co-signing operations,
  and reading a saved state.

## What is designed and not implemented

- **A marketplace**: listings, offers, escrow, and a name against payment in
  one step.
- **Changing the witnesses**, proofs for followers that do not replay
  everything, hardware keys, a policy against hoarding names, and claiming a
  DNS name by proving control of it.

## The agreement between witnesses

The protocol is Streamlet (Chan and Shi, 2020), as published. With *n*
witnesses the quorum is `q = ceil(2n/3)`, and fewer than a third may be
dishonest: with four, three have to agree and one may lie.

Time is cut into epochs. Each epoch has one leader, computed from the ledger's
identifier and the number of the epoch.

1. **Propose.** When its epoch begins, the leader makes one block after the end
   of a longest notarized chain it knows. It makes none if it has no valid
   operation and no operation in that chain still waits to become final. So a
   ledger where nothing happens does not grow.
2. **Vote.** A witness votes for the first block it sees from the leader of the
   current epoch, if everything in the block is valid and the block continues
   one of the longest notarized chains the witness knows. It votes at most once
   in an epoch, and stores that before the vote leaves.
3. **Notarized.** A block with votes of `q` witnesses is notarized. The leader's
   proposal is its vote.
4. **Final.** When three blocks in a row are notarized and their epochs follow
   each other without a gap (`e`, `e + 1`, `e + 2`), everything up to the
   **second** of them is final, for ever.

A witness that begins with an **empty store** cannot know whether it voted
before. Whoever starts it says so (`Store::New`), and it stays silent for 66
epochs and until it has heard from a quorum of others how far they are. So a new
ledger needs that long to begin (about two minutes with the usual epoch of two
seconds), and with up to five witnesses all of them have to be heard once.
`src/witness.rs` has the reasons and what this does not cover.

Witnesses pass on every block, vote and operation once, so nobody can tell half
of them something in private for long. An operation waits at a witness until it
is in a *final* block, or can never be valid after the last final block.

**Time** on the ledger is the epoch of a block times the length of an epoch.
Every deadline is judged by the time of the block that contains the operation,
and by nothing else.

**Speed.** With timely messages, an operation that reaches the witnesses in
epoch `e` is final at each of them before epoch `e + 4` begins, and two more
blocks follow it.

### What a follower knows

- Finality is proved by votes. That there is nothing **newer** cannot be proved
  that way: a finality certificate says "final", not "latest". A follower that
  hears only old things is behind.
- So witnesses sign statements about how far they are. The follower tells the
  last time for which a quorum confirmed what it has (`verified_as_of`), and
  every answer carries that time. Somebody who is cut off sees it stand still.
- A block from the future is reported and not used until its time comes.

## Names

Lower-case ASCII letters, digits and `-`; labels of 1 to 63 characters that do
not begin or end with `-`; at least two labels, at most 253 characters. Labels
with `--` in the third and fourth place are refused, because that is how the
DNS writes other scripts and such a name would be shown as something else.
There is no Unicode in this version, for the same reason: letters that look
alike.

## Operations

Every operation is for one ledger, one name, one **ownership epoch** and one
**version** of the record, and until a certain time. Every change raises the
version; every new owner or new set of keys raises the epoch. So an operation
counts once, and nothing signed before a transfer counts after it. The operations
marked with * state no version, so nobody can delay them by changing something
else: see "What nobody can delay".

| Operation | Who signs | What it does |
|---|---|---|
| `register-commit` | anybody | announces a registration without the name |
| `register` | the new owner | registers the name that was announced |
| `renew` | owner | keeps the name for one lifetime more, for nothing |
| `set-target` | owner, administrator with `target`, manager | says which site the name shows |
| `set-admin` | owner | appoints an administrator |
| `remove-admin` * | owner | ends an appointment |
| `set-recovery` | owner | chooses the recovery keys and their delay; without a guard it also ends a recovery that the owner can cancel |
| `rotate-owner` | owner **and** the new keys | takes other keys; administrators, managers and recovery stay |
| `transfer-start` | owner | offers the name to somebody |
| `transfer-accept` * | recipient | takes it, and decides about the target |
| `transfer-cancel` * | owner | withdraws the offer |
| `transfer-decline` * | recipient | declines it |
| `recovery-start` * | recovery keys **and** the new owner | begins to recover the name |
| `recovery-finish` * | recovery keys | gives it to the new owner after the delay |
| `recovery-cancel` * | owner; **and** the recovery keys if the owner chose that | stops a recovery |
| `guard-finish` * | owner | lets a change that waited take effect |
| `guard-veto` * | recovery keys, or owner | stops a change that waits |
| `subname-create` | owner; administrator with `subnames` for a delegated name | creates a name one label below |
| `subname-remove` | owner | removes a delegated name |
| `subname-release` | owner | makes a delegated name independent, for good |

An owner is one to eight keys and the number of them that have to sign. Whoever
becomes the owner of a name that exists signs for it, so a mistyped key cannot
swallow a name. `op show --state` lists who has signed and who still has to. The
one exception is `subname-create` for an independent name: check that key well.

**Registering** takes two steps, because every witness sees an operation before
it is final and could take the name first. `register-commit` records a hash of
the ledger, name, owner and a random salt. `register` shows them, and counts
only if that hash has been on the ledger for the shortest time of the genesis
document (one minute by default) and not longer than the longest (one day).
Whoever sees the name then has no hash that is old enough. **Whoever shows
`register` earlier gives the name away**: a witness that reads it can announce
the same name and be first, and the ledger cannot tell. So a follower that is
given both keeps `register` to itself until the announcement is final and old
enough. It does not store it: `Follower::held` lists what is held, and the
surrounding program writes that down and submits it again after a restart. Other
clients have to do the same. An announcement may be valid for at
most the longest time and one hour after its block; the ledger remembers it
until then and takes it once, so nobody can use up the daily limit of somebody
else by sending it again. The shortest time should be many epochs.

**A name has a lifetime**, one year by default. In its last third, and in the
grace period after it (30 days by default), the owner can renew it. In the grace
period it shows nothing, and nothing but a renewal and a recovery is possible.
After that anybody can announce and register it. Its counters and its history go
on, so no old signature counts, and administrators, recovery and delegated names
of the old owner are gone. An independent name below another has a lifetime of
its own, whatever happens to the name above. Followers judge this by their own
clock, because a ledger where nothing happens has no new blocks;
`Follower::renewable_by` tells what has to be renewed. Nothing renews by itself.

**A transfer** takes two steps as well. Until the recipient accepts, the owner
is the owner. While the offer is open, nobody can change the name or a delegated
name below it: only the answer, the cancellation, a recovery and the dismissal of
an administrator are taken. The end of an offer, also by time alone, raises the version, so what was refused meanwhile
does not become valid afterwards: sign it again. With
the acceptance the administrators, the recovery and the managers below are
gone. The answers are bound to the offer and the epoch and not to the version,
so nobody can make a signed acceptance void by changing something else.

> **The target after a transfer.** By default the name goes on showing the same
> site. If the target has no fixed version, **the previous owner decides what
> visitors see**, for as long as that person has the key of the site. Accept
> with `--pin` to fix the version, with `--target` to show your own site, or
> with `--clear-target` to show none.

**Names below** a name are of two kinds. A *delegated* name is part of the name
above: it follows it on a transfer and can be removed, and a manager may change
its target. An *independent* name has an owner of its own, and the owner above
can never change or remove it. **A transfer does not include it.** Whoever is
offered a name should look first: `state show --name`, `op show --state` for the
acceptance and `Follower::below` list both kinds. A name that was removed and is
created again goes on with its counters, so nothing old becomes valid again.

**Recovery** gives the name to a new owner. The recovery keys start it,
everybody sees it, and after the delay they finish it. The owner chooses two
settings with `set-recovery`:

- `owner_can_cancel` (default: yes). If not, a recovery is cancelled only by the
  owner and the recovery keys together.
- `guard_ms` (default: 0). With a guard, `transfer-start`, `rotate-owner` and
  `set-recovery` wait that long. Meanwhile the recovery keys can veto them. The
  owner lets them take effect with `guard-finish`.

### Who can do what

"Watches" means: sees the change on the ledger in time and answers it.

| Settings | Somebody has the owner key alone | Somebody has the recovery keys alone | Both |
|---|---|---|---|
| no recovery | **takes the name at once** | does not apply | does not apply |
| owner can cancel, no guard (default) | **takes the name at once**: removes the recovery and transfers | the owner wins if the owner watches: cancels, and takes other recovery keys with `set-recovery` even if they start again in every block | takes the name |
| owner cannot cancel, no guard | **takes the name at once**. If a recovery was started before, **the recovery keys win** and cannot be delayed | **take the name after the delay**; the owner cannot stop it | takes the name |
| owner can cancel, guard | nobody wins while the recovery keys watch: they veto, and the thief cancels every recovery. If they do not watch, the thief takes the name | the owner keeps the name if the owner watches and cancels every recovery; they can block transfers and new recovery keys for ever | takes the name |
| owner cannot cancel, guard | **the recovery keys win** if they watch: they veto and recover the name, and the thief cannot delay either | **take the name after the delay**; the owner cannot stop it | takes the name |

So the choice is whom to trust more. With "cannot cancel" the recovery keys are
the real owners. Give them to several people, with a number that no single group
of friends reaches. The guard does not cover everything: a thief can still change
the target and the administrators, create and release names below, and let the
name expire. If the recovery keys are lost while a recovery is pending that the
owner cannot cancel, the name can never be transferred again.

### What nobody can delay

Whoever may change anything can raise the version in every block, and what
others signed for the old version is void. So what somebody has to be able to do
against a thief or a hostile helper states version 0. It is bound to the epoch
and to the operation it is about:

| Operation | It is about |
|---|---|
| `transfer-accept`, `transfer-decline`, `transfer-cancel` | the offer |
| `recovery-finish`, `recovery-cancel` | the `recovery-start` |
| `guard-finish`, `guard-veto` | the change that waits |
| `remove-admin` | the `set-admin` that made the appointment |
| `recovery-start` | nothing earlier |

**Why none of them counts twice.** What an operation is about is over when
it is applied, and it never comes back: a new offer, recovery, change or
appointment has an identifier of its own. For `recovery-start` the ledger
remembers the identifier from its block until its last valid moment, and refuses
it until then, also after the recovery was cancelled. That moment is at most
seven days after the block, so the list stays short. We did not raise the epoch
when a recovery is cancelled, because that would void what others signed, such as
an acceptance. We did not add a counter for recoveries to the record either: a
start that was signed for one count would be void after any other start, and the
recovery keys could not prepare two.

**What follows from that.** A `recovery-start` that was signed and never sent
stays usable until its last valid moment, also after another recovery was
cancelled. An owner who does not trust the recovery keys any more takes others
with `set-recovery`. Everything else of the owner still states the version: an
administrator can delay it until the owner has dismissed that administrator.

A follower tells who has to watch: `recoveries_of` for owners and `guarded_by`
for recovery keys and owners. Nothing sends a message by itself.

## Rules for other implementations

- Two programs that judge one signature differently split the ledger. Every
  implementation has to accept exactly the signatures that `ring`'s Ed25519
  verification accepts, one at a time. **Never verify in batches**: batch
  verification accepts signatures that single verification refuses.
- Identifiers of operations, transfers and blocks are hashes of what is signed,
  never of the signatures. Do not recognise anything by its signature.
- What is signed is a text. Keep and pass on exactly that text, and never write
  the JSON again.
- The encodings are defined in `src/ids.rs`, `src/op.rs`, `src/block.rs`,
  `src/record.rs` and `src/state.rs`.

## Limits, plainly

- **The author of the genesis document chooses the witnesses.** Nobody can join
  later. How to have open membership without a token, without one person posing
  as many, is not solved here.
- **Stopping it.** If as many witnesses are down that fewer than a quorum are
  left (two of four), or clocks differ by about an epoch, nothing new becomes
  final. Nothing wrong becomes final either.
- **Censorship.** More than **one third** of the witnesses, two of four, are
  enough to keep out the operations of one person for as long as they like, by
  not voting for blocks that contain them. That leaves no evidence.
- **Betrayal.** A third or more that sign two histories can make both final.
  A computer that sees both stops, with the proof. One that sees only one of
  them does not notice.
- **Old keys.** Witness keys cannot be changed. If enough of them are stolen
  one day, somebody can write another history from the beginning, and a new
  follower cannot tell which is the true one. Get the genesis document and a
  recent final block from somebody you trust.
- **No price.** The daily limit for a key stops nobody who makes more keys. A
  person can register thousands of names, and fill the queues of the witnesses.
- **Names that begin anew.** Links and bookmarks to a name that expired lead to
  whoever registers it next. Look at the epoch and the history of a name that you
  have trusted before.
- **Growth.** The history is never cut, and every follower keeps and replays
  all of it.
- **Everything is public**, for ever: names, keys, targets and who got a name
  from whom.
- **Fingerprints are short.** The eight characters and the four words help to
  notice a mistake. Somebody with patience can make a key that has the same
  ones. The whole key decides.

## Commands

```text
tur-names key new alice.json
tur-names genesis new --witness NODE ... --suffix tur.alt --out genesis.json
tur-names op register-commit --name mycompany.tur.alt --key alice.json \
    --genesis genesis.json --salt-file salt.txt --out announce.json
tur-names op register --name mycompany.tur.alt --key alice.json \
    --genesis genesis.json --salt-file salt.txt --target SITE --out register.json
tur-names op transfer-start --name mycompany.tur.alt --key alice.json \
    --state state.json --to BOBS-KEY --out offer.json
tur-names op show offer.json
tur-names op sign offer.json --key second-key.json
tur-names state show state.json --name mycompany.tur.alt
```

`op show` prints every key that gains something in full, with its fingerprint
and four words to read aloud. Compare them before you sign or send. A saved
state holds no votes, so use only one that your own follower wrote.

`tur-networkd names state export FILE` writes a saved state. Without one, give
`--genesis genesis.json --epoch N --record-version N` in place of `--state`, and
`--transfer ID` for an answer to an offer. `tur-networkd names show` and `names
offers` print those values, and the names below that a transfer does not include.
What `--pin NUMBER:RECORD` needs is printed by `tur-networkd site status`, `site list`
and `names show`.

## How it is carried

`tur-networkd run --names-ledger genesis.json` follows a ledger, and with
`--names-witness` the node is a witness of it. The ledger has a protocol name
(ALPN) of its own, `tur/ledger/1`, on the daemon's endpoint. So a follower
reaches a witness without being paired with it, and the list of trusted nodes is
not touched. Witnesses know each other by the keys in the genesis document. To be
a witness is a choice and off by default. It is the first role in TUR Network that
serves strangers, so it has limits for guests. The
[daemon's README](../tur-networkd/README.md#names) has them, and what they do not
prevent.

## Tests

- Unit tests beside each module: every rule and every refusal with its code.
- `tests/demonstration.rs`: the demonstration of the owner's brief, step by
  step, with both names, and its variants. Every step also runs with a witness
  that says nothing, and with one that makes two blocks and votes for everything.
- `tests/names.rs`: names below names, several keys, recovery, the guard, and
  front-running: a client that shows a name too early loses it, a follower does
  not. Lifetimes are tested beside the rules, because the simulation is short.
- `tests/consensus.rs`: 128 schedules with late and lost messages, partitions,
  crashes and one dishonest witness, in which six people register, change, trade
  and recover three names. At the end the final blocks are executed again, by the
  same rules and without the chain of any node: no
  two nodes contradict each other, no name has two owners in one epoch, exactly one
  thing ended each offer, and the follower said nothing else. 48 schedules
  with crashes at the moment of a vote, and 24 with a disk that is lost then. And
  the bounds for speed and silence in a calm network.
- `tests/cli.rs`: the program itself.

The simulation in `tests/support` replaces the network. It shows how the rules
behave and not how a real network does. The people in the schedules do not use
administrators, names below names, the guard, renewals or fixed versions, and they all
use one follower. The tests with whole daemons are in
[`tur-networkd/tests/names.rs`](../tur-networkd/tests/names.rs).
