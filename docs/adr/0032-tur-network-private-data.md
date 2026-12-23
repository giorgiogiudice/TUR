<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# ADR-0032: TUR Network private data — sealed sites that hosts keep and cannot read, and a person's key above their nodes

- **Status:** Accepted for stage 1 by the owner on 23 December 2026, with the answers
  1a, 2a, 3a, 6a and 12a; stages 2 to 4 remain proposed. Stage 1 is an experiment, for
  test data only
- **Date:** 2026-12-23
- **Specification sections:** none describes storage between computers; §12.1
  (host security), §29.3 (error code registry); `AGENTS.md` (an ADR for anything
  that affects an interface or security; new dependencies and their licences)
- **Related:** [ADR-0030](0030-tur-network.md) (its position P5 on encryption is
  replaced here); [ADR-0031](0031-tur-names.md) (owner
  keys of names stay separate from the person's key); design
  [tur-network-private-data.md](../architecture/tur-network-private-data.md);
  the layer below, [tur-network.md](../architecture/tur-network.md), sections
  4.14 to 4.17 and 10.4; threats
  [tur-network-threat-model.md](../architecture/tur-network-threat-model.md);
  [roadmap](../architecture/tur-network-roadmap.md), step 6; evidence
  [tur-network-technology-evaluation.md](../reports/tur-network-technology-evaluation.md),
  section 7 and part 2

## Context

The owner's briefs ask that private content "should be encrypted before leaving the
owner's device", that "storage providers should store encrypted data blocks without
possessing the corresponding decryption keys", that "only explicitly authorized
identities should receive the necessary encryption keys", and that recovery works
"without introducing an unnecessary central authority". The addendum's third
milestone is: "One participant uploads encrypted personal files. Other nodes retain
encrypted replicas. Only authorized identities can decrypt the files. Verify
integrity, access restrictions, key rotation, and recovery behavior."

What existed before this record (commit `51c1c4e`, branch `feat/tur-networkd`):

- **Sites, copies on other nodes, audits and quotas are built**, in
  `services/tur-network/` and `services/tur-networkd/`. They have run on single CI
  machines only.
- **Nothing that is stored is encrypted.** A host, and anybody with its disk, reads
  what it holds. *Since stage 1 that is true of open sites only.*
  Keys are plain files of mode 0600.
  Messages that wait are plain text on disk (weakness W4).
- **A person is not a thing in the code.** "Own node" is a mark that each node keeps
  for each other node. A stolen own node can revoke the others first, and "to prevent
  it would take a key that ranks above the nodes" (tur-network.md 4.12).
- **The core has one cryptographic library, `ring` 0.17.** It has ChaCha20-Poly1305,
  AES-GCM, HKDF, HMAC, SHA-256 and PBKDF2. It cannot do X25519 with a private key
  that is stored and used again, has no XChaCha20, no deterministic AEAD and no
  memory-hard password function (design, section 17).
- **The core is given its random bytes** and has no clock, socket or random source of
  its own.

What is known from others (design, section 18):

- Keys derived from content alone allow a host to confirm that a known file is
  stored, and to guess the rest of a mostly known file. Tahoe-LAFS published both
  attacks in 2008 and answered with a secret mixed into the key.
- Cutting data at places that depend on content leaks through the sizes of the
  pieces. Fixed pieces do not have that leak.
- No system that stores with others takes a key back from a reader. Keybase, Peergos
  and the rest change keys for what is written later and leave old data as it is.
- Systems with a key above a person's computers either keep it on every computer
  (Keybase), copy it to each new one (Signal), derive it from a password (Peergos),
  or rely on a server or special hardware for recovery.

What is not known:

- Whether the chunk encryption proposed here is sound. It is assembled from standard
  parts in a way that has no published analysis of its own, and nobody from outside
  has read it.
- Every performance figure. None was measured.
- What a host is liable for when it cannot see what it holds. Not put to a lawyer.
- Whether people will keep a key on paper.

Constraints: CI is the only compiler. New crates are held against a licence
allow-list (no MPL, no GPL), and each has to be justified. Everything in TUR Network
is off unless switched on.

## Options considered

1. **Do nothing: rely on disk encryption, and keep private data on own nodes only.**
   *Advantages:* no new cryptography, no new format, no new way to lose data for
   good. Honest about the fact that every own node that reads is a full exposure
   anyway. It is what tur-network.md recommends today. *Costs:* a copy with a friend
   or a second person is readable by them, so private data gets no copy outside the
   person's own computers. The third milestone of the addendum is not met, nor is
   "storage providers should store encrypted data blocks". A stolen own node still
   revokes the others.
2. **Sealed sites with a key for each chunk, derived from the chunk and a secret that
   only the publisher has; keys handed over the existing connection first, wrapped to
   public keys later; a person's key on paper** (the design). *Advantages:* hosts
   need no key for anything they do, so hosting, audits, quotas and withdrawal do
   not change. Stages 1 and 2 need no new dependency. Unchanged chunks are not sent
   again and no random number decides confidentiality. A stolen node cannot become
   the person. *Costs:* a construction of the project's own making, to be reviewed.
   Hosts still see sizes, counts, times and who fetches. Much of the manifest is stored
   again when a file is added or removed. Recovery after the loss of every node comes only in
   stage 3. A sheet of paper becomes the most valuable thing a person has.
3. **The same, with a random key for each file or chunk** (the earlier position:
   tur-network.md 4.17, ADR-0030 P5). *Advantages:* a textbook construction with
   nothing to analyse. *Costs:* to avoid sending everything again, the publisher has
   to keep a table from plaintext to key, which is one more secret file that must
   not be lost; without the table every version is a full upload. The core would
   need random bytes for every chunk. *This is the prepared retreat from option 2:*
   only the publisher's side differs, and no host or reader would notice the change.
4. **An existing tool as the layer.**
   a. **`age` over each file or chunk.** *Advantages:* a specified, widely read
      format with recipients built in. *Costs:* it encrypts with a random file key,
      so every version is new ciphertext and nothing is shared between versions.
      It does not authenticate the sender, and any recipient can forge for the
      others, so the site's signature would still have to carry integrity. It hides
      no names and no tree; that part would be built here anyway. The Rust crate has
      31 direct dependencies, among them localisation and a post-quantum KEM. It
      would replace about a page of this design and leave the rest.
   b. **Tahoe-LAFS as the store.** *Advantages:* fifteen years of use; the model
      this design copies. *Costs:* a second storage network in Python beside the
      one that is built, with its own servers, its own notion of identity and its
      own protocol. The sites, hosting and audits that exist would be set aside.
   c. **Encrypt outside TUR** (Cryptomator, rclone crypt, gocryptfs) **and publish
      the result as an open site.** *Advantages:* nothing to build. A person can do
      it today. *Costs:* file sizes to the byte, the number of files and the shape
      of the tree stay visible; no reader management, no rotation; one password is
      the whole access control.
5. **Wraps to public keys from the start, and no handing over of keys by
   connection** (the earlier position, and one half of the starting position).
   *Advantages:* a reader needs only a host; recovery from paper is there at once.
   *Costs:* stage 1 would need the new dependency and the person's key before
   anything could be tried. Hosts would hold every read key under X25519 for good,
   to be opened by whoever breaks it or steals a recipient's key later.
6. **MLS (RFC 9420) for the keys.** *Advantages:* forward secrecy and recovery after
   compromise, standardised and analysed. *Costs:* it needs one agreed order of
   changes, which nothing here provides; a new member gets no history, and stored
   data is history; members are meant to delete old keys, and a reader of stored
   data needs them. The audited Rust implementation depends on a crate under the
   MPL. It solves the problem of messages, not of files.
7. **A person's key on every own node, or on one** (in place of paper). *Advantages:*
   no paper; a new node is added from any node, or from one. *Costs:* the key above
   the nodes would be as safe as the least safe node, or as the one node, which is
   likely the always-on one. The fault it was meant to end would remain.

## Decision

Private data in TUR Network is done by option 2, built in the four stages of the
design, each behind its own tests. Option 1 stays what a person has for
real data until point 10 is met, and remains the advice for a person's own disks
afterwards. Option 3 is the
retreat if a review faults the chunk construction.

In detail:

1. **Hosts hold no key and are sent none.** Everything a host does, it does from
   lists of ciphertext identifiers and lengths. Hosting for others is a separate
   switch and starts with own nodes only.
2. **A site is sealed from its first version or never.** There is no conversion in
   either direction.
3. **One function seals a chunk:** it pads, hashes, derives and encrypts the same
   bytes. No interface takes a key or a hash for a chunk from outside.
4. **A key is stored only after it matched the commitment in a signed record.** Keys
   are never put in signed envelopes, logs or error messages.
5. **Nothing is promised about a key once given.** Documents and programs say, at the
   place where a reader is removed, that the reader keeps what it had and can read
   what did not change. No text calls this "revoking access" without that sentence.
6. **A node reads sealed sites only if it was switched to.** The default node holds
   no read key. That is the kind of node to leave running unattended.
7. **The gateway does not serve sealed sites** until it can tell who asks. Its answer
   for one is the answer for a site the computer has never heard of, so that nobody
   who asks learns that the site is there.
8. **The person's key is on paper and on no node.** It signs the list of the
   person's nodes and nothing else. It is not an owner key of the name ledger, and
   neither is ever derived from the other without a new record.
9. **Stages 1 and 2 add no dependency.** Stage 3 may add `x25519-dalek` 3.x
   (BSD-3-Clause), with HPKE Base mode written in the project over `ring` and held to
   the vectors of RFC 9180. Stage 4 may add `argon2` (MIT OR Apache-2.0). Each is
   confirmed against the licence and advisory checks in CI before it is used.
10. **No real data before a reading from outside.** Sealed sites are an experiment,
    and are called one, until somebody who is not the author has reviewed sections 5
    and 6 of the design.
11. **What may be claimed.** Not "zero-knowledge", "private", "end-to-end encrypted"
    or "revocable" without the list of what a host still sees and what a former
    reader keeps. The technique is not new.

Not decided here, and needing records of their own: writing by more than one node,
groups, a lock for key files (stage 4 changes how the daemon starts), a node for the
whole computer with a TPM, and any post-quantum mechanism.

The twelve questions in
[tur-network-private-data.md](../architecture/tur-network-private-data.md),
section 19, stay with the owner. Stage 1 needs answers to five of them.

**The owner's answers of 23 December 2026**, which accept stage 1:

| Question | Answer |
|---|---|
| 1. Chunk keys | (a) derived, as designed; random keys with a table stay the prepared retreat |
| 2. Padding | (a) as designed |
| 3. Stage 1 without the person's key | (a) yes, labelled an experiment |
| 6. Hosting sealed sites | (a) own nodes by default, others by choice |
| 12. Review from outside | (a) a cryptographer reads sections 5 and 6 before real data; test data only until then |

The other seven questions are open, and stages 2 to 4 remain proposed.

## Consequences

Easier:

- A person can keep copies of private files with people they trust only to keep
  them, and those people cannot read them.
- Hosting, audits, quotas, packages and withdrawal need no second form for sealed
  content. A host's code path learns one more shape of list.
- A node can be useful, always on and unattended without holding anything worth
  stealing beyond what it holds today.
- From stage 2, a stolen node cannot take over a person, and a new own node gets its
  keys from any node that has them.
- The format lets the publisher's way of choosing chunk keys change without a new
  format.

Harder, and what must now be true elsewhere:

- **The project owns cryptographic design.** A fault in it is silent and permanent:
  ciphertext that hosts kept cannot be called back. It needs review from outside, and
  tests against an independent implementation.
- **Data can now be lost for good by losing a key**, with every byte still on
  somebody's disk. Before stage 3 that happens when every node is lost and no read key
  was printed. After it, when the paper is lost as well.
- **A sheet of paper is the person.** Whoever copies it reads everything and signs as
  the person, and there is nothing above it to revoke it with.
- **Hosts keep what they cannot inspect.** The abuse and legal questions of the
  threat model, section 7, become concrete. The default limits this to own nodes.
- **Hosts still learn** the size of a site, roughly the number of files and their
  coarse sizes, when and how much it changes, when a reader was removed, and who
  fetches. A known collection of files can probably be recognised by sizes.
- **A version that adds or removes a file stores most of the manifest again**, up to
  about 13 MiB with the lists for the largest site. Hiding the tree costs that.
- **Sealing costs three passes over the data** where an open site costs one: two to
  three times the processor time. Estimated, not measured.
- **Reading nodes keep keys in plain files until stage 4.** A sealed site is as safe
  as the disk of each node that reads it.
- **Revocation between own nodes changes meaning in stage 2**: a node's revocation
  becomes a suspension that the person's key confirms or lifts. A thief can freeze
  the passing of keys until the person fetches the paper.
- **tur-network.md 4.17, 10.4 and 11.2, ADR-0030 P5, the roadmap's step 6 and the
  threat model's rows on stored content described another design.** They follow this
  record since stage 1 ran.
- **The site record gains a property, and the trust list an ability.** Nothing was
  released, so no version number changes.
- A new family of error codes, `TUR-NETWORK-SEAL-*`.
- From stage 3, a second cryptographic library in the core's tree, and long-lived
  X25519 ciphertext on other people's disks.

## Verification

Stage 1 was written on 23 December 2026 without a compiler, and then ran in CI, by the
workflow `exp-network`:

- **C**, run 51369887810, commit `4f5d763`: the core. 302 tests passed, Clippy clean. Red
  for formatting; commit `17c7933` is that patch, and no run has it. An earlier run,
  51355800700 at `ca1d094`, passed 294.
- **D**, run 51368267157, commit `4f5d763`: the daemon. Green as committed, 144 tests: 5 in
  `tests/sealed.rs` and one in `tests/names.rs` are whole daemons with sealed sites. The
  run before it, 51361624617 at `565ec95`, passed the same six and was red for an older
  test about names and for formatting.

**Both are one process on one GitHub machine**: C on a simulated network, D over the
loopback interface. The test names are those of the design, section 13, which also says
where a test is less than what was asked.

| To be shown | By | State |
|---|---|---|
| The primitives are called correctly | RFC 8439 §2.8.2, RFC 5869 A.1 (T1, T2); from stage 3, RFC 9180 A.2 | Passed (C) |
| The formats are unambiguous | An independent reference in Python, written from the document alone, gives the same bytes (T8) | Passed (C). The reference checks itself against the RFCs, and a third program written from the document reproduces its vectors; both ran by hand, not in CI. The document had to be made exact about how JSON is written |
| No chunk key meets two plaintexts | T3, T4, T10; review of the one sealing function | Passed (C), for the inputs tried. Read by the design's author: one sealing function, and no way in for a key or a hash from outside. **Not a proof** |
| A host works without a key, and is given nothing that names content | Hosts without a key (T12); a search of everything it was sent and stored for paths, the title, plaintext and plaintext hashes (T13) | Passed for simulated nodes (C) and for four daemons, two of them hosts (D). With daemons hashes of plaintext are not searched for. Frames are taken at the hand-over to the transport, so **neither shows the wire** |
| Hosts refuse what the format forbids | T14 to T16 | Passed (C) |
| Keys go only to the entitled, and wrong keys are never stored | T21 to T26 | Passed (C). With daemons (D): the hosts have no key, the logs have none, and a removed reader does not get the new one |
| Rotation closes later content, and only that | T27 and T29; **and T28, which shows that a removed reader still reads what did not change** | Passed (C), with T27 changed as the design asked: the removed reader keeps the version it had. The same with daemons (D), but for T28 |
| A sealed site stays sealed; an epoch never goes back | T31 | Passed (C). Also that a key that was moved still says so and signs no open version (C), and that a daemon that lost its list, or its entry as well, publishes sealed (D) |
| A lying publisher is refused | T35 to T37; fuzzing of the four new parsers | T35 to T37 passed (C), T37 also with a key that comes after the broken version. Fuzzing not started |
| The gateway serves no sealed site | T20 | Passed (D), by identifier and by name, on the publisher's node, with an HTTP client of the tests. No browser. Time was not measured |
| Nothing is lost by a crash while publishing | T11 | Passed for the node's requests (C). For the daemon (D) only for a key file that cannot be written before the sealing. No daemon was killed while it published a sealed site |
| The cost | One benchmark in CI, reported and not enforced | Not started |
| A stolen node cannot act for the person; a suspension can be lifted | Stage 2 tests | Not started |
| Recovery from the words alone | Stage 3: every state directory destroyed, a fourth node recovers through the host | Not started |
| A locked node hosts and reads nothing | Stage 4 tests | Not started |
| **The construction is sound** | A reading by a cryptographer from outside | **Not arranged. Until then: test data only** |
| It works behind routers | The router experiment with a sealed site | Not started |
| It works between separate computers | Roadmap, as for everything else in TUR Network | Not possible with what the project has |

Failure looks like: T8 cannot be made to agree; T13 finds a path, a title or a hash
of plaintext; a review faults section 5.4; sealing is slower than 50 MiB/s on the CI
machine; a new crate fails the licence or advisory check. The design, section 16,
says what follows in each case.
