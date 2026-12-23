<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# tur-network

The core of **TUR Network**, an optional part of TUR. Every participating
computer is a *node* with a key pair as its identity. Nodes that were paired by
their owners trust each other and nobody else.

This component is a library, `tur_network`, and a command-line program,
`tur-network`. The library does no input or output of its own besides reading
and writing its state files, site packages and stored
blobs: time, random bytes and everything that happens on the network are passed
in. `src/node.rs` is the place to begin.

**Proven by** `exp-network` run 51369887810 at commit 4f5d763: 302 tests passed, 70 of
them with whole nodes on a simulated network and 4 more on their budgets, Clippy clean.
That run is red for formatting only. Commit 17c7933 is that patch, and no run has it. The
daemon's green run 51368267157 compiled the core at 4f5d763. Before sealed sites: run
51228353618 at 7007a04, 214 tests.

**All of this ran on one machine, and its network is simulated.** Sealed sites (below) are an experiment,
for test data only: no cryptographer has read them.

## What is implemented

- The identity of a node (Ed25519), and signed statements.
- Pairing with a ticket: single use, ten minutes by default, void after three
  wrong attempts. The inviting node trusts nobody until its person has compared
  a six-digit code and confirmed.
- The trust list, the admission rules, a rate limit for strangers and budgets
  for trusted nodes.
- Revocation, passed on to the other nodes of the same person.
- Address records, passed on between the nodes of one person only.
- Messages that survive restarts and are delivered once to the application, as
  long as the receiver remembers them (below).
- Sites: a directory of files published under a key of its own. Every version
  is a signed record that names the hash of everything in it, so a site can be
  fetched from anybody and verified from its identifier (`s…`) alone.
- Copies on other nodes. The person asks for a number, and the node reports how
  many hosts have *answered* an audit within the last day, for example "3 asked,
  2 answered".
- Site packages: a site in a directory, to carry on any medium.
- Sealed sites: sites that their hosts keep and cannot read. **An experiment, for
  test data only** (below).
- The node that joins these, and offline commands for a person.

### Pairing

```text
joiner                                 inviter
  | -- request (proof, label) ---------> |  the invitation is spent
  | <- waiting (proof, label) ---------- |  both people see the six digits
  |                                      |  ... the inviter's person decides ...
  | <- accept (proof) ------------------ |  confirmed: the inviter trusts, then
  |                                      |  the joiner does
  | <- reject -------------------------- |  or rejected, or out of time
```

Whoever has the ticket can present it, so the ticket alone gives no trust. The
person at the inviting node compares the six digits and the name with what the
other person reads to them, and confirms or rejects.

- **If a thief is first**, the inviter sees a name or digits that do not fit and
  rejects. The ticket is spent all the same, and the rightful person needs a new
  one. A person who confirms without comparing lets the thief in.
- A second node with the same ticket is refused, also while the first one waits.
- It waits until the invitation expires and at most ten minutes. It does not
  survive a restart of the inviting node; the person starts again.
- `invite create --no-confirm` (`confirm: false`) trusts whoever has the ticket,
  at once. That is for set-ups that nobody attends.

### Revoking a node

A revocation is signed and given to every other node of the same person, at once
or when they are connected next. Each of them drops the revoked node. A
revocation signed by a node of anybody else is not acted on and is reported. Pairing
again ends a revocation, and an older one that arrives later does not undo it.

`trust revoke` on the command line signs it as well. It is sent when a node runs
with that state.

**A stolen computer.** If it was one of the person's own nodes, it is trusted
like any other until it is revoked, and no node can tell which of two has the
thief. It can revoke the others first. Then the nodes may have revoked each
other. What is certain is that every node that drops another one *of the same
person* says so prominently (`Notice::RevokedByOwnNode`). The person settles it at
a computer they have in their hands: revoke the stolen one there, and pair the
others again. To prevent it would take a key that ranks above the nodes, kept
somewhere else, and there is none yet.

### Budgets

A trusted node of another person may do this much. A node of the same person
gets ten times as much.

| Setting | Default | Above it |
|---|---|---|
| `peer_messages_per_minute` | 120 | not acknowledged, so they come again later, perhaps in another order |
| `peer_streams_per_protocol` | 4 | the stream is refused |
| `peer_blob_bytes_per_hour` | 4 GiB | the blob is said to be missing |
| `peer_site_questions_per_minute` | 1200 | the stream is closed |

The person is told once in each window. Pings, address records and revocations
are not counted, and connections and bytes on the wire are for the surrounding
program to limit. Windows are fixed, so a node can use two budgets within a short
time, at the end of one window and the beginning of the next.

### Protocols

| Name | Messages |
|---|---|
| `tur/pair/1` | request; then waiting, accept or reject. After waiting comes accept or reject |
| `tur/msg/1` | message; acknowledgement |
| `tur/ping/1` | ping; the same back |
| `tur/addr/1` | signed address record |
| `tur/blob/1` | want; have and the bytes, or missing |
| `tur/site/1` | latest, providers, announce, withdraw; record, unknown, providers |
| `tur/host/1` | offer, challenge; accept, refuse, stored, proof, missing |
| `tur/revoke/1` | signed revocation; acknowledgement, with whether it was applied |
| `tur/key/1` | have, want; grant or none. The read keys of sealed sites |

Nothing that speaks these has been released, so `waiting` was added to
`tur/pair/1` without a new number. A joiner that does not know it ends the
pairing and trusts nobody.

### A site by hand

```sh
tur-network site create --title "Our bees"   # prints the identifier
tur-network site name bees <identifier>      # a name for this computer only
tur-network site publish bees ./pages
tur-network site export bees ./package       # and on another computer:
tur-network site import ./package
tur-network site cat <identifier> index.html
```

`publish` takes **every** file in the directory, hidden ones too, and refuses
symbolic links. What is published is public to everyone who gets a copy.

### Copies on other nodes

Pairing allows connections and messages only. For a copy, two people each allow
one thing with `trust set <node> --abilities …`, which names everything the
other node may do:

- the publisher gives the host `blob-fetch`, because the host fetches the site;
- the host gives the publisher `blob-store`, and switches on
  `hosting_enabled`. `hosting_quota_bytes` and `hosting_quota_per_peer_bytes`
  limit what is stored.

`trust set <node> --domain home` notes what a node shares its fate with. Hosts
in one such place count as one.

Each host is **audited** once an hour. It is asked for the hash of a new random
number and a blob, for up to 8 different random blobs of the site, or all if
there are fewer, and it has to answer all of them. The first audit after it
stored a version includes the tree manifest. One audit makes a host read at most
4 MiB.

An audit **cannot** prove that two hosts keep separate copies: a host can fetch
the bytes from another holder when it is asked. It cannot prove that the copy
will still exist tomorrow, that a part it did not ask for is there, or where a
host is. A host that lost 1 % of a large site passes 92 % of the audits; in a
day of 24 audits it is found with a probability of about 85 %.

**Updates.** A host keeps the old version complete until the new one is, and its
limits hold at every moment. So what is *new* in an update has to fit next to the
old version; what both share is counted once. A host at 60 % takes an update that
changes a few files and refuses one that changes most of the site
(`TUR-NETWORK-HOST-006`). It keeps the old version then, and is asked again an
hour later. Lowering the limits deletes nothing that is complete.

### Deletion, honestly

`WithdrawSite` signs that versions of a site are withdrawn. An honest node that
hears of it

- gives those versions to nobody any more, at once, and does not announce them;
- deletes a copy that it only **hosted** for somebody;
- **keeps** a copy that its person fetched or imported. It is marked as withdrawn
  in `site list`, `site show` and `store status`, no later version takes its place
  by itself, and it goes when that person says `site unpin` (`UnpinSite`).

So neither a publisher nor a thief of the site key can delete what a reader has
by withdrawing it. What a thief of the key **can** do is publish a new version,
and a node that follows the site replaces the copy it fetched by that version, as
with any update. To keep a version for certain, export it.

Nobody can take public content back from a computer that has copied it. A node
that is not honest, or never connected again, keeps what it has.

### Sealed sites

**An experiment, for test data only.** The construction is the project's own, and
no cryptographer has read it yet. This is stage 1 of
[the design](../../docs/architecture/tur-network-private-data.md), which was
accepted in [ADR-0032](../../docs/adr/0032-tur-network-private-data.md).

The files of a sealed site are cut, padded and encrypted before they are stored, and
so are their names, the title and the list of them. A host fetches, counts, audits,
withdraws and packs the site from lists of ciphertext. It needs no key and is given
none.

**Shown** by run 51369887810, on a simulated network in one process: hosts keep and audit a
sealed site without a key, and what they were sent and stored has no path, title or hash of
plaintext in it; keys go only to who is entitled; the bytes are those of a second program
that was written from the design alone. **Not shown:** that the construction is sound, how
fast it is, and anything about real computers. The parsers are not fuzzed. The design,
section 13, lists each test with its limits, and section 16 what is left to do.

**A host still sees** the size of the site, roughly how many files there are and how
large, when and how much it changes, when a new epoch began, and who fetches it.

**Who gets a key.** Only the node that publishes a site gives its read key, over a
connection and to a node that asks: to nodes of the same person with the ability
`seal-keys`, which pairing never gives, and to the readers the person chose. A node
asks only with `sealed_keys` on, and stores a key only if it fits the signed record.
A key can also be printed and typed in.

**Taking a reader away begins a new epoch with the next version.** The reader keeps
everything it has fetched, and can read what did not change in later versions as well,
because an unchanged file keeps its keys. A re-seal ends that, and stores and sends
everything again. It takes nothing back that was read.

- A site is sealed from its first version or never.
- **Whoever loses every read key has lost the site**, though every byte of it may
  still be on somebody's disk. There is no recovery in stage 1 but a printed key.
- There is no key of a person, no key wrapped for a reader, and no lock for the files
  with the keys. `sealed-keys.json` is as safe as the disk it is on.

| Setting | Default | |
|---|---|---|
| `sealed_keys` | `false` | ask for read keys and keep them |
| `hosting_sealed` | `own-nodes` | for whom sealed sites are hosted: `nobody`, `own-nodes` or `everyone-allowed` |

The commands here show, print, export and import a sealed site. Creating, publishing
and sharing one takes a program around the node that asks it to. That is
[`tur-networkd`](../tur-networkd/README.md#sealed-sites). No test reads a sealed site with
`site cat` or `site show` of this program.

`site publish` here refuses a site that the list of sealed sites, a record of the site,
the file that the daemon writes beside its key (`sites/SITE.sealed.json`), or the key
itself calls sealed. The key file of a sealed site has `"sealed":true`, and `site key
export` and `site key import` carry it. The function that signs open versions refuses
such a key with `TUR-NETWORK-SEAL-006`, so no program here can publish the site open
with it. A key file from before 23 December 2026 does not say it.

A node does not give up a version it can read for one it cannot. While it has no key
for a newer version, it keeps the older one, says so once and asks for the key. It
does so also if a blob of the older one is missing or damaged, for its key is still
good. The newer one takes its place when it is here and opens. A package is held to the same
rule: `site import` refuses it with `TUR-NETWORK-SEAL-001` if the version here can be
read and there is no key for the one in the package. `--replace-readable` takes it
anyway, and the readable version is then given up.

| Code | Meaning |
|---|---|
| `TUR-NETWORK-SEAL-001` | There is no read key for the version |
| `TUR-NETWORK-SEAL-002` | A key does not fit the signed record, or was mistyped |
| `TUR-NETWORK-SEAL-003` | A chunk or a head does not open: the fault of the publisher |
| `TUR-NETWORK-SEAL-004` | A part of the site does not have the form it must have |
| `TUR-NETWORK-SEAL-005` | A chunk has a length that the padding cannot give |
| `TUR-NETWORK-SEAL-006` | Sealed and open versions are mixed, or an epoch went back |
| `TUR-NETWORK-SEAL-007` | A node asked for a key it is not entitled to. It is not told why |
| `TUR-NETWORK-SEAL-008` | A sealed site was offered, and is not hosted for that node |
| `TUR-NETWORK-SEAL-009` | The gateway does not serve sealed sites. Only the log of the daemon has it |
| `TUR-NETWORK-SEAL-010` | The file with the read keys cannot be used, or others can read it |

## What is not

- **No transport here.** No program of this component contacts another
  computer. The daemon in [`tur-networkd`](../tur-networkd) does, and acts on
  the setting `enabled`. The node itself is tested in memory with a simulated
  network (`tests/support/mod.rs`).
- No D-Bus interface.
- No command here for copies on other nodes, for fetching or for withdrawing a
  site: they need a running node. `tur-networkd` has them.
- No synchronisation or remote computing. The abilities `sync` and
  `compute-run` are reserved names.
- Reserved for later, without a field or a format now: serving a site to unknown
  nodes, erasure coding, files above 1 GiB, chunks cut by content, any global
  system of names, and sites that run a program. Version numbers in every format
  let them arrive.
- Signed grants have a format and are not exchanged.
- No key above the nodes of a person, which a stolen computer calls for.

Participation is switched off by default, and no relay or bootstrap server is
built in.

## Limits to know about

- **A stranger can spoil an invitation.** Whoever can reach this node while an
  invitation is open can send three wrong proofs, and the invitation is void.
  Nobody is paired wrongly by that; a new invitation is needed. The other
  choice, to allow more attempts, would let a stranger guess for longer, and a
  failure that is seen is better than a pairing that is wrong.
- **A message can come twice.** The receiver remembers the last 4096 messages of
  all senders together, and a message that is sent again after that is delivered
  again. So is one if the receiver crashes between the delivery and the writing
  of its inbox. Both have the identifier of the first (`src/message.rs`).
- If the connection breaks between the confirmation of a pairing and its last
  message, the inviter trusts the joiner and not the other way round. A new
  invitation repairs it.
- **A lost site key cannot be replaced**, and whoever copies it can publish in
  the site's name for ever. It is not in a site package;
  `site key export` copies it.
- A file has at most 1 GiB, a site at most 4096 files and 16 GiB. The last 256
  records of a site are kept.
- A download that is not finished is not remembered across a restart. What it
  has stored is used again only if it is asked for before the next clean-up.
- **One writer.** A command that changes the state holds a lock (`daemon.lock`)
  and fails with `TUR-NETWORK-NODE-013` while a daemon or another such command
  has it. Commands that only read do not take it, and may see one file from
  before a change and another from after it.

## State directory

`--state-dir`, or `$XDG_STATE_HOME/tur-network`, or
`$HOME/.local/state/tur-network`. The program creates it with mode 0700 and
every file in it with mode 0600.

| File | Content | Secret |
|---|---|---|
| `node-key.json` | The secret key. Never replaced; refused if group or others have any access | yes |
| `invitations.json` | Invitations, with the secrets of their tickets | yes |
| `trust.json` | Trusted and revoked nodes (`schemas/network-trust.schema.json`) | no |
| `settings.json` | The settings | no |
| `revocations.json` | Signed revocations that other nodes of this person have not heard of, and which were dealt with | no |
| `address-book.json` | Signed address records of trusted nodes | no |
| `outbox.json` | Messages that wait to be acknowledged, with their text | private |
| `inbox.json` | Identifiers of delivered messages | no |
| `sites.json` | Signed records of sites, and the names given to them | no |
| `sites/<site>.key` | The secret key of a site of this person. Never replaced | yes |
| `pins.json` | Which sites are kept, and why | no |
| `replication.json` | Copies asked for, and what is known of each host | no |
| `sealed-keys.json` | The read keys of sealed sites. Refused if group or others have any access | yes |
| `sealed-sites.json` | The sealed sites published here, their epochs and their readers | private |
| `daemon.lock` | Empty. Locked by whatever changes the state | no |
| `blobs/` | The content, each piece named by its hash | no |

Each file is written to a temporary file, synchronised and renamed. A file that
is not understood stops the program; it is never treated as empty.

## Tests

Nothing is compiled on a development machine
([ADR-0005](../../docs/adr/0005-languages-and-workspace.md)). The `rust`
workflow runs rustfmt, Clippy and every test for this component when a pull
request changes it:

- unit tests in each module;
- `tests/cli.rs`: the built program in a state directory of its own;
- `tests/simulated_network.rs`: whole nodes on a simulated network;
- `tests/simulated_budgets.rs`: trusted nodes that ask for too much;
- `tests/simulated_sites.rs`: publishing, fetching, copies and lying nodes on
  the same network;
- `tests/simulated_sealed.rs`: sealed sites there: hosts without a key, who is
  given one, and epochs;
- `tests/vectors/`: a reference of the sealing in Python, written from the design and
  not from the Rust code, and the bytes it gives. `src/seal.rs` and `src/sealed.rs`
  have to give the same;
- `tests/trust_schema.rs`: the trust list against its schema.
