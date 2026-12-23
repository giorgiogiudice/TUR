<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network

**Status, 23 December 2026:** the core is written and tested on a simulated
network in CI. Nothing else is. There is no transport, no daemon, nothing in
the image, and nothing has run between two real computers. Decision:
[ADR-0030](../adr/0030-tur-network.md) (Proposed). Every statement below is
labelled as one of: **implemented** (code is committed and a CI run is
named), **being written** (not committed when this was written),
**designed** (decided, no code), **not planned**, or an **open question**.

- Code: `services/tur-network/` on branch `feat/tur-network`. This document
  describes commit `57fd819`. File names below are relative to that
  directory.
- Proof: workflow `exp-network`, run 51214114849 (section 10).
- What the project had before: [assessment](../reports/tur-network-assessment.md).
- Why each technology: [technology evaluation](../reports/tur-network-technology-evaluation.md).
- What can go wrong: [threat model](tur-network-threat-model.md).
- What comes next: [roadmap](tur-network-roadmap.md).
- The hypothesis and its kill criterion: [frontier.md](../frontier.md).

Words: a computer that takes part is a **node**. Another node is a **peer**.
A person's other computers are their **own nodes**. The word "device" is not
used: in TUR it means hardware inside one computer.

---

## 1. What this is, and what it is not

### 1.1 The direction

The owner's brief asks TUR to grow from an operating system into three
pillars: TUR OS on each computer, TUR Network between computers, and TUR
Compute on top. The direction is that computers owned by people can find
each other, talk directly, keep each other's data, publish sites and share
work, without a company in the middle, so that central infrastructure
becomes optional for more and more uses.

That is a direction. It is not what this document describes as existing.
The brief's own rule applies: "Never confuse a visionary objective with an
implemented capability."

No technique here is new. The goal worth stating, once it works on real
machines, is an open, tokenless, account-free layer for "my nodes and my
people", integrated in a general-purpose Linux desktop, with a platform
interface that works across the internet; as far as the evaluation found,
that has not shipped, and here it is a goal, not a result.

### 1.2 Three stages

| Stage | Who is connected | What decides admission | State |
|---|---|---|---|
| 1. Own nodes | The computers of one person | Pairing by that person, role `own-node` | Core implemented on a simulated network; transport being written |
| 2. Trusted peers | Family, friends, a community, a company | Pairing by the two people, role `peer` | The same code path as stage 1; nothing extra built |
| 3. Public participation | Strangers: open discovery, serving people one has never met | A later decision record | Not planned in ADR-0030 |

Stages 1 and 2 are closed groups on purpose. Closed membership is what makes
Sybil and eclipse attacks, abuse and most legal exposure go away in
practice (technology evaluation, section 9). It is also the only form of
this idea that ordinary people have taken up without a company in the
middle: file synchronisation between paired computers, and phone-to-desktop
pairing. The price is stated plainly: **"global network" is the direction,
not what stages 1 and 2 deliver.**

### 1.3 What it is not

- Not required. A TUR computer is complete without it. Boot, install,
  update and recovery never depend on it.
- Not on by default. Nothing listens, announces itself or contacts another
  machine until the person switches participation on.
- Not tied to a server of the project. No relay, bootstrap, DNS or
  discovery server is built in. Every server a node talks to is in its own
  settings, put there by its person.
- Not a blockchain, a token or a currency.
- Not an anonymity system. A peer sees a node's addresses, and a relay sees
  who talks to whom.
- Not a replacement for the web. Browsers, HTTP and ordinary hosting stay.

### 1.4 Status, to the day

| Area | State | Evidence or reason |
|---|---|---|
| Node identity (Ed25519), key file | **Implemented**, simulated network | `src/identity.rs`; run 51214114849 |
| Signed statements (the envelope) | **Implemented** | `src/envelope.rs`; same run |
| Address records, the address book | **Implemented** | `src/record.rs` |
| Grants and signed revocations | Format **implemented**; **not used** by the node | `src/record.rs` |
| Trust list, roles, revocation | **Implemented** | `src/trust.rs`, `schemas/network-trust.schema.json` |
| Pairing by ticket | **Implemented** | `src/pairing.rs` |
| Frames, protocol names, opening a stream | **Implemented** | `src/wire.rs` |
| Admission and the rate limit for strangers | **Implemented** | `src/admission.rs` |
| Messages delivered once | **Implemented** | `src/message.rs` |
| Reconnection with backoff | **Implemented** | `src/backoff.rs`, `src/node.rs` |
| Settings, all off by default | **Implemented**; nothing acts on `listen`, `lan_discovery`, `relays` yet | `src/settings.rs` |
| Offline command line | **Implemented** | `src/cli.rs`, `tests/cli.rs` |
| Content addressing, sites, hosting, audits in the core | **Being written** | Not committed at `57fd819` |
| The daemon `tur-networkd` with a real transport | **Being written** | Not committed at `57fd819` |
| The control socket | **Designed**; being written with the daemon | |
| A test with network namespaces | **Being written** | |
| Loopback gateway for browsers | **Designed** | |
| A person's identity as a signed list of their nodes; recovery | **Designed** | |
| Encryption of stored content | **Designed** | Needs new dependencies |
| Synchronisation of shared data | **Designed** | |
| Compute (sandboxed WebAssembly) | **Designed** | |
| AI: a whole request sent to a trusted peer | **Designed** | |
| Settings page, D-Bus interface, P@x tools | **Designed** | The desktop has no page for it |
| The SDK | **Designed** | A library over the control socket, later |
| Anything in the OS image | **Nothing** | Not before a decision record is accepted |
| Real networks, real hardware, independent machines | **Not run** | The project has CI runners only |
| Token, blockchain, credit with value | **Not planned** | Section 9 |
| A marketplace with strangers | **Not planned** | Section 9 |
| Cryptocurrency mining | **Not planned**; the decision is the owner's | Section 9 |
| One model split across the internet; open training on home machines; strangers' GPU code; reliance on trusted hardware | **Not planned** | Section 9 |

---

## 2. The pillars and where each lives

| Pillar | Responsibility | Where it lives | State |
|---|---|---|---|
| **TUR OS** | The computer itself: hardware, applications, sandboxing, local AI, updates, recovery | The existing project | Unchanged by this work. No existing component is modified |
| **TUR Network** | Identity of a node, pairing, trust, admission, connections, messages, addresses | `tur-network` (the core, a library and an offline command line) and `tur-networkd` (the daemon around it) | Core implemented on a simulated network; daemon being written |
| **TUR Identity** | Who a node is; later, who a person is and which nodes are theirs; site publishers | Part of the core: `src/identity.rs` today | Node key implemented. Site key being written. A person's signed list of nodes, and recovery: designed |
| **TUR Storage** | Content by its hash, sites, hosting for others, audits; later encryption | In the core, with a store kept by the daemon | Being written. Encryption designed |
| **TUR Compute** | Running a sandboxed task for a trusted peer and checking the result | A separate short-lived child process started by the daemon | Designed, not started |
| **TUR SDK** | One interface for applications: identity, network, storage, compute | First the control socket; later a library over it | Designed |
| **TUR AI integration** | A whole inference request sent to a trusted peer that has the model; P@x explains and diagnoses the node | A loopback proxy of the daemon into the existing provider layer; read-only tools for P@x | Designed, not started |

The pillars are names for responsibilities, not for seven programs. In
stage 1 there are two programs, the command line and the daemon, and one
library.

---

## 3. Architecture

### 3.1 Two programs: a core without input or output, and a shell

`tur-network` is the core. It has no sockets, no threads, no clock and no
randomness of its own (`src/lib.rs`). It has one entry point:

```text
Node::handle(event, now_ms) -> list of actions
```

Everything that happens goes in as an event. Everything to be done comes
out as an action. The program around it, the shell, reports events and
carries out actions in the order given. Time and random numbers are
arguments. So the same events always give the same actions, and the whole
protocol can be tested without a network.

`tur-networkd` is the shell (being written). It owns the sockets, the files
and the clock, and wraps the core in a real transport.

Three consequences:

1. The protocol logic is tested on a simulated network, in milliseconds,
   with faults that are hard to produce on a real one.
2. The transport can be replaced without touching the protocol.
3. The transport's large asynchronous dependency tree stays out of the
   core's lockfile. The core's lockfile at `57fd819` has `serde`,
   `serde_json`, `clap`, `ring`, `zeroize` and `tur-core`, and what those
   need (`Cargo.toml`).

### 3.2 Components

```mermaid
flowchart TB
    subgraph SESSION["The person's session · everything here runs as the person"]
        CLI["tur-network command line<br/>offline commands · implemented"]
        SET["Settings page<br/>designed"]
        PAX["P@x, read-only tools<br/>designed"]
        APPS["Applications, through the SDK<br/>designed"]
        WEB["Web browser"]
    end

    subgraph DAEMON["tur-networkd · per-user daemon · being written"]
        CTL["Control socket, JSON lines<br/>designed"]
        GW["Loopback gateway for sites<br/>designed"]
        CORE["tur-network core<br/>no sockets, clock or randomness<br/>implemented"]
        TR["Transport, iroh 1.7.0<br/>being written"]
    end

    STATE[("State directory, mode 0700<br/>node key, trust list, invitations,<br/>address book, outbox, inbox, settings")]
    OWN["My other nodes"]
    PEERS["Peers I paired with"]
    RELAY["A relay named in my settings<br/>optional · sees no content"]

    CLI --> STATE
    SET --> CTL
    PAX --> CTL
    APPS --> CTL
    WEB --> GW
    CTL --> CORE
    GW --> CORE
    CORE <--> TR
    CORE --> STATE
    TR <--> OWN
    TR <--> PEERS
    TR <--> RELAY
```

### 3.3 The loop between the core and the shell

```mermaid
flowchart LR
    subgraph SHELL["Shell · owns sockets, files, the clock and random numbers"]
        IN["Reports what happened"]
        OUT["Carries out actions, in order"]
    end

    NODE["Node::handle<br/>the core"]

    IN -- "Event: Tick, Command, Connected,<br/>ConnectFailed, Disconnected, StreamOpened,<br/>OpenFailed, Frame, StreamClosed" --> NODE
    NODE -- "Action: Connect, OpenStream, SendFrame,<br/>CloseStream, CloseConnection, Persist,<br/>Deliver, Notify" --> OUT
    OUT -. "results come back as events" .-> IN
```

The contract between the two is written at the top of `src/node.rs`:

- The shell authenticates every connection before it reports it. The node
  identifier in an event is proved, not claimed.
- The shell answers every `Connect` with `Connected` or `ConnectFailed`.
- The shell sends the `Open` frame of a stream and reads it for a stream the
  other node opened. The `OpenReply` is the core's.
- The shell puts frames together and takes them apart; the core sees bodies
  only. The shell limits how many streams and connections others may open.
- The shell sends a `Tick` about once a second. Everything that waits, waits
  for a tick.

The four enums (`src/node.rs`):

| Enum | Values at `57fd819` |
|---|---|
| `Event` | `Tick { jitter }`, `Command(..)`, `Connected { peer, path }`, `ConnectFailed { peer }`, `Disconnected { peer }`, `StreamOpened { stream, remote, protocol, by_remote, token }`, `OpenFailed { token }`, `Frame { stream, body }`, `StreamClosed { stream }` |
| `Command` | `CreateInvitation { secret, role, abilities, label, lifetime }`, `Join { ticket, role }`, `SendMessage { id, to, body }`, `RevokePeer { peer }`, `SetEnabled(bool)`, `SetAddresses { hints }` |
| `Action` | `Connect { peer, hints }`, `OpenStream { peer, protocol, token }`, `SendFrame { stream, body }`, `CloseStream { stream }`, `CloseConnection { peer }`, `Persist(StateFile)`, `Deliver(Message)`, `Notify(Notice)` |
| `Notice` | `InvitationCreated { ticket }`, `Paired { peer, label, role, short_code }`, `PairingFailed { peer, code }`, `Refused { peer, code }`, `CommandRefused { code }`, `MessageAcknowledged { peer, id }`, `Revoked { peer }` |

### 3.4 Process and security boundaries

| Boundary | Rule | State |
|---|---|---|
| Root | **Nothing of TUR Network runs as root.** Not the daemon, not the gateway, not a compute task | Rule of ADR-0030 |
| The daemon | A per-user daemon: a user unit, started only when participation is switched on | Being written |
| The node key | An Ed25519 seed in `node-key.json`, mode 0600, in the person's state directory. Read by the daemon and by the command line, both running as the person. Never printed, never sent, never replaced. A file that its group or others can open is refused | Implemented (`src/identity.rs`) |
| Invitation secrets | In `invitations.json`, mode 0600. A ticket is shown once, to the person who created it | Implemented |
| A site's key | A separate Ed25519 key, so that a site can move to another node | Being written |
| A person's key and recovery key | Designed. Not present in any form today | Designed |
| The control socket | Carries requests of the person's own programs and the answers. It carries tickets, which are secrets, so it is the person's alone. It never carries the node key | Designed |
| The network | Carries only what section 4 lists: frames of four protocols, between nodes the transport has authenticated | Core implemented |
| P@x | Reads and explains. It never pairs, shares, hosts, spends or loosens a limit | Rule of ADR-0030; no tool exists yet |
| Remote work | A compute task runs in a short-lived child process inside two sandboxes: the WebAssembly runtime and an operating-system sandbox | Designed |
| The gateway | Listens on loopback only; one origin for each site; the `Host` header is checked strictly | Designed |

A system-wide node (a service user, a key sealed by the TPM or by systemd
credentials, a firewall zone, a polkit action) is not part of stage 1. The
project has no precedent for any of those
([assessment](../reports/tur-network-assessment.md), section 5), so each
comes with its own decision record.

What any program running as the person can do today: read the node key,
exactly as it can read P@x's key from the password store. This is the
project's present level of protection inside one account, not a property of
this design.

### 3.5 Trust circles

```mermaid
flowchart TB
    subgraph STRANGERS["Everybody else · not in the trust list"]
        S["May open tur/pair/1, only while an invitation is open,<br/>rate-limited. Everything else is refused.<br/>The refusal does not say why."]
        subgraph PEERZONE["Peers · role peer · paired by two people"]
            P["Get exactly what their abilities allow:<br/>connect, message today.<br/>Receive my own address record only."]
            subgraph OWNZONE["Own nodes · role own-node · paired by me"]
                O["The same abilities, and one thing more:<br/>they exchange the address records<br/>of my other trusted nodes."]
                ME["This node"]
            end
        end
    end
    REV["Revoked · remembered as revoked<br/>Gets nothing, at once, and is not told why"]
```

A role says whose computer the other node is. An ability says what it may
do. The two are separate: a peer and an own node may hold the same
abilities. The only thing the role changes in the code today is the address
exchange of section 4.9.

---

## 4. Protocol reference

Everything in 4.1 to 4.11 is taken from the code at `57fd819`, and is
**implemented and tested on a simulated network** (run 51214114849). The
transport that will carry it is being written. Section 4.12 is designed
only.

> Work that was not committed when this was written changes most of the
> files this section describes. One change is known: the envelope kinds of
> 4.3 lose the prefix `tur-network/`, and a kind is limited to lowercase
> letters, digits and hyphens. Check this whole section against the code
> when that work is committed. Nothing has been released, so no node in the
> world depends on the present form.

All JSON is parsed strictly: an unknown property makes the whole value
invalid.

### 4.1 Node identity

File: `src/identity.rs`, `src/encoding.rs`.

- A node's identity is an Ed25519 key pair. The seed is 32 bytes from the
  operating system's random generator.
- The **node identifier** is the 32-byte public key.
- Its **text form** is 52 characters: base32 with the alphabet of RFC 4648
  section 6 in lower case (`a` to `z`, `2` to `7`), without padding. The
  decoder is strict, so one key has exactly one text form. Upper case,
  padding, a wrong length and left-over bits that are not zero are refused.
- The **fingerprint** is the first eight characters as `xxxx-xxxx`. It is
  for people to recognise a node. No program compares it.
- The key file is `{"schema_version":1,"kind":"tur-network-node-key","seed":"<64 hex digits>"}`.

The transport planned for the daemon also names an endpoint by its Ed25519
public key, so the transport's peer identity and the node identifier are the
same 32 bytes. Its own text form is a different base32 alphabet. TUR Network
shows only the form above.

### 4.2 The signed envelope

File: `src/envelope.rs`.

Every signed statement travels in one container:

```json
{"v":1,"kind":"<kind>","payload":"<JSON text>","signer":"<node id>","sig":"<128 hex digits>"}
```

The payload is carried as a string and signed as exactly that string. No
canonical form of JSON exists anywhere in the protocol.

The bytes that are signed, in order:

| Bytes | Content |
|---|---|
| 13 | The ASCII text `tur-network/1` |
| 1 | A zero byte |
| variable | The kind, as UTF-8. Not empty, no control character |
| 1 | A zero byte |
| variable | The payload string, as UTF-8, byte for byte as carried. At most 65,536 bytes |

The signature is Ed25519 over those bytes, 64 bytes, written as 128 lowercase
hexadecimal digits. The prefix keeps these signatures apart from any other
use of the key. The kind keeps a statement made for one purpose from being
used for another.

Opening an envelope checks, in this order: the version; the size; that the
kind is the expected one; the signature; the form of the payload. Whether
the signer may make the statement is decided by the caller.

### 4.3 Record kinds

File: `src/record.rs`.

| Kind at `57fd819` | Statement | Used by the node |
|---|---|---|
| `tur-network/address-record` | Where a node can be reached, said by the node itself | Yes (4.9) |
| `tur-network/grant` | Permission one node gives another: `issuer`, `subject`, `abilities`, `not_before`, `not_after`, `nonce` | No. Format only |
| `tur-network/revocation` | The end of trust: `issuer`, `subject`, `at`. Valid whatever the clock says | No. Format only; revoking is local today |

An address record:

```json
{"node":"<node id>","seq":1800000000000,"issued_at":1800000000,"expires_at":1800172800,
 "hints":[{"type":"direct","addr":"192.0.2.7:4433"},{"type":"relay","url":"https://relay.example"}]}
```

Rules checked on receipt: the signer is the node the record is about; it was
not issued more than 10 minutes in the future; it has not expired; it is
valid for at most 7 days; it holds at most 16 addresses; a direct address is
an IP address and port; a relay address is at most 512 bytes of printable
ASCII of the form `scheme://…`. A record with a higher `seq` replaces a
lower one. A node's own record is valid for 2 days and is renewed when half
of that has passed; its `seq` is the time in milliseconds, or one more than
the last.

Abilities (`Ability`): `connect`, `message`, and four reserved names that
nothing implements at `57fd819`: `blob-fetch`, `blob-store`, `sync`,
`compute-run`.

### 4.4 The ticket

File: `src/pairing.rs`.

A ticket is the text `tur-pair:` followed by the base32 form (as in 4.1) of
this JSON:

```json
{"v":1,"inviter":"<node id>","secret":"<32 hex digits>","expires_at":1800000600,"hints":[]}
```

- `secret` is 16 random bytes, 128 bits, used once.
- A ticket is at most 32 KiB of text.
- The role and abilities the invited node will get are **not** in the
  ticket. They stay with the inviter.
- Whoever sees the ticket can pair until it is used or expires. It is given
  to the other person by a way the two trust: on paper, by telephone, as a
  QR code.
- The default lifetime is 10 minutes (`src/cli.rs`); the longest is one day.

### 4.5 Pairing

File: `src/pairing.rs`, driven by `src/node.rs`.

```mermaid
sequenceDiagram
    actor PA as Person A
    participant A as Node A, the inviter
    participant B as Node B, the joiner
    actor PB as Person B

    PA->>A: create an invitation, role and abilities for B
    A-->>PA: ticket, shown once
    PA->>PB: ticket, by a way they trust, not through TUR
    PB->>B: join with the ticket, and what A is to me
    B->>A: connect, the transport proves both node ids
    B->>A: Open tur/pair/1
    Note over A: admission, an invitation is open, B is within the rate limit
    A-->>B: OpenReply ok
    B->>A: PairRequest with proof and B's label
    Note over A: the proof matches an open invitation, which is now used
    A-->>B: Accept with proof and A's label
    Note over A: B enters A's trust list with the invitation's role and abilities
    Note over B: A's proof is checked, then A enters B's trust list
    A-->>PA: paired, six digits
    B-->>PB: paired, six digits
    PA-->PB: compare the six digits
```

The two proofs are HMAC-SHA256 with the 16-byte secret as the key:

| Proof | Input, in order |
|---|---|
| Request, from the joiner | `tur-network/pair/1/request`, a zero byte, the inviter's 32 bytes, the joiner's 32 bytes |
| Acceptance, from the inviter | `tur-network/pair/1/accept`, a zero byte, the joiner's 32 bytes, the inviter's 32 bytes |
| Short code, on both sides | `tur-network/pair/1/sas`, a zero byte, the inviter's 32 bytes, the joiner's 32 bytes. The first four bytes of the result, as a big-endian number, modulo 1,000,000, written with six digits |

Each proof is 64 hexadecimal digits and is compared in constant time. A
request is good for these two nodes only. Because the acceptance uses
another context and the other order, a request cannot be sent back as an
acceptance.

The messages:

```json
{"v":1,"proof":"<64 hex>","label":"<what the joiner calls itself>"}
{"type":"accept","v":1,"proof":"<64 hex>","label":"<what the inviter calls itself>"}
{"type":"reject","v":1,"code":"TUR-NETWORK-PAIR-007"}
```

Rules:

- An invitation is used once. It goes from open to used, void or expired,
  and never back.
- A wrong proof counts against **every** open invitation, because nothing in
  it says which one was meant. The third makes an invitation void.
- A refusal always carries the same code. The precise reason (no invitation,
  expired, used, void, wrong proof) stays on the inviter's computer.
- The joiner's entry for the inviter gets the role the joining person chose,
  and the abilities `connect` and `message`. The inviter's entry for the
  joiner gets what the invitation said.
- A node that was revoked comes back only one way: the person on this
  computer uses a ticket of that very node. Nothing the other node does
  leads there.
- A label is cleaned on receipt: control characters are dropped, and it is
  cut to 64 characters.

Known limits:

- **Denial of pairing.** A stranger who can reach the node while an
  invitation is open can spend its three attempts. The result is that no
  pairing happens, never a wrong pairing.
- **Whoever presents the ticket first is trusted, before anyone compares
  the six digits.** Both trust lists are written first. The digits are a
  check afterwards, not a gate. If they differ, or one side shows none, the
  person must revoke. With a ticket for an own node, the holder also
  receives the addresses of the person's peers until then.
- **The digits carry no commitment.** Somebody who holds the ticket and
  stands between the two people can try keys until both sides show the same
  six digits. The comparison catches a mistake. It does not stop a
  determined thief.
- **A stolen ticket** lets its holder pair in place of the intended person
  until it is used or expires. The intended person's attempt then fails,
  which is the warning.

These are weakness W1 of section 10.3 and question 10 of section 11.

### 4.6 Frames

File: `src/wire.rs`.

A frame is a four-byte big-endian length followed by a JSON body of that
length. The length is at least 1 and at most 1,048,576. A decoder holds at
most two of the largest frames; after an error the stream has no meaning and
is closed.

### 4.7 Opening a stream, and the admission table

Files: `src/wire.rs`, `src/admission.rs`.

The node that opens a stream sends `{"v":1,"protocol":"<name>"}`. The other
node answers `{"v":1,"ok":true,"code":null}` or
`{"v":1,"ok":false,"code":"TUR-NETWORK-PEER-008"}`. A refusal always carries
that one code.

Protocols are versioned by name. A new version is a new name.

| The other node is | `tur/pair/1` | `tur/ping/1`, `tur/addr/1` | `tur/msg/1` | anything else |
|---|---|---|---|---|
| unknown | only while an invitation is open, there is room in the trust list, and within the rate limit | no | no | no |
| trusted | while an invitation is open | with `connect` | with `connect` and `message` | no |
| revoked | no | no | no | no |

A trusted node may pair again while an invitation is open. Without that, a
pairing whose last answer was lost could never be repaired.

The rate limit for unknown nodes that try to pair (`RateLimits`): 5 attempts
at once for one node, one more every 10 seconds; 20 at once for all unknown
nodes together, one more every 3 seconds; 1,024 nodes remembered. A node
identifier costs nothing to make, so the limit for all together is the one
that holds.

The local codes for a refusal (never sent): `TUR-NETWORK-PEER-001` unknown,
`-002` revoked, `-003` ability missing, `-004` protocol unknown, `-005` rate
limited, `TUR-NETWORK-PAIR-001` no invitation open.

### 4.8 Messages and acknowledgement

File: `src/message.rs`. Protocol `tur/msg/1`.

```json
{"id":"<32 hex digits>","from":"<node id>","to":"<node id>","sent_at":1800000000,"body":"<text>"}
{"id":"<32 hex digits>"}
```

- The sender keeps a message in its outbox, on disk, and sends it again
  until the receiver acknowledges it. The wait before sending again starts
  at 5 seconds plus a random part and grows to at most 60 seconds.
- The receiver remembers which identifiers it has seen from which sender,
  hands a message to the application the first time only, and acknowledges
  it every time, because the first acknowledgement may have been lost.
- A message must be from the node at the other end and for this node, or the
  stream is closed (`TUR-NETWORK-MSG-004`).
- On a new stream, everything that waits is sent again in order.
- Limits: a body of at most 16 KiB; at most 256 messages waiting for one
  peer, after which a new one is refused and none is dropped; 4,096
  identifiers remembered by the receiver.
- A message is not signed. It travels only between its two nodes, over a
  connection that has authenticated both.

What this gives and does not give is in section 7.

### 4.9 Address records: "my own nodes tell each other where my peers are"

Files: `src/record.rs`, `src/node.rs`. Protocol `tur/addr/1`.

After a connection is made, a node opens `tur/addr/1`, sends one envelope in
each frame and closes the stream.

- To **every** trusted node it sends its own address record.
- To a node of role **own-node** it also sends the valid records of its
  other trusted nodes.
- It **accepts** a record about a third node only from an own node, and
  only if that third node is in its own trust list. From anybody else such
  a record closes the stream (`TUR-NETWORK-WIRE-008`).
- A record that is new here is passed on to this person's other connected
  own nodes, once.

So the computers of one person help each other to find that person's peers,
and nobody else learns who those peers are. A peer learns where I am. It
does not learn whom else I know.

The shell tells the core where the node can be reached
(`Command::SetAddresses`); only the shell knows.

### 4.10 Ping

`tur/ping/1`: `{"v":1,"nonce":<number>}`, sent back unchanged. The node
answers a ping. It does not send one itself at `57fd819`.

### 4.11 Connections, reconnection, and switching off

Files: `src/backoff.rs`, `src/node.rs`.

- A node keeps one connection to every trusted node that has `connect`, and
  to a node it is about to pair with.
- A connection from an unknown node is closed unless an invitation is open
  and the trust list has room. It is closed again when the last invitation
  is used.
- After `n` failed attempts the next attempt waits a random time between
  nothing and `1 s · 2ⁿ`, at most 300 seconds ("full jitter"). The failures
  are forgotten when a connection has proved useful, not when it is made: a
  node that accepts connections and drops them is approached less and less
  often.
- A stream that was refused or closed is opened again after 5 seconds at
  the earliest.
- A connection is `Direct`, `Relayed` or `Unknown`, as the transport says.
- **Revoking** closes every stream and the connection first, then removes
  what waits for that node and its address record, and remembers it as
  revoked. It works while participation is off.
- **While participation is off** the node makes no connection and sends
  nothing. A connection or stream it is told of is closed. Invitations,
  joining and sending are refused with `TUR-NETWORK-NODE-009`.
- The trust list holds at most `max_peers` nodes, 64 by default.

### 4.12 Content, sites and hosting

> **Designed, being written.** Nothing in this section was committed at
> `57fd819`. It is the decision, not the code. When the code is committed,
> this section is replaced by a description of the code.

**Content.** Version 1 uses SHA-256 and fixed chunks of 256 KiB. A file is a
manifest that lists the identifiers of its chunks. A directory is a tree
manifest. Every identifier carries one byte that names the algorithm, so
that another hash can be added without changing a format. Files are limited
to 1 GiB in version 1. Chunks have a fixed size because lengths survive
encryption, and chunk boundaries that depend on content would say something
about a file that is otherwise unreadable. The evaluation recommended
another hash; both sides are in its section 0.3 and in
[ADR-0030](../adr/0030-tur-network.md).

**Sites.** A site is a publisher key and a chain of signed, numbered records.
Each record points at a tree manifest and names the hash of the record
before it, so the history can be checked. Two different records with the
same number are equivocation: refused and reported. A withdrawal is a signed
request that honest holders follow. A site package (the records and the
content) can be checked from the site identifier alone and has no key
inside, so a site can be moved.

**Names.** Local names chosen by the person ("petnames") now. A DNS TXT
record that claims a site, shown as "claimed by example.org", later. No
names on a chain.

**Hosting.** A node hosts nothing for anyone until its person switches
hosting on and sets a quota. The host pulls and verifies; nobody pushes
bytes at it. The five hosting models of the brief (personal, peer
distributed, community, commercial, hybrid) are one mechanism: who agreed to
hold the content.

**Verified, not requested.** A copy counts only if it passed a recent audit.
Copies on hosts the person labelled with the same failure domain count once.

```mermaid
sequenceDiagram
    participant P as Publisher node
    participant H1 as Host 1
    participant H2 as Host 2
    participant H3 as Host 3
    participant R as Fifth node, a reader

    Note over P: chunk the files, build manifests, sign site record number n
    P->>H1: site record n
    P->>H2: site record n
    P->>H3: site record n
    Note over H1,H3: each host has hosting switched on and a quota for this publisher
    H1->>P: fetch the manifests and chunks it lacks
    H2->>P: fetch the manifests and chunks it lacks
    H3->>P: fetch the manifests and chunks it lacks
    Note over H1,H3: every chunk is checked against its identifier before it is kept
    P->>H1: audit, send these chunks
    H1-->>P: the chunks, checked by P
    Note over P: three copies count, if the three hosts are three failure domains
    Note over P: the publisher goes offline
    R->>H2: which is the newest record of this site
    H2-->>R: site record n, signed by the site key
    Note over R: check the signature, the number and the link to the record before
    R->>H2: fetch the tree manifest and some chunks
    R->>H3: fetch other chunks
    Note over R: every chunk is checked, whichever host sent it
```

In stages 1 and 2 the reader is a node that one of the hosts trusts. A
stranger cannot fetch.

What an audit shows: that the host could produce the asked chunks at that
moment. What it cannot show: that two hosts are different machines; that the
content will be there tomorrow; that the host will serve anyone but the
auditor. The technology evaluation gives the arithmetic and the sources
(part 2 C).

**Deletion.** Removing the pin and collecting deletes the local copy. Hosts
are asked by a signed withdrawal. Public content that somebody already
copied cannot be recalled. For private content the only firm deletion is
destroying the key.

**Browsers** (designed, not started). A gateway on loopback only, at
`http://<site id>.localhost:<port>/`: one origin for each site, the `Host`
header checked strictly, static sites only in version 1.

**Encryption** (designed, not started). A random key for each file; chunked
authenticated encryption; the address is that of the ciphertext, never of
the plaintext; keys wrapped to recipients with HPKE and the wraps signed;
groups by epoch keys, where removing a member starts a new epoch; no
convergent encryption. A storage node still sees sizes, counts, timing and
who asks. This needs `x25519-dalek` and `hpke`, which the project does not
use today.

### 4.13 Error codes

File: `src/codes.rs`. 44 codes in five topics, each with a title, severity,
detection, user message, technical explanation and recovery action:
`TUR-NETWORK-NODE-001` to `-012` (identity, settings, saved data),
`-PEER-001` to `-008` (trust and admission), `-PAIR-001` to `-009`
(pairing), `-WIRE-001` to `-010` (frames and signed statements), `-MSG-001`
to `-005` (messages). `tur-network codes --json` prints the registry. Two
codes are the only ones another node is ever told: `-PEER-008` and
`-PAIR-007`.

---

## 5. Developer interfaces

### 5.1 The offline command line

**Implemented** (`src/cli.rs`; six tests in `tests/cli.rs`). Every command
works on the files of the state directory and on nothing else. No command
contacts another computer.

| Command | What it does |
|---|---|
| `tur-network identity init` | Creates the key pair. An existing one is never replaced |
| `tur-network identity show` | Prints the node identifier and its fingerprint |
| `tur-network invite create --role own-node\|peer [--label NAME] [--minutes N]` | Creates an invitation and prints its ticket, once. `N` is 1 to 1440, default 10. The invited node gets `connect` and `message` |
| `tur-network ticket inspect TICKET` | Shows who made a ticket and until when it is valid |
| `tur-network trust list` | Lists trusted and revoked nodes |
| `tur-network trust revoke NODE` | Marks a node as revoked |
| `tur-network settings show` | Shows the settings |
| `tur-network settings set NAME VALUE` | Changes `enabled`, `listen`, `lan_discovery`, `relays` or `max_peers` |
| `tur-network codes` | Prints the error-code registry |

Options for every command: `--state-dir DIR` and `--json`. Exit status: 0 on
success, 1 when a condition with an error code stopped the command, 2 for a
usage error. No command prints the secret key.

An invitation made by the command line holds no addresses, because only a
running node knows where it can be reached. Until the daemon exists, a
ticket from the command line cannot be used to connect to anything.

### 5.2 The state directory

**Implemented** (`src/files.rs`, `README.md`). `--state-dir`, or
`$XDG_STATE_HOME/tur-network`, or `$HOME/.local/state/tur-network`. The
directory is created with mode 0700 and every file with mode 0600.

| File | Content | Secret |
|---|---|---|
| `node-key.json` | The secret key. Never replaced. Refused if its group or others have any access | yes |
| `invitations.json` | Invitations, with the secrets of their tickets | yes |
| `trust.json` | Trusted and revoked nodes (`schemas/network-trust.schema.json`) | no |
| `settings.json` | The settings | no |
| `address-book.json` | Signed address records of trusted nodes | no, but it says where the person's nodes and peers are |
| `outbox.json` | Messages that wait to be acknowledged, with their text | private |
| `inbox.json` | Identifiers of delivered messages | no |

Each file is written to a temporary file, synchronised and renamed. A file
that is not understood stops the program; it is never treated as empty.

### 5.3 The control socket

**Designed; being written with the daemon.** A Unix socket of the person,
with one JSON object on each line, as the healing service's socket does
([self-healing.md](self-healing.md), section 5). It is the first developer
interface. What it carries follows from the core: the requests are the
`Command` values of section 3.3 and questions about the state; the answers
are the `Notice` values and the state. The exact messages are not fixed in
any committed file, so none is given here.

A D-Bus interface, `org.tur.Network1`, is added when the desktop needs it.

### 5.4 The SDK

**Designed.** The brief shows an illustrative interface:

```text
tur = Tur::connect()
tur.identity()   tur.network()   tur.storage()   tur.compute()
storage.publish("document.pdf")   compute.submit(workload)
```

and says that it is "a conceptual example, not a requirement". It maps onto
the design directly:

| The brief's call | What it would be here | State of what is underneath |
|---|---|---|
| `Tur::connect()` | Open the control socket of the person's daemon | Socket being written |
| `tur.identity()` | The node identifier; later the person's identity and their sites | Node: implemented |
| `tur.network()` | Peers, pairing, messages | Core: implemented |
| `storage.publish(file)` | Chunk, build a manifest, return a content identifier; ask hosts | Being written |
| `compute.submit(workload)` | Hand a WebAssembly task to trusted peers and collect checked results | Designed |

So the SDK is a library over the socket, not a second implementation. A
program in any language that can write JSON to a Unix socket can use the
node, which is also how another operating system's client would be built:
the wire protocols of section 4 are the reference, and the socket is the
local interface.

The brief's example is asynchronous Rust. The project's Rust on a person's
computer has no asynchronous runtime outside the planned daemon
([assessment](../reports/tur-network-assessment.md), section 5). The first
SDK is therefore planned as a blocking library, like the rest of TUR's
client code.

Permissions for applications ("request only the capabilities they need")
are designed as abilities of the caller on the control socket. The project
has no general permission model for applications today, so this is an open
part of the SDK, not a detail.

---

## 6. Data flows for the brief's scenarios

Each flow says what would happen with today's design, and marks each step.
**I** implemented on a simulated network; **W** being written; **D**
designed; **N** does not exist and is not designed.

### 6.1 "A researcher submits a scientific simulation"

| Step | What happens | State |
|---|---|---|
| 1 | The researcher's node and the workers' nodes are paired. Each worker's entry has the ability `compute-run` | Pairing **I**; the ability is a reserved name |
| 2 | The task is a WebAssembly core module with its input, both stored as content | **W** (content), **D** (task format) |
| 3 | The researcher's node asks its trusted peers which of them will take work. No global search | **D** |
| 4 | Each worker's person has chosen a mode. Manual comes first: the person approves each task | **D**; no screen exists |
| 5 | The worker fetches module and input by identifier and checks them | **W** |
| 6 | The task runs in a short-lived child process: the WebAssembly runtime inside an operating-system sandbox, with a fuel budget and a wall-clock limit | **D**; the project has no seccomp, Landlock or cgroup limits yet |
| 7 | Two workers chosen by the requester commit to their results, then reveal. On a mismatch a third runs it. About one task in ten has a known answer | **D** |
| 8 | Results come back as content | **W** |

What does not fit at all: a simulation written as native code, with a GPU
or with message passing between workers. Version 1 is processor-only,
deterministic WebAssembly without system access. "The network identifies
suitable nodes" among strangers is not planned. For batch science on
volunteers' computers a mature system exists; the evaluation's advice is to
run its stock client as a separate process, not to rebuild it.

### 6.2 "A user publishes an application"

| Step | What happens | State |
|---|---|---|
| 1 | The person creates a site key | **W** |
| 2 | The files are cut into chunks; manifests and a tree manifest are built | **W** |
| 3 | Site record number *n* is signed | **W** |
| 4 | The person's own nodes and peers who agreed to host pull it and check it | **W** |
| 5 | A reader's node asks the nodes it trusts who holds the site, checks the record and fetches the chunks from any of them | **W** |
| 6 | The reader opens `http://<site id>.localhost:<port>/` in a browser | **D** |
| 7 | The reader gives the site a local name | **D** |

What is missing against the brief's sentence: the reader must be paired with
a node that holds the site. In stages 1 and 2 nobody else can fetch it. And
an "application" is a static site in version 1: pages, scripts and
client-side WebAssembly. A backend is a later step (client-side code first,
then shared data through sync, then handlers on hosts, which is deferred).

### 6.3 "A person stores important information"

| Step | What happens | State |
|---|---|---|
| 1 | The file is encrypted on the person's node with a key of its own | **D**; needs new dependencies |
| 2 | The ciphertext is cut into chunks and addressed | **W** |
| 3 | The person's own nodes, and peers who switched hosting on, pull and keep it | **W** |
| 4 | Copies are audited. The dashboard shows how many copies passed a recent audit, counted by failure domain | **W** (audit), **D** (dashboard) |
| 5 | The file's key is wrapped to the person's other nodes and to chosen people | **D** |
| 6 | If a node is lost, another own node still has the key; a paper key is the next resort | **D** |
| 7 | Deleting: unpin, ask hosts to withdraw, or destroy the key | **D** |

Until step 1 exists, anything kept on a peer's node can be read by that
peer. So before encryption is built, private data belongs on own nodes only.

### 6.4 "A community builds its own network services"

| Step | What happens | State |
|---|---|---|
| 1 | Members pair their nodes | **I**, but pairwise: twenty members need many pairings |
| 2 | The community runs its own relay and its members name it in their settings | Setting **I**; transport **W** |
| 3 | Members who want to host switch hosting on; the community's site is held by them | **W** |
| 4 | Members' nodes exchange messages | **I** on a simulated network |
| 5 | Shared data (a calendar, a wiki) is synchronised | **D** |
| 6 | Each member sees what they gave and what they used | **D** |

The real gap is **groups**. Today trust is between two nodes. A community
needs "admitted by the community" as one signed statement, not one pairing
with every member. The `Grant` record of section 4.3 is the reserved format
for that; nothing uses it, and no design for groups is written.

---

## 7. Local first: what is promised and what is not

| Subject | Promised | Not promised |
|---|---|---|
| **Working offline** | A node's state is on its own disk. Messages written while the peer is away wait in the outbox and are sent when it returns. **Implemented** on a simulated network | |
| **Messages** | At-least-once sending, and the receiver hands each message to the application once. A restart of either side loses nothing that waits and repeats nothing that was delivered. **Implemented**; tests `messages_arrive_exactly_once_in_both_directions`, `messages_wait_for_a_node_that_is_cut_off`, `a_restart_loses_nothing_that_waits`, `a_restart_repeats_nothing_whose_acknowledgement_was_lost` | Three limits in the code. (1) The hand-over to the application comes before the record of it is written, so a crash between the two repeats a message rather than losing it. (2) The receiver remembers 4,096 identifiers; a message sent again after that many newer ones would be delivered again. (3) A message that cannot be sent is kept until its peer is revoked; there is no expiry and no notice of "not delivered" |
| **Order of messages** | Between two nodes, the order of writing, as long as streams are reliable and ordered. Asserted on the simulated network | Not asserted over a real transport yet. No order across different senders |
| **Content** | Integrity: every chunk is checked against its identifier, whichever node sent it; a site record is checked against the site key and its place in the chain. **Being written** | Availability. Content addressing is not storage. A file is retrievable only while a node that holds it can be reached. Nothing is permanent |
| **Replicas** | The count shown is the count of copies that passed a recent audit, by failure domain. **Being written** | That the copies are on independent machines; that they will be there tomorrow |
| **Sites** | A reader never accepts a record with a lower number than one it has seen, nor two records with one number. **Being written** | Freshness. A host that withholds the newest record cannot be told from a host that has not received it, unless another host has it |
| **Sync** | Eventual consistency only: nodes that have received the same changes show the same state. **Designed** | Strong or global consistency. Transactions across nodes. Erasing history: the planned engine keeps it |
| **Deletion** | The local copy; a signed request to hosts; destroying a key. **Designed** | Recalling public content that somebody copied |
| **Compute results** | "Detects faults and lone cheaters". **Designed** | Proof. Two workers who agree to lie, or one bug in the same runtime on both, are not caught |
| **Privacy** | Content is readable only by the two ends of a connection (the transport's encryption; **being written**). Who my peers are is told to my own nodes only (**implemented**) | Hiding addresses from peers. Hiding from a relay who talks to whom and how much. Anonymity |
| **Keys** | A node key never leaves its node. **Implemented** | Recovery after losing every node and the paper key. That loss is final, and the design says so |

---

## 8. Product experience

> **All of this section is design.** The desktop has no page for TUR
> Network, and the desktop programs are not in the image.

### 8.1 Where a page would go

A new page of `tur-settings` needs four things
([assessment](../reports/tur-network-assessment.md), section 3): an entry in
`desktop/apps/tur-settings/registry/org.tur.Settings.json`, where addresses
are permanent; a QML page listed in `desktop/apps/tur-settings/CMakeLists.txt`;
a branch in the page selector of `desktop/apps/tur-settings/qml/Shell.qml`;
tests and reference pictures.

**The page must not be called "Devices"**, and must not use the address
`tur.devices`. Both belong to the device centre, which shows the hardware of
this computer. The page speaks of "this computer", "your other computers"
and "people you paired with". Its title and address are question 11 of
section 11.

### 8.2 The switch

One switch: **Join TUR Network**. Off after installation. Setup may offer
it; it never turns it on.

Before it is turned on, the page says in plain words what will happen: this
computer gets an identity; it will connect to the computers the person pairs
it with; it contacts no server unless the person names one.

Turning it off closes every connection at once (section 4.11). The identity
and the trust list are kept.

### 8.3 Roles

One node, one identity, any combination of roles. Each is a separate switch
and each is off until chosen.

| Role in the brief | What it is here | State |
|---|---|---|
| Personal user | Participation on; paired with own nodes | Core implemented |
| Website publisher | Has one or more site keys | Being written |
| Storage provider | Hosting on, with a quota and a list of whom to host for | Being written |
| Compute provider | Accepts tasks from chosen peers, in manual mode first | Designed |
| AI inference provider | Lets chosen peers send whole requests to a local model | Designed |
| AI training contributor, research supporter | Experiments only (section 9) | Not planned as a product |
| Application developer | Uses the control socket and later the SDK | Being written, designed |
| Community infrastructure operator | Runs a relay and an always-on node for a group | Transport being written; groups not designed |
| Commercial infrastructure provider | The same software. The project's licence does not permit business use (`LICENSE.md`), so this role needs the owner's decision before it means anything | Open |

### 8.4 The dashboard

| Part | Shows | Source |
|---|---|---|
| This computer | Fingerprint, full identifier on request, participation on or off | Core |
| Connections | Each trusted node: name, role, connected or not, direct or relayed, last seen | Core (`PeerLink`, `PathKind`) |
| Pairing | Create an invitation (ticket as text and QR code); use a ticket; the six digits | Core |
| Sites | My sites, their newest record, where copies are and when each last passed an audit | Being written |
| Hosting | Whom I host for, how much, my quota | Being written |
| Storage of my own | Copies of my content by failure domain | Being written |
| Compute, AI | Tasks run for others and by others; limits | Designed |
| Accounting | What I gave and what I used: displayed, not enforced, not traded | Designed |
| Security events | Refusals, failed pairings, revocations, with their codes | Core (`Notice::Refused`, `PairingFailed`, `Revoked`) |
| Diagnostics | Why a peer is not reachable, in the two-layer form every TUR error uses | Core codes; daemon being written |

### 8.5 Defaults that protect the owner

- Participation off. Listening off. Local-network discovery off. No relay.
  (**Implemented** as the defaults of `src/settings.rs`.)
- Hosting off. Compute off. AI sharing off. (Designed.)
- Nothing of the person's files is shared by pairing. Pairing gives
  `connect` and `message` and nothing else.
- A peer never learns who the person's other peers are.
- Contribution limits (storage, processor, bandwidth, hours, battery) are
  set before a role is switched on, and a role can be suspended at once.
- P@x explains and diagnoses. It never pairs, shares or spends. No class 0
  tool of P@x sends anything off the computer.
- The name a node gives itself when pairing is chosen by the person. It
  must not be taken from the hostname without the person seeing it: the
  project treats hostnames as personal data.

---

## 9. Economics, mining, AI training, marketplace

Short positions. The numbers and their sources are in the
[technology evaluation](../reports/tur-network-technology-evaluation.md),
Part 2; the ones repeated here carry their source.

### 9.1 No token, no blockchain, no credit with value

**The position of [ADR-0030](../adr/0030-tur-network.md)** (P9, option F.1).
The brief itself says a token "is not a
prerequisite". The evaluation found that tokens bring speculators and
reward farms before users, and that a credit which passes from one holder
to another becomes a regulated thing.

Inside a private pool (a family, a group of friends, a company): accounting
is **displayed** (what I gave, what I used), not enforced and not traded.
Admission by a person is what keeps cheats out.

### 9.2 A marketplace with strangers

**Not planned.** The distinction that matters is between trading and not
trading. Every tokenless scheme for **trading** storage or compute among
strangers that the evaluation found was withdrawn (part 2 F): storage
trading services closed in 2011, 2016 and 2018; one file-sharing client
removed its signed pairwise ledger and deleted the code on 5 January 2024
(https://github.com/Tribler/tribler/pull/7798); a prepaid storage service on
a friend-to-friend store closes on 1 March 2027
(https://private.storage/blog/privatestorage-is-being-retired/). Tokenless
systems that do **not** trade still run: BitTorrent, BOINC and Syncthing are
the evaluation's examples. So "no token" is not what failed. Keeping
accounts between strangers is. The theory agrees: without a central
authority false identities are always possible, so either newcomers pay or
identity costs something.

This is addendum milestone 8. It stays a question for a later decision
record, with those facts in front of it.

### 9.3 Cryptocurrency mining

**Investigated, as the brief asks. Not planned. The decision stays with the
owner.** The facts (all figures of 23 December 2026, from the evaluation,
Part 2 E):

| Hardware and coin | Gross per day | Power | Net at 0.10 USD/kWh | Net at 0.30 USD/kWh |
|---|---|---|---|---|
| A top consumer graphics card, the best-paying coin (under a year old) | 4.21 USD | 280 W | 3.54 USD | 2.19 USD |
| The same card, three established coins | 0.04 to 0.72 USD | 249 to 299 W | −0.56 to 0.05 USD | −1.98 to −1.29 USD |
| A 16-core desktop processor, the main processor-mined coin | about 0.69 USD | 193 W | 0.23 USD | −0.70 USD |

- The average household price of electricity in the European Union was
  0.2832 EUR/kWh in the first half of 2026
  (https://ec.europa.eu/eurostat/statistics-explained/index.php/Electricity_price_statistics).
  The right-hand column is the ordinary European case: a loss for every
  established coin.
- The one clearly positive row depends on a coin less than a year old whose
  income per card fell from 33.80 to 5.71 USD a day in about eight months.
- The large application stores for desktop and phone forbid mining on the
  computer; common antivirus products mark mining software by default
  (policy pages quoted in the evaluation).
- What the policy sources agree informed consent needs: off by default and
  never started by installation; a full prompt before the first run; a
  visible indicator with a stop control; fresh consent when terms change; no
  default fee to a third party.
- Every mined receipt is taxable income in the countries the evaluation
  looked at.
- No deployed scheme makes proof-of-work both useful and checkable without
  trusting somebody.

### 9.4 AI

| What | Position | Why (evaluation, Part 2 D) |
|---|---|---|
| A whole inference request sent to a trusted peer that has the model | **Designed; the first useful form** | About the speed of one machine. The peer sees the whole prompt, which is why it is a trusted peer |
| One model split across a local network | Not planned as a feature | 91.8 → 52.7 tokens a second for a small model on 10-gigabit Ethernet (https://www.popularai.org/p/10gbe-local-ai-llm): slower than one machine |
| One model split across the internet | **Not planned** | 0.34 to 2.29 steps a second; prompts recovered from intermediate states at 97.6 to 100 % (https://ar5iv.labs.arxiv.org/html/2312.08361, https://arxiv.org/html/2505.18332v1) |
| Open training from home machines | **Not planned** | Home upload speeds cap naive training near 600 million parameters (https://epoch.ai/gradient-updates/how-far-can-decentralized-training-over-the-internet-scale); checking the work is an open problem |
| Federated fine-tuning in a known group | Later, as a separate process | Small gains; updates leak training data; needs a coordinator |
| Strangers' GPU code on a desktop | **Not planned** | No safe isolation: container escapes rated 9.0 in 2024 and 2025 |
| Relying on trusted hardware | **Not planned** | Broken by physical attacks costing under 1,000 USD; mostly absent from consumer chips |

How the first form would work: the network daemon offers a proxy on
loopback; P@x's existing provider layer reaches it as one more
OpenAI-compatible address (`openai-chat`), which it already allows for a
loopback host. No model provider code is added outside `tur-pax`, which the
project's rules require.

Addendum milestones 6 and 7 (a distributed training experiment, a federated
experiment) are **experiments only**: on the frontier page, each with a kill
criterion set before measuring, never a product promise.

### 9.5 What the owner still has to decide

Mining (question 14). Whether commercial hosting is a role at all under the
project's licence (section 8.3). When, if ever, the marketplace question is
opened again.

---

## 10. Setup, testing and known limitations

### 10.1 Setup

There is nothing to install. The component is not in the image and no
program of it contacts another computer. The command line of section 5.1
exists as source on the branch and is built only by CI.

### 10.2 Testing, as it is today

Nothing is compiled on a development machine (ADR-0005). Two workflows
compile and test the component:

- **`rust`**, on a pull request that changes the component: rustfmt, Clippy
  and every test.
- **`exp-network`** (`.github/workflows/exp-network.yml` on the branch): a
  hand-started workflow, started by the lead, one run at a time. It is not
  counted by `gate`. One push also starts it: a push to
  `feat/tur-network` that changes the workflow file itself.

`exp-network` has one job on one hosted runner: the lockfile and formatting,
Clippy with warnings as errors, the tests, the doc tests, a verdict. It
always uploads one artifact, `exp-network-check`:

| File | Content |
|---|---|
| `verdict.txt` | The commit, the outcome of each step, and the `test result:` lines |
| `clippy.txt` | Clippy's output |
| `test.txt`, `doctest.txt` | The tests' output |
| `tree-licences.txt` | Every crate in the tree with its licence |
| `Cargo.lock` | Only if the committed lockfile was missing or stale |
| `rustfmt.patch` | Only if the sources were not formatted |
| `metadata.txt`, `rustfmt-errors.txt` | What Cargo and rustfmt said while those two were computed |

The run fails unless everything passed **as committed**.

**The first run, 51214114849**, on commit `2b914c3`:

- Clippy: clean.
- Tests: 113 passed, none failed: 93 unit tests, 6 of the command line, 11
  of whole nodes on a simulated network, 3 of the trust list against its
  schema. Doc tests: none exist.
- The run itself ended red, as designed: the lockfile had to be written and
  rustfmt wanted a patch. Commit `57fd819` contains exactly those two.
- No run on `57fd819` is cited here: none was available when this was
  written. Until one is, "passes as committed" is not shown.

The eleven tests on the simulated network (`tests/simulated_network.rs`):

| Test | What it shows |
|---|---|
| `pairing_gives_each_side_the_right_entry_and_the_same_code` | Both trust lists and the six digits |
| `nodes_that_never_paired_open_nothing_to_each_other` | Default deny |
| `messages_arrive_exactly_once_in_both_directions` | Delivery once, in order |
| `messages_wait_for_a_node_that_is_cut_off` | The outbox; backoff; other peers undisturbed |
| `a_restart_loses_nothing_that_waits` | Persistence of the outbox and the trust list |
| `a_restart_repeats_nothing_whose_acknowledgement_was_lost` | Persistence of the inbox |
| `a_revoked_node_is_out_at_once_and_is_not_told_why` | Revocation |
| `the_person_can_trust_a_revoked_node_again` | Reinstatement by a ticket only |
| `a_node_that_is_switched_off_does_nothing` | Participation off |
| `a_stranger_who_guesses_is_stopped_and_disturbs_nobody` | Three attempts, the rate limit |
| `my_nodes_tell_each_other_where_my_peers_are` | The address rule of 4.9 |

The simulator (`tests/support/mod.rs`) stands in for the shell. Time is a
number that only the test advances, and random numbers come from a fixed
sequence, so every run is the same. A link can be cut, and frames in one
direction can be lost without a sign.

**What this evidence is:** whole nodes, in one process, on one CI runner,
over a network that is a data structure. **What it is not:** evidence about
real networks, address translation, relays, real clocks or independent
machines.

### 10.3 Known limitations

**Four weaknesses of the committed core.** The
[threat model](tur-network-threat-model.md) (section 4, and section 7 where
it calls three of them overdue) found these in the code at `57fd819`. They
are faults to be repaired, not properties of the design.

- **W1. Whoever presents a pairing ticket first is trusted, before anyone
  compares the six digits.** The code is a check afterwards, not a gate
  (`src/node.rs`: the trust entry is written, then the notice with the
  digits is given). With a ticket for an own node, the holder also receives
  the addresses of the person's peers until revoked. And the digits carry no
  commitment: somebody who holds the ticket and stands between the two
  people can try keys until the two codes match, so the comparison does not
  stop a determined thief. Question 10.
- **W2. A revocation is not passed on to the person's other nodes.** The
  format of a signed revocation exists (`src/record.rs`) and nothing sends
  it. A person must revoke on every one of their nodes. A stolen own node
  stays trusted by each peer until each of them revokes it.
- **W3. A trusted peer has no rate limit.** The limit of section 4.7 is for
  unknown nodes that try to pair. A trusted peer can send messages without
  end until somebody revokes it by hand. Each is at most 16 KiB, and they
  are handed to the application without a limit on how many it keeps.
- **W4. Messages that wait are unencrypted in `outbox.json`.** Their text is
  on disk in the clear, protected by the file mode only, which does not
  keep out another program of the same person.

Evidence:

1. Simulated networks only. No byte has travelled between two processes,
   let alone two computers. This is hypothesis N1 of
   [frontier.md](../frontier.md), "supported on a simulated network only".
2. One runner. Every test so far ran on one hosted CI machine.
3. No evidence about address translation. Whether two nodes behind home
   routers reach each other directly is not measured. Published figures
   disagree: about 70 % in the one peer-reviewed measurement
   (https://arxiv.org/abs/2604.12484), about 90 % by vendors' own accounts.
   A relay is always needed for the rest. Hypothesis N6 is the measurement;
   the project has no machines for it.
4. The tests being written with network namespaces (N3) will show simulated
   routers on one runner. They will not show home routers.
5. "Three independently operated computers", the brief's criterion for
   phase 1, cannot be met with what the project has. The
   [roadmap](tur-network-roadmap.md), section 5, says what it would take.
6. No run on the present head commit is cited (section 10.2).
7. The simulation restarts nodes only between steps. The crash that repeats
   a message (section 7) is known from reading the code, and no test
   exercises it.

Security, beyond W1 to W4:

8. No connection is encrypted or authenticated yet, because there is no
   transport. The core believes the shell about who is at the other end. If
   the shell is ever wrong, every check above it is worthless.
9. No audit, of this code or of the planned transport. The transport's
   maker mentions no third-party audit, and had ten advisories from October
   to December 2026, mostly denial of service against relays (evaluation,
   section 2.1).
10. The daemon will run with all the person's rights, outside any sandbox,
    with more than 200 crates behind it. One flaw there gives everything the
    person has.
11. Metadata is visible. A peer sees a node's addresses. A relay sees which
    node talks to which, when and how much. Node identifiers are permanent
    and can be linked. No anonymity is promised.
12. Any program running as the person can read the node key, the
    invitations and the trust list, and change them. The person's account
    is the boundary; nothing narrower exists.
13. The node key is on disk unencrypted. There is no rotation, no backup and
    no way to notice a copy.
14. A stranger can prevent a pairing while an invitation is open (4.5), and
    can learn that an invitation is open.
15. The trust list is not shared between a person's own nodes. Each pairing
    is with one node.
16. A label is free text. A peer can call itself anything, and people read
    labels, not keys.
17. An envelope names no recipient: whoever holds one can show it to anyone.
    An old address record is refused only while a newer one is still held.
18. Refusals, failed pairings and revocations are reported as notices.
    Nothing keeps them. There is no security log.
19. No parser that reads bytes from another node is fuzzed.
20. The offline command line writes the same files a running daemon will
    hold. Once the daemon exists, changes must go through the control
    socket.
21. A clock set far wrong makes a node refuse every address record, and no
    message says "check your clock".

Keys:

22. A lost node key is a lost identity: every peer must pair again.
23. A person's identity across nodes, and recovery, are designed only.
    Losing every node and the paper key will be final.

Dependencies:

24. The transport comes from one company, in one implementation, on its own
    fork of a QUIC library that follows drafts not yet settled. The
    evaluation lists what would make the project change it (section 3.2).
    The boundary between core and shell is the mitigation.
25. The transport's advisories are published on its repository only and are
    not in the database `cargo audit` reads. The component's workflow has no
    check for known vulnerabilities at all.
26. The daemon brings an asynchronous runtime and about 228 crates
    (evaluation's count for the minimal feature set) to a person's computer
    for the first time.
27. Encryption will need a second generation of the cryptographic crates
    the project has reviewed.
28. The WebAssembly runtime had 94 advisories in 2026, seven critical,
    three of them escapes from the sandbox in default settings
    (https://github.com/bytecodealliance/wasmtime/security/advisories).
    That record is the reason for the second, operating-system sandbox,
    which the project has not built anywhere yet.
29. The WebAssembly runtime's licence passes the project's check. Two tasks
    remain, neither a decision: the licence review does not mention the
    exception the check relies on, and the runtime's default features bring
    in a crate under MPL-2.0, which the check refuses, so only the minimal
    feature set can be used (evaluation, section 0.2).
30. Every licence and crate count quoted from the evaluation came from the
    package index, not from Cargo. CI must confirm each before a crate is
    adopted.

Scope:

31. No groups (6.4). No discovery of people. No names beyond local ones.
32. No content, site or hosting code is committed. Section 4.12 is a
    decision.
33. No encryption of stored content. Until there is, a host can read what
    it holds.
34. No quota exists in code for storage, bandwidth or processor.
35. Nothing in the image. No unit, no Settings page, no tool for P@x.
36. P@x has no route to a per-user daemon today (question 9).
37. Not tested on real hardware, on battery, on a metered connection, or
    with the computer asleep.
38. No measurement of speed, memory or bandwidth exists.
39. Every item in ADR-0030 that is marked planned or designed is exactly
    that.
40. The legal position of relaying or hosting for other people has not been
    put to a lawyer. The evaluation's appendix lists eight questions for
    one.

---

## 11. Open questions for the owner

Each has options and a recommendation. None is decided by this document.

1. **Is the foundation accepted?** ADR-0030 proposes trust circles first.
   Options: (a) accept; (b) open network first; (c) wait.
   *Recommendation: (a).* It is the only form with evidence of adoption, and
   it does not close the way to (b).

2. **Who runs a relay, and when?** Options: (a) nobody: local network and
   direct addresses only; (b) each person or group runs their own and names
   it in settings; (c) the project runs one.
   *Recommendation: (b), with (a) as the default.* Not (c) before a lawyer
   has answered whether running a public relay makes the project a service
   provider, and before the transport has an audit.

3. **The transport and the asynchronous runtime.** Options: (a) iroh 1.7.0
   with minimal features, confined to `tur-networkd`; (b) a plain QUIC
   library with our own relay, for local networks and relayed connections
   only; (c) libp2p.
   *Recommendation: (a)*, with the five conditions of the evaluation that
   would change it (its section 3.2), and tokio allowed in the daemon's workspace only.

4. **When are the four weaknesses of the committed core repaired?**
   W1 to W4 of section 10.3. The threat model calls W2 overdue at stage 1
   and W3 overdue at stage 2. Options: (a) all four before any daemon is
   used between two real computers; (b) W1 and W2 before that, W3 before a
   node is paired with another person's node, W4 with protected key
   storage; (c) leave them to the later steps they touch.
   *Recommendation: (b).* W1 is question 10. W2 needs only that the
   existing signed revocation is sent to own nodes. W4 gains little until a
   key can be kept where another program of the person cannot read it.

5. **New cryptographic dependencies for encryption** (`x25519-dalek`,
   `hpke`, a second generation of the reviewed crates). Options: (a) accept
   them with the encryption decision record; (b) wait until the reviewed
   crates move up.
   *Recommendation: (a).*

6. **Where the node key is kept.** Options: (a) a file of mode 0600, as
   today; (b) the desktop's password store, as P@x's key; (c) sealed by the
   TPM or systemd credentials.
   *Recommendation: (a) for stage 1.* A daemon cannot wait for a password
   store to be unlocked, and (b) protects no better against the person's
   other programs. (c) belongs to the system-wide node.

7. **An always-on node.** A user unit stops when the person logs out.
   Options: (a) accept that; (b) an explicit switch that keeps the person's
   daemon running after logout; (c) a system service.
   *Recommendation: (a) now, (b) when hosting exists, (c) only with its own
   decision record.*

8. **The listening port and the firewall.** Options: (a) outgoing
   connections and a relay only, no firewall change; (b) the person opens a
   port by hand; (c) a TUR firewall zone changed through polkit.
   *Recommendation: (a) as the default.* (c) is the project's first
   firewall change and first polkit action of a service, and belongs with
   question 7 (c).

9. **P@x's route to the daemon.** P@x may ask a service only through a
   socket under `/run/tur/`; a per-user daemon's socket is elsewhere.
   Options: (a) allow the person's runtime directory in the `request`
   adapter, by an amendment to ADR-0027; (b) the daemon also offers a
   read-only socket under `/run/tur/`; (c) no P@x tools until D-Bus.
   *Recommendation: (a), for read-only tools only.*

10. **Should a pairing wait for the six digits?** Today both trust lists
    are written first. With an `own-node` invitation, whoever holds a stolen
    ticket would receive the addresses of the person's peers until revoked.
    Options: (a) keep; (b) an `own-node` pairing gives nothing until the
    person confirms the digits on the inviting node; (c) the same for every
    pairing.
    *Recommendation: (b) at least, decided before the daemon is used
    outside tests.* This would change the code of section 4.5. The threat
    model asks for more before public participation: a commitment, so that
    the digits cannot be matched by trying keys (its section 7, item 9).

11. **The Settings page: title and address.** Addresses are permanent.
    Options: (a) title "TUR Network", address `tur.network`; (b) title "TUR
    Network", address `tur.nodes`, keeping `tur.network` free for network
    connections, which TUR leaves to System Settings today.
    *Recommendation: (b).* Never "Devices".

12. **Machines for evidence from real networks.** Options: (a) stay with
    CI; (b) three computers of the owner on three different networks, one of
    them reachable from the internet for a relay; (c) add one computer of
    another person.
    *Recommendation: (b) for stage 1, then (c) for stage 2.* (b) shows real
    networks. Only (c) shows independent operation.

13. **Legal questions.** Options: (a) before any code is used between two
    different people; (b) before the project runs any server or any node
    hosts for a stranger.
    *Recommendation: (b).* Stage 1 is one person's computers.

14. **Mining.** Options: (a) not offered; (b) offered later as an opt-in
    task class under the consent rules of 9.3.
    *Recommendation: (a).* The facts are in 9.3.

15. **The public claim.** Nothing goes on the breakthroughs page without the
    owner's decision. Options: (a) after stage 1 works between real
    computers on different networks; (b) earlier, as "in the lab".
    *Recommendation: (a).*

16. **A person's identity.** Today a person is "the nodes I paired as my
    own". A signed list of a person's nodes is designed. Options: (a) build
    it before encrypted storage, which needs to know whose keys to wrap to;
    (b) build it first, before the daemon is used.
    *Recommendation: (a).* It is also the lasting answer to weakness W2. Sending
    the existing signed revocation between own nodes does not have to wait
    for it.
