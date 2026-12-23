<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# tur-network

The core of **TUR Network**, an optional part of TUR. Every participating
computer is a *node* with a key pair as its identity. Nodes that were paired by
their owners trust each other and nobody else.

This component is a library, `tur_network`, and a command-line program,
`tur-network`. The library does no input or output of its own besides reading
and writing its state files, site packages and stored blobs: time, random bytes and everything that happens on
the network are passed in. `src/node.rs` is the place to begin.

## What is implemented

- The identity of a node (Ed25519), and signed statements.
- Pairing with a ticket: single use, ten minutes by default, void after three
  wrong attempts, and a six-digit code for the two people to compare.
- The trust list, revocation, the admission rules and a rate limit for
  strangers.
- Address records, passed on between the nodes of one person only.
- Messages that survive restarts and are delivered once.
- Sites: a directory of files published under a key of its own. Every version
  is a signed record that names the hash of everything in it, so a site can be
  fetched from anybody and verified from its identifier (`s…`) alone.
- Copies on other nodes. The person asks for a number, and the node reports how
  many hosts have *proved* within the last day that they can read a randomly
  chosen part, for example "3 asked, 2 verified".
- Site packages: a site in a directory, to carry on any medium.
- The node that joins these, and offline commands for a person.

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

`trust set <node> --domain home` notes what a node shares its fate with. Copies
in one such place count as one.

## What is not

- **No transport.** No program here contacts another computer. The node is
  tested in memory with a simulated network (`tests/support/mod.rs`), not
  between real computers.
- **No daemon** and no D-Bus interface. The setting `enabled` is stored, but
  there is nothing yet that acts on it.
- No command for copies on other nodes, for fetching or for withdrawing a site:
  they need a running node. The library has them (`node::Command`).
- No synchronisation or remote computing. The abilities `sync` and
  `compute-run` are reserved names.
- Reserved for later, without a field or a format now: encrypted content,
  serving a site to unknown nodes, erasure coding, files above 1 GiB, chunks cut
  by content, any global system of names, and sites that run a program. Version
  numbers in every format let them arrive.
- Signed grants and revocations have a format and are not exchanged.

Participation is switched off by default, and no relay or bootstrap server is
built in.

## Limits to know about

- **A stranger can spoil an invitation.** Whoever can reach this node while an
  invitation is open can send three wrong proofs, and the invitation is void.
  Nobody is paired wrongly by that; a new invitation is needed. The other
  choice, to allow more attempts, would let a stranger guess for longer, and a
  failure that is seen is better than a pairing that is wrong.
- **Deleting is local.** A withdrawal asks every node to give up its copy, and
  an honest one does. Nobody can take public content back from a computer that
  has copied it.
- **A passed check is no promise.** It shows that a host could read one part at
  that moment. It does not show that two hosts are two computers, nor where
  they are (`src/exchange.rs`).
- **A lost site key cannot be replaced**, and whoever copies it can publish in
  the site's name for ever. It is not in a site package;
  `site key export` copies it.
- A file has at most 1 GiB, a site at most 4096 files and 16 GiB. The last 256
  records of a site are kept.
- While a host changes to a new version it holds both, and its quota needs room
  for both.
- A download that is not finished is not remembered across a restart. What it
  has stored is used again only if it is asked for before the next clean-up.
- The program does not lock its files. Once there is a daemon, the two must not
  write at the same time.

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
| `address-book.json` | Signed address records of trusted nodes | no |
| `outbox.json` | Messages that wait to be acknowledged, with their text | private |
| `inbox.json` | Identifiers of delivered messages | no |
| `sites.json` | Signed records of sites, and the names given to them | no |
| `sites/<site>.key` | The secret key of a site of this person. Never replaced | yes |
| `pins.json` | Which sites are kept, and why | no |
| `replication.json` | Copies asked for, and what is known of each host | no |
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
- `tests/simulated_sites.rs`: publishing, fetching, copies and lying nodes on
  the same network;
- `tests/trust_schema.rs`: the trust list against its schema.
