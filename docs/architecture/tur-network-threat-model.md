<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network: threat model

Date: 23 December 2026. Design: [tur-network.md](tur-network.md). Decision:
[ADR-0030](../adr/0030-tur-network.md). Evidence about attacks elsewhere:
[technology evaluation](../reports/tur-network-technology-evaluation.md),
section 9 (hard problems) and part 2.

**State of the code this describes.** Branch `feat/tur-networkd` at commit
f56ae4f: the core `services/tur-network/` and the daemon `services/tur-networkd/`,
which opens network connections, keeps sites for others and serves browsers on the
same computer. File names below without a directory are in the core's `src/`;
those with `networkd/` are in the daemon's `src/`. Both pass their tests in CI: the
core's 214 in run 51228353618, the daemon's 90 in run 51234066928, and the
experiment with simulated routers in run 51234890429. All on single hosted
runners. **Nothing has run between two real computers or across a real network**,
and nothing is in the OS image. The first version of this document described commit
57fd819, before there was a daemon.

Section 4.2 is about the name ledger, a separate component on another branch. Its
code is written and has not been compiled.

Four words are used strictly:

- **Implemented**: in a committed file, which is named.
- **Designed**: decided, not in committed code. It protects nobody today.
- **Written**: in committed code that has never been compiled. It protects nobody
  today either.
- **None yet**: no defence, or only a statement that one is needed.

A *node* is a computer on TUR Network; a *peer* is another node.

## In short

- The core refuses by default: an unknown node may do nothing but pair, and only
  while an invitation is open.
- Its strongest defence is not a technique but a limit: only nodes a person has
  admitted take part. Most attacks on open networks need open membership.
- Connections are encrypted and authenticated by node key. A ticket alone gives no
  trust: a person confirms. Revocations reach the person's other nodes. Trusted
  peers have budgets, and hosts have quotas.
- What is missing is still large. There is no sandbox around the daemon, no
  encryption of anything stored, no protected key storage, no security log, no fuzzing
  and no outside review.
- The gateway for browsers is readable by every user and program of the computer.
- None of this is fit for strangers. Section 7 lists what must exist first.

## 1. What is protected, and for whom

| What | For whom | Why it matters |
|---|---|---|
| The node key (`node-key.json`) and, later, site keys and content keys | The node's person; everyone who trusts that node | Whoever holds the node key *is* the node |
| The trust list and open invitations (`trust.json`, `invitations.json`) | The person | They decide who gets in; the invitations hold live secrets |
| Message content | Sender and recipient | Private conversation. Messages that wait to be delivered (`outbox.json`) and that arrived (`mailbox.jsonl`) are unencrypted |
| Stored content: a person's own, and what they hold for others | Owner of the content; the host | Confidentiality, integrity and survival for the owner; no unwanted material for the host |
| The machine and its resources: files, processor, disk, bandwidth, electricity | The person who owns it | Taking part must not cost more than was agreed, nor open the machine |
| Who talks to whom, when, from where | Everyone on the network | The list of a person's peers is itself private |
| The person's understanding of what is true: this copy exists, this peer is who it says | The person | A false "3 copies" loses data as surely as a deletion |

## 2. Actors, and what each can do by default

"By default" means a fresh installation: participation off, no relay, no LAN
discovery (`settings.rs`). A node that is off sends nothing and closes
everything (`node.rs`). The table describes a node that has been switched on.

| Actor | What it can do | What it cannot do |
|---|---|---|
| **A stranger on the internet** | Try to reach the node's address. While an invitation is open: speak the pairing protocol, and void the invitation with three wrong proofs. Learn whether an invitation is open, because the pairing stream is then accepted. Flood the address | Open any other protocol; learn the person's peers from the node; pair without the secret **and** the person's confirmation |
| **A stranger on the same LAN** | The same, more easily. If LAN discovery is switched on (designed): see that a node is here, and its identifier. Forge LAN announcements | Be believed: an announcement will be a hint, and the peer's key must match |
| **The operator of a relay** | See node identifiers, IP addresses, times and volumes. Delay, drop or refuse traffic | Read or change content: the transport encrypts between the two nodes |
| **A trusted peer that turns hostile, or is compromised** | Everything its abilities allow, for as long as it is trusted: connect, send messages within a budget, know all the node's current addresses, including those on the local network. With `blob-fetch`: read every site this node has. With `blob-store`: fill the quota it was given. Keep copies | Use an ability it was not given; learn the node's other peers (unless it is one of the person's *own* nodes); introduce another node |
| **One's own node, stolen or compromised** | All of the above, and: read the key file, hold the node's identity, read the address records of the person's other peers, impersonate the node to everybody who trusts it until each of them has revoked it; **revoke the person's other nodes before they revoke it** | Sign as another node |
| **A malicious host of content** | Refuse, delete, serve old versions, record who asks for what. Pass audits while sharing one disk with other "hosts" | Pass off wrong bytes as the right ones |
| **A malicious publisher** | Publish harmful content, scripts included; sign two different records with one number; withdraw content people rely on | Change what a content identifier means; make a host take content the host did not agree to; delete a copy a reader fetched for themselves |
| **A malicious application of the same user** | Read `node-key.json`, `trust.json` and `invitations.json`; edit them; stop the node; use the control socket; read every site through the gateway. In effect: be the person | Little. See section 3 |
| **Another user of the same computer** | Read every published, fetched or imported site through the gateway, if it is on, provided they know or guess a site identifier. Fill its 64 connections | Read the state directory; use the control socket; change anything |
| **A web page open in the person's browser** | Send requests to 127.0.0.1 and to its own name pointed there | Get an answer from the gateway: the host name must be that of a site |
| **The network path** (provider, Wi-Fi owner, state) | See addresses, times and volumes; block; probe | Read content |

## 3. Trust boundaries

1. **Processes of the same user: not a boundary today.** The key is a file with
   mode 0600 in a directory with mode 0700 (`identity.rs`, `files.rs`). That keeps
   other *users* out. Any program running as the same person can read it. The
   control socket is a Unix socket of that user, so it draws the same
   line: its mode is 0600 (`networkd/control_server.rs`). An application in a sandbox without access to these paths is outside; an
   ordinary one is inside. The person's account is the boundary, and the documents
   should never suggest a narrower one. **The gateway is weaker still:** a TCP port
   has no owner, so it draws no line between users at all (`networkd/gateway.rs`).
2. **The node: the boundary that is implemented.** Everything that arrives from
   another node passes one gate (`admission.rs`), strict parsing with size limits
   (`wire.rs`, `envelope.rs`), and a trust list that only the local person changes
   (`trust.rs`). The core has no sockets, files or clock of its own and forbids
   unsafe code (`Cargo.toml`).
3. **The transport: a contract the daemon has to keep.** The core believes the
   program around it about *who* is at the other end of a connection.
   Authentication, encryption, and limits on the number of connections and streams
   are that program's duty (`node.rs` states this). The daemon meets it with iroh:
   QUIC with TLS 1.3, in which the node key itself authenticates both sides
   (`networkd/transport.rs`, `networkd/links.rs`). If that is ever wrong, every
   check above it is worthless. The tests use it correctly; nobody has attacked it.
4. **Hosts: outside.** Bytes from a host are checked against a hash before they are
   kept (`content.rs`, `fetch.rs`), and its word counts for nothing. That a host is
   trusted to take part does not mean it is believed. **One thing does rest on its
   word: that there is no newer version of a site.**

## 4. Threats

**Today** says what stands against the attack in committed code or in the
design. **Pressing at** is the stage at which the attack matters: 1, a person's
own nodes; 2, trusted peers; 3, public participation, which is not planned
before a further decision record.

### 4.1 The network, sites and the gateway

| Threat | The attack | Today | Residual risk | Pressing at |
|---|---|---|---|---|
| **Malicious peers** | An admitted node misbehaves: floods, sends malformed data, asks for more than it was given | Implemented: abilities checked on every stream (`admission.rs`); strict parsing, frames of at most 1 MiB (`wire.rs`); budgets for messages, streams, bytes and questions (`budget.rs`); a slow reader fills no memory (`networkd/links.rs`); revocation closes its connection at once (`node.rs`) | Fixed windows allow twice the budget in a short time. Within its budget a peer can still cost bandwidth and disk reads. What it was given it keeps | 2 |
| **Sybil attacks** | One party makes many identities to outvote, outnumber or surround | Implemented: identities count for nothing until a person admits them (`trust.rs`, `pairing.rs`); hosts are counted by the failure domain the person labels, not by identity (`hosting.rs`) | Closed membership avoids the problem; it does not solve it. No open network has solved it without a central party (evaluation, sections 9a and 2 F). A host without a label counts as a place of its own, so a person who admits one party twice and labels neither counts it twice | 3; at 2 for replica counts |
| **Eclipse attacks** | A victim is surrounded, so that it sees only what the attacker allows | Implemented: a node connects to the nodes in its trust list and nowhere else; no peer can add to that list. Own nodes pass on signed address records (`record.rs`, `node.rs`) | A node with a single peer, or behind a single relay, is eclipsed by that one party going silent. Nothing detects this or warns | 3; at 2 for freshness |
| **DHT poisoning** | False entries in a public lookup table; on IPFS a chosen identifier was censored for about $4 (evaluation, 9a) | Implemented, by absence: no DHT is used. Designed: if one is ever used, only as a hint whose answers are verified | Verification stops forgery. It does not stop suppression, or a lookup being watched | 3 |
| **Denial of service** | Exhaust the node or its network from outside | Partly implemented: pairing attempts by unknown nodes are limited, per node and in total (`admission.rs`); `max_peers` + 8 connections, 32 streams each, time limits on opening and writing, bounded memory (`networkd/links.rs`, `wire.rs`) | Floods below the daemon (packets, handshakes) meet only the transport's own defences, which were not tested. A large flood cannot be absorbed by a home connection at all. The transport's own 2026 advisories were mostly denial of service (evaluation, 2.1). One task owns the node, so whatever makes it work for long delays everything else | 2; severe at 3 |
| **Malicious storage providers** | A host deletes, withholds, or lies about what it holds | Implemented: content checked by hash; a host counts only while it has answered an audit of the newest version within a day, and stops counting at its first failure (`hosting.rs`) | A host can pass every audit and refuse the owner the next day. It can lose a small part unnoticed: with 1 % lost it passes about 92 % of the audits. An audit is hourly, so the number can be up to an hour out of date | 2 |
| **Data corruption** | Bits rot, a disk fails, a transfer is damaged | Implemented: state files replaced atomically, and unreadable state is refused, not guessed at (`files.rs`); every blob is checked by hash on arrival and again before it is given out or shown (`blobstore.rs`, `networkd/gateway.rs`); a host that notices a loss repairs itself (`hosting.rs`) | An audit samples, so it finds wholesale loss, not one bad chunk. Nothing reads the whole store from time to time. The state files have no checksum and no backup | 1 |
| **Unauthorised resource use** | Peers use disk, bandwidth or processor beyond what was agreed | Implemented: nothing listens or is shared until switched on (`settings.rs`); hosting off until the person switches it on, with a limit in all and for each peer, checked before and while the host pulls (`hosting.rs`); byte budgets for what a peer fetches (`budget.rs`) | There is no limit on bandwidth as such, and none on processor time. The compute ability is only a reserved name | 2 |
| **Remote code execution** | A flaw in parsing or in the transport, or work sent for execution, runs code on the machine | Implemented: the core is Rust with `unsafe` forbidden, five direct third-party dependencies, strict parsing (`Cargo.toml`, `wire.rs`). There is no feature that runs a peer's code on the computer itself; a site's scripts run in the browser. Designed: compute in WebAssembly inside a separate OS sandbox | The daemon has 242 packages in its tree and runs with all the person's rights, unsandboxed: one flaw there gives everything the person has. No parser is fuzzed. Wasmtime had three sandbox escapes in default settings in 2026 (evaluation, 6.1), hence the second sandbox | 1 for the daemon; 2 for compute |
| **Identity impersonation** | Pass for another node | Implemented: a node's name is its public key, and the transport proves possession of it (`networkd/links.rs`); address records are signed by their subject (`identity.rs`, `envelope.rs`, `record.rs`); pairing proofs are bound to both keys (`pairing.rs`) | Labels are free text: a peer can call itself anything, and people read labels, not keys. The person is told the label and six digits when they decide | 1 |
| **Key theft** | Copy the node key | Partly implemented: mode 0600, a file readable by others is refused, keys are wiped from memory when dropped and never printed (`identity.rs`). The same for site keys (`site.rs`) | The keys are on disk unencrypted. Anyone with the disk of an unencrypted computer, a backup, or the person's account has them. A node key can be replaced by pairing again. **A site key cannot be replaced at all**: a thief can publish in its name for ever. No theft detection | 1 |
| **Metadata leakage** | Learn who talks to whom | Implemented: a peer's addresses are passed only to the person's own nodes; the hosts of a site are named only to own nodes; a refusal tells the other side only that it was refused (`node.rs`, `exchange.rs`, `wire.rs`). No server is contacted unless configured (`networkd/transport.rs`; captured in run 51234890429) | **Every trusted peer is told all addresses of this node, also those of the local network.** The path sees both ends. Node identifiers are permanent and linkable. No promise of anonymity is made | 1 |
| **Supply-chain compromise** | A dependency, the build, or an update is replaced | Implemented: locked dependency versions (`Cargo.lock`), workflow actions pinned by commit (`exp-network.yml`), licences of the whole tree listed by Cargo in every run. The OS has a licence check and signed updates (section 5, item 10) | No check for known vulnerabilities is in the component's workflow. iroh's advisories were published on GitHub only, so `cargo audit` would not see them (evaluation, 2.1). One company maintains iroh | 1 |
| **Malicious application packages** | A package fetched from peers is harmful | None yet. No application is distributed over the network. A signature would show who made a package, not that it is safe | Total, if such a feature were added without a sandbox and a rule about whose signature counts | 2 |
| **Resource exhaustion** | Drive memory, disk or tables to their limit from inside the rules | Implemented: 256 waiting messages a peer, 4,096 remembered message identifiers (`message.rs`), 16 address hints a record (`record.rs`), 64 peers by default (`settings.rs`), 1,024 unknown nodes remembered (`admission.rs`), 10,000 messages in the mailbox (`networkd/mailbox.rs`), 4,096 files and 16 GiB a site (`content.rs`), storage quotas (`hosting.rs`), 32 clients of the control socket and 64 browser connections | A site a person fetches for themselves may have 16 GiB, and no quota covers that | 2 |
| **Pairing ticket stolen or intercepted** | Somebody else uses the ticket first | Implemented: 128-bit secret, one use, ten minutes by default and a day at most; **nobody is trusted until the inviter's person has compared six digits and confirmed** (`pairing.rs`). A thief who comes first is seen as a name or digits that do not fit, and can be rejected | A person who confirms without comparing lets the thief in, and an invitation made with `--no-confirm` asks nobody. The holder of a ticket who stands between the two people can try keys until the six digits match: there is no commitment, so the comparison does not stop a determined thief. The ticket is spent either way, and the right person needs a new one | 1 |
| **Invitation voided by a stranger** | Three wrong proofs cancel an open invitation | Partly implemented: attempts are rate-limited (`admission.rs`), but the limit allows five at once and three are enough | Anybody who can reach the node while an invitation is open can prevent pairing. A wrong proof counts against every open invitation. So can a thief with the ticket. The result is never a wrong pairing. The person makes a new one | 1 |
| **Replay of signed statements** | An old, genuine statement is presented again | Implemented: for address records the higher number wins, at most seven days valid (`record.rs`); for site records the higher number wins; a revocation older than a new pairing is ignored (`revocation.rs`). Kinds cannot be confused with each other (`envelope.rs`). Proofs of pairing are bound to both nodes and used once (`pairing.rs`) | An envelope names no recipient and has no nonce: whoever holds one can show it to anybody. An old address record is refused only while a newer one is still held; after that it is accepted until it expires. A peer can repeat its *own* message after 4,096 newer ones. A node paired again within ten minutes of a revocation still under way may be revoked once more | 2 |
| **Equivocation by a publisher key** | One number, two contents, shown to different people | Implemented: the first record held is kept, a different one with the same number is refused and reported to the person (`site.rs`) | It is noticed only by a node that sees both. Two groups that never compare notes are not protected. No public log is planned | 2 |
| **Rollback or freeze of a site record** | A host serves an old version, or claims there is nothing newer | Implemented: numbered records linked by hash; a lower number than one already held is refused (`site.rs`); a follower asks every trusted node it is connected to, once an hour | A new reader has nothing to compare with. A freeze looks like a quiet publisher. Asking several hosts reduces it; it does not end it. If numbers were skipped, the link between is not checked | 2 |
| **A host that passes audits without being independent** | Three "hosts" are one disk, or one host relays the question to another | Partly implemented: hosts the person has labelled with one failure domain count once; the publisher does not give a host the blob it is being asked about (`hosting.rs`, `exchange.rs`). The programs say "answered", not "verified" | **Cannot be proven by any audit** (evaluation, part 2 C). A host can fetch the bytes from another holder when it is asked. The count rests on what the person knows and on their labels being right | 2 |
| **Traffic analysis by a relay** | The relay's operator maps who talks to whom | Implemented, by absence: no relay is built in, and a relay another node names is used only if it is in the settings here too (`networkd/transport.rs`). A relay of one's own can be used with its own certificate | A relay that is used sees identifiers, times and volumes. There is no padding and no cover traffic, and none is planned | 2 |
| **A program of the same user reads the key file** | An ordinary application copies `node-key.json` | None yet. Mode 0600 does not apply to the same user | The thief is the node, silently and for good. Protected key storage is a later decision | 1 |
| **Clock manipulation** | A wrong clock makes old statements valid, or valid ones old | Partly implemented: records from more than ten minutes ahead are refused, lifetimes are capped (`record.rs`); revoking on the spot does not depend on the clock (`trust.rs`) | Setting the clock back makes an expired, unused invitation count as open until it has been cleaned up. A clock far wrong makes a node refuse everybody's records, and may let a new pairing be undone by an old revocation. There is no message that says "check your clock" | 1 |
| **A stolen own node revokes the others** | The thief of a computer uses its trust before the person reacts | Implemented, as visibility only: a revocation counts only from an own node (`revocation.rs`), and each node that drops another one of the same person says so prominently | **It works.** No node can tell which of two has the thief. The person puts it right by hand at a computer they hold. Only a key that ranks above the nodes would prevent it; that is designed, not written | 1 |
| **A withdrawal used as a weapon** | A publisher, or a thief of the site key, withdraws a site to make copies vanish | Implemented: hosted copies are deleted, a copy a person fetched or imported is kept, marked and no longer given out (`site.rs`, `node/sites.rs`) | A thief of the key can publish a new empty version instead, and followers take it. Only an exported package is safe from that | 2 |
| **DNS rebinding against the gateway** | A page of `evil.example` points its own name at 127.0.0.1 and reads what the gateway answers | Implemented: the `Host` line must be exactly `<site id>.localhost`, with the gateway's port if one is given; anything else gets 421 and nothing of a site (`networkd/gateway.rs`). Tested, without a browser: `the_gateway_answers_for_nothing_but_its_sites` | It rests on browsers sending the name they show, and on `localhost` names never being resolved elsewhere, which not every browser guarantees | 1, when it is on |
| **Another user or program reads the gateway** | Anything on the same computer opens the port | None. It listens on loopback only and is off by default. A site is served only to who knows its identifier, and there is no list | **Every user of the computer can read the sites.** An identifier is not a secret: it is in browser history and in links. Question 10 of the design | 1 on a shared computer |
| **A malicious site in the browser** | Scripts of a site attack the person, another site, or a service on the same computer | Implemented: one origin for each site; `default-src 'self'` stops loading from and sending to anywhere else, and inline scripts; no framing; `nosniff`; the content type is chosen here; no referrer (`networkd/gateway.rs`) | A site can still show a false login page, and a link can carry data away when it is followed. A flaw in the browser is not our defence to give. No browser has been used in a test | 1 |
| **Path tricks against the gateway or the store** | `../`, double encodings, odd names, to reach files outside a site | Implemented: a path is looked up in the manifest and never becomes a path of the file system (`networkd/gateway.rs`); paths in a manifest are checked (`content.rs`); a package is read with the same rules, and `publish` refuses symbolic links (`package.rs`) | The parsers are not fuzzed | 1 |

Three properties that users will rely on need their exact wording:

- **"Exactly once."** A message reaches the application exactly once while the
  node keeps running and across a planned restart. The node hands a message to
  the application *before* it asks for the record of it to be written
  (`node.rs`). A crash between the two repeats the message rather than losing it.
- **"Revoked."** A revoked node loses access at once on the node where it was
  revoked, and is remembered (`trust.rs`). The person's other nodes are told, signed,
  as soon as each is connected to that one (`revocation.rs`). Until then, and if
  they never meet, the revoked node keeps its access there. Other people who trust
  the revoked node are not told.
- **"Answered."** Not "a copy exists". It is the number of hosts that could read
  what an audit asked for, at the moment it asked, within the last 24 hours
  (`hosting.rs`).

### 4.2 The name ledger

A separate proposal ([ADR-0031](../adr/0031-tur-names.md), design
[tur-names.md](tur-names.md)), here because it would be the first part of the pillar
that deals with strangers. **Its code is written and has never been compiled**
(`services/tur-names/`, branch `feat/tur-names`, commit bd8b2b5). So every defence
below is *written* or *designed*, and none protects anybody. The letters are the
amendments listed in the design; the findings D1 to D21 are those of the
[naming evaluation](../reports/tur-names-evaluation.md), section 9.

| Threat | The attack | Defence | Residual risk |
|---|---|---|---|
| **Front-running of a registration** | Every witness sees a name before it is final and can take it first (D1) | Written: a hash is announced first and has to be old enough before the name is revealed (H, `state.rs`) | It holds only if the person waits until the announcement is final. It hides which name, not that somebody takes ten thousand of them |
| **Squatting** | A script registers every good word (D4) | Written: a daily limit for each key. Designed: expiry with free renewal (K) | **None that works.** The limit is got round with more keys. The closest precedent ended with 28 real sites among 196,023 names. The owner has to choose a policy |
| **Censorship by witnesses** | More than one third of the witnesses, 2 of 4, refuse to vote for an operation, a name or anything (D7) | Written, against **one** witness: leaders change, operations are passed on to all of them | **None against more than a third**, and withholding leaves no evidence of who did it |
| **Witnesses that sign two histories** | At a third or more, for n = 4 at two, contradicting votes can make two histories final | Written: every node keeps the proof, reports it, and stops when it sees both | Detected only by somebody who sees both. With no stake there is nothing to take away. The fixed set cannot replace the guilty |
| **A malicious administrator of the ledger** | Whoever writes the genesis document chooses the witnesses, or hands out a different document (D17) | Written: the ledger's identifier is the hash of the document, and no administrator exists after that | **The choice is trust, and nothing removes it.** How people get the right document is not designed |
| **Key theft: an owner key is stolen** | One operation gives the name away, for good (D3) | Written: owners of several keys with a threshold; new keys for the same owner (L), which makes everything the old keys signed void. Designed: a delay with a veto by the recovery keys, for owners who switch it on (P) | With one key, theft is **instant, final and not reversible by anybody**. The thief can cancel a recovery, and can remove the recovery keys if none is pending |
| **Key loss** | The owner's key is gone | Written: recovery keys, a delay, and notice on the ledger; the owner key can cancel | Without recovery keys the name is lost for good until it expires (K, designed). Recovery keys are a second way to take a name from an owner who does not watch |
| **The wrong recipient** | A name goes to a mistyped, swapped or look-alike key | Written: nothing changes until the recipient's key accepts, so a transfer to nobody runs out; owner keys carry a checksum, and fingerprints exist in words (I, `owner.rs`, `words.rs`) | An attacker's key accepts gladly. Only a person who compares, or a contact already known, stops that. The words are short, and a patient attacker can make a key that has the same ones |
| **Replay, and reuse on another ledger** | A signed operation is sent again, later or elsewhere | Written: every operation names the ledger, the name, the ownership epoch, the version and its last moment; removed names keep their counters (E, D14) | A test ledger made from the same document would be the same ledger |
| **Two operations at once** | Accept and cancel, or two transfers, at the same moment | Written: the ledger's order decides, the other is invalid for everybody; one pending transfer for each name; an answer is bound to the offer, so nobody can void a signed acceptance by changing something else (D) | None known in the rules. Not tested |
| **A malicious administrator of a name** | Somebody with a delegated right gives away parts of the name | Written: named permissions with an end date, void after a transfer; administrators can create delegated sub-names only, never independent ones (E) | An administrator can still point the name at another site, until the owner sees it |
| **Attacks on sub-names** | A parent takes or removes a child, or a seller empties the name before the buyer accepts (D8) | Written: independent sub-names are out of the parent's reach; everything is frozen while a transfer is pending, delegated sub-names included | A buyer inherits every independent sub-name ever created. The acceptance screen has to list them; there is no screen |
| **The old owner still controls the content** | The name still points at the seller's site key (D16) | Written: a recipient can pin the target to one version when they accept (M) | Without a pin the seller decides what visitors see. The command line has to say so, and people have to read it |
| **A stale follower** | Somebody is kept from new blocks and shown an old owner (D6) | Written: signed statements of the witnesses about their last final block; every answer says whether two thirds of them confirmed it lately (O) | That needs two thirds of the witnesses to be honest about it. A person has to read the mark |
| **Forks with old keys** | Keys of retired witnesses sign another past (D17) | Not possible while the set is fixed | It opens on the day the set can change. No analysis exists for a ledger without stake. Checkpoints are an idea, not a design |
| **A clock moved, or a time far ahead** | A deadline is passed early | Written: an operation is judged at the time of its own block; a block needs votes from witnesses whose clocks agree; a follower does not use a block ahead of its own clock (G) | Whoever moves the clocks of the honest witnesses moves the ledger's. They need authenticated time |
| **Look-alike names** | `rn` for `m`; labels that display as other scripts (D15) | Written: lower-case ASCII only, and no `--` at the third and fourth character, which shuts out `xn--` (F, `name.rs`) | ASCII alone is confusing enough. No warning about near matches is designed |
| **Collision with a real name of the DNS** | `mycompany.ai` exists on the internet, and any program that does not know the ledger goes there (D2) | **None in code can help.** The choice of the suffix decides it | The brief asks for that name. A suffix under `.alt` cannot collide. The owner decides |
| **A permanent public record of people** | Owner keys and every transfer are public for good (D19) | None. Written: the state keeps a hash of the history (N), but the blocks keep all of it | Keys of people are personal data by the European guidance of July 2026. A lawyer has to answer it before a real ledger exists |

## 5. The brief's twelve items

| # | To establish | State |
|---|---|---|
| 1 | Cryptographic node identity | **Implemented** (`identity.rs`): an Ed25519 key made on the node, never replaced silently. The transport proves it. A person's identity across nodes is designed |
| 2 | Mutual authentication | **Implemented**: both sides of a connection prove their node key in TLS 1.3 (`networkd/links.rs`). Pairing proves knowledge of a shared secret in both directions (`pairing.rs`) and waits for a person |
| 3 | Encrypted communication | **Implemented for connections**: TLS 1.3 inside QUIC, from node to node, also through a relay. **Not for what is stored**: designed, milestone 3, not started |
| 4 | Signed application packages | **Partly implemented**: a site and its package are signed, and every byte is covered by a hash (`site.rs`, `package.rs`). Applications as packages: not started. OS updates are signed (item 10) |
| 5 | Strict sandboxing | **Not started** for the daemon. Designed for compute. No unsandboxed foreign code runs, because no foreign code runs |
| 6 | Capability-based permissions | **Implemented** for protocols: each peer has a list of abilities, checked at the gate (`trust.rs`, `admission.rs`); storage and fetching are separate abilities the person adds. Signed grants exist as a format and are not used (`record.rs`) |
| 7 | Resource quotas | **Partly implemented**: budgets for trusted peers (`budget.rs`), storage quotas (`hosting.rs`), fixed limits on everything that is remembered (section 4). Bandwidth and processor: designed |
| 8 | Secure key management | **Partly implemented**: file permissions, wiping, no overwriting (`identity.rs`). Encrypted or hardware-held keys, rotation, backup and recovery: designed or not started |
| 9 | Revocation mechanisms | **Implemented** on one node and between a person's own nodes (`trust.rs`, `revocation.rs`). Revoking a stolen own node at other people's: not started; each of them does it by hand |
| 10 | Secure update mechanisms | **Exists in the OS, not here**: signed updates ([ADR-0023](../adr/0023-publishing-signed-updates.md)) and rollback ([ADR-0014](../adr/0014-boot-health-and-rollback.md)). The component is not in the image, so it benefits only once it is. No update ever comes from a peer |
| 11 | Network-level abuse controls | **Implemented** for the present stage: default-deny, a limit on pairing attempts, budgets, limits on connections and streams (`admission.rs`, `budget.rs`, `networkd/links.rs`). Bandwidth: designed |
| 12 | Auditable security events | **Partly implemented**: the node reports refusals, failed pairings, revocations, equivocation and failed audits as events with a code (`node.rs`, `networkd/notices.rs`). Nothing keeps them. There is no log to audit |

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

1. The transport tested against hostile peers, with limits on handshakes and
   bandwidth as well as on connections and streams, for each peer and in total.
   *The transport and the last two limits exist; no hostile peer has been tried
   beyond the scenarios of the tests.*
2. The daemon in a sandbox: no access to the person's files beyond its own
   directory, its own system-call filter, no way to start programs.
3. Keys that a program of the same user cannot read, and a way to replace a key.
4. A signed log of a person's nodes, so that a stolen node is revoked everywhere
   by one act.
5. Revocation exchanged between a person's nodes. *Done; not forwarded.*
6. Rate limits for trusted peers. *Done, as budgets.*
7. Quotas in code for storage, bandwidth, processor and memory, enforced by the
   operating system where it can. *Storage only, enforced by the node.*
8. A security log: kept, bounded, readable by the person, without message content.
9. Pairing in which the comparison of the code comes *before* trust, with a
   commitment so that the code cannot be matched by trying keys. *The first half is
   done. The commitment is not.*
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
2. **Pairing** (`pairing.rs`, and its handling in `node.rs`): the time between
   waiting and confirming, no commitment in the short code, one wrong proof counted
   against all invitations, re-pairing of a node that is already trusted replacing
   its role.
3. **The gate** (`admission.rs`): is there any path from a received frame to an
   effect that does not pass it?
4. **The envelope** (`envelope.rs`): the signed bytes, the separation of kinds,
   and what follows from an envelope that names no recipient.
5. **Order of writing and acting** (`node.rs`, `files.rs`): what an attacker gains
   by crashing the node at the worst moment.
6. **The key file** (`identity.rs`): permissions are checked, ownership is not;
   the state directory is created with mode 0700, but an existing one is left as
   it is (`files.rs`).
7. **The parsers** for content, sites and packages (`content.rs`, `site.rs`,
   `package.rs`), the control socket (`networkd/control_server.rs`), and the gateway:
   its reader of requests and its check of the `Host` line (`networkd/gateway.rs`).
8. **Revocation between own nodes** (`revocation.rs`): what a stolen node can reach
   before it is revoked, and whether any order of messages brings trust back.
9. **If names are ever used by anybody:** the ledger's vote record across a restart,
   and the one rule by which every node checks a signature.
