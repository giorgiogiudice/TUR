<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network: private data, and a person above their nodes

> **Status, 23 December 2026: stage 1 is written and passes its tests in CI. It is an
> experiment, for test data only, until a cryptographer has read sections 5 and 6.**
> Nobody has, and nobody outside the project has read the code.
>
> - **The core**: run 51369887810, commit `4f5d763`: 302 tests passed, Clippy clean. Red
>   for formatting only; commit `17c7933` is that patch, and no run has it.
> - **The daemon**: run 51368267157, same commit: green as committed, 144 tests, 6 of
>   them whole daemons with sealed sites.
>
> **All of it ran in one process on one GitHub machine**, on a simulated network or
> over the loopback interface. No sealed site has been on two computers, behind a
> router, or in a browser. Stages 2 to 4 are a design on paper: no key above a node
> exists.
>
> The decision is recorded in
> [ADR-0032](../adr/0032-tur-network-private-data.md): **accepted for stage 1 on
> 23 December 2026**, with the owner's answers to questions 1, 2, 3, 6 and 12
> (section 19); **stages 2 to 4 remain proposed.**
>
> The code this design had to fit is `services/tur-network/` and
> `services/tur-networkd/` at commit `51c1c4e` of branch `feat/tur-networkd`; where
> a sentence says **built**, it means that code and names the file. Stage 1 was
> written on top of it, in `src/seal.rs`, `src/sealed.rs`, `src/sealkeys.rs` and
> `src/node/sites/sealed.rs` of the core. The commands that create, publish and share a
> sealed site are in the daemon (7.7).
>
> The author of this design read the code against it twice on that day: the core at
> commit `f9e36d9`, and the daemon's part at `565ec95`. The first reading changed
> section 6 (the exact bytes of the JSON texts; stricter lists, roots and records; the
> key file; the grant), 7.1, 7.2, 7.4, 7.6 and 7.7, and sections 8, 12, 13, 14 and 16.
> The second changed 7.1, 7.2, 7.6, 7.7, 10.1, 11, 13, 14 and 16. **What has to be done
> before stage 1 can be called finished is listed in section 16**, under "Stage 1 as
> written".

- The layer this sits on: [tur-network.md](tur-network.md), sections 4.14 to 4.17
- Threats so far: [threat model](tur-network-threat-model.md)
- What comes when: [roadmap](tur-network-roadmap.md), step 6
- Earlier research on encryption and recovery:
  [technology evaluation](../reports/tur-network-technology-evaluation.md), section 7
  and part 2 B (cited as "evaluation")
- The owner's briefs are cited as **brief** (*TUR: the next revolution in computing*)
  and **addendum** (*TUR global computing ecosystem*), by section number

Labels in this document:

| Label | Meaning |
|---|---|
| **built** | In committed code before this design, compiled and tested in CI. The file is named. This design relies on it and does not change it unless it says so |
| **ran** | In committed code of stage 1, and a test that passed in CI uses it: in one process, on one machine. For the core that is run 51369887810, for the daemon run 51368267157. Section 13 names the tests and says what they cannot show |
| **written** | In committed code of stage 1. CI compiled it, and no test was found that shows what the sentence says |
| **designed** | Decided here, on paper only. It protects nobody today |
| **unknown** | Not measured, not checked, or not decided by anybody |

Every section below is **designed** unless a sentence carries another label. For
stage 1 the formats and rules of sections 5 to 8 are also in the code; section 13 says
which of them a test shows, and section 16 what is left.

Words: a computer that takes part is a **node**; another node is a **peer**; a
person's other computers are their **own nodes**. A **host** keeps a site for
somebody. A **publisher** is the node that holds a site's signing key. A **reader**
is a node that holds a key to read a sealed site. An **open site** is a site as it
is built today. A **sealed site** is the subject of this document.

## Six things to know before anything else

1. **Sealing hides content and names from a host. It does not hide that data
   exists.** A host still learns how much there is, roughly how many files, their
   rough sizes, when each version appeared, how much of it changed, who published
   it and who fetched it. Section 3 has the whole list.
2. **Taking a key away is not possible.** A node that once held a key can read
   everything that was published while it held it, for as long as it can get the
   bytes, and it usually has them already. Removing a reader, or revoking a stolen
   node, protects **what is published afterwards and has changed**. Nothing else.
3. **Every node that can read is a place where everything can be stolen.** A
   reader's key file sits beside the data it opens. A host needs no key and holds
   none, so the safe always-on computer is one that cannot read.
4. **Without a key kept off the nodes, losing every node loses the data**, even
   though hosts still hold every byte. Stage 1 has only a printed key for each
   site. A paper key for the person comes with stage 3, and whoever finds that
   paper can read everything.
5. **The way chunks are encrypted is assembled from standard parts, and the
   assembly itself is not a published, analysed scheme** (section 5.4). Nobody
   outside has reviewed it. It should be reviewed before anybody keeps data here
   that exists nowhere else.
6. **Nothing here is new, and nothing here has been used.** Stage 1 has run in the
   tests of CI and nowhere else, each time in one process on one machine. The rest is
   paper.

## 1. What it is, and what it is not

A **sealed site** is a site whose files, file names, sizes and title are encrypted
on the publisher's node before any other node sees them. Hosts keep it, count it and
answer audits for it exactly as for an open site, and they do all of that without a
key. Reading needs a key, and reading happens on the reader's own node, after the
bytes are there.

A **person** is a key that ranks above node keys. It says which nodes are that
person's, and it is the only thing that can say so.

| It is | It is not |
|---|---|
| Encryption of what is stored, on the publisher's node | A replacement for encrypting the disk of one's own computer |
| One key for a whole site, and one key for each chunk | Access control for each file or directory |
| Read access for a person's own nodes and for named others | Shared writing, synchronisation, or groups |
| A person's key kept on paper | An account, or anything somebody else can restore |
| Protection of content and names against hosts | Protection against a node that can read, against traffic analysis, or against a program running as the same user |

### 1.1 Goals, against the briefs

| The briefs ask | Where | What this design does | Stage |
|---|---|---|---|
| "These should be encrypted before leaving the owner's device." (private personal content; "device" is the brief's word for what this document calls a node) | addendum §6 | Files are sealed on the publisher's node. No other node receives a byte of plaintext, a file name, a title or a hash of plaintext | 1 |
| "Storage providers should store encrypted data blocks without possessing the corresponding decryption keys." | addendum §7 | Hosts replicate, count and audit from lists of ciphertext identifiers. No key is ever sent to a node because it hosts | 1 |
| "Only explicitly authorized identities should receive the necessary encryption keys." | addendum §6 | A key is given only to an own node the person marked for it, and to nodes the person named for that site. From stage 2, to nodes a person's record lists | 1, 2 |
| "Authenticated encryption. Envelope encryption. … Symmetric content encryption. Key derivation. Key rotation. … Revocation." | addendum §7 | Section 5. Each chunk has a key, the list of chunk keys is encrypted under a site key, and that key changes when a reader is removed | 1 |
| "Public-key encryption. … Access delegation. Secure key recovery." | addendum §7 | Keys wrapped to recipients and stored with the site; a paper key that opens them | 3 |
| "Protect metadata where practical. Be explicit about what remains visible to storage providers, including object sizes, transfer patterns, and network information. Do not claim complete metadata privacy unless it has been demonstrated." | addendum §7 | Names, the tree of directories, the title and exact sizes are hidden. Section 3 lists what stays visible. No metadata privacy beyond that list is claimed | 1 |
| "Access revocation. Key destruction. Account recovery. … Clearly distinguish removing a reference to content from deleting every distributed copy." | addendum §10 | Sections 8, 9 and 12. Revocation is described as what it is. A key can be destroyed; a copy on another computer cannot | 1 to 3 |
| "Support recovery mechanisms without introducing an unnecessary central authority." | brief §5 | Recovery from another own node, from a printed site key, and later from a paper key. No server, no account, nobody to ask. Section 9.4 says what that costs | 1, 3 |
| "Users should control: their identities, their cryptographic keys, … their trusted devices." | brief §5 | The person's key is made on the person's node and shown to nobody. It signs the list of the person's nodes | 2 |
| "Secure key management. Revocation mechanisms." | brief §16 | Sections 9 and 10. Key files stay as they are in stage 1; a lock for them is stage 4 | 1, 2, 4 |
| "One participant uploads encrypted personal files. Other nodes retain encrypted replicas. Only authorized identities can decrypt the files. Verify integrity, access restrictions, key rotation, and recovery behavior." | addendum §22, milestone 3 | Stage 1 shows the first four, and recovery only from another own node or a printed key. Stage 3 shows recovery after every node is lost | 1, 3 |
| "Prioritize security over convenience." "Do not expose personal data by default." "Measure performance rather than guessing." "Distinguish implemented features from planned features." | brief §22, rules 3, 12, 16, 17 | Everything starts switched off. The figures in section 15 are estimates and are marked so. What ran and what did not is labelled | all |

### 1.2 Non-goals

Not designed here, and not to be added to these stages:

- **More than one writer**, synchronisation and merging of changes. A sealed site
  has one publisher, as an open site has (brief §11 and roadmap step 7 are a
  separate step).
- **Groups** ("Group encryption", addendum §7). A site is shared with nodes, later
  with persons, one at a time.
- **Access for each file.** Whoever can read a sealed site can read all of it.
- **Search over encrypted data**, **deniability**, **hiding who talks to whom**, and
  **resistance to an observer of traffic**.
- **Managed storage for organisations** with administrators, audit trails and
  retention rules (addendum §6).
- **Erasure coding.** Copies are whole copies, as today.
- **Protection from a host that deletes.** Sealing changes nothing about
  availability. A host can still refuse, lose or withhold.

One addition was examined because it is cheap: a site's read key as a line of text
that can be printed (section 6.9). It needs no new cryptography and is in stage 1.

## 2. The design in one page

```mermaid
flowchart TB
    subgraph PUB["Publisher's node · holds the signing key of the site"]
        FILES["Files"] --> CUT["Cut into pieces of 256 KiB, pad the last one"]
        CUT --> SEAL["Seal each piece with a key of its own,<br/>derived from the piece and a secret only the publisher has"]
        SEAL --> MAN["Manifest: paths, sizes, and for each chunk<br/>its identifier and its key"]
        MAN --> SEALM["Seal the manifest the same way"]
        SEALM --> HEAD["Head: title, and the chunks of the manifest with their keys.<br/>Encrypted under the site's read key of this epoch"]
        SEAL --> LISTS["Lists: every ciphertext identifier and its length,<br/>sorted by identifier. No keys, no names"]
        SEALM --> LISTS
        HEAD --> ROOT["Root: the head and the lists"]
        LISTS --> ROOT
        ROOT --> REC["Signed site record: number, root, epoch,<br/>a commitment to the read key"]
    end

    REC --> HOST["Host · no key<br/>walks root and lists, fetches, verifies hashes,<br/>counts bytes, answers audits"]
    REC --> READER["Reader · has the read key<br/>fetches like a host, then opens head,<br/>manifest and chunks on its own disk"]
    PUB -. "read key, over the authenticated connection,<br/>when the reader asks and is entitled" .-> READER
```

- **Three kinds of key.** A site's signing key (**built**, `src/site.rs`) decides what
  the site is. A **read key** for each **epoch** opens the head. A **chunk key** for
  each chunk opens that chunk, and is written in the manifest.
- **Hosts work from the lists.** Replication, quotas, audits, withdrawal and site
  packages never touch a key. A reader fetches the same way and decrypts afterwards.
- **A read key reaches a reader over the connection that already exists** between
  paired nodes, when the reader asks. It is never part of a signed statement and,
  in stages 1 and 2, never stored with a host.
- **Removing a reader starts a new epoch at the next version.** Only the head is
  encrypted anew. Chunks that did not change keep their keys, which the removed
  reader knew, for content the removed reader could read anyway.
- **A person** is a key kept on paper. It signs the list of the person's nodes. No
  node holds it while it runs unattended.

### 2.1 The stages

| Stage | Adds | New dependency |
|---|---|---|
| 1 | Sealed sites. Hosts without keys. Read keys given by the publisher's node to marked own nodes and named nodes. Rotation. A printed read key | none |
| 2 | The person: a key on paper, a signed list of nodes, enrolment, revocation that a stolen node cannot forge. Any own node that holds a key may give it to another | none |
| 3 | Read keys wrapped to recipients and stored with the site. Recovery from the paper key after every node is lost. A reader that needs only a host | `x25519-dalek` |
| 4 | A lock for the key files, and with it the messages that wait on disk (W4) | `argon2`, or none |

Section 16 has the content of each stage and what would stop it.

## 3. Threats

### 3.1 Whom one has to trust

With a sealed site a person trusts:

- **The publisher's node, completely.** It sees every file and holds every key.
- **Every node that was ever given a read key, for ever,** with everything that was
  published while it had the key.
- **The account on each of those computers.** A program running as the person can
  read the key file (**built** state of the project: threat model, section 3).
- **This code**, which nobody outside has reviewed, and SHA-256, HMAC-SHA-256,
  ChaCha20-Poly1305 and Ed25519. From stage 3 also X25519.
- **The transport**, for the moment a key travels. A read key is sent inside the
  QUIC connection of the daemon (**built**, `tur-networkd/src/transport.rs`), which
  has had no outside review (tur-network.md, 10.4, item 27).

A person does **not** have to trust a host with content, names or the title. A
person still has to trust hosts with everything in the first row of the table
below, and still depends on them for the data being there at all.

### 3.2 Who learns what, and who can do what

The table describes the final design. "Stage n" marks what holds only from that
stage.

| Adversary | Learns | Can do | Cannot |
|---|---|---|---|
| **A curious host** | That the site is sealed. Its identifier and publisher. Each version's number and time. The epoch, and so when a reader was removed. The number of blobs and each one's length: full chunks, and the padded length of every last piece (one of 129 sizes). So: the total size to within a few per cent, roughly how many files there are, and a coarse size for each small file. Which blobs are new in each version, so how much changed and when, and that blobs which appear together were changed together. A good guess at which blobs are the manifest, because they change most often; and from their size a rough figure for the number of files and the length of their names together. Which nodes fetch from it, when and how much. Stage 3: how many recipients a version was wrapped to, rounded up | Refuse, delete, withhold the newest version, serve slowly, keep everything for ever, keep it after a withdrawal | Read a file, a name or the title. Tell from one version which chunks belong to one file, or in which order. Test whether a file it knows is stored. Change a byte without the change being found |
| **Hosts that work together** | The union of the above. They hold identical ciphertext, so comparing it adds nothing. Together they see every node that fetches | The same, in more places. Make "3 answered" mean one disk (**built** limit, tur-network.md 4.16) | Anything a single host cannot |
| **A host together with a former reader** | Everything the reader could read while it was a reader, in full, whether it had fetched it or not. For later versions: which chunks are unchanged, and their content | Read every chunk of a later version that has not changed since | Read a changed or new chunk, a new manifest, new names, or anything after a re-seal (8.3) |
| **A former reader, alone** | What it kept. If any host still lets it fetch: the same as the row above | Publish what it has | Read what is published after its removal and has changed. Publish in the site's name |
| **A stolen own node that holds no read key** | The trust list, addresses and the ciphertext it hosts (**built** state). No content | What a stolen own node can do today (threat model, section 2). Until stage 2: revoke the person's other nodes first | Read a sealed site |
| **A stolen own node that holds read keys** | Every sealed site it could read, all of it | Read later versions until the publisher starts a new epoch, and unchanged chunks after that. Stage 2: freeze the giving of keys among the person's nodes by revoking them, until the person uses the paper key | Read changed content of a later epoch. Stage 2: enrol a node, sign for the person, undo a revocation of itself |
| **A stolen publisher's node** | Everything, and the site's signing key | Publish in the site's name for ever. Test whether a known file was ever in the site. **The site is lost** (**built** limit: "a stolen site key is final") | Read other persons' sites it had no key for |
| **An observer of the network** | Addresses, times and volumes; the size of transfers in steps of a chunk | Block. Record the connection that carries a read key, and open it later if the key exchange of that connection is ever broken (3.3) | Read content or keys today |
| **A relay** | The same, and the node identifiers of both ends (**built** limit) | Delay, drop | The same |
| **A publisher that lies to a reader** | Nothing new | Publish harmful files, as in an open site. Remove a reader. Fill the reader's disk up to the limits | Show two readers different content under one signed record. Make a reader write outside the site. Make a reader accept a key that is not the site's |
| **A node that gives a wrong key** | Nothing | Waste one request | Have the key stored or used: it is compared with the commitment in the signed record first |
| **Another user of the same computer** | Nothing. The state directory is closed to them (**built**, `src/files.rs`), and the gateway does not serve sealed sites (7.6) | Fill the gateway's connections (**built** limit) | Read a sealed site |
| **A program running as the same person** | Every key in the state directory, so everything | Everything the person can | Nothing stops it. Stage 4 changes this only while the keys are locked |
| **Whoever finds the paper key** (stage 3) | With access to one host: every sealed site of the person | Enrol nodes, revoke nodes, publish in the name of recovered sites | — |
| **Loss of every node** (no adversary) | — | Stage 1: read again only with a printed read key of the current epoch; publish again only with an exported site key. Stage 3: recover both from the paper key and one host | Recover anything without one of those. That loss is final |

### 3.3 What this does not protect

- **The size and rhythm of a person's data.** A set of padded sizes is still a
  fingerprint. A host that knows a collection of some hundreds of files can
  probably recognise it by the sizes alone. No measurement of this exists for this
  design: **unknown**. Section 5.6 says what more padding would cost.
- **Old content from a removed reader.** See the second thing to know.
- **A reader's disk.** In stages 1 to 3 the read keys are in a file of mode 0600,
  like the node key today. Whoever has the disk of a computer that is not encrypted
  has the keys and the ciphertext together.
- **The future.** Chunks and heads are protected by 256-bit symmetric keys. A read
  key in transit is protected by the transport's key exchange, which the daemon
  builds without the post-quantum option (**built**, `tur-networkd/Cargo.toml`). From
  stage 3, hosts hold read keys wrapped with X25519 for as long as they like. Both
  can be opened by whoever breaks X25519 one day (question 10).
- **Availability, freshness and separate copies.** Unchanged from open sites.
- **What a host may be asked about data it cannot inspect.** Sealing means a host
  does not know what it holds. The legal questions of the evaluation's appendix
  have not been put to a lawyer (tur-network.md 10.4, item 46).

## 4. Where this departs from what was written before

`tur-network.md` 4.17 and position P5 of ADR-0030 describe encryption as "a random
key for each file … keys wrapped to recipients with HPKE and the wraps signed … no
convergent encryption", before stage 1 was accepted. The evaluation (part 2 B)
recommended the same with random nonces and 1 MiB chunks. This design keeps their aims and changes four things. Both
texts now point here.

| Earlier position | Here | Why |
|---|---|---|
| A random key for each file | A key for each **chunk**, derived from the chunk and a secret that only the publisher has | A file that changes in one place, or grows at its end, keeps its other chunks. Nothing a host or a reader holds allows the derivation to be repeated. The core is given its random bytes and has none of its own (**built**, `src/lib.rs`), and this needs none |
| No convergent encryption | Convergence **inside one site only**, under a secret | The known attacks need the secret (18.1). Nothing is shared between sites or between people |
| Random nonces, XChaCha20-Poly1305 | A fixed nonce, because each key encrypts one message. ChaCha20-Poly1305 | `ring` has no XChaCha20 (17). A key that is used once needs no nonce |
| HPKE wraps from the start | The existing connection first, wraps in stage 3 | Stage 1 then needs no new dependency. Wraps give hosts something to keep and attack later (9.5) |

### 4.1 Against the starting position for this design

The task that led to this document set a starting position. The design keeps its
outline and departs from it, or narrows it, in seven places.

| Starting position | Here | Why |
|---|---|---|
| Content is encrypted "before chunking" | Cut first, then encrypt each piece | A key that depends on a chunk needs the chunk first. Encrypting a whole file first would also change every later chunk when one byte changes |
| "Key and nonce derived from the site key and the plaintext chunk's hash" | The key is derived from the length and the hash of the **padded** bytes; the nonce is fixed | A key that meets one message needs no nonce, and a derived one adds nothing. Padding has to be inside what is hashed, or one key can meet two plaintexts (5.4) |
| The secret in that derivation is "the site key", which is also what readers are given | It is a secret that only the publisher has. Readers are given a separate read key, and chunk keys through the manifest | Otherwise a removed reader could go on deriving: testing whether a known file appears in later versions, and guessing the rest of a file it mostly knows (18.1). And a change of the read key would change every chunk |
| Key grants or wraps: "Decide, or stage them" | Staged: grants first, wraps in stage 3 | Grants need no new dependency and leave nothing with hosts. Wraps are what recovery needs, and they have a price (9.5) |
| Where the person's key lives was left open: every own node, one, or split | On paper, on no node | 9.2 |
| Keys at rest protected by a passphrase or the like, and W4 with it | A node that holds no read key at all is the first answer; the lock is stage 4 | 10.2. An unattended node cannot keep a secret from whoever has the machine. It can be built so that it has none |
| A new own node gets the person's sealed sites "without the publisher's node being online" | Only from stage 2, and only if some own node that holds the keys is on | In stage 1 the publisher's node is the one place that gives keys (6.8) |

The starting position said the person's key must not be the name ledger's owner key,
unless argued otherwise. It is not argued otherwise (9.6).

## 5. Cryptography

### 5.1 Algorithms

| Purpose | Algorithm | In `ring` 0.17 | Stage |
|---|---|---|---|
| Identifier of a blob | SHA-256 (**built**, `src/content.rs`) | yes | — |
| Signatures | Ed25519 (**built**, `src/keys.rs`) | yes | — |
| Deriving keys | HKDF-SHA-256 (RFC 5869) and HMAC-SHA-256 | yes | 1 |
| Encrypting chunks and heads | ChaCha20-Poly1305 (RFC 8439): 256-bit key, 96-bit nonce, 128-bit tag | yes | 1 |
| Wrapping a read key to a recipient | HPKE (RFC 9180), Base mode, single shot: DHKEM(X25519, HKDF-SHA256) `0x0020`, HKDF-SHA256 `0x0001`, ChaCha20Poly1305 `0x0003` | HKDF and the cipher yes. **X25519 with a stored private key: no** (17) | 3 |
| A key from a passphrase | Argon2id (RFC 9106) | no | 4 |

There is no compression anywhere. Compressed length depends on content, and that is
a leak.

One cipher is used for everything. AES-256-GCM would be faster on processors with
AES instructions and much slower on those without; hashing dominates the cost
either way (section 15).

### 5.2 The keys

```mermaid
flowchart TB
    PS["Person seed · 32 random bytes · on paper · stage 2"]
    PS --> PSIGN["Person signing key (Ed25519)<br/>signs the list of the person's nodes"]
    PS --> PREC["Recovery key (X25519) · stage 3<br/>its public half is in the person's record"]

    SS["Site seed · 32 random bytes · built · sites/&lt;site&gt;.key"]
    SS --> SSIGN["Site signing key (Ed25519) · built"]
    SS --> PRKS["Publisher's secret of the site<br/>never leaves the publisher's node"]
    GEN["Generation · 16 random bytes · changes on a re-seal"] --> CK
    PRKS --> CK["Chunk key · one for each distinct chunk<br/>written in the manifest"]

    KE["Read key of epoch e · 32 random bytes<br/>held by readers"]
    KE --> COMMIT["Commitment · in the signed record"]
    KE --> KH["Head key · one for each version"]

    KH -. opens .-> HEADB["Head"]
    HEADB -. "holds keys of" .-> MCH["Manifest chunks"]
    MCH -. "hold keys of" .-> FCH["File chunks"]
    NK["Node key (Ed25519) · built"]
    PSIGN -. "lists" .-> NK
    PREC -. "stage 3: opens wraps of" .-> KE
```

What each holder has:

| | Site seed | Publisher's secret | Read key | Chunk keys | Person seed |
|---|---|---|---|---|---|
| Publisher's node | yes | yes (derived) | yes | yes | no |
| Reader | no | no | yes | those in the manifests it opened | no |
| Host | no | no | no | no | no |
| Paper | — | — | stage 3: can open the wraps | — | yes |

Random bytes are drawn by the shell from the operating system and handed to the
core, as for node keys today. They are needed in three places only: a new read key,
a new generation, and from stage 2 a person seed. **The confidentiality of a chunk
does not depend on a random number drawn at the time of publishing.**

### 5.3 Derivations

`‖` joins bytes. `be32` and `be64` are big-endian integers of 4 and 8 bytes. Labels
are ASCII without a terminator; the zero byte after a label is written out. `site`
is the 32 bytes of the site identifier. HKDF is HKDF-SHA-256; every output is 32
bytes, so `HKDF-Expand(PRK, info, 32)` equals `HMAC-SHA-256(PRK, info ‖ 0x01)`.

The publisher's secret, from the site seed:

```text
PRK_site  = HKDF-Extract(salt = "tur-network/seal/1/site", IKM = site seed)
```

A chunk key, for the exact bytes `P` that are encrypted (5.5):

```text
k_chunk   = HKDF-Expand(PRK_site,
                "chunk-key" ‖ 0x00 ‖ gen(16) ‖ be32(len(P)) ‖ SHA-256(P), 32)
```

From the read key `K_e` of epoch `e`:

```text
PRK_e     = HKDF-Extract(salt = "tur-network/seal/1/epoch", IKM = K_e)
commit    = HKDF-Expand(PRK_e, "commit"    ‖ 0x00 ‖ site ‖ be64(e), 32)
K_salt    = HKDF-Expand(PRK_e, "head-salt" ‖ 0x00 ‖ site ‖ be64(e), 32)
salt      = HMAC-SHA-256(K_salt, be64(seq) ‖ P_head)
K_head    = HKDF-Expand(PRK_e, "head-key"  ‖ 0x00 ‖ site ‖ be64(e) ‖ be64(seq) ‖ salt, 32)
```

`seq` is the number of the version. `P_head` is the padded plaintext of the head
(6.3).

From the person seed (stage 2 and 3):

```text
PRK_p         = HKDF-Extract(salt = "tur-network/person/1", IKM = person seed)
person signing seed  = HKDF-Expand(PRK_p, "sign", 32)            Ed25519 seed
recovery private key = HKDF-Expand(PRK_p, "recovery-x25519", 32) clamped when used
```

No other label may be used with `PRK_p` without a decision record. Keybase derives a
user's signing, agreement and symmetric keys from one seed in the same manner
(18.2).

The site seed is used twice: as the Ed25519 seed (**built**) and as the input of
`PRK_site`. Ed25519 expands its seed with SHA-512; `PRK_site` is HMAC-SHA-256 under
a fixed label. No relation between the two is known. This is an assumption, and it
is listed in section 20.

### 5.4 Encrypting, and why no nonce repeats

Every encryption in stages 1 and 2 is one call:

```text
C = ChaCha20-Poly1305-Seal(key, nonce = twelve zero bytes, aad, plaintext)
    = ciphertext ‖ tag(16)
```

| What | Key | Associated data |
|---|---|---|
| A chunk | `k_chunk` | `"tur-network/seal/1/chunk"` |
| A head | `K_head` | `"tur-network/seal/1/head" ‖ 0x00 ‖ site ‖ be64(e) ‖ be64(seq)` |

The nonce is always zero. That is safe if, and only if, **no key ever encrypts two
different plaintexts**. The argument:

**Chunks.** `k_chunk` is a function of the site seed, the generation, the length of
`P` and the SHA-256 hash of `P`.

1. If two plaintexts differ, their lengths differ or their hashes differ, unless
   SHA-256 has a collision. So the inputs to HKDF-Expand differ.
2. HMAC-SHA-256 under a secret key gives unrelated outputs for different inputs. Two
   different inputs give the same 32 bytes with a probability of 2⁻²⁵⁶ for each pair.
3. So two different plaintexts get two different keys. Each key meets one plaintext.
4. If two plaintexts are equal, the key, the nonce and the associated data are equal,
   and so is the ciphertext. The second encryption shows nothing but that the two are
   equal. That equality is the deduplication, and it is the one thing given up on
   purpose (5.7).
5. Another site has another seed, and so another `PRK_site`. A re-seal has another
   generation.

It rests on three things: SHA-256 has no collisions; HMAC-SHA-256 is a pseudorandom
function; the site seed is secret. It does not rest on a counter, on stored state or
on a random number generator.

**The one way to break it in code** is to derive the key from bytes other than those
that are encrypted: for example to hash a piece before padding it, and then to pad
the same content in two ways. Then one key would meet two plaintexts, which is the
one failure this cipher does not survive. So the implementation has **one function** that
takes the padded bytes and does hash, derivation and encryption, and no interface
takes a hash or a key for a chunk from outside. Test T3 of section 13 holds this.

**Heads.** `K_head` is a function of the read key, the site, the epoch, the version
number and `salt`, and `salt` is a keyed hash of the version number and the whole
padded plaintext. Two different heads, even with the same version number after a
crash and a second attempt, get different salts and different keys, by the same
argument as above. The same head gets the same ciphertext. The salt is stored in
front of the head, in the clear. It is keyed, so it does not let a host test a guess.

**Usage limits.** Each key encrypts one message of at most 256 KiB. RFC 8439 allows
about 256 GiB under one key and nonce. A host cannot offer forgeries to a reader:
every blob is compared with its identifier first (**built**, `src/fetch.rs`).

**What the construction is.** A key derived from the message is message-locked
encryption; with a secret mixed in it is what Tahoe-LAFS has done since 2008 (18.1).
A nonce or key that is a keyed function of the plaintext is the idea of SIV
(RFC 5297). The parts and the argument are standard. **This exact combination, with
ChaCha20-Poly1305 and HKDF, has no published analysis that the research for this
document found.** An analysed deterministic cipher (AES-SIV, AES-GCM-SIV) is not in
`ring`, and the crates that have them say that they were never audited (17).

### 5.5 Padding

A file is cut into pieces of 262,144 bytes (**built** constant `CHUNK_SIZE`). Every
piece but the last is full. A piece of `n` bytes is padded with zero bytes to
`pad_len(n)`:

```text
pad_len(n):                      1 ≤ n ≤ 262144
    m    = max(n, 4096)
    E    = floor(log2(m))
    S    = floor(log2(E)) + 1
    mask = 2^(E − S) − 1
    return (m + mask) AND NOT mask
```

This is the Padmé rule (18.9) with a floor of 4,096 bytes. `pad_len(262144)` is
262,144, and no result is larger.

| Length of the piece | Padded to a multiple of | Wasted, at most |
|---|---|---|
| up to 4,096 | 4,096 exactly | 4,095 bytes |
| 4,097 to 8,192 | 256 | 6.25 % |
| 8,193 to 16,384 | 512 | 6.25 % |
| 16,385 to 32,768 | 1,024 | 6.25 % |
| 32,769 to 65,536 | 2,048 | 6.25 % |
| 65,537 to 131,072 | 2,048 | 3.13 % |
| 131,073 to 262,144 | 4,096 | 3.13 % |

So a padded piece has one of **129** lengths, and a sealed chunk, which is 16 bytes
longer, has one of 129 lengths from 4,112 to 262,160. **A length that this rule
cannot give is refused** by every node that reads a list (6.4). A publisher whose
software forgot to pad would be refused by its own hosts, and not leak quietly.

A reader takes the true length from the manifest and checks that the rest is zero.

### 5.6 What more padding would cost

| Padding | A host learns | Cost |
|---|---|---|
| None | The exact size of every small file and of every last piece | 16 bytes a chunk |
| **This design** | One of 129 sizes for each last piece; roughly the number of files | Under 6.25 % of each last piece; up to 4 KiB for each tiny file; at most 16 MiB for a site of 4,096 tiny files |
| Every piece padded to 256 KiB | The number of blobs only | 128 KiB for each file on average. A site of 1,000 files of 4 KiB grows from 4 MiB to 256 MiB |
| Small files packed together into full chunks | The total size only | Every version sends all small files again, because one changed file moves everything after it. A second way to store a file, with tests of its own |
| Extra blobs that nothing refers to | Less about the number of files | Storage for nothing. The format allows it already (6.4); no rule for it is designed |

The second row is in stage 1 because it is one function. The fourth is the one that
would remove the fingerprint of 3.3; it is question 2.

### 5.7 What deduplication gives away

Two equal chunks in one site, in one version or in different versions, are one blob.
A host therefore sees which blobs a new version shares with the last one. It would
see the same if chunk keys were random and unchanged chunks were kept by reference;
what a host sees is **which blobs are new**, and that follows from not sending
everything again, not from the derivation. The derivation adds one thing: content
that returns to an earlier state gets its earlier blob identifier back, and a host
that remembered identifiers can notice.

Nothing is equal across two sites, even of one publisher, and nothing across people.

## 6. Formats

All JSON is written once by whoever makes it, stored and carried as those bytes, and
parsed strictly: an unknown property makes the value invalid (**built** rule,
tur-network.md section 4). A content identifier is written as today, `b` and 53
characters. Keys and salts are lowercase hexadecimal. Nothing has been released, so
the existing formats that change here change without a new version number.

**The bytes of a JSON text.** The manifest, the head's text, the lists and the root
are hashed or encrypted, so the bytes that a writer produces are part of the format.
Equal content has to give equal bytes, or equal manifest chunks would not be one
blob, and a second implementation could not reproduce the first. The first version
of this document did not say what the bytes are, and the two implementations of
stage 1 agreed only because their libraries happen to write alike. The rule, for the
four texts of 6.2 to 6.5:

| | A writer writes |
|---|---|
| Encoding | UTF-8, without a byte order mark |
| Spacing | No space, tab or line end anywhere outside a string, and none after the text. The examples below are broken into lines for the page only |
| Properties | Every property that its section shows, in the order shown, and no other. None is optional: `wraps` is written as `null`, an empty file has `"chunks":[]` |
| Numbers | Whole numbers from 0, in decimal digits, with no sign, no leading zero, no fraction and no exponent |
| Strings | `"` is written `\"` and `\` is written `\\`. Every other character is written as itself, also outside ASCII. `/` is not escaped and nothing is written as `\u…`. Control characters cannot occur: no path, title or media type may hold one |
| Letters | Identifiers and hexadecimal digits in lower case |

That is what `serde_json` writes for a structure with its fields in that order, and
what Python writes with `json.dumps(value, separators=(",", ":"), ensure_ascii=False)`.
The vectors of T8 hold a path and a title outside ASCII, and a title with `"` and
`\`.

**A reader does not depend on that form.** It takes the bytes it was given, parses
them, and never writes them again to compare. It refuses an unknown property, a
missing one, one that is there twice, and a value of the wrong type. Another order
or spacing from another writer would be read; it would only give other identifiers.
The state files of 6.7 and the messages of 6.8 are not hashed, and are written as
every state file and message is today.

### 6.1 Sealed chunk

A piece `d` of a file or of the manifest, 1 to 262,144 bytes.

| Bytes | Content |
|---|---|
| `pad_len(len(d))` | ChaCha20 ciphertext of `P` = `d` followed by zero bytes (5.5) |
| 16 | The Poly1305 tag |

There is no header, no nonce and no length field. The key is `k_chunk` of 5.3, the
associated data that of 5.4. The identifier of the chunk is the content identifier of
these bytes, so it is a hash of ciphertext. A hash of plaintext is never stored
outside a sealed blob and never sent.

To open: compare the bytes with the identifier (**built**); check that the blob has
the length the manifest implies after padding; decrypt with the key from the
manifest; check that every byte after the true length is zero. Any failure refuses
the chunk (`TUR-NETWORK-SEAL-003`).

### 6.2 Sealed manifest

The plaintext is one JSON text:

```json
{"v":1,"kind":"sealed-manifest","files":[
  {"path":"notes/plan.txt","size":70000,"media_type":"text/plain",
   "chunks":[["b…","<64 hex digits: the chunk key>"]]}
]}
```

| Rule | |
|---|---|
| Order | Files sorted by the UTF-8 bytes of the path; no path twice (as `TreeManifest`, **built**) |
| Paths | The rules of `validate_path` (**built**, `src/content.rs`) |
| Media type | Chosen from the end of the path as for an open site (`media_type_for`, **built**, `src/content.rs`); a reader refuses one that is not of the form of a media type |
| Limits | At most 4,096 files; a file at most 1 GiB; all files at most 16 GiB; the text at most 16 MiB |
| Chunks | A file of `size` bytes has exactly `ceil(size / 262144)` chunks; an empty file has none |
| Membership | Every chunk named here is in the lists of the version (6.4), with the length `pad_len(n) + 16` for its piece of `n` bytes |

The text is cut into pieces of 262,144 bytes, and each piece is sealed as a chunk
(6.1). These are the **manifest chunks**. In one version a host cannot tell them from the
chunks of files. Over several versions it can guess: they are the blobs that change
most often.

### 6.3 Sealed head

The head is one blob of exactly 16,384 bytes.

| Bytes | Content |
|---|---|
| 32 | `salt` (5.3), in the clear |
| 16,336 | Ciphertext of `P_head` under `K_head` |
| 16 | The tag |

`P_head` is 16,336 bytes: a four-byte big-endian length, that many bytes of JSON, and
zero bytes to the end. The JSON:

```json
{"v":1,"kind":"sealed-head","site":"s…","seq":7,"epoch":2,"gen":"<32 hex digits>",
 "title":"Family photographs",
 "manifest":{"size":123456,"chunks":[["b…","<64 hex digits>"]]}}
```

| Rule | |
|---|---|
| `site`, `seq`, `epoch` | Equal to those of the signed record it was reached from, or the head is refused |
| `gen` | The generation the publisher used for this version (5.2). Only a publisher uses it |
| `title` | The rules of a title today: at most 80 characters, no control characters |
| `manifest` | `size` from 1 to 16 MiB; exactly `ceil(size / 262144)` chunks, so 1 to 64; each is in the lists |
| After the JSON | Every byte is zero |

To open: derive `K_head` from the read key, the record and the first 32 bytes; decrypt;
parse; check the rules. A reader does not recompute `salt`.

### 6.4 Sealed list

```json
{"v":1,"kind":"sealed-list","blobs":[["b…",4112],["b…",262160]]}
```

| Rule | |
|---|---|
| Content | Every sealed chunk of the version, of files and of the manifest alike, with its length in bytes. Nothing else is said about it |
| Order | By identifier, the 33 bytes compared as bytes, strictly rising within a list and from the last entry of one list to the first of the next. A node checks this in whatever order the lists reach it |
| Size | At least 1 entry and at most 8,192; every list but the last has exactly 8,192. No list is empty: a version with no file still has its manifest chunk |
| Lengths | Each is `p + 16` where 4,096 ≤ `p` ≤ 262,144 and `pad_len(p)` = `p`. A length that the padding cannot give is `TUR-NETWORK-SEAL-005` |
| The blob | Has the length the list says. A length that the padding can give and that the blob does not have is `TUR-NETWORK-SEAL-004`: the list and the blob contradict each other |
| Unreferenced | A blob that no manifest names is allowed, and readers ignore it |

Sorting by identifier removes the order of files and of chunks within a file. An
entry is 66 bytes, so a full list is about 0.52 MiB, below the limit for a blob.

### 6.5 Sealed root

```json
{"v":1,"kind":"sealed-root","head":"b…","lists":["b…"],"wraps":null}
```

| Rule | |
|---|---|
| `head` | The sealed head; its length is 16,384 |
| `lists` | 1 to 16 lists, in order |
| `wraps` | `null` in stages 1 and 2, and it has to be there: a root without it, or with anything else in it, is refused by the code of stage 1. From stage 3 the identifier of the wraps (6.10) |

The identifier of the root is the `root` of the site record. So the signature of the
site covers every byte of a sealed version, as it covers an open one.

### 6.6 The site record, and the rotation record

`SiteRecord` (**built**, `src/site.rs`) gets one more property, absent for an open
site:

```json
{"site":"s…","seq":7,"published_at":1800000000,"root":"b…","title":"","previous":"b…",
 "sealed":{"v":1,"epoch":2,"commit":"<64 hex digits>"}}
```

| Rule | Checked by | Code |
|---|---|---|
| An open site has no `sealed` property. `"sealed":null` is refused | everybody who opens the record | as any record that does not parse |
| If `sealed` is there, `v` is 1, `title` is empty, `epoch` is 1 or more and `commit` is 64 hexadecimal digits | everybody who opens the record | `-SEAL-004` |
| A record is sealed if and only if every other record of the site is | everybody, against **every record of the site that it holds**, earlier or later, also across numbers it never saw; the publisher's own tool always | `-SEAL-006` |
| `epoch` is not lower than in any earlier record, and not higher than in any later one | the same | `-SEAL-006` |
| Equal `epoch` means equal `commit`; another `epoch` means another `commit` | the same | `-SEAL-006` |

An unknown property inside `sealed` makes the record fail as any record with an
unknown property does, with the code of the record and not `-SEAL-004`: the strict
parser refuses it before any rule of this section is asked.

**A site is sealed from its first version or never.** An open site was readable by
its hosts; sealing it later would suggest a protection that its old versions never
had. The reverse would send plaintext to every host by one mistaken command.

A node that begins with a late record cannot check the one before it, as today
(tur-network.md 4.15). The lasting guard is the publisher's own software, which has
the previous record whenever it signs.

**The rotation record** is not a kind of its own. It is the first site record with a
higher `epoch`. It says: from this version on, a reader needs the key that fits this
`commit`. Hosts see it, and see nothing of who was removed.

### 6.7 Files on the node

| File | Content | Secret | Stage |
|---|---|---|---|
| `sealed-keys.json` | `{"schema_version":1,"kind":"tur-network-sealed-keys","keys":[{"site":"s…","epoch":2,"key":"<64 hex>","from":"<node id>" or null,"at":1800000000}]}`. At most 4,096 keys. Mode 0600, and refused if its group or others have any access, as the node key is (**built** rule, `src/keys.rs`) | **yes** | 1 |
| `sealed-sites.json` | `{"schema_version":1,"kind":"tur-network-sealed-sites","sites":[…]}`, and for each sealed site this node publishes: `{"site":"s…","gen":"<32 hex>","epoch":2,"rotate":false,"readers":[{"node":"<node id>","since":1800000000}]}`. `epoch` is that of the version published last, and 0 before the first. At most 256 readers | private | 1 |
| `person.json` | The person this node belongs to, and that person's records | no | 2 |
| `people.json` | Records of other persons a site is shared with | private | 2 |
| `node-enc-key.json` | The node's X25519 private key | **yes** | 3 |

**A key that came from anywhere else enters `sealed-keys.json` only after it matched
the `commit` of a valid signed record of that site and epoch.** The file never holds
a key that was merely claimed.

There is one exception, and the first version of this document contradicted itself
about it. **A publisher's node stores the key it has just made for its own next
epoch before any record of that epoch exists** (7.1): the record cannot be signed
before the key is safe on the disk. That key was made on this node from its own
random bytes, so nothing about it can be false. It is given to nobody until a record
of its epoch is signed and held, because a grant needs such a record (6.8).

A key leaves the file when no version that this node keeps uses its epoch any more.
That is the only deletion by "destroying the key" that one node can do alone. In
detail (`prune_keys`, `src/node/sites/sealed.rs`): whenever the kept
versions of a site change, the node deletes the keys of that site for epochs that no
kept version uses, if they are lower than the highest epoch in use. A key for a
later epoch stays, because it may have come before its version. On the publisher's
node the keys of the epoch published last and of the next one stay. If the record of
a kept version is missing, nothing is deleted. With `sealed_keys` switched off, every
key is deleted but those of sites that this node publishes.

`sealed-sites.json` is the only place that says that a site which has no version yet
is sealed. If it is lost before the first version, nothing on this node knows it, and
the files could be published as an open site. The program that publishes and the key
of the site close that gap (7.1, 14). After the first version the signed records say
it (6.6).

### 6.8 The key grant: `tur/key/1`

A protocol of its own, opened by a trusted node with `connect`. The node that opened
the stream sends `have` and `want`; the other answers each `want`, in order. An
answer that is not for the oldest open question ends the stream.

```json
{"type":"have","site":"s…","epoch":2}
{"type":"want","site":"s…","epoch":2}
{"type":"grant","site":"s…","epoch":2,"key":"<64 hex digits>","record":{ …envelope… }}
{"type":"none","site":"s…","epoch":2}
```

| Message | Meaning |
|---|---|
| `have` | "You may ask me for this key." Sent only to a node that is entitled, and only when there is a key to give: when a share is made, when an epoch starts, when the node gains `seal-keys`, and at each new connection. No answer |
| `want` | "Give me this key." |
| `grant` | The read key, and a signed site record of that site with that epoch, so that the key can be checked with nothing else at hand. It is the newest record of that epoch that is not withdrawn |
| `none` | Not given. The reason is never told, as with every refusal (**built** rule). "You are not entitled" and "I have no such key" are the same answer |

**A grant is not signed, and a key is never put in an envelope.** An envelope is a
statement that anybody may show to anybody (tur-network.md 10.4, item 37); a key in
one would leak at the first place that logs or forwards envelopes. A grant needs no
signature, because the key proves itself: `commit` computed from it has to equal the
one in the record that the site signed.

Who is given a key, in stage 1. All of these have to hold on the node that is asked:

1. It publishes the site: it has an entry for it in `sealed-sites.json`. The core
   never holds a site's signing key (the program around it does, **built**), so the
   entry stands for "holds the signing key". **In stage 1 only the publisher's node
   gives keys**; every other node answers `none`.
2. The asking node is trusted and not revoked.
3. Either it has the role `own-node` and the new ability `seal-keys`, or it is in
   the `readers` of that site and asks for the epoch of the version published last.
4. The node holds a record of that epoch that is not withdrawn, and the key for it.
   **The key of an epoch whose versions are all withdrawn is given to nobody.**

A node that fails 2 cannot open the stream at all (**built**, `src/admission.rs`).
If 1 or 3 fails, the person of the node that was asked is told
(`TUR-NETWORK-SEAL-007`). If only 4 fails, there is nothing to tell: the asker is
entitled and the key is not here, for example after the key file was lost. The asker
sees `none` in both cases.

A reader that is revoked is taken out of the `readers`, and a new epoch becomes due
(8.2). The ability `seal-keys` means nothing on a node of another person.

`seal-keys` is an ability like the four that exist (**built**, `src/record.rs`).
Pairing does not give it. The person adds it by hand, for an own node that is meant
to read.

Who asks. A node asks only if its setting `sealed_keys` is on; it is off by default,
and a node with it off holds no read key and ignores `have`. With it on:

- after `have` from an own node, it asks at once;
- after `have` from a peer, it tells its person that a sealed site is offered, and
  asks only when the person fetches that site;
- when it keeps or fetches a version whose epoch it has no key for, or waits for the
  key of a newer one (7.2), it asks the nodes that sent `have` for that site, when
  they connect and once an hour.

A node ignores `have` for a site that it publishes itself, and `have` with epoch 0.
It remembers at most 1,024 offers from one node.

The receiver opens the record as any site record, checks that it is of that site and
epoch, computes `commit` and compares. If it holds a record of that epoch already,
the key has to fit that one too. If it does not fit, nothing is stored, the
stream is closed, and the person is told (`TUR-NETWORK-SEAL-002`). `have` and `want`
count against the budget for questions about sites (**built**, `src/budget.rs`).

**The record that comes with a grant proves the key and nothing more.** It is not
put into the node's book of sites: the book takes a record only together with all of
its content (**built** rule), and a key stream must not be a second way to move it.
If the node was waiting for exactly this key (7.2), it then treats the record as it
treats any record that a node tells it of.

Stage 2 changes who is entitled and what a grant carries (8.4). It is a new protocol
name, `tur/key/2`, as the rule for versions says.

### 6.9 A read key as text

`tur-read:` followed by the base32 form (**built**, `src/encoding.rs`) of 75 bytes:

| Bytes | Content |
|---|---|
| 1 | `0x01` |
| 32 | The site identifier |
| 8 | The epoch, big-endian |
| 32 | The read key |
| 2 | The first two bytes of SHA-256(`"tur-network/seal/1/read-text"` ‖ `0x00` ‖ the 73 bytes before) |

That is 120 characters, for a sheet of paper or a QR code. It is shown only when the
person asks, by a command that says what it is. Whoever reads it can read the site as
it is now. It is taken in only if the node holds a record of that site and epoch, and
it is checked against `commit` like a grant. **It stops being enough when the epoch
changes**, and it has to be printed again then.

### 6.10 The key wrap (stage 3)

A read key encrypted to one recipient's X25519 public key with HPKE (5.1), single
shot:

```text
info      = "tur-network/seal/1/wrap" ‖ 0x00 ‖ site ‖ be64(epoch) ‖ kind
aad       = empty
plaintext = K_e (32) ‖ extra (32)
enc, ct   = SealBase(recipient public key, info, aad, plaintext)     32 and 80 bytes
```

| `kind` | Recipient | `extra` |
|---|---|---|
| `0x01` | A node's encryption key | 32 zero bytes |
| `0x02` | A person's recovery key | The site seed, so that publishing can be recovered as well |

Every wrap has the same length, so a host cannot tell the kinds apart. Both sides
refuse an all-zero result of X25519, as RFC 9180 section 7.1.4 requires.

The wraps of a version are one blob, named by the root:

```json
{"v":1,"kind":"sealed-wraps","site":"s…","epoch":2,"wraps":[
  {"to":"<32 hex digits>","kem":32,"enc":"<64 hex digits>","ct":"<160 hex digits>"}]}
```

| Rule | |
|---|---|
| `to` | The first 16 bytes of SHA-256(`"tur-network/seal/1/recipient"` ‖ `0x00` ‖ site ‖ be64(epoch) ‖ recipient public key). A recipient computes its own. A host cannot link one recipient across two sites or two epochs |
| `kem` | 32, which is `0x0020`. The number is there so that another mechanism can be added |
| Order, number | Sorted by `to`. The number of entries is 4, 8, 16 and so on up to 256, filled with entries that open for nobody: `enc` is the public half of a fresh key, `ct` is random |
| Signature | None of its own. The root names the blob and the site signs the root, so nobody but the publisher can add, remove or replace a wrap. HPKE in Base mode does not say who sent (RFC 9180, 9.8); the site's signature does |
| After opening | The key is checked against `commit`, as always |

Because the root names the wraps, **giving a new recipient a wrap means publishing a
version**: a new record, root and head, about 20 KiB, with the content unchanged. The
count of hosts that answered starts again for that version (**built** behaviour,
tur-network.md 4.16).

### 6.11 The person's record (stage 2)

A person's identifier is the public half of the person signing key, written as the
letter `p` and 52 characters. The **person's record** is what other documents called
"the signed list of a person's nodes". It is the certificate of every node in it. It
travels in the envelope (**built**, `src/envelope.rs`) with the kind `person-record`,
signed by the person signing key:

```json
{"person":"p…","seq":3,"issued_at":1800000000,"previous":"b…",
 "nodes":[{"node":"<node id>","keys":true,"enc":"<64 hex digits>" or null,"enrolment":"b…"}],
 "revoked":["<node id>"],
 "recovery":{"kem":32,"key":"<64 hex digits>"} or null}
```

| Property | Meaning |
|---|---|
| `seq`, `previous` | As for a site: from 1, one more each time, and the identifier of the record before. Two records with one number are reported and the second is refused. A lower number is never taken |
| `nodes` | At most 64, sorted by node identifier. `keys` says whether the node may be given read keys. `enc` is its encryption key, from stage 3. `enrolment` is the identifier of the node's own request (6.12) |
| `revoked` | At most 256, sorted. A node that is here never returns to `nodes`. A computer that is set up again gets a new node key |
| `recovery` | From stage 3: the public half of the recovery key |

The record holds **no labels and no addresses**. It still tells whoever is shown it
how many nodes the person has and their identifiers.

### 6.12 Node enrolment (stage 2)

A node asks to be listed. The request travels in an envelope of kind
`node-enrolment`, **signed by the node's own key**:

```json
{"person":"p…","node":"<node id>","enc":"<64 hex digits>" or null,
 "requested_at":1800000000,"nonce":"<32 hex digits>"}
```

The tool that signs a person's record adds a node only with such a request, signed by
that node, not older than ten minutes, with the same `enc`. So the person's key never
signs a node identifier that somebody typed, and a node is never listed without having
asked. Later readers of the record cannot check the request and do not need to.

Protocol `tur/person/1`, between a person's own nodes, and from peers for the first
message only:

| Message | Answer |
|---|---|
| `{"type":"latest","person":"p…"}` | `{"type":"record","record":…}` or `{"type":"unknown"}`. A peer is answered only if the person allowed that peer to see the record |
| `{"type":"announce","record":…}` | none |
| `{"type":"enrol","request":…}` | none. The person is told, with the node's fingerprint |

### 6.13 The paper key (stage 2)

The person seed, 32 bytes, and two check bytes: the first two bytes of
SHA-256(`"tur-network/person/1/words"` ‖ `0x00` ‖ seed). The 34 bytes are written as
34 words, one for each byte, from the list of 256 words that the name ledger uses for
fingerprints (**built**, `services/tur-names/src/words.rs`; the list never changes). A
wrong or misplaced word is found by the check bytes with a probability of 65,535 in
65,536.

### 6.14 Limits

| Limit | Value | Why |
|---|---|---|
| A piece of plaintext | 262,144 bytes | `CHUNK_SIZE`, **built** |
| A sealed chunk | 4,112 to 262,160 bytes, 129 lengths | 5.5 |
| A head | 16,384 bytes | 64 manifest chunks and a title fit in less than 9 KiB |
| A manifest | 16 MiB | 4,096 files and 65,536 chunks need about 12 MiB |
| Entries in a list, lists | 8,192, 16 | 131,072 blobs; a full site has fewer than 70,000 |
| Files, file size, site size | 4,096, 1 GiB, 16 GiB | **built** limits of open sites, counted in plaintext |
| Read keys on a node | 4,096 | |
| Readers of a site | 256 | The limit of the wraps |
| Nodes of a person | 64 | `max_peers`, **built** default |

### 6.15 Error codes

A new topic, `TUR-NETWORK-SEAL`, in the registry (**built**, `src/codes.rs`). No other
node is ever told one of them.

| Code | Condition |
|---|---|
| `-SEAL-001` | No read key for this site and epoch |
| `-SEAL-002` | A key that was given or typed does not fit the signed record; the record that came with it is of another site or epoch; a typed key has a typing error, or no record of its site and epoch is held |
| `-SEAL-003` | A sealed blob with the right identifier does not open: wrong tag, a length other than its piece needs, or padding that is not zero. The fault is the publisher's |
| `-SEAL-004` | A root, list, head, manifest or record's `sealed` part is not of the form described, or two of them contradict each other: a chunk that no list names, a blob whose length is not the one its list says, a head for another site, version or epoch. Also: content sealed under another generation than the site has now is not signed (7.1) |
| `-SEAL-005` | A list names a length that the padding rule cannot give |
| `-SEAL-006` | A sealed site would become open or the reverse; an epoch went back; two keys for one epoch |
| `-SEAL-007` | A node asked for a key it is not entitled to. Told to the person of the node that was asked, never to the asker |
| `-SEAL-008` | A sealed site was offered for hosting and this node does not host sealed sites for that node. Told to the host's person; the offering node gets the one refusal a host ever sends (7.4) |
| `-SEAL-009` | The gateway was asked for a sealed site. In the log of the daemon only (7.6) |
| `-SEAL-010` | The key file cannot be read, or others can read it, or it is full |

A value that the strict parser refuses before any of these rules is asked (an unknown
property, `"sealed":null`) fails with the code of the thing it is in, as before.

## 7. How the existing parts work on a sealed site

### 7.1 Publishing

On the publisher's node, by the command that publishes today, with one more word
(`--sealed` at `site create`; a sealed site needs no word afterwards). The core is
given the files, the time, and 48 random bytes that it uses only if a new read key or
generation is due.

The core's node does not hold the site's signing key and does not read files; the
program around it does both (**built** division). So publishing is a conversation
between the two, in this order:

1. **Prepare.** The program asks the node to prepare the next version, with 48 fresh
   random bytes. If `rotate` is set, or there is no usable key for the site, the
   node makes the key of the next epoch and has it **written to `sealed-keys.json`
   before anything else happens**. If the site's entry was lost, it makes a new one
   with a new generation and no readers. Otherwise the random bytes are dropped.
2. **Seal.** With the site's seed and the generation of the entry: for each file, in
   the order of the paths, read pieces of 262,144 bytes; pad, seal and store each;
   remember its identifier, length and key. Never more than one chunk is in memory
   (**built** behaviour of `TreeBuilder::add_file`). Write the manifest; cut, seal
   and store it. Sort all identifiers, drop repetitions, write and store the lists.
3. **Prepare again.** Sealing can take long, and a reader may have been removed or a
   re-seal asked for meanwhile. The second call makes a key if one became due.
4. **Sign.** Take the number after the last record and the newest key of the site.
   Write the head with the title; compute `salt` and `K_head`; seal and store it.
   Write and store the root. Sign the record, with an empty title and the `sealed`
   part. **Content that was sealed under another generation than the entry has now
   is not signed** (`-SEAL-004`): a re-seal was asked for while it was being sealed,
   and the program starts again at 2.
5. **Publish.** Give the record to the node. It checks that the site is one of its
   sealed sites and that it holds the key that fits the record, pins the version as
   published, sets `epoch`, clears `rotate`, and tells the entitled nodes that are
   connected.

A version whose key is lost can be read by nobody, the publisher included. That is
why the key is written in step 1 and the record is signed in step 4. **The program
must not go on to step 4 if the key file could not be written.** The node asks for
the file to be written and cannot see whether that worked; the program can.

In the daemon this is `prepare_sealed`
(`services/tur-networkd/src/daemon.rs`). It is called before the files are sealed and
again before the version is signed. Each time it tries once more to write what could
not be written before, because the node asks for the writing of a key only once. If
that fails, the command fails and nothing is published. **Ran** for the first call, with
a key file that cannot be written. That the second call stops the signing is
**written**.

Two more duties of the program, because the core cannot do them:

- It records that a site is sealed in its own entry for the site, beside the
  directory and the title, when the site is created. It refuses to publish as open a
  site that either its own entry or `sealed-sites.json` calls sealed. Without this,
  losing `sealed-sites.json` before the first version would let one command send the
  plaintext to every host (6.7). **Ran**: the daemon's
  entry is a file beside the key of the site, `sites/<site>.sealed.json`, so that it
  goes where the key goes. It is written before the key. If it cannot be read, nothing
  is published. If only this file says that a site without a version is sealed, the
  daemon tells the node again. The command line of the core can publish open sites
  while the daemon is stopped; it refuses a site that has this file, whatever is in
  it (`check_open`, `src/cli/sites.rs`), and also when it cannot tell whether the file is
  there (that last case: **written**).
- The key of a sealed site says that the site is sealed, so that the fact goes
  wherever the key goes and the function that signs an open version can refuse it
  (14). **Ran**: `SiteSecret` carries it, `sign_version`
  refuses it, and the daemon (`is_sealed`) and the command line of the core
  (`check_open`) ask for it before anything is stored.

By a reading of the code, the order holds in the daemon (`publish_sealed`, `seal`, `sign_sealed`,
`publish_content`, `rotate_site`): the open path is left before anything is stored if
the entry, the list or the newest record calls the site sealed; only sealed chunks are
stored; the key is on the disk, or the command has failed, before the sealing and
again before the signing, and between that second check and the signing the daemon
takes no other request; `site rotate` goes through the same check. A stop at any point
leaves blobs without a pin, or a key without a version, and never a version without
its key (12). Two heads never share a key, by 5.4 and not by anything the daemon does.

One hazard is older than sealed sites and is the same for open ones (**built**): if the
record is signed and given to the node, and `sites.json` then cannot be written, the
command fails although peers may have been told of the version. After a stop, the next
attempt signs another record with the same number. For a sealed site its head has
another salt and another key, and nothing readable is lost; nodes that saw both
records refuse the second (tur-network.md, 4.15).

The title that a person gives a sealed site is in the head, sealed. The program's own
entry holds it in the clear on the publisher's node, as that node holds the files.

### 7.2 Copies on other nodes

Nothing in `tur/host/1` changes. A host is offered the signed record and a number of
bytes, as today. It sees from the record that the site is sealed.

The walk from a pin (**built**, `src/blobstore.rs`) and the download (**built**,
`src/fetch.rs`) learn one more shape. For a sealed version they go from the root to
the head and the lists, and from the lists to the blobs. The lengths are in the lists,
as they are in the manifests of an open site, so a host knows what it will store
before it asks for a chunk, and gives up if it is more than was offered. A pin records
whether its root is sealed; nothing guesses from the bytes.

**A reader fetches exactly as a host does.** It needs no key to fetch, and it stores
ciphertext. So a node can hold a complete sealed site and read nothing of it. That is
the normal state of a host and a possible state of a reader whose key has not come.

**A node never gives up a version it can read for one it cannot.** A node keeps one
version of a site that its person fetched, and a newer one takes its place (**built**
for open sites). For a sealed site that is safe only if the newer one opens:

| The node | A newer version arrives | |
|---|---|---|
| keeps no version of the site, or one it has no key for | It is fetched and kept, with or without a key | Nothing readable is lost |
| can read what it keeps, and holds the key of the newer epoch | It is fetched and opened: the head and the manifest are decrypted and checked against the lists. If that works, it takes the place of the old one. If not, the old one stays and the person is told (12). A file chunk that does not open is found only when the file is read | **ran** |
| can read what it keeps, and holds no key for the newer epoch | **The old version stays.** The node notes that a newer one exists, tells its person once, and asks for the key (6.8). When the key comes, the row above applies | **ran** |

The last row answers a fault that a reading of the code found: the code as first
written fetched the newer version, dropped the one it could read, and deleted the old
key with it. A reader who was away during a rotation then read nothing until the
publisher's node was reachable, and nothing ever again if it was gone. A reader that
was removed lost its copy in the same way, which the person did not ask for: a person
who wants a copy gone withdraws or asks, and this design never promised that a key can
be taken away.

In the code (`must_wait`, `wait_for_key` and `key_arrived`,
`src/node/sites/sealed.rs`):

- "Can read" means that the head and the manifest of the kept version open with the
  key that is held. It is asked before a fetch begins and again before a version takes
  the place of another, because a key can go in between.
- A kept version counts as readable also if its root, a list, its head or its manifest
  is missing, damaged or cannot be read from the disk (`is_worth_keeping`,
  `src/sealed.rs`: **ran** for a damaged blob; for a disk that gives an error,
  **written**). Its key is still good, and
  what is missing can be fetched again. A version that is here as a whole and does not
  open is worth nothing and is replaced.
- One newer version is remembered for a site, the newest. It counts when a further
  record is checked: another record with its number, or an epoch that goes back, is
  refused. It is forgotten when the site is given up, when it is withdrawn, and when a
  version at least as new has been kept or has turned out not to open.
- It is in memory only. After a restart the node learns of it again from the first
  node it asks for the newest version, and tells its person once more. Until then a
  printed key of that epoch is refused, because there is no record to compare it with.
- A person who asks for the site by hand is told that the fetch failed for want of a
  key (`-SEAL-001`). The kept version stays.
- What a node hosts for others follows its own rule and is replaced as before. If the
  node also reads that site, the record of the version it reads is kept beside the
  chain in `sites.json` (`aside`), because the chain may no longer lead to it.
- With `sealed_keys` switched off the keys are deleted, so nothing is readable, and the
  first row applies.

No other node can use this against a reader. A record needs the signature of the site,
so only the publisher can make a reader wait, and for the publisher that is the same
as removing the reader. One record waits for each site that is read here, and the
nodes it could be fetched from are peers. What costs something is the question "can
read": it opens the head and the manifest of the kept version each time a newer record
is told, by any trusted node. **Not measured.**

Two limits:

- **The rule holds in memory, not across a stop.** When a key arrives, the node asks
  for `sealed-keys.json` to be written and does not wait to hear that it was. A
  reader's node that could not write the file, took the newer version, and then
  stopped, starts again without the new key and without the old version. The daemon
  says which files it could not write (`status`) and tries again. The publisher's
  own node is protected from this by 7.1; a reader's is not.
- **The person's own word still gives up a readable version**: `site unpin`, `site
  import --replace-readable`, and `settings set sealed_keys false`. The daemon says what
  is lost before it does the first or the last (7.7); the second is itself the word.

**Importing a package keeps the same rule** (`check_readable`, `src/package.rs`: **ran**,
in the core and through a daemon). The import is refused if the kept version opens and the one in
the package does not. The person can take it anyway with a word of its own.
What is kept only for others is no obstacle, as above.

Because whole versions are fetched and reading is local, **a host does not learn which
file a reader opens, or when.** It learns that the reader follows the site.

### 7.3 Audits

Unchanged. The question is the SHA-256 of a fresh number and a blob (**built**,
`src/exchange.rs`); the blob is ciphertext; the publisher holds the same ciphertext
and needs no key to compare. The first audit includes the root where it included the
tree manifest. Everything an audit cannot show (tur-network.md 4.16) stays as it is.

### 7.4 Quotas, and who hosts sealed sites

Quotas count the bytes that are stored, so ciphertext with its padding.

A host cannot look at what it keeps for a sealed site. So hosting it is a separate
decision: a setting `hosting_sealed`, with the values `nobody`, `own-nodes` and
`everyone-allowed` (every node that has `blob-store`). It starts at `own-nodes` when
hosting is switched on. An offer that it excludes is refused with the one code a host
ever sends (`TUR-NETWORK-HOST-003`); the host's own person is told why
(`TUR-NETWORK-SEAL-008`). Question 6 asked whether that default is right, and the
owner's answer is that it is.

**Narrowing the setting deletes.** When `hosting_sealed` is changed so that it
excludes a node, the sealed sites kept for that node are given up at once and their
blobs are collected, exactly as when hosting is switched off or the node loses
`blob-store` (**built** rule, extended; **ran** with a daemon). The publisher learns it at
its next audit. A person who narrows the setting by mistake has destroyed copies that
others relied on, so the command that changes it has to say so first (`settings set
hosting_sealed`, 7.7: **ran**).

### 7.5 Withdrawal, deletion and packages

A withdrawal is signed by the site and works as today. For a sealed site there are
now three kinds of deleting, and they differ:

| Act | What it does | What it does not do |
|---|---|---|
| Unpin and collect | Deletes this node's copy | Touch any other copy |
| Withdraw | Asks honest holders to stop and to delete what they only hosted | Reach a node that is not honest, or a reader's own copy |
| Destroy the read keys of the epochs in use | Makes this node unable to read | Anything to another node's key. Every reader has to do it, and nobody can check that one did |

"Destroying the key deletes the data" is true only for a person who is sure of every
node that ever held the key.

A site package (**built**, `src/package.rs`) of a sealed site holds the records and
the ciphertext and no key. It can be checked and imported without one, and it can be
carried on a disk that is not trusted. A command of its own writes a sealed site as
plain files into a new directory that only the person can enter; it says that the
files leave the protection there.

### 7.6 The gateway

**The gateway does not serve sealed sites, and it answers for one exactly as for a
site this computer has never heard of**: the same status (404), the same head and the
same body, by identifier and by name. `TUR-NETWORK-SEAL-009` is written to the log of
the daemon and is in no answer.

The first version of this document said "404, as for a site that is not there;
`-SEAL-009` in the log", and could be read as an answer of its own for sealed sites.
There must be none. Every user and every program of the computer can ask the gateway
(**built** limit, tur-network.md 5.5), and site identifiers are not secret. An answer
that differed would tell each of them that this computer holds that site, and on a
reader's node that is the fact that its person reads it. The price is paid by the
person who owns the node: the browser says that there is no such site, and the reason
is in the log and in `site status`.

In the code (`browsable` in `services/tur-networkd/src/sites.rs`; `note_sealed` in
`gateway.rs`; **ran** on the publisher's node): a sealed site is left out of what the daemon
hands to the gateway, by the mark on the pin and by the record, on a node with the
key as on one without. When a request finds no site, the gateway looks in a separate
list of the sealed sites that are known here, only to write the line in the log, at
most once a minute for each site. Nothing that a browser sends makes that list or the
log grow beyond that. T20 compares the answers by identifier byte for byte; by name
it compares the status and the words.

**Not measured:** whether the look in the list, and once a minute the line in the log,
make the answer for a sealed site later than the answer for an unknown one by a time
that another program on the computer could measure. If it does, the line has to be
written after the answer is sent.

Serving a sealed site there would hand the plaintext to exactly the neighbours it was
sealed against. It can be served once the gateway knows who asks, which is open
question 10 of tur-network.md, option (b). That is a condition, not a stage of this
design.

### 7.7 Command line and control socket

In outline; the daemon's `control.rs` and `cli_sealed.rs` are the reference.

**The commands of stage 1 in this table are in the daemon.** The tests give most of them
through the control socket, as the command line does. As a program, typed with its
arguments, only `site read-key show`, `site read-key take` and `site unpin --yes` **ran**
for a sealed site. `site cat` of a sealed site, `settings set sealed_keys false` with keys
to delete, and `--replace-readable` through the daemon are **written**.

The core's node takes eight requests from the program around it
(`SealedCommand`, `src/node.rs`): create, prepare, share, unshare, rotate, re-seal, take
a printed key, and set the two settings. The daemon passes all of them on. Where the
commands are more exact than the table:

- `site unshare`, `site reseal`, `site unpin` of a copy that can be read, and `settings
  set` where it deletes something, are refused without `--yes`, and the refusal says
  what would happen
  (`TUR-NETWORK-CTRL-006`).
- `site reseal` needs the files. It takes the directory of the last version if no other
  one is named, and says how many bytes are stored and sent again.
- `site rotate` signs what is sealed already once more, with a new head.
- The ability is given with `peer set NODE --abilities …,seal-keys`.
- `site cat` is a command of the core's program, `tur-network`. It only reads, so it
  works while the daemon runs. That program can also show a sealed site and export and
  import its package. It refuses to publish as open a site that `sealed-sites.json` or a
  held record calls sealed, or whose key or entry of the daemon does (7.1).
- `site share` says that a reader also needs `blob-fetch`, here or at a host.
- `site read-key show` and `take` send the key through the control socket, as text in
  a JSON message. The socket has mode 0600 in a directory of mode 0700 (**built**), so
  that is no wider than `sealed-keys.json` itself (10.1).
- `site read-key show` says that the key is for one epoch, and that it has to be
  printed again when the site is in another (6.9). `site rotate` says so too. In
  stage 1 the printed key is the only way back after every node is lost, so a key
  that was printed once and has gone stale is a loss that nobody notices in time.
- `site read-key take` reads one line from the standard input and takes no argument
  (**ran**). An argument would stand in the list of
  processes, which every user of the computer can read, and in the history of the shell.
- `site open` writes into a directory that it makes itself, of mode 0700, with files
  of mode 0600. It refuses a directory that exists, also where a symbolic link has
  that name, and the rules for paths keep every file below it. If it fails, what it
  wrote is removed.
- `site unpin` gives up this node's copy and, with it, the read keys of the site
  (6.7). For an open site that costs a download, and nothing is asked. For a sealed one
  it can cost the site: the key comes back only from the publisher's node, if that still
  exists and still gives this node keys, or from a printed key. So when the kept version
  can be read here in the sense of 7.2, it is refused without `--yes`, and the refusal
  says this (**ran**). On the publisher's own node nothing
  is asked, because the keys stay. `site unpin` of the core's program asks nothing; it
  leaves the key file as it is, and the daemon deletes the keys the next time the kept
  versions of the site change.

| Command | What it does | Stage |
|---|---|---|
| `site create --sealed` | A sealed site. It cannot be changed afterwards | 1 |
| `site share SITE --with NODE`, `site unshare …` | Adds a node to the readers; removes it and sets `rotate`. Both say what they do not do | 1 |
| `site rotate SITE`, `site reseal SITE` | A new epoch at once, with a new version of the same content; a new generation, which stores and sends everything again | 1 |
| `site open SITE --to DIRECTORY`, `site cat` | Plain files out of a sealed site | 1 |
| `site read-key show SITE`, `site read-key take` | 6.9 | 1 |
| `settings set sealed_keys`, `hosting_sealed`; `peer set NODE --abilities …,seal-keys` | Two settings and one ability. `sealed_keys` and the ability start off; `hosting_sealed` starts at `own-nodes` | 1 |
| `person create`, `person show`, `person join`, `person enrol`, `person revoke` | Section 9 | 2 |
| `site share SITE --with-person PERSON` | A share with every node of a person | 2 |
| `person recover` | Section 9.4 | 3 |

New notices for the person: a sealed site was offered; a key arrived; a key is missing
for a version that is here; a key did not fit; a rotation is due; a node was suspended
or brought back.

## 8. State machines

### 8.1 A read key on a reader

One machine for each site and epoch.

```mermaid
stateDiagram-v2
    [*] --> Unknown
    Unknown --> Offered: have, from an entitled source
    Unknown --> Needed: a record with this epoch is held and no key
    Offered --> Asked: own node at once · peer when the person fetches
    Needed --> Asked: a source that sent have is connected
    Asked --> Held: grant, and the key fits the record
    Asked --> Refused: none
    Asked --> Refused: grant that does not fit · the person is told
    Refused --> Asked: next connection, or an hour later
    Held --> [*]: no version kept here uses this epoch any more · the key is deleted
```

The node that is asked keeps no state for a request. It decides each `want` on what
its trust list and its `readers` say at that moment.

`Held` ends only when the version is no longer kept. While a newer version waits for
its key (7.2), the older one is kept, so its key is too.

### 8.2 Removing a reader, and rotation

One machine for each sealed site, on its publisher's node.

```mermaid
stateDiagram-v2
    [*] --> Steady
    Steady --> Due: a reader is removed
    Steady --> Due: an own node with seal-keys is revoked, or loses the ability
    Steady --> Due: the person asks
    Due --> Steady: the next version is published under a new epoch
```

- In `Due` the removed node is answered `none` at once. Nodes that are still entitled
  are still given the old key: they may need it for the version that is there.
- A reader that is revoked is removed from the `readers` of every site, as if the
  person had removed it, and each of those sites becomes `Due`. An own node that
  loses `seal-keys`, or stops being an own node, makes every sealed site `Due`.
  `Due` is written to `sealed-sites.json` at once, so a restart does not forget it.
- **Nothing new exists between `Due` and the next version**, so waiting for the next
  version loses nothing. `site rotate` publishes one at once for a person who wants
  the hosts to see the new epoch now.
- A new epoch costs one head, one root and one record, about 17 KiB, if the content is
  the same. Chunks keep their keys.
- A revocation that was made on another own node counts when the publisher's node
  hears of it (**built** path, `src/revocation.rs`). **A version that is published
  before that is readable by the revoked node.** No design without a common clock or a
  common place avoids this.

### 8.3 A re-seal

`site reseal` draws a new generation and a new epoch and publishes from the files.
Every chunk gets another key and another identifier; everything is stored and sent
again; hosts drop the old blobs when the new version is complete (**built**
behaviour). After it, a removed reader's old chunk keys open nothing in the new
version.

It helps in one case only: the removed reader had **not** fetched everything, and no
host keeps the old blobs for it. Whether a host deleted them cannot be checked.

### 8.4 Enrolment and revocation with a person (stage 2)

How one honest node regards another node `X` of the same person:

```mermaid
stateDiagram-v2
    [*] --> Paired: paired as own node · no person record lists X
    Paired --> Listed: a person record lists X
    Listed --> Suspended: a revocation of X by a listed node, made under the newest record
    Suspended --> Listed: a newer person record lists X
    Listed --> Revoked: a newer person record has X among the revoked
    Suspended --> Revoked: the same
    Revoked --> [*]
```

- Only a **listed** node with `keys` is given read keys. A suspended node is given
  none and is dropped from the trust list as a revoked node is today.
- **A revocation by a node is a suspension.** It works at once, it can be passed on by
  any node, and it is believed if its signer is listed in the person's newest record,
  whether or not the two nodes ever paired. It names the number of the record it was
  made under, and it ends when a newer record exists.
- **A person's record settles it.** Whoever signs a new record is shown every
  suspension and decides, node by node, what the list is.
- A grant in `tur/key/2` carries the giver's newest person record and every suspension
  the giver knows. The receiver applies them **before** it stores the key. So a key
  never reaches a node that knows less about revocations than the node that gave it,
  and from stage 2 **every listed node that holds a key may give it** to another
  listed node. This is what lets a new own node get the keys while the publisher's
  node is off.

Enrolment of a new node `N`:

| Step | Where | What happens |
|---|---|---|
| 1 | `N` and an own node `A` | They pair as own nodes, with the six digits, as today (**built**) |
| 2 | `N` | `person join p…`. The person identifier comes from `A` and the person confirms its fingerprint. `N` signs an enrolment request and sends it to `A` |
| 3 | `A`, or any own node | The person sees `N`'s fingerprint and the request, and types the paper key |
| 4 | the same node | The next person record is signed with `N` in it. The seed is cleared from memory |
| 5 | all own nodes | The record is passed on. `N` is listed. Nodes that hold keys answer its `want` |

A request that is not answered within ten minutes is void and nothing has changed.

## 9. The person

### 9.1 What a person is, and what the key is for

Today a person is "the nodes I paired as my own", each node with its own opinion
(**built**, `src/trust.rs`). From stage 2 a person is a key, and one signed list.

The person's key does four things and nothing else: it lists a node, it removes a
node for good, it brings back a node that another node suspended, and from stage 3 it
names the recovery key. It never encrypts or signs content, and it is never used by a
program that runs unattended.

### 9.2 Where the key lives

**On paper, and on no node.** It is made on a node, shown once as 34 words, checked by
typing some of them back, used to sign the first record, and cleared. Afterwards it is
typed when the person adds or removes a node, and cleared again.

| Option | A stolen node gives the thief | Adding a node needs | Verdict |
|---|---|---|---|
| On every own node | The person | Any own node | Rejected. The key above the nodes would be exactly as safe as the least safe node, which is the state it was meant to end |
| On one chosen node | The person, if that node is the one stolen. An always-on node is the likely choice and the likely loss | That node | Rejected as the default |
| **On paper only** | Nothing of the person | The paper | **Proposed** for stage 2 |
| On a chosen node, encrypted under a passphrase | Nothing, unless the passphrase is weak or was captured | That node and the passphrase | Possible with stage 4. Question 4 |
| Split among several holders | — | Several of them | Not planned. The evaluation found no audited library (section 7) |

Every act of the person's key is an act the person attends: somebody is at the
keyboard, adding or removing a computer. So the key never has to be available to a
program on its own, and an always-on node loses nothing by not having it.

The cost is plain. Adding a computer means fetching a sheet of paper. **The node on
which the words are typed sees the key.** If that node is compromised at that moment,
the person is.

### 9.3 A stolen node

What a stolen node `X` holds depends on what it was:

| `X` was | It holds | What the person does | What that achieves |
|---|---|---|---|
| A host without `sealed_keys` | Ciphertext, the trust list, addresses | Revokes `X` on any node | `X` is dropped. No sealed content was exposed |
| A reader | Every read key it was given, every manifest it opened, and with them every chunk key | Revokes `X`. The publisher's nodes mark every sealed site `Due` | `X` gets no new key. Versions after the next publish are closed to it where they changed |
| A publisher | All of that, and the site seed | Revokes `X`, makes a new site, publishes there, withdraws the old one, tells the readers by other means | The old site is lost (**built** limit). The thief can publish in its name and can test guesses against its old ciphertext |

**What revocation can promise, in one sentence:** a revoked node is given no key from
then on, and what is published after the next rotation and differs from what was there
is closed to it. It keeps everything else for ever.

What changes with stage 2:

- In stage 1 a stolen own node can revoke the others first, and it is believed
  (**built** limit, tur-network.md 4.12). From stage 2 that is a suspension. It
  **freezes**: no read keys move among the person's nodes while nodes suspend each
  other. It cannot be made permanent, it cannot add a node, and one record signed with
  the paper key ends it.
- The freeze is the price. A thief can stop new keys from reaching the person's nodes
  until the person finds the paper. Content that is already readable stays readable to
  the nodes that have the keys.
- Other people's nodes can learn that `X` is no longer the person's, from the record,
  if the person lets them see it. Today each of them revokes by hand.

### 9.4 Losing every node

The briefs ask for recovery "without introducing an unnecessary central authority".
There is none here, and this is what that costs.

| Stage | With what | The person gets back | The person does not get back |
|---|---|---|---|
| 1, 2 | Nothing | Nothing. The hosts hold every byte and nobody can read it | Everything |
| 1, 2 | A printed read key of the current epoch (6.9), and one host that admits a new node | Reading that site | Publishing to it, unless the site key was exported too (**built** in the core's command line: `site key export`) |
| 2 | The paper key | The person: a new node can be listed and the old ones revoked | Any data. **The person's key signs. It opens nothing** |
| 3 | The paper key, and one host that admits a new node | Reading and publishing, for every sealed site that was published after the recovery key was set | Sites the person cannot name and no reachable host holds; whatever was published before the recovery key existed |
| any | Neither paper nor node | Nothing | **Everything, for good** |

Recovery in stage 3, step by step:

1. The person sets up a new node and types the paper key into it. The node derives the
   person signing key and the recovery key.
2. A person who hosts for them pairs with the new node and lets it fetch. This is the
   one step that needs another human being, and nothing replaces it.
3. The node asks that host which sealed sites it holds with a wrap for this recovery
   key. This is a new question on `tur/site/1`, answered only to a node that may fetch.
   A list of site identifiers kept with the paper works as well.
4. For each site it fetches the newest version, opens the wrap, checks the key against
   the record, and has the read key and the site seed.
5. It signs a new person record that lists itself and revokes every lost node, and
   publishes each site once under a new epoch.

What this costs, stated without softening:

- **The paper is everything.** Whoever copies it, and reaches one host, reads every
  sealed site and can publish as each of them. A sheet of paper has no lock and no log.
- **A copied paper key is final**, like a stolen site key. There is no key above it
  to revoke it with. The remedy is a new person: new paper, every node enrolled again,
  every site re-sealed, every other person told.
- **A lost paper key and no node is final.**
- Recovery depends on a friend who answers.

### 9.5 Wraps: what they add and what they cost

Stages 1 and 2 give keys over a connection. Stage 3 also stores them, wrapped, with
the site. The two are not the same in safety.

| | Keys over the connection (stages 1, 2) | Wraps stored with the site (stage 3) |
|---|---|---|
| A reader needs | To meet a node that holds the key, once for each epoch | Only a host |
| A host holds | Symmetric ciphertext only | Also every read key, encrypted to public keys, for as long as it likes |
| A recipient's private key leaks later | Nothing that passed earlier is opened by it | Every wrap ever made for it opens, so every epoch it was a recipient of |
| X25519 is broken one day | A recorded connection that carried a key opens | Every wrap opens, for whoever kept them. Hosts are the ones who keep them |
| Recovery from paper | Impossible | Possible. This is the reason for stage 3 |
| New dependency | None | One (17) |

So wraps are added **for recovery and for readers who cannot meet a holder**, and a
site can do without them: a setting for each site says whether wraps are written at
all, and for whom.

A third way was examined and rejected: one encryption key for the person that every
own node holds, with every read key wrapped to it once. A new node would then need
nothing but that key. A stolen node would have it too, and with it every past and
every future wrap until the person's key changed on every node.

### 9.6 The person's key and the owner keys of the name ledger

**They are different keys, and should stay so.** [tur-names.md](tur-names.md),
section 5, already says: "An owner key is neither a node's key nor a site's: people,
computers and sites change hands separately."

| | Owner key of a name | Person's key |
|---|---|---|
| Is seen by | Everybody who follows the ledger, for good | The person's nodes, and those the person shows it to |
| Is used | Whenever a name changes; sent to witnesses, who serve strangers | A few times a year, by hand |
| Can be several keys with a threshold | Yes, one to eight | No |
| Changes hands | Yes. That is what a transfer is | Never |
| If stolen | A name is lost | Every node and every sealed site is at stake |

- **One key for both would publish the link** between a person's private circle and
  every name they ever held or traded, on a ledger that forgets nothing.
- **It would put the key that must stay on paper into daily use**, in a program that
  talks to strangers.
- **A name can belong to a company** or to three people of whom two sign. A person
  cannot.
- **Selling a name must not sell anything else.**

Deriving an owner key from the person seed, under a label of its own, would keep the
two apart in public and put both on one sheet of paper. It is not proposed: the ledger
is an experiment that nobody uses, and a second use of the seed should not be decided
for its sake. The rule of 5.3 keeps that open (question 9).

## 10. Keys at rest

### 10.1 Today, and in stages 1 to 3

The node key, site keys and invitations are files of mode 0600 with nothing encrypted
(**built**, `src/keys.rs`, `src/files.rs`). Messages that wait, the mailbox and all
content are unencrypted as well; that is weakness W4 (tur-network.md 10.4).
`sealed-keys.json` joins them as it is. That protects against other users of the
computer and against nobody who has the disk or the account.

So in stages 1 to 3 **a sealed site is safe from other people's computers and exactly
as safe as the disk on one's own.** For one's own computers the answer stays the one
tur-network.md gives for W4: encrypt the whole disk, and say so.

**In memory** the daemon holds every read key of the node for as long
as it runs. The types that hold a key clear it when they are dropped. The texts
around them are not cleared: a frame that carried a grant, and the JSON of `site
read-key show` and `take`, in the daemon and in the command line program. Whoever can
read the memory of the daemon reads the keys either way, so in stages 1 to 3 this
adds nothing to what is said above. It has to be settled with the lock of stage 4.

**Two switches for tests** are in the daemon (`Testing`, in
`services/tur-networkd/src/config.rs`). One copies the log. The other keeps every
frame that is sent and received, grants with their keys included, without a limit.
**They are compiled into every build.** No argument, setting, environment variable or
control command sets them; only a program that builds the daemon's configuration
itself can. **To change before any real data:** they are compiled only with a feature
that the tests ask for.

### 10.2 Three kinds of node

The useful line is not between protected and unprotected files. It is between nodes
that can read and nodes that cannot.

| Kind | Holds read keys | Starts unattended | Has the disk and the account → reads sealed sites | Stage |
|---|---|---|---|---|
| **Blind** (`sealed_keys` off; the default) | no | yes | **no** | 1 |
| **Open reader** | yes, in a file | yes | yes | 1 |
| **Locked reader** | yes, encrypted under a key that is not on the disk | yes, as a blind node, until the person unlocks it | only while unlocked | 4 |

**A node that is always on and unattended should be blind.** It hosts, answers audits,
passes on address records and relays nothing it can read. Nothing in hosting needs a
key, so a blind node is a complete host. This is the answer to "without making an
unattended always-on node impossible": the unattended node is possible because it
needs no secret that a passphrase would have to protect, beyond the node key it has
today.

An unattended node that must also **read**, for example to serve a sealed site in a
gateway one day, has to have the key where a program can take it without a person.
Then whoever has the machine has the key. A TPM binds the key to the machine and
helps against a disk that is taken out; it does not help against the whole machine
being carried away and switched on. No honest design gives more.

### 10.3 The lock (stage 4, in outline)

One **vault key**, 32 random bytes, encrypts `sealed-keys.json`, site keys,
`invitations.json`, `outbox.json` and `mailbox.jsonl`. Each file is written as a head
is (6.3): a salt that is a keyed hash of the content, and the content under a key
derived from the vault key, the file's name and that salt. So no counter has to
survive a crash, and no random number is needed for each write.

Where the vault key comes from is a choice (question 5):

| Keeper | Protects against | Does not protect against | Needs |
|---|---|---|---|
| A passphrase, through Argon2id | Whoever has the disk, a backup or a copy of the home directory | A weak passphrase; a program of the same user while unlocked | `argon2` (17), and a person at each start |
| A passphrase of generated words, through PBKDF2 | The same, if the words are used as generated | The same; and people who replace the words with their own | Nothing new: `ring` has PBKDF2 |
| The desktop's password store | The same, to the strength of the login password | The same; and it does not exist before login or on a node without a desktop | A way to ask it from the daemon |
| The TPM or systemd credentials | A disk without its machine | The machine as a whole; root | A node for the whole computer, which is its own decision record (tur-network.md 3.4) |

While a node is locked it is a blind node, and in addition it **does not acknowledge
messages**. The sender keeps them and sends them again (**built** behaviour,
tur-network.md 4.8), so nothing is lost and nothing has to be written in the clear.
Messages that wait on this node cannot be sent until it is unlocked.

**W4 falls out of this, and only of this.** With the lock, messages that wait are
unreadable on a disk that is taken while the node is locked. Without it, encrypting
them under a key in the next file would protect against nobody, as tur-network.md says.

The node key stays outside the vault. A node has to prove who it is before anybody
unlocks anything.

The formats of stage 4 are not fixed by this document.

## 11. Sharing, and ending a share

**Sharing.** In stage 1 the person names a node: `site share SITE --with NODE`. The
node has to be trusted already. The publisher's node tells it `have`; the other person
is told that a sealed site is offered, and decides whether to fetch it. In stage 2 the
person names a person, and every node that person's record lists with `keys` is
entitled. In stage 3 such a node needs only a host.

- **It is read-only by construction.** A reader holds read keys and chunk keys. It
  holds neither the site's signing key nor the publisher's secret, so it can neither
  publish nor seal a chunk that the site would accept as its own.
- **Sharing with a node shares with its person.** A reader can copy the key and the
  content to anyone. From stage 2 the recipient's own nodes pass the key among
  themselves, and that is intended.
- **A share is for the site as it is from now on.** A new reader gets the key of the
  current epoch, which opens the current version completely. Keys of earlier epochs
  are not given.
- A reader still needs somebody who lets it fetch the bytes: the publisher, or a host
  that gave it `blob-fetch`.

**Ending a share.** `site unshare` removes the node from the readers and marks the
site `Due`. The command says, each time:

> This node is no longer given keys for this site. It keeps everything it has
> fetched, and the keys to everything that is in the site now. It will not be able to
> read what you publish from the next version on, except for parts that are the same
> as in a version it could read. To change the keys of everything, use `site reseal`;
> that sends the whole site to every host again.

The exception is wider than "what is there now", which is what this text said at
first: a chunk keeps its key for as long as the generation lasts (5.2), so a part
that was in any version the node could read, left the site, and comes back, opens for
that node again. The node knows that part already. It learns that it is back.

The command refuses without `--yes` (**ran**) and says these words in the
refusal (`READER_REMOVED`, `services/tur-networkd/src/sealed.rs`). For a node of the
same person that has `seal-keys` it adds that the node still gets every key until
that ability is taken away. `site reseal`, `settings set sealed_keys false` and a
narrower `hosting_sealed` are refused in the same way, each with what it deletes or
costs. `site rotate` asks nothing: it deletes nothing, and a reader that misses the
new key keeps what it has (7.2).

Hosts are not told who was removed. A host that gave the former reader `blob-fetch`
goes on serving it ciphertext until its own person changes that.

## 12. Failures, and what follows

| What fails | What happens | What the person has to do |
|---|---|---|
| The daemon stops while publishing, before the record is signed | Blobs without a pin stay until the next collection (**built**). A new read key may be in the key file and unused; the next attempt uses it | Publish again |
| It stops after the key is written and before the record is stored | The same. No version exists whose key is missing | Publish again |
| A second attempt at the same version number has other content | Another salt, another head key (5.4). Nothing repeats | Nothing |
| A reader loses `sealed-keys.json` | It holds ciphertext and asks again | Nothing, if a source is reachable |
| The publisher loses `sealed-keys.json` | It cannot open its own site from the store. It still has the files and the site key, so the next version gets a new epoch and every reader asks again | Publish again |
| The publisher loses `sealed-sites.json` | The readers and the generation are gone. No node is given a key (6.8, rule 1) until the next version is prepared, which makes a new entry. The next version is a re-seal under a new epoch, without readers. An own node with `seal-keys` that asks meanwhile is answered `none`, and the publisher's person is told that a key was refused | Publish again; name the readers again |
| The publisher loses `sealed-sites.json` before the first version | Nothing on the node says that the site is sealed (6.7) | The daemon's own entry for the site says it, and the daemon makes the entry of the node again (7.1; **ran**) |
| The site key is lost, a read key is not | The site can be read and never changed (**built** limit) | A new site |
| A reader is away while the epoch changes | It sees the record, lacks the key, **keeps the version it can read** (7.2), and asks when a source is connected. Stage 1: the only source is the publisher's node | Nothing, if the publisher's node comes back. If not: the printed key of the new epoch |
| The publisher's node is gone for good | Stage 1: readers that hold the key go on reading what hosts have; nobody new can be given it, except by the printed key. Stage 2: any listed node that holds it gives it. Stage 3: the wraps are with the site | Stage 1: keep a printed key |
| A host sends wrong bytes | Refused by the identifier (**built**) | Nothing |
| A blob is damaged on a reader's disk | It counts as absent (**built**) and is fetched again | Nothing |
| A chunk has the right identifier and does not open | The publisher wrote a wrong key, or the publisher's node is faulty. That file cannot be read. The person is told (`-SEAL-003`) | Tell the publisher |
| A new version's head or manifest does not open | The reader keeps showing the version before it, and says that a newer one is there and broken. It does not fetch that version again; the next one is taken as usual. It is the same when the key came after the version was announced (7.2) | Tell the publisher |
| A key that was given does not fit | Not stored; the stream is closed; the person is told | Ask the publisher; distrust the source |
| A record's epoch is lower than one held | The record is refused (`-SEAL-006`) | Nothing |
| The paper key is lost, nodes remain (stage 2) | Everything works. No node can be added or removed for good, and a freeze cannot be ended | A new person, while the nodes still exist |
| The paper key is copied | 9.4 | A new person |
| Every node is lost | 9.4 | 9.4 |

## 13. What the implementation has to test

The names are the test names. Each stage is finished when its tests run in CI with
the rest, and not before. The core's tests need no network, as today; the end-to-end
ones run in the three-daemon harness that exists (**built**,
`services/tur-networkd/tests/`).

**Every test of 13.1 to 13.4 ran and passed on 23 December 2026, but for the fuzzing and
the benchmark, which are not written.** T20 and the tests of the daemon ran in run
51368267157, all others in run 51369887810, both at commit `4f5d763`. Each name in this
section was looked up in the output of those runs. Most of the core's tests had passed
before, at `ca1d094` (run 51355800700, 294 tests), and the five of the daemon's
`tests/sealed.rs` at `565ec95` (run 51361624617, which was red for another test). The
rows with (new) came after a second reading of the code.

**What none of them can show**, because each run is one process on one machine:

- that it works between two computers, over a real network, or behind a router: the
  router experiment has never had a sealed site;
- that the construction of 5.4 is sound. The tests show that the code does what the
  document says, not that the document is right;
- that the wire is encrypted. Frames are taken where they are handed to the transport;
- how fast it is;
- what a stranger who tries can do. Nobody has.

Where each is, and where it is less than this section asks:

| Tests | Where | Less than asked |
|---|---|---|
| T1 to T6, T10 | `src/seal.rs` | T3 and T10 try chosen inputs. That no key ever meets two plaintexts is an argument (5.4), not a result |
| T7 to T9, T24, T35, T36; T14 and T15 for the lists | `src/sealed.rs` | T8 has no vector for a site with more than one list. The Rust code is compared with the vectors in the repository. CI does not run the Python program that made them |
| T14, T16 | `src/fetch.rs` | Without a node or a connection |
| T11, T34 | `src/sealkeys.rs` | T11 shows the order of the node's requests. That the daemon stops when the key file cannot be written is `nothing_is_sealed_while_the_key_cannot_be_written` in the daemon's `tests/sealed.rs`; it shows this before the sealing, and not between sealing and signing |
| T17 | `src/package.rs` | No disk was carried anywhere |
| T31 | `src/site.rs` | |
| T12, T13, T18, T19, T21 to T23, T25 to T30, T32, T33, T37 | `tests/simulated_sealed.rs`: nodes of the core that exchange the real frames, with no daemon, no socket and no log | T12: three hosts on that network. T26: "a log" is the debug form of what the node hands to the program around it |
| T12, T13, T26 once more, with four daemons on loopback | `a_sealed_site_outlives_its_publisher_on_hosts_that_cannot_read_it` in the daemon's `tests/sealed.rs`. It searches all frames, the whole state directories and the logs | **It does not search for hashes of plaintext.** Only the core's T13 does. More below |
| T20 | `the_gateway_does_not_serve_a_sealed_site` in the daemon's `tests/sealed.rs`, and `a_name_does_not_open_a_sealed_site_for_browsers` in its `tests/names.rs` | No browser. By identifier the answer is compared with that for an unknown site in status, head and body; by name in status and words. Time is not compared (7.6). Only the publisher's node is asked; that a reader's or a host's copy is left out is shown by a test of `browsable` without a gateway, and nothing tests the line in the log for such a copy |
| The first duty of 7.1, in the daemon | `nothing_is_sealed_while_the_key_cannot_be_written` in the daemon's `tests/sealed.rs` | Before the sealing only, not between sealing and signing. `sealed-sites.json` is never the file that cannot be written. `site rotate` is not tried |
| The second duty of 7.1 | `a_site_stays_sealed_when_the_list_of_sealed_sites_is_lost` in the daemon's `tests/sealed.rs`; `a_site_that_is_marked_as_sealed_is_not_published_open` in the core's `tests/cli.rs` | |
| (new) The key of a sealed site says so (14) | `an_open_version_is_never_signed_with_the_key_of_a_sealed_site` and `the_key_file_of_a_sealed_site_says_so_and_no_other_does` in `src/site.rs`; `a_site_key_that_is_exported_and_imported_still_says_sealed` in the core's `tests/cli.rs`; the second site in `a_site_stays_sealed_when_the_list_of_sealed_sites_is_lost`, whose list and entry are both gone | The export and the import are not followed by a daemon that publishes |
| (new) A kept version with a missing or damaged blob (7.2) | `a_kept_version_with_a_damaged_blob_is_not_given_up_for_one_without_a_key` and `a_kept_version_that_does_not_open_is_replaced_by_one_without_a_key` in `tests/simulated_sealed.rs` | A disk that cannot be read is not tried, nor a package |
| 7.2, 8.2, 8.3, 6.9 and the confirmations, with daemons | `a_reader_who_is_taken_away_keeps_the_old_and_does_not_get_the_new` in the daemon's `tests/sealed.rs` | That the removed reader is refused the new key shows only in its not having it when the test looks; T21 and T27 show the refusal itself. The reader that is stopped and started has not heard of a newer version. (new) `site unpin --yes` and `site read-key take` go through the command line |
| Fuzzing, the benchmark | not written | A test in `src/sealed.rs` feeds changed bytes to the four parsers; it is no fuzz target |

**What the search of T13 and T26 with daemons can and cannot find.** It was read
against the question whether it would pass on code that leaks.

- It does look where a leak would be: every frame each daemon sent and received,
  every file below each state directory with the blobs, and every line of each log.
  That the search works is shown each time on something that must be found: the site
  identifier in a host's frames and files, and the read key in hexadecimal in the
  frames and files of the publisher and of the reader. So a host that was sent a
  grant as a reader is sent it would be found.
- A key is searched as raw bytes, as lowercase hexadecimal and as the printed text. A
  key in any other form would not be found. For the generation and the chunk keys
  nothing shows that the search would find them; they are in the manifest, and a
  manifest in the clear would be found by the paths in it.
- Of each file the first 24 bytes are searched, not all of it. The SHA-256 of a file or a
  chunk, and the site's secret key, are not searched. The core's T13 searches for all of
  these on the simulated network.
- **The frames are taken where the daemon hands them to the transport, and where it
  gets them from it.** What the transport sends by itself is not searched: its
  handshake, the addresses, what goes to a relay. Nothing here shows that the wire is
  encrypted; that is the transport's own business and its own tests.
- The log is that of one run in which nothing goes wrong, with short node identifiers.
  No error text with a path of the person in it is produced.
- All daemons are in one process.

The rule of 7.2 is tested by T27, T32 and T37 and by these beside them, all in
`tests/simulated_sealed.rs`. T32 and T37 each have cases under names of their own:

| Test | Case |
|---|---|
| `a_version_that_comes_before_its_key_does_not_replace_a_readable_one` | T32, the version first |
| `a_key_that_comes_before_its_version_leaves_the_one_before_readable` | T32, the key first |
| `a_reader_whose_publisher_never_returns_keeps_what_it_can_read` | T32, only a host is left; also a restart, and the printed key |
| `a_head_that_does_not_open_with_a_key_that_came_later_replaces_nothing` | T37, the key after the broken version |
| `only_the_newest_version_waits_for_its_key` | Two rotations while the key is missing |
| `a_version_that_waits_for_its_key_is_forgotten_when_it_is_withdrawn`, `…_is_forgotten_with_the_site` | Withdrawn; given up |
| `a_reader_that_also_hosts_the_site_goes_on_reading_its_own_version` | The hosted copy is replaced, the read one is not |
| `a_node_that_could_never_read_a_site_takes_every_new_version` | The first row of 7.2 |

### 13.1 Stage 1: sealing

| | Test | Shows |
|---|---|---|
| T1 | `chacha20_poly1305_matches_rfc_8439_section_2_8_2` | The cipher is called correctly |
| T2 | `hkdf_matches_rfc_5869_appendix_a_1` | The derivation is called correctly |
| T3 | `two_inputs_that_differ_only_in_padding_never_share_a_key` | The rule of 5.4: the key comes from the bytes that are encrypted |
| T4 | `pad_len_gives_129_lengths_and_never_less_than_the_input` | 5.5, for every length from 1 to 262,144 |
| T5 | `the_same_chunk_seals_to_the_same_blob_and_a_changed_one_does_not` | Deduplication, and its limit |
| T6 | `a_chunk_of_another_site_with_the_same_plaintext_has_another_identifier` | Nothing is equal across sites |
| T7 | `a_reseal_changes_every_identifier` | The generation |
| T8 | `sealing_vectors_match_the_independent_reference` | A second implementation, in Python, written from this document alone, gives the same bytes for a fixed seed, generation and file set. It uses the standard library only, with ChaCha20, Poly1305 and the Ed25519 public key written out from their RFCs and checked against the RFCs' vectors: nothing to install, and nothing borrowed from a library that the first implementation could share a fault with. `tests/vectors/sealing_reference.py` prints `tests/vectors/sealing.json` |
| T9 | `a_sealed_site_reads_back_byte_for_byte` | With empty files, files of 1 byte, of exactly one chunk, of one chunk and one byte, and a manifest of more than one chunk |
| T10 | `a_second_attempt_at_one_version_number_never_reuses_a_head_key` | The salt of the head |
| T11 | `a_crash_between_storing_the_key_and_signing_loses_nothing` | The order of 7.1 |

### 13.2 Stage 1: what a host is given

| | Test | Shows |
|---|---|---|
| T12 | `a_host_stores_and_audits_a_sealed_site_without_a_key` | End to end, three daemons, the host with `sealed_keys` off. What ran: three hosts on the simulated network, and two with daemons |
| T13 | `nothing_a_host_is_given_contains_a_path_a_title_or_a_plaintext_hash` | Every byte sent to the host and stored by it is searched for the paths, the title, pieces of the files, and the SHA-256 of every plaintext chunk and file |
| T14 | `sealed_sizes_that_no_padding_gives_are_refused_by_a_host` | `-SEAL-005` |
| T15 | `a_list_that_is_not_sorted_or_names_a_blob_twice_is_refused` | 6.4 |
| T16 | `a_host_gives_up_on_a_sealed_site_larger_than_was_offered` | The quota, from the lists |
| T17 | `a_package_of_a_sealed_site_has_no_key_and_imports_without_one` | 7.5 |
| T18 | `a_host_that_does_not_take_sealed_sites_refuses_the_offer` | `hosting_sealed` |
| T19 | `withdrawing_a_sealed_site_removes_a_hosted_copy` | 7.5 |
| T20 | `the_gateway_does_not_serve_a_sealed_site` | 7.6, also for a node that holds the key |

### 13.3 Stage 1: keys

| | Test | Shows |
|---|---|---|
| T21 | `a_grant_is_given_only_to_who_is_entitled` | The whole table: unknown node, peer not among the readers, revoked reader, own node without `seal-keys`, own node with it, reader asking for an old epoch |
| T22 | `only_the_publishers_node_gives_keys_in_stage_one` | A reader that holds the key answers `none` |
| T23 | `a_key_that_does_not_match_the_record_is_never_stored` | The key file is unchanged afterwards, byte for byte |
| T24 | `a_wrong_key_is_refused_by_the_commitment_before_anything_is_decrypted` | No decryption is attempted |
| T25 | `a_node_with_sealed_keys_off_never_asks_and_never_stores` | The blind node |
| T26 | `a_key_never_appears_in_an_envelope_a_log_or_an_error` | Searched in everything the daemons wrote and sent |
| T27 | `an_unshared_reader_cannot_read_what_is_published_afterwards` | Rotation. The removed node has its old keys and is refused the new one. It still reads the version it had (7.2) |
| T28 | `an_unshared_reader_still_reads_what_did_not_change` | **The limit, as a test.** If this one ever fails, the document is wrong, and somebody should find out why |
| T29 | `after_a_reseal_an_unshared_reader_reads_nothing_of_the_new_version` | 8.3 |
| T30 | `a_revoked_own_node_is_not_given_the_next_epoch` | 8.2 |
| T31 | `an_epoch_never_goes_back` and `a_sealed_site_never_becomes_open` | `-SEAL-006`, both directions |
| T32 | `a_reader_away_during_a_rotation_reads_again_after_it_reconnects` | 12. Also: while the key is missing, and if the publisher never returns, it reads the version it had |
| T33 | `a_printed_read_key_opens_the_site_and_a_mistyped_one_is_refused` | 6.9 |
| T34 | `the_key_file_is_refused_when_others_can_read_it` | `-SEAL-010` |

### 13.4 Stage 1: a publisher that lies

| | Test | Shows |
|---|---|---|
| T35 | `a_publisher_that_lies_in_the_manifest_is_refused` | A chunk that is not in the lists; a size that does not fit the chunks; a path that leaves the site; a path twice; padding that is not zero; a key that does not open |
| T36 | `a_head_for_another_site_version_or_epoch_is_refused` | 6.3 |
| T37 | `a_head_that_does_not_open_leaves_the_previous_version_readable` | 12, whether the key was there before the broken version or came after it |

Fuzzing, with the targets that exist as the model: the parsers of the root, the list,
the head's plaintext and the manifest; from stage 2 the person's record; from stage 3
the wraps. Each has to refuse without stopping the program.

One benchmark in CI (`sealing_one_gibibyte`), reported in megabytes a second for
sealing and for opening. It replaces the estimates of section 15, and it does not
fail the build.

### 13.5 Later stages

| Stage | Test |
|---|---|
| 2 | `the_person_key_derivation_matches_the_reference`; `thirty_four_words_give_back_the_seed_and_one_wrong_word_is_refused` |
| 2 | `a_stolen_node_cannot_sign_for_the_person`; `a_node_is_listed_only_with_its_own_fresh_request` |
| 2 | `a_suspension_by_a_listed_node_stops_grants_at_once`; `a_suspension_by_an_unlisted_node_is_ignored` |
| 2 | `a_person_record_brings_back_a_node_that_a_stolen_one_revoked` |
| 2 | `a_revoked_node_never_returns_to_the_list`; `two_person_records_with_one_number_are_reported` |
| 2 | `the_next_epoch_is_not_given_to_an_own_node_that_has_not_heard_of_the_revocation` (the receiver applies what the grant carries before it stores the key) |
| 2 | `a_new_own_node_gets_its_keys_while_the_publisher_is_off` |
| 2 | `the_person_seed_is_in_no_file_after_any_command` |
| 3 | `hpke_base_matches_rfc_9180_appendix_a_2`; `an_all_zero_shared_secret_is_refused` |
| 3 | `a_wrap_opens_for_its_recipient_and_for_nobody_else`; `a_wrap_whose_key_does_not_match_the_record_is_refused` |
| 3 | `wraps_of_one_recipient_cannot_be_linked_across_sites_or_epochs`; `the_number_of_wraps_shows_only_a_power_of_two` |
| 3 | `a_reader_gets_its_key_from_a_host_alone` |
| 3 | `recovery_from_the_words_alone_after_every_state_directory_is_destroyed` (three daemons; the publisher's and the reader's directories are deleted; a fourth node recovers reading and publishing through the host) |
| 4 | `a_locked_node_hosts_and_answers_audits_and_reads_nothing` |
| 4 | `the_outbox_on_disk_has_no_message_text_while_locked`; `a_locked_node_does_not_acknowledge_a_message` |
| 4 | `a_wrong_passphrase_opens_nothing_and_changes_nothing` |

## 14. Moving from open sites

**There is no conversion.** An open site stays open for good, and a sealed one stays
sealed (6.6).

A person who wants an open site's content sealed:

1. creates a sealed site and publishes the same files there. Everything is stored and
   sent again; an open blob and a sealed blob are never the same blob;
2. names the readers again;
3. withdraws the open site.

**What this does not undo:** every host of the open site has read access to what it
held, and may have kept it. Sealing later protects later content. The two sites have
different identifiers, and the withdrawal of one beside the appearance of another, of
the same size, from the same publisher, links them for any host that held both.

For the code: `SiteRecord` gains an optional property, and the pin gains a mark. Both
are read from old files as "open". No file that exists today has to be rewritten, and
a node that runs the old code refuses a sealed record as malformed, which is the safe
direction. Nothing was released, so no node in the world runs the old code.

**Moving a sealed site to another publishing node.** A site key can be exported and
imported (**built**, `site key export`). A node that has the key and no record of the
site would sign version 1 a second time, which is wrong for an open site too (**built**
limit). For a sealed site the damage would be worse if the key did not say what it is:
the files could go out in the clear under the site's name to any host that has not seen
the sealed records. That was so until 23 December 2026.

**The key file carries the mark** (**ran**, but not with a daemon that publishes after an
import; the last duty of 7.1). Exactly:

- The key file of a site gains an optional property, `"sealed": true` (`src/keys.rs`,
  `src/site.rs`). It is left out for an open site, so every key file that exists
  reads as it did. The key file of a node that has it is refused.
- `site create --sealed` writes it. A site key is written once and never replaced
  (**built**), so the property cannot be added to a site or taken from it later, as
  6.6 demands.
- The function that signs an open version (`sign_version`, `src/site.rs`) refuses a
  key that has it, with `-SEAL-006`. Every program has to pass through that function
  to publish an open site, so no program has to remember the rule. The programs still
  ask first (7.1), so that nothing is stored in the clear before the refusal.
- `site key export` and `site key import` read and write the whole file, and so carry
  it. Both say that the site is sealed.
- The daemon's entry beside the key stays, for the title and the directory. It is no
  longer what the rule rests on.
- Tests: `an_open_version_is_never_signed_with_the_key_of_a_sealed_site`;
  `a_site_key_that_is_exported_and_imported_still_says_sealed`; and, with a daemon,
  the test of the second duty once more with the list and the entry both removed.

`sign_version` is the only function that signs open versions. A program that builds a
record by itself and signs it with `Envelope::seal_site` goes round it. None does.

**A key file that was made before this was written does not have the mark**, and cannot
get it. No release made one. For such a site the older rule stays: move it only with its
package (7.5), so that the records come with the key, and with
`sites/<site>.sealed.json`.

**To go on publishing on the new node**, move the package too, so that the next version
follows the last one. The new node makes its own entry, a new generation and a new
epoch, and the readers are named again. The title has to be said again, unless that node
holds a read key of the site or `sites/<site>.sealed.json` came along.

## 15. Performance: estimates, not measurements

**Nothing here was measured for this design.** The briefs say "Measure performance
rather than guessing"; the measurement is the benchmark of 13.4, in CI. Until then:

Published speeds of the primitives, in processor cycles for each byte, long messages
([eBACS](https://bench.cr.yp.to/results-stream.html), read on 22 December 2026;
SHA-256 from the same project's hash tables):

| Processor | ChaCha20 | SHA-256 |
|---|---|---|
| AMD Zen 4, laptop | 0.69 | 2.02 |
| Intel Tiger Lake, laptop | 0.60 | 2.21 |
| Intel Comet Lake i3-10110U, no SHA instructions | 1.17 | 7.69 |
| Raspberry Pi 5 | 3.22 | 2.03 |
| Raspberry Pi 4, no SHA instructions | 4.74 | 11.34 |

These are for the stream cipher alone, in the fastest implementation measured. With
Poly1305, and in `ring`, the figure is higher. Two older measurements of the whole
AEAD: `openssl speed` gave 2.3 to 2.5 GB/s on laptops of 2018 to 2020, and a
comparison of 2019 gave 1.3 GB/s for ChaCha20-Poly1305 in `ring` under rustls
([jbp.io](https://jbp.io/2019/07/02/rustls-vs-openssl-bulk-performance/); the
hardware is not stated).

Sealing a chunk reads it three times: SHA-256 of the plaintext for the key, the
cipher, and SHA-256 of the ciphertext for the identifier. An open site reads it once.
At an assumed 3 GHz, on one core:

| Machine | SHA-256, one pass | Sealing 1 MiB | Sealing, about | An open site, about |
|---|---|---|---|---|
| Laptop with SHA instructions | 0.7 ms | 1.8 to 2.2 ms | 450 to 550 MiB/s | 1,400 MiB/s |
| Laptop without | 2.7 ms | about 6 ms | 160 MiB/s | 370 MiB/s |
| Raspberry Pi 4 | 6.6 ms at 1.8 GHz | about 21 ms | 48 MiB/s | 150 MiB/s |

So sealing costs **about two to three times the processor time of publishing an open
site**, and stays above the speed of most disks and every home
connection on a laptop. Opening costs two passes: the identifier and the cipher.
**The hash dominates, not the cipher**; choosing AES-GCM would change these figures
by little. Hosts pay nothing extra: they hash once, as today.

Storage, compared with an open site:

| Part | Size | For 1 GiB in one file | For 1,000 files of about 100 KiB |
|---|---|---|---|
| Tags | 16 bytes a chunk | 64 KiB | 16 KiB |
| Padding | 5.5 | none | about 1 MiB: 1 KiB a file on average, at a step of 2,048 bytes |
| Manifest | about 126 bytes a chunk, and the paths | 0.5 MiB | about 0.2 MiB |
| Lists | 66 bytes a chunk | 0.27 MiB | 65 KiB |
| Head and root | 16,384 bytes, and under 1 KiB | 17 KiB | 17 KiB |
| **Together** | | **under 0.1 %** | **about 1.4 %** |

The worst case is many tiny files: 4,096 files of 100 bytes take 16 MiB.

An open site stores a manifest for each file and one for the tree, of about the same
size as the sealed manifest without the keys.

Other costs:

- **A new version** stores the changed chunks, the changed chunks of the manifest,
  the lists that changed, the head and the root. The manifest is cut at fixed places.
  A file that changed in place changes only the manifest chunks that name it. **A
  file that is added or removed moves everything after it, and every manifest chunk
  from there on is new.** A blob that is replaced changes every list between its old
  place and its new one. For a site of 16 GiB the worst case is about 13 MiB of
  manifest and lists for one version, whatever changed. An open site sends only the
  manifests of changed files. This is a real cost of hiding the tree. Lists divided
  by the first bits of the identifier, and a manifest divided by path, would lower
  it; neither is designed.
- **Memory:** one chunk at a time while sealing; the manifest in memory while it is
  written and while it is read, so up to 16 MiB.
- **Argon2id** (stage 4): RFC 9106's second recommended setting, 64 MiB and three
  passes, takes an estimated 60 to 90 ms on a laptop and about 0.3 s on a Raspberry
  Pi 4; 256 MiB about 0.4 s on a laptop. These come from published benchmarks of
  other implementations, not of the crate named in section 17.
- **X25519** (stage 3): one wrap or one opening is a few tens of microseconds. It
  does not matter here.

## 16. The stages, and what would stop each

### Stage 1: sealed sites

The smallest part that is useful and safe on its own.

| | |
|---|---|
| Contains | Sections 5, 6.1 to 6.9, 7, 8.1 to 8.3, 11 (with nodes), 13.1 to 13.4 |
| New dependency | None. `ring`, which the core has, gives every primitive |
| Changes to code that exists | `SiteRecord`; the pin; the walk and the download; one ability; two settings; one protocol; the control commands. No change to `tur/host/1`, `tur/blob/1`, `tur/site/1` or the audit |
| Useful for | A person who wants copies of private files on other people's nodes, and to read them on their own nodes and on those of a few people they name |
| Not in it | The person. Recovery after every node is lost, except by printed keys. A reader that never meets the publisher. Any protection of the key file |
| Safe on its own because | A host has no key and is sent none. Every limit of stage 1 is a limit of availability or convenience, not of confidentiality against hosts. The exception is stated in 9.3: a stolen own node can still revoke the others first, as today |

**Stop, or turn, if:**

- **The independent reference (T8) cannot be made to agree** from this document
  alone. Then the document is ambiguous, and the formats are fixed on paper before
  any more code. *23 December 2026: the reference was written from this document and
  its vectors were reproduced by a third program written from this document by its
  author, with a library for the primitives. All three had to assume how JSON is
  written, which the document did not say; section 6 says it now. The Rust code gives
  the same bytes (T8, runs 51355800700 and 51369887810).*
- **A review finds a fault in the chunk construction** (5.4). Turn to random chunk
  keys, kept by the publisher in a local table from plaintext hash to key. Formats,
  hosts and readers do not change; only the publisher's derivation does. This is why
  chunk keys travel in the manifest and are not derived by readers.
- **Sealing is slower than 50 MiB/s on the CI machine**, or uses more than one chunk
  of memory for each file. Measure before changing anything. *Not measured.*
- **T13 finds plaintext or a plaintext hash in what a host is given.** Nothing ships
  until it does not. *It found none, within the limits of section 13.*
- **The owner decides that hosts must be able to inspect what they hold.** Then
  sealed sites stay with own nodes only (`hosting_sealed` fixed at `own-nodes`), which
  is still a use.

#### Stage 1 as written, 23 December 2026

**Done, and ran in CI in one process** (runs 51369887810 and 51368267157, commit
`4f5d763`): the sealing and the formats (`src/seal.rs`, `src/sealed.rs`); the key file, the
publisher's entries and the printed key (`src/sealkeys.rs`); `tur/key/1`, the grants and
the rotation (`src/node/sites/sealed.rs`); the record's `sealed` part and its rules
(`src/site.rs`); the walk, the download, packages and hosting for sealed versions; the
codes; the daemon's commands of 7.7, its duties of 7.1 and the log line of 7.6; the tests of
13; the reference and its vectors. The labels in sections 7, 10 and 14 say where a part is
written and no test shows it.

How it got there: the core compiled at the first attempt (run 51355800700, 294 tests) and
so did the daemon's part (run 51361624617). In that second run one older test about names,
`a_node_that_is_cut_off_says_so`, failed because a daemon "ended at once". The likely
cause is that the lock of the state directory outlived its owner for a moment; the output
does not say so. The lock is now released explicitly, and the test passed in the next
run. **It passed once. That does not prove the cause.**

**Left before stage 1 is finished**

| | What is left | Needed before |
|---|---|---|
| 1 | **A cryptographer reads sections 5 and 6.** Not arranged | any real data |
| 2 | **The two switches for tests are compiled only with a feature.** Today they are in every build, and one keeps every key that is sent or received (10.1) | any real data |
| 3 | A reader's node waits for its key file before one version replaces another (7.2). Today a file that cannot be written, and then a stop, can cost it both | a reader whose copy matters |
| 4 | The texts around a key are wiped from memory: frames, and the request and answer lines of `site read-key` (10.1) | the lock of stage 4 |
| 5 | The fuzz targets for the four parsers | nodes one does not trust |
| 6 | The benchmark. Every figure of section 15 is an estimate | any statement about speed |
| 7 | The router experiment with a sealed site | real machines |
| 8 | Two real computers. The project has none for this | any statement that it works |
| 9 | A run of the core's checks at a commit that is formatted. `17c7933` has the patch and has not run | nothing; it closes a gap in the evidence |
| 10 | The line in the log after the answer of the gateway, if a measurement asks for it (7.6) | nothing yet |

Where the code differed from this document. Each change is in the code, and a test that
ran uses it. The tests do not reach all of it: not every word of rows 4 and 5, not the
second question of the daemon in row 1, and not the packages of row 9:

| | This document | The code before | What was changed |
|---|---|---|---|
| 1 | A node never gives up a version it can read for one it cannot (7.2) | A package that the person imported took the place of the readable version without a look at the keys | `check_readable` in `src/package.rs`: the import is refused if the kept version opens and there is no key for the new one (`-SEAL-001`), or it does not open. `--replace-readable` takes it anyway. The daemon asks once more before it takes the package over |
| 2 | The program does not sign if the key file could not be written; it records that a site is sealed in a second place (7.1) | No program published sealed sites. The command line of the core did not read the daemon's entry | `prepare_sealed` and the entry of the daemon (7.1). The command line of the core refuses a site that has the entry. Row 6 closes what was left |
| 3 | `TUR-NETWORK-SEAL-009` in the log, and T20 (7.6) | The sealed site was left out silently | The line in the log and the tests. The answer is the one for an unknown site, which 7.6 now demands |
| 4 | The words of section 11 | They said that a removed reader cannot read what "differs from what is there now" | Section 11 and `READER_REMOVED` say "except for parts that are the same as in a version it could read" |
| 5 | A printed key stops being enough when the epoch changes (6.9) | `site read-key show` said that whoever has the key can read the site for ever | It says that the key is for one epoch and has to be printed again; `site rotate` says so as well |
| 6 | A sealed site stays sealed wherever its key goes (14) | A site key that was exported and imported, or copied without the file beside it, was the key of an open site on the other node, and one `site publish` there sent the files in the clear | The key file says it, and `sign_version` refuses such a key |
| 7 | The person hears what is lost before it is (7.7) | `site unpin` deleted the read keys with the copy and asked nothing | It needs `--yes` if the copy can be read here |
| 8 | A key is in no place that others can read (7.7) | `site read-key take` took the key as an argument | It reads the standard input, and no argument is taken |
| 9 | A node never gives up a version it can read for one it cannot (7.2) | A kept version with a missing or damaged blob counted as unreadable. It was replaced by one without a key, and its key was deleted | It counts as readable, also for packages |

Not differences, and still to be known by whoever reads the code: a second key for a
site and an epoch is refused with `-SEAL-006` and the first one stays, which only a
publisher that signed two keys for one epoch can cause; the debug form of an action or
an event shows of every frame its length and not its body, because the body of a grant
holds a key; the document of the key file is cleared from memory by the function that
saves it and by no other caller.

### Stage 2: the person

| | |
|---|---|
| Contains | 6.11 to 6.13, 8.4, 9.1 to 9.3, `tur/person/1`, `tur/key/2`, sharing with a person |
| New dependency | None |
| Changes the meaning of | A revocation between own nodes: from final to a suspension, once a person's record exists. A person who never creates a person key keeps today's behaviour |
| Useful for | Ending "a stolen node can revoke the others first". New own nodes that get their keys from any node. Shares that follow a person's nodes |

**Stop, or turn, if:**

- **People will not keep a paper key.** That shows in use, not in CI. The fallback is
  question 4, option (c): the key encrypted under a passphrase on a chosen node, which
  needs stage 4's key derivation first.
- **The freeze (9.3) proves worse in practice than the fault it replaces.** Then a
  suspension needs two listed nodes, at the price of a person with two nodes being
  unable to suspend at all.
- **The name ledger is accepted and wants the same notion of a person.** Then decide
  question 9 before the format of the record is fixed.

### Stage 3: wraps and recovery

| | |
|---|---|
| Contains | 6.10, 9.4, 9.5; node encryption keys; the recovery key in the person's record |
| New dependency | `x25519-dalek`, and HPKE written in the project from RFC 9180 over `ring` (17) |
| Useful for | Recovery after every node is lost. A reader that needs only a host |

**Stop, or turn, if:**

- **The vectors of RFC 9180, appendix A.2, do not pass**, or the licence and advisory
  checks refuse the crate or anything it brings.
- **The owner decides that ciphertext under X25519 must not be stored with hosts**
  before a post-quantum mechanism is final (question 10). Then recovery becomes
  symmetric: the read keys and site seeds of a person are encrypted under a key
  derived from the paper key, as one more blob with each site. That needs no new
  dependency and gives no wraps for readers. Its price: every own node that publishes
  has to hold that recovery key, so a stolen publisher's node has it too, and the
  paper has to be replaced after such a theft.
- **Publishing a version for every new recipient** (6.10) proves too heavy for hosts.
  Then wraps move out of the root into a blob that the publisher signs separately, and
  the argument for their authenticity has to be made again.

### Stage 4: the lock

| | |
|---|---|
| Contains | 10.3. A decision record of its own, because it changes how the daemon starts |
| New dependency | `argon2`, or none (question 5) |
| Useful for | A disk, a backup or a copy of the home directory in the wrong hands. Weakness W4 |

**Stop, or turn, if** the lock leads people to run readers unattended with the
passphrase in a file beside the daemon. Then it protects nothing and says it does.
The documentation and the tool have to make the blind node the easy choice.

## 17. Dependencies

The rule of the project: prefer none; justify each. What `ring` 0.17.14 offers was
checked in its documentation and source
([aead](https://docs.rs/ring/0.17.14/ring/aead/index.html),
[agreement](https://docs.rs/crate/ring/0.17.14/source/src/agreement.rs),
[hkdf](https://docs.rs/crate/ring/0.17.14/source/src/hkdf.rs)):

| Needed | `ring` 0.17 |
|---|---|
| ChaCha20-Poly1305, AES-256-GCM | yes |
| HKDF-SHA-256, HMAC-SHA-256, SHA-256, PBKDF2 | yes |
| XChaCha20-Poly1305, AES-SIV, AES-GCM-SIV | no |
| Argon2, scrypt | no |
| X25519 with a fresh private key that is used once | yes (`EphemeralPrivateKey`) |
| **X25519 with a private key that is stored and used again** | **no.** The only private key type "can be used for at most one key agreement" and cannot be made from stored bytes. A request for it has been open since 2016 ([issue 331](https://github.com/briansmith/ring/issues/331)); a change that would add it was never merged ([pull 910](https://github.com/briansmith/ring/pull/910)). It can be forced through a deprecated, hidden test helper, which is not something to build on |

So the sender's side of a wrap can be done with `ring` alone. The recipient's side
cannot, and that is the one new thing stage 3 needs.

### 17.1 Proposed

| Crate | Version line | Licence | Stage | What for | What it brings | Audits, maintenance |
|---|---|---|---|---|---|---|
| `x25519-dalek` | 3.x (3.0.0 of July 2026), feature `static_secrets` | BSD-3-Clause | 3 | X25519 with a stored private key | `curve25519-dalek` 5.1 and `rand_core` 0.10, both already in the daemon's lock (**built**); for the core's lock they are new, with `curve25519-dalek`'s own dependencies (`subtle`, `cfg-if`, `cpufeatures`, a build-time backend selector; `zeroize` is there already). **The exact set needs Cargo, so it is unknown until CI runs** | Maintained by the dalek-cryptography group. The one outside audit (Quarkslab, 2019) is of versions long past. `curve25519-dalek` must be 5.1.0 or later for RUSTSEC-2026-0620 |
| `argon2` | 0.6.x | MIT OR Apache-2.0 | 4, if chosen | A key from a passphrase | `blake2`, `base64ct`, `cpufeatures` and their dependencies. **Exact set unknown** | RustCrypto. No audit statement was found |

HPKE itself is **not** a new crate. Base mode, single shot, with one suite, is one key
agreement, two HKDF steps with labels and one AEAD call: about 150 lines over `ring`,
fixed to the one suite, checked against the vectors of RFC 9180 appendix A.2 and
against the independent reference. Writing cryptographic glue in the project is a
risk; the vectors are what bounds it.

### 17.2 Alternatives

| Alternative | Why not, or when |
|---|---|
| `hpke` 0.15.3 (MIT OR Apache-2.0) | Brings its own HKDF, AEAD and several more crates beside `ring`'s. Its documentation says that nobody has performed a paid audit; an early version was reviewed at Cloudflare. **Take it if the in-project HPKE is judged the greater risk.** That is a fair judgement and it is question 7 |
| `curve25519-dalek` alone, `MontgomeryPoint::mul_clamped` | One crate fewer. The project would then do the clamping and the zero check by hand; `x25519-dalek` is that, done once, by its maintainers |
| `aws-lc-rs` 1.20 | Has a stored private key type. A second large cryptographic library beside `ring`, with a C compiler in the build |
| Converting Ed25519 node keys to X25519 | No new key to distribute. The evaluation rejected it: one key for two purposes. Kept rejected |
| `age` 0.13 as the wrap format | 31 direct dependencies, among them localisation and a post-quantum KEM. See 18.3 |
| `hpke-rs`, `openmls`, `crypto_box` | Licence (MPL) for the first two; the third would bring an older generation of the same crates a second time (evaluation, part 2) |
| `aes-siv`, `aes-gcm-siv` for analysed deterministic encryption | Their own documentation says they were never audited. They would replace a construction built on an audited library with an analysed mode in an unaudited one. Not clearly better |
| `chacha20poly1305` 0.11 for XChaCha20 and random nonces | An audited crate (NCC Group, 2020, of an earlier version). It would put a second implementation of the same cipher into the core and make confidentiality depend on the quality of random numbers. Not needed |
| No asymmetric cryptography at all | Stage 3's fallback in section 16 |

## 18. Prior art and what we take from each

**Nothing in this design is new.** Each part has been done before, mostly better
tested. The research was done through a tool that fetches a page and extracts what
was asked for; **the quotations below came through that tool and were not each
checked against the page by eye.** Where a page could not be reached, it says so.

### 18.1 Tahoe-LAFS

A store on servers that are not trusted, since 2007. A file has capabilities of
decreasing power: one to read (a key and a hash), and one to verify, which its
documents call strictly weaker: it lets a holder check and repair the ciphertext
without being able to read it
([architecture](https://tahoe-lafs.readthedocs.io/en/latest/architecture.html),
[file encoding](https://tahoe-lafs.readthedocs.io/en/latest/specifications/file-encoding.html)).
Its immutable files used keys derived from content, and in March 2008 it published
two attacks on that: confirming that somebody stores a file one already has, and
learning the remaining part of a file that is mostly known. The remedy was a secret
for each user, mixed into the key, so that files converge only for one user
([convergence secret](https://tahoe-lafs.readthedocs.io/en/latest/convergence-secret.html)).

**Taken:** the whole shape. A host works at the level of the verify capability (here:
the lists); a key derived from content **and a secret**; convergence only inside the
secret's reach. **Different:** the secret here is for each site and is never shared
with readers, where a Tahoe reader of a file holds that file's key. Tahoe's erasure
coding and its writable files are not taken.

### 18.2 Keybase and KBFS

Each computer has keys of its own, and a public chain of signed statements says which
belong to a user. Above them is a seed for each user, from which signing and
encryption keys are derived by keyed hashing; **it is replaced whenever a computer is
revoked**, and the new one is encrypted to each remaining computer
([per-user keys](https://book.keybase.io/docs/teams/puk)). A paper key is one more
"device". In the file system, blocks are identified by the hash of their ciphertext,
and after a revocation the keys change for new writes while old blocks are left as
they are; the documentation says, in substance, not to bother re-encrypting old blocks
([KBFS crypto](https://book.keybase.io/docs/crypto/kbfs)).

**Taken:** derivation of several keys from one seed with labels; identifiers of
ciphertext; lazy re-encryption after a revocation, said openly. **Different:** Keybase
had a server that ordered every statement, so every client saw the same list and a
revocation was a fact. Here there is none; that is the reason for the suspension and
for the grant that carries revocations (8.4). Keybase's user seed is on every
computer of the user; the person seed here is on none (9.2).

### 18.3 age

A file format ([specification](https://c2sp.org/age)): a random file key, wrapped to
each recipient in a "stanza" (for X25519: a fresh key agreement, HKDF, and
ChaCha20-Poly1305 with a zero nonce under a key that is used once), a MAC over the
header, and the payload in pieces of 64 KiB with a counter nonce. It does not
authenticate the sender, and its author describes how any recipient can forge a file
for the other recipients of the same file
([age and authentication](https://words.filippo.io/dispatches/age-authentication/)).
Version 1.4.0 of December 2026 makes a post-quantum recipient type the default.

**Taken:** a zero nonce under a one-time key is ordinary practice; the wrap of 6.10 is
the same idea as a stanza. **The forgery matters here:** a reader of a sealed site
must not be able to publish, so integrity cannot rest on the read key. It rests on
the site's signature over the root. **Not used as the layer:** see ADR-0032, option 4.

### 18.4 HPKE (RFC 9180)

The standard for encrypting to a public key
([RFC 9180](https://www.rfc-editor.org/rfc/rfc9180.html)). Used as written, with the
identifiers of 5.1. Its own limits are taken as limits here: Base mode does not say
who sent (9.8 of the RFC); it "is not forward secret with respect to recipient
compromise" (9.7.4), which is the middle row of the table in 9.5; its AEADs do not
commit to the key (9.5 of the RFC), which is why the commitment of 5.3 exists; it does
not hide length (9.7.6), and all wraps here have one length. A revision of the
document is in the RFC Editor's queue, and the post-quantum suites are drafts.

### 18.5 MLS (RFC 9420)

Group keys with forward secrecy and recovery after compromise, for groups that agree
on an order of changes ([RFC 9420](https://www.rfc-editor.org/rfc/rfc9420.html),
[architecture, RFC 9750](https://www.rfc-editor.org/rfc/rfc9750.html)). It needs a
service that orders commits; a member that joins gets no history; members delete old
keys.

**Not taken.** Stored data is the opposite case: a new node of a person has to read
everything that was written before it existed, and nothing orders events here. The one
Rust implementation that is actively audited needs a crate under the MPL (evaluation,
part 2). **Taken as a word:** epoch.

### 18.6 Signal: Sesame

Sessions between each pair of computers, with each user's set of computers tracked by
the server ([Sesame](https://signal.org/docs/specifications/sesame/)). The deployed
application gives a linked computer the account's identity key during provisioning,
and its recovery service relies on hardware enclaves
([secure value recovery](https://signal.org/blog/secure-value-recovery/)).

**Taken:** nodes have keys of their own and are addressed one by one. **Different:**
no server tracks the set, and no identity key is copied to a new node.

### 18.7 Cryptomator and rclone crypt

Both encrypt files one by one for a store that is not trusted, and both say what
shows. Cryptomator's security target lists the sizes of files, their number, the
structure of directories in obscured form, and times of change
([security target](https://docs.cryptomator.org/security/security-target/)). rclone
crypt shows the length of each file to within 16 bytes and the tree, and has no way to
change a key ([rclone crypt](https://rclone.org/crypt/)).

**Taken:** the habit of listing what the store sees. **Different:** here a host sees
no tree and no file boundary; it sees chunks. Neither tool pads, and this design pads
because its hosts are other people.

### 18.8 restic and Borg, and fixed chunks

Both cut data where a rolling hash of the content says so, to find equal parts across
files and versions. The cut points depend on a secret parameter. Two recent papers
recover that parameter, or recognise known files, from the sizes of chunks alone
([Alexeev, Percival, Zhang, 2025](https://arxiv.org/abs/2504.02095);
[Truong and others, CCS 2025](https://research.ibm.com/publications/breaking-and-fixing-content-defined-chunking)).
restic's reply was to assign chunks to packs at random
([0.18.0](https://github.com/restic/restic/releases/tag/v0.18.0)); how practical the
attacks are against restic as deployed is disputed in its issue tracker
([issue 5291](https://github.com/restic/restic/issues/5291)). Borg's documentation
lists for its fixed chunker that there is no dependency on content
([chunker](https://borgbackup.readthedocs.io/en/master/internals/chunker.html)).

**What fixed 256 KiB chunks change:**

- **Gone:** the whole class. A boundary here is a multiple of 262,144 and says nothing
  about content. There is no parameter to recover.
- **Kept:** the length of the last piece of each file, which is why it is padded; and
  the pattern of which chunks changed.
- **Lost:** deduplication when bytes are inserted. One byte added at the start of a
  file changes every chunk of it. Appending, and changing bytes in place, keep the
  other chunks. That is the price, and for photographs, documents and archives it is
  mostly acceptable; for a large file edited in the middle it is not. Not measured.

### 18.9 Padding: Padmé

A rule for padded lengths that leaks O(log log n) bits of a length n and costs at most
about 12 % ([Nikitin and others, 2019](https://arxiv.org/abs/1806.03160); the abstract
says 12 %, the body gives 11.11 % as the maximum, and this document's own arithmetic
for lengths of 4,096 and more gives 6.25 %). **Taken** as written, with a floor.

### 18.10 IPFS

Its documentation says that it encrypts in transit and not the content, and that
encryption is the application's task
([privacy and encryption](https://docs.ipfs.tech/concepts/privacy-and-encryption/)).
Requests for blocks are visible to the peers asked
([Bitswap](https://docs.ipfs.tech/concepts/bitswap/)). **Taken as a warning:**
"encrypt it yourself first" leaves the names, the tree and the access pattern to
chance. Here the tree is inside the encryption and reading is local.

### 18.11 Peergos

The closest relative: private files on stores that are not trusted, with a tree of
keys ("cryptree"), chunks of 5 MiB padded to a multiple of 4 KiB, random labels so
that a store cannot tell which chunks form a file, tokens that a store checks before
it serves a block, and removal of a reader by new keys applied lazily
([encryption](https://book.peergos.org/security/encryption.html),
[cryptree](https://book.peergos.org/security/cryptree.html),
[block access](https://book.peergos.org/security/bats.html),
[metadata](https://book.peergos.org/security/meta.html)). It was audited in 2019 and
2024 ([report](https://peergos.org/posts/security-audit-2024)). Its identity comes
from a password ([login](https://book.peergos.org/security/login.html)).

**Taken:** that a store should not see which chunks form a file; padding; lazy
re-keying. **Not taken:** a tree of keys with access for each directory (one site is
one unit here); identity from a password (a guessable secret then guards everything);
tokens for blocks, which would be a fair later step against a former reader who still
fetches (question 11).

### 18.12 Iroh

The daemon's transport. Its blob and document protocols verify content by hash and
give capabilities to read or write a document; **no encryption of stored content was
found in their documentation**
([blobs](https://docs.iroh.computer/protocols/blobs),
[documents](https://docs.iroh.computer/protocols/kv-crdts)). That is absence of
evidence. Nothing is taken; the core's own protocols carry the sealed blobs, and the
transport does not need to know.

### 18.13 Keys that commit, and proofs of storage

ChaCha20-Poly1305 and AES-GCM do not bind a ciphertext to one key: one ciphertext can
be made to open under two keys
([Len and others, 2021](https://www.usenix.org/conference/usenixsecurity21/presentation/len);
[Albertini and others, 2022](https://www.usenix.org/conference/usenixsecurity22/presentation/albertini);
[RFC 9771](https://www.rfc-editor.org/rfc/rfc9771.html) names the property). **Taken:**
the commitment in the signed record, checked before a key is stored. For chunks the
identifier binds the ciphertext and the manifest binds identifier to key, and both are
under the site's signature.

Message-locked encryption was formalised by
[Bellare, Keelveedhi and Ristenpart, 2013](https://www.usenix.org/conference/usenixsecurity13/technical-sessions/presentation/bellare).
Deterministic authenticated encryption is
[RFC 5297](https://www.rfc-editor.org/rfc/rfc5297.txt) and
[RFC 8452](https://www.rfc-editor.org/rfc/rfc8452.txt); both say that repeating an
input shows only that it was repeated.

Proofs that a host stores data without the checker holding it exist in the literature
and in storage networks. They are not taken: the publisher holds the ciphertext
anyway, and the audit that exists is enough for what it claims.

### 18.14 Where sources disagree, and what could not be verified

- **Padmé's maximum** is 12 % in the abstract and 11.11 % in the body.
- **The attacks on content-defined chunking:** the papers call them practical; restic's
  maintainers and users dispute that for restic as deployed. This design does not
  depend on who is right.
- **Tahoe's 2008 attacks:** the page that describes them was read; the original
  advisory page could not be reached. The second attack is called by different names
  in different places.
- **Random against derived:** the project's own evaluation recommended random keys and
  nonces. Tahoe and Peergos show both in use. Section 20 lists this among the three
  least certain decisions.
- **Audits:** "audited" above always means some version, at some time. No audit of the
  current `x25519-dalek`, `curve25519-dalek` 5.x, `hpke` or `argon2` was found.
- **Throughput:** no measurement of ChaCha20-Poly1305 in `ring` 0.17 on a laptop of
  2024 or later was found. Section 15 is arithmetic on older and narrower figures.
- **The transitive dependencies and licences** of every crate in section 17, in the
  core's tree, need Cargo. Nothing was run.
- **Whether a desktop's password store is unlocked at login** on the systems this
  project targets, and how a TPM behaves after a firmware update, were read about and
  not tested.
- **No published analysis of the exact construction of 5.4** was found. Not finding
  one is not the same as there being none.

## 19. Questions for the owner

Each has options and a recommendation. Stage 1 needs answers to 1, 2, 3, 6 and 12.

> **Answered by the owner on 23 December 2026: 1 (a), 2 (a), 3 (a), 6 (a) and
> 12 (a). Accepted for stage 1; stages 2 to 4 remain proposed.** Random chunk keys
> with a table stay the prepared retreat from 1 (a). Stage 1 is labelled an
> experiment, and holds test data only until a cryptographer has read sections 5
> and 6. The other questions are open.

**1. Chunk keys: derived from content under the site's secret, or random?**
(a) Derived, as designed: equal chunks are one blob without any table; no random
numbers; an unpublished construction. (b) Random, with a table on the publisher's node
from plaintext hash to key: a textbook construction; the table is one more secret
file, and losing it costs a full upload. (c) Random with no table: every version
uploads everything. **Recommended: (a), with a review before real use (question 12),
and (b) as the prepared retreat.** Readers and hosts are the same in all three.

**2. Padding.** (a) As designed. (b) Also pack small files together, which hides
their number and sizes and uploads all of them with every version. (c) None.
**Recommended: (a) now; (b) as a setting for each site if somebody needs it.**

**3. May stage 1 be used without the person and without paper recovery?** It means
that a stolen own node can still revoke the others, and that losing every node loses
the data unless read keys were printed. (a) Yes, labelled as an experiment, with the
printed key urged at creation. (b) No: build stages 1 to 3 before anybody uses it.
**Recommended: (a).** It is switched off unless asked for, and stage 1 is where the
construction gets its first real tests.

**4. Where the person's key lives.** (a) Paper only. (b) On one chosen node, in the
clear. (c) On a chosen node under a passphrase, with stage 4. **Recommended: (a) for
stage 2; offer (c) when stage 4 exists; never (b).**

**5. The keeper of the vault key in stage 4.** (a) A passphrase through Argon2id, a
new crate. (b) Generated words through PBKDF2, no new crate, weaker if people choose
their own words. (c) The desktop's password store. (d) A TPM, with a node for the
whole computer. **Recommended: (a) for a person's node, and (d) to be decided with the
record on that kind of node. This answers open question 4 of tur-network.md, and
takes part of its question 6.**

**6. Hosting sealed sites for others.** A host cannot see what it keeps. (a) Own nodes
only by default, others by choice, as designed. (b) Anyone the host already hosts for.
(c) Never for others. **Recommended: (a), and the legal question of tur-network.md
10.4, item 46, put to a lawyer before (b) is ever a default.**

**7. HPKE: written in the project over `ring`, or the `hpke` crate?** (a) In the
project, about 150 lines, one suite, bound by the RFC's vectors: one new crate in all.
(b) The crate: several new crates, no paid audit, maintained by somebody else.
**Recommended: (a). This is a judgement and a reviewer may reasonably say (b).**

**8. Sealed sites in the gateway.** (a) Never until the gateway knows who asks. (b)
Allowed for a site by a switch that says what it does. **Recommended: (a).**

**9. The person's key and the name ledger's owner keys.** (a) Unrelated keys. (b)
Owner keys may be derived from the person seed under their own label. (c) The same
key. **Recommended: (a) now, (b) kept possible, never (c).** Reasons in 9.6.

**10. Post-quantum.** Stage 3 stores X25519 ciphertext with hosts for good. (a)
Accept and say so; record the mechanism's number so that a hybrid can be added. (b)
Wait with stage 3 until a hybrid KEM is a final standard with an acceptable crate.
(c) Symmetric recovery only (16, stage 3). **Recommended: (a) for wraps to readers,
switched on for each site; and consider (c) for recovery, whose ciphertext is the most
valuable and the longest kept.** This is the question I would most like a second
opinion on.

**11. After a reader is removed.** (a) New epoch at the next version, as designed.
(b) Also re-seal by default: everything is uploaded again each time. (c) Later: hosts
refuse blobs to nodes without a token from the publisher, as Peergos does. **Recommended:
(a), with the re-seal as a command, and (c) noted for a later record.**

**12. A review from outside before real data.** The chunk construction (5.4) and the
in-project HPKE are the two places where this project would be its own cryptographer.
(a) Ask a cryptographer to read sections 5 and 6 before stage 1 is used for data that
exists nowhere else. (b) Ship as an experiment and seek review later. **Recommended:
(a). It is a few pages and it is the cheapest safety this design can buy.**

## 20. Self-review

### Where an attacker should look first

1. **Any path on which one chunk key meets two different inputs.** Everything in 5.4
   rests on "the key is derived from exactly the bytes that are encrypted". A second
   code path that pads differently, a refactoring that passes a hash in from outside,
   a reader-side tool that "re-seals" with a key it was given: any of these puts two
   plaintexts under one key and a zero nonce. Then the difference of the two can be
   read, and blobs can be forged under that key. The construction also has no published analysis
   in this exact form, and it uses the site seed for two purposes. T3 and T8 guard the
   code. Nothing guards the idea but review.
2. **Who is given a key, and when.** The grant decides on the trust list at the moment
   it is asked. Look at: an own node paired without the six digits; the `seal-keys`
   ability set on the wrong entry; a revocation that has not arrived yet (8.2 says
   plainly that the race exists); a stolen node asking before anyone notices; and in
   stage 2 the rule that any listed holder may give keys, which makes every reader a
   distributor. The commitment stops wrong keys. It does nothing against right keys
   given to the wrong node.
3. **What a host can work out without a key.** The multiset of 129 padded sizes, the
   count of short blobs, the set of new blobs in each version, the size of what is
   probably the manifest, and the times, together with knowledge of what the person
   probably stores. A host that holds a known
   collection can probably recognise it. And beside that: every reading node keeps
   the keys in a plain file next to the ciphertext, and the control socket of a reader
   will hand plaintext to any program of the same user.

### The three decisions I am least sure of

1. **Deriving chunk keys from content under the site's signing seed, in place of
   random keys.** It buys deduplication without state and freedom from the random
   number generator. It costs an unreviewed construction, a second use of the signing
   seed, and one more thing that a stolen publisher's node gives away (testing guesses
   against old ciphertext). If a reviewer says "use random keys", that is probably
   right, and the design was shaped so that the change touches the publisher only.
2. **The person's key on paper only, and revocation in two tiers.** It is the only
   option that survives the theft of any node. It also depends on people keeping a
   sheet of paper and fetching it, and it trades "a thief can revoke my nodes" for "a
   thief can freeze my keys until I find the paper". The semantics of a suspension
   that ends when a newer record exists have not been tested against real disorder:
   records arriving late, two own nodes with different newest records, a person who
   signs a record without having seen a suspension.
3. **Hiding the tree at the price of the manifest, and padding without packing.**
   A version that adds or removes a file stores most of the manifest again, up to
   about 13 MiB with the lists for the largest site, and a host still sees roughly
   how many files there are and their coarse sizes. It may be that this is the wrong middle: either the tree should be visible
   in obscured form and cheap, as Cryptomator has it, or small files should be packed
   and the fingerprint removed properly. Close behind this: writing HPKE in the
   project to save a few crates, which trades a supply-chain risk for an
   implementation risk on the strength of one set of test vectors.

### What this document does not know

- Whether the construction of 5.4 is sound. It was argued, not proved, and not
  reviewed.
- **What the tests of stage 1 did not think of.** The code was written without a
  compiler, and the author of this document read it twice and found faults both times.
  The tests found none in the sealing. They were written by the project, from this
  document, and share its blind spots. They ran in one process, on one machine.
- Every figure in section 15.
- What the new crates bring into the core's tree.
- Whether people can live with a paper key.
- What a host is liable for when it cannot see what it holds.
- Whether the description of each prior system is right in detail: sources were read
  through an extraction tool, on one day, and not compared with running software.
