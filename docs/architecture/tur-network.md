<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network

**Status, 23 December 2026:** the core, a daemon with a real transport, sites
with copies on other nodes, and a gateway for browsers are written and pass
their tests in CI. The tests ran on a simulated network, between daemons in one
process on the loopback interface, and between daemons in network namespaces
with simulated routers on one runner. A ledger for names that everybody shares,
which is a separate proposal, is carried by the daemon and ran in both places too.
**Sealed sites**, which hosts keep and cannot read, are an experiment for test data
only: they ran in one process, not behind routers, and no cryptographer has read
them. **Nothing has run between two real
computers or across a real network**, and nothing is in the image. Decision:
[ADR-0030](../adr/0030-tur-network.md) (Proposed). Every statement below is
labelled as one of: **implemented** (code is committed, and a CI run is named),
**written, not yet run**, **designed** (decided, no code), **not planned**, or an
**open question**.

- Code: `services/tur-network/` (the core) and `services/tur-networkd/` (the
  daemon) on branch `feat/tur-networkd`. This document describes commit
  `f56ae4f`; what it says about names (4.18) describes `05d20af`, and about sealed
  sites (4.17) `4f5d763`. File names without a component are relative to
  `services/tur-network/`.
- Proof: workflow `exp-network` (section 10). The daemon with everything in it:
  run 51234066928, with the ledger of names run 51255306781, and with
  sealed sites as well run 51368267157. The core with everything in it: run
  51369887810, red for formatting only. Simulated routers: run 51234890429, and with
  names run 51265837835.
- Components' own references: [core](../../services/tur-network/README.md),
  [daemon](../../services/tur-networkd/README.md),
  [router experiment](../../services/tur-networkd/tests/nat/README.md).
- What the project had before: [assessment](../reports/tur-network-assessment.md).
- Why each technology: [technology evaluation](../reports/tur-network-technology-evaluation.md).
- What can go wrong: [threat model](tur-network-threat-model.md).
- What comes next: [roadmap](tur-network-roadmap.md).
- The hypotheses, their kill criteria and what came out: [frontier.md](../frontier.md).
- Names that everybody shares, a separate proposal: [tur-names.md](tur-names.md).
- Sealed sites, and a person above their nodes: [private data](tur-network-private-data.md),
  accepted for its stage 1 in [ADR-0032](../adr/0032-tur-network-private-data.md).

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
| 1. Own nodes | The computers of one person | Pairing by that person, role `own-node` | Implemented; tested on one runner only |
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
- Not a blockchain, a token or a currency. A ledger is proposed for one thing
  only, names that everybody shares, in a record of its own
  ([ADR-0031](../adr/0031-tur-names.md)). Nothing in this document needs it.
- Not an anonymity system. A peer sees a node's addresses, and a relay sees
  who talks to whom.
- Not a replacement for the web. Browsers, HTTP and ordinary hosting stay.

### 1.4 Status, to the day

The levels of evidence are those of the [roadmap](tur-network-roadmap.md):
**E1** whole nodes on a simulated network in one process; **E2** daemons over
real QUIC on the loopback interface; **E3** daemons in network namespaces with
simulated routers. All of it on single hosted runners.

| Area | State | Evidence or reason |
|---|---|---|
| Node identity (Ed25519), key file | **Implemented** | `src/identity.rs`; run 51228353618 |
| Signed statements (the envelope) | **Implemented** | `src/envelope.rs`; same run |
| Address records, the address book | **Implemented**, E1 to E3 | `src/record.rs` |
| Trust list, roles, failure domains | **Implemented** | `src/trust.rs`, `schemas/network-trust.schema.json` |
| Pairing that waits for the person | **Implemented**, E1 to E3 | `src/pairing.rs`; runs 51228353618, 51234066928, 51234890429 |
| Revocation passed on to the person's own nodes | **Implemented**, E1 and E2 | `src/revocation.rs` |
| Signed grants | Format **implemented**; **not used** | `src/record.rs` |
| Frames, protocol names, opening a stream, admission | **Implemented**, E1 to E3 | `src/wire.rs`, `src/admission.rs` |
| Limits for strangers and budgets for trusted nodes | **Implemented**, E1 | `src/admission.rs`, `src/budget.rs` |
| Messages delivered once, within the limits of section 7 | **Implemented**, E1 to E3 | `src/message.rs` |
| Reconnection | **Implemented**, E1 to E3 | `src/backoff.rs`, `src/node.rs` |
| Content by its hash, the store | **Implemented**, E1 to E3 | `src/content.rs`, `src/blobstore.rs` |
| Sites, their history, withdrawal, packages | **Implemented**; publish and fetch E1 to E3, the rest E1 and E2 | `src/site.rs`, `src/package.rs`, `src/fetch.rs` |
| Copies on other nodes, audits | **Implemented**, E1 and E2 | `src/hosting.rs` |
| The daemon `tur-networkd` on iroh 1.7.0 | **Implemented**, E2 and E3 | `services/tur-networkd/`; run 51234066928 |
| The control socket and its command line | **Implemented**, E2 and E3 | `services/tur-networkd/src/control.rs` |
| Loopback gateway for browsers | **Implemented**, E2 and E3, with an HTTP client written for the tests. **No browser has opened a site** | `services/tur-networkd/src/gateway.rs` |
| Direct connections through simulated routers, fallback to a relay of our own | **Implemented**, E3 | Runs 51225103517, 51227722689, 51234890429, 51263296689, 51265837835 |
| Discovery on the local network, or anywhere beyond exchanged addresses | **Not implemented**. The setting `lan_discovery` has no effect | |
| systemd unit | **Not written** | |
| A person's identity as a signed list of their nodes; recovery | **Designed** | |
| Encryption of stored content: sealed sites, stage 1 | An **experiment, implemented**, test data only. E1 and E2, in one process. Not E3. **No cryptographer has read it** | 4.17; [private data](tur-network-private-data.md); runs 51369887810, 51368267157 |
| Encryption: a person's key, wrapped keys, recovery, a lock for key files (stages 2 to 4) | **Designed** | Stage 3 needs a new dependency |
| Synchronisation of shared data | **Designed** | |
| Compute (sandboxed WebAssembly) | **Designed** | |
| AI: a whole request sent to a trusted peer | **Designed** | |
| Settings page, D-Bus interface, P@x tools | **Designed** | The desktop has no page for it |
| The SDK | **Designed** | A library over the control socket, later |
| Names that everybody shares: a ledger, carried by the daemon, shown by the gateway | An **experiment, implemented**, off by default. E1 to E3, the last in one run | [tur-names.md](tur-names.md); runs 51267422379, 51255306781, 51265837835 |
| Anything in the OS image | **Nothing** | Not before a decision record is accepted |
| Real networks, real hardware, independent machines | **Not run** | The project has CI runners only |
| Token, credit with value | **Not planned** | Section 9 |
| A marketplace with strangers | **Not planned** | Section 9 |
| Cryptocurrency mining | **Not planned**; the decision is the owner's | Section 9 |
| One model split across the internet; open training on home machines; strangers' GPU code; reliance on trusted hardware | **Not planned** | Section 9 |

---

## 2. The pillars and where each lives

| Pillar | Responsibility | Where it lives | State |
|---|---|---|---|
| **TUR OS** | The computer itself: hardware, applications, sandboxing, local AI, updates, recovery | The existing project | Unchanged by this work. No existing component is modified |
| **TUR Network** | Identity of a node, pairing, trust, admission, connections, messages, addresses | `tur-network` (the core, a library and an offline command line) and `tur-networkd` (the daemon around it) | Implemented; one runner only |
| **TUR Identity** | Who a node is; later, who a person is and which nodes are theirs; site publishers | Part of the core: `src/identity.rs`, `src/site.rs` | Node key and site key implemented. A person's signed list of nodes, and recovery: designed |
| **TUR Storage** | Content by its hash, sites, hosting for others, audits, sealed sites | In the core, with a store kept by the daemon | Implemented. Open sites are not encrypted. Sealed sites are an experiment |
| **TUR Compute** | Running a sandboxed task for a trusted peer and checking the result | A separate short-lived child process started by the daemon | Designed, not started |
| **TUR SDK** | One interface for applications: identity, network, storage, compute | First the control socket; later a library over it | Socket implemented; library designed |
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

`tur-networkd` is the shell. It owns the sockets, the files and the clock, and
wraps the core in a real transport. One task, the *actor*, owns the node and
does one thing at a time; connections, browsers and clients of the control
socket talk to it through queues.

Three consequences:

1. The protocol logic is tested on a simulated network, in milliseconds,
   with faults that are hard to produce on a real one.
2. The transport can be replaced without touching the protocol.
3. The transport's large asynchronous dependency tree stays out of the
   core's lockfile. The core depends on `serde`, `serde_json`, `clap`,
   `ring`, `zeroize` and `tur-core`, and what those need (`Cargo.toml`);
   content, sites and hosting added none. The daemon's tree has 242
   packages, as Cargo listed them in run 51234066928, and 243 with the ledger of
   names (run 51255306781).

### 3.2 Components

```mermaid
flowchart TB
    subgraph SESSION["The person's session · everything here runs as the person"]
        CLI["tur-network command line<br/>offline commands · implemented"]
        CTLCLI["tur-networkd command line<br/>asks the running daemon · implemented"]
        SET["Settings page<br/>designed"]
        PAX["P@x, read-only tools<br/>designed"]
        APPS["Applications, through the SDK<br/>designed"]
        WEB["Web browser"]
    end

    subgraph DAEMON["tur-networkd · the person starts it by hand today · implemented"]
        CTL["Control socket, JSON lines<br/>implemented"]
        GW["Loopback gateway for sites<br/>implemented"]
        CORE["tur-network core<br/>no sockets, clock or randomness<br/>implemented"]
        TR["Transport, iroh 1.7.0<br/>implemented"]
    end

    STATE[("State directory, mode 0700<br/>keys, trust list, invitations, address book,<br/>outbox, inbox, sites, blobs, settings")]
    OWN["My other nodes"]
    PEERS["Peers I paired with"]
    RELAY["A relay named in my settings<br/>optional · sees no content"]

    CLI --> STATE
    CTLCLI --> CTL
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

| Enum | Values |
|---|---|
| `Event` | `Tick { jitter, random }`, `Command(..)`, `Connected { peer, path }`, `ConnectFailed { peer }`, `Disconnected { peer }`, `StreamOpened { stream, remote, protocol, by_remote, token }`, `OpenFailed { token }`, `Frame { stream, body }`, `StreamClosed { stream }` |
| `Command`: nodes | `CreateInvitation { secret, role, abilities, label, confirm, lifetime }`, `ConfirmPairing { peer }`, `RejectPairing { peer }`, `Join { ticket, role }`, `SendMessage { id, to, body }`, `RevokePeer { peer }`, `SetPeer { peer, abilities, domain }`, `SetEnabled(bool)`, `SetAddresses { hints }` |
| `Command`: sites | `PublishedSite { envelope }`, `SetReplication { site, copies }`, `FetchSite { site, from }`, `WithdrawSite { envelope }`, `UnpinSite { site }`, `SetHosting { enabled, quota_bytes, per_peer_bytes }` |
| `Action` | `Connect { peer, hints }`, `OpenStream { peer, protocol, token }`, `SendFrame { stream, body }`, `CloseStream { stream }`, `CloseConnection { peer }`, `Persist(StateFile)`, `Deliver(Message)`, `Notify(Notice)` |
| `Notice`: nodes | `InvitationCreated`, `PairingWaiting { peer, label, role, short_code }`, `Paired`, `PairingFailed { peer, code }`, `Refused { peer, code }`, `CommandRefused { code }`, `MessageAcknowledged`, `Revoked { peer }`, `RevokedByOwnNode { peer, by, own_node }`, `RevocationDelivered { peer, subject, applied }` |
| `Notice`: sites | `SiteFetched`, `SiteUpdated`, `SiteFetchFailed`, `SiteHosted`, `SiteWithdrawn { site, seq_after, kept }`, `SiteUnpinned`, `HostingChanged { site, asked, answered }`, `Equivocation { site, seq }`, `StoreFailed { code }` |

`Tick` brings 32 random bytes, because the core draws none itself: which blobs
an audit asks for, and the number in each question, come from them.

### 3.4 Process and security boundaries

| Boundary | Rule | State |
|---|---|---|
| Root | **Nothing of TUR Network runs as root.** Not the daemon, not the gateway, not a compute task | Rule of ADR-0030 |
| The daemon | A per-user daemon. It refuses to run as root unless told so for a test. A user unit, started only when participation is switched on, is **not written**: today the person starts it by hand | Daemon implemented; unit not written |
| The node key | An Ed25519 seed in `node-key.json`, mode 0600, in the person's state directory. Read by the daemon and by the command line, both running as the person. Never printed, never sent, never replaced. A file that its group or others can open is refused | Implemented (`src/identity.rs`) |
| Invitation secrets | In `invitations.json`, mode 0600. A ticket is shown once, to the person who created it | Implemented |
| A site's key | A separate Ed25519 key in `sites/<site>.key`, mode 0600, so that a site can move to another node. It cannot be replaced: whoever copies it can publish in the site's name for ever | Implemented (`src/site.rs`) |
| A person's key and recovery key | Designed. Not present in any form today | Designed |
| The control socket | Carries requests of the person's own programs and the answers. It carries tickets, which are secrets, so it is the person's alone: mode 0600 in a directory only they can enter. It never carries the node key | Implemented (`tur-networkd/src/control.rs`) |
| The network | Carries only what section 4 lists: frames of eight protocols, between nodes the transport has authenticated by their keys | Implemented |
| P@x | Reads and explains. It never pairs, shares, hosts, spends or loosens a limit | Rule of ADR-0030; no tool exists yet |
| Remote work | A compute task runs in a short-lived child process inside two sandboxes: the WebAssembly runtime and an operating-system sandbox | Designed |
| The gateway | Off unless started with `--gateway`. Loopback only; one origin for each site; the `Host` header is checked exactly. **Every user and program of the computer can read the sites through it** | Implemented (`tur-networkd/src/gateway.rs`) |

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
            P["Get exactly what their abilities allow.<br/>Pairing gives connect and message; the person adds<br/>blob-fetch or blob-store. Within a budget.<br/>Receive my own address record only."]
            subgraph OWNZONE["Own nodes · role own-node · paired by me"]
                O["The same abilities, ten times the budget, and more:<br/>they exchange the address records of my<br/>other trusted nodes, and tell each other<br/>whom I revoked."]
                ME["This node"]
            end
        end
    end
    REV["Revoked · remembered as revoked<br/>Gets nothing, at once, and is not told why"]
```

A role says whose computer the other node is. An ability says what it may
do. The two are separate: a peer and an own node may hold the same
abilities. The role changes three things in the code: the address exchange of
section 4.9, whose revocations are believed (4.12), and the size of the budget
(4.13).

---

## 4. Protocol reference

Everything in this section is taken from the code at `f56ae4f` and is
**implemented**. Section 10.2 says which tests ran where. Nothing of it has been
released, so no node in the world depends on the present form, and a message was
added to a protocol without a new version number while it was written.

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

The transport of the daemon also names an endpoint by its Ed25519 public key,
so the transport's peer identity and the node identifier are the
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
| variable | The kind: `a` to `z`, `0` to `9` and `-` only. Not empty |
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

Files: `src/record.rs`, `src/site.rs`.

| Kind | Statement | Used by the node |
|---|---|---|
| `address-record` | Where a node can be reached, said by the node itself | Yes (4.9) |
| `revocation` | The end of trust: `issuer`, `subject`, `at`. Valid whatever the clock says | Yes, between a person's own nodes (4.12) |
| `site-record` | One version of a site, signed by the site's key | Yes (4.15) |
| `site-withdrawal` | Versions of a site are withdrawn, signed by the site's key | Yes (4.15) |
| `grant` | Permission one node gives another: `issuer`, `subject`, `abilities`, `not_before`, `not_after`, `nonce` | No. Format only |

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

Abilities (`Ability`): `connect`, `message`, `blob-fetch` (may fetch what this
node keeps), `blob-store` (may ask this node to keep a site) and `seal-keys` (an own
node is given the read keys of the sealed sites published here). `sync` and
`compute-run` are reserved names that nothing implements. Pairing gives
`connect` and `message`; the person adds the others to a peer by hand.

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
- Whoever sees the ticket can present it until it is used or expires. That
  alone gives no trust (4.5), unless the invitation was made without
  confirmation. It is given to the other person by a way the two trust: on paper, by telephone, as a
  QR code.
- The default lifetime is 10 minutes (`src/cli.rs`); the longest is one day.

### 4.5 Pairing: it waits for the person

File: `src/pairing.rs`, driven by `src/node.rs`. Protocol `tur/pair/1`.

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
    B->>A: request with proof and B's label
    Note over A: the proof matches an open invitation, which is spent from now on
    A-->>B: waiting with proof and A's label
    A-->>PA: B waits, its label, six digits
    B-->>PB: waiting for A, six digits
    PA-->PB: compare the six digits and the name
    Note over A,B: nobody trusts anybody yet
    alt Person A confirms
        PA->>A: confirm
        Note over A: B enters A's trust list and is written to disk
        A-->>B: accept with proof
        Note over B: A enters B's trust list
    else Person A rejects, or ten minutes pass
        A-->>B: reject
        Note over A,B: nobody is trusted, the ticket stays spent
    end
```

The proofs are HMAC-SHA256 with the 16-byte secret as the key:

| Proof | Context, then a zero byte, then | Order of the two public keys |
|---|---|---|
| Request, from the joiner | `tur-network/pair/1/request` | inviter, joiner |
| Waiting, from the inviter | `tur-network/pair/1/waiting` | as the acceptance |
| Acceptance, from the inviter | `tur-network/pair/1/accept` | joiner, inviter |
| Short code, on both sides | `tur-network/pair/1/sas`. The first four bytes of the result, as a big-endian number, modulo 1,000,000, written with six digits | inviter, joiner |

Each proof is 64 hexadecimal digits and is compared in constant time. A
request is good for these two nodes only. Because the inviter's answers use
other contexts, a request cannot be sent back as an answer, nor a "waiting" be
passed off as an acceptance.

The messages:

```json
{"v":1,"proof":"<64 hex>","label":"<what the joiner calls itself>"}
{"type":"waiting","v":1,"proof":"<64 hex>","label":"<what the inviter calls itself>"}
{"type":"accept","v":1,"proof":"<64 hex>","label":"<what the inviter calls itself>"}
{"type":"reject","v":1,"code":"TUR-NETWORK-PAIR-007"}
```

Rules:

- An invitation is used once. The first right proof spends it, whatever the
  person then decides. A second node with the same ticket is refused, also
  while the first one waits.
- The inviter's person decides. The joiner's person has decided by using the
  ticket; there is no second confirmation on that side.
- It waits until the invitation expires, and at most ten minutes. The waiting
  is in memory only: a restart of the inviting node ends it.
- A joiner that loses its connection comes back with the same proof and goes on
  waiting. If the person confirmed meanwhile, the pairing is completed then.
- The inviter trusts, and writes that down, before it sends the acceptance. If
  the connection breaks exactly there and the joiner never returns, one side
  trusts and the other does not. A new invitation repairs it.
- An invitation made with `--no-confirm` trusts whoever uses the ticket first,
  at once. That is for set-ups that nobody attends.
- A wrong proof counts against **every** open invitation, because nothing in
  it says which one was meant. The third makes an invitation void.
- A refusal always carries the same code. The precise reason stays on the
  inviter's computer.
- The joiner's entry for the inviter gets the role the joining person chose,
  and the abilities `connect` and `message`. The inviter's entry for the
  joiner gets what the invitation said.
- A node that was revoked comes back only one way: the person on this
  computer pairs with that very node again. Nothing the other node does leads
  there.
- A label is cleaned on receipt: control characters are dropped, and it is
  cut to 64 characters.

Tested on the simulated network (run 51228353618):
`a_confirmed_pairing_makes_both_trust_with_the_same_code`,
`a_rejected_pairing_trusts_nobody_and_spends_the_ticket`,
`a_pairing_nobody_confirms_ends_after_ten_minutes`,
`a_thief_who_joins_first_can_be_rejected_and_the_rightful_joiner_needs_a_new_ticket`,
`a_restart_of_the_inviter_ends_a_pairing_that_waits`,
`a_joiner_that_loses_its_connection_goes_on_waiting`,
`an_invitation_without_confirmation_pairs_at_once`. With whole daemons:
`a_person_decides_who_is_trusted` (run 51234066928). In network namespaces: one
confirmed pairing for each pair of nodes, and one rejected (phases P2 and P2b,
run 51234890429).

Known limits:

- **A person can confirm without comparing.** Then whoever used the ticket is
  trusted. No program can prevent that.
- **The digits carry no commitment.** Somebody who holds the ticket and
  stands between the two people can try keys until both sides show the same
  six digits. The comparison catches a mistake and a hurried thief. It does not
  stop a determined one. Question 5 of section 11.
- **Denial of pairing.** A stranger who can reach the node while an
  invitation is open can spend its three attempts. A thief with the ticket can
  spend it. The result is that no pairing happens, never a wrong one unless the
  person confirms it.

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

| The other node is | `tur/pair/1` | `tur/ping/1`, `tur/addr/1`, `tur/site/1`, `tur/revoke/1`, `tur/key/1` | `tur/msg/1` | `tur/blob/1` | `tur/host/1` | anything else |
|---|---|---|---|---|---|---|
| unknown | only while an invitation is open, there is room in the trust list, and within the rate limit | no | no | no | no | no |
| trusted | while an invitation is open | with `connect` | with `connect` and `message` | with `connect` and `blob-fetch` | with `connect` and `blob-store` | no |
| revoked | no | no | no | no | no | no |

Three protocols look closer after that. `tur/site/1` answers questions about a
site only to a node with `blob-fetch`; anybody else is told `unknown`.
`tur/revoke/1` acts only on what an own node says (4.12). `tur/key/1` gives a read key
only for a site that is published here, and only to its readers and to own nodes with
`seal-keys` (4.17).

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
answers a ping. It never sends one itself.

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

### 4.12 Revocation between a person's own nodes

File: `src/revocation.rs`. Protocol `tur/revoke/1`.

Revoking always works at once on the node where the person does it (4.11). That
node also signs a revocation and gives it to every other node of role `own-node`,
at once or when it is connected next. The statement waits in
`revocations.json` until each has answered:

```json
{"id":"<identifier of the envelope>","applied":true}
```

- A revocation is believed only if it is **signed by, and comes from,** a node
  that is in the receiver's own trust list as an own node. One from anybody else
  changes nothing and is reported (`TUR-NETWORK-PEER-009`).
- It is not passed on by the receiver. A person with three nodes relies on the
  revoking node meeting each of the other two.
- An old one does not undo a new pairing: a revocation older than the entry it
  is about is ignored, with ten minutes of allowance for clocks
  (`TUR-NETWORK-PEER-010`).
- A node that is told it was itself revoked drops nobody. It tells its person.
- A revoked **peer of another person** is not told anything, and that person's
  other nodes learn of it only from their own.

**A stolen own node can revoke the others first.** No node can tell which of two
has the thief. What the design gives is visibility: every node that drops another
node of the same person says so prominently (`RevokedByOwnNode`). The person
settles it at a computer they have in their hands. To prevent it would take a
key that ranks above the nodes; that is the signed list of a person's nodes
(question 16), which does not exist.

Tested on the simulated network:
`a_revocation_reaches_a_connected_node_of_the_same_person_at_once`,
`a_revocation_waits_for_a_node_that_is_away_and_survives_a_restart`,
`a_stolen_node_that_revokes_first_is_believed_and_the_person_is_told`,
`a_revocation_by_another_person_changes_nothing_and_is_reported`,
`an_old_revocation_does_not_undo_a_new_pairing`. With daemons:
`a_revocation_reaches_the_persons_other_computer`.

### 4.13 Budgets for trusted nodes

File: `src/budget.rs`. A trusted node of another person may do this much. An own
node gets ten times as much.

| Setting | Default | Above it |
|---|---|---|
| `peer_messages_per_minute` | 120 | The message is not acknowledged, so it comes again later. Nothing is lost |
| `peer_streams_per_protocol` | 4 at once | The stream is refused |
| `peer_blob_bytes_per_hour` | 4 GiB | The blob is said to be `missing` |
| `peer_site_questions_per_minute` | 1,200 | The stream is closed. Offers and audit questions count as well |

The person is told once in each window. Windows are fixed, so a node can use two
budgets within a short time, at the end of one window and the beginning of the
next. Pings, address records and revocations are not counted here. The transport
has limits of its own (5.4). Four tests in `tests/simulated_budgets.rs` cover
this; with real connections only the ordinary case ran.

### 4.14 Content

Files: `src/content.rs`, `src/blobstore.rs`. Protocol `tur/blob/1`.

- A **content identifier** is one byte that names the algorithm (1 is SHA-256)
  and the 32 bytes of the hash. Its text form is the letter `b` and 53
  characters of base32. The byte is there so that another hash can be added
  without changing a format. The evaluation recommended another hash; both sides
  are in its section 0.3 and in [ADR-0030](../adr/0030-tur-network.md).
- A file is cut into chunks of 256 KiB. Its **file manifest** is
  `{"v":1,"size":…,"chunk_size":262144,"chunks":["b…"]}`. At most 4,096 chunks,
  so at most 1 GiB.
- A directory is a **tree manifest**:
  `{"v":1,"entries":[{"path":"index.html","file":"b…","size":…,"media_type":…}]}`,
  sorted by path. At most 4,096 files and 1 MiB of manifest; 16 GiB in all.
  Paths are relative, at most 1,024 bytes, with none of the forms that lead out
  of a directory.
- Chunks have a fixed size because lengths survive encryption, and chunk
  boundaries that depend on content would say something about a file that is
  otherwise unreadable.

The node that opens the stream asks:

```json
{"type":"want","id":"b…"}
{"type":"have","id":"b…","len":262144}      then one frame with exactly those bytes
{"type":"missing","id":"b…"}
```

A node hands out only what one of its pins leads to: a site it published,
fetched, imported or hosts, and has not seen withdrawn. Whoever asks checks each
blob against its identifier before it keeps it. So a host cannot pass off wrong
bytes. It can say `missing`, and it can be slow.

A fetch asks every connected node it trusts that may have the content, or one
the person names; at most four blobs are under way at each. A source that sent
three wrong blobs is not asked again for that fetch. A search that finds nobody
is given up after ten minutes, a download that makes no progress after three
hours. **A fetch is not remembered across a restart.** What it stored stays until
the next clean-up and is not fetched twice if the fetch is asked for again
before that.

### 4.15 Sites

File: `src/site.rs`. Protocol `tur/site/1`.

A site is an Ed25519 key of its own and a chain of signed, numbered records. Its
identifier is the public key, written as the letter `s` and 52 characters. A
record (`site-record`):

| Field | Meaning |
|---|---|
| `site` | The identifier. The signer must be this key |
| `seq` | The number of the version, one more than the last |
| `published_at` | Unix time, as the publisher says |
| `root` | The content identifier of the tree manifest |
| `title` | At most 80 characters |
| `previous` | The hash of the record before it |

- **Everything follows from the identifier.** The signature leads to the record,
  the record to the tree manifest, that to the files and the chunks. No word of
  a host is needed for what the content *is*.
- **Two records with one number are equivocation.** The first one held is kept,
  the second is refused, and the person is told (`Equivocation`,
  `TUR-NETWORK-SITE-010`). A next record that names another predecessor is
  refused as well (`-SITE-012`). If numbers were skipped, the link between cannot
  be checked, and the earlier history is dropped.
- A record with a lower number than one already held is never taken.
- **Freshness is not proved.** A host that holds back the newest record looks
  like a host that has not heard of it.
- The last 256 records are kept.
- A **withdrawal** (`site-withdrawal`: `site`, `seq_after`, `at`) says that the
  versions up to a number are withdrawn. An honest node gives them to nobody any
  more, deletes a copy it only hosted, and **keeps** a copy its person fetched or
  imported, marked as withdrawn, until that person removes it. A publisher
  therefore cannot delete what a reader has.
- **A lost or stolen site key is final.** There is no way to replace it. A thief
  can publish new versions, and nodes that follow the site take them. A reader
  who wants to keep a version for certain exports it.
- A **site package** is a directory with the records and the blobs, to carry on
  any medium. It can be checked from the site identifier alone and has no key
  inside (`tur-network site export`, `site import`).
- Names for sites are **local names** chosen by the person ("petnames"). They are
  never sent. Names that everybody shares are a separate proposal (4.18).

Messages, asked by the node that opened the stream:

| Message | Answer |
|---|---|
| `{"type":"latest","site":"s…"}` | `{"type":"record","record":<envelope>}` or `{"type":"unknown"}` |
| `{"type":"providers","site":"s…"}` | `{"type":"providers","nodes":[…]}`: this node if it has the site; the hosts it knows only if the asker is an own node |
| `{"type":"announce","record":<envelope>}` | none |
| `{"type":"withdraw","withdrawal":<envelope>}` | none |

A node that follows a site asks for a newer version when it connects and once an
hour.

### 4.16 Hosting: copies on other nodes

File: `src/hosting.rs`. Protocol `tur/host/1`.

A node hosts nothing for anyone until its person switches hosting on and sets two
limits, one in all and one for each peer. For a copy, two people each allow one
thing: the publisher gives the host `blob-fetch`, and the host gives the
publisher `blob-store`. The host **pulls**; nobody sends it bytes it did not ask
for. The five hosting models of the brief (personal, peer distributed, community,
commercial, hybrid) are one mechanism: who agreed to hold the content.

What happens when a site is published, copied to three hosts, and the publisher
leaves:

```mermaid
sequenceDiagram
    participant P as Publisher node
    participant H as Each of three hosts
    participant R as Fifth node, a reader

    Note over P: chunk the files, build manifests, sign site record number n
    Note over P: the person asks for three copies
    P->>H: tur/host/1 offer, site record n and its size
    Note over H: is hosting on, has P the ability blob-store, is there room
    H-->>P: accept, or refuse with TUR-NETWORK-HOST-003
    H->>P: tur/blob/1 want, manifests first, then the chunks it lacks
    P-->>H: have, and the bytes
    Note over H: each blob is checked against its identifier before it is kept
    H-->>P: stored, with the root
    P->>H: challenge, a content identifier and a fresh random number, up to 8 of them
    H-->>P: proof, the hash of that number and the blob
    Note over P: answered counts this host, if its failure domain is not counted yet
    Note over P: the publisher stops for good
    R->>H: tur/site/1 latest, to a host that R is paired with
    H-->>R: site record n, signed by the site key
    Note over R: check the signature, the number and the link to the record before
    R->>H: tur/blob/1 want, manifests, then chunks
    H-->>R: have, and the bytes
    Note over R: each blob is checked, whichever host sent it
```

The reader is a node that at least one host trusts and has given `blob-fetch`. A
stranger cannot fetch. In the test with daemons the reader is paired with one
host and fetches everything from it; on the simulated network it is paired with
two.

**"Asked" and "answered".** The person asks for a number of copies, at most 32.
The node shows two numbers, for example "3 asked, 2 answered". *Answered* is
exactly this: the number of hosts that passed an audit **of the newest version**
within the last 24 hours, and whose last audit did not fail, where hosts that the
person labelled with the same failure domain count once. A host without a label
counts as a place of its own. The publisher's own copy is shown apart and never
counted.

**An audit** happens once an hour. The publisher draws up to 8 random blobs of
the site, or takes all if there are fewer, at most 4 MiB together, and asks for
each the SHA-256 of a fresh random number followed by the blob. All have to be
answered within a minute. The first audit after a version was stored, or after a
failed one, includes the tree manifest. While a host is being asked, the publisher
does not give it those blobs.

| Then | What the node does |
|---|---|
| An audit fails | The host stops counting at once |
| The host says it lost a blob | It is offered the site again after 10 minutes, and repairs itself |
| Three audits fail in a row | The host is given up, another suitable one is asked, and this one is left alone for a day |
| An offer is refused | The host is asked again after an hour |
| A new version | The host keeps the old one complete until the new one is. Only what is *new* has to fit within its limits (`TUR-NETWORK-HOST-006` if not) |

**What an answered audit shows:** at that moment the host could read those blobs.
**What it cannot show,** and no audit of this kind can:

- that the host keeps a copy of its own. It may have fetched the bytes from
  another holder just then, so two hosts may share one copy;
- that two hosts are two computers, two disks or two places. The failure domain is
  the person's own label, and is only as right as that person;
- that the copy will be there tomorrow, or that a part that was not asked for is
  there today. A host that lost 1 % of a large site passes about 92 % of the
  audits, and is found within a day of 24 audits with a probability of about 85 %;
- that the host will serve anybody but the auditor.

The technology evaluation gives the sources (part 2 C).

### 4.17 Deletion, and encryption

**Deletion.** Removing the pin and collecting deletes the local copy. Hosts
delete a hosted copy when an honest withdrawal reaches them. Public content that
somebody already copied cannot be recalled. For private content the only firm
deletion is destroying the key.

**Encryption of stored content.** There are two kinds of site.

**Open sites are not encrypted. Every host can read what it holds**, and so can
anybody who can read its disk.

**Sealed sites** are encrypted on the publisher's node: files, paths, title. They are
stage 1 of [private data](tur-network-private-data.md), **implemented as an experiment
and for test data only**, until a cryptographer has read its sections 5 and 6. Files:
`src/seal.rs`, `src/sealed.rs`, `src/sealkeys.rs`, `src/node/sites/sealed.rs`, and
`services/tur-networkd/src/sealed.rs`. In short:

- Each chunk has a key that is derived from the chunk and a secret of the publisher.
  The chunk keys are in the manifest, and a **read key** for each epoch opens that.
  Everything is made with `ring`, so there is no new dependency. The construction is the
  project's own.
- **A host has no key and is sent none.** It fetches, counts and answers audits from lists
  of ciphertext. It still sees the size of the site, about how many files there are and
  how large in steps of the padding, which chunks are equal between versions of one site,
  when and how much changes, and who fetches.
- **A reader gets the key from the publisher's node** over `tur/key/1`, if the person
  named it or it is an own node with `seal-keys`, and only if it has `sealed_keys` on. A
  key can be printed.
- **Taking a reader away takes nothing back.** It keeps what it fetched, and can read what
  stays the same in later versions.
- A key is a plain file on every node that reads. Whoever has that node has the site.
- The gateway answers for a sealed site as for one it does not know.
- A site is sealed from its first version or never.

*Shown* in one process on one runner: runs 51369887810 (the core, 302 tests) and
51368267157 (daemons, 144 tests). *Not shown:* two computers, routers, a browser, speed, or
that the construction is sound. A person's key, keys wrapped for readers, recovery and a
lock for the key files are **designed**. This replaces the earlier design of this section,
with a random key for each file and HPKE.

### 4.18 Names

A site identifier is 53 characters that nobody remembers. There are three kinds
of name, and only the first is part of TUR Network:

| Kind | Who agrees on it | State |
|---|---|---|
| A local name ("petname") | Nobody. It means something on one computer | **Implemented** (`tur-network site name`) |
| A claim in the DNS, shown as "claimed by example.org" | Whoever controls that DNS name | **Designed**, no code |
| A name in the name ledger, the same for everybody who follows that ledger | A fixed group of witnesses, chosen by whoever set the ledger up | **Implemented as an experiment**, off by default: E1 (run 51267422379, commit `545dcf1`), E2, in one process (run 51255306781, commit `05d20af`), and E3, once (run 51265837835, commit `07674d5`). No ledger exists outside the tests |

The ledger is described in [tur-names.md](tur-names.md), proposed in
[ADR-0031](../adr/0031-tur-names.md), and what is known about systems of this kind
is in the [naming evaluation](../reports/tur-names-evaluation.md). A node that
never hears of it loses nothing described in this document.

What it adds to the daemon, only if that is started with `--names-ledger`:

- a second protocol name on the same endpoint, `tur/ledger/1`. It is not a stream of
  4.7: neither the trust list nor the admission table is asked. A follower opens it to
  the witnesses it was told about. Only a witness accepts it, **also from strangers**,
  with limits of its own;
- with `--names-witness`, the role of a witness, if the node's key is in the ledger's
  first document. Without a record of its votes it is silent for 66 epochs; `names
  witness-init`, the only one of these commands that needs no daemon, says that it never
  voted;
- the control methods and commands `names …`, and the directory `names/` in the state
  directory;
- in the gateway, `http://<name>.localhost:<port>/` beside the address by identifier.
  A name has two labels or more. If the ledger was not confirmed lately, the answer is
  503.

The [daemon's README](../../services/tur-networkd/README.md#names) has the details and
the limits.

### 4.19 Error codes

File: `src/codes.rs`. The core has 99 codes in nine topics, each with a title,
severity, detection, user message, technical explanation and recovery action:
`TUR-NETWORK-NODE` (13: identity, settings, saved data), `-PEER` (14: trust,
admission, budgets, revocation), `-PAIR` (12), `-WIRE` (10: frames and signed
statements), `-MSG` (5), `-BLOB` (9), `-SITE` (20), `-HOST` (6) and `-SEAL` (10:
sealed sites).
`tur-network codes --json` prints them. The daemon adds 28:
`TUR-NETWORK-DAEMON-001` to `-008`, `TUR-NETWORK-CTRL-001` to `-006` (the last: what
cannot be undone was not confirmed) and
`TUR-NETWORK-NAMES-001` to `-014` (`services/tur-networkd/src/errors.rs`). The
ledger has a family of its own, `TUR-NAMES-*`, with 78.

Another node is only ever told three of them: `-PEER-008` when a stream is
refused, `-PAIR-007` when a pairing is, and `-HOST-003` when an offer is. The
reason stays here.

---

## 5. Developer interfaces

### 5.1 The offline command line, `tur-network`

**Implemented** (`src/cli.rs`, `src/cli/sites.rs`; ten tests in `tests/cli.rs`).
Every command works on the files of the state directory and on nothing else. No
command contacts another computer. A command that changes something takes a lock,
and is refused while a daemon runs on the same state (`TUR-NETWORK-NODE-013`).

| Command | What it does |
|---|---|
| `identity init`, `identity show` | Creates the key pair, which is never replaced; prints the node identifier and its fingerprint |
| `invite create --role own-node\|peer [--label NAME] [--minutes N] [--no-confirm]` | Creates an invitation and prints its ticket, once. `N` is 1 to 1440, default 10 |
| `ticket inspect TICKET` | Shows who made a ticket and until when it is valid |
| `trust list` | Lists trusted and revoked nodes |
| `trust set NODE [--abilities …] [--domain NAME]` | What a trusted node may do, and which failure domain it is in |
| `trust revoke NODE` | Revokes a node and signs that for the person's other nodes. It is sent when a daemon runs |
| `site create`, `site publish`, `site list`, `site show`, `site name`, `site cat` | A site of one's own, on this computer |
| `site export`, `site import`, `site unpin` | A site as a directory, to carry on a disk |
| `site key export`, `site key import` | The key of a site. It is a secret |
| `store status`, `store gc` | What is stored and why; deletes what nothing needs |
| `settings show`, `settings set NAME VALUE` | The fourteen settings: participation, listening, relays, limits, budgets, hosting, sealed sites |
| `codes` | Prints the error-code registry |

Options for every command: `--state-dir DIR` and `--json`. Exit status: 0 on
success, 1 when a condition with an error code stopped the command, 2 for a
usage error. No command prints the secret key of the node.

An invitation made by this command holds no addresses, because only a running
node knows where it can be reached. To pair two computers, use the daemon's
`invite`.

### 5.2 The state directory

**Implemented** (`src/files.rs`, `README.md`). `--state-dir`, or
`$XDG_STATE_HOME/tur-network`, or `$HOME/.local/state/tur-network`. The
directory is created with mode 0700 and every file with mode 0600.

| File | Content | Secret |
|---|---|---|
| `node-key.json` | The secret key. Never replaced. Refused if its group or others have any access | yes |
| `sites/<site>.key` | The secret key of a site. Never replaced | yes |
| `invitations.json` | Invitations, with the secrets of their tickets | yes |
| `trust.json` | Trusted and revoked nodes (`schemas/network-trust.schema.json`) | no |
| `revocations.json` | Revocations that the person's other nodes have not heard of yet | no |
| `settings.json` | The settings | no |
| `sites.json`, `pins.json`, `replication.json` | Records and local names of sites; what is kept and why; copies asked for and what is known of each host | no |
| `sites/<site>.sealed.json` | Written by the daemon for a sealed site published here: that it is sealed, its title, its directory | private |
| `sealed-keys.json` | The read keys of sealed sites, **not encrypted**. Refused if its group or others have any access | yes |
| `sealed-sites.json` | The sealed sites published here, their epochs and readers | private |
| `blobs/` | The content, each piece named by its hash. **Not encrypted, but for sealed sites** | private |
| `mailbox.jsonl` | Written by the daemon: messages that arrived, at most 10,000 | private |
| `names/` | Written by the daemon, if it follows a ledger of names: the ledger, contacts, operations that wait, and for a witness its votes and proofs against others. One held back shows a name not yet registered | that one, until it is registered |
| `daemon.lock` | Empty. Locked by whatever changes the state | no |
| `address-book.json` | Signed address records of trusted nodes | no, but it says where the person's nodes and peers are |
| `outbox.json` | Messages that wait to be acknowledged, with their text | private |
| `inbox.json` | Identifiers of delivered messages | no |

Each file is written to a temporary file, synchronised and renamed. A file
that is not understood stops the program; it is never treated as empty.

### 5.3 The control socket, and the command line for it

**Implemented** (`services/tur-networkd/src/control.rs`, which is the reference).
A Unix socket, by default `$XDG_RUNTIME_DIR/tur-network/control.sock`, mode 0600
in a directory of mode 0700. One JSON object on each line; at most 256 KiB a
line, 32 clients, 16 of them subscribers.

```json
{"v":1,"id":7,"method":"send","params":{"to":"…","body":"Hello"}}
{"v":1,"id":7,"ok":true,"result":{"message_id":"…"}}
{"v":1,"id":7,"ok":false,"code":"TUR-NETWORK-PEER-001","message":"…"}
```

| Methods | For |
|---|---|
| `status`, `enable`, `disable`, `shutdown` | The node |
| `invite`, `join`, `pairings`, `confirm`, `reject` | Pairing. `pairings` shows the six digits |
| `peers`, `peer_set`, `revoke` | Trust |
| `send`, `mailbox` | Messages |
| `hosting`, `hosting_set`, `store` | What is kept for others, and all that is stored |
| `site_create`, `site_publish`, `site_list`, `site_status`, `site_replicate`, `site_fetch`, `site_unpin`, `site_withdraw`, `site_export`, `site_import` | Sites |
| `site_share`, `site_unshare`, `site_rotate`, `site_reseal`, `site_open`, `site_read_key`, `site_read_key_take`, `settings`, `settings_set` | Sealed sites (4.17) |
| `names_…` | The ledger of names, if there is one (4.18) |
| `operations` | Publishing, fetching, exporting and importing answer at once with a number; this tells how they go on |
| `subscribe` | Events, one on each line, from then on |

While participation is off, everything that would need another computer is
refused with `TUR-NETWORK-NODE-009`. While `listen` is off, `invite` and `join`
are refused with `TUR-NETWORK-DAEMON-005`.

The same program, `tur-networkd`, is the command line for the socket. Its
commands are listed in the [daemon's README](../../services/tur-networkd/README.md).
Settings are read when the daemon starts, so `tur-network settings set` is used
while it is stopped.

A D-Bus interface, `org.tur.Network1`, is added when the desktop needs it.

### 5.4 The transport

**Implemented** (`services/tur-networkd/src/transport.rs`, `src/links.rs`). iroh
1.7.0 with minimal features: QUIC, in which each side proves its node key.

- One UDP socket, opened only when `enabled` and `listen` are both true. One
  protocol name, `tur/1`; the protocols of section 4 are streams inside it.
- **Nothing of the maker's is contacted.** The preset without default servers is
  used; the public name servers iroh falls back to are switched off, and no
  router is asked to forward a port. A unit test,
  `nothing_here_uses_a_server_that_is_not_in_the_settings`, reads the source for
  it; the router experiment captured the packets (section 10.3).
- Relays come from the person's settings only. A relay that another node names is
  used only if it is in the settings here too. `run --relay-ca FILE` accepts the
  certificate of a relay of one's own. The shipped program has no switch that
  accepts any certificate; a step of the experiment searches the built program for
  one.
- Every trusted node is told **all** addresses of this one, also those on the
  local network. That is how two computers in one house find each other without a
  server, and it tells a peer elsewhere how that network is numbered.
- Limits: 32 streams that the other side opened, for each connection; at most
  1 MiB waits to be written before the next question is read, 8 MiB as a hard
  bound; 30 seconds without progress when writing; `max_peers` + 8 connections, 8
  of them with nodes that are not trusted.

### 5.5 The gateway: sites in a browser

**Implemented** (`services/tur-networkd/src/gateway.rs`, which has the exact
rules). `tur-networkd run --gateway 127.0.0.1:PORT` serves
`http://<site id>.localhost:<port>/`. It is off without that option.

| Rule | Why |
|---|---|
| It starts on a loopback address only (`TUR-NETWORK-DAEMON-007` otherwise) | No other computer reaches it directly |
| The `Host` line has to be exactly `<site id>.localhost`, with the gateway's own port if one is given. Anything else gets 421, also an IP address | A page elsewhere can point its own name at this computer (DNS rebinding). It cannot change the name the browser sends |
| Each site has a host name, so an origin, of its own | Sites cannot read each other's pages, cookies or storage |
| Only sites the person published, fetched or imported, in the newest version. Not what is kept for others, not what was withdrawn | The person never chose to read the rest |
| A path is looked up in the site's manifest, never in the file system | No path leads out of the site |
| Every blob is read whole and compared with its identifier before a byte of it is sent | A damaged store gives an error or a broken download, never wrong bytes |
| `GET` and `HEAD` only; at most 8 KiB and 50 lines of request, 10 seconds to send it, 64 connections | It is a small parser with nothing in it to change |
| The content type is chosen by the file's ending, with `nosniff`; the publisher's claim is not used | |
| `Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'` | A page may load from its own site only |

What follows from the last row: scripts and styles **inside** the HTML do not run,
and neither does WebAssembly. Many existing sites need a change before they work
here.

**There is no password. Every user and every program of this computer can read
the sites through the gateway.** `Range` is not supported, so one cannot skip in a
long video. The browser has to know that names below `localhost` are this
computer, and not every browser does. The tests speak to the gateway with an HTTP
client of their own; no browser has been used.

### 5.6 The SDK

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
| `Tur::connect()` | Open the control socket of the person's daemon | Socket: implemented |
| `tur.identity()` | The node identifier and the sites; later the person's identity | Node and sites: implemented |
| `tur.network()` | Peers, pairing, messages | Implemented |
| `storage.publish(file)` | Publish a site, ask for copies. A single file outside a site has no command of its own | Sites: implemented |
| `compute.submit(workload)` | Hand a WebAssembly task to trusted peers and collect checked results | Designed |

So the SDK is a library over the socket, not a second implementation. A
program in any language that can write JSON to a Unix socket can use the
node, which is also how another operating system's client would be built:
the wire protocols of section 4 are the reference, and the socket is the
local interface.

The brief's example is asynchronous Rust. The project's Rust on a person's
computer has no asynchronous runtime outside this daemon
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
**I** implemented, tested on one runner only; **D** designed; **N** does not
exist and is not designed.

### 6.1 "A researcher submits a scientific simulation"

| Step | What happens | State |
|---|---|---|
| 1 | The researcher's node and the workers' nodes are paired. Each worker's entry has the ability `compute-run` | Pairing **I**; the ability is a reserved name |
| 2 | The task is a WebAssembly core module with its input, both stored as content | **I** (content), **D** (task format) |
| 3 | The researcher's node asks its trusted peers which of them will take work. No global search | **D** |
| 4 | Each worker's person has chosen a mode. Manual comes first: the person approves each task | **D**; no screen exists |
| 5 | The worker fetches module and input by identifier and checks them | **I** for sites, **D** for a task |
| 6 | The task runs in a short-lived child process: the WebAssembly runtime inside an operating-system sandbox, with a fuel budget and a wall-clock limit | **D**; the project has no seccomp, Landlock or cgroup limits yet |
| 7 | Two workers chosen by the requester commit to their results, then reveal. On a mismatch a third runs it. About one task in ten has a known answer | **D** |
| 8 | Results come back as content | **D** |

What does not fit at all: a simulation written as native code, with a GPU
or with message passing between workers. Version 1 is processor-only,
deterministic WebAssembly without system access. "The network identifies
suitable nodes" among strangers is not planned. For batch science on
volunteers' computers a mature system exists; the evaluation's advice is to
run its stock client as a separate process, not to rebuild it.

### 6.2 "A user publishes an application"

| Step | What happens | State |
|---|---|---|
| 1 | The person creates a site key | **I** |
| 2 | The files are cut into chunks; manifests and a tree manifest are built | **I** |
| 3 | Site record number *n* is signed | **I** |
| 4 | The person's own nodes and peers who agreed to host pull it and check it | **I** |
| 5 | A reader's node asks the nodes it trusts for the site, checks the record and fetches the chunks from any of them | **I** |
| 6 | The reader opens `http://<site id>.localhost:<port>/` in a browser | **I**, tested without a browser |
| 7 | The reader gives the site a local name | **I**, on the offline command line only |

What is missing against the brief's sentence: the reader must be paired with
a node that holds the site. In stages 1 and 2 nobody else can fetch it. And
an "application" is a static site in version 1: pages and scripts in files of their
own. The gateway's security policy does not let client-side WebAssembly run
(5.5). A backend is a later step (client-side code first,
then shared data through sync, then handlers on hosts, which is deferred).

### 6.3 "A person stores important information"

| Step | What happens | State |
|---|---|---|
| 1 | The file is encrypted on the person's node | **I** as a sealed site, for test data only |
| 2 | The ciphertext is cut into chunks and addressed | **I** |
| 3 | The person's own nodes, and peers who switched hosting on, pull and keep it | **I** |
| 4 | Hosts are audited. The person sees how many answered lately, counted by failure domain | **I** (audit, `site status`), **D** (dashboard) |
| 5 | The site's read key reaches the person's other nodes and chosen people | **I** from the publisher's node, over a connection. **D** wrapped and stored with the site |
| 6 | If a node is lost, another own node still has the key; a paper key is the next resort | **I** for reading, if another node had the key or it was printed. **D** the person's paper key |
| 7 | Deleting: unpin, ask hosts to withdraw, or destroy the key | **I** on this node. Nobody can check that another node destroyed its key |

What is kept as an open site on a peer's node can be read by that peer. A sealed site
is meant to end that, and nobody from outside has checked that it does. **So for now
private data still belongs on own nodes only.**

### 6.4 "A community builds its own network services"

| Step | What happens | State |
|---|---|---|
| 1 | Members pair their nodes | **I**, but pairwise: twenty members need many pairings |
| 2 | The community runs its own relay and its members name it in their settings | **I** in the node; the project ships no relay. The one in the tests is built from the transport maker's relay library |
| 3 | Members who want to host switch hosting on; the community's site is held by them | **I**, each publisher and host paired |
| 4 | Members' nodes exchange messages | **I** |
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
| **Working offline** | A node's state is on its own disk. Messages written while the peer is away wait in the outbox and are sent when it returns. **Implemented** | |
| **Messages** | At-least-once sending, and the receiver hands each message to the application once. A restart of either side loses nothing that waits and repeats nothing that was delivered. **Implemented**; tests `messages_arrive_exactly_once_in_both_directions`, `messages_wait_for_a_node_that_is_cut_off`, `a_restart_loses_nothing_that_waits`, `a_restart_repeats_nothing_whose_acknowledgement_was_lost` | Three limits in the code. (1) The hand-over to the application comes before the record of it is written, so a crash between the two repeats a message rather than losing it. (2) The receiver remembers 4,096 identifiers; a message sent again after that many newer ones would be delivered again. (3) A message that cannot be sent is kept until its peer is revoked; there is no expiry and no notice of "not delivered" |
| **Order of messages** | Between two nodes, the order of writing, as long as streams are reliable and ordered and no budget is exceeded. Asserted on the simulated network and in the router experiment | A message held back by a budget can arrive after a later one. No order across different senders |
| **Content** | Integrity: every chunk is checked against its identifier, whichever node sent it; a site record is checked against the site key and its place in the chain. **Implemented** | Availability. Content addressing is not storage. A file is retrievable only while a node that holds it can be reached. Nothing is permanent |
| **Replicas** | The number shown is that of hosts that *answered* an audit of the newest version in the last 24 hours, by failure domain (4.16). **Implemented** | That each host has a copy of its own; that the hosts are independent machines; that the copies will be there tomorrow |
| **Sites** | A reader never accepts a record with a lower number than one it holds, nor two records with one number. **Implemented** | Freshness. A host that withholds the newest record cannot be told from a host that has not received it, unless another host has it |
| **Sync** | Eventual consistency only: nodes that have received the same changes show the same state. **Designed** | Strong or global consistency. Transactions across nodes. Erasing history: the planned engine keeps it |
| **Deletion** | The local copy; a signed request to hosts. **Implemented**. Destroying a read key on one node: **implemented** for sealed sites | Recalling public content that somebody copied. A withdrawal does not delete what a reader fetched for themselves |
| **Compute results** | "Detects faults and lone cheaters". **Designed** | Proof. Two workers who agree to lie, or one bug in the same runtime on both, are not caught |
| **Privacy** | Content is readable only by the two ends of a connection (TLS 1.3 in the transport; **implemented**). Who my peers are is told to my own nodes only (**implemented**). What is stored is **not** encrypted, but for sealed sites, which are an experiment (4.17) | Hiding what a host of a sealed site still sees: sizes, times, who fetches. Hiding addresses from peers. Hiding from a relay who talks to whom and how much. Anonymity |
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
| Personal user | Participation on; paired with own nodes | Implemented, on the command line |
| Website publisher | Has one or more site keys | Implemented, on the command line |
| Storage provider | Hosting on, with a quota and a list of whom to host for | Implemented, on the command line |
| Compute provider | Accepts tasks from chosen peers, in manual mode first | Designed |
| AI inference provider | Lets chosen peers send whole requests to a local model | Designed |
| AI training contributor, research supporter | Experiments only (section 9) | Not planned as a product |
| Application developer | Uses the control socket and later the SDK | Socket implemented; SDK designed |
| Community infrastructure operator | Runs a relay and an always-on node for a group | A node can use a relay from its settings; groups not designed |
| Commercial infrastructure provider | The same software. The project's licence does not permit business use (`LICENSE.md`), so this role needs the owner's decision before it means anything | Open |

### 8.4 The dashboard

| Part | Shows | Source |
|---|---|---|
| This computer | Fingerprint, full identifier on request, participation on or off | Core |
| Connections | Each trusted node: name, role, connected or not, direct or relayed, last seen | Core (`PeerLink`, `PathKind`) |
| Pairing | Create an invitation (ticket as text and QR code); use a ticket; the six digits | Core |
| Sites | My sites, their newest record, which hosts were asked and which answered lately | Core and socket (`site_status`) |
| Hosting | Whom I host for, how much, my quota | Core and socket (`hosting`) |
| Storage of my own | What is stored and why | Core and socket (`store`) |
| Compute, AI | Tasks run for others and by others; limits | Designed |
| Accounting | What I gave and what I used: displayed, not enforced, not traded | Designed |
| Security events | Refusals, failed pairings, revocations, with their codes | Core and socket (`subscribe`). Nothing keeps them |
| Diagnostics | Why a peer is not reachable, in the two-layer form every TUR error uses | Core codes; the daemon says direct or relayed. No page explains more |

### 8.5 Defaults that protect the owner

- Participation off. Listening off. Local-network discovery off. No relay.
  (**Implemented** as the defaults of `src/settings.rs`.)
- Hosting off, with quotas to set before it does anything. (**Implemented**.)
  Compute off. AI sharing off. (Designed.)
- Nothing of the person's files is shared by pairing. Pairing gives
  `connect` and `message` and nothing else.
- Nobody is trusted because of a ticket alone, unless the invitation says so
  (**implemented**).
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

### 9.1 No token, no credit with value, and one ledger for names only

**The position of [ADR-0030](../adr/0030-tur-network.md)** (P9, option F.1).
The brief itself says a token "is not a
prerequisite". The evaluation found that tokens bring speculators and
reward farms before users, and that a credit which passes from one holder
to another becomes a regulated thing.

**One exception is proposed, for names.** The owner's third brief asks for names
that everybody shares, that can be transferred, and that no administrator
controls. Strangers can then want the same name at the same moment, and an offer
can be accepted and withdrawn at the same moment. Both need one agreed order of
events, and that is what a ledger is for. [ADR-0031](../adr/0031-tur-names.md)
proposes one for names and for nothing else. It has no token, no fee and no
payment, and nothing in this document depends on it. It exists as an experiment that is
off by default (4.18). If ADR-0031 is refused, the
position above stands without an exception.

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

There is nothing to install. The components are not in the image, and there is
no unit that starts the daemon. Both programs exist as source on the branch and
are built only by CI. Whoever has them built can follow "Two daemons by hand" in
the [daemon's README](../../services/tur-networkd/README.md). In short, on each
computer: `tur-network identity init`; switch `enabled` and `listen` on; start
`tur-networkd run`. Then `invite` on one, `join` on the other, compare the six
digits, `confirm`. A relay is needed if neither can reach the other directly, and
it is one that the person or somebody they know runs.

### 10.2 Testing, and what ran

Nothing is compiled on a development machine (ADR-0005). Two workflows compile
and test the components: **`rust`**, on a pull request that changes them, and
**`exp-network`**, started by hand, one run at a time, which is what every number
here comes from. It is not counted by `gate`.

`exp-network` takes a *scope*: `check`, for one *component* (`tur-network`,
`tur-networkd` or `tur-names`), or `nat`, the router experiment. A check run does the lockfile and formatting, Clippy with warnings as
errors, the tests, the doc tests, and a verdict. It fails unless everything passed
**as committed**, and uploads its evidence either way:

| File | Content |
|---|---|
| `verdict.txt` | The commit, the outcome of each step, and the `test result:` lines. Read this first |
| `clippy.txt`, `test.txt`, `doctest.txt` | The tools' output |
| `tree-licences.txt` | Every crate in the tree with its licence |
| `Cargo.lock`, `rustfmt.patch` | Only if what was committed was missing, stale or not formatted |
| `metadata.txt`, `rustfmt-errors.txt` | What Cargo and rustfmt said while those were computed |

The runs of 23 December 2026:

| Run | Commit | What | Result |
|---|---|---|---|
| 51214114849 | `2b914c3` | The core, first compile | Clippy clean, 113 tests passed. Red: no lockfile yet, formatting |
| 51220317564 | `4f05180` | The daemon, first compile | Clippy clean, 46 tests passed (38 unit, 7 loopback, 1 relay). Red: lockfile, formatting |
| 51222103905 | `6ec10a1` | The core with content, sites and hosting | Clippy clean, 177 tests passed. Red: formatting |
| 51224145037 | `373a786` | The daemon with a relay's own certificate | Clippy clean, 48 tests passed. Red: formatting |
| 51225103517 | `893f36f` | Router experiment, first run | One of nine phases failed, on one packet of the harness itself (10.3) |
| 51227722689 | `6309266` | Router experiment, harness corrected | Every phase ran, every assertion held |
| 51228353618 | `7007a04` | The core with confirmed pairing, revocation, budgets, stricter audits | Clippy clean, 214 tests passed. Red: formatting |
| 51232858259 | `75f3748` | The daemon with that core, sites and the gateway | 90 tests passed. Red: Clippy (one unused import), formatting |
| 51234066928 | `f56ae4f` | The same, repaired | **Green as committed**: Clippy, formatting, lockfile, 90 tests |
| 51234890429 | `f56ae4f` | Router experiment with confirmed pairing, a rejected pairing and a site | Every phase ran, every assertion held |
| 51238729662 | `bd8b2b5` | The ledger of names, first compile | 183 of 184 tests passed; the failure was in the test's preparation. Red also: lockfile, formatting |
| 51242381003 | `35a3fe6` | The ledger with expiry, the guard and other keys | 214 of 215 passed; the test expected another refusal than the right one |
| 51244674312 | `8c07e40` | The same, repaired | 222 tests passed. Red: Clippy (one line in a test), formatting |
| 51245346235 | `12aedd4` | The same, repaired | **Green as committed**: 222 tests |
| 51247989544 | `49dabe9` | The daemon carrying the ledger | Red: did not compile its tests, so none ran; Clippy |
| 51249210086 | `a0d2296` | The same, repaired | **Green as committed**: Clippy, formatting, lockfile, 119 tests |
| 51252540147 | `65eb308` | The daemon with an exported state, versions that names show, and proofs on the disk | Clippy clean, 123 tests passed. Red: formatting |
| 51253287492 | `fef50d1` | The ledger with trading schedules and the silence of a witness that lost its store | Clippy clean, 233 tests passed. Red: formatting |
| 51267422379 | `545dcf1` | The same, formatted | **Green as committed**: 233 tests |
| 51255306781 | `05d20af` | The daemon with that ledger and `names witness-init` | **Green as committed**: Clippy, formatting, lockfile, 129 tests |
| 51263296689 | `05d20af` | Router experiment with names (P10, P10b) | Red: P10 broke off in its first step through a mistake in the harness. Every other phase held |
| 51265837835 | `07674d5` | The same, harness corrected | Every phase ran, every assertion held |
| 51355800700 | `ca1d094` | The core with sealed sites, first compile | Clippy clean, 294 tests passed. Red: formatting |
| 51361624617 | `565ec95` | The daemon with sealed sites, first compile | Clippy clean, 142 of 143 tests passed, the six with sealed sites among them. Red: `a_node_that_is_cut_off_says_so`, an older test about names; formatting |
| 51368267157 | `4f5d763` | The same, after a second reading and with an explicit unlock of the state directory | **Green as committed**: Clippy, formatting, lockfile, 144 tests |
| 51369887810 | `4f5d763` | The core at that commit | Clippy clean, 302 tests passed. Red: formatting |

The 214 tests of the core are 158 unit tests, 10 of the command line, 24 whole
nodes on a simulated network, 4 of budgets, 15 of sites, and 3 against the schema.
The 90 of the daemon are 73 unit tests, 7 with whole daemons on loopback, 1 with a
relay, 9 with sites. The 129 are 100 unit tests, the same 17 with whole daemons, and 12
with the ledger of names. What those 12 and the ledger's own 233 show is in
[tur-names.md](tur-names.md), section 10.

With sealed sites the core has 302: 213 unit tests, 12 of the command line, 24, 4, 15 and 3
as before, and 31 with sealed sites on a simulated network. The daemon has 144: 109 unit
tests, the same 17 with whole daemons, 13 with the ledger, and 5 with sealed sites. One of
the 13 is about a sealed site too.

**One gap.** No run of the core's own checks is green as committed. The last one
wanted formatting only, commit `17c7933` is exactly that patch, and no run has it.

**The failure in 51361624617** said only that a daemon "ended at once". The likely reason
is a race in giving back the lock of the state directory. That was changed, and the test
passed once afterwards, which does not prove the reason.

What the simulated tests and the tests with daemons show:

| Test | Where | What it shows |
|---|---|---|
| `messages_arrive_exactly_once_in_both_directions`, `a_restart_loses_nothing_that_waits`, `a_restart_repeats_nothing_whose_acknowledgement_was_lost` | core | Delivery, within the limits of section 7 |
| `nodes_that_never_paired_open_nothing_to_each_other`, `a_revoked_node_is_out_at_once_and_is_not_told_why` | core | Default deny |
| the seven pairing tests of 4.5, the five revocation tests of 4.12, four of budgets | core | W1, W2, W3 of 10.4 |
| `a_site_outlives_the_computer_of_its_publisher` | core | Three hosts; the links to the publisher are cut before the reader exists; the reader is paired with two of the hosts |
| `a_host_that_lies_is_found_out_and_replaced`, `a_host_repairs_what_its_disk_has_lost`, `two_copies_in_one_place_count_as_one`, `the_first_audit_asks_for_the_manifest_and_every_answer_is_needed` | core | The number of hosts that answered, under faults |
| `a_publisher_that_contradicts_itself_is_reported`, `nothing_is_hosted_without_permission`, `a_host_never_stores_more_than_it_allows`, `a_reader_keeps_a_withdrawn_copy_and_gives_it_to_nobody` | core | Sites and hosting, their refusals |
| `tests/loopback.rs`, seven scenarios | daemon | Three daemons over real QUIC: pairing, messages, restart on another port, revocation |
| `two_nodes_meet_at_the_relay_of_their_settings` | daemon | A relay, and no direct address |
| `a_site_outlives_the_computer_that_published_it` | daemon | Five daemons: one publisher, three hosts in three labelled domains, one reader paired with **one** of the hosts. The publisher is stopped for good; the reader then fetches by identifier from that host, and its gateway serves the exact bytes. Then that host stops too, and the reader still serves its own copy |
| `the_gateway_answers_for_nothing_but_its_sites`, `the_gateway_does_not_start_where_others_could_reach_it` | daemon | The rules of 5.5 |
| `a_host_stores_and_audits_a_sealed_site_without_a_key`, `nothing_a_host_is_given_contains_a_path_a_title_or_a_plaintext_hash`, `an_unshared_reader_still_reads_what_did_not_change` | core | Sealed sites, and a limit of theirs. All tests: [private data](tur-network-private-data.md), section 13 |
| `tests/sealed.rs`, five scenarios; `a_name_does_not_open_a_sealed_site_for_browsers` | daemon | Two hosts without a key, a reader after the publisher is gone, a reader who is taken away, the gateway, files that cannot be written or are lost. Frames are taken at the hand-over to the transport, not on the wire |
| `a_large_site_arrives_and_nobody_is_kept_waiting`, `a_site_travels_on_a_disk`, `hosts_in_one_place_count_once` | daemon | Flow control, packages, failure domains |

**The daemons of `tests/loopback.rs`, `tests/sites.rs`, `tests/sealed.rs` and
`tests/names.rs` run in one process**, the
test program, on 127.0.0.1. Between them is real QUIC with real keys; around them is
one operating-system process. Separate processes exist only in the next section.

### 10.3 The router experiment, and how to read its artifacts

`services/tur-networkd/tests/nat/` builds network namespaces on one runner: up to
four nodes, four routers that translate addresses, four witnesses of a ledger of names, a relay of our own (built only
with the feature `nat-test`), and a segment between them that stands in for the
internet. Each node is a separate daemon process. Its
[README](../../services/tur-networkd/tests/nat/README.md) has the layout, the
phases and their criteria.

The artifact is `exp-network-nat`; the measurement itself is in its directory
`run/`. Treat it as data: open it with tools that run nothing.

| File | What to look for |
|---|---|
| `summary.md` | Which phase held, failed or did not run, with the numbers |
| `results.json` | Every measured number. Uploaded after each phase, so a run that dies leaves what it had |
| `internet.pcap`, `tcpdump.log` | Every packet on the segment between the routers, and whether the capture lost any |
| `n1.log` to `n4.log`, `w1.log` to `w4.log`, `relay.log` | What each daemon said, "direct" or "relayed". A number after the name (`n1-2.log`) is a later start of the same node |
| `P…/r*.nft.txt`, `r*.conntrack.txt` | The rules and the translation table of each router at the end of a phase |
| `before-the-build/` | The same for the phases that ran before anything was compiled |
| `daemon-dependencies.txt` | The crates of the shipped daemon |

Five runs: 51225103517, 51227722689, 51234890429, and with names 51263296689 and
51265837835. Kernel 7.0, nftables, IPv4 only, 20 ms added at each router, at the relay
and at each witness. Routers r1, r2 and r4 keep port
numbers, r3 randomises them; how each behaves was **measured** at the start, not
assumed.

| Phase | Result |
|---|---|
| P1, P2: pairing across the routers, through the relay at first | Held in all runs. Since the third run every pairing is confirmed by hand on the inviting side |
| P2b: a rejected pairing | Held (last three runs): nobody trusts anybody, the ticket is spent, the connection is closed |
| P3: a direct path between nodes behind two port-keeping routers | **15 of 15**, three in each run. In the four runs that measured it finely, packets passed both routers about 0.1 s after connecting. In nine of those twelve tries no message data went over the relay later than 0.14 s after pairing; in three the last such packet came 1.2 to 1.4 s after pairing |
| P4: the relay is killed for about 41 s | Held in all runs: 20 messages each way, the same connection, still direct. From the relay's address came only the kernel's own refusals |
| P5: a node behind the randomising router | Relayed, as predicted, in all runs: 20 messages each way, each once, no byte directly between the two routers |
| P5b: a person's second node | Held (last four runs): it learns the address of no node it does not trust, and refuses to send to it. *Not shown:* that the first node had offered that record |
| P6: a daemon killed with `kill -9` and started again | Connected again after 0.5 s in four runs and 4.3 s in one. Messages that waited came once and in order |
| P7: the router's outside address changes | Measured, nothing asserted: messages again after 15.6 to 16.2 s, direct again after 19.7 to 25.9 s, on the same connection |
| P9: a site of 3 files, 2,097,199 bytes | Held (last three runs): fetched in 0.74 s on the direct path and in 1.36 to 1.37 s over the relay, and served by the gateway of each node that fetched it |
| P10: a name changes hands, with four witnesses and three followers | Held in the last run; the one before broke off through the harness. Registered in 6.3 s and transferred in 8.9 s, with epochs of one second and one witness killed before the transfer. With two of four away an operation stayed undecided for 12 s, and nobody reported it. A follower that its router cut off answered 503 under the name once its last confirmation was older than its limit of 15 s. None of its four kill criteria was met ([README](../../services/tur-networkd/tests/nat/README.md#p10-a-name-changes-hands)) |
| P10b: the same nodes without names again | Held (last two runs): connected again after 1.2 and 0.9 s, and no packet to a witness |
| P8: silence | No packet went to any address the experiment did not set up. In the first run this **failed on one packet**: a multicast membership report (IGMP, 54 bytes) that the runner's kernel sent from an address of the harness itself. No daemon had sent it, and it could not leave the machine. The harness now names such packets correctly and switches them off. 5,220, 5,955, 8,868, 12,944 and 24,266 packets were captured, none dropped |

What this is: separate processes, real QUIC, the Linux kernel's own address
translation, one machine. **What it does not show:** real home routers, the
address translation of mobile networks and of providers, two routers in a row, two
nodes behind the same router, IPv6, packet loss, networks that block UDP, clocks
that disagree, or independent machines.

### 10.4 Known limitations

**The four weaknesses of the first core.** The
[threat model](tur-network-threat-model.md) found these at commit `57fd819`. Their
state now:

- **W1. Whoever presented a ticket first was trusted before anyone compared the
  digits. Repaired.** Pairing waits for the inviter's person (4.5). What remains:
  a person who confirms without comparing, invitations made with `--no-confirm`,
  and digits without a commitment.
- **W2. A revocation stayed on one node. Repaired between a person's own nodes**
  (4.12). What remains: it is not forwarded, so the revoking node has to meet each
  of the others; and a stolen own node can revoke first.
- **W3. A trusted peer had no limits. Repaired** with budgets (4.13). What remains:
  fixed windows allow short bursts of twice the budget, and bytes on the wire are
  limited only by the transport's flow control.
- **W4. Messages that wait are unencrypted in `outbox.json`. Not repaired.** It
  waits for a place to keep a key that other programs of the person cannot read.
  The mailbox, open sites and the read keys of sealed ones are unencrypted as well.

Evidence:

1. One runner, always. Not one byte has travelled between two computers.
2. The daemons on loopback share one process (10.2). Hypothesis N2 of
   [frontier.md](../frontier.md) spoke of three processes and a record of every
   contact; that part is covered by the router experiment only, which has a relay.
3. How often two real homes reach each other directly is not measured (N6).
   Published figures disagree: about 70 % in the one peer-reviewed measurement
   (https://arxiv.org/abs/2604.12484), about 90 % by vendors' own accounts.
4. "Three independently operated computers", the brief's criterion for phase 1,
   cannot be met with what the project has. The
   [roadmap](tur-network-roadmap.md), section 5, says what it would take.
5. The core's own checks have not been green as committed (10.2).
6. The crash that repeats a message (section 7) is known from reading the code,
   and no test exercises it.
7. No browser has been used with the gateway.
8. Nothing ran for longer than minutes in real time. "Once an hour" and "24 hours"
   were tested with a clock that the test moves.

The daemon as it is:

9. **It does one thing at a time.** One task owns the node. While it checks a large
   piece of work, everything else of that node waits. Browsers do not: they read
   beside it. No measurement of the delay exists beyond one test that a large site
   keeps nobody waiting for longer than it allows.
10. **Downloads are not resumed.** A fetch that was running when the daemon stopped
    has to be asked for again. Blobs that are there are not fetched twice.
11. **No discovery.** Nodes find each other through tickets and exchanged address
    records. If **both** nodes of a pair move at the same time and have no relay in
    common, they do not find each other again until there is a new ticket.
12. Settings are read at the start, and changed only while the daemon is stopped.
13. Other names for a site, and the export of a site's key, are not available
    through the daemon.
14. No systemd unit, nothing in the image, no Settings page, no tool for P@x. P@x
    has no route to a per-user daemon today (question 9).
15. Messages in the mailbox are kept up to 10,000; there is no notice of a message
    that was never delivered, and no expiry.

The gateway:

16. **Every user and program of the computer can read the sites through it.** On a
    computer with several accounts that includes sites one person fetched
    privately. It is off by default for that reason too.
17. Its security policy stops scripts and styles inside HTML, and WebAssembly. No
    `Range`, no `Date`, no character set in the content type.
18. The browser has to resolve `*.localhost` to this computer by itself.
19. The pages of a site come from its publisher. The browser runs their scripts,
    confined to the site's own origin. A fault in the browser is a fault here.

Sites and copies:

20. **A stolen site key is final**, and so is a lost one. There is no replacement.
21. **An audit cannot show separate copies** (4.16), nor tomorrow's existence.
22. Freshness rests on somebody honest telling the newest record.
23. Equivocation is noticed only by a node that sees both records.
24. **Open sites are not encrypted.** A host, and anybody with its disk, can read what
    it holds. Sealed sites are, by a construction that nobody from outside has read, and
    a node that reads one keeps its key beside it.
25. A withdrawal is a request. A node that is not honest, or never connects again,
    keeps what it has.

Security:

26. The core believes the daemon about who is at the other end. If the daemon is
    ever wrong, every check above it is worthless.
27. **No audit**, of this code or of the transport. The transport's maker mentions
    no third-party audit and had ten advisories from October to December 2026,
    mostly denial of service against relays (evaluation, section 2.1).
28. The daemon runs with all the person's rights, outside any sandbox, with 242
    packages in its tree. One flaw there gives everything the person has.
29. No parser that reads bytes from another node, a browser or a package is fuzzed.
30. Metadata is visible. A peer sees a node's addresses, including those of the
    local network. A relay sees which node talks to which, when and how much. Node
    identifiers are permanent. No anonymity is promised.
31. Any program running as the person can read the keys, the invitations and the
    trust list, change them, and use the control socket.
32. The node key is on disk unencrypted. There is no rotation, no backup and no way
    to notice a copy. A lost node key is a lost identity.
33. A person's identity across nodes, and recovery, are designed only.
34. A stranger can prevent a pairing while an invitation is open (4.5), and can
    learn that one is open.
35. The trust list is not shared between a person's own nodes. Each pairing is with
    one node; only revocations travel.
36. A label is free text. A peer can call itself anything, and people read labels,
    not keys.
37. An envelope names no recipient: whoever holds one can show it to anyone.
38. Refusals, failed pairings and revocations are reported as events. Nothing keeps
    them. There is no security log.
39. A clock set far wrong makes a node refuse every address record, and no message
    says "check your clock".

Dependencies:

40. The transport comes from one company, in one implementation, on its own fork of
    a QUIC library that follows drafts not yet settled. The boundary between core
    and daemon is the mitigation.
41. The transport's advisories are published on its repository only and are not in
    the database `cargo audit` reads. The workflow has no check for known
    vulnerabilities at all.
42. Stage 3 of the encryption will need another cryptographic crate. Stage 1 needed
    none.
43. The WebAssembly runtime planned for compute had 94 advisories in 2026, seven
    critical, three of them escapes from the sandbox in default settings
    (https://github.com/bytecodealliance/wasmtime/security/advisories). That is why
    a second, operating-system sandbox is required, which the project has not built
    anywhere yet. Its licence passes the project's check with the minimal feature
    set only (evaluation, section 0.2).

Names, if a ledger is used, have limits of their own: [tur-names.md](tur-names.md),
section 12, and the [threat model](tur-network-threat-model.md), 4.2.

Scope:

44. No groups (6.4). No discovery of people.
45. Not tested on real hardware, on battery, on a metered connection, or with the
    computer asleep. No measurement of memory or of speed beyond the seconds in
    10.3.
46. The legal position of relaying or hosting for other people has not been put to a
    lawyer. The evaluation's appendix lists eight questions for one; names bring
    eighteen more ([naming evaluation](../reports/tur-names-evaluation.md), 5.9).

---

## 11. Questions

### 11.1 Decided, and where

The numbers are those of this section as it stood on the morning of 23 December
2026. "In code" means that the implementer had to choose; the owner can still
change any of them.

| Was | Question | Outcome |
|---|---|---|
| 4 | When are W1 to W4 repaired? | W1, W2 and W3 were repaired in the core before the daemon used them (runs 51228353618, 51234066928). W4 waits for protected key storage. In code |
| 10 | Should a pairing wait for the six digits? | Yes, every pairing, for both roles, on the inviting side (option c). `--no-confirm` is there for set-ups nobody attends. In code (4.5). The commitment is still open, below as question 5 |
| 3, in part | The transport and the asynchronous runtime | iroh 1.7.0 with minimal features, and tokio, confined to the daemon. In code. The kill criterion of N3 was not met. Whether it is *accepted* is part of question 1 |
| 6, in part | Where the node key is kept | A file of mode 0600. In code, for stage 1 |

### 11.2 Open questions for the owner

Each has options and a recommendation. None is decided by this document. Numbers
that other documents refer to are kept.

1. **Is the foundation accepted?** ADR-0030 proposes trust circles first.
   Options: (a) accept; (b) open network first; (c) wait.
   *Recommendation: (a).* It is the only form with evidence of adoption, it does
   not close the way to (b), and what was built follows it.

2. **Who runs a relay, and when?** Options: (a) nobody: local network and direct
   addresses only; (b) each person or group runs their own and names it in
   settings; (c) the project runs one.
   *Recommendation: (b), with (a) as the default.* The router experiment showed
   what (a) costs: nodes behind a port-randomising router do not connect without
   a relay. Not (c) before a lawyer has answered whether running a public relay
   makes the project a service provider, and before the transport has an audit.

3. **When is the daemon used between real computers?** The repairs that had to come
   first are done. Options: (a) now, between the owner's own computers; (b) after
   the core's checks are green as committed and a unit exists; (c) after an
   external review.
   *Recommendation: (b), for one person's own computers only.* Then (c) before
   other people's.

4. **W4: messages, mailbox and content unencrypted on disk.** Options: (a) leave it
   to the encryption of the whole disk, and say so; (b) wait for protected key
   storage; (c) encrypt with a key in a file beside them.
   *Recommendation: (a) now, (b) later.* (c) protects against nobody who can read
   the files.

5. **New cryptographic dependencies, and a commitment in the pairing digits.**
   *Since ADR-0032:* sealed sites needed no new crate; its stage 3 would add
   `x25519-dalek`. The digits need a commitment so that
   they cannot be matched by trying keys; that needs no new crate, but another
   message. Options: (a) both with the encryption record; (b) the commitment first,
   before the protocol is released.
   *Recommendation: (b).* Nothing is released, so changing `tur/pair/1` costs
   nothing today.

6. **Where the node key is kept later.** Options: (a) the file, as today; (b) the
   desktop's password store; (c) sealed by the TPM or systemd credentials.
   *Recommendation: (a) for stage 1.* (b) protects no better against the person's
   other programs. (c) belongs to the system-wide node.

7. **An always-on node.** A user unit stops when the person logs out. Options: (a)
   accept that; (b) an explicit switch that keeps the person's daemon running after
   logout; (c) a system service.
   *Recommendation: (b), now that hosting exists.* A host that sleeps when its
   person logs out answers no audits. (c) only with its own decision record.

8. **The listening port and the firewall.** Options: (a) outgoing connections and a
   relay only, no firewall change; (b) the person opens a port by hand; (c) a TUR
   firewall zone changed through polkit.
   *Recommendation: (a) as the default.*

9. **P@x's route to the daemon.** P@x may ask a service only through a socket under
   `/run/tur/`; a per-user daemon's socket is elsewhere. Options: (a) allow the
   person's runtime directory in the `request` adapter, by an amendment to
   ADR-0027; (b) the daemon also offers a read-only socket under `/run/tur/`; (c)
   no P@x tools until D-Bus.
   *Recommendation: (a), for read-only tools only.*

10. **Who may read the gateway?** Today every user of the computer can. Options: (a)
    keep, and say so on the switch; (b) a secret in the first address the person
    opens, kept in a cookie for each site; (c) refuse to start on a computer with
    several accounts.
    *Recommendation: (a) for the prototype, (b) before it is in the image.*

11. **The Settings page: title and address.** Addresses are permanent. Options: (a)
    title "TUR Network", address `tur.network`; (b) the same title, address
    `tur.nodes`, keeping `tur.network` free for network connections.
    *Recommendation: (b).* Never "Devices".

12. **Machines for evidence from real networks.** Options: (a) stay with CI; (b)
    three computers of the owner on three different networks, one of them reachable
    from the internet for a relay; (c) add one computer of another person.
    *Recommendation: (b) for stage 1, then (c) for stage 2.* CI has now shown what
    it can. (b) shows real networks. Only (c) shows independent operation.

13. **Legal questions.** Options: (a) before any code is used between two different
    people; (b) before the project runs any server or any node hosts for a
    stranger.
    *Recommendation: (b)* for this document. Names are different: see
    [tur-names.md](tur-names.md), section 11.

14. **Mining.** Options: (a) not offered; (b) offered later as an opt-in task class
    under the consent rules of 9.3.
    *Recommendation: (a).* The facts are in 9.3.

15. **The public claim.** Nothing goes on the breakthroughs page without the owner's
    decision. Options: (a) after stage 1 works between real computers on different
    networks; (b) earlier, as "in the lab".
    *Recommendation: (a).*

16. **A person's identity.** Today a person is "the nodes I paired as my own".
    Options: (a) build the signed list before encrypted storage, which needs to know
    whose keys to wrap to; (b) build it next.
    *Recommendation: (a).* It is also the lasting answer to a stolen own node that
    revokes first (4.12).

17. **Which sites should the gateway be able to show?** Its policy stops inline
    scripts, inline styles and WebAssembly. Options: (a) keep; (b) let a site ask
    for less strict rules, shown to the reader; (c) loosen it for all.
    *Recommendation: (a)* until somebody has a site that needs more. Each site has
    an origin of its own, so (b) would be defensible later.

The questions about names are in [tur-names.md](tur-names.md), section 11.
