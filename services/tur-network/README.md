<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# tur-network

The core of **TUR Network**, an optional part of TUR. Every participating
computer is a *node* with a key pair as its identity. Nodes that were paired by
their owners trust each other and nobody else.

This component is a library, `tur_network`, and a command-line program,
`tur-network`. The library does no input or output of its own besides reading
and writing its state files: time, random bytes and everything that happens on
the network are passed in. `src/node.rs` is the place to begin.

## What is implemented

- The identity of a node (Ed25519), and signed statements.
- Pairing with a ticket: single use, ten minutes by default, void after three
  wrong attempts, and a six-digit code for the two people to compare.
- The trust list, revocation, the admission rules and a rate limit for
  strangers.
- Address records, passed on between the nodes of one person only.
- Messages that survive restarts and are delivered once.
- The node that joins these, and offline commands for a person.

## What is not

- **No transport.** No program here contacts another computer. The node is
  tested in memory with a simulated network (`tests/support/mod.rs`), not
  between real computers.
- **No daemon** and no D-Bus interface. The setting `enabled` is stored, but
  there is nothing yet that acts on it.
- No storage, synchronisation or remote computing. The abilities `blob-fetch`,
  `blob-store`, `sync` and `compute-run` are reserved names.
- Signed grants and revocations have a format and are not exchanged.

Participation is switched off by default, and no relay or bootstrap server is
built in.

## Limits to know about

- **A stranger can spoil an invitation.** Whoever can reach this node while an
  invitation is open can send three wrong proofs, and the invitation is void.
  Nobody is paired wrongly by that; a new invitation is needed. The other
  choice, to allow more attempts, would let a stranger guess for longer, and a
  failure that is seen is better than a pairing that is wrong.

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
- `tests/trust_schema.rs`: the trust list against its schema.
