<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network: technology evaluation

Research date: **23 December 2026**. Versions, prices, advisories and laws in
this document are those of that day. They age: check a version before pinning
it, and treat every money figure as out of date.

This is desk research. Nothing here was built, run or measured by the project.
The decisions it led to are described in
[tur-network.md](../architecture/tur-network.md) and proposed in
[ADR-0030](../adr/0030-tur-network.md); the attacks it describes are used in the
[threat model](../architecture/tur-network-threat-model.md).

## 0. The answer in short

No technique here is new. Identity by key, encrypted transport, hole punching,
content addressing, document sync and sandboxed WebAssembly all exist and can be
reused. What the search did not find shipped is their integration, without an
account or a token, in a general-purpose Linux desktop (section 8).

### 0.1 Picks, and the decision each led to

The numbers are the architect's decisions of 23 December 2026; the short name is
given so that a reference survives a renumbering.

| Subject | Pick of this research | Verdict | Decision it led to |
|---|---|---|---|
| Transport (sections 2 and 3) | **iroh 1.7.0**, minimal features, own relay, own DNS/pkarr server when one is wanted, mDNS as an add-on crate | REUSE | 4 (transport behind the shell), 3 (two programs), 9 (discovery kept apart). Followed |
| Storage (section 4, part 2 C) | `blake3` + `bao-tree`; iroh-blobs only behind a project trait; full replicas, no erasure coding yet | REUSE / wrap | 10 (content addressing), 12 (hosting, "verified, not requested"), 13 (deletion). **Decided differently for version 1**: see 0.3 |
| Sync (section 5) | `automerge` 0.13 core with a thin sync of our own (`automerge::sync` + `negentropy`) | REUSE the core | 15 (sync, planned). Followed |
| Compute (section 6) | `wasmtime` LTS 48.0.x, core modules, no WASI, in an OS-sandboxed child process | REUSE | 16 (compute, planned). Followed; licence point in 0.2 |
| Identity (section 7) | One Ed25519 key per machine, a signed log of a person's machines, petnames; Biscuit later | build small | 5 (identity), 6 (signed statements), 7 (pairing), 8 (admission). Followed; the log is planned |
| Websites (part 2 A) | A signed, numbered head over a hashed index; loopback gateway with one origin per site | build small | 11 (sites). Followed; the gateway is planned |
| Encryption of stored content (part 2 B) | Random key per file, chunked authenticated encryption, HPKE to wrap keys, address the ciphertext | REUSE primitives | 14 (encryption, planned). Followed |
| AI (part 2 D) | Route whole requests inside a group of people who know each other | build small | 17 (AI). Followed |
| Accounting (part 2 F) | Closed group; accounting displayed at most | build small | 18 (economics: no token). Followed |
| Mining (part 2 E) | Facts only | none | 18 (not planned; the owner decides) |
| Open membership (section 9) | Do not depend on it for anything that matters to security | position | 2 (trust circles first). Followed |

### 0.2 Open items for the owner: three licence questions

The research listed three problems against the project's list of licences that
may be linked into its programs. That list is enforced in CI by
`scripts/sbom-programs.py`; it is a list in that script, not a `cargo-deny`
configuration.

1. **`wasmtime`: `Apache-2.0 WITH LLVM-exception`** (also cranelift, pulley,
   `regalloc2`, `target-lexicon`). The research reported that this string is
   *not* on the list, because `cargo-deny` treats it as a licence of its own
   ([cargo-deny](https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html)).
   **Checked in the repository while writing this document: the project's own
   script accepts it.** `ALLOWED_EXCEPTIONS` has contained `LLVM-exception` since
   12 November 2026 (commit c66fd19), and its `acceptable()` function returns true
   for the string. So CI would not stop wasmtime for this reason. What is left
   for the owner: confirm that the exception is meant to cover a runtime linked
   into a TUR program, because `docs/dependencies/licence-review.md` does not
   mention it. With *default* features wasmtime still fails, on `option-ext`
   (MPL-2.0).
2. **`loro` and `keyhive_core` need `imbl` (MPL-2.0-or-later, written `MPL-2.0+`).**
   The script refuses MPL-2.0. Both are therefore out unless the owner grants an
   exception. Nothing in the current plan needs either; Loro would be the
   runner-up for sync if MPL were allowed.
3. **libp2p's `upnp` feature needs `attohttpc` (MPL-2.0).** Refused by the script.
   It matters only if libp2p is ever adopted, and leaving out `upnp` avoids it.

**All licence results in this document come from an index-based resolver, not
from Cargo.** A script of ours resolved dependencies and features from the
crates.io index for Linux x86_64 and read licences from the crates.io API. It
reads licence expressions more loosely than the project's script (it ignores
parentheses), so it could have passed an expression it should not have. Every
row must be confirmed by Cargo in CI before a crate is adopted.

### 0.3 The one place where the architecture chose differently

This research recommends BLAKE3 with `bao-tree` for content addressing. The
architect chose, for storage version 1, **SHA-256 over fixed 256 KiB chunks,
listed in a manifest, with an algorithm byte in every identifier**. BLAKE3 with
`bao-tree` stays the planned second algorithm. Both sides:

| | SHA-256 chunk lists (chosen for version 1) | BLAKE3 + `bao-tree` (recommended here, planned second) |
|---|---|---|
| New dependencies | None: SHA-256 comes from `ring`, which the core already uses | `blake3` (9 crates) and `bao-tree` (45 crates in its tree, pre-1.0, one yanked release) |
| Fetching from an untrusted source | Every chunk is checked against its own hash, whoever sends it, once the manifest has been checked | The same, and it needs only the 32-byte root |
| Smallest piece that can be checked | A whole chunk, 256 KiB | A 16 KiB group (1 KiB with `bao`) |
| Cost of one audit answer for a 1 GiB file | At least 256 KiB, and the auditor needs the manifest or the chunk's identifier | About 17 KiB (one group and about 16 pairs of hashes), and the auditor needs only the root and the length |
| Size of the list | Grows with the file: 4,096 hashes, 128 KiB before encoding, for 1 GiB | The root stays 32 bytes; the tree is stored beside the data |
| Fit with iroh-blobs | None | Same hash tree |

The arithmetic is this document's own. The argument for the choice: it adds no
crate to review, the format is simple, and it already gives the property that matters most, that a host cannot pass off
wrong bytes. The argument against it: small ranges and cheap, frequent audits are
better served by a tree, and there will be two algorithms to keep. The byte in
every identifier is what makes the second one possible without a new format. The
version 1 limit of 1 GiB a file keeps the list small. Two things would bring the
change forward: files above that limit, and audits so frequent that 256 KiB an
answer is noticed.

The chunk size differs as well: this research suggests about 1 MiB, version 1
uses 256 KiB. Both are fixed sizes, which is the part the research argues for.

### 0.4 How to read this

- **Verdicts.** REUSE: use the library or format. ADAPT: take the idea, not the
  code. INTEROPERATE later: talk to it one day. REJECT: not for this project.
- **Marks.** "Not verified" means that no primary source confirmed it. "From
  memory" means that it was not fetched again during the research. "Via search"
  means that only a search summary was read.
- **Vendor numbers** are labelled as such.
- **"Device"** keeps the meaning the sources give it. The project's own documents
  say *node*.
- Section numbers are those the decisions refer to.
- What the research could not establish is in the appendix,
  [limits of this research](#appendix-limits-of-this-research).
- **Nothing here is legal advice.**

---

# PART 1

## 1. Hard-constraint check (licence allow-list, MSRV against Rust 1.99.1, crypto backend)

Every MSRV found is at or below 1.98, so all candidates should build on the project's pin of Rust 1.99.1. The table was made by the resolver described in 0.2, from `https://index.crates.io/` and `https://crates.io/api/v1/crates/<name>`; no row has been confirmed by Cargo.

| Crate and feature set | Crates in tree | Allow-list result | Highest MSRV in tree | TLS / crypto backend |
|---|---|---|---|---|
| `iroh` 1.7.0, `default-features=false, features=["tls-ring"]` | 228 (350 across all OS targets) | **all pass** | 1.91 | rustls 0.23.49 + **ring**; no aws-lc; ed25519-dalek 3, sha2 0.11.3, tokio 1.55 |
| `iroh` 1.7.0 default (`metrics, fast-apple-datapath, portmapper, tls-ring-ml-kem`) | 244 | all pass | 1.91 | ring + `ml-kem` 0.3 (hybrid X25519MLKEM768) |
| `iroh` 1.7.0 `tls-ring,test-utils` (dev) | 309 | all pass | 1.91 | same |
| `iroh-relay` 1.7.0 `server` | 283 | all pass | 1.91 | same |
| `iroh-mdns-address-lookup` 0.6.1 | 236 | all pass | 1.91 | n/a |
| `iroh-blobs` 0.105.0 / `iroh-gossip` 0.103.0 / `iroh-docs` 0.101.0 | 278 / 229 / 290 | all pass | 1.91 | n/a |
| `libp2p` 0.57.1 `tokio,quic,kad,mdns,autonat,dcutr,relay,identify,ping,macros,ed25519` | 212 (280 all targets) | all pass | 1.88 | **aws-lc-rs 1.20 + aws-lc-sys 0.48 (C, cmake) and ring, both, not selectable** |
| same + `gossipsub,noise,tcp,yamux,dns,request-response,upnp` | 267 | **FAIL: `attohttpc` 0.30.1 (MPL-2.0)** via `igd-next` 0.17.1 ← `libp2p-upnp` 0.7.0 | 1.88 | drop `upnp` to pass |
| `quinn` 0.11.12 `--no-default, runtime-tokio,rustls-ring` | 41 | all pass | 1.85 | rustls + ring; aws-lc via `rustls-aws-lc-rs` |
| `quinn` 0.11.12 default | 50 | all pass | 1.85 | ring |
| `snow` 0.10.3 default | 36 | all pass | 1.89 | pure-Rust RustCrypto 0.11 generation; `ring-resolver` optional |
| `blake3` 1.8.9 / `bao` 0.13.1 / `bao-tree` 0.17.0 | 9 / 10 / 45 | all pass | 1.85 | n/a |
| `wasmtime` 52.0.1 `--no-default, runtime,cranelift,std` | 82 | **25 crates are `Apache-2.0 WITH LLVM-exception` only**; no MPL/GPL | 1.98 | n/a |
| `wasmtime` 52.0.1 default | 144 | as above, **plus `option-ext` 0.2.0 (MPL-2.0)** via `directories` ← `wasmtime-internal-cache` | 1.98 | n/a |
| `wasmtime` 48.0.12 (LTS) / 36.0.25 (LTS) | not walked | same licence string | 1.95 / 1.86 | n/a |
| `wasmi` 2.0.6 | 15 | all pass | 1.88 | n/a |
| `automerge` 0.13.0 | 48 | all pass | 1.90 | n/a |
| `yrs` 0.28.2 | 34 | all pass | 1.85 | n/a |
| `loro` 1.21.2 | 106 | **FAIL: `imbl` 7.1.0 + `imbl-sized-chunks` 0.2.0 (MPL-2.0+)**, required by `loro-internal` | 1.88 | n/a |
| `samod` 0.16.0 | 120 | **FAIL: `minicbor` 1.1.0 (BlueOak-1.0.0)**, required | 1.90 | n/a |
| `pkarr` 9.0.0 / `mainline` 8.0.1 | 142 / 49 | all pass | 1.88 | n/a |
| `biscuit-auth` 7.1.0 / `fastcdc` 5.0.0 / `reed-solomon-simd` 3.1.0 / `negentropy` 0.5.3 | 86 / 1 / 5 / 1 | all pass | 1.88 | n/a |

Notes on the crates the brief suspected:

- **`attohttpc` via `igd-next`:**
  - iroh's `portmapper` feature uses `igd-next` 0.18 with `default-features=false` + `aio_tokio`, where `attohttpc` is optional and not pulled.
  - libp2p-upnp uses `igd-next` 0.17.1, where it is mandatory.
- **`option-ext` via `dirs`:** only in wasmtime's `cache` feature. Not in any iroh, libp2p or quinn tree that was walked.
- **`im` / `imbl`:** required by `loro` and `keyhive_core`. Not in `automerge`.
- **`colored`, `smartstring`, old `webpki-roots`:** not found. `webpki-roots` 1.0.12 is `CDLA-Permissive-2.0`.
- **LLVM exception:**
  - The exact SPDX string is `Apache-2.0 WITH LLVM-exception`.
  - cargo-deny: "Licenses coupled with exceptions are considered distinct from the same license without the exception" (https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html).
  - For wasmtime, cranelift-*, pulley-*, `regalloc2` and `target-lexicon` it is the only licence, so a `cargo-deny` configuration would need that exact string. The project's own script already accepts it (0.2).
  - For `blake3`, `rustix`, `linux-raw-sys` and `wasmparser` it is one OR-alternative, so they pass as-is.
  - iroh's own `deny.toml` already allows it.
- **Complex strings that pass:**
  - ring: `Apache-2.0 AND ISC`.
  - aws-lc-rs: `ISC AND (Apache-2.0 OR ISC)`.
  - aws-lc-sys: a long AND of ISC/Apache/MIT/BSD-3/MIT-0 terms.
  - unicode-ident: `(MIT OR Apache-2.0) AND Unicode-3.0`.
- **RustCrypto generation:** iroh, snow, hpke 0.15 and dalek 3.x use the 0.11 generation (`sha2` 0.11, `chacha20poly1305` 0.11, `digest` 0.11). If the project's reviewed copies are 0.10.x, it will compile and review two generations or must move up.

## 2. Transport

### 2.1 iroh (n0, inc.)

- **What it is.** A Rust library that opens QUIC connections addressed by Ed25519 public key. It tries a direct UDP path (hole punching) and falls back to a relay server. Traffic is end-to-end encrypted either way.
- **How it works.** Since 1.0 it runs on `noq`, n0's hard fork of quinn. noq adds QUIC multipath, QUIC NAT traversal (draft-seemann-quic-nat-traversal, "in no way a settled spec yet") and QUIC address discovery (https://www.iroh.computer/blog/noq-announcement).
- **Language.** Rust. Official FFI bindings for Python, Node.js, Swift and Kotlin share the Rust core. No written wire specification and no independent implementation were found (not verified).
- **Licence.** `MIT OR Apache-2.0` (https://crates.io/api/v1/crates/iroh).
- **Version.** 1.7.0 on 2026-12-10, MSRV 1.91. 1.0.0 shipped 2026-06-15; there have been seven minor releases since, roughly every 2–3 weeks.
- **Stability promise.** "an iroh v1 endpoint will be able to communicate with another iroh v1 endpoint, regardless of minor version or language"; wire changes "will always coincide with a major release" (https://www.iroh.computer/blog/v1).
- **Funder.** n0, a company that sells hosted relays (its public relays are rate-limited with no uptime guarantee, https://docs.iroh.computer/concepts/relays). Funding details are not verified.
- **Deprecation.** n0's public relays stop serving 0.35.x on 31 Dec 2026 (same post). That is the version the iroh-blobs README recommends for production (https://raw.githubusercontent.com/n0-computer/iroh-blobs/main/README.md), so no "production" release of iroh-blobs exists on a supported iroh line.
- **Companion crates:**

| Crate | Version (date) | State |
|---|---|---|
| `iroh-relay`, `iroh-base`, `iroh-dns-server` | 1.7.0 (2026-12-10) | 1.x |
| `noq` | 1.7.0 (2026-12-09), MSRV 1.89 | 1.x |
| `iroh-mdns-address-lookup`, `iroh-mainline-address-lookup` | 0.6.1 (2026-10-20) | Separate repo (n0-computer/iroh-address-lookups); 0.x |
| `iroh-blobs` | 0.105.0 (2026-11-13) | README: "not yet considered production quality". 0.97–0.103 were yanked and re-issued on 2026-10-06 for a bug letting any peer push blobs (https://www.iroh.computer/blog/iroh-blobs-push-fix). No 1.0 date |
| `iroh-gossip` | 0.103.0 (2026-11-16) | HyParView + PlumTree. The next release breaks the wire format. No 1.0 date |
| `iroh-docs` | 0.101.0 (2026-06-15) | No crates release since June |
| `iroh-willow` | 0.0.1 (2025-02) | Dormant |
| `patchbay` | 0.8.0 (2026-11-26) | n0's Linux network-namespace test lab |

- **Discovery ("address lookup" in 1.x):**
  - The default preset publishes signed pkarr records to n0's `dns.iroh.link` and resolves by DNS (https://docs.iroh.computer/concepts/discovery).
  - mDNS and the BitTorrent mainline DHT are opt-in crates.
  - You can run your own `iroh-dns-server` (pkarr relay + DNS) and your own relay.
  - The public relays are rate-limited with "no uptime or performance guarantees" (https://www.iroh.computer/blog/v1).
- **Security model:**
  - TLS 1.3 inside QUIC, with the endpoint's Ed25519 key authenticating both sides (rustls 0.23).
  - A relay sees endpoint ids, timing and volume, not content.
  - Endpoint ids are public and linkable. "Making iroh public keys private is not on our roadmap"; blinded lookup is only a proposal.
- **Known weaknesses:**
  - Ten GitHub advisories on n0-computer/iroh in Oct–Dec 2026, mostly relay denial of service. High severity ones include GHSA-rqw2-29g8-jwxw, GHSA-2gf7-pq49-93p2, GHSA-7cq4-mhxw-xw78 and GHSA-6c8f-xpqm-ff3v.
  - GHSA-6c8f-xpqm-ff3v (relay challenge not bound) led to relay protocol v3 in 1.6.0.
  - n0 says "none of the exploits reported could lead to breaking encryption or remote code execution" (https://www.iroh.computer/blog/iroh-1-6-0, https://www.iroh.computer/blog/iroh-1-4-2).
  - No third-party audit was found.
  - Advisories are GHSA-only. OSV's crates.io feed returns nothing for iroh, so `cargo audit` will not see them.
  - One company, one implementation, on a forked QUIC stack that follows IETF drafts.
- **Cost to adopt.** Small API (one `Endpoint`, QUIC streams). 228 crates minimal. Brings reqwest/hyper for relay and pkarr HTTP.
- **Verdict: REUSE as a library**, wrapped in a project-owned trait.

### 2.2 rust-libp2p

- **What it is.** The Rust implementation of libp2p, a modular stack: transports, security handshakes, multiplexers and protocols (Kademlia, mDNS, AutoNAT, DCUtR hole punching, circuit relay v2, gossipsub). Peers are identified by a hash of their public key.
- **Licence.** MIT.
- **Version.** `libp2p` 0.57.1 (2026-10-15), MSRV 1.88. 0.57.0 was 2026-09-11 and 0.56.0 was 2025-06-27, a 15-month gap.
- **Sub-crates at 0.57:** kad 0.49.0, mdns 0.49.0, autonat 0.16.0, dcutr 0.15.0, relay 0.22.0, gossipsub 0.50.1, quic 0.14.0, noise 0.47.0, tls 0.7.0, identity 0.3.1, swarm 0.48.0.
- **Maintenance:**
  - Two maintainers are named in the README.
  - Of the last 100 commits (22 Oct–21 Dec 2026), 67 were dependabot.
  - 356 open issues. ROADMAP.md is stale.
- **Funding.** libp2p as a whole lists Protocol Labs, Optimism, Filecoin, Ethereum Foundation and Celestia as supporters, and $3.3M in grants for 2024–2025 (https://libp2p.io/reports/annual-reports/2025/).
- **API churn.** 0.x; 0.56 removed async-std. Every minor release is breaking across sub-crates.
- **Documentation problem.** docs.rs failed to build `libp2p` 0.57.0/0.57.1 and `libp2p-swarm` 0.48.0, `-quic` 0.14.0, `-autonat` 0.16.0 and `-kad` 0.49.0. The last good umbrella build is 0.56.0. That is a real cost if code is written without a compiler.
- **Security model.** Noise XX or TLS 1.3 with a libp2p certificate extension. Protocols are specified (https://github.com/libp2p/specs) and implemented in Go, JS, Rust and others.
- **Known weaknesses:**
  - The Kademlia DHT is open to Sybil and eclipse attacks (section 9a).
  - 2026 advisories: gossipsub RUSTSEC-2026-0534/0535/0536/0537 (remote panic, unbounded memory), libp2p-quic RUSTSEC-2026-0525 (remote panic on certificate expiry), yamux CVE-2026-31814 and CVE-2026-32314.
- **Crypto backend.** `libp2p-tls` hard-codes rustls with `aws-lc-rs` + `prefer-post-quantum`. `libp2p-quic` hard-codes quinn's `rustls-aws-lc-rs`. The tree also contains ring (via rcgen and snow's `ring-resolver`).
- **Cost to adopt.** Large: `Swarm`, `NetworkBehaviour` derive, and per-protocol event enums.
- **Verdict: INTEROPERATE later.** Choose it only if IPFS or other non-Rust libp2p peers must connect.

### 2.3 quinn + rustls, and Noise/snow

| Item | What it is | Licence | Latest, MSRV | Notes | Verdict |
|---|---|---|---|---|---|
| `quinn` | Pure-Rust QUIC (RFC 9000) on tokio | MIT OR Apache-2.0 | 0.11.12 (2026-09-14); `quinn-proto` 0.11.19 (2026-09-30); MSRV 1.85 | See below | REUSE only if scope is LAN + relay-only |
| `rustls` | TLS 1.2/1.3 library | Apache-2.0 OR ISC OR MIT | 0.23.49 (2026-12-11); 0.24.0-dev.4 (2026-12-18); MSRV 1.85 | Five advisories Sep–Oct 2026 (RUSTSEC-2026-0285, 0346–0349), fixed in 0.23.4x. Supports RFC 7250 raw public keys | REUSE (already in the project) |
| `snow` | Noise Protocol Framework (spec rev 34, no `fallback`) | Apache-2.0 OR MIT | 0.10.3 (2026-12-01); MSRV 1.87 | "one security audit by Trail of Bits". RUSTSEC-2026-0626 (2026-11-30, CVSS 4.8: failed handshake does not restore cipher state), fixed in 0.10.2 / 0.9.7 | REJECT for phase 1; REUSE later if a non-QUIC link is needed |

quinn details:

- **Maintenance.** Founded in 2018; funded through OpenCollective. The MSRV policy is "at least 6 months old". No 0.12 release yet.
- **What it lacks.** No multipath, NAT traversal or address discovery. That is why n0 forked it.
- **2026 advisories.** Eleven `quinn-proto` advisories, including RUSTSEC-2026-0037 (CVE-2026-31812, remote panic) and RUSTSEC-2026-0185 (memory exhaustion). All are fixed by 0.11.19.
- **snow versus QUIC.** TLS 1.3 in QUIC already gives mutual authentication by raw key, so snow would add a second handshake to review for no gain.

### 2.4 Other connectivity shapes

| Project | What it is | Licence | Latest | Why not as the base | Verdict |
|---|---|---|---|---|---|
| boringtun | Userspace WireGuard protocol only | BSD-3-Clause | 0.7.1 (2026-05-01) | README says it "is currently undergoing a restructuring". No discovery, NAT traversal or relay. Needs a TUN device (https://raw.githubusercontent.com/cloudflare/boringtun/master/README.md) | REJECT |
| gotatun (Mullvad fork) | Same | **MPL-2.0** | 0.11.0 (2026-12-08), MSRV 1.95 | Licence refused | REJECT |
| Tailscale / Headscale | WireGuard mesh with a coordination server and DERP relays | BSD-3-Clause client; coordination server closed (https://tailscale.com/opensource) | v1.106.7 (2026-12-16); Headscale v0.29.9 (2026-12-22) | Trust is hub-and-spoke. Go. Rust crate `tailscale` 0.8.1 is "work-in-progress" with no private DERP support | ADAPT ideas |
| Nebula | Certificate-based IP overlay with lighthouses | MIT | v1.12.0 (2026-10-29) | Go. One CA per network. CVE-2026-25793 (blocklist bypass) | ADAPT ideas |
| Yggdrasil | Key-addressed IPv6 overlay | LGPL-3.0 with linking exception | v0.5.16 (2026-12-20) | "alpha-level research project". No hole punching (https://yggdrasil-network.github.io/about.html) | ADAPT ideas |
| Tor / Arti | Rust Tor client | MIT OR Apache-2.0 | `arti-client` 0.49.0 (2026-12-01), MSRV 1.92 | "You can't be a relay". A private test network needs C Tor + chutney. API not stable (https://docs.rs/crate/arti-client/latest/source/README.md) | INTEROPERATE later (opt-in privacy transport) |
| GNUnet | C network stack (R5N DHT, CADET, GNS) | AGPL-3.0-or-later | 0.29.0 (2026-08-20) | Licence. Wire breaks between releases (https://www.gnunet.org/en/news/2026-08-0.29.0.html) | REJECT |
| Veilid | All-in-one Rust P2P framework | **MPL-2.0** | `veilid-core` 0.6.0 (2026-12-15), MSRV 1.95 | Licence. Monolithic. Unstable API | REJECT (ADAPT ideas) |
| Holepunch / HyperDHT | JavaScript DHT + hole punching | MIT / Apache-2.0 | `hyperdht` 6.37.0 | JS reference, no spec. Rust port `peeroxide` 1.8.3 is months old | ADAPT ideas |
| Freenet (rewrite) | Wasm-contract application platform | AGPL (core), LGPL (stdlib) | 0.2.180 (2026-12-22) | Licence. A platform, not a transport | REJECT |
| Hyphanet | Java anonymous datastore | GPL-2.0-or-later | build 1507 (2026-09-04) | Licence. Java | REJECT |

Sources, by row:

- boringtun: https://crates.io/api/v1/crates/boringtun. gotatun: https://crates.io/api/v1/crates/gotatun and https://raw.githubusercontent.com/mullvad/gotatun/main/README.md.
- Tailscale: https://api.github.com/repos/tailscale/tailscale/releases/latest and https://raw.githubusercontent.com/tailscale/tailscale-rs/main/README.md. Headscale: https://api.github.com/repos/juanfont/headscale/releases/latest.
- Nebula: https://api.github.com/repos/slackhq/nebula/releases?per_page=5 and, via search, https://osv.dev/vulnerability/CVE-2026-25793.
- Yggdrasil: https://api.github.com/repos/yggdrasil-network/yggdrasil-go/releases?per_page=5 and its licence, https://raw.githubusercontent.com/yggdrasil-network/yggdrasil-go/develop/LICENSE.
- Arti: https://crates.io/api/v1/crates/arti-client and https://arti.torproject.org/contributing/for-developers/testing.
- GNUnet: https://docs.gnunet.org/latest/developers/contributing.html (licence).
- Veilid: https://crates.io/api/v1/crates/veilid-core, https://gitlab.com/veilid/veilid/-/raw/main/LICENSE and https://gitlab.com/veilid/veilid/-/raw/main/CHANGELOG.md.
- Holepunch: https://registry.npmjs.org/hyperdht/latest and https://raw.githubusercontent.com/holepunchto/hyperdht/main/README.md. `peeroxide`: https://crates.io/api/v1/crates/peeroxide.
- Freenet: https://crates.io/api/v1/crates/freenet and https://raw.githubusercontent.com/freenet/freenet-core/main/LICENSE.md.
- Hyphanet: https://api.github.com/repos/hyphanet/fred/releases?per_page=4 and https://raw.githubusercontent.com/hyphanet/fred/next/README.md.

Ideas worth borrowing:

- A key-addressed relay that doubles as the signalling path (Tailscale's DERP; iroh already has this).
- The user's own well-connected devices acting as relays (Tailscale Peer Relays, GA 2026-02-18, https://tailscale.com/blog/peer-relays-ga).
- Early NAT classification before trying to punch.
- Signed, expiring bootstrap lists with a replaceable signing key (Veilid 0.6, https://gitlab.com/veilid/veilid/-/raw/main/BOOTSTRAP-SETUP.md).
- Deterministic network simulation with `turmoil` alongside namespace tests (Freenet, https://raw.githubusercontent.com/freenet/freenet-core/main/crates/core/Cargo.toml).

## 3. Synthesis 1: rust-libp2p vs iroh vs quinn + own thin protocol (phase 1)

### 3.1 Head-to-head

| | rust-libp2p 0.57.1 | iroh 1.7.0 | quinn 0.11.12 + own protocol |
|---|---|---|---|
| Identity | `PeerId` = hash of public key (Ed25519, also RSA/secp256k1/ECDSA) | `EndpointId` = the Ed25519 public key (32 bytes, z-base-32 text) | Our own: Ed25519 raw public key in TLS (RFC 7250) with a custom rustls verifier |
| Discovery | Kademlia DHT (needs bootstrap nodes), mDNS, rendezvous, identify | Pkarr-over-HTTP + DNS (self-hostable server), mDNS crate, mainline DHT crate, in-memory, custom trait | None; mDNS and a rendezvous service would have to be written |
| NAT traversal | AutoNAT v1/v2, DCUtR, circuit relay v2, UPnP (MPL dependency) | Built in: QUIC address discovery, QUIC NAT traversal, multipath, relay fallback; UPnP/PCP/NAT-PMP via `portmapper` | None; hole punching and a relay would have to be written |
| Success data | **70% ± 7.1%** DCUtR success; 4.4M attempts, 85,000+ networks, 167 countries; conditional on relay reservation and address discovery succeeding (IMC '26, https://arxiv.org/abs/2604.12484) | "roughly 9 out of 10" configurations direct; "95% of data transferred… pass directly". **Vendor figures, no dataset** (https://docs.iroh.computer/concepts/holepunching, https://www.iroh.computer/blog/v1) | None |
| Relay self-hosting | Example `relay-server`; a binary has to be assembled from the `relay` behaviour | `iroh-relay` binary and library, Docker image, access control (allowlist, denylist, shared token, HTTP hook) | To be written |
| API stability | 0.x, breaks each minor; 15-month release gap | 1.x semver and wire promise; companion crates still 0.x | quinn 0.11 stable for about two years; the protocol would be the project's own |
| Docs for exact version | docs.rs build **failed** for 0.57 | docs.rs builds exist for 1.7.0 | Good |
| Crates (minimal, Linux) | 212 | 228 | 41 |
| Extra C code in build | **Yes** (aws-lc-sys: cmake, C compiler) plus ring | ring only (already reviewed by the project) | ring only |
| Non-Rust interop | **Best**: Go, JS and others from a public spec | FFI bindings to the same Rust core; no spec | None unless a specification is written |
| Licence | MIT; `upnp` feature fails allow-list | MIT OR Apache-2.0; whole tree passes | MIT OR Apache-2.0; passes |
| MSRV | 1.88 | 1.91 | 1.85 |
| 2026 advisories | gossipsub ×4, quic ×1, yamux ×2 | 10 GHSAs, mostly relay DoS | quinn-proto ×11 |
| Bus factor | 2 maintainers, foundation grants | One company | Small volunteer team; widely depended on |

Other published direct-connection numbers, for calibration:

- Tailscale: "more than nine out of 10 connections… end up being direct" (internal metrics, 2025-10-15, https://tailscale.com/blog/nat-traversal-improvements-pt-1).
- Holepunch: "roughly 95% direct" (no method given, https://pears.com/news/p2p-from-scratch-part-1-the-internet-is-hostile/).
- WebRTC 2016 call data: about 18% relayed (https://medium.com/@fippo/what-kind-of-turn-server-is-being-used-d67dbfc2ff5d).

The vendor figures (about 90%+) and the only peer-reviewed measurement (70%) disagree. Plan relay capacity for 10–30% of pairs.

### 3.2 Pick and what would change it

**Pick: iroh 1.7.0.**

- It is the only candidate that gives dial-by-key, hole punching, relay fallback and reconnection across network changes as one stable 1.x API.
- It reuses the project's reviewed rustls 0.23 + ring and brings no C library that needs cmake. (`ring` itself contains C and assembly.)
- Its whole tree passes the allow-list.
- It has docs for the exact version.
- It ships an in-process relay and DNS/pkarr server for tests.

What would change this pick:

1. **Interop requirement.** A hard need for independent non-Rust implementations or IPFS/libp2p interop points to libp2p.
2. **Vendor risk.** n0 relicenses, is acquired, stops maintaining `noq`, or the NAT-traversal draft diverges so that `noq` becomes a dead end. Mitigate now by keeping iroh behind a trait whose surface is "connect by key, accept, streams, path info".
3. **Scope cut.** If phase 1 shrinks to LAN plus always-relayed WAN, quinn plus about 2,000 lines of own code is smaller and easier to audit.
4. **Measured failure.** The project's own namespace tests show iroh's direct-path rate materially below libp2p's on the NAT types that matter.
5. **Security record.** A crypto or remote-code-execution bug class appears (so far only DoS), or still no third-party audit by the time this ships.

### 3.3 Testing each in CI with only our own relay and bootstrap, in Linux namespaces

| Stack | Smallest test | NAT test in namespaces |
|---|---|---|
| iroh | In-process, with dev-dependency feature `test-utils`: `iroh::test_utils::run_relay_server()` gives a relay on 127.0.0.1 with self-signed TLS and QUIC address discovery. `iroh::test_utils::DnsPkarrServer::run()` gives DNS + pkarr. Endpoints use `presets::Minimal`, `RelayMode::Custom(relay_map)` and `.ca_tls_config(CaTlsConfig::insecure_skip_verify())` | `patchbay` 0.8.0 (https://github.com/n0-computer/patchbay): unprivileged user namespaces, `nft` and `tc`; `Lab::new()`, `add_router().preset(RouterPreset::Home / Public)`, `add_device().iface("eth0", router.id())`, `dev.spawn(..)`. Put the relay on a "public" router and two endpoints behind two "home" routers, then assert on `Connection::paths()` that a non-relay path becomes selected. Ubuntu 24.04 runners need `sysctl kernel.apparmor_restrict_unprivileged_userns=0` |
| rust-libp2p | `libp2p-swarm-test` 0.7.0 with memory transports; our own relay and Kademlia bootstrap node as processes | Copy libp2p/test-plans hole-punch interop: docker-compose with a relay, two router containers doing masquerade NAT, dialer and listener, over TCP and QUIC. Or the same with `ip netns` + nftables. Repo examples: `examples/dcutr`, `examples/relay-server` |
| quinn + own | Two endpoints on loopback with rcgen or raw-key certificates | Our own rendezvous and relay binaries in namespaces; everything to be written, including the NAT matrix |

Two cautions for the iroh route:

- **Relay bind address.** `run_relay_server()` binds only to `127.0.0.1`. For a relay in its own namespace, copy its body (about 25 lines, `iroh/src/test_utils.rs` at tag v1.7.0) with a routable bind address, or run the `iroh-relay` binary.
- **`--dev` mode has no QUIC address discovery.** `iroh-relay --dev` is plain HTTP on port 3340. Without address discovery, endpoints probably cannot learn their public address, so NAT tests would only show relayed paths. That is an inference; test it. For hole-punch tests give the relay a self-signed certificate and enable QUIC (port 7824).

### 3.4 iroh 1.7.0: exact pins, features and API names

**Cargo pins**

```toml
[dependencies]
iroh = { version = "=1.7.0", default-features = false, features = ["tls-ring"] }
iroh-mdns-address-lookup = "=0.6.1"   # LAN discovery; depends on iroh "1.7", default-features = false
# optional: add "portmapper" to iroh features for UPnP/PCP/NAT-PMP (tree still passes the allow-list)

[dev-dependencies]
iroh = { version = "=1.7.0", default-features = false, features = ["tls-ring", "test-utils"] }
patchbay = "=0.8.0"                    # Linux only; network-namespace NAT lab

# relay binary (separate build): cargo build --package iroh-relay --features server
# DNS/pkarr binary: iroh-dns-server 1.7.0
```

Feature notes:

- **Left out:**
  - `metrics`.
  - `fast-apple-datapath`.
  - `tls-ring-ml-kem` (adds `ml-kem` and the post-quantum hybrid key exchange; opt in later if wanted).
  - `tls-aws-lc-rs`.
  - `qlog`.
  - `platform-verifier`.
  - `unstable-*`.
- **No browser or WebRTC code** in native builds; the wasm paths are `cfg(wasm_browser)`.
- **Without `tls-ring` or `tls-aws-lc-rs`** the caller must set `.crypto_provider(..)` or `bind` fails.

**Names a daemon calls.** These were read from docs.rs for 1.7.0 and the v1.7.0 source, not compiled. Where a type is re-exported at the crate root, the path given is the one that was seen; check the "Re-exports" list on https://docs.rs/iroh/1.7.0/iroh/.

| Task | Names | docs.rs (1.7.0) |
|---|---|---|
| Keys | `iroh::SecretKey::{generate(), from_bytes(&[u8;32]), to_bytes(), public(), sign()}`; `iroh::PublicKey` = `iroh::EndpointId` with `as_bytes()`, `from_bytes`, `to_z32()`, `fmt_short()`, `verify()` | https://docs.rs/iroh/1.7.0/iroh/struct.SecretKey.html |
| Build endpoint | `iroh::Endpoint::builder(preset: impl Preset) -> Builder`; `Builder::empty()`; `.secret_key(SecretKey)`, `.alpns(Vec<Vec<u8>>)`, `.bind_addr(..)`, `.relay_mode(RelayMode)`, `.address_lookup(impl AddressLookupBuilder)`, `.clear_address_lookup()`, `.ca_tls_config(CaTlsConfig)`, `.dns_resolver(DnsResolver)`, `.hooks(impl EndpointHooks)`, `.transport_config(QuicTransportConfig)`, `.portmapper_config(..)`, `.clear_relay_transports()`, `.clear_ip_transports()`, `async .bind() -> Result<Endpoint, BindError>` | https://docs.rs/iroh/1.7.0/iroh/endpoint/struct.Builder.html |
| Presets | `iroh::endpoint::presets::{Empty, Minimal, N0, N0DisableRelay}`; `trait Preset { fn apply(self, Builder) -> Builder }` | https://docs.rs/iroh/1.7.0/iroh/endpoint/presets/index.html |
| No n0 infrastructure | Use `presets::Minimal`. It sets only the crypto provider; `Builder::empty()` starts with no address lookup and `RelayMode::Disabled`. `presets::N0` is what adds n0's relays and `dns.iroh.link` | same |
| Custom relay | `iroh::RelayMode::{Disabled, Default, Staging, Custom(RelayMap)}`; `RelayMode::custom(impl IntoIterator<Item = RelayUrl>)`; `RelayMap::{empty(), try_from_iter(..), insert(..), with_auth_token(..)}`; `RelayConfig::new(url, quic)`, `.with_auth_token(..)`; at run time `Endpoint::insert_relay(RelayUrl, Arc<RelayConfig>)`, `remove_relay` | https://docs.rs/iroh/1.7.0/iroh/endpoint/enum.RelayMode.html |
| Own discovery | `iroh::address_lookup::{PkarrPublisher::builder(url), PkarrResolver::builder(url), DnsAddressLookup::builder(origin_domain), MemoryLookup::new()}`; traits `AddressLookup { publish(&self, &EndpointData); resolve(&self, EndpointId) -> Option<BoxStream<..>> }` and `AddressLookupBuilder`; add after bind with `endpoint.address_lookup()?.add(service)` | https://docs.rs/iroh/1.7.0/iroh/address_lookup/index.html |
| mDNS | `iroh_mdns_address_lookup::{MdnsAddressLookup, DiscoveryEvent::{Discovered{endpoint_info,..}, Expired{endpoint_id}}}`; `MdnsAddressLookup::builder().build(endpoint.id())`, then `.add(mdns.clone())`, `mdns.subscribe().await` | https://docs.rs/iroh-mdns-address-lookup/0.6.1/iroh_mdns_address_lookup/ |
| Addresses | `Endpoint::{id(), addr(), watch_addr(), online().await, home_relay_status(), bound_sockets(), network_change().await}`; `EndpointAddr::new(id).with_relay_url(url).with_ip_addr(sock)`; `TransportAddr::{Relay(RelayUrl), Ip(SocketAddr), Custom(..)}`. `online()` waits for a relay handshake and has no timeout | https://docs.rs/iroh/1.7.0/iroh/endpoint/struct.Endpoint.html |
| Dial | `async Endpoint::connect(impl Into<EndpointAddr>, alpn: &[u8]) -> Result<Connection, ConnectError>`; `connect_with_opts(.., ConnectOptions)` | same |
| Accept | `Endpoint::accept()` is a future yielding `Option<Incoming>`; `Incoming` implements `IntoFuture<Output = Result<Connection, ConnectingError>>`; also `Incoming::{accept(), refuse(), retry(), ignore(), remote_addr()}` | same |
| Protocol routing | `iroh::protocol::{Router, ProtocolHandler, AcceptError}`; `Router::builder(endpoint).accept(ALPN, handler).spawn()`; `router.shutdown().await`; `trait ProtocolHandler { async fn accept(&self, Connection) -> Result<(), AcceptError>; .. }` | https://docs.rs/iroh/1.7.0/iroh/protocol/index.html |
| Streams | `Connection::{open_bi(), accept_bi(), open_uni(), accept_uni(), send_datagram(), read_datagram(), remote_id() -> EndpointId, alpn() -> &[u8], close(VarInt, &[u8]), closed().await, stats()}`; `SendStream::{write_all, finish}`, `RecvStream::{read_exact, read_to_end}`. A stream becomes visible to the peer only after the first write | https://docs.rs/iroh/1.7.0/iroh/endpoint/struct.Connection.html |
| Direct or relayed? | `Connection::paths() -> PathList` (`iter()`, `len()`, `get(PathId)`); each `Path` has `is_relay()`, `is_ip()`, `is_selected()`, `remote_addr() -> &TransportAddr`, `rtt()`, `stats()`. Changes: `Connection::path_events()` yields `PathEvent::{Opened{..}, Closed{..}, Selected{..}, Lagged{..}}` (non-exhaustive); `paths_stream()` | same |
| Admission control | `EndpointHooks::{before_connect, after_handshake}` returning `BeforeConnectOutcome` / `AfterHandshakeOutcome::{Accept, Reject}` | Builder page |
| Shut down | `Endpoint::close().await`, `is_closed()`, `closed()` | Endpoint page |
| Test relay | `iroh::test_utils::run_relay_server() -> Result<(RelayMap, RelayUrl, Server), SpawnError>`; `run_relay_server_with(quic: bool)`; `run_relay_server_with_access(quic, Arc<dyn DynAccessControl>)`; `iroh::test_utils::DnsPkarrServer::{run().await, preset(), dns_resolver(), pkarr_url(), on_endpoint(&id, timeout)}`; client side `iroh::tls::CaTlsConfig::insecure_skip_verify()`. The iroh-relay README calls this `CaRootConfig`; the source says `CaTlsConfig` | feature-gated; read `iroh/src/test_utils.rs` at tag v1.7.0 |
| Relay as library | `iroh_relay::server::{Server::spawn(ServerConfig), ServerConfig { relay, quic, metrics_addr }, RelayConfig::new(http_bind_addr), TlsConfig, CertConfig, QuicConfig::new(addr), Limits, AllowAll, AccessControl}`. With `tls: None` it serves plain HTTP. `Server::{http_addr(), https_addr(), quic_addr(), http_url(), https_url(), shutdown()}` | https://docs.rs/iroh-relay/1.7.0/iroh_relay/server/index.html |
| Relay as binary | `iroh-relay --dev` (HTTP on 3340, no QUIC address discovery) or a config file | https://github.com/n0-computer/iroh/tree/v1.7.0/iroh-relay |

Relay config file keys:

- `http_bind_addr`.
- `[tls]` with `https_bind_addr`, `hostname`, `cert_mode = "LetsEncrypt"` or `"Manual"`, `cert_dir`, `contact`.
- `enable_quic_addr_discovery = true`.
- `access = "everyone"`, or `access.allowlist`, `access.denylist`, `access.shared_token` (env `IROH_RELAY_ACCESS_TOKEN`), `access.http.url`.

Skeleton (written from the names above, **not compiled**):

```rust
use iroh::{Endpoint, RelayMode, RelayUrl, SecretKey};
use iroh::endpoint::presets;
use iroh::address_lookup::{PkarrPublisher, PkarrResolver};

const ALPN: &[u8] = b"example/p2p/1";

let relay: RelayUrl = "https://relay.example.org".parse()?;
let ep = Endpoint::builder(presets::Minimal)          // nothing from n0
    .secret_key(secret_key)                           // SecretKey loaded from disk
    .alpns(vec![ALPN.to_vec()])
    .relay_mode(RelayMode::custom([relay.clone()]))   // only our relay
    .address_lookup(PkarrPublisher::builder(pkarr_url.clone()))
    .address_lookup(PkarrResolver::builder(pkarr_url))
    .bind().await?;

// accept side
while let Some(incoming) = ep.accept().await {
    let conn = incoming.await?;                       // Result<Connection, ConnectingError>
    let peer = conn.remote_id();                      // EndpointId (Ed25519 public key)
    let (mut send, mut recv) = conn.accept_bi().await?;
    let direct = conn.paths().iter().any(|p| p.is_selected() && !p.is_relay());
}

// dial side
let conn = ep.connect(peer_id, ALPN).await?;          // EndpointId or EndpointAddr
let (mut send, mut recv) = conn.open_bi().await?;
```

n0 defaults that are avoided, from `iroh/src/defaults.rs`:

- Relays `use1-1`, `usw1-1`, `euc1-1` and `aps1-1.relay.n0.iroh.link.`
- Pkarr relay `https://dns.iroh.link/pkarr`.
- Pkarr TTL 30 s, republish every 5 minutes.

## 4. Storage

| Item | What it is | Licence | Latest | State and weaknesses | Verdict |
|---|---|---|---|---|---|
| Kubo (Go IPFS) | Full IPFS node | MIT OR Apache-2.0 | v0.43.2 (2026-11-24) | README: "There is no dedicated maintainer at the moment"; "Shipyard's IPFS maintenance work ended on September 30, 2026" (https://raw.githubusercontent.com/ipfs/kubo/master/README.md) | REJECT; INTEROPERATE later via CAR export |
| Helia | TypeScript IPFS | Apache-2.0 OR MIT (https://raw.githubusercontent.com/ipfs/helia/main/README.md) | 2026-12-22 (https://api.github.com/repos/ipfs/helia/releases/latest) | Not Rust | REJECT |
| Rust IPFS nodes (`rust-ipfs` 0.16.0, `ipfs-embed`, n0's old "beetle") | Rust nodes | MIT/Apache | 2026-07 / 2023 / abandoned | One maintainer, "alpha" (https://raw.githubusercontent.com/dariusc93/rust-ipfs/libp2p-next/README.md); dead; n0 dropped IPFS compatibility (https://iroh.computer/docs/ipfs) | REJECT |
| `cid` 0.11.4, `multihash` 0.19.5, `multibase` 0.9.3 | Identifier encodings | MIT | 2026 | Small and stable | REUSE at export edges only |
| `blake3` | Hash; `hazmat` module exposes subtree values | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | 1.8.9 (2026-12-01) | Mature (https://docs.rs/blake3/latest/blake3/hazmat/index.html) | REUSE |
| `bao` | Original verified streaming | CC0-1.0 OR Apache-2.0 | 0.13.1 (2025-04-07) | "beta… not been formally audited" (https://raw.githubusercontent.com/oconnor663/bao/master/README.md); fixed 1 KiB leaves | ADAPT; prefer bao-tree |
| `bao-tree` | Same tree with chunk groups and multi-range queries; wire-compatible with bao | MIT OR Apache-2.0 | 0.17.0 (2026-10-22), MSRV 1.85 | n0-maintained, pre-1.0, one yanked release (https://raw.githubusercontent.com/n0-computer/bao-tree/main/README.md) | REUSE |
| `iroh-blobs` | Blob transfer over iroh with stores, tags, GC and a multi-source downloader | MIT OR Apache-2.0 | 0.105.0 (2026-11-13) | "not yet considered production quality"; the README recommends 0.35 for production, see 2.1 (https://raw.githubusercontent.com/n0-computer/iroh-blobs/main/README.md). No provider discovery, replica count or repair; discovery is a pluggable `ContentDiscovery` trait (https://docs.rs/iroh-blobs/latest/iroh_blobs/api/downloader/index.html) | REUSE behind own trait; fallback is bao-tree over our own stream |
| BitTorrent v2 (BEP 52) | Per-file SHA-256 Merkle roots, 16 KiB leaves | spec (https://www.bittorrent.org/beps/bep_0052.html) | Draft since 2017 | `librqbit` 9.1.0 has no v2 support. Tit-for-tat does not give durability | ADAPT ideas |
| `fastcdc` | Content-defined chunking | MIT | 5.0.0 (2026-08-22) | Boundaries changed by mistake in 3.2.0 and 4.0.0, and by design in 5.0.0 (https://raw.githubusercontent.com/nlfiedler/fastcdc-rs/master/CHANGELOG.md) | REUSE only pinned, with golden-vector tests; see below |
| `gearhash` 0.1.4, `mincdc` 0.1.0 | Gear hash; newer chunker | MIT OR Apache-2.0; Zlib | 2026-09; 2025-12 | `mincdc` has one commit (https://github.com/orlp/mincdc) | watch |
| `reed-solomon-simd` | Reed-Solomon erasure coding, pure Rust | MIT AND BSD-3-Clause | 3.1.0 (2025-10-14) | Erasures only; no error detection inside a shard (https://raw.githubusercontent.com/AndersTrier/reed-solomon-simd/master/README.md) | REUSE when needed, not in phase 2 |
| `reed-solomon-erasure` | Older crate | MIT | 6.0.0 (2022) | "Looking for new owners/maintainers" (https://github.com/rust-rse/reed-solomon-erasure) | REJECT |
| `raptorq` | Fountain code | Apache-2.0 | 2.0.2 | Qualcomm patent disclosure is not royalty-free (https://datatracker.ietf.org/ipr/2554/) | REJECT |

**Guarantees of verified streaming.**

- Given a trusted 32-byte root, any byte range can be checked as it arrives, and a lying sender is caught within one chunk group (https://github.com/oconnor663/bao/blob/master/docs/spec.md).
- It says nothing about availability or whether a peer holds a full or distinct copy.
- It gives no deduplication across offsets and no confidentiality.

**Lessons from systems with and without tokens.**

- **Tahoe-LAFS** (no token; GPL, so ideas only): 3-of-10 coding, 31-day leases renewed by the client, client-side check and repair. It works among friends, and nothing forces a server to keep shares (https://tahoe-lafs.readthedocs.io/en/latest/architecture.html, leases: https://tahoe-lafs.readthedocs.io/en/latest/garbage-collection.html).
- **Storj:** a central "satellite" audits and repairs (https://storj.io/blog/decentralized-auditing-and-repair-the-low-key-life-of-data-resurrection). The code default is `29/35/80/110` (https://raw.githubusercontent.com/storj/storj/main/satellite/metainfo/config.go); forum posts report other values (https://forum.storj.io/t/future-changes-to-reed-solomon-numbers/9921), so sources disagree.
- **Sia:** 10-of-30 (https://raw.githubusercontent.com/SiaFoundation/renterd/master/api/setting.go); repair runs only while the renter is online (https://docs.sia.tech/renting/renting-storage/managing-your-files).
- **Filecoin:** proofs matter only because collateral can be taken (https://docs.filecoin.io/basics/the-blockchain/proofs).
- **Churn:**
  - On the IPFS DHT, 87.6% of sessions last under 8 hours (Trautwein et al., SIGCOMM 2022, https://arxiv.org/abs/2208.05877).
  - Blake and Rodrigues (HotOS 2003) show repair traffic under churn exceeds home links (https://www.usenix.org/legacy/events/hotos03/tech/full_papers/blake/blake_html/).

**Design recommendation.** Two parts of this research disagreed on chunking and on where keys come from. One recommended content-defined chunks (FastCDC) with keys derived from a group secret and the plaintext hash; the other recommended fixed 1 MiB chunks, random keys and no deduplication. This is the reconciled position, which follows the second. What was decided for version 1 is in 0.3.

- **Fixed-size chunks by default** (about 1 MiB) for anything that leaves the user's own devices.
  - Chunk lengths survive encryption and fingerprint files.
  - Keyed chunkers in Borg, restic and Tarsnap were broken (Truong et al., https://eprint.iacr.org/2025/558, via search; Alexeev, Percival, Zhang, https://arxiv.org/abs/2504.02095).
- **Content-defined chunking** only as an optional mode for data that stays on one user's devices.
- **Hash:** BLAKE3 everywhere. Address the ciphertext, never the plaintext.
- **Verified ranges:** `bao-tree` outboard with 16 KiB groups.
- **Replication:** full replicas on 2–3 devices, one of them always-on. No erasure coding until about ten independent nodes exist.
- **Deletion:** signed manifests as garbage-collection roots; 31-day leases on other people's nodes. Deletion elsewhere is best-effort; the only firm guarantee is destroying the key.

## 5. Sync

| Engine | What it is | Licence, allow-list | Latest, MSRV | Guarantees and limits | Verdict |
|---|---|---|---|---|---|
| **Automerge** (`automerge`) | JSON-like document CRDT with full history; Rust core | MIT; tree passes (48 crates) | 0.13.0 (2026-12-18), MSRV 1.90; 0.7→0.13 during 2026 | Strong eventual consistency; conflicts on a key are kept and readable; history never shrinks (no true erasure); no access control in the core. `automerge::sync` is a two-party protocol that "assumes a reliable in-order stream" and needs no server (https://docs.rs/automerge/latest/automerge/sync/index.html) | **REUSE the core** |
| automerge-repo (JS) 3.0 / `samod` (Rust) | Repo and networking layer | MIT; **samod fails** (`minicbor`, BlueOak-1.0.0) | samod 0.16.0 (2026-10-23) | samod README: "very much a work in progress" (https://github.com/alexjg/samod). JS repo 3.0 moved to Subduction (https://automerge.org/blog/2026-december/); samod's interop with it is not verified | REJECT for now |
| Subduction / Keyhive | New sync protocol; group keys and capabilities | MIT OR Apache-2.0 / Apache-2.0; **`keyhive_core` fails** (`imbl`) | `subduction_core` 0.22.0; `keyhive_core` 0.15.0 | "DO NOT use this release in production"; no audit yet (https://github.com/inkandswitch/keyhive, https://github.com/inkandswitch/subduction) | ADAPT ideas; revisit after audit |
| **Yjs / `yrs`** | Most deployed CRDT; Rust port | MIT; passes (34 crates) | yrs 0.28.2 (2026-11-19) | Tombstones cannot be fully collected; map keys are last-writer-wins; history only with GC off (https://github.com/yjs/yjs) | INTEROPERATE later |
| **Loro** | Rust-first CRDT with movable tree and shallow snapshots | MIT, but **tree fails** (`imbl` MPL-2.0+, mandatory) | 1.21.2 (2026-12-19) | Semver-stable 1.x (https://loro.dev/blog/v1.0, read through a mirror; https://docs.rs/loro/latest/loro/); funder not verified | **REJECT under the allow-list** unless the owner grants an MPL exception |
| Willow (`willow25` 0.7.12) / Earthstar | Key-value store spec with real deletion and capabilities (Meadowcap) | MIT OR Apache-2.0 / Earthstar LGPL | 2026-11-26 | Meadowcap is "Final"; Confidential Sync was demoted to "Proposal" (https://willowprotocol.org/more/changes/index.html); timestamp-based | ADAPT ideas |
| p2panda | Rust toolkit on iroh: logs, gossip, sync, group encryption | MIT OR Apache-2.0; tree not walked | 0.8.3 (2026-12-08), MSRV 1.96 | "APIs not yet considered stable"; encryption unaudited (https://github.com/p2panda/p2panda) | ADAPT; worth a spike |
| iroh-docs | Key-value documents with range-based reconciliation | MIT/Apache-2.0; passes | 0.101.0 (2026-06-15) | 0.x; no release in six months (https://crates.io/api/v1/crates/iroh-docs, https://github.com/n0-computer/iroh-docs) | ADAPT |
| `negentropy` | Range-based set reconciliation | MIT; passes, zero dependencies | 0.5.3 (2026-11-02) | Finds which IDs each side lacks; transfer is separate (https://github.com/hoytech/negentropy) | REUSE |
| cr-sqlite, ElectricSQL, PowerSync, Jazz, Evolu, DXOS, Ditto | Database-centred or proprietary | mixed | | Need a server, or stale, or not permissive (sources below) | REJECT |

Sources for the last row: https://github.com/vlcn-io/cr-sqlite/releases, https://github.com/electric-sql/electric, https://github.com/powersync-ja/powersync-service, https://github.com/garden-co/jazz, https://github.com/evoluhq/evolu, https://github.com/dxos/dxos. Ditto has no recorded source. Automerge versions: https://crates.io/api/v1/crates/automerge.

**Recommendation.**

- `automerge` core behind a narrow project trait.
- Run `automerge::sync` per document over phase-1 streams.
- Use `negentropy` to decide which documents each device holds.
- Accept the costs: a 0.x API that breaks every 1–3 months, and history that only grows.

**What changes this.**

- Loro drops `imbl`, or the owner allows MPL for it. It would then be the runner-up for its stable 1.x API and history trimming.
- Keyhive passes the audit announced for 2027 (https://automerge.org/blog/2026-december/).
- p2panda reaches 1.0.

No current independent benchmark covers Automerge 3, Loro 1.2x and yrs 0.28 together. The public `crdt-benchmarks` table predates all three (https://github.com/dmonad/crdt-benchmarks).

## 6. Compute

### 6.1 Wasmtime

- **What it is.** A Rust WebAssembly runtime with the Cranelift compiler, the Winch baseline compiler and the Pulley interpreter.
- **Licence.** `Apache-2.0 WITH LLVM-exception`.
- **Versions.** 52.0.1 (2026-12-22), MSRV 1.98. LTS 48.0.12 (2026-12-17), MSRV 1.95. LTS 36.0.25, MSRV 1.86 (https://crates.io/api/v1/crates/wasmtime, https://bytecodealliance.org/articles/wasmtime-lts).
- **Cadence.** A new major on the 20th of each month. "Each release that is a multiple of 12 is considered an LTS release and is supported for 24 months" (https://docs.wasmtime.dev/stability-release.html).
- **Security record:**
  - **94 advisories in 2026, 7 rated Critical**. The totals of earlier years were 4 in 2024 and 4 in 2025, the latter all rated Low (https://github.com/bytecodealliance/wasmtime/security/advisories).
  - The jump followed an LLM-assisted audit announced 9 Apr 2026 (https://bytecodealliance.org/articles/wasmtime-security-advisories).
  - Three Criticals are Cranelift sandbox escapes in default settings on every architecture: [GHSA-897f-g5gm-fmxm](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-897f-g5gm-fmxm) (Oct), [GHSA-wpp4-fx5c-2pjv](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-wpp4-fx5c-2pjv) and [GHSA-grwg-pjfq-cww7](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-grwg-pjfq-cww7) (Dec). The last of these also affects the Pulley interpreter.
  - Two fuel-accounting bugs let guests run far past their fuel: [GHSA-pv4f-cfmc-gph7](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-pv4f-cfmc-gph7) and [GHSA-m63x-6p34-q65x](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-m63x-6p34-q65x).
  - Much of the rest is in component-model async, WASI, GC and Winch code. A core-module build avoids those, but not the Cranelift bugs.
- **Limits and interruption:**
  - Fuel: `Config::consume_fuel` and `Store::set_fuel`. Deterministic (https://docs.wasmtime.dev/api/wasmtime/struct.Store.html).
  - Epochs: `Config::epoch_interruption` and `Store::set_epoch_deadline`. Wall-clock, non-deterministic, about 10% slowdown (https://docs.wasmtime.dev/examples-interrupting-wasm.html).
  - Memory: `Store::limiter` with `StoreLimitsBuilder` (`memory_size`, `memories`, `instances`, `tables`, `table_elements`, `trap_on_grow_failure`) (https://docs.wasmtime.dev/api/wasmtime/struct.StoreLimitsBuilder.html).
  - Stack: `Config::max_wasm_stack`.
- **Determinism** (https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html):
  - No non-deterministic host functions.
  - `cranelift_nan_canonicalization(true)`.
  - Disable relaxed SIMD and threads.
  - Use fuel, not epochs.
  - Set `memory_init_cow(false)` if fuel must match across platforms.
- **What stays non-deterministic:**
  - Stack-overflow depth: 32,718 on x86-64 against 32,721 on ARM in one measurement (https://arxiv.org/html/2504.16552v2).
  - `memory.grow` under host memory pressure.
  - Fuel counts across Wasmtime versions (an inference from the two fuel advisories).
- **WASI and components.** WASI 0.2 dates from Jan 2024. WASI 0.3.0 was ratified 2026-06-11 (https://bytecodealliance.org/articles/WASI-0.3). The component model is Tier 1 but is where most 2026 advisories landed.
- **Verdict: REUSE.** Pin the 48.0.x LTS with `default-features = false, features = ["runtime","cranelift","std"]` (82 crates, no MPL). Whether that exact feature set builds was not tested.

### 6.2 Alternatives

| Item | Licence | Latest | Note | Verdict |
|---|---|---|---|---|
| Wasmer (https://crates.io/api/v1/crates/wasmer) | MIT | 7.6.0 (2026-12-04), MSRV 1.99 | No LTS policy; company status unclear; NEAR moved off its Wasmer fork to Wasmtime (https://blog.nearone.org/research/2026/07/01/replacing-nears-contract-vm-with-wasmtime.html) | REJECT |
| WasmEdge | Apache-2.0 | 0.19.0 (2026-12-18) | C++ via FFI (https://github.com/WasmEdge/WasmEdge/releases) | REJECT |
| `wasmi` | MIT OR Apache-2.0; passes | 2.0.6 (2026-12-11), MSRV 1.86 | Interpreter, audited twice (https://raw.githubusercontent.com/wasmi-labs/wasmi/main/README.md); useful as an independent second engine in CI | INTEROPERATE later |
| BOINC | LGPL-3.0-or-later | server 1.6.3; client 8.2.x | Quorum replication, adaptive replication, homogeneous redundancy; a central server per project (https://github.com/BOINC/boinc/wiki) | ADAPT ideas |
| Golem (Yagna) | GPL-3.0 | v0.18.2 (2026-11-30) | Token; README lists "No verification" (address not recorded); a security review of September 2026 confirmed 36 issues, one critical (https://blog.golem.network/ethereum-economic-zone-eez-ecosystem-project-arkiv/ covers the change of direction) | REJECT |
| Bacalhau | Apache-2.0 | v1.9.9 (2026-12-13) | Dropped libp2p for NATS (v1.4.0) and removed verifiers (v1.1.0) | REJECT |
| iExec, Akash, Render, io.net | mixed | | Token marketplaces (for example https://akash.network/roadmap/aep-86/, https://documentation.rendertoken.com/rendertoken-manual/j-reputation-score) | REJECT |
| Petals | MIT | last commit 2024-08-25 | Stale; "A faulty or malicious server could give you incorrect outputs" (https://github.com/bigscience-workshop/petals and its wiki) | ADAPT ideas |
| exo | Apache-2.0 | v1.0.71 (2026-04-23) | Mac-centred; CPU only on Linux; no authentication described (https://raw.githubusercontent.com/exo-explore/exo/main/README.md) | ADAPT ideas |
| llama.cpp RPC | MIT | active | "Never run the RPC server on an open network or in a sensitive environment!" (https://raw.githubusercontent.com/ggml-org/llama.cpp/master/tools/rpc/README.md) | INTEROPERATE later, trusted LAN only |

### 6.3 What verification can and cannot give

- **Replication.** If m randomly chosen replicas agree, a wrong result is accepted with probability at most g^m, where g is the colluding fraction (Belenkiy et al. 2008, https://cs.brown.edu/research/pubs/techreports/reports/08/cs08-05.pdf). It does not cover collusion, Sybil identities, or the same runtime bug on every replica.
- **Commit–reveal.** Stops one worker copying another's answer (https://arxiv.org/abs/1708.01171).
- **Spot-checks with blacklisting** (Sarmenta, https://groups.csail.mit.edu/cag/bayanihan/papers/ccgrid01/ccgrid01.pdf):
  - At 20% faulty workers, majority voting needs each task done six or more times for a 1% error rate.
  - Credibility-based voting gets "almost 10^5 times better" error for the same slowdown.
  - Without blacklisting (free new identities) the bound stops improving.
- **Refereed delegation.** Needs only one honest party, but also a referee and a deterministic step interpreter (https://arxiv.org/html/2502.19405). No permissive chain-independent Rust library exists for Wasm.
- **Zero-knowledge VMs.** "under 100,000 times more work than simply running the computer program" (https://a16zfrontier.com/posts/article/jolt-6x-speedup/); they prove RISC-V, not Wasm. INTEROPERATE later at most.
- **Trusted hardware.** Broken by cheap physical attacks: Battering RAM (https://batteringram.eu/), WireTap (https://wiretap.fail/), TEE.fail (https://tee.fail/), DDRop (https://ddropattack.eu/). Consumer chips mostly lack it (https://community.intel.com/t5/Intel-Software-Guard-Extensions/Is-Intel-SGX-supported-in-13th-gen-Intel-processors/m-p/1710744). REJECT.

**Phase-4 sketch.**

- Core module, no WASI. At most three host functions: read input, write output, rate-limited log.
- Run and compile in a short-lived child process under namespaces + seccomp/Landlock + rlimits.
- Fuel budget plus an epoch backstop. A backstop hit is "abandoned", never a result.
- Result identity = (module hash, input hash, engine id, outcome). Compare only between identical engine ids.
- Two replicas chosen by the requester, commit–reveal, a third on mismatch, about 10% known-answer tasks, and local per-peer credibility.
- CI: run each fixture under Cranelift, Pulley and wasmi and compare.

## 7. Naming and identity

| Item | What it is | State | Weakness | Verdict |
|---|---|---|---|---|
| did:key | The public key in a text encoding | "v0.9" draft; "cannot be updated or deactivated" (https://w3c-ccg.github.io/did-key-spec/) | No rotation | ADAPT: use as an export encoding, a few lines, no library |
| did:peer | Pairwise DIDs | Draft (https://identity.foundation/peer-did-method-spec/) | Only useful with DIDComm | INTEROPERATE later |
| DID Rust crates (`ssi` 0.16.0, `did-key` 0.2.1, `did-peer`, `affinidi-did-common`) | | Heavy, stale or single-vendor (https://github.com/spruceid/ssi, https://crates.io/api/v1/crates/did-key, https://crates.io/api/v1/crates/did-peer, https://crates.io/api/v1/crates/affinidi-did-common) | | REJECT |
| Pkarr (`pkarr` 9.0.0, `mainline` 8.0.1) | Signed DNS packets under an Ed25519 key on the BitTorrent DHT, with HTTP relays | MIT; passes; four major versions in 2026 (https://crates.io/api/v1/crates/pkarr) | 1000-byte limit (https://github.com/pubky/pkarr/blob/main/design/relays.md); records "MAY expire in 2 hours" (BEP 44, https://www.bittorrent.org/beps/bep_0044.html); DHT has no Sybil defence (https://www.cl.cam.ac.uk/~lw525/publications/security.pdf); cannot use the public DHT in CI | REUSE as optional lookup, never the only path |
| GNS (RFC 9498) | GNUnet's key-based name system with blinded lookups | Informational RFC, Nov 2023 (https://www.rfc-editor.org/rfc/rfc9498.html) | Needs the GNUnet stack; no maintained Rust library found | ADAPT ideas |
| IPNS | Signed pointer on the libp2p DHT | Spec current (https://specs.ipfs.tech/ipns/ipns-record/) | Records expire in 48 h; needs the IPFS DHT | REJECT |
| Nostr keys (`nostr` 0.45.11) | secp256k1 keys signing relayed events | MIT (https://crates.io/api/v1/crates/nostr) | Different curve; no rotation or revocation; no device model | INTEROPERATE later |
| UCAN | Signed delegation chains | Spec "1.0.0" without release tag; the Rust 1.0 implementation is unpublished (crates.io has 0.4.0 from 2023) (https://github.com/ucan-wg/spec) | One core maintainer | INTEROPERATE later |
| Biscuit (`biscuit-auth`) | Public-key token with offline attenuation and Datalog rules | Apache-2.0; passes (86 crates); 7.1.0 (2026-12-22); large API break at 7.0.0 on 2026-12-10 (https://crates.io/api/v1/crates/biscuit-auth) | Revocation needs a distributed list; no audit mentioned | REUSE when delegation is needed |
| Macaroons | HMAC caveat chains | `macaroon` 0.3.0 (2022, https://crates.io/api/v1/crates/macaroon) | "If you can verify a Macaroon, you can generate one" (https://fly.io/blog/macaroons-escalated-quickly/) | REJECT |

**Key recovery without a central authority: real weaknesses.**

| Approach | Rust support | Weakness |
|---|---|---|
| Second enrolled device | Build in-house (Keybase pattern, https://book.keybase.io/docs/server) | Fails if all devices are lost at once; a stolen unlocked device can enrol an attacker unless enrolment needs a delay or second factor |
| Paper key (24 words) | `bip39` 3.0.0 (CC0-1.0, https://crates.io/api/v1/crates/bip39) | Lost, photographed or phished; whoever finds it owns the identity unless it is a revocable member of the device log |
| Shamir split | `blahaj` 0.7.0 (MIT), `vsss-rs` 6.0.1; **avoid `sharks`** (RUSTSEC-2024-0398, https://rustsec.org/advisories/RUSTSEC-2024-0398.html) | Secret is reassembled in one place; shares rot; holders can collude; plain Shamir cannot detect a bad share. Treat every crate here as unaudited |
| Social recovery | No usable permissive library (Dark Crystal is LGPL-3.0, https://darkcrystal.pw/) | Social engineering of contacts; Facebook's 3-of-5 Trusted Contacts was reportedly withdrawn (not verified) |
| FROST threshold signing | `frost-ed25519` 3.0.0 (NCC audited v0.6.0 only, https://frost.zfnd.org/) | Not robust (one bad signer blocks); protects signing, not recovery |

**Recommendation.**

- A per-machine Ed25519 key that never leaves the machine; this is the iroh `SecretKey`.
- A user is a signed, replicated device log: genesis entry, "add device" entries signed by an existing device plus the new device's counter-signature, and revocations.
- Local petnames from day one.
- Recovery order: a remaining device; then a revocable paper key that is a log member, not the root; then an optional Shamir split.
- State plainly that losing everything is unrecoverable.

## 8. Synthesis 2: prior art for the whole idea

| Project | What it did | Outcome and why |
|---|---|---|
| HarmonyOS / OpenHarmony | OS services for device bus (DSoftBus), cross-device data sync and remote scheduling | **Shipping at scale** (103M+ devices on recent versions, Huawei figure, https://www.mobileworldlive.com/huawei-honours-over-70000-internal-and-partner-employees-as-harmonyos-crosses-100-million-device-milestone/). One vendor owns both ends; proximity-oriented; trust rooted in a vendor account or local pairing. Authentication-bypass CVEs in the bus (e.g. CVE-2022-42463, https://nvd.nist.gov/vuln/detail/cve-2022-42463). Closest shipping prior art (https://gitee.com/openharmony/docs/blob/master/en/readme/dsoftbus.md) |
| Fuchsia Ledger + Overnet | Per-user synced store and mesh overlay in the OS | Ledger deleted (what it was: https://9to5google.com/2018/02/02/fuchsia-friday-the-ledger/); Overnet reduced to developer transport (https://fuchsia.googlesource.com/fuchsia/+/main/src/connectivity/overnet/README.md). No shipping product needed it. No public post-mortem found |
| Plan 9 / Inferno | Everything is a file over 9P; `cpu` runs work remotely | "fell short of being a compelling enough improvement on Unix" (http://www.catb.org/~esr/writings/taoup/html/plan9.html). Ideas spread (9P in WSL, https://wsl.dev/technical-documentation/plan9/, and in QEMU) |
| Apple Continuity / Microsoft | AirDrop, Handoff, iCloud Keychain; Delivery Optimization, Timeline, Project Rome | Apple: adopted, zero setup, account-centred. Microsoft: invisible P2P updates succeeded (https://learn.microsoft.com/windows/deployment/do/waas-delivery-optimization-reference); cross-device APIs needing third-party apps failed twice (https://www.windowscentral.com/windows-10s-timeline-feature-was-doomed-fail-start) |
| Urbit | Clean-slate personal server OS with paid address space | Leadership and funding crises in 2024–2025; few apps (https://urbit.org/blog/2025-a-new-epoch-for-the-forever-computer) |
| Holochain | Agent-centric DHT apps, token-funded | Still pre-1.0 after eight years; 0.6.1 adopted an iroh transport (https://blog.holochain.org/dev-pulse-154-holochain-0-6-1-is-here-and-its-smooth-like-butter/) |
| Safe Network / Autonomi | Token-paid permanent storage on home nodes | Launched Feb 2025 (https://journalofcyberpolicy.com/?p=290849); emissions paused Jan 2026; full network replacement Apr 2026 (https://forum.autonomi.community/t/weekly-developer-update-february-19th-2026/42796). Rewards drew node farms before users |
| Internet Computer | Replicated Wasm on approved data-centre nodes | Works with permissioned membership; a consortium cloud, not home devices (secondary report, https://hokanews.com/2026/12/internet-computer-surpasses-1000-subnet.html) |
| Sandstorm | Sandboxed self-hosted apps with capabilities | "Sandstorm the business has now run out of money"; apps needed repackaging (https://sandstorm.io/news/2017-02-06-sandstorm-returning-to-community-roots) |
| Umbrel / StartOS / YunoHost / FreedomBox / Nextcloud | Home-server systems | No P2P layer of their own; servers plus Tor or Tailscale. Umbrel is PolyForm Noncommercial (https://github.com/getumbrel/umbrel). Others: https://github.com/Start9Labs/start-os, https://github.com/YunoHost/yunohost, https://tracker.debian.org/pkg/freedombox |
| Tailscale | WireGuard mesh | The most successful "new internet" pitch (https://tailscale.com/blog/new-internet) is a company with a central control plane |
| Syncthing | File sync between paired devices | Best tokenless adoption evidence: one job, manual pairing. The official Android app was archived 2024-12-03 over app-store friction (https://github.com/syncthing/syncthing-android) |
| KDE Connect | Phone–desktop pairing | The nearest integrated layer on Linux desktops; deliberately LAN/Bluetooth only (https://apps.kde.org/en/kdeconnect) |
| GNOME (Reflection, p2panda) | Local-first editor; planning for "a system-level sync service" (GUADEC 2026 BoF, https://events.gnome.org/event/306/contributions/1596/) | App plus planning; nothing shipped as a platform service. Natural collaborator or competitor |
| Flatpak / Endless P2P updates | LAN and USB peer installs | Removed in Flatpak 1.7.1/1.8 (2020) for lack of users (https://github.com/flatpak/flatpak/releases/tag/1.7.1) |
| Beaker, ZeroNet, Scuttlebutt | Decentralised web and social | Archived (https://github.com/beakerbrowser/beaker/blob/master/archive-notice.md), dead (https://en.wikipedia.org/wiki/ZeroNet), or team moved on (https://opencollective.com/manyverse) |
| exo / Petals | Pooled AI inference | exo useful among one owner's Macs; Petals stale and unverified (https://github.com/exo-explore/exo, https://github.com/bigscience-workshop/petals) |
| "Pied Piper"-style projects | Decentralised internet | The TV plot was advised by MaidSafe (https://spectrum.ieee.org/hbos-silicon-valley-joins-the-push-for-a-decentralized-web); see Autonomi |

**Why things were or were not adopted.**

- Requiring a new world kills app supply (Urbit, Plan 9, Holochain, ICP, Sandstorm).
- Tokens bring speculators and reward farms before users (Autonomi, Holo, Urbit).
- Money runs out before a market appears (Sandstorm, Beaker, Wuala, Symform).
- Unused integrated features get deleted (Flatpak P2P, Fuchsia Ledger, Windows Timeline).
- What gets adopted is narrow, needs almost no setup, and connects only devices the user already trusts.

**What has not been done: nothing is new except integration.**

- **No new technique.** Identity, encrypted transport, hole punching, content addressing, CRDT sync and replicated deterministic Wasm all exist.
- **OS-level integration has shipped** under a vendor account (Huawei, Apple).
- **Not shipped in a general-purpose Linux desktop, as far as this research found:**
  1. A default "my devices" trust group with a platform API that works over the internet without a vendor account.
  2. A system-level local-first sync service that apps call.
  3. Sandboxed, verified Wasm task offload as an OS service. No evidence was found of user demand for unpaid general compute sharing.
- **A credible claim**, once it works on real machines, is "an open, tokenless, account-free layer for a person's own machines, integrated in a Linux desktop".
- **Not credible:** any claim to be the first peer-to-peer operating system, or "new internet".
- Predecessors failed at integration for product and funding reasons, not technical ones.

## 9. Synthesis 3: hard problems

| Problem | Label | State of the art | Position for this project |
|---|---|---|---|
| a. Sybil and eclipse attacks on open DHTs | **OPEN** for open membership; **SOLVED in practice** by closed membership | Arbitrary IPFS nodes eclipsed "with moderate effort" (CVE-2020-10937; Prünster et al., USENIX Security 2022, https://www.usenix.org/conference/usenixsecurity22/presentation/prunster). A chosen content ID censored for about $4 (Sridhar et al., NDSS 2024, https://arxiv.org/abs/2307.12212). About 300,000 Sybils seen on the BitTorrent DHT (https://www.cl.cam.ac.uk/~lw525/publications/security.pdf) | Never depend on an open DHT for anything security-critical. Closed peer set with signed records; any public DHT is a hint service whose answers are verified |
| b. NAT traversal failure | **MITIGATED** | 70% ± 7.1% (libp2p, IMC '26, https://arxiv.org/abs/2604.12484); >90% (Tailscale, vendor, https://tailscale.com/blog/nat-traversal-improvements-pt-1); about 82% of NATs allow UDP punching (Ford et al. 2005, https://arxiv.org/abs/cs/0603074); carrier-grade NAT in over 90% of cellular networks (Richter et al. 2016, https://arxiv.org/abs/1605.05606). IPv6 firewalls still need coordination | A relay is always required. Budget 10–30% relayed, more on mobile. Let the user's own devices relay |
| c. Metadata privacy | **OPEN** | Direct P2P shows IP addresses to peers; relays see who talks to whom and how much. Mixnets add 500–800 ms (Nym, https://arxiv.org/abs/2406.06760). iroh has no plan to hide endpoint ids | Promise content confidentiality only. Keep paired-device discovery off public DHTs. Tor transport as opt-in |
| d. Storage availability without incentives | **OPEN** for strangers; **MITIGATED** for own devices and small trusted groups | 87.6% of IPFS sessions under 8 hours (https://arxiv.org/abs/2208.05877). Wuala, Symform and CrashPlan friend-backup were all withdrawn (Part 2 F). Tahoe works among friends | Own devices plus a few named peers, one always-on node, visible health indicator |
| e. Verifying remote computation | **MITIGATED** under honest majority; **OPEN** against collusion | Replication + commit–reveal + spot-checks (section 6.3). zk about 100,000× cost. TEEs broken by interposers costing under $1,000 (https://tee.fail/) | Own devices need none. Elsewhere describe it as "detects faults and lone cheaters", not proof |
| f. Key loss and recovery | **OPEN** (a trade-off, not a bug) | Signal backups: a lost 64-character key is final (https://signal.org/blog/introducing-secure-backups/). WhatsApp uses vendor HSMs (https://engineering.fb.com/2021/09/10/security/whatsapp-e2ee-backups/). Apple withdrew Advanced Data Protection for new UK users in 2025 (https://support.apple.com/122234) | Second device by default, revocable paper key, optional Shamir. Say that total loss is final |
| g. Abuse and illegal content | **MITIGATED** only by not offering public anonymous storage | IPFS denylist is optional; of 368,762 flagged files, about 88% were copyright (USENIX Security 2024, https://usenix.org/system/files/usenixsecurity24_slides-sokoto.pdf). Freenet users were investigated via statistical methods whose validity is disputed (https://people.cs.umass.edu/~liberato/home/publication/statistical-detection-of-downloaders-in-freenet/) | No public gateway or anonymous storage by default. Store only your own and paired peers' data. Per-peer block and delete |
| h. Legal exposure | **OPEN** | See below; not legal advice | Put the eight questions in the appendix (part 8) to a lawyer |

Legal notes. **Not legal advice.** They come from the sources named; several statute texts are cited from memory:

- **US.** §230 and DMCA §512 protections are knowledge-based. Open-source encryption needs no export notification since 2021 unless it is "non-standard" (https://www.bis.gov/learn-support/encryption-controls/encryption-items-not-subject-to-ear).
- **EU Digital Services Act.** Conduit and hosting exemptions, lost if you gain knowledge and do not act.
- **EU Cyber Resilience Act.**
  - Manufacturer vulnerability reporting applies from 11 Sep 2026; full application 11 Dec 2027.
  - Non-monetised open source is out of scope (https://cms.law/en/hun/legal-updates/eu-commission-clarifies-how-cyber-resilience-act-applies-to-software-open-source-and-cloud).
  - Sources disagree on whether open-source stewards report from Sep 2026 or Dec 2027 (https://www.anwalt.de/rechtstipps/cyber-resilience-act-reporting-for-open-source-software-stewards-11-september-2026-or-11-december-2027-282162.html).
- **UK Online Safety Act.** The "provider" is whoever controls who can use a user-to-user service (s.226, https://www.legislation.gov.uk/ukpga/2023/50/section/226). A project-run public relay or directory looks more exposed than software alone.
- **Relaying strangers' traffic draws police attention even where legal.** An Austrian Tor exit operator was convicted in 2014 (https://www.pcworld.com/article/440223/tor-exit-node-operator-convicted-of-abetting-spread-of-child-porn.html); the German association Artikel 5 e.V. was raided on 16 Aug 2024. No conviction was found in the latter (https://lists.torproject.org/pipermail/tor-relays/2024-September/021847.html).
- **Developer liability cases** (Tornado Cash, Samourai) turned on handling money and running a service (https://www.irs.gov/node/153676, https://www.theblock.co/news/regulation/2026-08-26-tornado-cash-roman-storm-retrial-april-2027-412761). A tokenless project is far from that pattern.

---

# PART 2

## A. Independent websites without a hosting provider

**Prior art in one table**

| System | Site identity and updates | How an ordinary browser reaches it | Status | Verdict |
|---|---|---|---|---|
| IPFS + IPNS + DNSLink | Hash; IPNS signed pointer with sequence number, expires in 48 h (https://docs.ipfs.tech/concepts/ipns/) | Local or public gateway; `{cid}.ipfs.host` gives one origin per site (https://specs.ipfs.tech/http-gateways/subdomain-gateway/) | Shipyard ended maintenance 30 Sep 2026; ipfs.io now redirects browsers and rate-limits (https://blog.ipfs.tech/2026-08-beyond-sponsored-gateways/). Cloudflare's gateway closed 14 Aug 2024 (https://blog.cloudflare.com/cloudflares-public-ipfs-gateways-and-supporting-interplanetary-shipyard/); Brave removed its node 22 Aug 2024 (https://blog.ipfs.tech/2024-brave-migration-guide/); Fleek hosting ended 31 Jan 2026 (https://docs.ipfs.tech/case-studies/fleek/) | ADAPT ideas (subdomain gateway, `_redirects`, denylists) |
| Hypercore / Beaker | Key of an append-only log | Beaker browser only | Beaker archived 27 Dec 2022: "actual usage stalled"; "you struggle with discovery and delivery" (https://github.com/beakerbrowser/beaker/blob/master/archive-notice.md) | ADAPT lessons |
| ZeroNet | Bitcoin-style key; signed `content.json` | `127.0.0.1:43110/{address}`, one origin for all sites | Dead since 2019; every visitor re-serves what they visit (https://raw.githubusercontent.com/HelloZeroNet/ZeroNet/py3/README.md) | REJECT |
| Hyphanet | Signed keys with integer editions | Local proxy; no JavaScript (https://www.hyphanet.org/pages/help.html) | Alive, small; GPL | ADAPT ideas |
| Tor onion services | 56-character key address (https://spec.torproject.org/rend-spec/encoding-onion-addresses.html) | Tor Browser only; `Onion-Location` header (https://community.torproject.org/onion-services/advanced/onion-location/) | Healthy | INTEROPERATE later |
| Peergos | Username via one PKI; capability links | `http://<user>.peergos.localhost:9000` | Active; AGPL-3.0 (https://github.com/Peergos/Peergos, https://peergos.org/posts/p2p-web-hosting) | ADAPT ideas (closest to the proposed gateway) |
| Nostr nsite (NIP-5A) | Key; replaceable manifest of path → sha256 | Gateway on `<npub>.host` | Draft (https://raw.githubusercontent.com/nostr-protocol/nips/master/5A.md) | ADAPT ideas |
| Pkarr / Pubky | Ed25519 key; signed DNS packet on the BitTorrent DHT | HTTP relays; data on a homeserver | Active (https://raw.githubusercontent.com/pubky/pkarr/main/README.md) | REUSE pkarr as optional pointer |
| ENS + eth.limo | Chain name → content hash | One team's proxy (https://eth.limo/) | Needs a chain | REJECT |

Common reasons adoption stayed small:

- Ordinary browsers need a gateway.
- Free gateways attract abuse and close.
- Availability depends on an unpaid peer staying online.
- Mutable pointers expire in hours to days.
- Names are unreadable keys or borrowed from DNS or a chain.
- Static sites do not hold users.

No existing static-site-over-iroh project was found, only an `iroh-gateway` example (https://github.com/n0-computer/iroh-examples).

**Simplest sound design**

- **Head** (small, signed with Ed25519 and a domain-separation prefix; under about 500 bytes so it fits a pkarr record):
  - format version, site key, `(epoch, seq)`;
  - advisory timestamp, `expires`;
  - hash of the previous head;
  - `index_hash`, `index_size`, `total_size`, `file_count`;
  - optional delegation to a signing key, so the root key can stay offline.
- **Index** (one BLAKE3-addressed blob): sorted `path → {hash, size, content-type}` plus settings. About 1 MB for 10,000 files.
- **Attack handling**, following The Update Framework's list (https://theupdateframework.github.io/specification/latest/):
  - Rollback: persist the highest `(epoch, seq)` and reject lower.
  - Freeze: `expires` plus asking several replicas; soft-fail with a visible "stale since" notice.
  - Mix-and-match: impossible, because one hash covers the whole index.
  - Endless data: sizes are in the signed head.
  - Stolen signing key: a new delegation bumps `epoch`.
  - Root-key loss is fatal without a registry.
- **URL shape: `http://<52-char-base32-key>.localhost:<port>/`**, with no shared middle label.
  - Under the Public Suffix List default rule, every `<key>.site.localhost` shares the registrable domain `site.localhost` and could set cookies on its siblings.
  - `<key>.localhost` makes each site its own registrable domain.
  - This is an inference from the specs (https://github.com/publicsuffix/list/wiki/Format, https://www.rfc-editor.org/rfc/rfc6265.html §8.6), not a browser test. Add a headless Chromium and Firefox test for sibling cookies.
- **Gateway rules:**
  - Bind to loopback only.
  - Accept only `Host` matching `^[a-z2-7]{52}\.localhost(:port)?$`. This blocks DNS rebinding; it was the fix for Transmission's CVE-2018-5702 (https://www.openwall.com/lists/oss-security/2018/01/15/1).
  - Control API on a separate port or Unix socket with a bearer token; never cookies, which are not isolated by port.
  - `X-Content-Type-Options: nosniff` with Content-Type from the signed index.
  - A default `'self'` Content-Security-Policy.
  - No `Access-Control-Allow-Origin: *`.
  - Range requests served from verified streaming.
  - A `_redirects`-style fallback for single-page apps (https://specs.ipfs.tech/http-gateways/web-redirects-file/).

**Web-platform facts**

| Topic | Finding |
|---|---|
| `*.localhost` | A secure context in Chrome and Firefox (https://w3c.github.io/webappsec-secure-contexts/); Safari is unverified (https://bugs.webkit.org/show_bug.cgi?id=160504) |
| Local Network Access | Chrome 142 prompts when a public page requests loopback (https://developer.chrome.com/blog/local-network-access) |
| `registerProtocolHandler` | Only allows a fixed list or `web+…` names; an operating system can register a desktop URL-scheme handler instead (https://html.spec.whatwg.org/multipage/system-state.html) |
| Signed Exchanges | Fading; Google stopped issuing certificates around 30 Sep 2026 (https://developers.google.com/public-key-infrastructure/updates/july2026-sxg-deprecation) |
| Isolated Web Apps | Enterprise-only (https://groups.google.com/a/chromium.org/g/blink-dev/c/iMfYonTs414) |
| HTTPS off localhost | None without a third party (Plex-style DNS + CA, https://words.filippo.io/how-plex-is-doing-https-for-all-its-users/; Tailscale certificates, https://tailscale.com/kb/1153/enabling-https; a local CA). Loopback only in v1; a phone on the LAN is unsupported |

**Scope decisions**

- **Dynamic behaviour.** Static only in v1. Later, in order of cost: client-side Wasm, CRDT data through a narrow per-origin API, per-site Wasm handlers (defer).
- **Names.** Local petnames. Optional DNS TXT link shown as "claimed by example.org". Optional `Onion-Location`-style header. Optional pkarr record.
- **Hosting.** Explicit and per site; visiting may cache but must not re-serve. Replicas serve over the peer protocol only, so no node becomes a public web host by accident.

## B. Client-side encryption for distributed storage in Rust

**Building blocks**

| Crate | Version (date) | Licence, allow-list | Audit / status | Verdict |
|---|---|---|---|---|
| `chacha20poly1305` | 0.11.0 (2026-06-28) | Apache-2.0 OR MIT; passes | One NCC Group audit, version not stated (https://github.com/RustCrypto/AEADs/blob/master/chacha20poly1305/README.md) | REUSE (XChaCha20-Poly1305) |
| `aead-stream` | 0.6.0 (2026-06-28) | passes | STREAM moved here from `aead`; no audit statement (https://docs.rs/aead-stream/0.6.0/aead_stream/) | Only if counter nonces are chosen |
| `hpke` (rozbb) | 0.15.3 (2026-12-13) | MIT/Apache-2.0; passes | RFC 9180; "nobody has performed a paid audit"; includes X-Wing and ML-KEM (https://github.com/rozbb/rust-hpke) | REUSE |
| `hpke-rs` | 0.8.3 | **MPL-2.0** | Three advisories in Feb 2026 incl. nonce reuse (https://osv.dev/vulnerability/RUSTSEC-2026-0071) | REJECT |
| `x25519-dalek` 3.0.0, `ed25519-dalek` 3.0.0, `curve25519-dalek` ≥ 5.1.0 | 2026 | BSD-3-Clause; pass | RUSTSEC-2026-0620: wrong results on the AVX-512 backend before 5.1.0 (https://osv.dev/vulnerability/RUSTSEC-2026-0620) | REUSE; lock ≥ 5.1.0 |
| `age` | 0.13.0 (2026-12-01) | MIT OR Apache-2.0; 99 crates pass | Pre-1.0; no audit statement (https://github.com/str4d/rage/blob/main/age/CHANGELOG.md) | INTEROPERATE later (export format) |
| `crypto_box` | 0.9.1 (2023) | passes | Cure53 audit of 0.7.1; old generation (https://github.com/RustCrypto/nacl-compat/tree/master/crypto_box) | REJECT |
| `openmls` + providers | 0.10.0 (2026-12-22) | Core MIT, but **both provider crates need `hpke-rs` (MPL-2.0)** | SRLabs audit, one High finding (https://blog.openmls.tech/posts/2026-05-27-independent-audit/) | REJECT (licence) |
| `mls-rs` (AWS) | 0.58.2 (2026-12-19) | Apache-2.0 OR MIT; passes | "has not yet received a full security audit" (https://github.com/awslabs/mls-rs) | INTEROPERATE later |
| `hkdf` 0.13.0, `bip39` 3.0.0, `blahaj` 0.7.0 | 2026 | pass | Shamir crates unaudited | REUSE |
| `umbral-pre`, `recrypt` (proxy re-encryption) | | GPL-3.0 / AGPL-3.0 | | REJECT |
| `sequoia-openpgp` | 2.6.0 | LGPL-2.0-or-later | | REJECT |

**Facts that shape the design**

- **ring cannot do static X25519.** Its only private key type is `EphemeralPrivateKey`, usable "for at most one key agreement" (https://docs.rs/ring/latest/ring/agreement/index.html). Use `x25519-dalek` for recipient keys.
- **Do not convert Ed25519 keys to X25519.** `ed25519-dalek`: "We do NOT recommend this usage"; "use a separate key for encryption" (https://docs.rs/ed25519-dalek/3.0.0/ed25519_dalek/struct.VerifyingKey.html). Derive two keys from one seed instead.
- **HPKE Base mode does not authenticate the sender** and has no forward secrecy against recipient-key compromise (RFC 9180 §9, https://www.rfc-editor.org/rfc/rfc9180). Sign wrapped keys.
- **MLS is overkill for file sharing.**
  - It needs agreement on one commit per epoch.
  - A "persistently offline" client keeps old keys (RFC 9750 §5.2, https://www.rfc-editor.org/rfc/rfc9750).
  - Its forward secrecy is lost anyway, because stored files must stay decryptable.
- **Convergent encryption leaks.** Confirmation-of-a-file and learn-the-remaining-information attacks; Tahoe's defence is a per-client secret (https://tahoe-lafs.readthedocs.io/en/latest/convergence-secret.html). Do not deduplicate across users.
- **Revocation.**
  - A removed reader keeps everything already fetched and every key already seen.
  - Rotation protects only new writes. Tresorit documents this "lazy" approach (https://support.tresorit.com/hc/en-us/articles/216114387, via search).
  - Eager re-encryption helps only if nodes really delete old ciphertext, which cannot be verified.
- **What a storage node still sees:** sizes, counts, timing, which keys and addresses ask for what, and which blobs arrive together.
- **Cheap mitigations:** fixed chunk size, Padmé padding (at most 12% overhead, https://arxiv.org/abs/1806.03160), batching uploads. Skip cover traffic and ORAM.

**Recommended design** (labels use a placeholder prefix)

1. Random 32-byte key per file. HKDF-SHA256 subkeys for chunks and manifest, plus a key commitment stored in the manifest.
2. Fixed 1 MiB chunks. XChaCha20-Poly1305 with a random 24-byte nonce per chunk. Associated data = label, file ID, chunk index, final-chunk flag. Unchanged chunks keep their ciphertext across versions.
3. Address each ciphertext chunk by BLAKE3. Plaintext hashes never leave the client.
4. Encrypted manifest listing chunk hashes. Folder entries hold the child's manifest hash and key, encrypted under a folder key.
5. Wrap keys to members with HPKE (X25519, HKDF-SHA256, ChaCha20-Poly1305) and sign the wrap. Record the KEM ID so a post-quantum hybrid can be switched on later.
6. Groups: a random key per epoch wrapped to each member. On removal, start a new epoch (lazy), with an explicit "re-encrypt now" action.
7. From one seed derive separate signing, KEM and vault-root keys with distinct HKDF labels. Device keys are generated on the device, not derived.
8. Recovery: seed as 24 words; optional split with `blahaj`, plus a keyed tag per share to detect corruption.

## C. Knowing replicas really exist, without a blockchain

| System | Mechanism | Central party or chain needed |
|---|---|---|
| Tahoe-LAFS | Checker asks which shares exist; verifier "downloads and cryptographically verifies every bit of every share"; repairer works without the decryption key (https://tahoe-lafs.readthedocs.io/en/latest/architecture.html) | None |
| Storj | Satellite picks a random stripe, fetches it from all holders and identifies bad shares; "containment mode" for nodes that answer but withhold (https://static.storj.io/storjv3.pdf) | The satellite |
| Sia | Merkle proof for one 64-byte leaf chosen from a block ID; missed proof burns collateral (https://sia.tech/learn/file-contracts) | The chain |
| Filecoin | Proof of replication + recurring proofs, as SNARKs on chain (https://spec.filecoin.io/algorithms/pos/porep/) | The chain |

- **Academic schemes** (Juels–Kaliski proofs of retrievability; Ateniese et al. provable data possession; Shacham–Waters, https://doi.org/10.1007/978-3-540-89255-7_7): not needed when the data is immutable ciphertext with a Merkle root. They save bandwidth at the cost of pairing cryptography and unaudited code.
- **Precomputed challenge lists** run out. Storj: without regeneration "a storage node can begin to pass most audits without storing all of the requested data" (Storj white paper, https://static.storj.io/storjv3.pdf; the exact section was not recorded).
- **Simplest sound audit:**
  1. The auditor picks random byte ranges of a blob, with a nonce and a deadline.
  2. The node returns the bao slice plus a signature.
  3. The auditor verifies against the root.
  - The auditor needs only the root hash and length, not the data or keys.
  - Cost: about 2.3 KiB on the wire for one 1 KiB chunk of a 1 GiB blob, with 1 KiB leaves. With the 16 KiB groups recommended in section 4 it is about 17 KiB; with the 256 KiB chunks chosen for version 1, at least 256 KiB (0.3). All three are our arithmetic.
- **Detection power.** If a node lost fraction f, c challenges catch it with probability 1 − (1 − f)^c: about 460 challenges for 99% at f = 1% (our arithmetic). Audits catch wholesale loss, not single-chunk rot, so add an occasional full read.
- **What an audit cannot show:**
  - that two nodes are not colluding;
  - that three identities are not one disk;
  - that the data will be there tomorrow;
  - that the node will serve anyone but the auditor.
  - A node can relay the challenge to another holder; deadlines only raise the cost.
  - Fisch: such proofs "fundamentally cannot guarantee that the data is stored redundantly" (https://eprint.iacr.org/2018/678, via search).
- **Failure-domain definitions used elsewhere:**
  - Storj: one node per /24 (IPv4) or /64 (IPv6) (https://forum.storj.io/t/current-state-of-subnet-rule/27482).
  - Tor: no two relays from one family or one /16 (https://spec.torproject.org/path-spec/path-selection-constraints.html).
  - Ceph: host, rack, room, datacenter (https://docs.ceph.com/en/latest/rados/operations/crush-map/).
  - AWS: zones up to about 100 km apart with separate power (https://docs.aws.amazon.com/whitepapers/latest/aws-fault-isolation-boundaries/availability-zones.html).
- **For a tokenless system:** count replicas by owner and location that are actually known. Treat subnet diversity as a weak hint.
- **Outcomes.** Wrong bytes mean the replica is dead immediately. A timeout means "unreachable", not "failed". After a grace period (start at 14–30 days for laptops) the replica stops counting and repair runs.
- **Erasure coding.** `reed-solomon-simd` 3.1.0 when needed. Replication beats coding for a handful of reliable devices; coding wins with many mediocre nodes (Rodrigues and Liskov, IPTPS 2005, https://pmg.csail.mit.edu/pubs/IPTPS05-abstract.html).

## D. Cooperative computing for AI: reality check

| Workload | Works across home machines today? | Measured | Verification | Privacy | What a tiny team could ship |
|---|---|---|---|---|---|
| Parallel batch science jobs | Yes: BOINC, 25,314 active participants, 15.22 petaFLOPS on 13 Aug 2026 (https://en.wikipedia.org/wiki/Berkeley_Open_Infrastructure_for_Network_Computing) | Replication costs "at least 50%"; adaptive replication aims for 5–10% (https://github.com/BOINC/boinc/wiki/Adaptive-Replication) | Quorum among identical host classes (https://github.com/BOINC/boinc/wiki/Homogeneous-Redundancy) | Host sees the job | Package the stock BOINC client as a separate process (LGPL, so no linking) |
| Whole inference request routed to a peer that fits the model | Yes | About single-machine speed; exo got 2.2× throughput on 3 devices for concurrent requests (https://blog.exolabs.net/day-1) | Spot-check re-scoring on a second peer | Peer sees the whole prompt | **Ship this**, inside a trusted group |
| Batch inference (embeddings, transcription) | Yes | Near-linear in machines (an inference, not measured) | Random re-execution with tolerance | Peer sees the data | Ship as a job queue in a trusted group |
| One model split across a LAN | Fragile | llama.cpp RPC: 91.8 → 52.7 tok/s (7B) and 11.1 → 5.9 tok/s (72B) on 10 GbE (https://www.popularai.org/p/10gbe-local-ai-llm). exo: 49.3 → 44.4 → 39.7 tok/s on 1, 2, 3 devices (https://blog.exolabs.net/day-1) | None | Every stage sees activations | Optional, experimental |
| One model split across the internet | Technically (Petals) | 0.34–2.29 steps/s; 31–71% loss going to 100 ms latency (https://ar5iv.labs.arxiv.org/html/2312.08361) | None implemented | Prompts recovered from hidden states at 97.6–100% (https://arxiv.org/html/2505.18332v1) | Do not ship |
| Open-membership training | Not from home PCs | INTELLECT-1: 10B parameters, 83–96% utilisation, on lent H100s (https://arxiv.org/abs/2412.01152, https://www.primeintellect.ai/blog/intellect-1-release). Pluralis: 63% of a centralised baseline; its abstract does not say what hardware contributors used (https://arxiv.org/abs/2607.13332). sahajBERT is the only volunteer-hardware run found (https://ar5iv.labs.arxiv.org/html/2106.10207). Home upload caps naive training near 600M parameters (https://epoch.ai/gradient-updates/how-far-can-decentralized-training-over-the-internet-scale) | "still an open problem" per Nous (https://nousresearch.com/nous-psyche/) | Data must be public | Do not ship |
| Federated fine-tuning in a known group | Yes, with a coordinator | Small gains over training alone (https://arxiv.org/pdf/2406.04845) | None against poisoning (https://arxiv.org/abs/1807.00459) | Gradients leak training data (https://arxiv.org/abs/1906.08935); secure aggregation costs under 2× (https://research.google/pubs/practical-secure-aggregation-for-privacy-preserving-machine-learning/) | Later, by running Flower as a separate process |
| Strangers' GPU jobs on a desktop | No safe way | | | | Do not ship |

Supporting facts:

- **Volunteer computing has shrunk.** Folding@home peaked at 2.43 x86 exaFLOPS (12 Apr 2020, https://en.wikipedia.org/wiki/Folding@home) and is at about 21.5 petaFLOPS now (https://api.foldingathome.org/os). MLC@Home, the one machine-learning BOINC project found, shut in 2022 (https://boinc.berkeley.edu/forum_thread.php?id=14799).
- **A Rust-on-iroh inference pool exists.** Mesh LLM (Apache-2.0, https://github.com/Mesh-LLM/mesh-llm) publishes no performance numbers and describes no result verification. It is the closest match to this brief and worth reading.
- **GPU sandboxing.**
  - Containers are not isolation: NVIDIA Container Toolkit escapes CVE-2025-23266 and CVE-2024-0132, both CVSS 9.0 (https://wiz.io/blog/nvidia-ai-vulnerability-cve-2025-23266-nvidiascape).
  - A VM with a whole second GPU is real isolation but not a desktop default.
  - WebGPU from Wasm is the best software-only option. `wgpu` 31.0.1 (MIT OR Apache-2.0); WebLLM keeps 71–80% of native speed (https://arxiv.org/html/2412.15803v1).
  - `wasi-nn` is an API, not isolation (https://github.com/WebAssembly/wasi-nn).
  - Pickle model files are code (https://www.rapid7.com/blog/post/from-pth-to-p0wned-abuse-of-pickle-files-in-ai-model-supply-chains/).
- **Confidential computing on consumer PCs.** SGX is deprecated on client Core chips; SEV-SNP (https://www.amd.com/sev) and TDX (https://www.intel.com/content/www/us/en/support/articles/000099708.html) are server parts, though no vendor statement rules out Ryzen; physical attacks under $1,000 break attestation, and vendors call them out of scope (https://thehackernews.com/2025/10/new-teefail-side-channel-attack.html).
- **Verification of non-deterministic results.**
  - GPU floating point differs across hardware (https://arxiv.org/abs/2506.09501).
  - Proof-of-learning was broken twice (https://arxiv.org/abs/2108.09454, https://arxiv.org/abs/2208.03567).
  - Reproducible operators cost about 60% (Gensyn Verde, https://arxiv.org/html/2502.19405v1).
  - TOPLOC needs the checker to run the model (https://arxiv.org/abs/2501.16007).
  - zkML proves GPT-2 at about one token per second by one README, about three by the paper (appendix, part 4).
- **Marketplaces verify that hardware exists, not that work is correct.** io.net's CEO reported about 1.8M fake GPUs in April 2024. The "400k" figure in the brief is not supported (https://www.theblock.co/post/291315/solana-based-depin-io-net-ceo-claims-network-was-attacked-in-detailed-postmortem).

**Combinations not worth attempting:**

- Splitting an interactive model across strangers on the internet.
- Open training from home GPUs.
- Running strangers' native GPU code.
- Relying on TEEs.
- zkML for anything interactive.
- Credits with value.
- Exact-match checking of GPU results across mixed hardware.

**Recommendation:** pooling only inside a group of people who know each other, as an OpenAI-compatible local endpoint that routes whole requests.

## E. Cryptocurrency mining as an optional workload: facts only

This part reports what was found because the brief asks for it. It is not a proposal, and it is neither legal nor tax advice. All money figures are from 23 Dec 2026 and will be wrong within days. Bitcoin was about $44,000–48,000, down more than 65% from its record (search snippets, https://fortune.com/article/price-of-bitcoin-12-16-2026/, https://www.fxstreet.com/cryptocurrencies/news/bitcoin-lost-over-65-from-its-record-high-what-went-wrong-and-what-comes-next-202612181322).

**What is still mineable on consumer hardware**

| Coin | Status |
|---|---|
| Bitcoin, Litecoin, Dogecoin, Zcash, Kaspa, Alephium | ASIC only. Not re-checked for the first three; Zcash: https://pool.kryptex.com/articles/zcash-en; Kaspa: https://coincub.com/mining/how-to-mine-kaspa/; Alephium: https://www.whattomine.com/coins/349-alph-blake3/asics (all via search) |
| Flux | GPU mining ended Oct 2025 (https://whattomine.com/coins/287-flux-pouw, via search) |
| Monero (RandomX) | CPU-mineable; still RandomX v1 on mainnet. Dedicated machines exist (Bitmain X5, 212 kH/s at 1,350 W; X9 announced, shipping not verified), so a desktop CPU is no longer clearly the most efficient hardware (https://github.com/monero-project/monero/issues/10270) |
| Ethereum Classic, Ravencoin, Ergo, Conflux and similar | GPU-mineable, cents per day (https://www.hashrate.no/gpus/4090) |
| Pearl and other 2026 coins | Top the calculators; thin markets (https://whattomine.com/coins.json) |

**Revenue against electricity** (hashrate.no, power at the card only; excludes fees, the rest of the PC and wear):

| Hardware and coin | Gross $/day | Watts | Net at $0.10/kWh | Net at $0.15/kWh | Net at $0.30/kWh |
|---|---|---|---|---|---|
| RTX 5090, Pearl | 5.71 | 519 | 4.46 | 3.84 | 1.97 |
| RTX 4090, Pearl | 4.21 | 280 | 3.54 | 3.20 | 2.19 |
| RTX 4070, Pearl | 1.70 | 142 | 1.36 | 1.19 | 0.68 |
| RX 7900 XTX, Qubitcoin | 0.74 | 120 | 0.45 | 0.31 | −0.12 |
| RTX 4090, Qubitcoin | 1.54 | 259 | 0.92 | 0.61 | −0.32 |
| RTX 4090, Conflux | 0.72 | 279 | 0.05 | −0.28 | −1.29 |
| RTX 4090, Ergo | 0.18 | 183 | −0.26 | −0.48 | −1.14 |
| RTX 4090, Ravencoin | 0.17 | 299 | −0.55 | −0.91 | −1.98 |
| RTX 4090, Ethereum Classic | 0.04 | 249 | −0.56 | −0.86 | −1.75 |
| RTX 5090, Ravencoin | 0.24 | 463 | −0.87 | −1.43 | −3.09 |
| Ryzen 9 9950X, Monero | about 0.69 | 193 | 0.23 | 0.00 | −0.70 |
| Ryzen 9 7950X, Monero | about 0.65 | 230 | 0.10 | −0.18 | −1.01 |

Sources: https://www.hashrate.no/gpus/5090, https://www.hashrate.no/gpus/4090, https://www.hashrate.no/gpus/4070, https://www.hashrate.no/gpus/7900xtx; Monero from https://minerstat.com/coin/XMR and https://xmrig.com/benchmark?cpu=AMD+Ryzen+9+9950X+16-Core+Processor. The processors' wattage is an all-core figure for another algorithm (https://minerstat.com/hardware/cpus); the wattage of RandomX itself is not verified. Calculators disagree: minerstat does not list Pearl.

- The EU average household price was €0.2832/kWh in the first half of 2026 (https://ec.europa.eu/eurostat/statistics-explained/index.php/Electricity_price_statistics), so the $0.30 column is close to the typical EU case. The column is in dollars and that price in euros; no exchange rate was applied. Household prices ranged from €0.1139 (Hungary) to €0.3871 (Ireland).
- At $0.30 the only positive rows are Pearl, a coin under a year old. At $0.10 and $0.15 Qubitcoin is positive too, also a new coin with a thin market. Pearl's RTX 5090 revenue fell from $33.80/day to $5.71 in about eight months (https://3dnews.ru/1150765, via search, for the earlier figures).
- An independent study says Pearl's 320,000 GPU-equivalents "produce zero useful AI computation" (https://arxiv.org/abs/2606.04819).
- After the Ethereum Merge, profitability on other GPU chains fell "almost an order of magnitude" (preprint, https://arxiv.org/abs/2310.01028).

**Platform policies** (quoted from current policy pages)

| Platform | Rule |
|---|---|
| Microsoft Store | "Apps that enable the mining of cryptocurrency on-device are not allowed." (https://learn.microsoft.com/en-us/windows/apps/publish/store-policies) |
| Apple | "Apps may not mine for cryptocurrencies unless the processing is performed off device" (https://developer.apple.com/app-store/review/guidelines/) |
| Google Play | "We don't allow apps that mine cryptocurrency on devices." (https://support.google.com/googleplay/android-developer/answer/13607354) |
| Chrome Web Store, Mozilla add-ons | Mining prohibited (https://developer.chrome.com/docs/webstore/program-policies/policies, https://extensionworkshop.com/documentation/publish/add-on-policies/) |
| Flathub | No rule mentions mining (https://docs.flathub.org/docs/for-app-authors/requirements) |
| Microsoft Defender | Classes "Cryptomining software" as potentially unwanted for enterprise (https://learn.microsoft.com/en-us/defender-xdr/criteria) |
| Avast | "By default, all cryptomining software is marked as a Tool, even when the rules below are followed." (https://support.avast.com/en-ww/article/281) |
| Debian | Packages xmrig with the default donation patched to 0 "to prevent donations without user consent" (https://sources.debian.org/patches/xmrig/6.22.2+dfsg-2/) |
| GitHub Actions | "should not be used for: Cryptomining" (https://docs.github.com/en/site-policy/github-terms/github-terms-for-additional-products-and-features) |

- Norton and Avira both shipped opt-in miners and both withdrew them (https://krebsonsecurity.com/2022/01/norton-360-now-comes-with-a-cryptominer/, https://support.norton.com/sp/en/uk/home/current/solutions/v138473899).
- Mining without consent has been pursued as consumer fraud (FTC and New Jersey v. Prized app, 2015, https://nj.gov/oag/newsreleases15/pr20150629a.html; New Jersey v. Tidbit, 2015, https://nj.gov/oag/newsreleases15/pr20150526b.html).
- What the policy sources agree informed opt-in requires:
  - off by default and never started by installation;
  - a full prompt before first run;
  - mining named as a principal function;
  - a visible running indicator with a stop control;
  - fresh consent when terms change;
  - standard removal;
  - no default fee to a third party.

**Law and tax** (not legal or tax advice)

- No measure found targets a household running one PC.
- The EU's MiCA regulation has no proof-of-work ban (rulebook at https://www.esma.europa.eu/publications-and-data/interactive-single-rulebook/mica/article-4-offers-public-crypto-assets-other).
- Mining bans or limits exist in parts of Russia (https://tass.com/economy/1892261/amp), Kuwait (https://www.yahoo.com/news/kuwait-cracks-down-cryptocurrency-mining-144004588.html) and Norway (data centres; official text not found, https://www.thestar.com.my/tech/tech-news/2025/06/20/norway-plans-temporary-ban-on-power-intensive-cryptocurrency-mining), and New York had a moratorium to Nov 2024 (https://dec.ny.gov/news/environmental-notice-bulletin/2025-05-28/public-notice/statewide-notice-of-availability-of-draft-geis-and-public-comment-period). All via search.
- Every mined receipt is taxable income at that day's value in the US (IRS Notice 2014-21, https://www.skadden.com/-/media/files/publications/2017/11/n1421.pdf), the UK (https://www.gov.uk/hmrc-internal-manuals/cryptoassets-manual/crypto21150) and Germany (tax-free only below €256 a year of such income, https://www.bundesfinanzministerium.de/Content/DE/Downloads/BMF_Schreiben/Steuerarten/Einkommensteuer/2025-03-06-einzelfragen-kryptowerte.html).

**Heat and wear**

- **Used mining GPUs.** A small test of about 19 ex-mining cards found little slowdown but some overheating and one cracked die (https://www.tomshardware.com/news/ltt-second-hand-mining-gpus-are-a-good-buy, via search). No fleet-scale failure statistics were found.
- **Warranties.** Several GPU makers have excluded mining (2017–2021 sources, for example https://www.gigabyte.com/se/Support/Warranty/Graphics-Card).
- **Electricity.** An RTX 4090 at 280–300 W uses about 7 kWh/day, roughly €2/day at the EU average (our arithmetic).

**Useful proof of work**

- Primecoin's value is disputed (https://bitcoinmagazine.com/business/primecoin-the-cryptocurrency-whose-mining-is-actually-useful-1373298534, via search).
- Gridcoin and Curecoin reward BOINC or Folding work by trusting a project server (https://gridcoin.us/wiki/scraper); that is a reward scheme, not proof of work.
- Research proposals (Ofelimos, Proof-of-Learning) are undeployed (https://iacr.org/archive/crypto2022/135070423/135070423.pdf) or broken (https://arxiv.org/abs/2208.03567).
- No deployed scheme was found that makes the work both useful and verifiable without trust.

## F. Resource accounting and exchange without a token

| Mechanism | Sybil-proof? | Central party? | Evidence |
|---|---|---|---|
| BitTorrent tit-for-tat | No | No | Works through minority altruism: a strategic client got "a median 70% performance gain" (BitTyrant, https://static.usenix.org/events/nsdi07/tech/piatek/piatek_html/index.html); whole files downloaded "without reciprocating at all" (BitThief, http://conferences.sigcomm.org/hotnets/2006/locher06free.pdf). Works only within one swarm at one time |
| Private-tracker ratios | No; uploads self-reported | Yes | 3–5× faster downloads (https://www.usenix.org/legacy/event/iptps10/tech/full_papers/Meulpolder.pdf), through closed membership and central accounting; side effect is oversupply |
| eMule pairwise credits | Not assessed | No | "Credits are not global"; a local tie-breaker (https://www.emule-project.com/home/perl/help.cgi?l=1&topic_id=134&rm=show_topic) |
| BOINC credit | Cheating limited by redundancy | Yes | "Credit has no monetary value" (https://boinc.berkeley.edu/boinc_papers/credit/text.php); still gamed |
| Global reputation (EigenTrust) | No | Pre-trusted peers | "the pre-trusted peers are essential"; simulation only (https://www.csd.uwo.ca/~hlutfiyy/610/papers/eigentrust.pdf) |
| Bilateral signed records (Tribler TrustChain) | Partly | No | 917-user trial (https://pure.tudelft.nl/ws/portalfiles/portal/97493730/1_s2.0_S0167739X17318988_main.pdf); then **removed from Tribler** in 7.6.0 and fully deleted 5 Jan 2024 (https://github.com/Tribler/tribler/pull/7798) |
| Closed group, no accounting (Syncthing) | Sidestepped by admission | No | In production (https://docs.syncthing.net/users/faq.html) |
| Prepaid storage tokens (PrivateStorage on Tahoe) | In effect | Issuer | Ran about 2021–2026; **closing 1 Mar 2027** (https://private.storage/blog/privatestorage-is-being-retired/) |
| Storage trading (Wuala, Symform, CrashPlan friend backup) | Not verified | Operator | All withdrawn: 2011 (https://www.storagenewsletter.com/?p=114021), 2016 (https://www.storagenewsletter.com/?p=164124), 2018 (https://tidbits.com/2017/08/22/crashplan-discontinues-consumer-backups/) |
| Mutual credit (LETS, Sardex, WIR) | By vetting and contract | Operator, broker or bank | Decades of use with stagnation (https://en.wikipedia.org/wiki/Local_exchange_trading_system); Sardex completed a crisis settlement in March 2026 (https://financecommunity.it/la-fintech-sardex-conclude-la-procedura-di-composizione-negoziata-della-crisi/, via search); WIR turnover roughly halved 1993–2016 (https://www.srf.ch/news/wirtschaft/alternatives-zahlungsmittel-wir-eine-waehrung-im-rueckwaertsgang) |

**Theory**

- "without a logically centralized authority, Sybil attacks are always possible" (Douceur 2002, https://www.microsoft.com/en-us/research/wp-content/uploads/2002/01/IPTPS2002.pdf).
- "there is no symmetric sybilproof reputation function" (Cheng and Friedman 2005, https://doi.org/10.1145/1080192.1080202).
- With free identities, either newcomers pay dues or identity must cost something (Feldman et al., https://dblp.uni-trier.de/rec/journals/jsac/FeldmanPCS06.html, abstract only; Friedman and Resnick, https://presnick.people.si.umich.edu/papers/identifiers/index.html).
- A co-signed pairwise balance proves that two keys agreed on a number, not that service happened, since one person can hold both keys. Such balances are usable between the two parties and not safely transferable (an inference from Seuken and Parkes 2014, https://dash.harvard.edu/bitstream/handle/1/33009673/Seuken_aamas14.pdf).
- Tor has deployed none of its incentive proposals: "there is no operational system in place for any of the proposals" (https://blog.torproject.org/tor-incentives-research-roundup-goldstar-par-braids-lira-tears-and-torcoin/).

**Private pool against open scale**

- **Private pool** (tens of nodes, people who know each other): no accounting, or accounting that is only displayed, is what survives. Admission by a person is the Sybil defence. Bilateral limits and a dashboard are enough.
- **Open scale:** every deployed tokenless attempt to trade storage or to keep transferable accounts that this research found was withdrawn. Narrower mechanisms are still running: tit-for-tat inside one swarm, trackers with central accounts, BOINC credit that buys nothing.

**When a credit unit becomes regulated** (not legal advice). Per the sources, the properties that keep a unit outside money and crypto-asset rules are:

- never issued against money;
- no money equivalent;
- not transferable between users (MiCA recital 17: assets that "cannot be transferred to other holders do not fall within the definition of crypto-assets", https://www.springlex.eu/en/packages/mica/mica-regulation/recitals/);
- no secondary market.

A credit that circulates from A to B to C is transferable and loses that protection. Barter income is taxable in principle in the US (https://www.irs.gov/taxtopics/tc420), and for businesses in the UK (https://www.gov.uk/guidance/vat-part-exchanges-barters-and-set-offs) and Germany. Nothing addresses friends storing each other's backups.

---

## Appendix: limits of this research

### 1. How it was done

One main pass covered licences, transport, and the synthesis. Separate passes
covered alternative transports, storage, prior art and hard problems, sync and
identity, compute, websites, AI, mining and accounting, and encryption and
audits. The sources those passes recorded have been put back next to the claims
above. No crate was built, no program was run and no network was measured.

### 2. Claims whose source was not recorded

These were researched directly for sections 1 to 3, and only some of their
addresses were written down. The right-hand column says where such a fact is
published; it is **not** a record of a page that was read.

| Claim | Where to check it |
|---|---|
| Crate versions, dates, licences and MSRV without a link | `https://crates.io/api/v1/crates/<name>` (this *was* the method; only the pattern was recorded) |
| Dependency trees and licence results (section 1) | Run Cargo in CI |
| The iroh advisories named by GHSA number, and the count of ten | <https://github.com/n0-computer/iroh/security/advisories> |
| RUSTSEC-2026-… numbers for libp2p, rustls, snow and quinn, and the count of eleven for `quinn-proto` | <https://rustsec.org/advisories/> |
| CVE-2026-31814, CVE-2026-32314 (yamux), CVE-2026-31812 (quinn) | <https://nvd.nist.gov/> |
| libp2p: two maintainers, 67 of 100 commits by dependabot, 356 open issues | <https://github.com/libp2p/rust-libp2p> |
| docs.rs builds that failed for libp2p 0.57 | <https://docs.rs/crate/libp2p/0.57.1/builds> |
| quinn: founded in 2018, funding, MSRV policy; snow: "one security audit" | The README of each project |
| The iroh quotation "Making iroh public keys private is not on our roadmap" | Not recorded; treat it as not verified |
| iroh API names read from source, including `iroh/src/defaults.rs` and `iroh/src/test_utils.rs` | <https://github.com/n0-computer/iroh/tree/v1.7.0> |
| Statute texts (section 230, DMCA §512, 18 USC 2258A, DSA articles) | From memory; not fetched |

### 3. Corrections to the brief

- The NAT paper is "Challenging Tribal Knowledge" (<https://arxiv.org/abs/2510.27500>), peer-reviewed at IMC '26 (<https://arxiv.org/abs/2604.12484>). The 70% is conditional on relay reservation and address discovery succeeding.
- The paper "Chunking Attacks on File Backup Services…" is by Alexeev, Percival and Zhang (<https://arxiv.org/abs/2504.02095>). Truong et al. wrote "Breaking and Fixing Content-Defined Chunking".
- No conviction was found in the 2024 Artikel 5 e.V. case; it was a raid (<https://lists.torproject.org/pipermail/tor-relays/2024-September/021847.html>).
- Fuchsia Overnet still exists in reduced form (<https://fuchsia.googlesource.com/fuchsia/+/main/src/connectivity/overnet/README.md>).
- The io.net "400k" figure is unsupported.
- The Friendstore paper is from a 2008 workshop, not IPTPS.

### 4. Where sources disagree

- Direct-connection rates: vendors about 90% and more, peer-reviewed 70%.
- Storj erasure-coding numbers. The code default is 29/35/80/110 (<https://raw.githubusercontent.com/storj/storj/main/satellite/metainfo/config.go>); forum posts give 29/52/80/110 and 29/35/65/110 (<https://forum.storj.io/t/future-changes-to-reed-solomon-numbers/9921>). Production values are not verified.
- CRA start date for open-source stewards: September 2026 against December 2027.
- exo speed claims: its own blog slower, its README faster.
- Whether Qubic achieved 51% of Monero's hashrate: claimed and widely reported (<https://www.theblock.co/post/366535/monero-faces-chain-reorganization-fears-after-qubic-says-it-controls-51-of-hashrate>), not supported by a peer-reviewed analysis, which found 23–34% (<https://arxiv.org/abs/2512.01437>).
- Arti onion-service privacy status: an old page (<https://arti.torproject.org/guides/capability-limitations>) against a new matrix (<https://onionservices.torproject.org/dev/implementations/>).
- OpenMLS fix version numbers.
- Truong et al.: CCS 2025 against Real World Crypto 2025, and an IBM Research page that lists the same title with other authors.
- DeepProve's speed: about 174 tokens a minute in its paper (<https://eprint.iacr.org/2026/1112>), 67 in its README (<https://raw.githubusercontent.com/Lagrange-Labs/deep-prove/master/README.md>).

### 5. Inconsistencies inside this research

Found while its parts were compared for this document. None changes a pick.

| Point | What the parts say | What this document does |
|---|---|---|
| wasmtime's licence | The main pass and the decisions call it a problem for the project's list; the project's script accepts it | Corrected in 0.2 |
| Tailscale Peer Relays, general availability | 18 February 2026 in one pass, January 2026 in another, same address | Keeps 18 February, the more specific one |
| Loro, samod | The sync pass judged the crates' own licences and liked Loro; the tree walk found MPL-2.0 (Loro) and BlueOak-1.0.0 (samod) | Keeps the rejection |
| Veilid, gotatun | The transport pass called MPL-2.0 acceptable; the project's list does not | Keeps the rejection |
| Chunking | The storage pass recommends content-defined chunks and keys derived from the content; the encryption pass recommends fixed chunks, random keys and no deduplication | Follows the encryption pass (section 4) |
| Cost of an audit | "About 2.3 KiB" assumes 1 KiB leaves, but the recommended layout has 16 KiB groups | Both figures given (part 2 C) |
| wasmtime advisories in earlier years | "4 in 2024, 4 in 2025" could be read as Critical ones; they are totals, and those of 2025 were all Low | Corrected in 6.1 |
| `aws-lc-sys` | Listed as passing and as not verified | Treat as not verified |
| MSRV | Some figures are a crate's own, others the highest in its tree (snow 1.87 and 1.89, wasmi 1.86 and 1.88, pkarr 1.85 and 1.88) | Section 1 gives the tree's |
| TOPLOC proof size | 258 bytes for 32 tokens in one pass, "not confirmed" in another | Not relied on |
| BOINC client | 8.2.11 in one pass, 8.2.13 for Linux in another | Both exist, for different systems |
| End of Wuala's storage trading | 28 September 2011 and October 2011 | "2011" |
| Friendstore | One pass gives an address that another identifies as a different paper (Li and Dabek, F2F) | Address not used |
| HOT to HoloFuel | Not verified in one pass; live since 1 November 2026 in another (<https://holo.host/blog/holofuel-is-now-live-heres-how-to-get-started-b_TnSTdJuvA/>) | Noted here only |
| "On lent H100s" | True of INTELLECT-1; Pluralis's hardware is not stated in its abstract | Corrected in part 2 D |
| "Every deployed tokenless attempt was withdrawn" | True of the storage-trading and transferable-accounting systems found; BitTorrent, private trackers, BOINC and Syncthing are still running | Qualified in part 2 F |
| Mining table | An earlier version left out rows and the $0.15 column | Restored in full (part 2 E) |

### 6. Not verified (main items)

- n0's funding.
- Whether an iroh wire specification exists.
- Whether the exact `wasmtime` 48.x feature set builds.
- The `aws-lc-sys` and `mls-rs-crypto-rustcrypto` trees.
- `yrs` against the Yjs 14 format.
- samod against automerge-repo 3.0.
- Loro's funder.
- Safari's behaviour for `*.localhost`.
- The sibling-cookie inference for `.localhost`.
- Whether iroh punches holes without QUIC address discovery.
- Current BOINC scale from a primary source.
- Many 2026 legal statuses (the EU proposal on child-abuse material, the appeal in the Dutch Tornado Cash case).
- Statute texts cited from memory.

### 7. Sites that blocked or failed

- HTTP 403: eprint.iacr.org, gitlab.torproject.org, loro.dev, boincstats.com, whattomine.com/gpus, lists.freedesktop.org. Papers cited above at eprint.iacr.org were therefore not read at that address.
- HTTP 404: several veilid.com pages.
- Unreachable or empty: tahoe-lafs.org, EUR-Lex, health.petals.dev.
- Rate limits: api.github.com part-way; crates.io returned 429 during the licence run, which was repeated with back-off until every lookup succeeded.
- docs.rs has no successful build for libp2p 0.57.

### 8. Questions for a lawyer

From the hard-problems pass. Not legal advice, and none has been answered.

1. Is the project (or its legal entity) a "manufacturer" or an "open-source steward" under the Cyber Resilience Act, and does selling hardware, support or hosted relays change that?
2. If the project runs default bootstrap or relay servers, is it a mere conduit under the Digital Services Act and US law, and does that make it a "provider" under the UK Online Safety Act?
3. Is a person who relays or stores encrypted data for paired peers a "provider" with reporting duties (18 USC 2258A) or a hosting provider (DSA Article 6)? What must they do on receiving a notice?
4. Under the GDPR, is ciphertext held without keys personal data for the node's operator after EDPS v SRB? Does the household exemption cover friend-to-friend storage? Who is the controller of peer IP logs on relays the project runs?
5. Does any default feature amount to relaying strangers' traffic to the public internet (the Tor-exit pattern)? If so, should it be removed or made opt-in with warnings?
6. Does the cryptography used count as "standard" for the US open-source export exception, and is any notification needed?
7. What is the current state of the EU proposal on child-abuse material for interpersonal communication services and end-to-end encryption, and could a built-in messaging or sync feature fall in its scope?
8. What terms, default settings and abuse-contact process reduce the chance that maintainers are treated as operators of a service rather than as authors of software?
