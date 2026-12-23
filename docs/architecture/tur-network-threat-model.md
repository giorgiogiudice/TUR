<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network: threat model

Date: 23 December 2026. Design: [tur-network.md](tur-network.md). Decision:
[ADR-0030](../adr/0030-tur-network.md). Evidence about attacks elsewhere:
[technology evaluation](../reports/tur-network-technology-evaluation.md),
section 9 (hard problems) and part 2.

**State of the code this describes.** `services/tur-network/` on branch
`feat/tur-network` at commit 57fd819: a transport-independent core with an
offline command line. File names below without a directory are in its `src/`. It
compiled and passed 113 tests in CI (run 51214114849, on commit 2b914c3; the
commit after it changed only the lockfile and the layout of the code). It opens
no socket. **No program of TUR Network can contact another computer yet**, nothing
is in the OS image, and nothing has run on a real network.

Three words are used strictly:

- **Implemented**: in a committed file, which is named.
- **Designed**: decided, not in committed code. It protects nobody today.
- **None yet**: no defence, or only a statement that one is needed.

A *node* is a computer on TUR Network; a *peer* is another node.

## In short

- The core refuses by default: an unknown node may do nothing but pair, and only
  while an invitation is open.
- Its strongest defence is not a technique but a limit: only nodes a person has
  admitted take part. Most attacks on open networks need open membership.
- What is missing is large. There is no encrypted connection yet, no sandbox, no
  storage quota, no security log, no protected key storage, and no way to tell a
  person's other nodes that a peer has been revoked.
- None of this is fit for strangers. Section 7 lists what must exist first.

## 1. What is protected, and for whom

| What | For whom | Why it matters |
|---|---|---|
| The node key (`node-key.json`) and, later, site keys and content keys | The node's person; everyone who trusts that node | Whoever holds the node key *is* the node |
| The trust list and open invitations (`trust.json`, `invitations.json`) | The person | They decide who gets in; the invitations hold live secrets |
| Message content | Sender and recipient | Private conversation. Messages that wait to be delivered are in `outbox.json`, unencrypted |
| Stored content: a person's own, and what they hold for others | Owner of the content; the host | Confidentiality, integrity and survival for the owner; no unwanted material for the host |
| The machine and its resources: files, processor, disk, bandwidth, electricity | The person who owns it | Taking part must not cost more than was agreed, nor open the machine |
| Who talks to whom, when, from where | Everyone on the network | The list of a person's peers is itself private |
| The person's understanding of what is true: this copy exists, this peer is who it says | The person | A false "3 copies" loses data as surely as a deletion |

## 2. Actors, and what each can do by default

"By default" means a fresh installation: participation off, no relay, no LAN
discovery (`settings.rs`). A node that is off sends nothing and closes
everything (`node.rs`). The table describes a node that has been switched on,
once a transport exists.

| Actor | What it can do | What it cannot do |
|---|---|---|
| **A stranger on the internet** | Try to reach the node's address. While an invitation is open: speak the pairing protocol, and void the invitation with three wrong proofs. Learn whether an invitation is open, because the pairing stream is then accepted. Flood the address | Open any other protocol; learn the person's peers from the node; pair without the secret |
| **A stranger on the same LAN** | The same, more easily. If LAN discovery is switched on (designed): see that a node is here, and its identifier. Forge LAN announcements | Be believed: an announcement will be a hint, and the peer's key must match |
| **The operator of a relay** (designed) | See node identifiers, IP addresses, times and volumes. Delay, drop or refuse traffic | Read or change content, if the transport is encrypted end to end as designed |
| **A trusted peer that turns hostile, or is compromised** | Everything its abilities allow, for as long as it is trusted: connect, send messages without a rate limit, know the node's current addresses. Later: fill the storage it was given, read what was shared with it, keep copies | Use an ability it was not given; learn the node's other peers (unless it is one of the person's *own* nodes); introduce another node |
| **One's own node, stolen or compromised** | All of the above, and: read the key file, hold the node's identity, read the address records of the person's other peers, impersonate the node to everybody who trusts it until **each** of them revokes it | Sign as another node |
| **A malicious host of content** (designed) | Refuse, delete, serve old versions, record who asks for what. Pass audits while sharing one disk with other "hosts" | Pass off wrong bytes as the right ones |
| **A malicious publisher** (designed) | Publish harmful content; sign two different records with one number; withdraw content people rely on | Change what a content identifier means; make a host take content the host did not agree to |
| **A malicious application of the same user** | Read `node-key.json`, `trust.json` and `invitations.json`; edit them; stop the node; later, use the control socket. In effect: be the person | Little. See section 3 |
| **The network path** (provider, Wi-Fi owner, state) | See addresses, times and volumes; block; probe | Read content, once the designed transport exists |

## 3. Trust boundaries

1. **Processes of the same user: not a boundary today.** The key is a file with
   mode 0600 in a directory with mode 0700 (`identity.rs`, `files.rs`). That keeps
   other *users* out. Any program running as the same person can read it. The
   control socket is designed as a Unix socket of that user, so it draws the same
   line. An application in a sandbox without access to these paths is outside; an
   ordinary one is inside. The person's account is the boundary, and the documents
   should never suggest a narrower one.
2. **The node: the boundary that is implemented.** Everything that arrives from
   another node passes one gate (`admission.rs`), strict parsing with size limits
   (`wire.rs`, `envelope.rs`), and a trust list that only the local person changes
   (`trust.rs`). The core has no sockets, files or clock of its own and forbids
   unsafe code (`Cargo.toml`).
3. **The transport: a contract, not yet a fact.** The core believes the program
   around it about *who* is at the other end of a connection. Authentication,
   encryption, and limits on the number of connections and streams are that
   program's duty (`node.rs` states this). If it is wrong, every check above it is
   worthless. The design meets the contract with iroh: QUIC with TLS 1.3, in which
   the node key itself authenticates both sides.
4. **Hosts: outside.** Bytes from a host are checked against a hash, and its word
   counts for nothing (designed). That a host is trusted to take part does not
   mean it is believed.

## 4. Threats

**Today** says what stands against the attack in committed code or in the
design. **Pressing at** is the stage at which the attack matters: 1, a person's
own nodes; 2, trusted peers; 3, public participation, which is not planned
before a further decision record.

| Threat | The attack | Today | Residual risk | Pressing at |
|---|---|---|---|---|
| **Malicious peers** | An admitted node misbehaves: floods, sends malformed data, asks for more than it was given | Implemented: abilities checked on every stream (`admission.rs`); strict parsing, frames of at most 1 MiB (`wire.rs`); messages of at most 16 KiB (`message.rs`); revocation closes its connection at once (`node.rs`) | A trusted peer is not rate-limited. It can send messages without end until it is revoked by hand. What it was given it keeps | 2 |
| **Sybil attacks** | One party makes many identities to outvote, outnumber or surround | Implemented: identities count for nothing until a person admits them (`trust.rs`, `pairing.rs`). Designed: copies counted by owner and location the person labels, not by identity | Closed membership avoids the problem; it does not solve it. No open network has solved it without a central party (evaluation, sections 9a and 2 F). A person can be talked into admitting one party twice | 3; at 2 for replica counts |
| **Eclipse attacks** | A victim is surrounded, so that it sees only what the attacker allows | Implemented: a node connects to the nodes in its trust list and nowhere else; no peer can add to that list. Own nodes pass on signed address records (`record.rs`, `node.rs`) | A node with a single peer, or behind a single relay, is eclipsed by that one party going silent. Nothing detects this or warns | 3; at 2 for freshness |
| **DHT poisoning** | False entries in a public lookup table; on IPFS a chosen identifier was censored for about $4 (evaluation, 9a) | Implemented, by absence: no DHT is used. Designed: if one is ever used, only as a hint whose answers are verified | Verification stops forgery. It does not stop suppression, or a lookup being watched | 3 |
| **Denial of service** | Exhaust the node or its network from outside | Partly implemented: pairing attempts by unknown nodes are limited, per node and in total (`admission.rs`); decoder memory is bounded (`wire.rs`). Limits on connections and streams are left to the shell: designed | Floods below the core (packets, handshakes) meet no defence yet. A large flood cannot be absorbed by a home connection at all. The transport's own 2026 advisories were mostly denial of service (evaluation, 2.1) | 2; severe at 3 |
| **Malicious storage providers** | A host deletes, withholds, or lies about what it holds | Designed: content checked by hash; a copy counts only after a recent audit | A host can pass every audit and refuse the owner the next day. No code is committed | 2 |
| **Data corruption** | Bits rot, a disk fails, a transfer is damaged | Implemented for the node's own state only: files replaced atomically (`files.rs`), and unreadable state is refused, not guessed at. Designed for content: every chunk checked by hash on arrival and in audits | An audit samples, so it finds wholesale loss, not one bad chunk. The state files have no checksum and no backup | 1 |
| **Unauthorised resource use** | Peers use disk, bandwidth or processor beyond what was agreed | Implemented: nothing listens or is shared until switched on (`settings.rs`); the storage and compute abilities are only reserved names, and a peer gets none by pairing. Designed: hosting off until the person sets quotas; the host pulls, nobody pushes | There are no quotas in code. Before hosting exists there is little to steal but bandwidth and message handling | 2 |
| **Remote code execution** | A flaw in parsing or in the transport, or work sent for execution, runs code on the machine | Implemented: the core is Rust with `unsafe` forbidden, five direct third-party dependencies, strict parsing (`Cargo.toml`, `wire.rs`). There is no feature that runs a peer's code. Designed: compute in WebAssembly inside a separate OS sandbox | The shell will bring over 200 crates and will run with all the person's rights, unsandboxed: one flaw there gives everything the person has. Wasmtime had three sandbox escapes in default settings in 2026 (evaluation, 6.1), hence the second sandbox | 1 for the shell; 2 for compute |
| **Identity impersonation** | Pass for another node | Implemented: a node's name is its public key; address records are signed by their subject (`identity.rs`, `envelope.rs`, `record.rs`); pairing proofs are bound to both keys (`pairing.rs`). Designed: the transport proves possession of the key | Until the transport exists nothing proves who is at the other end. Labels are free text: a peer can call itself anything, and people read labels, not keys | 1 |
| **Key theft** | Copy the node key | Partly implemented: mode 0600, a file readable by others is refused, the key is wiped from memory when dropped and never printed (`identity.rs`) | The key is on disk unencrypted. Anyone with the disk of an unencrypted computer, a backup, or the person's account has it. There is no rotation and no theft detection | 1 |
| **Metadata leakage** | Learn who talks to whom | Implemented: a peer's addresses are passed only to the person's own nodes; a refusal tells the other side only that it was refused (`node.rs`, `wire.rs`). No server is contacted unless configured (`settings.rs`) | Peers see each other's IP addresses. The path sees both ends. Node identifiers are permanent and linkable. No promise of anonymity is made | 1 |
| **Supply-chain compromise** | A dependency, the build, or an update is replaced | Implemented: locked dependency versions (`Cargo.lock`), workflow actions pinned by commit (`exp-network.yml`), few dependencies. The OS has a licence check and signed updates (section 5, item 10) | No check for known vulnerabilities is in the component's workflow. iroh's advisories were published on GitHub only, so `cargo audit` would not see them (evaluation, 2.1). One company maintains iroh | 1, once the shell is adopted |
| **Malicious application packages** | A package fetched from peers is harmful | None yet. No application is distributed over the network. A signature would show who made a package, not that it is safe | Total, if such a feature were added without a sandbox and a rule about whose signature counts | 2 |
| **Resource exhaustion** | Drive memory, disk or tables to their limit from inside the rules | Implemented: 256 waiting messages a peer, 4,096 remembered message identifiers (`message.rs`), 16 address hints a record (`record.rs`), 64 peers by default (`settings.rs`), 1,024 unknown nodes remembered (`admission.rs`) | Delivered messages are handed to the application without a limit on how many are kept. Content storage has no limit in code because it has no code | 2 |
| **Pairing ticket stolen or intercepted** | Somebody else uses the ticket first | Partly implemented: 128-bit secret, one use, ten minutes by default and a day at most; a 6-digit code both people can compare (`pairing.rs`, `node.rs`) | **Whoever presents the ticket first is trusted, before anyone compares the code.** The code is a check afterwards, not a gate. With a ticket for an *own* node the thief also receives the addresses of the person's peers. The holder of a ticket can try keys until the six digits match, so the code does not stop a determined thief. The right person's attempt then fails, which is the warning | 1 |
| **Invitation voided by a stranger** | Three wrong proofs cancel an open invitation | Partly implemented: attempts are rate-limited (`admission.rs`), but the limit allows five at once and three are enough | Anybody who can reach the node while an invitation is open can prevent pairing. A wrong proof counts against every open invitation. The result is never a wrong pairing. The person makes a new one | 1 |
| **Replay of signed statements** | An old, genuine statement is presented again | Implemented for address records: higher number wins, at most seven days valid (`record.rs`). Kinds cannot be confused with each other (`envelope.rs`). Proofs of pairing are bound to both nodes and used once (`pairing.rs`) | An envelope names no recipient and has no nonce: whoever holds one can show it to anybody. An old address record is refused only while a newer one is still held; after that it is accepted until it expires. A peer can repeat its *own* message after 4,096 newer ones | 2 |
| **Equivocation by a publisher key** | One number, two contents, shown to different people | Designed: same number with different content is refused and reported | It is noticed only by a node that sees both. Two groups that never compare notes are not protected. No public log is planned | 2 |
| **Rollback or freeze of a site record** | A host serves an old version, or claims there is nothing newer | Designed: numbered records linked by hash; a lower number than one already seen is refused | A new reader has nothing to compare with. A freeze looks like a quiet publisher. Expiry and asking several hosts reduce it; they do not end it | 2 |
| **A host that passes audits without being independent** | Three "hosts" are one disk, or one host relays the question to another | Designed: hosts the person has labelled with one failure domain count once | **Cannot be proven by any audit** (evaluation, part 2 C). The count rests on what the person knows and on their labels being right | 2 |
| **Traffic analysis by a relay** | The relay's operator maps who talks to whom | Implemented, by absence: no relay is built in (`settings.rs`). Designed: a relay of one's own | A relay that is used sees identifiers, times and volumes. There is no padding and no cover traffic, and none is planned | 2 |
| **A program of the same user reads the key file** | An ordinary application copies `node-key.json` | None yet. Mode 0600 does not apply to the same user | The thief is the node, silently and for good. Protected key storage is a later decision | 1 |
| **Clock manipulation** | A wrong clock makes old statements valid, or valid ones old | Partly implemented: records from more than ten minutes ahead are refused, lifetimes are capped (`record.rs`); revocation does not depend on the clock (`trust.rs`) | Setting the clock back makes an expired, unused invitation count as open until it has been cleaned up. A clock far wrong makes a node refuse everybody's records, and there is no message that says "check your clock" | 1 |

Two properties that users will rely on need their exact wording:

- **"Exactly once."** A message reaches the application exactly once while the
  node keeps running and across a planned restart. The node hands a message to
  the application *before* it asks for the record of it to be written
  (`node.rs`). A crash between the two repeats the message rather than losing it.
- **"Revoked."** A revoked node loses access at once on the node where it was
  revoked, and is remembered (`trust.rs`). The person's *other* nodes are not
  told: the format of a revocation exists (`record.rs`), but nothing exchanges it.
  Today the person must revoke on every node.

## 5. The brief's twelve items

| # | To establish | State |
|---|---|---|
| 1 | Cryptographic node identity | **Implemented** (`identity.rs`): an Ed25519 key made on the node, never replaced silently. A person's identity across nodes is designed |
| 2 | Mutual authentication | **Designed.** The core requires it of the transport. Pairing proves knowledge of a shared secret in both directions (`pairing.rs`, implemented), which is not authentication of a connection |
| 3 | Encrypted communication | **Designed**: TLS 1.3 inside QUIC. No committed code encrypts anything. Encryption of stored content: designed, milestone 3, not started |
| 4 | Signed application packages | **Not started.** The signed envelope (`envelope.rs`) is a building block. OS updates are signed (item 10) |
| 5 | Strict sandboxing | **Not started** for the daemon. Designed for compute. No unsandboxed foreign code runs, because no foreign code runs |
| 6 | Capability-based permissions | **Implemented** for protocols: each peer has a list of abilities, checked at the gate (`trust.rs`, `admission.rs`). Signed grants exist as a format and are not used (`record.rs`) |
| 7 | Resource quotas | **Partly implemented**: fixed limits on messages, records, peers and frames (section 4). Quotas for storage, bandwidth and processor: designed |
| 8 | Secure key management | **Partly implemented**: file permissions, wiping, no overwriting (`identity.rs`). Encrypted or hardware-held keys, rotation, backup and recovery: designed or not started |
| 9 | Revocation mechanisms | **Implemented on one node** (`trust.rs`, `node.rs`). Telling the person's other nodes: not started. Revoking a stolen own node at everybody else's: not started |
| 10 | Secure update mechanisms | **Exists in the OS, not here**: signed updates ([ADR-0023](../adr/0023-publishing-signed-updates.md)) and rollback ([ADR-0014](../adr/0014-boot-health-and-rollback.md)). The component is not in the image, so it benefits only once it is. No update ever comes from a peer |
| 11 | Network-level abuse controls | **Partly implemented**: default-deny and a limit on pairing attempts (`admission.rs`). Limits for trusted peers, bandwidth and connections: designed or not started |
| 12 | Auditable security events | **Partly implemented**: the node reports refusals, failed pairings and revocations as notices, with a code (`node.rs`, `codes.rs`). Nothing keeps them. There is no log to audit |

## 6. What this model does not defend against

| Not defended | Why |
|---|---|
| **A compromised operating system or user account** | Whoever controls the account can read what the person reads and press what the person presses. The defence is the OS's own, not this component's |
| **An observer of the whole network** | Hiding who talks to whom from someone who sees all traffic needs mix networks and constant cover traffic, at a delay of half a second and more (evaluation, 9c). That is a different product |
| **Anonymity** | Peers know each other; that is the point. Identifiers are permanent and addresses are visible. A person who needs anonymity should use Tor, and the interface should say so |
| **Coercion** | A person can be made to unlock a computer or approve a pairing. A hidden or duress mode gives false comfort unless it is done very well |
| **A peer who copies what it was shown** | Sharing is not revocable. Revocation ends future access only |
| **Loss of every node and every recovery key** | There is no account, so there is nobody who could restore one. The interface must say this before it is true |

## 7. What must exist before public participation

Stage 3 means serving, or being served by, nodes nobody has admitted. It needs a
decision record of its own. Before it:

1. The real transport, tested against hostile peers, with limits on connections,
   streams, handshakes and bandwidth, for each peer and in total.
2. The daemon in a sandbox: no access to the person's files beyond its own
   directory, its own system-call filter, no way to start programs.
3. Keys that a program of the same user cannot read, and a way to replace a key.
4. A signed log of a person's nodes, so that a stolen node is revoked everywhere
   by one act.
5. Revocation exchanged between a person's nodes. This is overdue at stage 1.
6. Rate limits for trusted peers. Overdue at stage 2.
7. Quotas in code for storage, bandwidth, processor and memory, enforced by the
   operating system where it can.
8. A security log: kept, bounded, readable by the person, without message content.
9. Pairing in which the comparison of the code comes *before* trust, with a
   commitment so that the code cannot be matched by trying keys. Overdue at
   stage 1 for own nodes.
10. A position on Sybil attacks that does not assume good will. None is known that
    works without a central party or a cost of entry. If none is found, stage 3
    should not happen.
11. Encryption of stored content on by default, so that a host cannot read what it
    holds, together with the abuse controls of the next item, because a host will
    then not know what it holds either.
12. Rules for abuse: block, delete and report for each peer and each site; no
    public gateway by default; the lawyer's answers to the eight questions in the
    evaluation's appendix.
13. Fuzzing of every parser that reads bytes from another node, in CI.
14. A check for known vulnerabilities that includes GitHub-only advisories, and a
    promised time to react.
15. An external review of the design and the code, with its findings published.

## 8. Where an external review should look first

1. **The seam between core and shell.** Can the shell ever report the wrong
   remote identity, or a stream after a revocation? Everything rests on it.
2. **Pairing** (`pairing.rs`, and its handling in `node.rs`): trust before
   comparison, no commitment in the short code, one wrong proof counted against
   all invitations, re-pairing of a node that is already trusted replacing its
   role.
3. **The gate** (`admission.rs`): is there any path from a received frame to an
   effect that does not pass it?
4. **The envelope** (`envelope.rs`): the signed bytes, the separation of kinds,
   and what follows from an envelope that names no recipient.
5. **Order of writing and acting** (`node.rs`, `files.rs`): what an attacker gains
   by crashing the node at the worst moment.
6. **The key file** (`identity.rs`): permissions are checked, ownership is not;
   the state directory is created with mode 0700, but an existing one is left as
   it is (`files.rs`).
7. **Once committed:** the parsers for content and sites, the audit, the control
   socket, and the loopback gateway's check of the `Host` header.
